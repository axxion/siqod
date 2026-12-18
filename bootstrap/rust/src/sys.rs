//! Operating-system interface of `std.fs` and `std.env`.
//!
//! Each routine implements one `@intrinsic` of the system interface declared
//! in `std/fs.sq` and `std/env.sq`; everything above it (error variants,
//! sorting) is Siqod. Routines use the System V convention of generated code.
//! A status is 0 on success, 1 not found, 2 denied, 3 already exists, or
//! 1000 plus the system error code.
//!
//! Linux uses system calls. Windows uses kernel32 only: paths are converted
//! to UTF-16, and the command line is split by the rules of the Microsoft C
//! runtime, so no other library is loaded.
//!
//! Text read from files is not yet validated as UTF-8.

use crate::codegen::{Runtime, Strings};
use crate::x64::{Alu, Asm, Cond, Label, Mem, Reg, Size};

/// Entry points, one per intrinsic, plus shared internals.
#[derive(Clone, Copy)]
pub struct Sys {
    /// (rdi: path) -> (status, Str)
    pub read: Label,
    /// (rdi: path, rsi: text, rdx: append) -> status
    pub write: Label,
    /// (rdi: path) -> Bool
    pub exists: Label,
    /// (rdi: path) -> status
    pub remove: Label,
    /// (rdi: path) -> status
    pub create_dir: Label,
    /// (rdi: path) -> (status, List[Str])
    pub list_dir: Label,
    /// () -> List[Str]
    pub args: Label,
    /// (rdi: name) -> (Bool, Str)
    pub env_get: Label,
    /// () -> nanoseconds on a monotonic clock
    pub monotonic: Label,
    /// () -> nanoseconds since 1970-01-01 UTC
    pub wall: Label,
    /// (rdi: nanoseconds) -> ()
    pub sleep: Label,
    /// (rdi: List, unique; rsi: element, owned) -> List
    pub(crate) append: Label,
    /// (rdi: first, rsi: second) -> tuple
    pub(crate) pair: Label,
    /// (rdi: bytes, rsi: length) -> Str
    pub(crate) from_bytes: Label,
    /// () -> empty List
    pub(crate) empty_list: Label,
    /// Linux: (rdi: Str) -> NUL-terminated copy. Windows: (rdi: Str, rsi: append `\*`) -> UTF-16 copy.
    pub(crate) to_os: Label,
    /// Linux: (rdi: negative return value) -> status. Windows: () -> status of the last error.
    pub(crate) status: Label,
    /// Windows: (rdi: NUL-terminated UTF-16) -> Str.
    pub(crate) from_wide: Label,
}

impl Sys {
    pub fn new(a: &mut Asm) -> Sys {
        Sys {
            read: a.new_label(),
            write: a.new_label(),
            exists: a.new_label(),
            remove: a.new_label(),
            create_dir: a.new_label(),
            list_dir: a.new_label(),
            args: a.new_label(),
            monotonic: a.new_label(),
            wall: a.new_label(),
            sleep: a.new_label(),
            env_get: a.new_label(),
            append: a.new_label(),
            pair: a.new_label(),
            from_bytes: a.new_label(),
            empty_list: a.new_label(),
            to_os: a.new_label(),
            status: a.new_label(),
            from_wide: a.new_label(),
        }
    }
}

const SAVED: [Reg; 5] = [Reg::RBX, Reg::R12, Reg::R13, Reg::R14, Reg::R15];

/// Save the callee-saved registers and reserve `frame` bytes (a multiple of 16);
/// calls made afterwards are 16-byte aligned.
pub(crate) fn enter(a: &mut Asm, frame: i32) {
    for r in SAVED {
        a.push(r);
    }
    if frame > 0 {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, frame);
    }
}

pub(crate) fn leave(a: &mut Asm, frame: i32) {
    if frame > 0 {
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, frame);
    }
    for r in SAVED.iter().rev() {
        a.pop(*r);
    }
    a.ret();
}

pub(crate) fn start(a: &mut Asm, l: Label) {
    a.align(16, 0xCC);
    a.bind(l);
}

/// rax = the result of `pair(first, second)`; `first` may be an immediate.
pub(crate) fn pair_ri(a: &mut Asm, s: Sys, first: i64, second: Reg) {
    a.mov_rr(Size::B64, Reg::RSI, second);
    a.mov_ri(Reg::RDI, first);
    a.call(s.pair);
}

pub(crate) fn pair_rr(a: &mut Asm, s: Sys, first: Reg, second: Reg) {
    a.mov_rr(Size::B64, Reg::RSI, second);
    a.mov_rr(Size::B64, Reg::RDI, first);
    a.call(s.pair);
}

/// `rsi = strlen(rdi)`. Clobbers rax.
pub(crate) fn strlen(a: &mut Asm) {
    let (top, done) = (a.new_label(), a.new_label());
    a.mov_ri(Reg::RSI, 0);
    a.bind(top);
    a.load(Size::B8, Reg::RAX, Mem::indexed(Reg::RDI, Reg::RSI, 1, 0));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, done);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSI, 1);
    a.jmp(top);
    a.bind(done);
}

/// Jump to `skip` if the NUL-terminated name at `name` (units of `unit` bytes) is `.` or `..`.
fn skip_dots(a: &mut Asm, name: Reg, unit: i32, skip: Label) {
    let (size, keep) = (if unit == 1 { Size::B8 } else { Size::B16 }, a.new_label());
    a.load(size, Reg::RAX, Mem::base(name, 0));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '.' as i32);
    a.jcc(Cond::Ne, keep);
    a.load(size, Reg::RAX, Mem::base(name, unit));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, skip);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '.' as i32);
    a.jcc(Cond::Ne, keep);
    a.load(size, Reg::RAX, Mem::base(name, 2 * unit));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, skip);
    a.bind(keep);
}

