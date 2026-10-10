//! Runtime routines emitted into every executable.
//!
//! Linux needs no libc: the routines issue `write` and `exit_group` system
//! calls directly.
//!
//! On Windows, Siqod code uses the System V calling convention internally;
//! the stubs bridge to the Windows x64 convention (arguments in rcx, rdx, r8, r9, 32
//! bytes of shadow space, 16-byte stack alignment at calls). Windows API
//! functions preserve rbx, rbp, rdi, rsi and r12-r15, a superset of what
//! System V callers expect, so the stubs only need to keep the stack aligned.

use crate::codegen::{Runtime, Strings};
use crate::x64::{Asm, Label, Mem, Reg, Size};

/// Imported functions, all from kernel32.dll. Index = relocation symbol.
pub const WINDOWS_IMPORTS: &[&str] = &["ExitProcess", "GetStdHandle", "WriteFile"];
const EXIT_PROCESS: u32 = 0;
const GET_STD_HANDLE: u32 = 1;
const WRITE_FILE: u32 = 2;

const STDOUT: i64 = -11;
const STDERR: i64 = -12;
/// Exit code of a program stopped by a trap.
pub const TRAP_EXIT: i64 = 101;

/// Stack frame used by the stubs: 32 bytes of shadow space, the 5th argument
/// of `WriteFile` at +32, its `written` counter at +40, the handle at +48.
const FRAME: i32 = 56;

/// `WriteFile(handle at [rsp+48], str.bytes, str.len, &written, null)` for the
/// string object whose address is in `ptr` (clobbered).
fn write_str(a: &mut Asm, ptr: Reg) {
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 48));
    a.lea(Reg::RDX, Mem::base(ptr, 16));
    a.load(Size::B64, Reg::R8, Mem::base(ptr, 8));
    a.lea(Reg::R9, Mem::base(Reg::RSP, 40));
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 32), 0);
    a.call_m(Mem::Sym(WRITE_FILE));
}

fn std_handle(a: &mut Asm, which: i64) {
    a.mov_ri(Reg::RCX, which);
    a.call_m(Mem::Sym(GET_STD_HANDLE));
    a.store(Size::B64, Mem::base(Reg::RSP, 48), Reg::RAX);
}

/// Emit the entry point and runtime routines; returns the entry label.
pub fn emit_windows(a: &mut Asm, main: Label, rt: Runtime, strings: &mut Strings) -> Label {
    let newline = strings.get(a, "\n");
    let prefix = strings.get(a, "error: ");

    // Entry: called like a function, so rsp is 8 mod 16.
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    a.alu_ri(crate::x64::Alu::Sub, Size::B64, Reg::RSP, 40);
    a.call(main);
    a.mov_ri(Reg::RCX, 0);
    a.call_m(Mem::Sym(EXIT_PROCESS));
    a.int3();

    // print(rdi: Str): the text and a newline on stdout.
    a.align(16, 0xCC);
    a.bind(rt.print);
    a.alu_ri(crate::x64::Alu::Sub, Size::B64, Reg::RSP, FRAME);
    std_handle(a, STDOUT);
    write_str(a, Reg::RDI);
    a.lea(Reg::RAX, Mem::Label(newline));
    write_str(a, Reg::RAX);
    a.alu_ri(crate::x64::Alu::Add, Size::B64, Reg::RSP, FRAME);
    a.ret();

    // trap(rdi: Str): "error: <message>" on stderr, then exit with TRAP_EXIT.
    a.align(16, 0xCC);
    a.bind(rt.trap);
    a.alu_ri(crate::x64::Alu::Sub, Size::B64, Reg::RSP, FRAME);
    std_handle(a, STDERR);
    a.lea(Reg::RAX, Mem::Label(prefix));
    write_str(a, Reg::RAX);
    write_str(a, Reg::RDI);
    a.lea(Reg::RAX, Mem::Label(newline));
    write_str(a, Reg::RAX);
    a.mov_ri(Reg::RCX, TRAP_EXIT);
    a.call_m(Mem::Sym(EXIT_PROCESS));
    a.int3();
    entry
}

const SYS_WRITE: i64 = 1;
const SYS_EXIT_GROUP: i64 = 231;

/// Write every byte of the string object at `ptr` to file descriptor `fd`,
/// retrying short writes. Clobbers rax, rcx, rdx, rsi, rdi, r8, r9, r11.
fn linux_write_all(a: &mut Asm, fd: i64, ptr: Reg) {
    let top = a.new_label();
    let done = a.new_label();
    a.lea(Reg::R8, Mem::base(ptr, 16));
    a.load(Size::B64, Reg::R9, Mem::base(ptr, 8));
    a.bind(top);
    a.test_rr(Size::B64, Reg::R9, Reg::R9);
    a.jcc(crate::x64::Cond::Le, done);
    a.mov_ri(Reg::RAX, SYS_WRITE);
    a.mov_ri(Reg::RDI, fd);
    a.mov_rr(Size::B64, Reg::RSI, Reg::R8);
    a.mov_rr(Size::B64, Reg::RDX, Reg::R9);
    a.syscall();
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(crate::x64::Cond::Le, done);
    a.alu_rr(crate::x64::Alu::Add, Size::B64, Reg::R8, Reg::RAX);
    a.alu_rr(crate::x64::Alu::Sub, Size::B64, Reg::R9, Reg::RAX);
    a.jmp(top);
    a.bind(done);
}

fn linux_exit(a: &mut Asm, code: i64) {
    a.mov_ri(Reg::RDI, code);
    a.mov_ri(Reg::RAX, SYS_EXIT_GROUP);
    a.syscall();
    a.int3();
}

/// Emit the Linux entry point and runtime routines; returns the entry label.
pub fn emit_linux(a: &mut Asm, main: Label, rt: Runtime, strings: &mut Strings) -> Label {
    let newline = strings.get(a, "\n");
    let prefix = strings.get(a, "error: ");

    // Entry: the kernel starts us with rsp 16-byte aligned (not via a call).
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    a.alu_ri(crate::x64::Alu::And, Size::B64, Reg::RSP, -16);
    a.call(main);
    linux_exit(a, 0);

    // print(rdi: Str)
    a.align(16, 0xCC);
    a.bind(rt.print);
    a.push(Reg::RBX);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    linux_write_all(a, 1, Reg::RBX);
    a.lea(Reg::RBX, Mem::Label(newline));
    linux_write_all(a, 1, Reg::RBX);
    a.pop(Reg::RBX);
    a.ret();

    // trap(rdi: Str)
    a.align(16, 0xCC);
    a.bind(rt.trap);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.lea(Reg::R10, Mem::Label(prefix));
    linux_write_all(a, 2, Reg::R10);
    linux_write_all(a, 2, Reg::RBX);
    a.lea(Reg::R10, Mem::Label(newline));
    linux_write_all(a, 2, Reg::R10);
    linux_exit(a, TRAP_EXIT);
    entry
}
