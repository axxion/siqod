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
//!
//! macOS (AArch64) runs the Linux routines translated by the assembler, with
//! system calls made through libSystem by a shim (`emit_macos`).

use crate::codegen::{Runtime, Strings};
use crate::x64::{Alu, Asm, Cond, Label, Mem, Reg, Shift, Size, Unary};

/// Exit code of a program stopped by a trap.
pub const TRAP_EXIT: i64 = 101;
/// Exit code when `--check-leaks` finds live objects at exit.
pub const LEAK_EXIT: i64 = 102;

/// Writable data used by the runtime (offsets into the data section).
pub mod data {
    /// Number of live heap blocks.
    pub const LIVE: u32 = 0;
    /// Linux: free-list heads for the size classes 16, 32, ..., 65536 bytes.
    pub const FREE_LISTS: u32 = 8;
    pub const CLASSES: u32 = 13;
    /// Linux: bump pointer and end of the current chunk.
    pub const CHUNK_PTR: u32 = FREE_LISTS + 8 * CLASSES;
    pub const CHUNK_END: u32 = CHUNK_PTR + 8;
    /// Linux: the initial stack pointer (argc, argv, envp).
    pub const START: u32 = CHUNK_END + 8;
    /// Windows, macOS: bytes obtained from the system so far (chunks and large blocks).
    pub const HEAP_BYTES: u32 = START + 8;
    /// macOS: the directory stream `getdents64` reads.
    pub const DIR: u32 = HEAP_BYTES + 8;
    pub const SIZE: u32 = DIR + 8;
}

/// Options that change the emitted runtime.
#[derive(Clone, Copy, Debug, Default)]
pub struct RuntimeOptions {
    /// Report objects still alive at exit and exit with `LEAK_EXIT`.
    pub check_leaks: bool,
    /// Add debug information for debuggers (`siq build -g`; not loaded, so the program is the same).
    pub debug: bool,
}

fn bump_live(a: &mut Asm, delta: i32) {
    a.load(Size::B64, Reg::R11, Mem::data(data::LIVE));
    a.alu_ri(Alu::Add, Size::B64, Reg::R11, delta);
    a.store(Size::B64, Mem::data(data::LIVE), Reg::R11);
}

// ------------------------------------------------------------ Windows

/// Imported functions, all from kernel32.dll. Index = relocation symbol.
pub const WINDOWS_IMPORTS: &[&str] = &[
    "ExitProcess",
    "GetStdHandle",
    "WriteFile",
    "VirtualAlloc",
    "VirtualFree",
    "HeapFree",
    // Used by `sys`.
    "GetLastError",
    "MultiByteToWideChar",
    "WideCharToMultiByte",
    "CreateFileW",
    "ReadFile",
    "GetFileSizeEx",
    "CloseHandle",
    "GetFileAttributesW",
    "DeleteFileW",
    "RemoveDirectoryW",
    "CreateDirectoryW",
    "FindFirstFileW",
    "FindNextFileW",
    "FindClose",
    "GetCommandLineW",
    "GetEnvironmentVariableW",
    "QueryPerformanceCounter",
    "QueryPerformanceFrequency",
    "GetSystemTimePreciseAsFileTime",
    "Sleep",
    // Used for the crash handler.
    "AddVectoredExceptionHandler",
    "SetThreadStackGuarantee",
];
const EXIT_PROCESS: u32 = 0;
const GET_STD_HANDLE: u32 = 1;
const WRITE_FILE: u32 = 2;
/// Most memory a program may take from the system; past it, allocation traps.
pub const HEAP_LIMIT: i64 = 4 << 30;
const VIRTUAL_ALLOC: u32 = 3;
const VIRTUAL_FREE: u32 = 4;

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

/// Frames a trace prints at most (a stack overflow has many).
const TRACE_FRAMES: i64 = 32;