/// Routines shared by both targets.
fn emit_common(a: &mut Asm, rt: Runtime, s: Sys) {
    // append: in place while there is room, otherwise into a list twice the size.
    start(a, s.append);
    {
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.push(Reg::R13);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        let room = a.new_label();
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, 8));
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RAX, Mem::base(Reg::RBX, 16));
        a.jcc(Cond::B, room);
        a.load(Size::B64, Reg::R13, Mem::base(Reg::RBX, 16));
        a.alu_rr(Alu::Add, Size::B64, Reg::R13, Reg::R13);
        a.mov_ri(Reg::RAX, 4);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R13, Reg::RAX);
        a.cmov(Cond::B, Size::B64, Reg::R13, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R13);
        a.shift_ri(crate::x64::Shift::Shl, Size::B64, Reg::RDI, 3);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 24);
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::R13);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, 8));
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
        let (top, copied) = (a.new_label(), a.new_label());
        a.bind(top);
        a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
        a.jcc(Cond::E, copied);
        a.load(Size::B64, Reg::RDX, Mem::indexed(Reg::RBX, Reg::RCX, 8, 16));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RCX, 8, 16), Reg::RDX);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
        a.jmp(top);
        a.bind(copied);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.call(rt.free);
        a.mov_rr(Size::B64, Reg::RBX, Reg::R13);
        a.bind(room);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, 8));
        a.store(Size::B64, Mem::indexed(Reg::RBX, Reg::RAX, 8, 24), Reg::R12);
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1);
        a.store(Size::B64, Mem::base(Reg::RBX, 8), Reg::RAX);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        a.pop(Reg::R13);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    start(a, s.pair);
    {
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        a.mov_ri(Reg::RDI, 24);
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RBX);
        a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::R12);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    start(a, s.from_bytes);
    {
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
        a.lea(Reg::RDI, Mem::base(Reg::RSI, 16));
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::R12);
        let (top, done) = (a.new_label(), a.new_label());
        a.mov_ri(Reg::RCX, 0);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::R12);
        a.jcc(Cond::Ae, done);
        a.load(Size::B8, Reg::RDX, Mem::indexed(Reg::RBX, Reg::RCX, 1, 0));
        a.store(Size::B8, Mem::indexed(Reg::RAX, Reg::RCX, 1, 16), Reg::RDX);
        a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
        a.jmp(top);
        a.bind(done);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
    }

    start(a, s.empty_list);
    {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
        a.mov_ri(Reg::RDI, 24);
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 0);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 16), 0);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
        a.ret();
    }
}

// ------------------------------------------------------------ Linux

const SYS_READ: i64 = 0;
const SYS_WRITE: i64 = 1;
const SYS_OPEN: i64 = 2;
const SYS_CLOSE: i64 = 3;
const SYS_FSTAT: i64 = 5;
const SYS_ACCESS: i64 = 21;
const SYS_MKDIR: i64 = 83;
const SYS_RMDIR: i64 = 84;
const SYS_UNLINK: i64 = 87;
const SYS_GETDENTS64: i64 = 217;
const O_WRONLY: i64 = 1;
const O_CREAT: i64 = 0x40;
const O_TRUNC: i64 = 0x200;
const O_APPEND: i64 = 0x400;
const O_DIRECTORY: i64 = 0x10000;
const O_CLOEXEC: i64 = 0x80000;
const EISDIR: i32 = 21;
const EEXIST: i32 = 17;

pub(crate) fn syscall(a: &mut Asm, n: i64) {
    a.mov_ri(Reg::RAX, n);
    a.syscall();
}

/// `syscall(n, rdi = r)`, keeping rax.
fn syscall1(a: &mut Asm, n: i64, r: Reg) {
    a.mov_rr(Size::B64, Reg::RDI, r);
    syscall(a, n);
}

pub(crate) fn free(a: &mut Asm, rt: Runtime, r: Reg) {
    a.mov_rr(Size::B64, Reg::RDI, r);
    a.call(rt.free);
}

