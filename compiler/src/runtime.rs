//! Runtime routines emitted into every executable: entry point, output,
//! traps, and the memory allocator.
//!
//! The routines are called with the System V convention used by Siqod code
//! and may clobber only caller-saved registers.
//!
//! Linux needs no libc: the routines issue system calls directly, and the
//! allocator serves small blocks from size-class free lists carved out of
//! 1 MiB `mmap` chunks; large blocks are mapped individually.
//!
//! On Windows the routines bridge to the Windows x64 convention (arguments in
//! rcx, rdx, r8, r9, 32 bytes of shadow space, 16-byte alignment at calls) and
//! allocate from the process heap. Windows API functions preserve rbx, rbp,
//! rdi, rsi and r12-r15, a superset of what System V callers expect.

use crate::codegen::{Runtime, Strings};
use crate::x64::{Alu, Asm, Cond, Label, Mem, Reg, Shift, Size};

/// Exit code of a program stopped by a trap.
pub const TRAP_EXIT: i64 = 101;
/// Exit code when `--check-leaks` finds live objects at exit.
pub const LEAK_EXIT: i64 = 102;

/// Writable data used by the runtime (offsets into the data section).
pub mod data {
    /// Number of live heap blocks.
    pub const LIVE: u32 = 0;
    /// Linux: free-list heads for the size classes 16, 32, ..., 2048 bytes.
    pub const FREE_LISTS: u32 = 8;
    pub const CLASSES: u32 = 8;
    /// Linux: bump pointer and end of the current chunk.
    pub const CHUNK_PTR: u32 = FREE_LISTS + 8 * CLASSES;
    pub const CHUNK_END: u32 = CHUNK_PTR + 8;
    pub const SIZE: u32 = CHUNK_END + 8;
}

/// Options that change the emitted runtime.
#[derive(Clone, Copy, Debug, Default)]
pub struct RuntimeOptions {
    /// Report objects still alive at exit and exit with `LEAK_EXIT`.
    pub check_leaks: bool,
}

fn bump_live(a: &mut Asm, delta: i32) {
    a.load(Size::B64, Reg::R11, Mem::data(data::LIVE));
    a.alu_ri(Alu::Add, Size::B64, Reg::R11, delta);
    a.store(Size::B64, Mem::data(data::LIVE), Reg::R11);
}

// ------------------------------------------------------------ Windows

/// Imported functions, all from kernel32.dll. Index = relocation symbol.
pub const WINDOWS_IMPORTS: &[&str] = &["ExitProcess", "GetStdHandle", "WriteFile", "GetProcessHeap", "HeapAlloc", "HeapFree"];
const EXIT_PROCESS: u32 = 0;
const GET_STD_HANDLE: u32 = 1;
const WRITE_FILE: u32 = 2;
const GET_PROCESS_HEAP: u32 = 3;
const HEAP_ALLOC: u32 = 4;
const HEAP_FREE: u32 = 5;

const STDOUT: i64 = -11;
const STDERR: i64 = -12;

/// Stack frame of the output routines: 32 bytes of shadow space, the 5th
/// argument of `WriteFile` at +32, its `written` counter at +40, the handle at +48.
const FRAME: i32 = 56;

/// `WriteFile(handle at [rsp+48], str.bytes, str.len, &written, null)` for the
/// string object whose address is in `ptr`.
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