/// The call trace of a trap, one `  in NAME at FILE:LINE` line per function, from the table of
/// return addresses `codegen::trace_table` lays out at `rt.trace` (see there). r12 holds where the
/// return address into the trapping function is (0: no trace); the first known one is searched
/// for in the 16 words above, so traps inside runtime helpers find their caller. For a crash, r14
/// holds the faulting instruction (0 otherwise) and r12 the stack pointer at the fault: the function
/// whose code holds it comes first, without a line, then its callers. Code inlined into a function
/// prints a frame for each inlined call, innermost first. Uses rbx and r12-r15, which the output
/// routine `write` (of a string object in rax) keeps; rsp has 128 bytes of frame, the top of the
/// stack at +56, a buffer for the line number below +120 and the count of frames left at +120.
fn emit_trace(a: &mut Asm, rt: Runtime, strings: &mut Strings, newline: Label, windows: bool, write: impl Fn(&mut Asm, Reg)) {
    let (inn, at, colon, more) = (strings.get(a, "  in "), strings.get(a, " at "), strings.get(a, ":"), strings.get(a, "  ..."));
    let (find, scan, walk, noline, digit, done) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
    let (frame, last, print, after, caller, crashed, cut) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
    a.test_rr(Size::B64, Reg::R12, Reg::R12);
    a.jcc(Cond::E, done);
    // The top of the stack (nothing at or above it is read), at [rsp+56]: the thread's stack base
    // from the TEB on Windows; elsewhere the stack pointer at entry, and a trap on another stack
    // prints no trace.
    if windows {
        a.data(&[0x65, 0x48, 0x8B, 0x04, 0x25, 0x08, 0, 0, 0]); // mov rax, gs:[8]
    } else {
        a.load(Size::B64, Reg::RAX, Mem::data(data::START));
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R12, Reg::RAX);
        a.jcc(Cond::Ae, done);
        a.lea(Reg::RCX, Mem::base(Reg::RAX, -(1 << 30)));
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R12, Reg::RCX);
        a.jcc(Cond::B, done);
    }
    a.store(Size::B64, Mem::base(Reg::RSP, 56), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 120), TRACE_FRAMES as i32);
    a.lea(Reg::R13, Mem::Label(rt.trace));
    a.mov_ri(Reg::R15, 16);
    a.test_rr(Size::B64, Reg::R14, Reg::R14);
    a.jcc(Cond::E, scan);
    // A crash: the function whose code holds r14 (rbx: its record), printed without a line (r14 at
    // the table's start, whose third word is 0, stands for a position without a file). Outside the
    // functions (in a runtime helper) the caller is searched for further.
    let (lp, next, found, unknown) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
    a.lea(Reg::RCX, Mem::Label(rt.code));
    a.alu_rr(Alu::Sub, Size::B64, Reg::R14, Reg::RCX);
    a.mov_rr(Size::B64, Reg::RAX, Reg::R14);
    a.shift_ri(Shift::Shr, Size::B64, Reg::RAX, 32);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, unknown);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R13, 0));
    a.imul_rri(Size::B64, Reg::RAX, Reg::RAX, 24);
    a.lea(Reg::RBX, Mem::indexed(Reg::R13, Reg::RAX, 1, 16));
    a.load(Size::B32, Reg::RCX, Mem::base(Reg::R13, 4));
    a.bind(lp);
    a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
    a.jcc(Cond::E, unknown);
    a.alu_rm(Alu::Cmp, Size::B32, Reg::R14, Mem::base(Reg::RBX, 8));
    a.jcc(Cond::B, next);
    a.alu_rm(Alu::Cmp, Size::B32, Reg::R14, Mem::base(Reg::RBX, 12));
    a.jcc(Cond::B, found);
    a.bind(next);
    a.alu_ri(Alu::Add, Size::B64, Reg::RBX, 16);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
    a.jmp(lp);
    a.bind(found);
    a.mov_rr(Size::B64, Reg::R14, Reg::R13);
    a.jmp(print);
    a.bind(unknown);
    a.mov_ri(Reg::R15, 64);
    a.bind(scan);
    a.call(find);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, walk);
    a.alu_ri(Alu::Add, Size::B64, Reg::R12, 8);
    a.alu_ri(Alu::Sub, Size::B64, Reg::R15, 1);
    a.jcc(Cond::Ne, scan);
    a.jmp(done);
    // r15: the site; r14: the position printed (the site, then each inlined call's); rbx: the record
    // whose name is printed (each inlined call's callee, then the function's).
    a.bind(walk);
    a.mov_rr(Size::B64, Reg::R15, Reg::RAX);
    a.mov_rr(Size::B64, Reg::R14, Reg::RAX);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R15, 20));
    a.bind(frame);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, last);
    a.lea(Reg::RBX, Mem::indexed(Reg::R13, Reg::RAX, 1, 0));
    a.jmp(print);
    a.bind(last);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R15, 4));
    a.lea(Reg::RBX, Mem::indexed(Reg::R13, Reg::RAX, 1, 0));
    // A frame without a name prints no line; after `TRACE_FRAMES` lines the trace ends in `...`.
    a.bind(print);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RBX, 0));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, after);
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 120));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, cut);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RAX, 1);
    a.store(Size::B64, Mem::base(Reg::RSP, 120), Reg::RAX);
    a.lea(Reg::RAX, Mem::Label(inn));
    write(a, Reg::RAX);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RBX, 0));
    a.lea(Reg::RAX, Mem::indexed(Reg::R13, Reg::RAX, 1, 0));
    write(a, Reg::RAX);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R14, 8));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, noline);
    a.lea(Reg::RAX, Mem::Label(at));
    write(a, Reg::RAX);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R14, 8));
    a.lea(Reg::RAX, Mem::indexed(Reg::R13, Reg::RAX, 1, 0));
    write(a, Reg::RAX);
    a.lea(Reg::RAX, Mem::Label(colon));
    write(a, Reg::RAX);
    // The line in decimal, as a string object built below the end of the buffer.
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R14, 12));
    a.lea(Reg::RCX, Mem::base(Reg::RSP, 120));
    a.mov_ri(Reg::R8, 10);
    a.bind(digit);
    a.mov_ri(Reg::RDX, 0);
    a.unary(Unary::Div, Size::B64, Reg::R8);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 48);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
    a.store(Size::B8, Mem::base(Reg::RCX, 0), Reg::RDX);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, digit);
    a.lea(Reg::RAX, Mem::base(Reg::RSP, 120));
    a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RCX);
    a.store(Size::B64, Mem::base(Reg::RCX, -8), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RCX, -16), -1);
    a.lea(Reg::RAX, Mem::base(Reg::RCX, -16));
    write(a, Reg::RAX);
    a.bind(noline);
    a.lea(Reg::RAX, Mem::Label(newline));
    write(a, Reg::RAX);
    // Next: the crashed function's caller, the call an inlined one is inlined into, or the caller.
    a.bind(after);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::R14, Reg::R13);
    a.jcc(Cond::E, crashed);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R15, 4));
    a.lea(Reg::RAX, Mem::indexed(Reg::R13, Reg::RAX, 1, 0));
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RBX, Reg::RAX);
    a.jcc(Cond::E, caller);
    a.mov_rr(Size::B64, Reg::R14, Reg::RBX);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RBX, 4));
    a.jmp(frame);
    // The caller: above the stack arguments of the call and the function's frame.
    a.bind(caller);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::R15, 16));
    a.alu_rr(Alu::Add, Size::B64, Reg::R12, Reg::RAX);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RBX, 4));
    a.alu_rr(Alu::Add, Size::B64, Reg::R12, Reg::RAX);
    a.alu_ri(Alu::Add, Size::B64, Reg::R12, 8);
    a.call(find);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, walk);
    a.jmp(done);
    // The crashed function's return address: at its depth above the stack pointer in the body;
    // nearer in the prologue (or farther by the pending pushes of the AArch64 translation).
    a.bind(crashed);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RBX, 4));
    a.alu_rr(Alu::Add, Size::B64, Reg::R12, Reg::RAX);
    a.call(find);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, walk);
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RBX, 4));
    a.alu_rr(Alu::Sub, Size::B64, Reg::R12, Reg::RAX);
    a.shift_ri(Shift::Shr, Size::B64, Reg::RAX, 3);
    a.lea(Reg::R15, Mem::base(Reg::RAX, 33));
    a.jmp(scan);
    a.bind(cut);
    a.lea(Reg::RAX, Mem::Label(more));
    write(a, Reg::RAX);
    a.lea(Reg::RAX, Mem::Label(newline));
    write(a, Reg::RAX);
    a.jmp(done);
    // find: rax = the site whose return address is at [r12], or 0.
    let (lp, hit, miss) = (a.new_label(), a.new_label(), a.new_label());
    a.bind(find);
    // [rsp+64]: the top of the stack, above this call's return address.
    a.lea(Reg::RAX, Mem::base(Reg::R12, 8));
    a.alu_rm(Alu::Cmp, Size::B64, Reg::RAX, Mem::base(Reg::RSP, 64));
    a.jcc(Cond::A, miss);
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::R12, 0));
    a.lea(Reg::RCX, Mem::Label(rt.code));
    a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RCX);
    a.load(Size::B32, Reg::RCX, Mem::base(Reg::R13, 0));
    a.lea(Reg::RDX, Mem::base(Reg::R13, 16));
    a.bind(lp);
    a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
    a.jcc(Cond::E, miss);
    a.alu_rm(Alu::Cmp, Size::B32, Reg::RAX, Mem::base(Reg::RDX, 0));
    a.jcc(Cond::E, hit);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 24);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
    a.jmp(lp);
    a.bind(hit);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDX);
    a.ret();
    a.bind(miss);
    a.mov_ri(Reg::RAX, 0);
    a.ret();
    a.bind(done);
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
    let overflow = strings.get(a, "stack overflow: recursion too deep");
    let fault = strings.get(a, "invalid memory access");
    let filter = a.new_label();
    let crash = a.new_label();

    // Entry: called like a function, so rsp is 8 mod 16.
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
    // A crash (a stack that ran out, a wild pointer) ends in an error message and exit code
    // 101, like any other trap, instead of the operating system's crash report.
    let set_filter = WINDOWS_IMPORTS.iter().position(|n| *n == "AddVectoredExceptionHandler").unwrap() as u32;
    // Keep room on the stack for the handler to run after an overflow.
    let guarantee = WINDOWS_IMPORTS.iter().position(|n| *n == "SetThreadStackGuarantee").unwrap() as u32;
    a.store_imm(Size::B32, Mem::base(Reg::RSP, 32), 64 << 10);
    a.lea(Reg::RCX, Mem::base(Reg::RSP, 32));
    a.call_m(Mem::Sym(guarantee));
    // A vectored handler runs before the stack is unwound, which the generated code has no tables for.
    a.mov_ri(Reg::RCX, 1);
    a.lea(Reg::RDX, Mem::Label(filter));
    a.call_m(Mem::Sym(set_filter));
    a.call_fn(main);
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

    // The exception handler: rcx = EXCEPTION_POINTERS. Reports through `trap`, which exits, with the
    // trace from the faulting instruction and stack pointer of the context record.
    a.align(16, 0xCC);
    a.bind(filter);
    let (access, other, fatal) = (a.new_label(), a.new_label(), a.new_label());
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, 0));
    a.load(Size::B32, Reg::RAX, Mem::base(Reg::RAX, 0));
    a.alu_ri(Alu::Cmp, Size::B32, Reg::RAX, 0xC000_00FDu32 as i32); // EXCEPTION_STACK_OVERFLOW
    a.jcc(Cond::Ne, access);
    a.lea(Reg::RDI, Mem::Label(overflow));
    a.jmp(fatal);
    a.bind(access);
    // Access violation, in-page error, illegal or privileged instruction: fatal. Anything
    // else (a foreign library's own exceptions, breakpoints) is not ours to stop.
    for code in [0xC000_0005u32, 0xC000_0006, 0xC000_001D, 0xC000_0096] {
        let next = a.new_label();
        a.alu_ri(Alu::Cmp, Size::B32, Reg::RAX, code as i32);
        a.jcc(Cond::Ne, next);
        a.lea(Reg::RDI, Mem::Label(fault));
        a.jmp(fatal);
        a.bind(next);
    }
    a.bind(other);
    a.mov_ri(Reg::RAX, 0); // EXCEPTION_CONTINUE_SEARCH
    a.ret();
    // CONTEXT: Rsp at 0x98, Rip at 0xF8.
    a.bind(fatal);
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, 8));
    a.load(Size::B64, Reg::R12, Mem::base(Reg::RAX, 0x98));
    a.load(Size::B64, Reg::R14, Mem::base(Reg::RAX, 0xF8));
    a.jmp(crash);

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

    // eprint(rdi: Str): the same on stderr.
    a.align(16, 0xCC);
    a.bind(rt.eprint);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, FRAME);
    std_handle(a, STDERR);
    write_str(a, Reg::RDI);
    a.lea(Reg::RAX, Mem::Label(newline));
    write_str(a, Reg::RAX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, FRAME);
    a.ret();

    // trap(rdi: Str): "error: <message>" on stderr, exit with TRAP_EXIT.
    a.align(16, 0xCC);
    a.bind(rt.trap);
    // r12: where the return address into the trapping function is, for the trace; r14: no crash.
    a.mov_rr(Size::B64, Reg::R12, Reg::RSP);
    a.mov_ri(Reg::R14, 0);
    // A crash: r12 and r14 from the handler.
    a.bind(crash);
    a.mov_ri(Reg::RSI, TRAP_EXIT);
    let common = a.new_label();
    a.jmp(common);
    // trap_code(rdi: Str, rsi: exit code): no trace.
    a.bind(rt.trap_code);
    a.mov_ri(Reg::R12, 0);
    a.bind(common);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 128);
    std_handle(a, STDERR);
    a.lea(Reg::RAX, Mem::Label(prefix));
    write_str(a, Reg::RAX);
    write_str(a, Reg::RDI);
    a.lea(Reg::RAX, Mem::Label(newline));
    write_str(a, Reg::RAX);
    emit_trace(a, rt, strings, newline, true, write_str);
    a.mov_rr(Size::B64, Reg::RCX, Reg::RSI);
    a.call_m(Mem::Sym(EXIT_PROCESS));
    a.int3();

    // alloc(rdi: size) -> rax: a 16-byte aligned block, or trap. Small blocks come from
    // size-class free lists carved out of `CHUNK`-byte allocations, as on Linux; each
    // block has a 16-byte header (size class, or `LARGE` and the allocation size).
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
    a.load(Size::B64, Reg::R8, Mem::data(data::HEAP_BYTES));
    a.alu_ri(Alu::Add, Size::B64, Reg::R8, CHUNK as i32);
    a.mov_ri(Reg::R9, HEAP_LIMIT);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::R8, Reg::R9);
    a.jcc(Cond::A, fail);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::R8);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
    a.store(Size::B64, Mem::base(Reg::RSP, 32), Reg::RCX);
    a.store(Size::B64, Mem::base(Reg::RSP, 40), Reg::RDX);
    a.mov_ri(Reg::RCX, 0);
    a.mov_ri(Reg::RDX, CHUNK);
    a.mov_ri(Reg::R8, 0x3000); // MEM_COMMIT | MEM_RESERVE
    a.mov_ri(Reg::R9, 4); // PAGE_READWRITE
    a.call_m(Mem::Sym(VIRTUAL_ALLOC));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 32));
    a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSP, 40));
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, fail);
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
    // Large block: its own allocation, the size kept in the header.
    a.bind(large);
    a.load(Size::B64, Reg::R8, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Add, Size::B64, Reg::R8, Reg::RAX);
    a.mov_ri(Reg::R9, HEAP_LIMIT);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::R8, Reg::R9);
    a.jcc(Cond::A, fail);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::R8);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
    a.store(Size::B64, Mem::base(Reg::RSP, 32), Reg::RAX);
    a.mov_ri(Reg::RCX, 0);
    a.mov_rr(Size::B64, Reg::RDX, Reg::RAX);
    a.mov_ri(Reg::R8, 0x3000);
    a.mov_ri(Reg::R9, 4);
    a.call_m(Mem::Sym(VIRTUAL_ALLOC));
    a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSP, 32));
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, fail);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), LARGE as i32);
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RDX);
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
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RAX, 8));
    a.load(Size::B64, Reg::R8, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Sub, Size::B64, Reg::R8, Reg::R9);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::R8);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 40);
    a.mov_rr(Size::B64, Reg::RCX, Reg::RAX);
    a.mov_ri(Reg::RDX, 0);
    a.mov_ri(Reg::R8, 0x8000); // MEM_RELEASE
    a.call_m(Mem::Sym(VIRTUAL_FREE));
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 40);
    bump_live(a, -1);
    a.ret();
    entry
}

// ------------------------------------------------------------ Linux

const SYS_WRITE: i64 = 1;
const SYS_MMAP: i64 = 9;
const SYS_MUNMAP: i64 = 11;
const SYS_MREMAP: i64 = 25;
const SYS_EXIT_GROUP: i64 = 231;
const SYS_SIGALTSTACK: i64 = 131;
const SYS_RT_SIGACTION: i64 = 13;
const CHUNK: i64 = 1 << 20;
/// Blocks start with a 16-byte header: size class (or `LARGE`) and, for large
/// blocks, the mapping size; free blocks keep the free-list link in the second word.
const LARGE: i64 = 0xFF;
/// Large blocks are whole multiples of this (the pages of macOS on Apple Silicon),
/// so that a mapping can grow where it ends.
const LARGE_ALIGN: i32 = 1 << 14;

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
    let overflow = strings.get(a, "stack overflow: recursion too deep");
    let fault = strings.get(a, "invalid memory access");
    let (handler, crash) = (a.new_label(), a.new_label());

    // Entry: the kernel starts us with rsp 16-byte aligned (not via a call),
    // pointing at argc, argv and envp.
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    // AArch64 (`linux-arm64`): the translated code's stack pointer x28 starts as `sp`.
    if a.arm {
        a.c_entry();
    }
    a.store(Size::B64, Mem::data(data::START), Reg::RSP);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    // A crash (a stack that ran out, a wild pointer) ends in an error message, the trace and exit
    // code 101, like any other trap: SIGSEGV and SIGBUS run `handler` on a stack of its own.
    let no_stack = a.new_label();
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 64);
    a.mov_ri(Reg::RSI, ALT_STACK);
    linux_mmap(a, no_stack);
    // stack_t { sp, flags: i32, size }
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 8), 0);
    a.mov_ri(Reg::RAX, ALT_STACK);
    a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RAX);
    a.mov_rr(Size::B64, Reg::RDI, Reg::RSP);
    a.mov_ri(Reg::RSI, 0);
    a.mov_ri(Reg::RAX, SYS_SIGALTSTACK);
    a.syscall();
    // struct sigaction { handler, flags = SA_SIGINFO | SA_ONSTACK | SA_RESTORER, restorer, mask };
    // the handler never returns, but the kernel wants a restorer.
    a.lea(Reg::RAX, Mem::Label(handler));
    a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 32), 0x0C00_0004);
    a.store(Size::B64, Mem::base(Reg::RSP, 40), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 48), 0);
    for signal in [11, 7] {
        a.mov_ri(Reg::RDI, signal);
        a.lea(Reg::RSI, Mem::base(Reg::RSP, 24));
        a.mov_ri(Reg::RDX, 0);
        a.mov_ri(Reg::R10, 8);
        a.mov_ri(Reg::RAX, SYS_RT_SIGACTION);
        a.syscall();
    }
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 64);
    a.call_fn(main);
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
    a.bind(no_stack);
    a.lea(Reg::RDI, Mem::Label(oom));
    a.call(rt.trap);

    // handler(rdi: signal, rsi: siginfo, rdx: ucontext): a fault within 64 KiB of the faulting
    // code's stack pointer is a stack overflow. The trace starts at the faulting instruction and
    // stack pointer (rip and rsp of the saved registers, at 168 and 160; on AArch64 the kernel calls
    // the handler on `sp`, and the machine context at 176 has x28 at 408 and pc at 440).
    a.align(16, 0xCC);
    a.bind(handler);
    let other = a.new_label();
    if a.arm {
        a.c_entry();
        a.load(Size::B64, Reg::R12, Mem::base(Reg::RDX, 176 + 8 + 8 * 28));
        a.load(Size::B64, Reg::R14, Mem::base(Reg::RDX, 176 + 8 + 8 * 33));
    } else {
        a.load(Size::B64, Reg::R12, Mem::base(Reg::RDX, 160));
        a.load(Size::B64, Reg::R14, Mem::base(Reg::RDX, 168));
    }
    a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
    a.alu_rm(Alu::Sub, Size::B64, Reg::RAX, Mem::base(Reg::RSI, 16));
    a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1 << 16);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 2 << 16);
    a.jcc(Cond::Ae, other);
    a.lea(Reg::RDI, Mem::Label(overflow));
    a.jmp(crash);
    a.bind(other);
    a.lea(Reg::RDI, Mem::Label(fault));
    a.jmp(crash);
    if a.arm {
        emit_linux_shim(a);
    }
    emit_linux_routines(a, rt, strings, newline, prefix, oom, crash);
    entry
}