pub fn emit_linux(a: &mut Asm, rt: Runtime, s: Sys, strings: &mut Strings) {
    emit_common(a, rt, s);
    emit_linux_time(a, s);
    let empty = strings.get(a, "");

    start(a, s.to_os);
    {
        a.push(Reg::RBX);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::RDI, 8));
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 1);
        a.call(rt.alloc);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, 8));
        a.store_imm(Size::B8, Mem::indexed(Reg::RAX, Reg::RCX, 1, 0), 0);
        let (top, done) = (a.new_label(), a.new_label());
        a.bind(top);
        a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
        a.jcc(Cond::E, done);
        a.load(Size::B8, Reg::RDX, Mem::indexed(Reg::RBX, Reg::RCX, 1, 15));
        a.store(Size::B8, Mem::indexed(Reg::RAX, Reg::RCX, 1, -1), Reg::RDX);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
        a.jmp(top);
        a.bind(done);
        a.pop(Reg::RBX);
        a.ret();
    }

    start(a, s.status);
    {
        let done = a.new_label();
        a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
        a.unary(crate::x64::Unary::Neg, Size::B64, Reg::RAX);
        for (errno, status) in [(2, 1), (13, 2), (1, 2), (EEXIST, 3)] {
            let next = a.new_label();
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, errno);
            a.jcc(Cond::Ne, next);
            a.mov_ri(Reg::RAX, status);
            a.jmp(done);
            a.bind(next);
        }
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1000);
        a.bind(done);
        a.ret();
    }

    // read: open, size from fstat, read until the end.
    start(a, s.read);
    {
        const FRAME: i32 = 144;
        enter(a, FRAME);
        let (open_failed, fd_failed, read_failed, done, top) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.mov_ri(Reg::RSI, O_CLOEXEC);
        a.mov_ri(Reg::RDX, 0);
        syscall(a, SYS_OPEN);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        free(a, rt, Reg::RBX);
        a.test_rr(Size::B64, Reg::R12, Reg::R12);
        a.jcc(Cond::S, open_failed);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RSP);
        syscall(a, SYS_FSTAT);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, fd_failed);
        a.load(Size::B64, Reg::R13, Mem::base(Reg::RSP, 48));
        a.lea(Reg::RDI, Mem::base(Reg::R13, 16));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::R14, 0), 1);
        a.mov_ri(Reg::R15, 0);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R15, Reg::R13);
        a.jcc(Cond::Ae, done);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.lea(Reg::RSI, Mem::indexed(Reg::R14, Reg::R15, 1, 16));
        a.mov_rr(Size::B64, Reg::RDX, Reg::R13);
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::R15);
        syscall(a, SYS_READ);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, read_failed);
        a.jcc(Cond::E, done);
        a.alu_rr(Alu::Add, Size::B64, Reg::R15, Reg::RAX);
        a.jmp(top);
        a.bind(done);
        a.store(Size::B64, Mem::base(Reg::R14, 8), Reg::R15);
        syscall1(a, SYS_CLOSE, Reg::R12);
        pair_ri(a, s, 0, Reg::R14);
        leave(a, FRAME);
        a.bind(read_failed);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        free(a, rt, Reg::R14);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        a.bind(fd_failed);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        syscall1(a, SYS_CLOSE, Reg::R12);
        a.mov_rr(Size::B64, Reg::R12, Reg::R13);
        a.bind(open_failed);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(s.status);
        a.lea(Reg::RSI, Mem::Label(empty));
        a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
        a.call(s.pair);
        leave(a, FRAME);
    }

    start(a, s.write);
    {
        enter(a, 0);
        let (failed, write_failed, done, top) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.mov_rr(Size::B64, Reg::R13, Reg::RSI);
        a.mov_rr(Size::B64, Reg::R14, Reg::RDX);
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        let base = O_WRONLY | O_CREAT | O_CLOEXEC;
        a.mov_ri(Reg::RSI, base | O_TRUNC);
        a.mov_ri(Reg::RAX, base | O_APPEND);
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.cmov(Cond::Ne, Size::B64, Reg::RSI, Reg::RAX);
        a.mov_ri(Reg::RDX, 0o644);
        syscall(a, SYS_OPEN);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        free(a, rt, Reg::RBX);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        a.test_rr(Size::B64, Reg::R12, Reg::R12);
        a.jcc(Cond::S, failed);
        a.mov_ri(Reg::R15, 0);
        a.bind(top);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R15, Mem::base(Reg::R13, 8));
        a.jcc(Cond::Ae, done);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.lea(Reg::RSI, Mem::indexed(Reg::R13, Reg::R15, 1, 16));
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::R13, 8));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::R15);
        syscall(a, SYS_WRITE);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, write_failed);
        a.alu_rr(Alu::Add, Size::B64, Reg::R15, Reg::RAX);
        a.jmp(top);
        a.bind(done);
        syscall1(a, SYS_CLOSE, Reg::R12);
        a.mov_ri(Reg::RAX, 0);
        leave(a, 0);
        a.bind(write_failed);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        syscall1(a, SYS_CLOSE, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        a.bind(failed);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
        a.call(s.status);
        leave(a, 0);
    }

    start(a, s.exists);
    {
        enter(a, 0);
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.mov_ri(Reg::RSI, 0);
        syscall(a, SYS_ACCESS);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        free(a, rt, Reg::RBX);
        a.test_rr(Size::B64, Reg::R12, Reg::R12);
        a.setcc(Cond::E, Reg::RAX);
        a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX);
        leave(a, 0);
    }

    // remove: a file, or an empty directory when unlink says it is one.
    start(a, s.remove);
    {
        enter(a, 0);
        let (file, done) = (a.new_label(), a.new_label());
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        syscall1(a, SYS_UNLINK, Reg::RBX);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -EISDIR);
        a.jcc(Cond::Ne, file);
        syscall1(a, SYS_RMDIR, Reg::RBX);
        a.bind(file);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        free(a, rt, Reg::RBX);
        a.mov_ri(Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::R12, Reg::R12);
        a.jcc(Cond::Ns, done);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(s.status);
        a.bind(done);
        leave(a, 0);
    }

    // create_dir: every prefix ending at `/`, then the whole path; existing directories are fine.
    start(a, s.create_dir);
    {
        enter(a, 0);
        let (top, next, last, ok, done) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.mov_ri(Reg::R12, 1);
        a.bind(top);
        a.load(Size::B8, Reg::RAX, Mem::indexed(Reg::RBX, Reg::R12, 1, 0));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, last);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '/' as i32);
        a.jcc(Cond::Ne, next);
        a.store_imm(Size::B8, Mem::indexed(Reg::RBX, Reg::R12, 1, 0), 0);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.mov_ri(Reg::RSI, 0o777);
        syscall(a, SYS_MKDIR);
        a.store_imm(Size::B8, Mem::indexed(Reg::RBX, Reg::R12, 1, 0), '/' as i32);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::R12, 1);
        a.jmp(top);
        a.bind(last);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.mov_ri(Reg::RSI, 0o777);
        syscall(a, SYS_MKDIR);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        free(a, rt, Reg::RBX);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R12, -EEXIST);
        a.jcc(Cond::E, ok);
        a.test_rr(Size::B64, Reg::R12, Reg::R12);
        a.jcc(Cond::Ns, ok);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(s.status);
        a.jmp(done);
        a.bind(ok);
        a.mov_ri(Reg::RAX, 0);
        a.bind(done);
        leave(a, 0);
    }

    // list_dir: getdents64 into a stack buffer.
    start(a, s.list_dir);
    {
        const FRAME: i32 = 4096;
        enter(a, FRAME);
        let (failed, batch, entry, skip, end) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.call(s.to_os);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.mov_ri(Reg::RSI, O_DIRECTORY | O_CLOEXEC);
        a.mov_ri(Reg::RDX, 0);
        syscall(a, SYS_OPEN);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        free(a, rt, Reg::RBX);
        a.test_rr(Size::B64, Reg::R12, Reg::R12);
        a.jcc(Cond::S, failed);
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.bind(batch);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RSP);
        a.mov_ri(Reg::RDX, FRAME as i64);
        syscall(a, SYS_GETDENTS64);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.jcc(Cond::Le, end);
        a.mov_ri(Reg::R15, 0);
        a.bind(entry);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R15, Reg::R14);
        a.jcc(Cond::Ae, batch);
        a.lea(Reg::RBX, Mem::indexed(Reg::RSP, Reg::R15, 1, 0));
        a.lea(Reg::RDI, Mem::base(Reg::RBX, 19));
        skip_dots(a, Reg::RDI, 1, skip);
        strlen(a);
        a.call(s.from_bytes);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R13);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
        a.call(s.append);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.bind(skip);
        a.load(Size::B16, Reg::RAX, Mem::base(Reg::RBX, 16));
        a.alu_rr(Alu::Add, Size::B64, Reg::R15, Reg::RAX);
        a.jmp(entry);
        a.bind(end);
        syscall1(a, SYS_CLOSE, Reg::R12);
        pair_ri(a, s, 0, Reg::R13);
        leave(a, FRAME);
        a.bind(failed);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.call(s.empty_list);
        pair_rr(a, s, Reg::RBX, Reg::RAX);
        leave(a, FRAME);
    }

    // args: argv[1..argc] from the initial stack saved by the entry point.
    start(a, s.args);
    {
        enter(a, 0);
        let (top, done) = (a.new_label(), a.new_label());
        a.load(Size::B64, Reg::RBX, Mem::data(crate::runtime::data::START));
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.mov_ri(Reg::R12, 1);
        a.bind(top);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R12, Mem::base(Reg::RBX, 0));
        a.jcc(Cond::Ae, done);
        a.load(Size::B64, Reg::RDI, Mem::indexed(Reg::RBX, Reg::R12, 8, 8));
        strlen(a);
        a.call(s.from_bytes);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R13);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
        a.call(s.append);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.alu_ri(Alu::Add, Size::B64, Reg::R12, 1);
        a.jmp(top);
        a.bind(done);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, 0);
    }

    // env_get: scan envp, which follows argv's terminating null.
    start(a, s.env_get);
    {
        enter(a, 0);
        let (top, next, cmp, matched, missing) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.load(Size::B64, Reg::R13, Mem::data(crate::runtime::data::START));
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::R13, 0));
        a.lea(Reg::R13, Mem::indexed(Reg::R13, Reg::RAX, 8, 16));
        a.load(Size::B64, Reg::R15, Mem::base(Reg::RBX, 8));
        a.bind(top);
        a.load(Size::B64, Reg::R14, Mem::base(Reg::R13, 0));
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.jcc(Cond::E, missing);
        a.mov_ri(Reg::RCX, 0);
        a.bind(cmp);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::R15);
        a.jcc(Cond::Ae, matched);
        a.load(Size::B8, Reg::RAX, Mem::indexed(Reg::R14, Reg::RCX, 1, 0));
        a.load(Size::B8, Reg::RDX, Mem::indexed(Reg::RBX, Reg::RCX, 1, 16));
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RDX);
        a.jcc(Cond::Ne, next);
        a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
        a.jmp(cmp);
        a.bind(matched);
        a.load(Size::B8, Reg::RAX, Mem::indexed(Reg::R14, Reg::RCX, 1, 0));
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '=' as i32);
        let found = a.new_label();
        a.jcc(Cond::E, found);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::R13, 8);
        a.jmp(top);
        a.bind(found);
        a.lea(Reg::RDI, Mem::indexed(Reg::R14, Reg::RCX, 1, 1));
        strlen(a);
        a.call(s.from_bytes);
        pair_ri(a, s, 1, Reg::RAX);
        leave(a, 0);
        a.bind(missing);
        a.lea(Reg::RAX, Mem::Label(empty));
        pair_ri(a, s, 0, Reg::RAX);
        leave(a, 0);
    }
}