/// Emit the Windows entry point and runtime routines; returns the entry label.
pub fn emit_windows(a: &mut Asm, main: Label, rt: Runtime, strings: &mut Strings, opts: RuntimeOptions) -> Label {
    let newline = strings.get(a, "\n");
    let prefix = strings.get(a, "error: ");
    let leaked = strings.get(a, "memory leaked: objects are still alive at exit");
    let oom = strings.get(a, "out of memory");

    // Entry: called like a function, so rsp is 8 mod 16.
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
    a.call(main);
    if opts.check_leaks {
        let ok = a.new_label();
        a.load(Size::B64, Reg::RAX, Mem::data(data::LIVE));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, ok);
        a.lea(Reg::RDI, Mem::Label(leaked));
        a.mov_ri(Reg::RSI, LEAK_EXIT);
        a.call(rt.trap_code);
        a.bind(ok);
    }
    a.mov_ri(Reg::RCX, 0);
    a.call_m(Mem::Sym(EXIT_PROCESS));
    a.int3();

    // print(rdi: Str): the text and a newline on stdout.
    a.align(16, 0xCC);
    a.bind(rt.print);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, FRAME);
    std_handle(a, STDOUT);
    write_str(a, Reg::RDI);
    a.lea(Reg::RAX, Mem::Label(newline));
    write_str(a, Reg::RAX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, FRAME);
    a.ret();

    // trap(rdi: Str): "error: <message>" on stderr, exit with TRAP_EXIT.
    a.align(16, 0xCC);
    a.bind(rt.trap);
    a.mov_ri(Reg::RSI, TRAP_EXIT);
    // trap_code(rdi: Str, rsi: exit code)
    a.bind(rt.trap_code);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 64);
    std_handle(a, STDERR);
    a.lea(Reg::RAX, Mem::Label(prefix));
    write_str(a, Reg::RAX);
    write_str(a, Reg::RDI);
    a.lea(Reg::RAX, Mem::Label(newline));
    write_str(a, Reg::RAX);
    a.mov_rr(Size::B64, Reg::RCX, Reg::RSI);
    a.call_m(Mem::Sym(EXIT_PROCESS));
    a.int3();

    // alloc(rdi: size) -> rax: 16-byte aligned block, or trap.
    a.align(16, 0xCC);
    a.bind(rt.alloc);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
    a.call_m(Mem::Sym(GET_PROCESS_HEAP));
    a.mov_rr(Size::B64, Reg::RCX, Reg::RAX);
    a.mov_ri(Reg::RDX, 0);
    a.mov_rr(Size::B64, Reg::R8, Reg::RDI);
    a.call_m(Mem::Sym(HEAP_ALLOC));
    let fail = a.new_label();
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, fail);
    bump_live(a, 1);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
    a.ret();
    a.bind(fail);
    a.lea(Reg::RDI, Mem::Label(oom));
    a.call(rt.trap);

    // free(rdi: block)
    a.align(16, 0xCC);
    a.bind(rt.free);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
    a.call_m(Mem::Sym(GET_PROCESS_HEAP));
    a.mov_rr(Size::B64, Reg::RCX, Reg::RAX);
    a.mov_ri(Reg::RDX, 0);
    a.mov_rr(Size::B64, Reg::R8, Reg::RDI);
    a.call_m(Mem::Sym(HEAP_FREE));
    bump_live(a, -1);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
    a.ret();
    entry
}

// ------------------------------------------------------------ Linux

const SYS_WRITE: i64 = 1;
const SYS_MMAP: i64 = 9;
const SYS_MUNMAP: i64 = 11;
const SYS_EXIT_GROUP: i64 = 231;
const CHUNK: i64 = 1 << 20;
/// Blocks start with a 16-byte header: size class (or `LARGE`) and, for large
/// blocks, the mapping size; free blocks keep the free-list link in the second word.
const LARGE: i64 = 0xFF;

/// Write every byte of the string object at `ptr` to file descriptor `fd`,
/// retrying short writes. Clobbers rax, rcx, rdx, rsi, rdi, r8, r9, r11.
fn linux_write_all(a: &mut Asm, fd: i64, ptr: Reg) {
    let top = a.new_label();
    let done = a.new_label();
    a.lea(Reg::R8, Mem::base(ptr, 16));
    a.load(Size::B64, Reg::R9, Mem::base(ptr, 8));
    a.bind(top);
    a.test_rr(Size::B64, Reg::R9, Reg::R9);
    a.jcc(Cond::Le, done);
    a.mov_ri(Reg::RAX, SYS_WRITE);
    a.mov_ri(Reg::RDI, fd);
    a.mov_rr(Size::B64, Reg::RSI, Reg::R8);
    a.mov_rr(Size::B64, Reg::RDX, Reg::R9);
    a.syscall();
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Le, done);
    a.alu_rr(Alu::Add, Size::B64, Reg::R8, Reg::RAX);
    a.alu_rr(Alu::Sub, Size::B64, Reg::R9, Reg::RAX);
    a.jmp(top);
    a.bind(done);
}