/// x86-64 system calls the Linux runtime makes that keep their arguments on AArch64 Linux:
/// (x86-64 number, AArch64 number). Also those of `asm` code: an unknown number fails with ENOSYS.
const ARM64_CALLS: [(i64, i64); 25] = [
    (0, 63),    // read
    (1, 64),    // write
    (3, 57),    // close
    (5, 80),    // fstat (the size is at 48 in both `struct stat`s)
    (9, 222),   // mmap
    (11, 215),  // munmap
    (13, 134),  // rt_sigaction
    (25, 216),  // mremap
    (35, 101),  // nanosleep
    (41, 198),  // socket
    (42, 203),  // connect
    (44, 206),  // sendto
    (45, 207),  // recvfrom
    (48, 210),  // shutdown
    (49, 200),  // bind
    (50, 201),  // listen
    (51, 204),  // getsockname
    (54, 208),  // setsockopt
    (55, 209),  // getsockopt
    (131, 132), // sigaltstack
    (217, 61),  // getdents64
    (228, 113), // clock_gettime
    (231, 94),  // exit_group
    (288, 242), // accept4
    (318, 278), // getrandom
];
const AT_FDCWD: i64 = -100;

/// The shim of `linux-arm64`: the x86-64 Linux system call in rax (arguments rdi, rsi, rdx, r10,
/// r8, r9) as the AArch64 one. Most keep their arguments and change their number; `open`, `access`,
/// `mkdir`, `rmdir` and `unlink` become the `*at` calls on the working directory (`O_DIRECTORY`
/// has another value), and `poll` becomes `ppoll` with the milliseconds as a `timespec`. Like
/// `syscall`, it keeps every register but rax, rcx and r11.
pub fn emit_linux_shim(a: &mut Asm) {
    a.align(16, 0xCC);
    let shim = a.shim.expect("AArch64 code has a shim");
    a.bind(shim);
    a.push(Reg::RDI);
    a.push(Reg::RSI);
    a.push(Reg::RDX);
    let (svc, moved, out) = (a.new_label(), a.new_label(), a.new_label());
    let labels: Vec<Label> = ARM64_CALLS.iter().map(|_| a.new_label()).collect();
    for (&(n, _), &l) in ARM64_CALLS.iter().zip(&labels) {
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, n as i32);
        a.jcc(Cond::E, l);
    }
    let cases: Vec<(i64, Label)> = [2, 7, 21, 83, 84, 87].iter().map(|&n| (n, a.new_label())).collect();
    for &(n, l) in &cases {
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, n as i32);
        a.jcc(Cond::E, l);
    }
    a.mov_ri(Reg::RAX, -38); // ENOSYS
    a.jmp(out);
    for (&(_, m), &l) in ARM64_CALLS.iter().zip(&labels) {
        a.bind(l);
        a.mov_ri(Reg::RAX, m);
        a.jmp(moved);
    }
    let case = |n: i64| cases.iter().find(|c| c.0 == n).unwrap().1;
    // open(path, flags, mode) -> openat(AT_FDCWD, path, flags, mode)
    a.bind(case(2));
    let plain = a.new_label();
    a.mov_rr(Size::B64, Reg::RCX, Reg::RDX);
    a.mov_rr(Size::B64, Reg::RDX, Reg::RSI);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDX);
    a.alu_ri(Alu::And, Size::B64, Reg::RAX, 0x10000);
    a.jcc(Cond::E, plain);
    a.alu_ri(Alu::Xor, Size::B64, Reg::RDX, 0x10000 | 0x4000); // O_DIRECTORY
    a.bind(plain);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RDI);
    a.mov_ri(Reg::RDI, AT_FDCWD);
    a.mov_ri(Reg::RAX, 56);
    a.jmp(svc);
    // poll(fds, n, ms) -> ppoll(fds, n, ms < 0 ? NULL : &timespec, NULL, 0)
    a.bind(case(7));
    let (forever, polled) = (a.new_label(), a.new_label());
    a.mov_ri(Reg::RCX, 0);
    a.test_rr(Size::B64, Reg::RDX, Reg::RDX);
    a.jcc(Cond::S, forever);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDX);
    a.mov_ri(Reg::R11, 1000);
    a.cqo();
    a.unary(crate::x64::Unary::Idiv, Size::B64, Reg::R11);
    a.imul_rri(Size::B64, Reg::RDX, Reg::RDX, 1_000_000);
    a.push(Reg::RDX);
    a.push(Reg::RAX);
    a.mov_rr(Size::B64, Reg::RDX, Reg::RSP);
    a.mov_ri(Reg::RAX, 73);
    a.svc();
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 16);
    a.jmp(polled);
    a.bind(forever);
    a.mov_ri(Reg::RDX, 0);
    a.mov_ri(Reg::RAX, 73);
    a.svc();
    a.bind(polled);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
    a.jmp(out);
    // access(path, mode) -> faccessat(AT_FDCWD, path, mode)
    a.bind(case(21));
    a.mov_ri(Reg::RAX, 48);
    let at2 = a.new_label();
    a.bind(at2);
    a.mov_rr(Size::B64, Reg::RDX, Reg::RSI);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RDI);
    a.mov_ri(Reg::RDI, AT_FDCWD);
    a.jmp(svc);
    // mkdir(path, mode) -> mkdirat(AT_FDCWD, path, mode)
    a.bind(case(83));
    a.mov_ri(Reg::RAX, 34);
    a.jmp(at2);
    // rmdir(path) -> unlinkat(AT_FDCWD, path, AT_REMOVEDIR); unlink(path) -> unlinkat(.., 0)
    a.bind(case(84));
    a.mov_ri(Reg::RSI, 0x200);
    let unlink = a.new_label();
    a.jmp(unlink);
    a.bind(case(87));
    a.mov_ri(Reg::RSI, 0);
    a.bind(unlink);
    a.mov_rr(Size::B64, Reg::RDX, Reg::RSI);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RDI);
    a.mov_ri(Reg::RDI, AT_FDCWD);
    a.mov_ri(Reg::RAX, 35);
    a.jmp(svc);
    // The fourth argument is in r10 on x86-64 and in x3 (rcx) on AArch64.
    a.bind(moved);
    a.mov_rr(Size::B64, Reg::RCX, Reg::R10);
    a.bind(svc);
    a.svc();
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
    a.bind(out);
    a.pop(Reg::RDX);
    a.pop(Reg::RSI);
    a.pop(Reg::RDI);
    a.ret();
}

/// `print`, `trap`, `alloc` and `free` over Linux system calls.
fn emit_linux_routines(a: &mut Asm, rt: Runtime, strings: &mut Strings, newline: Label, prefix: Label, oom: Label, crash: Label) {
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

    // eprint(rdi: Str)
    a.align(16, 0xCC);
    a.bind(rt.eprint);
    a.push(Reg::RBX);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    linux_write_all(a, 2, Reg::RBX);
    a.lea(Reg::RBX, Mem::Label(newline));
    linux_write_all(a, 2, Reg::RBX);
    a.pop(Reg::RBX);
    a.ret();

    // trap(rdi: Str) / trap_code(rdi: Str, rsi: exit code); `crash` is `trap` with r12 and r14 set
    // by the crash handler (see `emit_trace`).
    a.align(16, 0xCC);
    a.bind(rt.trap);
    a.mov_rr(Size::B64, Reg::R12, Reg::RSP);
    a.mov_ri(Reg::R14, 0);
    a.bind(crash);
    a.mov_ri(Reg::RSI, TRAP_EXIT);
    let common = a.new_label();
    a.jmp(common);
    a.bind(rt.trap_code);
    a.mov_ri(Reg::R12, 0);
    a.bind(common);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 128);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.mov_rr(Size::B64, Reg::RBP, Reg::RSI);
    a.lea(Reg::R10, Mem::Label(prefix));
    linux_write_all(a, 2, Reg::R10);
    linux_write_all(a, 2, Reg::RBX);
    a.lea(Reg::R10, Mem::Label(newline));
    linux_write_all(a, 2, Reg::R10);
    emit_trace(a, rt, strings, newline, false, |a, r| linux_write_all(a, 2, r));
    a.mov_rr(Size::B64, Reg::RDI, Reg::RBP);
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
    a.alu_ri(Alu::Add, Size::B64, Reg::RAX, LARGE_ALIGN - 1);
    a.alu_ri(Alu::And, Size::B64, Reg::RAX, -LARGE_ALIGN);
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
}

// ------------------------------------------------------------ freestanding

/// Bytes of the console of a freestanding program (after its length word).
pub const CONSOLE: u32 = 1 << 16;
/// Bytes of the arena a freestanding program allocates from.
pub const ARENA: u32 = 256 << 20;

/// Append the bytes of the string object at `ptr` to the console at data offset `console` (its length,
/// then the bytes; what does not fit is dropped). Keeps rbx, rbp and r12-r15.
fn console_write(a: &mut Asm, console: u32, ptr: Reg) {
    a.load(Size::B64, Reg::RCX, Mem::base(ptr, 8));
    a.lea(Reg::RSI, Mem::base(ptr, 16));
    a.load(Size::B64, Reg::RDX, Mem::data(console));
    a.mov_ri(Reg::R8, CONSOLE as i64);
    a.alu_rr(Alu::Sub, Size::B64, Reg::R8, Reg::RDX);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::R8);
    a.cmov(Cond::A, Size::B64, Reg::RCX, Reg::R8);
    a.lea(Reg::RDI, Mem::data(console + 8));
    a.alu_rr(Alu::Add, Size::B64, Reg::RDI, Reg::RDX);
    a.alu_rr(Alu::Add, Size::B64, Reg::RDX, Reg::RCX);
    a.store(Size::B64, Mem::data(console), Reg::RDX);
    copy_bytes(a, Reg::RDI, Reg::RSI, Reg::RCX);
}