const SYS_NANOSLEEP: i64 = 35;
const SYS_CLOCK_GETTIME: i64 = 228;

/// Clocks through `clock_gettime` (a timespec on the stack) and `nanosleep`.
fn emit_linux_time(a: &mut Asm, s: Sys) {
    for (label, clock) in [(s.monotonic, 1), (s.wall, 0)] {
        start(a, label);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 24);
        a.mov_ri(Reg::RDI, clock);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RSP);
        syscall(a, SYS_CLOCK_GETTIME);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 0));
        a.imul_rri(Size::B64, Reg::RAX, Reg::RAX, 1_000_000_000);
        a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::base(Reg::RSP, 8));
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 24);
        a.ret();
    }
    start(a, s.sleep);
    {
        let skip = a.new_label();
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 24);
        a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
        a.jcc(Cond::Le, skip);
        // timespec { seconds, nanoseconds } from rdi nanoseconds.
        a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
        a.mov_ri(Reg::RDX, 0);
        a.mov_ri(Reg::RCX, 1_000_000_000);
        a.unary(crate::x64::Unary::Div, Size::B64, Reg::RCX);
        a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RAX);
        a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RDX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RSP);
        a.mov_ri(Reg::RSI, 0);
        syscall(a, SYS_NANOSLEEP);
        a.bind(skip);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 24);
        a.ret();
    }
}

// ------------------------------------------------------------ Windows

const CP_UTF8: i64 = 65001;
const INVALID: i64 = -1;
const INVALID_ATTRIBUTES: i64 = 0xFFFF_FFFF;
const GENERIC_READ: i64 = 0x8000_0000;
const GENERIC_WRITE: i64 = 0x4000_0000;
const FILE_APPEND_DATA: i64 = 4;
const SHARE_ALL: i64 = 7;
const CREATE_ALWAYS: i64 = 2;
const OPEN_EXISTING: i64 = 3;
const OPEN_ALWAYS: i64 = 4;
const ATTRIBUTE_NORMAL: i64 = 0x80;
const ATTRIBUTE_DIRECTORY: i32 = 0x10;
/// Largest transfer per `ReadFile` / `WriteFile` call.
const CHUNK: i32 = 1 << 30;