/// `rax = mmap(0, rsi, READ|WRITE, PRIVATE|ANONYMOUS, -1, 0)`; jumps to `fail` on error.
fn linux_mmap(a: &mut Asm, fail: Label) {
    a.mov_ri(Reg::RDI, 0);
    a.mov_ri(Reg::RDX, 3);
    a.mov_ri(Reg::R10, 0x22);
    a.mov_ri(Reg::R8, -1);
    a.mov_ri(Reg::R9, 0);
    a.mov_ri(Reg::RAX, SYS_MMAP);
    a.syscall();
    // Errors are returned as -4095..-1.
    a.mov_ri(Reg::R11, -4096);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::R11);
    a.jcc(Cond::A, fail);
}

/// Emit the Linux entry point and runtime routines; returns the entry label.
pub fn emit_linux(a: &mut Asm, main: Label, rt: Runtime, strings: &mut Strings, opts: RuntimeOptions) -> Label {
    let newline = strings.get(a, "\n");
    let prefix = strings.get(a, "error: ");
    let leaked = strings.get(a, "memory leaked: objects are still alive at exit");
    let oom = strings.get(a, "out of memory");

    // Entry: the kernel starts us with rsp 16-byte aligned (not via a call).
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    a.call(main);
    if opts.check_leaks {
        let ok = a.new_label();
        a.load(Size::B64, Reg::RAX, Mem::data(data::LIVE));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::E, ok);
        a.lea(Reg::RDI, Mem::Label(leaked));
        a.mov_ri(Reg::RSI, LEAK_EXIT);
        a.call(rt.trap_code);
        a.bind(ok);
    }
    a.mov_ri(Reg::RDI, 0);
    a.mov_ri(Reg::RAX, SYS_EXIT_GROUP);
    a.syscall();
    a.int3();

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

    // trap(rdi: Str) / trap_code(rdi: Str, rsi: exit code)
    a.align(16, 0xCC);
    a.bind(rt.trap);
    a.mov_ri(Reg::RSI, TRAP_EXIT);
    a.bind(rt.trap_code);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
    a.lea(Reg::R10, Mem::Label(prefix));
    linux_write_all(a, 2, Reg::R10);
    linux_write_all(a, 2, Reg::RBX);
    a.lea(Reg::R10, Mem::Label(newline));
    linux_write_all(a, 2, Reg::R10);
    a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
    a.mov_ri(Reg::RAX, SYS_EXIT_GROUP);
    a.syscall();
    a.int3();

    // alloc(rdi: size) -> rax
    a.align(16, 0xCC);
    a.bind(rt.alloc);
    let fail = a.new_label();
    let large = a.new_label();
    let found = a.new_label();
    let class_loop = a.new_label();
    let bump = a.new_label();
    let have = a.new_label();
    a.lea(Reg::RAX, Mem::base(Reg::RDI, 16)); // block size with header
    a.mov_ri(Reg::RCX, 0);
    a.mov_ri(Reg::RDX, 16);
    a.bind(class_loop);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RAX);
    a.jcc(Cond::Ae, found);
    a.shift_ri(Shift::Shl, Size::B64, Reg::RDX, 1);
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, data::CLASSES as i32);
    a.jcc(Cond::B, class_loop);
    a.jmp(large);
    // Small block of class rcx and size rdx: pop the free list, or bump-allocate.
    a.bind(found);
    a.lea(Reg::R8, Mem::data(data::FREE_LISTS));
    a.load(Size::B64, Reg::RAX, Mem::indexed(Reg::R8, Reg::RCX, 8, 0));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, bump);
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RAX, 8));
    a.store(Size::B64, Mem::indexed(Reg::R8, Reg::RCX, 8, 0), Reg::R9);
    a.jmp(have);
    a.bind(bump);
    let refill = a.new_label();
    a.load(Size::B64, Reg::RAX, Mem::data(data::CHUNK_PTR));
    a.lea(Reg::R10, Mem::indexed(Reg::RAX, Reg::RDX, 1, 0));
    a.load(Size::B64, Reg::R9, Mem::data(data::CHUNK_END));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, refill);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::R10, Reg::R9);
    a.jcc(Cond::A, refill);
    a.store(Size::B64, Mem::data(data::CHUNK_PTR), Reg::R10);
    a.jmp(have);
    a.bind(refill);
    // The rest of the old chunk is abandoned; small blocks never span chunks.
    a.push(Reg::RCX);
    a.push(Reg::RDX);
    a.mov_ri(Reg::RSI, CHUNK);
    linux_mmap(a, fail);
    a.pop(Reg::RDX);
    a.pop(Reg::RCX);
    a.store(Size::B64, Mem::data(data::CHUNK_PTR), Reg::RAX);
    a.mov_ri(Reg::R9, CHUNK);
    a.alu_rr(Alu::Add, Size::B64, Reg::R9, Reg::RAX);
    a.store(Size::B64, Mem::data(data::CHUNK_END), Reg::R9);
    a.jmp(bump);
    a.bind(have);
    a.store(Size::B64, Mem::base(Reg::RAX, 0), Reg::RCX);
    bump_live(a, 1);
    a.lea(Reg::RAX, Mem::base(Reg::RAX, 16));
    a.ret();
    // Large block: its own mapping.
    a.bind(large);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RAX);
    a.push(Reg::RSI);
    linux_mmap(a, fail);
    a.pop(Reg::RSI);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), LARGE as i32);
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RSI);
    bump_live(a, 1);
    a.lea(Reg::RAX, Mem::base(Reg::RAX, 16));
    a.ret();
    a.bind(fail);
    a.lea(Reg::RDI, Mem::Label(oom));
    a.call(rt.trap);

    // free(rdi: block)
    a.align(16, 0xCC);
    a.bind(rt.free);
    let free_large = a.new_label();
    a.lea(Reg::RAX, Mem::base(Reg::RDI, -16));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RAX, 0));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, LARGE as i32);
    a.jcc(Cond::E, free_large);
    a.lea(Reg::R8, Mem::data(data::FREE_LISTS));
    a.load(Size::B64, Reg::R9, Mem::indexed(Reg::R8, Reg::RCX, 8, 0));
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::R9);
    a.store(Size::B64, Mem::indexed(Reg::R8, Reg::RCX, 8, 0), Reg::RAX);
    bump_live(a, -1);
    a.ret();
    a.bind(free_large);
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RAX, 8));
    a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
    a.mov_ri(Reg::RAX, SYS_MUNMAP);
    a.syscall();
    bump_live(a, -1);
    a.ret();
    entry
}