/// The runtime of the `freestanding` target: no operating system. The entry is a function: whoever
/// starts the image (a boot loader, a test) calls it and gets the status back in rax, 0 when `main`
/// returns and 101 after a trap, with the address of the console in rdx. Output goes to a console in the data area (at `console`: its length, then up
/// to `CONSOLE` bytes), for a debugger, a driver or a test to read; memory comes from an arena in the
/// data area (at `arena`, `ARENA` bytes, handed out by the allocator of the Linux runtime in 1 MiB
/// chunks; large blocks are not taken back). Returns the entry label.
pub fn emit_freestanding(a: &mut Asm, main: Label, rt: Runtime, strings: &mut Strings, opts: RuntimeOptions, console: u32, arena: u32) -> Label {
    let newline = strings.get(a, "\n");
    let prefix = strings.get(a, "error: ");
    let leaked = strings.get(a, "memory leaked: objects are still alive at exit");
    let oom = strings.get(a, "out of memory");
    const SAVED: [Reg; 6] = [Reg::RBX, Reg::RBP, Reg::R12, Reg::R13, Reg::R14, Reg::R15];
    // Entry: keep the caller's registers; the stack pointer after them is where traces stop and
    // where a trap returns from.
    a.align(16, 0xCC);
    let entry = a.new_label();
    let leave = a.new_label();
    a.bind(entry);
    for r in SAVED {
        a.push(r);
    }
    a.store(Size::B64, Mem::data(data::START), Reg::RSP);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.call_fn(main);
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
    a.mov_ri(Reg::RAX, 0);
    a.bind(leave);
    a.load(Size::B64, Reg::RSP, Mem::data(data::START));
    for r in SAVED.iter().rev() {
        a.pop(*r);
    }
    a.lea(Reg::RDX, Mem::data(console));
    a.ret();

    // print(rdi: Str) and eprint: both go to the console.
    a.align(16, 0xCC);
    a.bind(rt.print);
    a.bind(rt.eprint);
    a.push(Reg::RBX);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    console_write(a, console, Reg::RBX);
    a.lea(Reg::RBX, Mem::Label(newline));
    console_write(a, console, Reg::RBX);
    a.pop(Reg::RBX);
    a.ret();

    // trap(rdi: Str) / trap_code(rdi: Str, rsi: status): the message and the trace on the console,
    // then the entry returns the status.
    a.align(16, 0xCC);
    a.bind(rt.trap);
    a.mov_rr(Size::B64, Reg::R12, Reg::RSP);
    a.mov_ri(Reg::R14, 0);
    a.mov_ri(Reg::RSI, TRAP_EXIT);
    let common = a.new_label();
    a.jmp(common);
    a.bind(rt.trap_code);
    a.mov_ri(Reg::R12, 0);
    a.bind(common);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 128);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.mov_rr(Size::B64, Reg::RBP, Reg::RSI);
    a.lea(Reg::R10, Mem::Label(prefix));
    console_write(a, console, Reg::R10);
    console_write(a, console, Reg::RBX);
    a.lea(Reg::R10, Mem::Label(newline));
    console_write(a, console, Reg::R10);
    emit_trace(a, rt, strings, newline, false, |a, r| console_write(a, console, r));
    a.mov_rr(Size::B64, Reg::RAX, Reg::RBP);
    a.jmp(leave);

    // alloc(rdi: size) -> rax: the size classes of the Linux runtime; chunks and large blocks are
    // carved from the arena (`data::HEAP_BYTES` counts what was taken).
    a.align(16, 0xCC);
    a.bind(rt.alloc);
    let fail = a.new_label();
    let large = a.new_label();
    let found = a.new_label();
    let class_loop = a.new_label();
    let bump = a.new_label();
    let have = a.new_label();
    a.lea(Reg::RAX, Mem::base(Reg::RDI, 16));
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
    a.mov_ri(Reg::RSI, CHUNK);
    carve(a, arena, fail);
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
    a.bind(large);
    a.lea(Reg::RSI, Mem::base(Reg::RAX, 15));
    a.alu_ri(Alu::And, Size::B64, Reg::RSI, -16);
    carve(a, arena, fail);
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
    bump_live(a, -1);
    a.ret();
    entry
}

/// `rax` = the next `rsi` bytes of the arena at data offset `arena`; jumps to `fail` when it is used up.
fn carve(a: &mut Asm, arena: u32, fail: Label) {
    a.load(Size::B64, Reg::RAX, Mem::data(data::HEAP_BYTES));
    a.lea(Reg::R11, Mem::indexed(Reg::RAX, Reg::RSI, 1, 0));
    a.mov_ri(Reg::R9, ARENA as i64);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::R11, Reg::R9);
    a.jcc(Cond::A, fail);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::R11);
    a.lea(Reg::R9, Mem::data(arena));
    a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::R9);
}

// ------------------------------------------------------------ macOS

/// Functions of libSystem the macOS runtime calls. Index = relocation symbol.
pub const MACOS_IMPORTS: &[&str] = &[
    "read",
    "write",
    "open",
    "close",
    "fstat",
    "mmap",
    "munmap",
    "access",
    "mkdir",
    "rmdir",
    "unlink",
    "nanosleep",
    "clock_gettime",
    "_exit",
    "dup",
    "fdopendir",
    "readdir",
    "closedir",
    "__error",
    "sigaltstack",
    "sigaction",
];

pub(crate) fn mac(name: &str) -> Mem {
    Mem::Sym(MACOS_IMPORTS.iter().position(|n| *n == name).unwrap() as u32)
}

/// Size of the signal stack the crash handler runs on.
const ALT_STACK: i64 = 64 << 10;

/// Emit the macOS (AArch64) entry point and runtime routines; returns the entry label.
///
/// macOS has no stable system call interface: programs call libSystem. The
/// runtime is the Linux one, whose `syscall` instruction becomes a call of a
/// shim that performs the Linux system call through libSystem, translating
/// flags, structures and errors (`-errno` results). The entry point and the
/// crash handler are called by C code.
pub fn emit_macos(a: &mut Asm, main: Label, rt: Runtime, strings: &mut Strings, opts: RuntimeOptions) -> Label {
    let newline = strings.get(a, "\n");
    let prefix = strings.get(a, "error: ");
    let leaked = strings.get(a, "memory leaked: objects are still alive at exit");
    let oom = strings.get(a, "out of memory");
    let overflow = strings.get(a, "stack overflow: recursion too deep");
    let fault = strings.get(a, "invalid memory access");
    let (handler, crash) = (a.new_label(), a.new_label());

    // Entry: main(argc, argv, envp) from dyld; argc sits before argv as on the Linux initial stack.
    a.align(16, 0xCC);
    let entry = a.new_label();
    a.bind(entry);
    a.c_entry();
    a.lea(Reg::RAX, Mem::base(Reg::RSI, -8));
    a.store(Size::B64, Mem::data(data::START), Reg::RAX);
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    // A crash (a stack that ran out, a wild pointer) ends in an error message and exit code
    // 101, like any other trap: SIGSEGV and SIGBUS run `handler` on a stack of its own.
    let no_stack = a.new_label();
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 48);
    a.mov_ri(Reg::RSI, ALT_STACK);
    linux_mmap(a, no_stack);
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RAX);
    a.mov_ri(Reg::RAX, ALT_STACK);
    a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RSP, 16), 0);
    a.mov_rr(Size::B64, Reg::RDI, Reg::RSP);
    a.mov_ri(Reg::RSI, 0);
    a.call_m(mac("sigaltstack"));
    // struct sigaction { handler, mask: u32, flags: i32 = SA_ONSTACK | SA_SIGINFO }
    a.lea(Reg::RAX, Mem::Label(handler));
    a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RAX);
    a.store_imm(Size::B32, Mem::base(Reg::RSP, 32), 0);
    a.store_imm(Size::B32, Mem::base(Reg::RSP, 36), 0x41);
    for signal in [11, 10] {
        a.mov_ri(Reg::RDI, signal);
        a.lea(Reg::RSI, Mem::base(Reg::RSP, 24));
        a.mov_ri(Reg::RDX, 0);
        a.call_m(mac("sigaction"));
    }
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 48);
    a.call_fn(main);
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
    a.bind(no_stack);
    a.lea(Reg::RDI, Mem::Label(oom));
    a.call(rt.trap);

    // handler(rdi: signal, rsi: siginfo, rdx: ucontext): a fault within 64 KiB of the
    // faulting code's stack pointer (x28 in the saved registers) is a stack overflow. The trace
    // starts at the faulting instruction and stack pointer (pc at 272 and x28 at 240 of the
    // machine context).
    a.align(16, 0xCC);
    a.bind(handler);
    a.c_entry();
    let other = a.new_label();
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RDX, 48));
    a.load(Size::B64, Reg::R12, Mem::base(Reg::RAX, 16 + 8 * 28));
    a.load(Size::B64, Reg::R14, Mem::base(Reg::RAX, 272));
    a.mov_rr(Size::B64, Reg::RAX, Reg::R12);
    a.alu_rm(Alu::Sub, Size::B64, Reg::RAX, Mem::base(Reg::RSI, 24));
    a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1 << 16);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 2 << 16);
    a.jcc(Cond::Ae, other);
    a.lea(Reg::RDI, Mem::Label(overflow));
    a.jmp(crash);
    a.bind(other);
    a.lea(Reg::RDI, Mem::Label(fault));
    a.jmp(crash);

    emit_shim(a);
    emit_linux_routines(a, rt, strings, newline, prefix, oom, crash);
    entry
}

/// Linux flags of `open` and their macOS values.
const OPEN_FLAGS: [(i32, i32); 5] = [(0x40, 0x200), (0x200, 0x400), (0x400, 0x8), (0x10000, 0x10_0000), (0x80000, 0x100_0000)];