pub(crate) fn win(a: &mut Asm, name: &str) {
    let i = crate::runtime::WINDOWS_IMPORTS.iter().position(|n| *n == name).unwrap_or_else(|| panic!("`{name}` is not imported"));
    a.call_m(Mem::Sym(i as u32));
}

/// Clocks: the performance counter scaled to nanoseconds, the precise system
/// time (100 ns units since 1601) moved to the Unix epoch, and `Sleep` in
/// whole milliseconds, rounded up.
fn emit_windows_time(a: &mut Asm, s: Sys) {
    start(a, s.monotonic);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
    a.lea(Reg::RCX, Mem::base(Reg::RSP, 32));
    win(a, "QueryPerformanceCounter");
    a.lea(Reg::RCX, Mem::base(Reg::RSP, 40));
    win(a, "QueryPerformanceFrequency");
    // counter * 10^9 / frequency, through a 128-bit product.
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 32));
    a.mov_ri(Reg::RCX, 1_000_000_000);
    a.unary(crate::x64::Unary::Mul, Size::B64, Reg::RCX);
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 40));
    a.unary(crate::x64::Unary::Div, Size::B64, Reg::RCX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
    a.ret();

    start(a, s.wall);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
    a.lea(Reg::RCX, Mem::base(Reg::RSP, 32));
    win(a, "GetSystemTimePreciseAsFileTime");
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 32));
    a.mov_ri(Reg::RCX, 116_444_736_000_000_000);
    a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RCX);
    a.imul_rri(Size::B64, Reg::RAX, Reg::RAX, 100);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
    a.ret();

    start(a, s.sleep);
    {
        let skip = a.new_label();
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
        a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
        a.jcc(Cond::Le, skip);
        a.lea(Reg::RAX, Mem::base(Reg::RDI, 999_999));
        a.mov_ri(Reg::RDX, 0);
        a.mov_ri(Reg::RCX, 1_000_000);
        a.unary(crate::x64::Unary::Div, Size::B64, Reg::RCX);
        a.mov_rr(Size::B64, Reg::RCX, Reg::RAX);
        win(a, "Sleep");
        a.bind(skip);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
        a.ret();
    }
}

/// Stack argument `n` (5th = 0) of the next Windows call.
pub(crate) fn stack_arg(n: i32) -> Mem {
    Mem::base(Reg::RSP, 32 + 8 * n)
}

/// `rax = min(rax, CHUNK)`. Clobbers r11.
pub(crate) fn clamp_chunk(a: &mut Asm) {
    a.mov_ri(Reg::R11, CHUNK as i64);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::R11);
    a.cmov(Cond::A, Size::B64, Reg::RAX, Reg::R11);
}

/// `r12 = to_os(path in rdi, star)`.
fn wide_path(a: &mut Asm, s: Sys, star: bool) {
    a.mov_ri(Reg::RSI, star as i64);
    a.call(s.to_os);
    a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
}