#[cfg(all(test, target_arch = "x86_64", any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use crate::x64::{Alu, Cond, Mem, Reg, Size};

    /// Link a program whose `main` is written by `body`, with leak checking, run it,
    /// and return (exit code, stderr).
    fn run_asm(name: &str, body: impl FnOnce(&mut Asm, Runtime, &mut Strings)) -> (i32, String) {
        let mut a = Asm::new();
        let rt = Runtime { print: a.new_label(), trap: a.new_label(), trap_code: a.new_label(), alloc: a.new_label(), free: a.new_label() };
        let mut strings = Strings::default();
        let main = a.new_label();
        a.bind(main);
        body(&mut a, rt, &mut strings);
        let opts = RuntimeOptions { check_leaks: true };
        #[cfg(windows)]
        let entry = emit_windows(&mut a, main, rt, &mut strings, opts);
        #[cfg(target_os = "linux")]
        let entry = emit_linux(&mut a, main, rt, &mut strings, opts);
        strings.emit(&mut a);
        a.finish().unwrap();
        let entry = a.label_pos(entry).unwrap();
        #[cfg(windows)]
        let bytes = crate::pe::link(&crate::pe::Image {
            code: &a.code,
            relocs: &a.relocs,
            entry,
            imports: &[("kernel32.dll", WINDOWS_IMPORTS.to_vec())],
            data_size: data::SIZE,
        })
        .unwrap();
        #[cfg(target_os = "linux")]
        let bytes = crate::elf::link(&a.code, entry, &a.relocs, data::SIZE).unwrap();
        let dir = std::env::temp_dir().join("siqod-runtime-tests");
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join(format!("{name}-{}.exe", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let out = std::process::Command::new(&path).output().unwrap();
        let _ = std::fs::remove_file(&path);
        (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stderr).into_owned())
    }

    const N: i32 = 2000;

    /// Allocate N blocks of sizes 1..2296 (small classes and large blocks),
    /// tag each, verify all tags, free everything; twice, so the second round
    /// reuses free lists.
    fn stress(a: &mut Asm, rt: Runtime, strings: &mut Strings) {
        let bad = strings.get(a, "allocator returned overlapping blocks");
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.push(Reg::R13);
        a.mov_ri(Reg::R13, 2);
        let round = a.new_label();
        a.bind(round);
        a.mov_ri(Reg::RDI, (N * 8) as i64);
        a.call(rt.alloc);
        a.mov_rr(Size::B64, Reg::R12, Reg::RAX);
        // Allocate and tag.
        a.mov_ri(Reg::RBX, 0);
        let l1 = a.new_label();
        a.bind(l1);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.alu_ri(Alu::And, Size::B64, Reg::RDI, 255);
        a.imul_rri(Size::B64, Reg::RDI, Reg::RDI, 9);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 8);
        a.call(rt.alloc);
        a.store(Size::B64, Mem::indexed(Reg::R12, Reg::RBX, 8, 0), Reg::RAX);
        a.store(Size::B64, Mem::base(Reg::RAX, 0), Reg::RBX);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RBX, N);
        a.jcc(Cond::B, l1);
        // Verify tags: blocks must not overlap.
        a.mov_ri(Reg::RBX, 0);
        let l2 = a.new_label();
        let fail = a.new_label();
        a.bind(l2);
        a.load(Size::B64, Reg::RAX, Mem::indexed(Reg::R12, Reg::RBX, 8, 0));
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RAX, 0));
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RBX);
        a.jcc(Cond::Ne, fail);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RBX, N);
        a.jcc(Cond::B, l2);
        // Free everything.
        a.mov_ri(Reg::RBX, 0);
        let l3 = a.new_label();
        a.bind(l3);
        a.load(Size::B64, Reg::RDI, Mem::indexed(Reg::R12, Reg::RBX, 8, 0));
        a.call(rt.free);
        a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 1);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RBX, N);
        a.jcc(Cond::B, l3);
        a.mov_rr(Size::B64, Reg::RDI, Reg::R12);
        a.call(rt.free);
        a.alu_ri(Alu::Sub, Size::B64, Reg::R13, 1);
        a.jcc(Cond::Ne, round);
        a.pop(Reg::R13);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
        a.bind(fail);
        a.lea(Reg::RDI, Mem::Label(bad));
        a.call(rt.trap);
    }

    #[test]
    fn allocator_stress_without_leaks() {
        let (code, err) = run_asm("alloc-stress", stress);
        assert_eq!((code, err.as_str()), (0, ""));
    }

    #[test]
    fn leak_check_reports_live_objects() {
        let (code, err) = run_asm("alloc-leak", |a, rt, _| {
            a.push(Reg::RBX);
            a.mov_ri(Reg::RDI, 24);
            a.call(rt.alloc);
            a.pop(Reg::RBX);
            a.ret();
        });
        assert_eq!(code, LEAK_EXIT as i32);
        assert_eq!(err.trim(), "error: memory leaked: objects are still alive at exit");
    }
}