/// The shim: the Linux system call in rax (arguments rdi, rsi, rdx, r10, r8, r9)
/// through libSystem. Like `syscall`, it keeps every register but rax, rcx and r11.
fn emit_shim(a: &mut Asm) {
    a.align(16, 0xCC);
    let shim = a.shim.expect("macOS code has a shim");
    a.bind(shim);
    let saved = [Reg::RDI, Reg::RSI, Reg::RDX, Reg::R8, Reg::R9, Reg::R10];
    a.push(Reg::RBP);
    a.mov_rr(Size::B64, Reg::RBP, Reg::RSP);
    for r in saved {
        a.push(r);
    }
    a.alu_ri(Alu::And, Size::B64, Reg::RSP, -16);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 16);
    let (int, long, out) = (a.new_label(), a.new_label(), a.new_label());
    // Calls that return the result of the C function: (Linux number, function, int result).
    let direct = [(0, "read", false), (1, "write", false), (3, "close", true), (21, "access", true), (83, "mkdir", true), (84, "rmdir", true), (35, "nanosleep", true)];
    let cases: Vec<(i64, Label)> = [2, 5, 9, 11, 25, 87, 217, 228, 231].iter().map(|&n| (n, a.new_label())).collect();
    let direct_labels: Vec<Label> = direct.iter().map(|_| a.new_label()).collect();
    for (&(n, _, _), &l) in direct.iter().zip(&direct_labels) {
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, n as i32);
        a.jcc(Cond::E, l);
    }
    for &(n, l) in &cases {
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, n as i32);
        a.jcc(Cond::E, l);
    }
    a.ud2();
    for (&(_, f, is_int), &l) in direct.iter().zip(&direct_labels) {
        a.bind(l);
        a.call_m(mac(f));
        a.jmp(if is_int { int } else { long });
    }
    let case = |n: i64| cases.iter().find(|c| c.0 == n).unwrap().1;
    // open: flags translated, the mode passed on the stack as a variadic argument.
    a.bind(case(2));
    a.mov_rr(Size::B64, Reg::R11, Reg::RSI);
    a.alu_ri(Alu::And, Size::B64, Reg::RSI, 3);
    for (linux, macos) in OPEN_FLAGS {
        let skip = a.new_label();
        a.mov_rr(Size::B64, Reg::RAX, Reg::R11);
        a.alu_ri(Alu::And, Size::B64, Reg::RAX, linux);
        a.jcc(Cond::E, skip);
        a.alu_ri(Alu::Or, Size::B64, Reg::RSI, macos);
        a.bind(skip);
    }
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RDX);
    a.call_m(mac("open"));
    a.jmp(int);
    // fstat: the size moves to where Linux keeps it.
    a.bind(case(5));
    a.call_m(mac("fstat"));
    a.movsx_rr(Size::B32, Reg::RAX, Reg::RAX);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, long);
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RBP, -16));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSI, 96));
    a.store(Size::B64, Mem::base(Reg::RSI, 48), Reg::RCX);
    a.jmp(out);
    // mmap (always private and anonymous), counted against the heap limit.
    a.bind(case(9));
    let fits = a.new_label();
    a.load(Size::B64, Reg::RAX, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RSI);
    a.mov_ri(Reg::RCX, HEAP_LIMIT);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RCX);
    a.jcc(Cond::Be, fits);
    a.mov_ri(Reg::RAX, -12); // ENOMEM
    a.jmp(out);
    a.bind(fits);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::RAX);
    a.mov_ri(Reg::RCX, 0x1002); // MAP_PRIVATE | MAP_ANON
    a.call_m(mac("mmap"));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
    a.jcc(Cond::Ne, out);
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RBP, -16));
    a.load(Size::B64, Reg::RCX, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Sub, Size::B64, Reg::RCX, Reg::RSI);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::RCX);
    a.jmp(long);
    // munmap gives the bytes back.
    a.bind(case(11));
    a.load(Size::B64, Reg::RAX, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RSI);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::RAX);
    a.call_m(mac("munmap"));
    a.jmp(int);
    // mremap: a mapping cannot move, but grows where it ends when the pages there are free
    // (`mmap` takes the address as a hint); otherwise ENOMEM.
    a.bind(case(25));
    let (room, grown, refused) = (a.new_label(), a.new_label(), a.new_label());
    a.load(Size::B64, Reg::RAX, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RDX);
    a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RSI);
    a.mov_ri(Reg::RCX, HEAP_LIMIT);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RCX);
    a.jcc(Cond::Be, room);
    a.mov_ri(Reg::RAX, -12);
    a.jmp(out);
    a.bind(room);
    a.alu_rr(Alu::Add, Size::B64, Reg::RDI, Reg::RSI);
    a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::RSI);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RDX);
    a.mov_ri(Reg::RDX, 3);
    a.mov_ri(Reg::RCX, 0x1002);
    a.mov_ri(Reg::R8, -1);
    a.mov_ri(Reg::R9, 0);
    a.call_m(mac("mmap"));
    a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBP, -8));
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RBP, -16));
    a.load(Size::B64, Reg::RDX, Mem::base(Reg::RBP, -24));
    a.lea(Reg::RCX, Mem::indexed(Reg::RDI, Reg::RSI, 1, 0));
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RCX);
    a.jcc(Cond::E, grown);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
    a.jcc(Cond::E, refused);
    a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
    a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::RSI);
    a.mov_rr(Size::B64, Reg::RSI, Reg::RDX);
    a.call_m(mac("munmap"));
    a.bind(refused);
    a.mov_ri(Reg::RAX, -12);
    a.jmp(out);
    a.bind(grown);
    a.load(Size::B64, Reg::RAX, Mem::data(data::HEAP_BYTES));
    a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RDX);
    a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RSI);
    a.store(Size::B64, Mem::data(data::HEAP_BYTES), Reg::RAX);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
    a.jmp(out);
    // unlink: a directory fails with EPERM, where Linux says EISDIR.
    a.bind(case(87));
    let not_dir = a.new_label();
    a.call_m(mac("unlink"));
    a.movsx_rr(Size::B32, Reg::RAX, Reg::RAX);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
    a.jcc(Cond::Ne, out);
    a.call_m(mac("__error"));
    a.load_signed(Size::B32, Reg::RAX, Mem::base(Reg::RAX, 0));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 1);
    a.jcc(Cond::Ne, not_dir);
    a.mov_ri(Reg::RAX, 21);
    a.bind(not_dir);
    a.unary(crate::x64::Unary::Neg, Size::B64, Reg::RAX);
    a.jmp(out);
    // getdents64: one entry per call, read through a directory stream on a duplicate
    // of the descriptor, closed at the end.
    a.bind(case(217));
    let (have, entry, copy, copied) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
    a.load(Size::B64, Reg::RAX, Mem::data(data::DIR));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, have);
    a.call_m(mac("dup"));
    a.movsx_rr(Size::B32, Reg::RDI, Reg::RAX);
    a.call_m(mac("fdopendir"));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, out);
    a.store(Size::B64, Mem::data(data::DIR), Reg::RAX);
    a.bind(have);
    a.mov_rr(Size::B64, Reg::RDI, Reg::RAX);
    a.call_m(mac("readdir"));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, entry);
    a.load(Size::B64, Reg::RDI, Mem::data(data::DIR));
    a.store_imm(Size::B64, Mem::data(data::DIR), 0);
    a.call_m(mac("closedir"));
    a.mov_ri(Reg::RAX, 0);
    a.jmp(out);
    // struct dirent { ino: u64, seekoff: u64, reclen: u16, namlen: u16, type: u8, name }
    // -> struct linux_dirent64 { ino: u64, off: i64, reclen: u16, type: u8, name }
    a.bind(entry);
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RBP, -16));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RAX, 0));
    a.store(Size::B64, Mem::base(Reg::RSI, 0), Reg::RCX);
    a.store_imm(Size::B64, Mem::base(Reg::RSI, 8), 0);
    a.load(Size::B8, Reg::RCX, Mem::base(Reg::RAX, 20));
    a.store(Size::B8, Mem::base(Reg::RSI, 18), Reg::RCX);
    a.load(Size::B16, Reg::R11, Mem::base(Reg::RAX, 18));
    a.mov_ri(Reg::RCX, 0);
    a.bind(copy);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::R11);
    a.jcc(Cond::Ae, copied);
    a.load(Size::B8, Reg::RDX, Mem::indexed(Reg::RAX, Reg::RCX, 1, 21));
    a.store(Size::B8, Mem::indexed(Reg::RSI, Reg::RCX, 1, 19), Reg::RDX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.jmp(copy);
    a.bind(copied);
    a.store_imm(Size::B8, Mem::indexed(Reg::RSI, Reg::RCX, 1, 19), 0);
    a.lea(Reg::RAX, Mem::base(Reg::R11, 19 + 1 + 7));
    a.alu_ri(Alu::And, Size::B64, Reg::RAX, -8);
    a.store(Size::B16, Mem::base(Reg::RSI, 16), Reg::RAX);
    a.jmp(out);
    // clock_gettime: CLOCK_MONOTONIC is 6 on macOS.
    a.bind(case(228));
    let realtime = a.new_label();
    a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
    a.jcc(Cond::E, realtime);
    a.mov_ri(Reg::RDI, 6);
    a.bind(realtime);
    a.call_m(mac("clock_gettime"));
    a.jmp(int);
    a.bind(case(231));
    a.call_m(mac("_exit"));
    a.int3();
    // An int result is sign-extended; -1 becomes -errno.
    a.bind(int);
    a.movsx_rr(Size::B32, Reg::RAX, Reg::RAX);
    a.bind(long);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, -1);
    a.jcc(Cond::Ne, out);
    a.call_m(mac("__error"));
    a.load_signed(Size::B32, Reg::RAX, Mem::base(Reg::RAX, 0));
    a.unary(crate::x64::Unary::Neg, Size::B64, Reg::RAX);
    a.bind(out);
    a.lea(Reg::RSP, Mem::base(Reg::RBP, -8 * saved.len() as i32));
    for r in saved.iter().rev() {
        a.pop(*r);
    }
    a.pop(Reg::RBP);
    a.ret();
}

#[cfg(all(test, target_arch = "x86_64", any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use crate::x64::{Alu, Cond, Mem, Reg, Size};

    /// Link a program whose `main` is written by `body`, with leak checking, run it,
    /// and return (exit code, stderr).
    fn run_asm(name: &str, body: impl FnOnce(&mut Asm, Runtime, &mut Strings)) -> (i32, String) {
        let mut a = Asm::new();
        let rt = Runtime { print: a.new_label(), eprint: a.new_label(), trap: a.new_label(), trap_code: a.new_label(), alloc: a.new_label(), free: a.new_label(), trace: a.new_label(), code: a.new_label() };
        let mut strings = Strings::default();
        a.bind(rt.code);
        let main = a.new_label();
        a.bind(main);
        body(&mut a, rt, &mut strings);
        let opts = RuntimeOptions { check_leaks: true, debug: false };
        #[cfg(windows)]
        let entry = emit_windows(&mut a, main, rt, &mut strings, opts);
        #[cfg(target_os = "linux")]
        let entry = emit_linux(&mut a, main, rt, &mut strings, opts);
        crate::codegen::trace_table(&mut a, rt, &Default::default(), &[]);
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
            pdb: None,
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

// ------------------------------------------------------------ shared helpers

/// Labels of the target-independent helpers used by generated code.
#[derive(Clone, Copy)]
pub struct Helpers {
    /// (rdi: value, rsi: 1 if signed) -> Str
    pub show_int: Label,
    /// (rdi: code point) -> Str
    pub show_char: Label,
    /// (rdi: Str, rsi: Str) -> 0 or 1
    pub str_eq: Label,
    /// (rdi: pointer to n Str pointers, rsi: n) -> Str
    pub concat: Label,
    /// (rdi: List, owned; rsi: element, borrowed; rdx: 1 if elements are heap values) -> (unit, List)
    pub list_push: Label,
    /// (rdi: List, owned; rsi: heap flag; rdx: extra capacity) -> a unique List with room for `rdx` more
    pub unique: Label,
    /// (rdi: List, owned; rsi: index; rdx: element, borrowed; rcx: heap flag) -> (unit, List)
    pub insert: Label,
    /// (rdi: List, owned; rsi: index; rdx: heap flag) -> (element, List)
    pub remove: Label,
    /// (rdi: List, owned; rsi: index; rdx: element, borrowed; rcx: heap flag; r8: element drop) -> (unit, List)
    pub set: Label,
    /// (rdi: Str, rsi: Str) -> 0 less, 1 equal, 2 greater
    pub str_cmp: Label,
    /// (rdi: size) -> zeroed block
    pub zalloc: Label,
    /// (rdi: Str) -> NUL-terminated copy
    pub to_c: Label,
    /// (rdi: NUL-terminated bytes) -> Str
    pub from_c: Label,
    /// (rdi: Str, rsi: byte lo, rdx: byte hi) -> Str; traps off character boundaries
    pub byte_slice: Label,
    /// (rdi: Str, rsi: char lo, rdx: char hi) -> Str; traps when out of bounds
    pub str_slice: Label,
    /// (rdi: List, rsi: lo, rdx: hi, rcx: heap flag) -> List; traps when out of bounds
    pub list_slice: Label,
    /// (rdi: List, rsi: List, rdx: 1 if the elements are strings) -> 0 or 1
    pub list_eq: Label,
    /// (rdi: Bytes, rsi: lo, rdx: hi) -> Bytes; traps when out of bounds
    pub bytes_slice: Label,
    /// (rdi: List[Int]) -> Bytes of the low bytes of the values
    pub bytes_of: Label,
}

impl Helpers {
    pub fn new(a: &mut Asm) -> Helpers {
        Helpers {
            show_int: a.new_label(),
            show_char: a.new_label(),
            str_eq: a.new_label(),
            concat: a.new_label(),
            list_push: a.new_label(),
            unique: a.new_label(),
            insert: a.new_label(),
            remove: a.new_label(),
            set: a.new_label(),
            str_cmp: a.new_label(),
            zalloc: a.new_label(),
            to_c: a.new_label(),
            from_c: a.new_label(),
            byte_slice: a.new_label(),
            str_slice: a.new_label(),
            list_slice: a.new_label(),
            list_eq: a.new_label(),
            bytes_slice: a.new_label(),
            bytes_of: a.new_label(),
        }
    }
}

/// `if [r] >= 0 { [r] += 1 }`: negative counts mark immortal objects. Clobbers r11.
pub fn emit_dup(a: &mut Asm, r: Reg) {
    let skip = a.new_label();
    a.load(Size::B64, Reg::R11, Mem::base(r, 0));
    a.test_rr(Size::B64, Reg::R11, Reg::R11);
    a.jcc(Cond::S, skip);
    a.alu_ri(Alu::Add, Size::B64, Reg::R11, 1);
    a.store(Size::B64, Mem::base(r, 0), Reg::R11);
    a.bind(skip);
}

/// Copy `len` bytes from `src` to `dst`; all three registers are advanced. Clobbers rax.
fn copy_bytes(a: &mut Asm, dst: Reg, src: Reg, len: Reg) {
    let top = a.new_label();
    let done = a.new_label();
    a.bind(top);
    a.test_rr(Size::B64, len, len);
    a.jcc(Cond::E, done);
    a.load(Size::B8, Reg::RAX, Mem::base(src, 0));
    a.store(Size::B8, Mem::base(dst, 0), Reg::RAX);
    a.alu_ri(Alu::Add, Size::B64, src, 1);
    a.alu_ri(Alu::Add, Size::B64, dst, 1);
    a.alu_ri(Alu::Sub, Size::B64, len, 1);
    a.jmp(top);
    a.bind(done);
}

/// Emit the helpers. Each is entered with rsp 8 mod 16 and keeps its calls aligned.
/// `oob` is the out-of-bounds message.
/// Emit the shared helpers; `remap`: lists grow with `mremap` (Linux and macOS).
pub fn emit_helpers(a: &mut Asm, rt: Runtime, h: Helpers, oob: Label, remap: bool) {
    emit_show_int(a, rt, h.show_int);
    emit_show_char(a, rt, h.show_char);
    emit_str_eq(a, h.str_eq);
    emit_concat(a, rt, h.concat);
    emit_list_push(a, rt, h.list_push, remap);
    emit_list_helpers(a, rt, h, oob);
    emit_c_helpers(a, rt, h);
    emit_slices(a, rt, h, oob);
    emit_list_eq(a, h);
}

/// Element-wise equality: words compared directly, or strings with `str_eq`.
fn emit_list_eq(a: &mut Asm, h: Helpers) {
    a.align(16, 0xCC);
    a.bind(h.list_eq);
    let (differ, same, top, word, next) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
    a.push(Reg::RBX);
    a.push(Reg::R12);
    a.push(Reg::R13);
    a.push(Reg::R14);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.mov_rr(Size::B64, Reg::R12, Reg::RSI);
    a.mov_rr(Size::B64, Reg::R14, Reg::RDX);
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, 8));
    a.alu_rm(Alu::Cmp, Size::B64, Reg::RAX, Mem::base(Reg::R12, 8));
    a.jcc(Cond::Ne, differ);
    a.mov_ri(Reg::R13, 0);
    a.bind(top);
    a.alu_rm(Alu::Cmp, Size::B64, Reg::R13, Mem::base(Reg::RBX, 8));
    a.jcc(Cond::Ae, same);
    a.load(Size::B64, Reg::RDI, Mem::indexed(Reg::RBX, Reg::R13, 8, 24));
    a.load(Size::B64, Reg::RSI, Mem::indexed(Reg::R12, Reg::R13, 8, 24));
    a.test_rr(Size::B64, Reg::R14, Reg::R14);
    a.jcc(Cond::E, word);
    a.call(h.str_eq);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, differ);
    a.jmp(next);
    a.bind(word);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RDI, Reg::RSI);
    a.jcc(Cond::Ne, differ);
    a.bind(next);
    a.alu_ri(Alu::Add, Size::B64, Reg::R13, 1);
    a.jmp(top);
    a.bind(same);
    a.mov_ri(Reg::RAX, 1);
    let out = a.new_label();
    a.jmp(out);
    a.bind(differ);
    a.mov_ri(Reg::RAX, 0);
    a.bind(out);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
    a.pop(Reg::R14);
    a.pop(Reg::R13);
    a.pop(Reg::R12);
    a.pop(Reg::RBX);
    a.ret();
}