pub fn emit_windows(a: &mut Asm, rt: Runtime, s: Sys, strings: &mut Strings) {
    emit_common(a, rt, s);
    emit_windows_time(a, s);
    let empty = strings.get(a, "");
    // Frame: shadow space and up to four stack arguments, then two scratch slots.
    const FRAME: i32 = 80;
    let scratch = Mem::base(Reg::RSP, 64);

    // to_os: UTF-8 to UTF-16, optionally followed by `\*`.
    start(a, s.to_os);
    {
        enter(a, FRAME);
        let plain = a.new_label();
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.mov_rr(Size::B64, Reg::R14, Reg::RSI);
        a.load(Size::B64, Reg::R13, Mem::base(Reg::RBX, 8));
        a.lea(Reg::RDI, Mem::indexed(Reg::R13, Reg::R13, 1, 8));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.mov_ri(Reg::RCX, CP_UTF8);
        a.mov_ri(Reg::RDX, 0);
        a.lea(Reg::R8, Mem::base(Reg::RBX, 16));
        a.mov_rr(Size::B64, Reg::R9, Reg::R13);
        a.store(Size::B64, stack_arg(0), Reg::R12);
        a.store(Size::B64, stack_arg(1), Reg::R13);
        win(a, "MultiByteToWideChar");
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.jcc(Cond::E, plain);
        a.mov_ri(Reg::RCX, '\\' as i64);
        a.store(Size::B16, Mem::indexed(Reg::R12, Reg::RAX, 2, 0), Reg::RCX);
        a.mov_ri(Reg::RCX, '*' as i64);
        a.store(Size::B16, Mem::indexed(Reg::R12, Reg::RAX, 2, 2), Reg::RCX);
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 2);
        a.bind(plain);
        a.mov_ri(Reg::RCX, 0);
        a.store(Size::B16, Mem::indexed(Reg::R12, Reg::RAX, 2, 0), Reg::RCX);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
        leave(a, FRAME);
    }

    start(a, s.from_wide);
    {
        enter(a, FRAME);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        let convert = |a: &mut Asm, dst: Option<(Reg, Reg)>| {
            a.mov_ri(Reg::RCX, CP_UTF8);
            a.mov_ri(Reg::RDX, 0);
            a.mov_rr(Size::B64, Reg::R8, Reg::RBX);
            a.mov_ri(Reg::R9, -1);
            match dst {
                Some((buf, n)) => {
                    a.store(Size::B64, stack_arg(0), buf);
                    a.store(Size::B64, stack_arg(1), n);
                }
                None => {
                    a.store_imm(Size::B64, stack_arg(0), 0);
                    a.store_imm(Size::B64, stack_arg(1), 0);
                }
            }
            a.store_imm(Size::B64, stack_arg(2), 0);
            a.store_imm(Size::B64, stack_arg(3), 0);
            win(a, "WideCharToMultiByte");
        };
        // The size includes the terminating NUL.
        convert(a, None);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.lea(Reg::RDI, Mem::base(Reg::R12, 16));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::R13, 0), 1);
        a.lea(Reg::RAX, Mem::base(Reg::R12, -1));
        a.store(Size::B64, Mem::base(Reg::R13, 8), Reg::RAX);
        a.lea(Reg::R14, Mem::base(Reg::R13, 16));
        convert(a, Some((Reg::R14, Reg::R12)));
        a.mov_rr(Size::B64, Reg::RAX, Reg::R13);
        leave(a, FRAME);
    }

    start(a, s.status);
    {
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
        win(a, "GetLastError");
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
        let done = a.new_label();
        let map = |a: &mut Asm, code: i32, status: i64| {
            let next = a.new_label();
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, code);
            a.jcc(Cond::Ne, next);
            a.mov_ri(Reg::RAX, status);
            a.jmp(done);
            a.bind(next);
        };
        // FILE_NOT_FOUND, PATH_NOT_FOUND, ACCESS_DENIED, FILE_EXISTS, ALREADY_EXISTS.
        for (code, status) in [(2, 1), (3, 1), (5, 2), (80, 3), (183, 3)] {
            map(a, code, status);
        }
        a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1000);
        a.bind(done);
        a.ret();
    }

    // CreateFileW(r12, access, SHARE_ALL, null, disposition, normal, null) -> r13.
    let create_file = |a: &mut Asm, access: Reg, disposition: Reg| {
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.mov_rr(Size::B64, Reg::RDX, access);
        a.mov_ri(Reg::R8, SHARE_ALL);
        a.mov_ri(Reg::R9, 0);
        a.store(Size::B64, stack_arg(0), disposition);
        a.mov_ri(Reg::RAX, ATTRIBUTE_NORMAL);
        a.store(Size::B64, stack_arg(1), Reg::RAX);
        a.store_imm(Size::B64, stack_arg(2), 0);
        win(a, "CreateFileW");
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
    };
    let close = |a: &mut Asm| {
        a.mov_rr(Size::B64, Reg::RCX, Reg::R13);
        win(a, "CloseHandle");
    };

    start(a, s.read);
    {
        enter(a, FRAME);
        let (opened, sized, top, done, read_failed, handle_failed) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        wide_path(a, s, false);
        a.mov_ri(Reg::RAX, GENERIC_READ);
        a.mov_ri(Reg::R10, OPEN_EXISTING);
        create_file(a, Reg::RAX, Reg::R10);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R13, INVALID as i32);
        a.jcc(Cond::Ne, opened);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        free(a, rt, Reg::R12);
        a.lea(Reg::RAX, Mem::Label(empty));
        pair_rr(a, s, Reg::R14, Reg::RAX);
        leave(a, FRAME);
        a.bind(opened);
        free(a, rt, Reg::R12);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R13);
        a.lea(Reg::RDX, scratch);
        win(a, "GetFileSizeEx");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, sized);
        a.jmp(handle_failed);
        a.bind(sized);
        a.load(Size::B64, Reg::R14, scratch);
        a.lea(Reg::RDI, Mem::base(Reg::R14, 16));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
        a.store_imm(Size::B64, Mem::base(Reg::R15, 0), 1);
        a.mov_ri(Reg::RBX, 0);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RBX, Reg::R14);
        a.jcc(Cond::Ae, done);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
        a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RBX);
        clamp_chunk(a);
        a.mov_rr(Size::B64, Reg::R8, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R13);
        a.lea(Reg::RDX, Mem::indexed(Reg::R15, Reg::RBX, 1, 16));
        a.lea(Reg::R9, scratch);
        a.store_imm(Size::B64, scratch, 0);
        a.store_imm(Size::B64, stack_arg(0), 0);
        win(a, "ReadFile");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, read_failed);
        a.load(Size::B32, Reg::RAX, scratch);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, done);
        a.alu_rr(Alu::Add, Size::B64, Reg::RBX, Reg::RAX);
        a.jmp(top);
        a.bind(done);
        a.store(Size::B64, Mem::base(Reg::R15, 8), Reg::RBX);
        close(a);
        pair_ri(a, s, 0, Reg::R15);
        leave(a, FRAME);
        a.bind(read_failed);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        free(a, rt, Reg::R15);
        let report = a.new_label();
        a.jmp(report);
        a.bind(handle_failed);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.bind(report);
        close(a);
        a.lea(Reg::RAX, Mem::Label(empty));
        pair_rr(a, s, Reg::R14, Reg::RAX);
        leave(a, FRAME);
    }

    start(a, s.write);
    {
        enter(a, FRAME);
        let (opened, top, done, failed) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.mov_rr(Size::B64, Reg::RBX, Reg::RSI);
        a.mov_rr(Size::B64, Reg::R14, Reg::RDX);
        wide_path(a, s, false);
        a.mov_ri(Reg::RAX, GENERIC_WRITE);
        a.mov_ri(Reg::R10, CREATE_ALWAYS);
        a.mov_ri(Reg::RCX, FILE_APPEND_DATA);
        a.mov_ri(Reg::RDX, OPEN_ALWAYS);
        a.test_rr(Size::B64, Reg::R14, Reg::R14);
        a.cmov(Cond::Ne, Size::B64, Reg::RAX, Reg::RCX);
        a.cmov(Cond::Ne, Size::B64, Reg::R10, Reg::RDX);
        create_file(a, Reg::RAX, Reg::R10);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R13, INVALID as i32);
        a.jcc(Cond::Ne, opened);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        free(a, rt, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
        leave(a, FRAME);
        a.bind(opened);
        free(a, rt, Reg::R12);
        a.mov_ri(Reg::R15, 0);
        a.bind(top);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, 8));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::R15);
        a.jcc(Cond::Be, done);
        clamp_chunk(a);
        a.mov_rr(Size::B64, Reg::R8, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R13);
        a.lea(Reg::RDX, Mem::indexed(Reg::RBX, Reg::R15, 1, 16));
        a.lea(Reg::R9, scratch);
        a.store_imm(Size::B64, scratch, 0);
        a.store_imm(Size::B64, stack_arg(0), 0);
        win(a, "WriteFile");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, failed);
        a.load(Size::B32, Reg::RAX, scratch);
        a.alu_rr(Alu::Add, Size::B64, Reg::R15, Reg::RAX);
        a.jmp(top);
        a.bind(done);
        close(a);
        a.mov_ri(Reg::RAX, 0);
        leave(a, FRAME);
        a.bind(failed);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        close(a);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
        leave(a, FRAME);
    }

    // `r13 = GetFileAttributesW(r12)`, then `cmp r13, INVALID_ATTRIBUTES`.
    let attributes = |a: &mut Asm| {
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        win(a, "GetFileAttributesW");
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.mov_ri(Reg::R11, INVALID_ATTRIBUTES);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R13, Reg::R11);
    };

    start(a, s.exists);
    {
        enter(a, FRAME);
        wide_path(a, s, false);
        attributes(a);
        a.setcc(Cond::Ne, Reg::RBX);
        a.movzx_rr(Size::B8, Reg::RBX, Reg::RBX);
        free(a, rt, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        leave(a, FRAME);
    }

    start(a, s.remove);
    {
        enter(a, FRAME);
        let (failed, file, removed, done) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
        wide_path(a, s, false);
        attributes(a);
        a.jcc(Cond::E, failed);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.alu_ri(Alu::And, Size::B64, Reg::R13, ATTRIBUTE_DIRECTORY);
        a.jcc(Cond::E, file);
        win(a, "RemoveDirectoryW");
        a.jmp(removed);
        a.bind(file);
        win(a, "DeleteFileW");
        a.bind(removed);
        a.mov_ri(Reg::RBX, 0);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, done);
        a.bind(failed);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        a.bind(done);
        free(a, rt, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        leave(a, FRAME);
    }

    // create_dir: every prefix ending at a separator, then the whole path.
    start(a, s.create_dir);
    {
        enter(a, FRAME);
        let (top, cut, next, last, done) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        wide_path(a, s, false);
        let mkdir = |a: &mut Asm| {
            a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
            a.mov_ri(Reg::RDX, 0);
            win(a, "CreateDirectoryW");
        };
        a.mov_ri(Reg::RBX, 1);
        a.bind(top);
        a.load(Size::B16, Reg::R13, Mem::indexed(Reg::R12, Reg::RBX, 2, 0));
        a.test_rr(Size::B64, Reg::R13, Reg::R13);
        a.jcc(Cond::E, last);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R13, '/' as i32);
        a.jcc(Cond::E, cut);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R13, '\\' as i32);
        a.jcc(Cond::Ne, next);
        a.bind(cut);
        a.mov_ri(Reg::RAX, 0);
        a.store(Size::B16, Mem::indexed(Reg::R12, Reg::RBX, 2, 0), Reg::RAX);
        mkdir(a);
        a.store(Size::B16, Mem::indexed(Reg::R12, Reg::RBX, 2, 0), Reg::R13);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.jmp(top);
        a.bind(last);
        mkdir(a);
        a.mov_ri(Reg::RBX, 0);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, done);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        // An existing directory is success.
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RBX, 3);
        a.jcc(Cond::Ne, done);
        attributes(a);
        a.jcc(Cond::E, done);
        a.alu_ri(Alu::And, Size::B64, Reg::R13, ATTRIBUTE_DIRECTORY);
        a.jcc(Cond::E, done);
        a.mov_ri(Reg::RBX, 0);
        a.bind(done);
        free(a, rt, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RBX);
        leave(a, FRAME);
    }

    // list_dir: FindFirstFileW / FindNextFileW over `path\*`.
    start(a, s.list_dir);
    {
        // WIN32_FIND_DATAW (592 bytes, the name at 44) above the call frame.
        const DATA: i32 = FRAME;
        const LIST_FRAME: i32 = FRAME + 608;
        enter(a, LIST_FRAME);
        let (found, top, skip) = (a.new_label(), a.new_label(), a.new_label());
        wide_path(a, s, true);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, DATA));
        win(a, "FindFirstFileW");
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R13, INVALID as i32);
        a.jcc(Cond::Ne, found);
        a.call(s.status);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        free(a, rt, Reg::R12);
        a.call(s.empty_list);
        pair_rr(a, s, Reg::RBX, Reg::RAX);
        leave(a, LIST_FRAME);
        a.bind(found);
        free(a, rt, Reg::R12);
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.bind(top);
        a.lea(Reg::RDI, Mem::base(Reg::RSP, DATA + 44));
        skip_dots(a, Reg::RDI, 2, skip);
        a.call(s.from_wide);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R14);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
        a.call(s.append);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.bind(skip);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R13);
        a.lea(Reg::RDX, Mem::base(Reg::RSP, DATA));
        win(a, "FindNextFileW");
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::Ne, top);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R13);
        win(a, "FindClose");
        pair_ri(a, s, 0, Reg::R14);
        leave(a, LIST_FRAME);
    }

    // args: split GetCommandLineW like the Microsoft C runtime, skipping the program name.
    start(a, s.args);
    {
        enter(a, FRAME);
        // rbx: cursor, r12: output buffer, r13: output cursor, r14: list, r15: inside quotes.
        let (name_end, quoted_name, arg, scan, end_arg, slashes, quote, plain, done) =
            (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        let ch = |a: &mut Asm, r: Reg, at: i32| a.load(Size::B16, r, Mem::base(Reg::RBX, at));
        let emit = |a: &mut Asm, r: Reg| {
            a.store(Size::B16, Mem::base(Reg::R13, 0), r);
            a.alu_ri(Alu::Add, Size::B64, Reg::R13, 2);
        };
        let is_blank = |a: &mut Asm, r: Reg, yes: Label| {
            a.alu_ri(Alu::Cmp, Size::B64, r, ' ' as i32);
            a.jcc(Cond::E, yes);
            a.alu_ri(Alu::Cmp, Size::B64, r, '\t' as i32);
            a.jcc(Cond::E, yes);
        };
        win(a, "GetCommandLineW");
        a.mov_rr(Size::B64, Reg::RBX, Reg::RAX);
        // Output buffer: as long as the command line.
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        let (len_top, len_done) = (a.new_label(), a.new_label());
        a.mov_ri(Reg::RSI, 0);
        a.bind(len_top);
        a.load(Size::B16, Reg::RAX, Mem::indexed(Reg::RDI, Reg::RSI, 2, 0));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, len_done);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSI, 1);
        a.jmp(len_top);
        a.bind(len_done);
        a.lea(Reg::RDI, Mem::indexed(Reg::RSI, Reg::RSI, 1, 2));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        a.call(s.empty_list);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        // Program name: up to the closing quote, or to the first blank.
        ch(a, Reg::RAX, 0);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '"' as i32);
        a.jcc(Cond::E, quoted_name);
        let bare = a.new_label();
        a.bind(bare);
        ch(a, Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, name_end);
        is_blank(a, Reg::RAX, name_end);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
        a.jmp(bare);
        a.bind(quoted_name);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
        let close_quote = a.new_label();
        ch(a, Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, name_end);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '"' as i32);
        a.jcc(Cond::Ne, quoted_name);
        a.bind(close_quote);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
        a.bind(name_end);
        // Arguments.
        a.bind(arg);
        let skip_blank = a.new_label();
        ch(a, Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, done);
        let not_blank = a.new_label();
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, ' ' as i32);
        a.jcc(Cond::E, skip_blank);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '\t' as i32);
        a.jcc(Cond::Ne, not_blank);
        a.bind(skip_blank);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
        a.jmp(arg);
        a.bind(not_blank);
        a.mov_rr(Size::B64, Reg::R13, Reg::R12);
        a.mov_ri(Reg::R15, 0);
        a.bind(scan);
        ch(a, Reg::RAX, 0);
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, end_arg);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '\\' as i32);
        a.jcc(Cond::E, slashes);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '"' as i32);
        a.jcc(Cond::E, quote);
        a.test_rr(Size::B64, Reg::R15, Reg::R15);
        a.jcc(Cond::Ne, plain);
        is_blank(a, Reg::RAX, end_arg);
        a.bind(plain);
        emit(a, Reg::RAX);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
        a.jmp(scan);
        // n backslashes: before a quote, n / 2 of them and, for odd n, a literal quote.
        a.bind(slashes);
        {
            let (count, counted, half, half_done, literal, all, all_done) =
                (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
            a.mov_ri(Reg::RCX, 0);
            a.bind(count);
            ch(a, Reg::RAX, 0);
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '\\' as i32);
            a.jcc(Cond::Ne, counted);
            a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
            a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
            a.jmp(count);
            a.bind(counted);
            a.mov_ri(Reg::RDX, '\\' as i64);
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '"' as i32);
            a.jcc(Cond::Ne, all);
            a.mov_rr(Size::B64, Reg::R8, Reg::RCX);
            a.shift_ri(crate::x64::Shift::Shr, Size::B64, Reg::R8, 1);
            a.bind(half);
            a.test_rr(Size::B64, Reg::R8, Reg::R8);
            a.jcc(Cond::E, half_done);
            emit(a, Reg::RDX);
            a.alu_ri(Alu::Sub, Size::B64, Reg::R8, 1);
            a.jmp(half);
            a.bind(half_done);
            a.alu_ri(Alu::And, Size::B64, Reg::RCX, 1);
            a.jcc(Cond::E, scan);
            a.bind(literal);
            a.mov_ri(Reg::RAX, '"' as i64);
            emit(a, Reg::RAX);
            a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
            a.jmp(scan);
            a.bind(all);
            a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
            a.jcc(Cond::E, all_done);
            emit(a, Reg::RDX);
            a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
            a.jmp(all);
            a.bind(all_done);
            a.jmp(scan);
        }
        // A quote toggles quoting; `""` inside quotes is a literal quote.
        a.bind(quote);
        {
            let toggle = a.new_label();
            a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
            a.test_rr(Size::B64, Reg::R15, Reg::R15);
            a.jcc(Cond::E, toggle);
            ch(a, Reg::RAX, 0);
            a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, '"' as i32);
            a.jcc(Cond::Ne, toggle);
            emit(a, Reg::RAX);
            a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 2);
            a.jmp(scan);
            a.bind(toggle);
            a.alu_ri(Alu::Xor, Size::B64, Reg::R15, 1);
            a.jmp(scan);
        }
        a.bind(end_arg);
        a.mov_ri(Reg::RAX, 0);
        a.store(Size::B16, Mem::base(Reg::R13, 0), Reg::RAX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(s.from_wide);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R14);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
        a.call(s.append);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.jmp(arg);
        a.bind(done);
        free(a, rt, Reg::R12);
        a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
        leave(a, FRAME);
    }

    start(a, s.env_get);
    {
        enter(a, FRAME);
        let missing = a.new_label();
        wide_path(a, s, false);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.mov_ri(Reg::RDX, 0);
        a.mov_ri(Reg::R8, 0);
        win(a, "GetEnvironmentVariableW");
        a.mov_rr(Size::B64, Reg::R13, Reg::RAX);
        a.test_rr(Size::B64, Reg::R13, Reg::R13);
        a.jcc(Cond::E, missing);
        a.lea(Reg::RDI, Mem::indexed(Reg::R13, Reg::R13, 1, 0));
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
        a.mov_rr(Size::B64, Reg::RCX, Reg::R12);
        a.mov_rr(Size::B64, Reg::RDX, Reg::R14);
        a.mov_rr(Size::B64, Reg::R8, Reg::R13);
        win(a, "GetEnvironmentVariableW");
        a.mov_rr(Size::B64, Reg::RDI, Reg::R14);
        a.call(s.from_wide);
        a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
        free(a, rt, Reg::R14);
        free(a, rt, Reg::R12);
        pair_ri(a, s, 1, Reg::R15);
        leave(a, FRAME);
        a.bind(missing);
        free(a, rt, Reg::R12);
        a.lea(Reg::RAX, Mem::Label(empty));
        pair_ri(a, s, 0, Reg::RAX);
        leave(a, FRAME);
    }
}