/// `rax = new string of rdx bytes copied from rsi`. Clobbers rcx, rdx, rdi, r8.
fn new_str_from(a: &mut Asm, rt: Runtime) {
    a.push(Reg::RSI);
    a.push(Reg::RDX);
    a.lea(Reg::RDI, Mem::base(Reg::RDX, 16));
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.call(rt.alloc);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
    a.pop(Reg::RDX);
    a.pop(Reg::RSI);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RDX);
    let (top, done) = (a.new_label(), a.new_label());
    a.mov_ri(Reg::RCX, 0);
    a.bind(top);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
    a.jcc(Cond::Ae, done);
    a.load(Size::B8, Reg::R8, Mem::indexed(Reg::RSI, Reg::RCX, 1, 0));
    a.store(Size::B8, Mem::indexed(Reg::RAX, Reg::RCX, 1, 16), Reg::R8);
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.jmp(top);
    a.bind(done);
}

/// Substrings and sublists. Entered with rsp 8 mod 16.
fn emit_slices(a: &mut Asm, rt: Runtime, h: Helpers, oob: Label) {
    let fail = |a: &mut Asm| {
        a.lea(Reg::RDI, Mem::Label(oob));
        a.call(rt.trap);
    };
    // Is the byte at [r] a UTF-8 continuation byte? Sets ZF clear (Ne) when it is.
    let continuation = |a: &mut Asm, m: Mem| {
        a.load(Size::B8, Reg::R8, m);
        a.alu_ri(Alu::And, Size::B64, Reg::R8, 0xC0);
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R8, 0x80);
    };

    // byte_slice: 0 <= lo <= hi <= len, both on character boundaries.
    a.align(16, 0xCC);
    a.bind(h.byte_slice);
    {
        let (bad, lo_ok, hi_ok) = (a.new_label(), a.new_label(), a.new_label());
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RSI, Reg::RDX);
        a.jcc(Cond::A, bad);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::A, bad);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RSI, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::E, lo_ok);
        continuation(a, Mem::indexed(Reg::RDI, Reg::RSI, 1, 16));
        a.jcc(Cond::E, bad);
        a.bind(lo_ok);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::E, hi_ok);
        continuation(a, Mem::indexed(Reg::RDI, Reg::RDX, 1, 16));
        a.jcc(Cond::E, bad);
        a.bind(hi_ok);
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::RSI);
        a.lea(Reg::RSI, Mem::indexed(Reg::RDI, Reg::RSI, 1, 16));
        new_str_from(a, rt);
        a.ret();
        a.bind(bad);
        fail(a);
    }

    // bytes_slice: 0 <= lo <= hi <= len (unsigned comparisons catch negative bounds).
    a.align(16, 0xCC);
    a.bind(h.bytes_slice);
    {
        let bad = a.new_label();
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RSI, Reg::RDX);
        a.jcc(Cond::A, bad);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::A, bad);
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::RSI);
        a.lea(Reg::RSI, Mem::indexed(Reg::RDI, Reg::RSI, 1, 16));
        new_str_from(a, rt);
        a.ret();
        a.bind(bad);
        fail(a);
    }

    // bytes_of: a new object of the list's length, each byte the low 8 bits of an element.
    a.align(16, 0xCC);
    a.bind(h.bytes_of);
    {
        let (top, done) = (a.new_label(), a.new_label());
        a.push(Reg::RBX);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, 8));
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 16);
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RBX, 8));
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
        a.mov_ri(Reg::RDX, 0);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RCX);
        a.jcc(Cond::Ae, done);
        a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RBX, Reg::RDX, 8, 24));
        a.store(Size::B8, Mem::indexed(Reg::RAX, Reg::RDX, 1, 16), Reg::R8);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
        a.jmp(top);
        a.bind(done);
        a.pop(Reg::RBX);
        a.ret();
    }

    // str_slice: walk code points to the byte offsets of lo and hi.
    a.align(16, 0xCC);
    a.bind(h.str_slice);
    {
        let (bad, find_hi, found_lo, walk, done, skip) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.test_rr(Size::B64, Reg::RSI, Reg::RSI);
        a.jcc(Cond::S, bad);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RSI, Reg::RDX);
        a.jcc(Cond::G, bad);
        // r9: byte cursor, r10: code points seen, r11: byte offset of lo.
        a.mov_ri(Reg::R9, 0);
        a.mov_ri(Reg::R10, 0);
        a.mov_ri(Reg::R11, -1);
        a.bind(walk);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R10, Reg::RSI);
        a.jcc(Cond::Ne, found_lo);
        a.test_rr(Size::B64, Reg::R11, Reg::R11);
        a.jcc(Cond::Ns, found_lo);
        a.mov_rr(Size::B64, Reg::R11, Reg::R9);
        a.bind(found_lo);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::R10, Reg::RDX);
        a.jcc(Cond::E, find_hi);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R9, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::Ae, bad);
        // Advance one code point: one byte, then any continuation bytes.
        a.alu_ri(Alu::Add, Size::B64, Reg::R9, 1);
        a.bind(skip);
        let next = a.new_label();
        a.alu_rm(Alu::Cmp, Size::B64, Reg::R9, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::Ae, next);
        continuation(a, Mem::indexed(Reg::RDI, Reg::R9, 1, 16));
        a.jcc(Cond::Ne, next);
        a.alu_ri(Alu::Add, Size::B64, Reg::R9, 1);
        a.jmp(skip);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::R10, 1);
        a.jmp(walk);
        a.bind(find_hi);
        a.mov_rr(Size::B64, Reg::RDX, Reg::R9);
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::R11);
        a.lea(Reg::RSI, Mem::indexed(Reg::RDI, Reg::R11, 1, 16));
        new_str_from(a, rt);
        a.jmp(done);
        a.bind(bad);
        fail(a);
        a.bind(done);
        a.ret();
    }

    // list_slice: a new list holding new references to elements lo..hi.
    a.align(16, 0xCC);
    a.bind(h.list_slice);
    {
        let bad = a.new_label();
        a.test_rr(Size::B64, Reg::RSI, Reg::RSI);
        a.jcc(Cond::S, bad);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RSI, Reg::RDX);
        a.jcc(Cond::G, bad);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(Reg::RDI, 8));
        a.jcc(Cond::A, bad);
        a.push(Reg::RBX);
        a.push(Reg::R12);
        a.push(Reg::R13);
        a.lea(Reg::RBX, Mem::indexed(Reg::RDI, Reg::RSI, 8, 24));
        a.mov_rr(Size::B64, Reg::R12, Reg::RDX);
        a.alu_rr(Alu::Sub, Size::B64, Reg::R12, Reg::RSI);
        a.mov_rr(Size::B64, Reg::R13, Reg::RCX);
        a.lea(Reg::RDI, Mem::indexed(Reg::R12, Reg::R12, 8, 24));
        a.alu_rr(Alu::Sub, Size::B64, Reg::RDI, Reg::R12);
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::R12);
        a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::R12);
        let (top, done, plain) = (a.new_label(), a.new_label(), a.new_label());
        a.mov_ri(Reg::RCX, 0);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::R12);
        a.jcc(Cond::Ae, done);
        a.load(Size::B64, Reg::RDX, Mem::indexed(Reg::RBX, Reg::RCX, 8, 0));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RCX, 8, 24), Reg::RDX);
        a.test_rr(Size::B64, Reg::R13, Reg::R13);
        a.jcc(Cond::E, plain);
        emit_dup(a, Reg::RDX);
        a.bind(plain);
        a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
        let again = a.new_label();
        a.bind(again);
        a.jmp(top);
        a.bind(done);
        a.pop(Reg::R13);
        a.pop(Reg::R12);
        a.pop(Reg::RBX);
        a.ret();
        a.bind(bad);
        fail(a);
    }
}

/// Raw memory and C strings.
fn emit_c_helpers(a: &mut Asm, rt: Runtime, h: Helpers) {
    // zalloc: allocate, then clear byte by byte.
    a.align(16, 0xCC);
    a.bind(h.zalloc);
    a.push(Reg::RBX);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.call(rt.alloc);
    let (top, done) = (a.new_label(), a.new_label());
    a.mov_ri(Reg::RCX, 0);
    a.bind(top);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RBX);
    a.jcc(Cond::Ae, done);
    a.store_imm(Size::B8, Mem::indexed(Reg::RAX, Reg::RCX, 1, 0), 0);
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.jmp(top);
    a.bind(done);
    a.pop(Reg::RBX);
    a.ret();

    // to_c: the string's bytes and a NUL.
    a.align(16, 0xCC);
    a.bind(h.to_c);
    a.push(Reg::RBX);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, 8));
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

    // from_c: measure, then copy into a new string.
    a.align(16, 0xCC);
    a.bind(h.from_c);
    a.push(Reg::RBX);
    a.push(Reg::R12);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
    a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
    let (len_top, len_done) = (a.new_label(), a.new_label());
    a.mov_ri(Reg::R12, 0);
    a.bind(len_top);
    a.load(Size::B8, Reg::RAX, Mem::indexed(Reg::RBX, Reg::R12, 1, 0));
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::E, len_done);
    a.alu_ri(Alu::Add, Size::B64, Reg::R12, 1);
    a.jmp(len_top);
    a.bind(len_done);
    a.lea(Reg::RDI, Mem::base(Reg::R12, 16));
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

/// Digits into a stack buffer, then a fresh string.
fn emit_show_int(a: &mut Asm, rt: Runtime, at: Label) {
    a.align(16, 0xCC);
    a.bind(at);
    // Frame: [rsp] start of the digits, [rsp+8] length, [rsp+16..48] digits.
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
    a.mov_ri(Reg::R8, 0);
    let pos = a.new_label();
    a.test_rr(Size::B64, Reg::RSI, Reg::RSI);
    a.jcc(Cond::E, pos);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ns, pos);
    a.mov_ri(Reg::R8, 1);
    // i64::MIN negates to itself, which is the right magnitude when divided unsigned.
    a.unary(crate::x64::Unary::Neg, Size::B64, Reg::RAX);
    a.bind(pos);
    a.lea(Reg::R9, Mem::base(Reg::RSP, 48));
    a.mov_ri(Reg::RCX, 10);
    let digit = a.new_label();
    a.bind(digit);
    a.mov_ri(Reg::RDX, 0);
    a.unary(crate::x64::Unary::Div, Size::B64, Reg::RCX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDX, b'0' as i32);
    a.alu_ri(Alu::Sub, Size::B64, Reg::R9, 1);
    a.store(Size::B8, Mem::base(Reg::R9, 0), Reg::RDX);
    a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
    a.jcc(Cond::Ne, digit);
    let positive = a.new_label();
    a.test_rr(Size::B64, Reg::R8, Reg::R8);
    a.jcc(Cond::E, positive);
    a.alu_ri(Alu::Sub, Size::B64, Reg::R9, 1);
    a.mov_ri(Reg::RDX, b'-' as i64);
    a.store(Size::B8, Mem::base(Reg::R9, 0), Reg::RDX);
    a.bind(positive);
    a.lea(Reg::R10, Mem::base(Reg::RSP, 48));
    a.alu_rr(Alu::Sub, Size::B64, Reg::R10, Reg::R9);
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::R9);
    a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::R10);
    a.lea(Reg::RDI, Mem::base(Reg::R10, 16));
    a.call(rt.alloc);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.load(Size::B64, Reg::R10, Mem::base(Reg::RSP, 8));
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::R10);
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RSP, 0));
    a.lea(Reg::RDI, Mem::base(Reg::RAX, 16));
    a.mov_rr(Size::B64, Reg::RDX, Reg::RAX);
    copy_bytes(a, Reg::RDI, Reg::RSI, Reg::R10);
    a.mov_rr(Size::B64, Reg::RAX, Reg::RDX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
    a.ret();
}

/// UTF-8 encoding of one code point.
fn emit_show_char(a: &mut Asm, rt: Runtime, at: Label) {
    a.align(16, 0xCC);
    a.bind(at);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 24);
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RDI);
    a.mov_ri(Reg::RDI, 20);
    a.call(rt.alloc);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 0));
    let (two, three, four, done) = (a.new_label(), a.new_label(), a.new_label(), a.new_label());
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, 0x80);
    a.jcc(Cond::Ae, two);
    a.store(Size::B8, Mem::base(Reg::RAX, 16), Reg::RCX);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 1);
    a.jmp(done);
    // Lead byte: (cp >> shift) | tag. Continuation byte: 0x80 | (cp >> shift) & 0x3F.
    let lead = |a: &mut Asm, shift: u8, tag: i32| {
        a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
        a.shift_ri(Shift::Shr, Size::B64, Reg::RDX, shift);
        a.alu_ri(Alu::Or, Size::B64, Reg::RDX, tag);
        a.store(Size::B8, Mem::base(Reg::RAX, 16), Reg::RDX);
    };
    let cont = |a: &mut Asm, off: i32, shift: u8| {
        a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
        if shift > 0 {
            a.shift_ri(Shift::Shr, Size::B64, Reg::RDX, shift);
        }
        a.alu_ri(Alu::And, Size::B64, Reg::RDX, 0x3F);
        a.alu_ri(Alu::Or, Size::B64, Reg::RDX, 0x80);
        a.store(Size::B8, Mem::base(Reg::RAX, off), Reg::RDX);
    };
    a.bind(two);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, 0x800);
    a.jcc(Cond::Ae, three);
    lead(a, 6, 0xC0);
    cont(a, 17, 0);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 2);
    a.jmp(done);
    a.bind(three);
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, 0x10000);
    a.jcc(Cond::Ae, four);
    lead(a, 12, 0xE0);
    cont(a, 17, 6);
    cont(a, 18, 0);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 3);
    a.jmp(done);
    a.bind(four);
    lead(a, 18, 0xF0);
    cont(a, 17, 12);
    cont(a, 18, 6);
    cont(a, 19, 0);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 4);
    a.bind(done);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 24);
    a.ret();
}

/// Same length and same bytes.
fn emit_str_eq(a: &mut Asm, at: Label) {
    a.align(16, 0xCC);
    a.bind(at);
    let (no, yes, top) = (a.new_label(), a.new_label(), a.new_label());
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDI, 8));
    a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSI, 8));
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
    a.jcc(Cond::Ne, no);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 16);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSI, 16);
    a.bind(top);
    a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
    a.jcc(Cond::E, yes);
    a.load(Size::B8, Reg::RAX, Mem::base(Reg::RDI, 0));
    a.load(Size::B8, Reg::RDX, Mem::base(Reg::RSI, 0));
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RDX);
    a.jcc(Cond::Ne, no);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 1);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSI, 1);
    a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
    a.jmp(top);
    a.bind(yes);
    a.mov_ri(Reg::RAX, 1);
    a.ret();
    a.bind(no);
    a.mov_ri(Reg::RAX, 0);
    a.ret();
}

/// Total length, one allocation, copy every part.
fn emit_concat(a: &mut Asm, rt: Runtime, at: Label) {
    a.align(16, 0xCC);
    a.bind(at);
    // Frame: [rsp] parts, [rsp+8] n, [rsp+16] total length.
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 24);
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RDI);
    a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RSI);
    a.mov_ri(Reg::RAX, 0);
    a.mov_ri(Reg::RCX, 0);
    let (sum, summed) = (a.new_label(), a.new_label());
    a.bind(sum);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RSI);
    a.jcc(Cond::Ae, summed);
    a.load(Size::B64, Reg::RDX, Mem::indexed(Reg::RDI, Reg::RCX, 8, 0));
    a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::base(Reg::RDX, 8));
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.jmp(sum);
    a.bind(summed);
    a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RAX);
    a.lea(Reg::RDI, Mem::base(Reg::RAX, 16));
    a.call(rt.alloc);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 16));
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
    a.mov_rr(Size::B64, Reg::R8, Reg::RAX);
    a.lea(Reg::RDI, Mem::base(Reg::RAX, 16));
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RSP, 0));
    a.load(Size::B64, Reg::R10, Mem::base(Reg::RSP, 8));
    let (part, done) = (a.new_label(), a.new_label());
    a.bind(part);
    a.test_rr(Size::B64, Reg::R10, Reg::R10);
    a.jcc(Cond::E, done);
    a.load(Size::B64, Reg::RDX, Mem::base(Reg::R9, 0));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDX, 8));
    a.lea(Reg::RSI, Mem::base(Reg::RDX, 16));
    copy_bytes(a, Reg::RDI, Reg::RSI, Reg::RCX);
    a.alu_ri(Alu::Add, Size::B64, Reg::R9, 8);
    a.alu_ri(Alu::Sub, Size::B64, Reg::R10, 1);
    a.jmp(part);
    a.bind(done);
    a.mov_rr(Size::B64, Reg::RAX, Reg::R8);
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 24);
    a.ret();
}

/// Append in place when the list is unique and has spare capacity; otherwise
/// grow into a new list. Returns the list.
fn emit_list_push(a: &mut Asm, rt: Runtime, at: Label, remap: bool) {
    a.align(16, 0xCC);
    a.bind(at);
    // Frame: [rsp] list, [rsp+8] element, [rsp+16] heap flag, [rsp+24] result list, [rsp+32] capacity.
    a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
    a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RDI);
    a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RSI);
    a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RDX);
    let (grow, append) = (a.new_label(), a.new_label());
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RDI, 0));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 1);
    a.jcc(Cond::Ne, grow);
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDI, 8));
    a.alu_rm(Alu::Cmp, Size::B64, Reg::RCX, Mem::base(Reg::RDI, 16));
    a.jcc(Cond::Ae, grow);
    a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RDI);
    a.jmp(append);
    // New list with capacity max(4, 2 * len).
    a.bind(grow);
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDI, 8));
    a.alu_rr(Alu::Add, Size::B64, Reg::RCX, Reg::RCX);
    a.mov_ri(Reg::RDX, 4);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
    a.cmov(Cond::B, Size::B64, Reg::RCX, Reg::RDX);
    a.store(Size::B64, Mem::base(Reg::RSP, 32), Reg::RCX);
    if remap {
        // A unique list in a mapping of its own grows with `mremap`, without copying (macOS: where
        // the mapping ends, or not at all).
        let copy_new = a.new_label();
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RDI, 0));
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 1);
        a.jcc(Cond::Ne, copy_new);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RDI, -16));
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, LARGE as i32);
        a.jcc(Cond::Ne, copy_new);
        // The new size: the header, the list and its elements, rounded as `alloc` does.
        a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
        a.shift_ri(Shift::Shl, Size::B64, Reg::RDX, 3);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 40 + LARGE_ALIGN - 1);
        a.alu_ri(Alu::And, Size::B64, Reg::RDX, -LARGE_ALIGN);
        a.load(Size::B64, Reg::RSI, Mem::base(Reg::RDI, -8));
        a.alu_ri(Alu::Sub, Size::B64, Reg::RDI, 16);
        a.mov_ri(Reg::R10, 1); // MREMAP_MAYMOVE
        a.mov_ri(Reg::RAX, SYS_MREMAP);
        a.syscall();
        a.mov_ri(Reg::R11, -4096);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::R11);
        a.jcc(Cond::A, copy_new);
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RDX);
        a.lea(Reg::RAX, Mem::base(Reg::RAX, 16));
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 32));
        a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::RCX);
        a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RAX);
        a.jmp(append);
        a.bind(copy_new);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 32));
    }
    a.mov_rr(Size::B64, Reg::RDI, Reg::RCX);
    a.shift_ri(Shift::Shl, Size::B64, Reg::RDI, 3);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 24);
    a.call(rt.alloc);
    a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RAX);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 32));
    a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::RCX);
    a.load(Size::B64, Reg::RSI, Mem::base(Reg::RSP, 0));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSI, 8));
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
    // Copy the elements; copies out of a shared list are new references.
    let (copy, dup, copied) = (a.new_label(), a.new_label(), a.new_label());
    a.mov_ri(Reg::RDX, 0);
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RSP, 16));
    a.test_rr(Size::B64, Reg::R9, Reg::R9);
    a.jcc(Cond::E, copy);
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RSI, 0));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::R9, 1);
    a.jcc(Cond::Ne, dup);
    a.bind(copy);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RCX);
    a.jcc(Cond::Ae, copied);
    a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RSI, Reg::RDX, 8, 24));
    a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), Reg::R8);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
    a.jmp(copy);
    a.bind(dup);
    a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RCX);
    a.jcc(Cond::Ae, copied);
    a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RSI, Reg::RDX, 8, 24));
    a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), Reg::R8);
    emit_dup(a, Reg::R8);
    a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
    a.jmp(dup);
    a.bind(copied);
    // Release the old list: freed when unique (its elements moved), otherwise one reference less.
    let (shared, released) = (a.new_label(), a.new_label());
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RSI, 0));
    a.alu_ri(Alu::Cmp, Size::B64, Reg::R9, 1);
    a.jcc(Cond::Ne, shared);
    a.mov_rr(Size::B64, Reg::RDI, Reg::RSI);
    a.call(rt.free);
    a.jmp(released);
    a.bind(shared);
    a.alu_ri(Alu::Sub, Size::B64, Reg::R9, 1);
    a.store(Size::B64, Mem::base(Reg::RSI, 0), Reg::R9);
    a.bind(released);
    // Append. The element is borrowed: the list stores a new reference to it.
    a.bind(append);
    let scalar = a.new_label();
    a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSP, 8));
    a.load(Size::B64, Reg::R9, Mem::base(Reg::RSP, 16));
    a.test_rr(Size::B64, Reg::R9, Reg::R9);
    a.jcc(Cond::E, scalar);
    emit_dup(a, Reg::RDX);
    a.bind(scalar);
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 24));
    a.load(Size::B64, Reg::RCX, Mem::base(Reg::RAX, 8));
    a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RCX, 8, 24), Reg::RDX);
    a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
    a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 24));
    a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
    a.ret();
}

/// Trap unless `index < len` (`<=` when `inclusive`).
fn bounds(a: &mut Asm, rt: Runtime, oob: Label, list: Reg, index: Reg, inclusive: bool) {
    a.alu_rm(Alu::Cmp, Size::B64, index, Mem::base(list, 8));
    let ok = a.new_label();
    a.jcc(if inclusive { Cond::Be } else { Cond::B }, ok);
    a.lea(Reg::RDI, Mem::Label(oob));
    a.call(rt.trap);
    a.bind(ok);
}

/// rax = the tuple `(first, list)`, both read from the frame.
fn result_pair(a: &mut Asm, rt: Runtime, first: Mem, list: Mem) {
    a.mov_ri(Reg::RDI, 24);
    a.call(rt.alloc);
    a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    a.load(Size::B64, Reg::RCX, first);
    a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
    a.load(Size::B64, Reg::RCX, list);
    a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::RCX);
}

/// Insert, remove and set on lists, and string ordering.
fn emit_list_helpers(a: &mut Asm, rt: Runtime, h: Helpers, oob: Label) {
    // unique: copy-on-write with spare capacity.
    a.align(16, 0xCC);
    a.bind(h.unique);
    {
        // Frame: [rsp] list, [rsp+8] heap flag, [rsp+16] new list.
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 24);
        a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RDI);
        a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RSI);
        let (copy, done) = (a.new_label(), a.new_label());
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RDI, 0));
        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 1);
        a.jcc(Cond::Ne, copy);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDI, 8));
        a.alu_rr(Alu::Add, Size::B64, Reg::RCX, Reg::RDX);
        a.alu_rm(Alu::Cmp, Size::B64, Reg::RCX, Mem::base(Reg::RDI, 16));
        a.jcc(Cond::A, copy);
        a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
        a.jmp(done);
        a.bind(copy);
        // Capacity max(4, 2 * (len + extra)).
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDI, 8));
        a.alu_rr(Alu::Add, Size::B64, Reg::RCX, Reg::RDX);
        a.alu_rr(Alu::Add, Size::B64, Reg::RCX, Reg::RCX);
        a.mov_ri(Reg::RDX, 4);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
        a.cmov(Cond::B, Size::B64, Reg::RCX, Reg::RDX);
        a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RCX);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RCX);
        a.shift_ri(Shift::Shl, Size::B64, Reg::RDI, 3);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 24);
        a.call(rt.alloc);
        a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSP, 16));
        a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::RCX);
        a.load(Size::B64, Reg::RSI, Mem::base(Reg::RSP, 0));
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RSI, 8));
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
        let (top, end, next) = (a.new_label(), a.new_label(), a.new_label());
        a.mov_ri(Reg::RDX, 0);
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RCX);
        a.jcc(Cond::Ae, end);
        a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RSI, Reg::RDX, 8, 24));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), Reg::R8);
        a.load(Size::B64, Reg::R9, Mem::base(Reg::RSP, 8));
        a.test_rr(Size::B64, Reg::R9, Reg::R9);
        a.jcc(Cond::E, next);
        a.load(Size::B64, Reg::R9, Mem::base(Reg::RSI, 0));
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R9, 1);
        a.jcc(Cond::E, next);
        emit_dup(a, Reg::R8);
        a.bind(next);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
        a.jmp(top);
        a.bind(end);
        a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RAX);
        let (shared, released) = (a.new_label(), a.new_label());
        a.load(Size::B64, Reg::R9, Mem::base(Reg::RSI, 0));
        a.alu_ri(Alu::Cmp, Size::B64, Reg::R9, 1);
        a.jcc(Cond::Ne, shared);
        a.mov_rr(Size::B64, Reg::RDI, Reg::RSI);
        a.call(rt.free);
        a.jmp(released);
        a.bind(shared);
        a.alu_ri(Alu::Sub, Size::B64, Reg::R9, 1);
        a.store(Size::B64, Mem::base(Reg::RSI, 0), Reg::R9);
        a.bind(released);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 16));
        a.bind(done);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 24);
        a.ret();
    }

    // insert: shift the tail up by one, store a new reference to the item.
    a.align(16, 0xCC);
    a.bind(h.insert);
    {
        // Frame: [rsp] list, [rsp+8] index, [rsp+16] item, [rsp+24] heap flag, [rsp+32] zero.
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
        a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RSI);
        a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RDX);
        a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RCX);
        a.store_imm(Size::B64, Mem::base(Reg::RSP, 32), 0);
        bounds(a, rt, oob, Reg::RDI, Reg::RSI, true);
        a.load(Size::B64, Reg::RSI, Mem::base(Reg::RSP, 24));
        a.mov_ri(Reg::RDX, 1);
        a.call(h.unique);
        a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RAX);
        // for i in (index..len).rev(): e[i + 1] = e[i]
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RAX, 8));
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSP, 8));
        let (top, end) = (a.new_label(), a.new_label());
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
        a.jcc(Cond::Be, end);
        a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RAX, Reg::RCX, 8, 16));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RCX, 8, 24), Reg::R8);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
        a.jmp(top);
        a.bind(end);
        let scalar = a.new_label();
        a.load(Size::B64, Reg::R8, Mem::base(Reg::RSP, 16));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), Reg::R8);
        a.load(Size::B64, Reg::R9, Mem::base(Reg::RSP, 24));
        a.test_rr(Size::B64, Reg::R9, Reg::R9);
        a.jcc(Cond::E, scalar);
        emit_dup(a, Reg::R8);
        a.bind(scalar);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RAX, 8));
        a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
        result_pair(a, rt, Mem::base(Reg::RSP, 32), Mem::base(Reg::RSP, 0));
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
        a.ret();
    }

    // remove: move the element out, shift the tail down by one.
    a.align(16, 0xCC);
    a.bind(h.remove);
    {
        // Frame: [rsp] list, [rsp+8] index, [rsp+16] removed element.
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 24);
        a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RSI);
        bounds(a, rt, oob, Reg::RDI, Reg::RSI, false);
        a.mov_rr(Size::B64, Reg::RSI, Reg::RDX);
        a.mov_ri(Reg::RDX, 0);
        a.call(h.unique);
        a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RAX);
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSP, 8));
        a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24));
        a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::R8);
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RAX, 8));
        a.alu_ri(Alu::Sub, Size::B64, Reg::RCX, 1);
        a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
        let (top, end) = (a.new_label(), a.new_label());
        a.bind(top);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RCX);
        a.jcc(Cond::Ae, end);
        a.load(Size::B64, Reg::R8, Mem::indexed(Reg::RAX, Reg::RDX, 8, 32));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), Reg::R8);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
        a.jmp(top);
        a.bind(end);
        result_pair(a, rt, Mem::base(Reg::RSP, 16), Mem::base(Reg::RSP, 0));
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 24);
        a.ret();
    }

    // set: replace one element, releasing the old one.
    a.align(16, 0xCC);
    a.bind(h.set);
    {
        // Frame: [rsp] list, [rsp+8] index, [rsp+16] item, [rsp+24] heap flag, [rsp+32] drop fn.
        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 56);
        a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RSI);
        a.store(Size::B64, Mem::base(Reg::RSP, 16), Reg::RDX);
        a.store(Size::B64, Mem::base(Reg::RSP, 24), Reg::RCX);
        a.store(Size::B64, Mem::base(Reg::RSP, 32), Reg::R8);
        bounds(a, rt, oob, Reg::RDI, Reg::RSI, false);
        a.load(Size::B64, Reg::RSI, Mem::base(Reg::RSP, 24));
        a.mov_ri(Reg::RDX, 0);
        a.call(h.unique);
        a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RAX);
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSP, 8));
        a.load(Size::B64, Reg::RDI, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24));
        let scalar = a.new_label();
        a.load(Size::B64, Reg::R8, Mem::base(Reg::RSP, 16));
        a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), Reg::R8);
        a.load(Size::B64, Reg::R9, Mem::base(Reg::RSP, 24));
        a.test_rr(Size::B64, Reg::R9, Reg::R9);
        a.jcc(Cond::E, scalar);
        emit_dup(a, Reg::R8);
        a.load(Size::B64, Reg::R11, Mem::base(Reg::RSP, 32));
        a.call_r(Reg::R11);
        a.bind(scalar);
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RSP, 0));
        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 56);
        a.ret();
    }

    // str_cmp: bytewise, then by length.
    a.align(16, 0xCC);
    a.bind(h.str_cmp);
    {
        let (less, greater, equal, top, shorter) = (a.new_label(), a.new_label(), a.new_label(), a.new_label(), a.new_label());
        a.load(Size::B64, Reg::RCX, Mem::base(Reg::RDI, 8));
        a.load(Size::B64, Reg::RDX, Mem::base(Reg::RSI, 8));
        a.mov_rr(Size::B64, Reg::R8, Reg::RCX);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
        a.jcc(Cond::Be, shorter);
        a.mov_rr(Size::B64, Reg::R8, Reg::RDX);
        a.bind(shorter);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 16);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSI, 16);
        a.bind(top);
        let tail = a.new_label();
        a.test_rr(Size::B64, Reg::R8, Reg::R8);
        a.jcc(Cond::E, tail);
        a.load(Size::B8, Reg::RAX, Mem::base(Reg::RDI, 0));
        a.load(Size::B8, Reg::R9, Mem::base(Reg::RSI, 0));
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::R9);
        a.jcc(Cond::B, less);
        a.jcc(Cond::A, greater);
        a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 1);
        a.alu_ri(Alu::Add, Size::B64, Reg::RSI, 1);
        a.alu_ri(Alu::Sub, Size::B64, Reg::R8, 1);
        a.jmp(top);
        a.bind(tail);
        a.alu_rr(Alu::Cmp, Size::B64, Reg::RCX, Reg::RDX);
        a.jcc(Cond::B, less);
        a.jcc(Cond::A, greater);
        a.bind(equal);
        a.mov_ri(Reg::RAX, 1);
        a.ret();
        a.bind(less);
        a.mov_ri(Reg::RAX, 0);
        a.ret();
        a.bind(greater);
        a.mov_ri(Reg::RAX, 2);
        a.ret();
    }
}
