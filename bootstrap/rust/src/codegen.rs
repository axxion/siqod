//! Native code generation: SIR -> x86-64.
//!
//! - Values are classified as integer-like (all integer widths, `Bool`, `Char`,
//!   `()`) or float. Integers are kept canonical in 64-bit registers: signed
//!   types sign-extended, unsigned types zero-extended.
//! - Register allocation is linear scan (Poletto & Sarkar) over SSA values with
//!   one conservative live interval each, from block-level liveness. Values live
//!   across a call get callee-saved registers or a stack slot.
//! - Block arguments and call arguments are placed with a parallel-move
//!   sequencer that breaks cycles through a scratch register.
//! - Arithmetic traps exactly where the interpreter does: overflow per width,
//!   division by zero, out-of-range shifts.
//!
//! Calling convention: System V AMD64 for Siqod-to-Siqod calls (integer
//! arguments in rdi, rsi, rdx, rcx, r8, r9; floats in xmm0-7; result in
//! rax/xmm0).
//!
//! Heap values are pointers to reference-counted objects (layouts below).
//! Each type gets a generated drop function; closures are called through a
//! trampoline that loads their captures. A negative count marks an immortal
//! (static) object, which `dup` and `drop` leave alone.
//!
//! | value          | layout                                        |
//! |----------------|-----------------------------------------------|
//! | struct, tuple  | `[rc][field 0][field 1]...`                   |
//! | enum           | `[rc][tag][fields of the variant]...`         |
//! | closure        | `[rc][trampoline][capture drop][captures]...` |
//! | list           | `[rc][len][cap][elements]...`                 |
//! | string         | `[rc][len][UTF-8 bytes]`                      |
//!
//! Enums without payloads are plain tags; payload-less variants of other
//! enums are static objects.

use std::collections::HashMap;

use crate::sir::{BinOp, BlockId, Const, Func, FuncId, INLINED, Inst, Program, SrcFile, Term, UnOp, Value, ValueDef};
use crate::tyctx::TyCtx;
use crate::types::{AdtId, IntTy, Lane, Ty, TyId};
use crate::x64::{Alu, Asm, Cond, Label, Mem, Pk, Reg, Shift, Size, Sse, Unary, Vop, Xmm};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    Int(IntTy),
    Float,
    /// A SIMD vector: an xmm register, or two frame slots.
    Vec(Lane),
}

/// What a move carries: an integer word, a float, or a 128-bit vector.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Mv {
    I,
    F,
    V,
}

/// The packed-lane kind of a vector's lanes.
fn pk(lane: Lane) -> Pk {
    match lane {
        Lane::U8 => Pk::B,
        Lane::I32 => Pk::D,
        Lane::I64 => Pk::Q,
        Lane::F32 => Pk::Ps,
        Lane::F64 => Pk::Pd,
    }
}

/// A builtin of a SIMD vector type (`I64x2.add`): its lanes and the operation.
fn vector_op(name: &str) -> Option<(Lane, &str)> {
    let (ty, op) = name.split_once('.')?;
    crate::types::VECTORS.iter().find(|v| v.0 == ty).map(|v| (v.1, op))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Loc {
    Reg(Reg),
    Xmm(Xmm),
    /// Spill slot index (8 bytes each, below the saved registers).
    Stack(u32),
}

/// Compiled program: one code section with a label per function.
pub struct Native {
    pub asm: Asm,
    pub funcs: HashMap<FuncId, Label>,
    /// Trap sites by code offset, with their messages.
    pub traps: Vec<(usize, String)>,
    /// Process entry point (executable targets).
    pub entry: Option<Label>,
    /// Size of the zero-initialized writable data section.
    pub data_size: u32,
    /// Foreign functions called, as (library, name); relocation symbol
    /// `import_base(target) + i` refers to entry `i`.
    pub imports: Vec<(String, String)>,
    /// Code offset after the last compiled function; the shared generated code follows.
    pub funcs_end: usize,
    /// What debuggers need (`dwarf`): the functions, their frames and the lines of their code.
    pub debug: crate::dwarf::Debug,
}

/// The data area of a `freestanding` program after `base` bytes: the console (its length, then
/// `runtime::CONSOLE` bytes), then the arena on a page. Returns (console, arena, data size).
pub fn freestanding_layout(base: u32) -> (u32, u32, u32) {
    let console = base.div_ceil(64) * 64;
    let arena = (console + 8 + crate::runtime::CONSOLE).div_ceil(4096) * 4096;
    (console, arena, arena + crate::runtime::ARENA)
}

/// What the generated code runs on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    /// In-process execution (tests): no runtime, traps are `ud2`.
    Jit,
    /// Windows x64 executable with the runtime from `runtime.rs`.
    Windows,
    /// Static Linux x86-64 executable using system calls directly.
    Linux,
    /// macOS AArch64 executable: the Linux runtime translated to AArch64,
    /// its system calls made through libSystem (`runtime::emit_macos`).
    MacOS,
    /// Static Linux AArch64 executable: the Linux runtime translated to AArch64 like the macOS one,
    /// its system calls renumbered (and the x86-64 calls AArch64 lacks rewritten) by a shim
    /// (`runtime::emit_linux_shim`).
    LinuxArm64,
    /// x86-64 without an operating system: an ELF image whose entry is a function returning a
    /// status, output in a console buffer, memory from a static arena (`runtime::emit_freestanding`).
    Freestanding,
    /// A WebAssembly module for WASI preview 1 runtimes (`wasm.rs`).
    Wasm,
}

impl Target {
    /// The executable target of the machine `siq` runs on.
    pub fn host() -> Target {
        if cfg!(windows) {
            Target::Windows
        } else if cfg!(target_os = "macos") {
            Target::MacOS
        } else {
            Target::Linux
        }
    }

    /// A `--target` name.
    pub fn parse(name: &str) -> Option<Target> {
        match name {
            "windows" => Some(Target::Windows),
            "linux" => Some(Target::Linux),
            "linux-arm64" => Some(Target::LinuxArm64),
            "macos" | "macos-arm64" => Some(Target::MacOS),
            "freestanding" => Some(Target::Freestanding),
            "wasm" => Some(Target::Wasm),
            _ => None,
        }
    }
}

/// Compile a program into an executable for `target`.
pub fn executable(prog: &Program, cx: &mut TyCtx, target: Target, opts: crate::runtime::RuntimeOptions) -> Result<Vec<u8>, Vec<String>> {
    match target {
        Target::Windows => crate::pe::build_exe(prog, cx, opts),
        Target::Linux | Target::LinuxArm64 => crate::elf::build_elf(prog, cx, target, opts),
        Target::MacOS => crate::macho::build_macho(prog, cx, opts),
        Target::Freestanding => crate::elf::build_freestanding(prog, cx, opts),
        Target::Wasm => crate::wasm::module(prog, cx, opts.check_leaks),
        Target::Jit => Err(vec!["the in-process target makes no executable".into()]),
    }
}

/// Runtime entry points the generated code calls.
#[derive(Clone, Copy)]
pub struct Runtime {
    pub print: Label,
    /// `print` on standard error.
    pub eprint: Label,
    pub trap: Label,
    /// `trap` with an explicit exit code in rsi.
    pub trap_code: Label,
    pub alloc: Label,
    pub free: Label,
    /// The table of return addresses for traces (`trace_table`).
    pub trace: Label,
    /// The start of the code: table offsets count from it.
    pub code: Label,
}

/// Static string objects, laid out like heap strings: `[rc = -1 | len | bytes]`.
#[derive(Default)]
pub struct Strings {
    pub list: Vec<(Label, String)>,
}

impl Strings {
    pub fn get(&mut self, a: &mut Asm, s: &str) -> Label {
        if let Some((l, _)) = self.list.iter().find(|(_, x)| x == s) {
            return *l;
        }
        let l = a.new_label();
        self.list.push((l, s.to_string()));
        l
    }

    pub fn emit(&self, a: &mut Asm) {
        for (l, s) in &self.list {
            a.align(8, 0);
            a.bind(*l);
            a.data(&(-1i64).to_le_bytes());
            a.data(&(s.len() as i64).to_le_bytes());
            a.data(s.as_bytes());
        }
    }
}

const INT_ARGS: [Reg; 6] = [Reg::RDI, Reg::RSI, Reg::RDX, Reg::RCX, Reg::R8, Reg::R9];
/// Allocatable integer registers. rax, rcx, rdx and r11 are scratch; rsp/rbp hold the frame.
const CALLER_SAVED: [Reg; 4] = [Reg::RSI, Reg::RDI, Reg::R8, Reg::R9];
const CALLEE_SAVED: [Reg; 5] = [Reg::RBX, Reg::R12, Reg::R13, Reg::R14, Reg::R15];
/// AArch64 has registers x86-64 lacks (`a64::GPR` past r15): x11-x15, which nothing else of the
/// translated code touches, and the callee-saved x24-x27.
const ARM_CALLER_SAVED: [Reg; 9] = [Reg::RSI, Reg::RDI, Reg::R8, Reg::R9, Reg(16), Reg(17), Reg(18), Reg(19), Reg(20)];
const ARM_CALLEE_SAVED: [Reg; 9] = [Reg::RBX, Reg::R12, Reg::R13, Reg::R14, Reg::R15, Reg(21), Reg(22), Reg(23), Reg(24)];
const FLOAT_POOL: [u8; 11] = [2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12];
const SCRATCH: Reg = Reg::R11;
const FSCRATCH: Xmm = Xmm(15);

/// Compile every function of the program that the native backend supports.
/// Unsupported functions (and functions calling them) are listed in the error.
pub fn compile(prog: &Program, cx: &mut TyCtx, target: Target, opts: crate::runtime::RuntimeOptions) -> Result<Native, Vec<String>> {
    let mut asm = Asm::new();
    if matches!(target, Target::MacOS | Target::LinuxArm64) {
        asm.arm = true;
        asm.shim = Some(asm.new_label());
    }
    let mut labels = HashMap::new();
    for i in 0..prog.funcs.len() {
        labels.insert(FuncId(i as u32), asm.new_label());
    }
    let rt = match target {
        Target::Jit | Target::Wasm => None,
        Target::Windows | Target::Linux | Target::LinuxArm64 | Target::MacOS | Target::Freestanding => {
            Some(Runtime { print: asm.new_label(), eprint: asm.new_label(), trap: asm.new_label(), trap_code: asm.new_label(), alloc: asm.new_label(), free: asm.new_label(), trace: asm.new_label(), code: asm.new_label() })
        }
    };
    if let Some(rt) = rt {
        asm.bind(rt.code);
    }
    let mut strings = Strings::default();
    let mut heap = HeapCtx::new(&mut asm);
    heap.libs = prog.externs.clone();
    heap.target = target;
    let mut errs = vec![];
    let mut traps = vec![];
    let mut trace = Trace::default();
    // Executables contain what `main` reaches; tests compile everything they can.
    let needed = match (target, prog.main) {
        (Target::Jit, _) => (0..prog.funcs.len()).collect::<Vec<_>>(),
        (_, Some(m)) => reachable(prog, m),
        (_, None) => return Err(vec!["the program has no `fn main`".into()]),
    };
    let layouts = Layouts::build(prog, &needed, cx);
    let mut closure_targets = std::collections::HashSet::new();
    for f in &prog.funcs {
        for v in &f.values {
            if let ValueDef::Inst(Inst::Closure(t, _)) = &v.def {
                closure_targets.insert(t.0 as usize);
            }
        }
    }
    let pairs = pair_returns(prog, &needed, cx, &closure_targets, target);
    for &i in &needed {
        if let Err(e) = check_supported(&prog.funcs[i], cx, rt.is_some(), closure_targets.contains(&i)) {
            errs.push(format!("{}: {e}", prog.funcs[i].name));
            continue;
        }
        let rewritten = native_form(&prog.funcs[i], i, &pairs, cx);
        let f = rewritten.as_ref().unwrap_or(&prog.funcs[i]);
        asm.align(16, 0xCC);
        asm.bind(labels[&FuncId(i as u32)]);
        let start = asm.pos() as u32;
        let mut g = FnGen::new(f, cx, &mut asm, &labels, &mut traps, rt, &mut strings, &mut heap, &layouts, &mut trace, &prog.files);
        g.emit_function();
        let k = trace.funcs.len() - 1;
        trace.funcs[k].2 = start;
        trace.funcs[k].3 = asm.pos() as u32;
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    let funcs_end = asm.pos();
    // Without an operating system there are no files, clocks, processes, sockets or C library.
    if target == Target::Freestanding && (heap.uses_sys || heap.uses_net || !heap.imports.is_empty()) {
        return Err(vec!["a `freestanding` program has no operating system: only `core`, `task` and `io.print` (to the console) are there".into()]);
    }
    if let Some(rt) = rt {
        heap.emit(&mut asm, prog, cx, rt, &labels, &mut strings).map_err(|e| vec![e])?;
        let oob = strings.get(&mut asm, "index out of bounds");
        crate::runtime::emit_helpers(&mut asm, rt, heap.helpers, oob, matches!(target, Target::Linux | Target::LinuxArm64 | Target::MacOS));
        if heap.uses_sys {
            match target {
                Target::Windows => crate::sys::emit_windows(&mut asm, rt, heap.sys, &mut strings),
                Target::Linux | Target::LinuxArm64 | Target::MacOS => crate::sys::emit_linux(&mut asm, rt, heap.sys, &mut strings),
                Target::Jit | Target::Freestanding | Target::Wasm => {}
            }
        }
        if heap.uses_net {
            match target {
                Target::Windows => crate::net::emit_windows(&mut asm, rt, heap.sys, heap.net, &mut strings, &mut heap.imports),
                Target::Linux | Target::LinuxArm64 => crate::net::emit_linux(&mut asm, rt, heap.sys, heap.net, &mut strings),
                Target::MacOS => crate::net::emit_macos(&mut asm, rt, heap.sys, heap.net, &mut strings, &mut heap.imports),
                Target::Jit | Target::Freestanding | Target::Wasm => {}
            }
        } else if heap.uses_poll {
            crate::net::emit_no_poll(&mut asm, rt, heap.net);
        }
    }
    let base_data = match rt {
        Some(_) if heap.memo_bytes > 0 => memo_base() + heap.memo_bytes,
        Some(_) if heap.uses_tasks => TASK_WORD + 8,
        Some(_) => crate::runtime::data::SIZE,
        None => 0,
    };
    let (console, arena, free_size) = freestanding_layout(base_data);
    let entry = match (target, rt) {
        (Target::Windows, Some(rt)) => Some(crate::runtime::emit_windows(&mut asm, labels[&prog.main.unwrap()], rt, &mut strings, opts)),
        (Target::Linux | Target::LinuxArm64, Some(rt)) => Some(crate::runtime::emit_linux(&mut asm, labels[&prog.main.unwrap()], rt, &mut strings, opts)),
        (Target::MacOS, Some(rt)) => Some(crate::runtime::emit_macos(&mut asm, labels[&prog.main.unwrap()], rt, &mut strings, opts)),
        (Target::Freestanding, Some(rt)) => Some(crate::runtime::emit_freestanding(&mut asm, labels[&prog.main.unwrap()], rt, &mut strings, opts, console, arena)),
        _ => None,
    };
    if let Some(rt) = rt {
        trace_table(&mut asm, rt, &trace, &prog.files);
    }
    strings.emit(&mut asm);
    asm.finish().map_err(|e| vec![e])?;
    let data_size = if target == Target::Freestanding { free_size } else { base_data };
    let debug = crate::dwarf::Debug::new(&trace, &prog.files);
    Ok(Native { asm, funcs: labels, traps, entry, data_size, imports: heap.imports, funcs_end, debug })
}

/// Return addresses in the generated functions, for the call trace a trap prints.
#[derive(Default)]
pub struct Trace {
    /// Each function's name, depth (the bytes from its stack pointer in the body to its return
    /// address) and code (start and end offsets).
    pub funcs: Vec<(String, u32, u32, u32)>,
    /// (code offset after the call, function, file + 1 or 0, line, bytes of stack arguments of the
    /// call, inlined call + 1 or 0)
    pub sites: Vec<(u32, u32, u32, u32, u32, u32)>,
    /// Inlined calls: (callee, file + 1 or 0, line of the call, the call it is inlined into + 1 or 0).
    pub inlines: Vec<(String, u32, u32, u32)>,
    known: HashMap<(String, u32, u32, u32), u32>,
    /// For debuggers, per function: the code offset where the body starts (after the prologue) and how
    /// the prologue moves the frame (`dwarf::Step`, at the code offset after each instruction).
    pub frames: Vec<(u32, Vec<(u32, crate::dwarf::Step)>)>,
    /// For debuggers: (code offset, file + 1 or 0, line) where the source line changes.
    pub lines: Vec<(u32, u32, u32)>,
}

impl Trace {
    /// The number (+ 1) of an inlined call.
    fn inline(&mut self, callee: &str, file: u32, line: u32, parent: u32) -> u32 {
        let key = (callee.to_string(), file, line, parent);
        if let Some(&k) = self.known.get(&key) {
            return k;
        }
        self.inlines.push(key.clone());
        let k = self.inlines.len() as u32;
        self.known.insert(key, k);
        k
    }
}

/// The file (index + 1) and 1-based line of source position `at` (`ValueData::at`), or (0, 0)
/// when it has none or lies outside the program's files (the standard library).
pub fn line_of(files: &[SrcFile], at: u32) -> (u32, u32) {
    if at == 0 {
        return (0, 0);
    }
    let pos = at - 1;
    for (i, f) in files.iter().enumerate() {
        if f.lo <= pos && pos < f.hi {
            return (i as u32 + 1, f.lines.iter().filter(|&&s| s <= pos).count() as u32);
        }
    }
    (0, 0)
}

/// The trace table at `rt.trace`: the number of sites and of functions and two zero words, then per
/// site 24 bytes (return offset from `rt.code`, offset of its function's record, offset of its file's
/// name or 0, line, bytes of stack arguments, offset of its inlined call or 0), per function 16 bytes
/// (offset of its name, depth, start and end offsets of its code), per inlined call 16 bytes (offset
/// of the callee's name, offset of the call it is inlined into or 0, offset of the file's name or 0,
/// line of the call), then the names as string objects. Offsets count from the start of the table; a
/// name offset of 0 leaves the frame out. Files are named without their directory.
pub fn trace_table(a: &mut Asm, rt: Runtime, trace: &Trace, files: &[SrcFile]) {
    let funcs_at = 16 + 24 * trace.sites.len();
    let inlines_at = funcs_at + 16 * trace.funcs.len();
    let names_at = inlines_at + 16 * trace.inlines.len();
    let mut names: Vec<u8> = vec![];
    let mut name = |s: &str| -> u32 {
        let off = (names_at + names.len()) as u32;
        names.extend((-1i64).to_le_bytes());
        names.extend((s.len() as i64).to_le_bytes());
        names.extend(s.as_bytes());
        while names.len() % 8 != 0 {
            names.push(0);
        }
        off
    };
    // Functions traces leave out have no name (0).
    let fnames: Vec<u32> = trace.funcs.iter().map(|(n, ..)| if crate::sir::hidden_in_traces(n) { 0 } else { name(n) }).collect();
    let files_at: Vec<u32> = files.iter().map(|f| name(f.name.rsplit(['/', '\\']).next().unwrap_or(&f.name))).collect();
    let inames: Vec<u32> = trace.inlines.iter().map(|(n, ..)| if crate::sir::hidden_in_traces(n) { 0 } else { name(n) }).collect();
    let file_off = |file: u32| if file == 0 { 0 } else { files_at[file as usize - 1] };
    let inline_off = |k: u32| if k == 0 { 0 } else { (inlines_at + 16 * (k as usize - 1)) as u32 };
    let mut out: Vec<u8> = vec![];
    let word = |out: &mut Vec<u8>, x: u32| out.extend(x.to_le_bytes());
    for x in [trace.sites.len() as u32, trace.funcs.len() as u32, 0, 0] {
        word(&mut out, x);
    }
    for &(ret, func, file, line, extra, inl) in &trace.sites {
        for x in [ret, (funcs_at + 16 * func as usize) as u32, file_off(file), line, extra, inline_off(inl)] {
            word(&mut out, x);
        }
    }
    for (k, (_, depth, start, end)) in trace.funcs.iter().enumerate() {
        for x in [fnames[k], *depth, *start, *end] {
            word(&mut out, x);
        }
    }
    for (k, (_, file, line, parent)) in trace.inlines.iter().enumerate() {
        for x in [inames[k], inline_off(*parent), file_off(*file), *line] {
            word(&mut out, x);
        }
    }
    out.extend(names);
    a.align(8, 0);
    a.bind(rt.trace);
    a.data(&out);
}

/// The word of the data area where the scheduler of `std.task` keeps its state (`task.sys_global`),
/// after the runtime's data.
const TASK_WORD: u32 = crate::runtime::data::SIZE;

/// Where the memo tables start in the data area: after the runtime's data and the task word, on a cache line.
fn memo_base() -> u32 {
    (TASK_WORD + 8).div_ceil(64) * 64
}

/// The two parts of a tuple type whose values fit integer registers.
fn pair_parts(cx: &TyCtx, t: TyId) -> Option<(TyId, TyId)> {
    match cx.get(t) {
        Ty::Tuple(ts) if ts.len() == 2 && ts.iter().all(|p| matches!(class_of(cx, *p), Some(Class::Int(_)))) => Some((ts[0], ts[1])),
        _ => None,
    }
}

/// Functions that return a pair (the copy-out of a `mut` parameter, or any two-part tuple of
/// integer-class values) in rax and rdx instead of a tuple on the heap: every `return` returns a tuple
/// built for it, the function is called only directly (it is not `main` or a closure), and every
/// call's result is only taken apart, by at most one `tuple_get` per part in the block of the call, and
/// dropped.
fn pair_returns(prog: &Program, needed: &[usize], cx: &TyCtx, closure_targets: &std::collections::HashSet<usize>, target: Target) -> Vec<bool> {
    let n = prog.funcs.len();
    let mut pairs = vec![false; n];
    if target == Target::Jit {
        return pairs;
    }
    for &i in needed {
        pairs[i] = prog.main != Some(FuncId(i as u32)) && !closure_targets.contains(&i) && returns_pair(&prog.funcs[i], cx);
    }
    for &i in needed {
        let f = &prog.funcs[i];
        for b in &f.blocks {
            for &r in &b.insts {
                if let ValueDef::Inst(Inst::Call(fid, _)) = &f.values[r.0 as usize].def
                    && pairs[fid.0 as usize]
                    && pair_gets(f, r).is_none()
                {
                    pairs[fid.0 as usize] = false;
                }
            }
        }
    }
    pairs
}

/// Every `return` of `f` returns a two-part `tuple` (see `pair_parts`) that nothing else uses.
fn returns_pair(f: &Func, cx: &TyCtx) -> bool {
    let mut uses = vec![0u32; f.values.len()];
    let mut returns = vec![0u32; f.values.len()];
    for b in &f.blocks {
        for &v in &b.insts {
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def {
                for u in i.uses() {
                    uses[u.0 as usize] += 1;
                }
            }
        }
        if let Some(t) = &b.term {
            for u in t.uses() {
                uses[u.0 as usize] += 1;
            }
            if let Term::Return(v) = t {
                returns[v.0 as usize] += 1;
            }
        }
    }
    let mut any = false;
    for (v, &k) in returns.iter().enumerate() {
        if k == 0 {
            continue;
        }
        if uses[v] != k || !matches!(&f.values[v].def, ValueDef::Inst(Inst::Tuple(xs)) if xs.len() == 2) || pair_parts(cx, f.values[v].ty).is_none() {
            return false;
        }
        any = true;
    }
    any
}

/// The `tuple_get` of each part of the pair the call `r` returns, when the result is only taken apart,
/// by at most one `tuple_get` per part in the call's block, and dropped.
fn pair_gets(f: &Func, r: Value) -> Option<[Option<Value>; 2]> {
    let home = f.blocks.iter().position(|b| b.insts.contains(&r))?;
    let mut gets = [None, None];
    for (b, blk) in f.blocks.iter().enumerate() {
        for &v in &blk.insts {
            let ValueDef::Inst(i) = &f.values[v.0 as usize].def else { continue };
            match i {
                Inst::TupleGet(x, k) if *x == r => {
                    if b != home || *k > 1 || gets[*k as usize].is_some() {
                        return None;
                    }
                    gets[*k as usize] = Some(v);
                }
                Inst::Drop(x) if *x == r => {}
                other => {
                    if other.uses().contains(&r) {
                        return None;
                    }
                }
            }
        }
        if blk.term.as_ref().is_some_and(|t| t.uses().contains(&r)) {
            return None;
        }
    }
    Some(gets)
}

/// `f` as the native code generator compiles it: without the `drop`s of its borrowed loads
/// (`Func::borrowed_loads`), which hold no reference here, and with pairs returned in registers
/// (`pair_returns`). A returned pair's tuple is not built: `pair.ret(second)` puts the second part in rdx
/// at the end of the block and the first is returned. A call of such a function is its first part,
/// followed by `pair.second` (rdx) when the second is used or must be dropped; its `tuple_get`s become
/// those values, and a `drop` of the pair drops the parts that no owned `tuple_get` took over. `None`
/// when nothing changes.
fn native_form(f: &Func, me: usize, pairs: &[bool], cx: &TyCtx) -> Option<Func> {
    let borrowed = |x: Value| f.borrowed_loads.get(x.0 as usize).copied().unwrap_or(false);
    let pair_call = |v: Value| matches!(&f.values[v.0 as usize].def, ValueDef::Inst(Inst::Call(fid, _)) if pairs[fid.0 as usize]);
    if !f.borrowed_loads.iter().any(|b| *b) && !pairs[me] && !(0..f.values.len()).any(|v| pair_call(Value(v as u32))) {
        return None;
    }
    let mut g = f.clone();
    let mut map: Vec<Value> = (0..f.values.len() as u32).map(Value).collect();
    // Per call of a pair function: its second value, and the parts an owned `tuple_get` takes over.
    let mut seconds: HashMap<Value, (Option<Value>, [bool; 2])> = HashMap::new();
    let new_value = |g: &mut Func, ty: TyId, def: Inst, at: u32| -> Value {
        g.values.push(crate::sir::ValueData { ty, def: ValueDef::Inst(def), at });
        Value(g.values.len() as u32 - 1)
    };
    let returned = |v: Value| f.blocks.iter().any(|blk| matches!(blk.term, Some(Term::Return(r)) if r == v));
    for b in 0..f.blocks.len() {
        let mut out = vec![];
        for &v in &f.blocks[b].insts {
            let at = f.values[v.0 as usize].at;
            match &f.values[v.0 as usize].def {
                ValueDef::Inst(Inst::Drop(x)) if borrowed(*x) => {}
                ValueDef::Inst(Inst::Tuple(_)) if pairs[me] && returned(v) => {}
                ValueDef::Inst(Inst::Call(..)) if pair_call(v) => {
                    let (p0, p1) = pair_parts(cx, f.values[v.0 as usize].ty).expect("checked by pair_returns");
                    let gets = pair_gets(f, v).expect("checked by pair_returns");
                    g.values[v.0 as usize].ty = p0;
                    out.push(v);
                    let moved = [gets[0].is_some_and(|x| !borrowed(x)), gets[1].is_some_and(|x| !borrowed(x))];
                    let second = if gets[1].is_some() || crate::rc::is_heap(cx, p1) {
                        let s = new_value(&mut g, p1, Inst::Builtin("pair.second".into(), vec![v]), at);
                        out.push(s);
                        Some(s)
                    } else {
                        None
                    };
                    if let Some(x) = gets[0] {
                        map[x.0 as usize] = v;
                    }
                    if let (Some(x), Some(s)) = (gets[1], second) {
                        map[x.0 as usize] = s;
                    }
                    seconds.insert(v, (second, moved));
                }
                ValueDef::Inst(Inst::TupleGet(r, _)) if seconds.contains_key(r) => {}
                ValueDef::Inst(Inst::Drop(r)) if seconds.contains_key(r) => {
                    let (second, moved) = seconds[r];
                    if crate::rc::is_heap(cx, g.values[r.0 as usize].ty) && !moved[0] {
                        out.push(v);
                    }
                    if let Some(s) = second
                        && crate::rc::is_heap(cx, g.values[s.0 as usize].ty)
                        && !moved[1]
                    {
                        out.push(new_value(&mut g, cx.common.unit, Inst::Drop(s), at));
                    }
                }
                _ => out.push(v),
            }
        }
        if pairs[me]
            && let Some(Term::Return(t)) = f.blocks[b].term
            && let ValueDef::Inst(Inst::Tuple(xs)) = &f.values[t.0 as usize].def
        {
            out.push(new_value(&mut g, cx.common.unit, Inst::Builtin("pair.ret".into(), vec![xs[1]]), f.values[t.0 as usize].at));
            g.blocks[b].term = Some(Term::Return(xs[0]));
        }
        g.blocks[b].insts = out;
    }
    map.extend((f.values.len()..g.values.len()).map(|v| Value(v as u32)));
    for b in 0..g.blocks.len() {
        for k in 0..g.blocks[b].insts.len() {
            let v = g.blocks[b].insts[k];
            if let ValueDef::Inst(i) = &g.values[v.0 as usize].def {
                let i = crate::opt::remap_inst(i, &|u| map[u.0 as usize]);
                g.values[v.0 as usize].def = ValueDef::Inst(i);
            }
        }
        if let Some(t) = &g.blocks[b].term {
            g.blocks[b].term = Some(crate::opt::remap_term(t, &|u| map[u.0 as usize]));
        }
    }
    Some(g)
}

/// Functions reachable from `root` through direct calls.
fn reachable(prog: &Program, root: FuncId) -> Vec<usize> {
    let mut seen = vec![false; prog.funcs.len()];
    let mut stack = vec![root.0 as usize];
    while let Some(i) = stack.pop() {
        if std::mem::replace(&mut seen[i], true) {
            continue;
        }
        for v in &prog.funcs[i].values {
            if let ValueDef::Inst(Inst::Call(f, _) | Inst::Closure(f, _)) = &v.def {
                stack.push(f.0 as usize);
            }
        }
    }
    (0..prog.funcs.len()).filter(|&i| seen[i]).collect()
}

fn class_of(cx: &TyCtx, t: TyId) -> Option<Class> {
    Some(match cx.get(t) {
        Ty::Int(i) => Class::Int(*i),
        Ty::Bool | Ty::Unit | Ty::Never => Class::Int(IntTy::U8),
        // Heap values (and payload-less enums, which are tags) are 64-bit words.
        Ty::Str | Ty::Bytes | Ty::Adt(..) | Ty::Tuple(_) | Ty::Fn { .. } => Class::Int(IntTy::U64),
        Ty::Builtin(crate::types::Builtin::List | crate::types::Builtin::Ptr, _) => Class::Int(IntTy::U64),
        Ty::Char => Class::Int(IntTy::U32),
        Ty::Float(_) => Class::Float,
        Ty::Builtin(crate::types::Builtin::Vec, _) => Class::Vec(cx.vector(t)?),
        _ => return None,
    })
}

/// Whether `v` is a SIMD vector.
fn is_vector(cx: &TyCtx, f: &Func, v: Value) -> bool {
    cx.vector(f.ty(v)).is_some()
}

fn check_supported(f: &Func, cx: &TyCtx, runtime: bool, closure_target: bool) -> Result<(), String> {
    let show = |t: TyId| cx.show(t);
    if !f.mut_params.is_empty() && !runtime {
        return Err("`mut` parameters need the runtime".into());
    }
    for t in f.params.iter().chain(std::iter::once(&f.ret)) {
        if class_of(cx, *t).is_none() {
            return Err(format!("type `{}` needs the memory model", show(*t)));
        }
    }
    let (ni, nf) = f.params.iter().fold((0, 0), |(i, fl), t| if class_of(cx, *t) == Some(Class::Float) { (i, fl + 1) } else { (i + 1, fl) });
    // Direct calls pass the rest on the stack; closure trampolines only know registers.
    if closure_target && (ni > 6 || nf > 8) {
        return Err("a function used as a closure value takes at most 6 integer or 8 float parameters".into());
    }
    // SIMD vectors travel in xmm registers only: the first eight float or vector parameters.
    let in_regs = |tys: &[TyId]| plan(cx, tys).iter().zip(tys).all(|(l, t)| l.is_some() || cx.vector(*t).is_none());
    if closure_target && f.params.iter().any(|t| cx.vector(*t).is_some()) || !in_regs(&f.params) {
        return Err("SIMD vector parameters go in the first eight float registers, and not to closures".into());
    }
    for v in &f.values {
        if class_of(cx, v.ty).is_none() {
            return Err(format!("type `{}` needs the memory model", show(v.ty)));
        }
        if cx.nests_vector(v.ty) {
            return Err(format!("type `{}` holds a SIMD vector", show(v.ty)));
        }
        if let ValueDef::Inst(i) = &v.def {
            let vector_args = i.uses().iter().any(|u| is_vector(cx, f, *u));
            let fine = match i {
                Inst::Builtin(n, args) => vector_op(n).is_some() || (matches!(n.as_str(), "index" | "index_set") && is_vector(cx, f, args[0])),
                Inst::Call(_, args) => in_regs(&args.iter().map(|a| f.ty(*a)).collect::<Vec<_>>()),
                _ => false,
            };
            if vector_args && !fine {
                return Err(format!("`{}` of a SIMD vector is not supported natively", inst_name(i)));
            }
        }
        if let ValueDef::Inst(Inst::CallIndirect(c, args)) = &v.def {
            let tys: Vec<TyId> = std::iter::once(c).chain(args.iter()).map(|a| f.ty(*a)).collect();
            if classify(cx, &tys).is_none() {
                return Err("a call of a closure value takes at most 5 integer or 8 float arguments".into());
            }
        }
        if let ValueDef::Inst(i) = &v.def {
            match i {
                Inst::Const(_) | Inst::Bin(..) | Inst::Un(..) | Inst::Call(..) => {}
                Inst::Asm(text, xs) if crate::asm::parse(text, xs.len()).is_ok() => {}
                Inst::Struct(..)
                | Inst::Tuple(_)
                | Inst::TupleGet(..)
                | Inst::Field(..)
                | Inst::SetField(..)
                | Inst::TakeField(..)
                | Inst::PutField(..)
                | Inst::Variant(..)
                | Inst::Tag(_)
                | Inst::VariantField(..)
                | Inst::TakeVariantField(..)
                | Inst::Reuse(..)
                | Inst::Closure(..)
                | Inst::CallIndirect(..)
                | Inst::Dup(_)
                | Inst::Drop(_)
                    if runtime => {}
                Inst::Builtin(n, args) if runtime && builtin_supported(n, args, f, cx, v.ty) => {}
                Inst::CallExtern(..) if runtime => {}
                other => return Err(format!("`{}` is not supported natively yet", inst_name(other))),
            }
        }
    }
    Ok(())
}

fn inst_name(i: &Inst) -> String {
    match i {
        Inst::Builtin(n, _) => format!("builtin {n}"),
        Inst::CallExtern(n, _) => format!("extern {n}"),
        other => format!("{other:?}").split(['(', ' ']).next().unwrap_or("?").to_lowercase(),
    }
}

// ------------------------------------------------------------ liveness and intervals

struct Interval {
    value: Value,
    start: u32,
    end: u32,
    float: bool,
    /// A SIMD vector: 16 bytes when it lives in the frame.
    wide: bool,
    crosses_call: bool,
    hints: Vec<Hint>,
}

/// A register the allocator prefers for a value, tried in order.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Hint {
    /// The register of this operand, when the operand dies at the instruction that defines the value.
    Reuse(Value),
    /// This register (an argument register of the calling convention).
    Reg(Reg),
    /// The register of this value (a block parameter and its incoming argument), when it is free.
    Like(Value),
}

/// Register preferences per value: operands that die in two-address instructions, argument registers of
/// the calling convention, and block parameters with the arguments that flow into them.
fn hints(f: &Func, cx: &TyCtx, order: &[BlockId]) -> Vec<Vec<Hint>> {
    let nv = f.values.len();
    let int = |v: Value| matches!(class_of(cx, f.ty(v)), Some(Class::Int(_)));
    let mut reuse: Vec<Vec<Hint>> = vec![vec![]; nv];
    let mut abi: Vec<Vec<Hint>> = vec![vec![]; nv];
    let mut like: Vec<Vec<Hint>> = vec![vec![]; nv];
    let params = &f.block(f.entry()).params;
    let tys: Vec<TyId> = params.iter().map(|p| f.ty(*p)).collect();
    for (p, slot) in params.iter().zip(plan(cx, &tys)) {
        if let Some(Loc::Reg(r)) = slot
            && int(*p)
        {
            abi[p.0 as usize].push(Hint::Reg(r));
        }
    }
    for &b in order {
        let blk = f.block(b);
        for &v in &blk.insts {
            let ValueDef::Inst(i) = &f.values[v.0 as usize].def else { continue };
            match i {
                Inst::Bin(op, x, y) if matches!(op, BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Mul) && int(*x) => {
                    reuse[v.0 as usize].push(Hint::Reuse(*x));
                    if matches!(op, BinOp::Add | BinOp::And | BinOp::Or | BinOp::Xor) {
                        reuse[v.0 as usize].push(Hint::Reuse(*y));
                    }
                }
                Inst::Un(_, x) if int(*x) => reuse[v.0 as usize].push(Hint::Reuse(*x)),
                // A list updated in place stays where it is.
                Inst::Builtin(name, args) if name == "List.push" || name == "List.set" => reuse[v.0 as usize].push(Hint::Reuse(args[0])),
                Inst::Call(_, args) => {
                    let tys: Vec<TyId> = args.iter().map(|a| f.ty(*a)).collect();
                    for (a, slot) in args.iter().zip(plan(cx, &tys)) {
                        if let Some(Loc::Reg(r)) = slot
                            && int(*a)
                        {
                            abi[a.0 as usize].push(Hint::Reg(r));
                        }
                    }
                }
                _ => {}
            }
        }
        let edges: Vec<(BlockId, &Vec<Value>)> = match blk.term.as_ref().unwrap() {
            Term::Jump(t, a) => vec![(*t, a)],
            Term::Branch(_, t, ta, e, ea) => vec![(*t, ta), (*e, ea)],
            _ => vec![],
        };
        for (t, args) in edges {
            for (p, a) in f.block(t).params.iter().zip(args) {
                if int(*p) {
                    like[p.0 as usize].push(Hint::Like(*a));
                    like[a.0 as usize].push(Hint::Like(*p));
                }
            }
        }
    }
    (0..nv)
        .map(|v| {
            let mut h = std::mem::take(&mut reuse[v]);
            h.append(&mut abi[v]);
            h.append(&mut like[v]);
            h
        })
        .collect()
}

fn intervals(f: &Func, cx: &TyCtx, order: &[BlockId], elided: &[bool]) -> (Vec<Interval>, Vec<u32>) {
    let nv = f.values.len();
    let mut pos_start = vec![0u32; f.blocks.len()];
    let mut pos_end = vec![0u32; f.blocks.len()];
    let mut def_pos = vec![u32::MAX; nv];
    let mut calls = vec![];
    let mut p = 0u32;
    for &b in order {
        let blk = f.block(b);
        pos_start[b.0 as usize] = p;
        for &v in &blk.params {
            def_pos[v.0 as usize] = p;
        }
        p += 2;
        for &v in &blk.insts {
            def_pos[v.0 as usize] = p;
            // Runtime and foreign calls clobber caller-saved registers too.
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def
                && inst_kind(i, f, cx) != Kind::Pure
            {
                calls.push(p);
            }
            p += 2;
        }
        pos_end[b.0 as usize] = p;
        p += 2;
    }
    // Uses with positions.
    let mut uses: Vec<Vec<u32>> = vec![vec![]; nv];
    let mut gen_kill: Vec<(Vec<u32>, Vec<u32>)> = vec![(vec![], vec![]); f.blocks.len()];
    for &b in order {
        let blk = f.block(b);
        let (gen_, kill) = &mut gen_kill[b.0 as usize];
        kill.extend(blk.params.iter().map(|v| v.0));
        for &v in &blk.insts {
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def {
                // Operands read after an internal call must survive it.
                let after = u32::from(inst_kind(i, f, cx) == Kind::CallInside);
                for u in i.uses() {
                    uses[u.0 as usize].push(def_pos[v.0 as usize] + after);
                    if !kill.contains(&u.0) {
                        gen_.push(u.0);
                    }
                }
            }
            kill.push(v.0);
        }
        let term_uses: Vec<Value> = match blk.term.as_ref().unwrap() {
            Term::Jump(_, a) => a.clone(),
            Term::Branch(c, _, a, _, b2) => std::iter::once(*c).chain(a.iter().copied()).chain(b2.iter().copied()).collect(),
            Term::Switch(v, _, _) => vec![*v],
            Term::Return(v) => vec![*v],
            _ => vec![],
        };
        for u in term_uses {
            uses[u.0 as usize].push(pos_end[b.0 as usize]);
            if !kill.contains(&u.0) {
                gen_.push(u.0);
            }
        }
    }
    // live_in = gen ∪ (live_out − kill), live_out = ∪ live_in(succ).
    let mut live_in: Vec<Vec<bool>> = vec![vec![false; nv]; f.blocks.len()];
    let mut live_out: Vec<Vec<bool>> = vec![vec![false; nv]; f.blocks.len()];
    let mut changed = true;
    while changed {
        changed = false;
        for &b in order.iter().rev() {
            let bi = b.0 as usize;
            let mut out = vec![false; nv];
            for s in f.block(b).term.as_ref().unwrap().successors() {
                for (k, l) in live_in[s.0 as usize].iter().enumerate() {
                    out[k] |= *l;
                }
            }
            let (gen_, kill) = &gen_kill[bi];
            let mut inn = out.clone();
            for k in kill {
                inn[*k as usize] = false;
            }
            for g in gen_ {
                inn[*g as usize] = true;
            }
            if inn != live_in[bi] || out != live_out[bi] {
                live_in[bi] = inn;
                live_out[bi] = out;
                changed = true;
            }
        }
    }
    let mut hint = hints(f, cx, order);
    let mut out = vec![];
    for v in 0..nv {
        if def_pos[v] == u32::MAX || elided[v] {
            continue;
        }
        let mut start = def_pos[v];
        let mut end = uses[v].iter().copied().max().unwrap_or(start);
        for &b in order {
            let bi = b.0 as usize;
            if live_in[bi][v] {
                start = start.min(pos_start[bi]);
            }
            if live_out[bi][v] {
                end = end.max(pos_end[bi]);
            }
        }
        let class = class_of(cx, f.values[v].ty);
        let float = matches!(class, Some(Class::Float | Class::Vec(_)));
        let wide = matches!(class, Some(Class::Vec(_)));
        let crosses_call = calls.iter().any(|&c| start < c && c < end);
        out.push(Interval { value: Value(v as u32), start, end, float, wide, crosses_call, hints: std::mem::take(&mut hint[v]) });
    }
    out.sort_by_key(|i| (i.start, i.value.0));
    (out, calls)
}

/// Per value: the integer constant it holds, and whether it needs no register and no code at all:
/// constants used only as operands of binary operations (they become immediates) and comparisons
/// whose only use is the branch ending their block (they become `cmp; jcc`).
fn analyze(f: &Func, cx: &TyCtx, order: &[BlockId]) -> (Vec<Option<i64>>, Vec<bool>) {
    let nv = f.values.len();
    let mut imm: Vec<Option<i64>> = vec![None; nv];
    for v in 0..nv {
        if let ValueDef::Inst(Inst::Const(c)) = &f.values[v].def {
            imm[v] = match c {
                Const::Int(i) => Some(*i as i64),
                Const::Char(ch) => Some(*ch as i64),
                Const::Bool(b) => Some(*b as i64),
                _ => None,
            };
        }
    }
    let mut uses = vec![0u32; nv];
    let mut hard = vec![0u32; nv];
    for &b in order {
        let blk = f.block(b);
        for &v in &blk.insts {
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def {
                let operand = matches!(i, Inst::Bin(..));
                for u in i.uses() {
                    uses[u.0 as usize] += 1;
                    if !operand {
                        hard[u.0 as usize] += 1;
                    }
                }
            }
        }
        for u in blk.term.as_ref().unwrap().uses() {
            uses[u.0 as usize] += 1;
            hard[u.0 as usize] += 1;
        }
    }
    let mut elided = vec![false; nv];
    for v in 0..nv {
        elided[v] = imm[v].is_some() && hard[v] == 0;
    }
    for &b in order {
        let blk = f.block(b);
        if let Some(Term::Branch(c, ..)) = &blk.term
            && blk.insts.last() == Some(c)
            && uses[c.0 as usize] == 1
            && let ValueDef::Inst(Inst::Bin(op, x, _)) = &f.values[c.0 as usize].def
            && is_compare(*op)
            && matches!(class_of(cx, f.ty(*x)).unwrap_or(Class::Int(IntTy::I64)), Class::Int(_))
        {
            elided[c.0 as usize] = true;
        }
    }
    (imm, elided)
}

/// The `take_field`s, `put_field`s and `set_field`s whose struct is unique without a test: it was made
/// earlier in the block by a struct literal or a field update (either leaves a struct of one reference),
/// and nothing but field reads used it since.
fn unique_updates(f: &Func, order: &[BlockId]) -> Vec<bool> {
    let mut out = vec![false; f.values.len()];
    for &b in order {
        let mut fresh: Vec<Value> = vec![];
        for &v in &f.block(b).insts {
            let ValueDef::Inst(i) = &f.values[v.0 as usize].def else { continue };
            if let Inst::TakeField(s, _) | Inst::PutField(s, _, _) | Inst::SetField(s, _, _) = i
                && fresh.contains(s)
            {
                out[v.0 as usize] = true;
            }
            if !matches!(i, Inst::Field(..) | Inst::TakeField(..)) {
                let uses = i.uses();
                fresh.retain(|x| !uses.contains(x));
            }
            if matches!(i, Inst::PutField(..) | Inst::SetField(..) | Inst::Struct(..)) {
                fresh.push(v);
            }
        }
    }
    out
}

/// Per block of `order`, the position of its start and its end in the numbering of `intervals`.
fn block_positions(f: &Func, order: &[BlockId]) -> (Vec<u32>, Vec<u32>) {
    let (mut starts, mut ends) = (vec![], vec![]);
    let mut p = 0u32;
    for &b in order {
        starts.push(p);
        p += 2 + 2 * f.block(b).insts.len() as u32;
        ends.push(p);
        p += 2;
    }
    (starts, ends)
}

/// The divisor of a division or remainder that `divide_const` does without dividing: a constant from 2
/// to `i32::MAX` in magnitude or a power of two up to 2^62 (negative ones for signed types; for unsigned
/// 64-bit ones, powers of two only).
fn const_divisor(c: Option<i64>, signed: bool, wide: bool) -> Option<i64> {
    c.filter(|&d| {
        let ad = d.unsigned_abs();
        let pow = ad.is_power_of_two();
        ((2..=i32::MAX as u64).contains(&ad) || (pow && (2..=1 << 62).contains(&ad))) && (d > 0 || signed) && (signed || !wide || pow)
    })
}

/// Arithmetic that cannot overflow, so it needs no test. Where a branch on a comparison took one of its
/// edges, `a < b` or `a <= b` holds (`x < y` false is `y <= x`), so:
/// - `a + k` cannot overflow when `a < b` and `k` is 1, or when `b` is a constant at most the type's
///   maximum minus `k` (plus one if strict), and `b - k` likewise;
/// - a 64-bit signed `a * b` of operands that are constants from zero up or counters bounded that way
///   (block parameters that only ever receive constants from zero up or themselves plus such constants,
///   below a constant there) cannot overflow when the product of the bounds fits.
///
/// The target of the edge must have the branch as its only entry; the blocks it dominates are those the
/// entry cannot reach without it.
fn no_overflow(f: &Func, cx: &TyCtx, order: &[BlockId], imm: &[Option<i64>]) -> Vec<bool> {
    let nv = f.values.len();
    let mut out = vec![false; nv];
    // (x, x + k or x - k, k, whether it is the addition)
    let mut steps: Vec<(Value, Value, i64, bool)> = vec![];
    // (a * b, a, b, the bounds of a and b found so far)
    let mut muls: Vec<(Value, Value, Value, i64, i64)> = vec![];
    let mut block_of = vec![usize::MAX; nv];
    for &b in order {
        for &v in &f.block(b).insts {
            block_of[v.0 as usize] = b.0 as usize;
            let ValueDef::Inst(Inst::Bin(op, x, y)) = &f.values[v.0 as usize].def else { continue };
            let Some(Class::Int(t)) = class_of(cx, f.ty(v)) else { continue };
            let (kx, ky) = (imm[x.0 as usize], imm[y.0 as usize]);
            let step = |k: Option<i64>| k.filter(|&c| c >= 1);
            match op {
                BinOp::Add if kx.is_none() && step(ky).is_some() => steps.push((*x, v, ky.unwrap(), true)),
                BinOp::Add if ky.is_none() && step(kx).is_some() => steps.push((*y, v, kx.unwrap(), true)),
                BinOp::Sub if kx.is_none() && step(ky).is_some() => steps.push((*x, v, ky.unwrap(), false)),
                BinOp::Mul if t == IntTy::I64 && (kx.is_none() || ky.is_none()) => {
                    let bound = |k: Option<i64>| k.filter(|&c| c >= 0).unwrap_or(-1);
                    muls.push((v, *x, *y, bound(kx), bound(ky)));
                }
                _ => {}
            }
        }
    }
    if steps.is_empty() && muls.is_empty() {
        return out;
    }
    let mut entries = vec![0u32; f.blocks.len()];
    for &b in order {
        for s in f.block(b).term.as_ref().unwrap().successors() {
            entries[s.0 as usize] += 1;
        }
    }
    // Block parameters that are never negative: every edge passes a constant from zero up or the
    // parameter plus such a constant.
    let mut counter = vec![false; nv];
    if !muls.is_empty() {
        for &b in order {
            for &p in &f.block(b).params {
                counter[p.0 as usize] = b != f.entry();
            }
        }
        for &b in order {
            let term = f.block(b).term.as_ref().unwrap();
            let edges: Vec<(BlockId, &Vec<Value>)> = match term {
                Term::Jump(t, a) => vec![(*t, a)],
                Term::Branch(_, t, ta, e, ea) => vec![(*t, ta), (*e, ea)],
                _ => vec![],
            };
            for (t, args) in edges {
                for (p, a) in f.block(t).params.iter().zip(args) {
                    let good = a == p
                        || match imm[a.0 as usize] {
                            Some(c) => c >= 0,
                            None => matches!(&f.values[a.0 as usize].def, ValueDef::Inst(Inst::Bin(BinOp::Add, x, y))
                                if (x == p && imm[y.0 as usize].is_some_and(|c| c >= 0)) || (y == p && imm[x.0 as usize].is_some_and(|c| c >= 0))),
                        };
                    if !good {
                        counter[p.0 as usize] = false;
                    }
                }
            }
        }
    }
    for &b in order {
        let Some(Term::Branch(c, t, _, e, _)) = &f.block(b).term else { continue };
        let ValueDef::Inst(Inst::Bin(op, x, y)) = &f.values[c.0 as usize].def else { continue };
        let Some(Class::Int(it)) = class_of(cx, f.ty(*x)) else { continue };
        if t == e {
            continue;
        }
        // The type's bounds, the maximum at most that of `Int`.
        let (lo, hi) = int_range(it);
        let (min, max) = (lo as i64, hi.min(i64::MAX as i128) as i64);
        // Constants of the comparison, as values of its type.
        let known = |v: Value| imm[v.0 as usize].filter(|&c| it.signed() || c >= 0);
        // Per edge: (a, b, strict) for `a < b` or `a <= b`.
        let facts = match op {
            BinOp::Lt => [(*t, *x, *y, true), (*e, *y, *x, false)],
            BinOp::Gt => [(*t, *y, *x, true), (*e, *x, *y, false)],
            BinOp::Le => [(*t, *x, *y, false), (*e, *y, *x, true)],
            BinOp::Ge => [(*t, *y, *x, false), (*e, *x, *y, true)],
            _ => continue,
        };
        for (target, a, bv, strict) in facts {
            if entries[target.0 as usize] != 1 {
                continue;
            }
            let s = i64::from(strict);
            // Whether the fact makes a step safe.
            let safe = |u: Value, k: i64, add: bool| {
                if add {
                    u == a && ((strict && k == 1) || known(bv).is_some_and(|c| c <= max - k + s))
                } else {
                    u == bv && ((strict && k == 1) || known(a).is_some_and(|c| c >= min + k - s))
                }
            };
            // `a` is from 0 to `limit` there.
            let limit = known(bv).filter(|&c| c >= s && counter[a.0 as usize]).map(|c| c - s);
            if !steps.iter().any(|&(u, _, k, add)| safe(u, k, add)) && !(limit.is_some() && muls.iter().any(|m| m.1 == a || m.2 == a)) {
                continue;
            }
            // The blocks the entry reaches without passing the target.
            let mut seen = vec![false; f.blocks.len()];
            let mut stack = vec![f.entry().0 as usize];
            seen[f.entry().0 as usize] = true;
            while let Some(k) = stack.pop() {
                for s in f.blocks[k].term.as_ref().unwrap().successors() {
                    let s = s.0 as usize;
                    if s != target.0 as usize && !seen[s] {
                        seen[s] = true;
                        stack.push(s);
                    }
                }
            }
            for &(u, v, k, add) in &steps {
                if safe(u, k, add) && !seen[block_of[v.0 as usize]] {
                    out[v.0 as usize] = true;
                }
            }
            if let Some(n) = limit {
                for m in muls.iter_mut() {
                    if !seen[block_of[m.0.0 as usize]] {
                        if m.1 == a && (m.3 < 0 || n < m.3) {
                            m.3 = n;
                        }
                        if m.2 == a && (m.4 < 0 || n < m.4) {
                            m.4 = n;
                        }
                    }
                }
            }
        }
    }
    for &(v, _, _, ba, bb) in &muls {
        if ba >= 0 && bb >= 0 && (ba as i128) * (bb as i128) <= i64::MAX as i128 {
            out[v.0 as usize] = true;
        }
    }
    out
}

/// The range of an `Int` value, with both ends within +-`i64::MAX`.
type Range = (i64, i64);

fn range_add(a: Range, b: Range) -> Option<Range> {
    let m = i64::MAX;
    if (b.0 < 0 && a.0 < -m - b.0) || (b.1 > 0 && a.1 > m - b.1) {
        return None;
    }
    Some((a.0 + b.0, a.1 + b.1))
}

fn range_mul(a: Range, b: Range) -> Option<Range> {
    let mut lo = i64::MAX;
    let mut hi = -i64::MAX;
    for p in [a.0, a.1] {
        for q in [b.0, b.1] {
            if p != 0 && q != 0 && p.abs() > i64::MAX / q.abs() {
                return None;
            }
            lo = lo.min(p * q);
            hi = hi.max(p * q);
        }
    }
    Some((lo, hi))
}

/// `Int` arithmetic that cannot overflow by the ranges of its operands: constants, list and text
/// lengths (0 to 2^60), `x & m` with `m` from zero up (0 to `m`), `x >> k` for a constant `k` from 1 to
/// 63, `x % c` for a constant `c` (below `c` in magnitude), the sums, differences and products of values
/// with ranges when those fit, and block parameters: the hull of what their edges pass, found by
/// assuming those hulls and checking them (a parameter whose hull grows past what was assumed has
/// none; at most eight rounds).
fn bounded_arith(f: &Func, cx: &TyCtx, order: &[BlockId], imm: &[Option<i64>]) -> Vec<bool> {
    let nv = f.values.len();
    let int = |v: Value| matches!(cx.get(f.ty(v)), Ty::Int(IntTy::I64));
    let mut assumed: Vec<Option<Range>> = vec![None; nv];
    let mut given_up = vec![false; nv];
    for _ in 0..8 {
        let (out, range) = range_pass(f, cx, order, imm, &assumed);
        // Per parameter: the hull of what its edges pass (`None` once one passes an unknown value).
        let mut hull: Vec<Option<Range>> = vec![None; nv];
        let mut known = vec![true; nv];
        for &b in order {
            let edges: Vec<(BlockId, &Vec<Value>)> = match f.block(b).term.as_ref().unwrap() {
                Term::Jump(t, a) => vec![(*t, a)],
                Term::Branch(_, t, ta, e, ea) => vec![(*t, ta), (*e, ea)],
                _ => vec![],
            };
            for (t, args) in edges {
                for (p, a) in f.block(t).params.iter().zip(args) {
                    let p = p.0 as usize;
                    match (range[a.0 as usize], hull[p]) {
                        (None, _) => known[p] = false,
                        (Some(r), None) => hull[p] = Some(r),
                        (Some(r), Some(h)) => hull[p] = Some((h.0.min(r.0), h.1.max(r.1))),
                    }
                }
            }
        }
        let mut stable = true;
        for &b in order {
            if b == f.entry() {
                continue;
            }
            for &p in &f.block(b).params {
                let p = p.0 as usize;
                if given_up[p] || !int(Value(p as u32)) {
                    continue;
                }
                let h = if known[p] { hull[p] } else { None };
                match (assumed[p], h) {
                    (None, None) => {}
                    (None, Some(h)) => {
                        assumed[p] = Some(h);
                        stable = false;
                    }
                    (Some(a), Some(h)) if a.0 <= h.0 && h.1 <= a.1 => {}
                    (Some(_), _) => {
                        given_up[p] = true;
                        assumed[p] = None;
                        stable = false;
                    }
                }
            }
        }
        if stable {
            return out;
        }
    }
    range_pass(f, cx, order, imm, &vec![None; nv]).0
}

/// One pass of `bounded_arith` over `order` with the given ranges of block parameters: the operations
/// that cannot overflow, and the range of each value.
fn range_pass(f: &Func, cx: &TyCtx, order: &[BlockId], imm: &[Option<i64>], params: &[Option<Range>]) -> (Vec<bool>, Vec<Option<Range>>) {
    let nv = f.values.len();
    let mut out = vec![false; nv];
    let mut range: Vec<Option<Range>> = vec![None; nv];
    let int = |v: Value| matches!(cx.get(f.ty(v)), Ty::Int(IntTy::I64));
    for &b in order {
        for &p in &f.block(b).params {
            range[p.0 as usize] = params[p.0 as usize];
        }
        for &v in &f.block(b).insts {
            if !int(v) {
                continue;
            }
            let r = match &f.values[v.0 as usize].def {
                ValueDef::Inst(Inst::Const(_)) => imm[v.0 as usize].filter(|&c| c != i64::MIN).map(|c| (c, c)),
                ValueDef::Inst(Inst::Builtin(n, _)) if matches!(n.as_str(), "len" | "List.len" | "Str.len" | "Str.byte_len" | "Bytes.len") => Some((0, 1 << 60)),
                ValueDef::Inst(Inst::Bin(op, x, y)) => {
                    let (rx, ry) = (range[x.0 as usize], range[y.0 as usize]);
                    let nonneg = |r: Option<Range>| r.filter(|r| r.0 >= 0);
                    match op {
                        BinOp::And => match (nonneg(rx), nonneg(ry)) {
                            (Some(a), Some(b)) => Some((0, a.1.min(b.1))),
                            (Some(a), None) | (None, Some(a)) => Some((0, a.1)),
                            (None, None) => None,
                        },
                        BinOp::Shr => match imm[y.0 as usize] {
                            Some(k) if (1..=63).contains(&k) => Some(match rx {
                                Some(a) => (a.0 >> k, a.1 >> k),
                                None => (i64::MIN >> k, i64::MAX >> k),
                            }),
                            _ => None,
                        },
                        BinOp::Rem => match imm[y.0 as usize] {
                            Some(c) if c != 0 && c != i64::MIN => {
                                let m = c.abs() - 1;
                                Some(if nonneg(rx).is_some() { (0, m) } else { (-m, m) })
                            }
                            _ => None,
                        },
                        BinOp::Add | BinOp::Sub | BinOp::Mul => {
                            let r = match (rx, ry, op) {
                                (Some(a), Some(b), BinOp::Add) => range_add(a, b),
                                (Some(a), Some(b), BinOp::Sub) => range_add(a, (-b.1, -b.0)),
                                (Some(a), Some(b), _) => range_mul(a, b),
                                _ => None,
                            };
                            if r.is_some() {
                                out[v.0 as usize] = true;
                            }
                            r
                        }
                        _ => None,
                    }
                }
                _ => None,
            };
            range[v.0 as usize] = r;
        }
    }
    (out, range)
}

/// AArch64: the constants that the loops of `order` use where an instruction cannot take them as an
/// immediate, or where building them takes more than one instruction (`divide_const` needs the magic
/// number, and the divisor for a remainder), each with the index in `order` of the last block of the
/// loops that use it; in order of first use, at most six.
fn loop_constants(f: &Func, cx: &TyCtx, order: &[BlockId], imm: &[Option<i64>]) -> Vec<(i64, usize)> {
    let mut index = vec![usize::MAX; f.blocks.len()];
    for (i, &b) in order.iter().enumerate() {
        index[b.0 as usize] = i;
    }
    // Per block, the last block of the loops around it (the furthest back edge over it).
    let mut until = vec![usize::MAX; order.len()];
    for (i, &b) in order.iter().enumerate() {
        for s in f.block(b).term.as_ref().unwrap().successors() {
            let j = index[s.0 as usize];
            if j <= i {
                for u in until.iter_mut().take(i + 1).skip(j) {
                    if *u == usize::MAX || *u < i {
                        *u = i;
                    }
                }
            }
        }
    }
    // Loops whose ranges overlap are one region: their blocks may run in any order, so a constant
    // used in one is held to the end of all of them (an exit laid out inside the outer loop, before
    // the inner loop's body, would otherwise lose its register to that body).
    let mut start = 0;
    while start < order.len() {
        if until[start] == usize::MAX {
            start += 1;
            continue;
        }
        let mut last = until[start];
        let mut scan = start;
        while scan <= last {
            if until[scan] != usize::MAX && until[scan] > last {
                last = until[scan];
            }
            scan += 1;
        }
        for u in until.iter_mut().take(last + 1).skip(start) {
            *u = last;
        }
        start = last + 1;
    }
    let arith = |c: i64| crate::x64::arith_imm(c).is_some() || c.checked_neg().and_then(crate::x64::arith_imm).is_some();
    let built = |c: i64| crate::a64::mov_imm_len(c) > 1;
    let mut out: Vec<(i64, usize)> = vec![];
    for (i, &b) in order.iter().enumerate() {
        if until[i] == usize::MAX {
            continue;
        }
        for &v in &f.block(b).insts {
            let ValueDef::Inst(Inst::Bin(op, x, y)) = &f.values[v.0 as usize].def else { continue };
            let Some(Class::Int(t)) = class_of(cx, f.ty(*x)) else { continue };
            let (kx, ky) = (imm[x.0 as usize], imm[y.0 as usize]);
            let Some(c) = kx.or(ky) else { continue };
            if kx.is_some() && ky.is_some() {
                continue;
            }
            let (signed, wide) = (t.signed(), t.bits() == 64);
            let mut want: Vec<i64> = vec![];
            match op {
                BinOp::Add => {
                    if !arith(c) {
                        want.push(c);
                    }
                }
                BinOp::Sub | BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                    if (ky.is_some() && !arith(c)) || (kx.is_some() && built(c)) {
                        want.push(c);
                    }
                }
                BinOp::And | BinOp::Or | BinOp::Xor => {
                    if crate::a64::bitmask(c as u64, true).is_none() {
                        want.push(c);
                    }
                }
                BinOp::Mul => {
                    if !wide || signed || built(c) {
                        want.push(c);
                    }
                }
                BinOp::Div | BinOp::Rem => match const_divisor(ky, signed, wide) {
                    Some(d) if !d.unsigned_abs().is_power_of_two() => {
                        want.push(magic(d.unsigned_abs()).0);
                        if *op == BinOp::Rem {
                            want.push(d.abs());
                        }
                    }
                    Some(_) => {}
                    None => {
                        if built(c) {
                            want.push(c);
                        }
                    }
                },
                BinOp::Shl | BinOp::Shr => {}
            }
            for c in want {
                match out.iter().position(|o| o.0 == c) {
                    Some(k) => out[k].1 = out[k].1.max(until[i]),
                    None if out.len() < 6 => out.push((c, until[i])),
                    None => {}
                }
            }
        }
    }
    out
}

fn is_compare(op: BinOp) -> bool {
    matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
}

/// Linear scan. Returns the location of every value, the callee-saved registers used and the
/// frame slots; AArch64 also returns the callee-saved float registers used (d8-d15, as xmm16-23).
fn allocate(ivs: &[Interval], nv: usize, arm: bool) -> (Vec<Loc>, Vec<Reg>, u32, Vec<u8>) {
    let (caller_saved, callee_saved): (&[Reg], &[Reg]) = if arm { (&ARM_CALLER_SAVED, &ARM_CALLEE_SAVED) } else { (&CALLER_SAVED, &CALLEE_SAVED) };
    let mut loc = vec![Loc::Stack(0); nv];
    let mut slots = 0u32;
    let mut active: Vec<(u32, Value, Loc, bool, bool)> = vec![]; // (end, value, loc, crosses_call, wide)
    let mut free_int: Vec<Reg> = caller_saved.iter().chain(callee_saved.iter()).copied().collect();
    let mut free_f: Vec<u8> = FLOAT_POOL.to_vec();
    // AArch64: floats live across calls take d8-d15, whose low halves callees keep (popped from the end).
    let mut free_cf: Vec<u8> = if arm { (16..24).rev().collect() } else { vec![] };
    let mut used_callee = vec![];
    let mut used_f = vec![];
    for iv in ivs {
        // Expire intervals that ended.
        active.retain(|&(end, _, l, _, _)| {
            if end < iv.start {
                match l {
                    Loc::Reg(r) => free_int.push(r),
                    Loc::Xmm(x) if x.0 >= 16 => free_cf.push(x.0),
                    Loc::Xmm(x) => free_f.push(x.0),
                    Loc::Stack(_) => {}
                }
                false
            } else {
                true
            }
        });
        let fits = |r: Reg| !iv.crosses_call || callee_saved.contains(&r);
        let mut hinted = None;
        for h in &iv.hints {
            if iv.float {
                break;
            }
            match *h {
                Hint::Reuse(u) => {
                    if let Some(k) = active.iter().position(|a| a.1 == u && a.0 == iv.start)
                        && let Loc::Reg(r) = active[k].2
                        && fits(r)
                    {
                        // The operand dies here: its register is the result's.
                        active.remove(k);
                        hinted = Some(Loc::Reg(r));
                        break;
                    }
                }
                Hint::Reg(r) => {
                    if fits(r)
                        && let Some(k) = free_int.iter().position(|x| *x == r)
                    {
                        free_int.remove(k);
                        hinted = Some(Loc::Reg(r));
                        break;
                    }
                }
                Hint::Like(u) => {
                    if let Loc::Reg(r) = loc[u.0 as usize]
                        && fits(r)
                        && let Some(k) = free_int.iter().position(|x| *x == r)
                    {
                        free_int.remove(k);
                        hinted = Some(Loc::Reg(r));
                        break;
                    }
                }
            }
        }
        let got = if hinted.is_some() {
            hinted
        } else if iv.float {
            // The xmm registers are caller-saved: floats live across calls go to the stack (AArch64:
            // to d8-d15; vectors need all 128 bits, which callees do not keep).
            if !iv.crosses_call {
                free_f.pop().map(|x| Loc::Xmm(Xmm(x)))
            } else if !iv.wide {
                free_cf.pop().map(|x| Loc::Xmm(Xmm(x)))
            } else {
                None
            }
        } else {
            let pick = if iv.crosses_call {
                free_int.iter().position(|r| callee_saved.contains(r))
            } else {
                free_int.iter().position(|r| caller_saved.contains(r)).or_else(|| (!free_int.is_empty()).then_some(0))
            };
            pick.map(|i| Loc::Reg(free_int.remove(i)))
        };
        let l = match got {
            Some(l) => l,
            None => {
                // Spill whichever compatible active interval ends last, if it outlives this one.
                let victim = active
                    .iter()
                    .enumerate()
                    .filter(|(_, (end, _, l, _, _))| {
                        // The freed register must suit the current interval.
                        *end > iv.end
                            && match l {
                                Loc::Reg(r) => !iv.float && (!iv.crosses_call || callee_saved.contains(r)),
                                Loc::Xmm(x) => iv.float && (!iv.crosses_call || (x.0 >= 16 && !iv.wide)),
                                Loc::Stack(_) => false,
                            }
                    })
                    .max_by_key(|(_, (end, ..))| *end)
                    .map(|(i, _)| i);
                match victim {
                    Some(i) => {
                        let (_, v, l, _, wide) = active[i];
                        loc[v.0 as usize] = Loc::Stack(slots);
                        active[i].2 = Loc::Stack(slots);
                        slots += if wide { 2 } else { 1 };
                        l
                    }
                    None => {
                        slots += if iv.wide { 2 } else { 1 };
                        Loc::Stack(slots - if iv.wide { 2 } else { 1 })
                    }
                }
            }
        };
        if let Loc::Reg(r) = l
            && callee_saved.contains(&r)
            && !used_callee.contains(&r)
        {
            used_callee.push(r);
        }
        if let Loc::Xmm(x) = l
            && x.0 >= 16
            && !used_f.contains(&x.0)
        {
            used_f.push(x.0);
        }
        loc[iv.value.0 as usize] = l;
        active.push((iv.end, iv.value, l, iv.crosses_call, iv.wide));
    }
    used_callee.sort_by_key(|r| r.0);
    used_f.sort();
    (loc, used_callee, slots, used_f)
}

// ------------------------------------------------------------ emission

struct FnGen<'a> {
    f: &'a Func,
    cx: &'a TyCtx,
    a: &'a mut Asm,
    funcs: &'a HashMap<FuncId, Label>,
    traps: &'a mut Vec<(usize, String)>,
    rt: Option<Runtime>,
    strings: &'a mut Strings,
    heap: &'a mut HeapCtx,
    layouts: &'a Layouts,
    /// First of the frame slots that hold `concat` part pointers.
    concat_base: u32,
    loc: Vec<Loc>,
    saved: Vec<Reg>,
    /// AArch64: the callee-saved float registers used (`allocate`), kept in frame slots from `fsave`.
    saved_f: Vec<u8>,
    fsave: u32,
    blocks: HashMap<BlockId, Label>,
    order: Vec<BlockId>,
    frame: i32,
    /// The integer constant a value holds, and values that need no code (see `analyze`).
    imm: Vec<Option<i64>>,
    elided: Vec<bool>,
    /// Blocks that only return one of their parameters, with that parameter's index: no code of their
    /// own, every jump to them loads the result and returns.
    rets: HashMap<BlockId, usize>,
    /// No frame pointer: nothing lives in the frame (no spills, no `concat` parts, no stack arguments).
    frameless: bool,
    /// Out-of-line paths emitted after the function.
    cold: Vec<(Label, Cold)>,
    trace: &'a mut Trace,
    files: &'a [SrcFile],
    /// This function's index in `trace.funcs`.
    index: u32,
    /// Source position of the instruction being compiled (`ValueData::at`).
    at: u32,
    /// Additions and subtractions of one that cannot overflow (`no_overflow`).
    no_overflow: Vec<bool>,
    /// AArch64: constants held in registers from the entry to a position (`loop_constants`).
    consts: Vec<(i64, Reg, u32)>,
    /// Per block, the position of its end (`block_positions`).
    ends: HashMap<BlockId, u32>,
    /// Field takes and updates of a struct known to be unique (`unique_updates`).
    unique: Vec<bool>,
    /// The two frame slots where lanes of a vector are read and written (`v[i]`, `v[i] = x`).
    lane_base: u32,
    /// A return before the prologue (`leaf_exit`): the entry block's branch then always takes its
    /// other side.
    leaf: Option<LeafExit>,
}

/// A path that returns before the prologue, with nothing saved (AArch64: the return address stays in
/// x30): the entry block only compares integers held in argument registers or constants, and one
/// side of its branch returns one of them without other code.
#[derive(Clone, Copy)]
struct LeafExit {
    op: BinOp,
    x: Value,
    y: Value,
    signed: bool,
    /// The side taken when the comparison holds (else when it fails).
    on_true: bool,
    ret: Value,
    /// That side's block when nothing else jumps to it (it is not emitted).
    skip: Option<BlockId>,
}

/// A path that runs rarely and so sits after the function's code.
enum Cold {
    /// A trap with a message and source position (one per message and line).
    Trap(String, u32),
    /// Call `target` with `args` and `extra`, store the result, and go back.
    Call { target: Label, args: Vec<Value>, extra: Vec<RtArg>, result: Option<Value>, back: Label },
}

/// What a branch tests: the flags of a comparison already made, or whether a register is zero (the
/// comparison with zero is made by the jump: `cmp r, 0` and `je`/`jne`, AArch64 `cbz`/`cbnz`).
#[derive(Clone, Copy)]
enum Test {
    Flags(Cond),
    Zero(Reg, bool),
}

impl Test {
    fn invert(self) -> Test {
        match self {
            Test::Flags(c) => Test::Flags(invert(c)),
            Test::Zero(r, z) => Test::Zero(r, !z),
        }
    }
}

/// A source operand of a two-address instruction.
enum Opd {
    R(Reg),
    I(i32),
    M(Mem),
}

impl<'a> FnGen<'a> {
    #[allow(clippy::too_many_arguments)]
    fn new(
        f: &'a Func,
        cx: &'a TyCtx,
        a: &'a mut Asm,
        funcs: &'a HashMap<FuncId, Label>,
        traps: &'a mut Vec<(usize, String)>,
        rt: Option<Runtime>,
        strings: &'a mut Strings,
        heap: &'a mut HeapCtx,
        layouts: &'a Layouts,
        trace: &'a mut Trace,
        files: &'a [SrcFile],
    ) -> Self {
        let order = f.rpo();
        let (imm, mut elided) = analyze(f, cx, &order);
        let mut rets = HashMap::new();
        for &b in &order {
            let blk = f.block(b);
            if b != f.entry()
                && blk.insts.is_empty()
                && let Some(Term::Return(v)) = &blk.term
                && let Some(k) = blk.params.iter().position(|p| p == v)
            {
                rets.insert(b, k);
                elided[v.0 as usize] = true;
            }
        }
        let (mut ivs, calls) = intervals(f, cx, &order, &elided);
        // AArch64: the constants of loops live in registers from the entry on, as values after the others.
        let nv = f.values.len();
        let (_, ends_at) = block_positions(f, &order);
        let wanted = if a.arm { loop_constants(f, cx, &order, &imm) } else { vec![] };
        for (k, &(_, last)) in wanted.iter().enumerate() {
            let end = ends_at[last];
            let value = Value((nv + k) as u32);
            let at = ivs.iter().position(|i| i.start > 0).unwrap_or(ivs.len());
            ivs.insert(at, Interval { value, start: 0, end, float: false, wide: false, crosses_call: calls.iter().any(|&c| c < end), hints: vec![] });
        }
        let (mut loc, saved, slots, saved_f) = allocate(&ivs, nv + wanted.len(), a.arm);
        let consts: Vec<(i64, Reg, u32)> = wanted
            .iter()
            .enumerate()
            .filter_map(|(k, &(c, last))| match loc[nv + k] {
                Loc::Reg(r) => Some((c, r, ends_at[last])),
                _ => None,
            })
            .collect();
        loc.truncate(nv);
        let ends: HashMap<BlockId, u32> = order.iter().copied().zip(ends_at.iter().copied()).collect();
        let mut no_overflow = no_overflow(f, cx, &order, &imm);
        for (v, b) in bounded_arith(f, cx, &order, &imm).into_iter().enumerate() {
            no_overflow[v] |= b;
        }
        let unique = unique_updates(f, &order);
        // Frame slots for the part pointers of the widest `concat`.
        let concat_parts = f
            .values
            .iter()
            .filter_map(|v| match &v.def {
                ValueDef::Inst(Inst::Builtin(n, args)) if n == "concat" => Some(args.len() as u32),
                _ => None,
            })
            .max()
            .unwrap_or(0);
        // Two slots for the lanes of vectors, when they are read or written.
        let lane_slots = if f.values.iter().any(|v| matches!(&v.def, ValueDef::Inst(Inst::Builtin(n, a)) if matches!(n.as_str(), "index" | "index_set") && is_vector(cx, f, a[0]))) { 2 } else { 0 };
        let mut blocks = HashMap::new();
        for &b in &order {
            blocks.insert(b, a.new_label());
        }
        let entry_tys: Vec<TyId> = f.block(f.entry()).params.iter().map(|p| f.ty(*p)).collect();
        let stack_params = plan(cx, &entry_tys).iter().any(|s| s.is_none());
        let fsave = slots + concat_parts + lane_slots;
        let frameless = fsave + saved_f.len() as u32 == 0 && !stack_params;
        // A function of plain arithmetic never calls anything, so it needs no aligned stack.
        let simple = order.iter().all(|&b| {
            f.block(b).insts.iter().all(|&v| matches!(&f.values[v.0 as usize].def, ValueDef::Inst(Inst::Const(_) | Inst::Bin(..) | Inst::Un(..))))
        });
        let lane_base = slots + concat_parts;
        let leaf = leaf_exit(f, cx, &imm, &elided, &rets);
        let mut g = FnGen { f, cx, a, funcs, traps, rt, strings, heap, layouts, concat_base: slots, loc, saved, saved_f, fsave, blocks, order, frame: 0, imm, elided, rets, frameless, cold: vec![], index: trace.funcs.len() as u32, trace, files, at: 0, no_overflow, consts, ends, unique, lane_base, leaf };
        g.prologue(fsave + g.saved_f.len() as u32, simple);
        // The return address sits above the frame, the saved registers and the frame pointer.
        let depth = g.frame as u32 + 8 * (g.saved.len() as u32 + u32::from(!g.frameless));
        g.trace.funcs.push((f.name.clone(), depth, 0, 0));
        g
    }

    fn class(&self, v: Value) -> Class {
        class_of(self.cx, self.f.ty(v)).unwrap_or(Class::Int(IntTy::I64))
    }

    fn mv(&self, v: Value) -> Mv {
        match self.class(v) {
            Class::Int(_) => Mv::I,
            Class::Float => Mv::F,
            Class::Vec(_) => Mv::V,
        }
    }

    /// The 16 bytes of a vector in frame slots `slot` and `slot + 1`.
    fn vmem(&self, slot: u32) -> Mem {
        self.mem(slot + 1)
    }

    fn vload(&mut self, x: Xmm, v: Value) {
        match self.loc[v.0 as usize] {
            Loc::Xmm(s) if s == x => {}
            Loc::Xmm(s) => self.a.movaps_rr(x, s),
            Loc::Stack(i) => {
                let m = self.vmem(i);
                self.a.movdqu_load(x, m);
            }
            Loc::Reg(_) => unreachable!("vectors live in xmm registers or the frame"),
        }
    }

    fn vstore(&mut self, v: Value, x: Xmm) {
        match self.loc[v.0 as usize] {
            Loc::Xmm(d) if d == x => {}
            Loc::Xmm(d) => self.a.movaps_rr(d, x),
            Loc::Stack(i) => {
                let m = self.vmem(i);
                self.a.movdqu_store(m, x);
            }
            Loc::Reg(_) => unreachable!("vectors live in xmm registers or the frame"),
        }
    }

    fn mem(&self, slot: u32) -> Mem {
        Mem::base(Reg::RBP, -8 * (self.saved.len() as i32 + 1 + slot as i32))
    }

    fn prologue(&mut self, slots: u32, simple: bool) {
        use crate::dwarf::Step;
        // The canonical frame address is rsp + 8 at the entry, then rbp + 16 (or rsp plus the pushes).
        let mut steps = vec![];
        let mut cfa = 8;
        if let Some(l) = self.leaf {
            self.emit_leaf_exit(l);
        }
        // AArch64: x28 is the canonical frame address until `settle` (the pushes are pending), and the
        // return address is in x30 until `fn_entry` stores it.
        let arm = self.a.arm;
        self.a.fn_entry();
        if arm {
            steps.push((self.a.pos() as u32, Step::Ret(8)));
        }
        if !self.frameless {
            self.a.push(Reg::RBP);
            if !arm {
                steps.push((self.a.pos() as u32, Step::Cfa(Reg::RSP, 16)));
            }
            steps.push((self.a.pos() as u32, Step::Saved(Reg::RBP, 16)));
            self.a.mov_rr(Size::B64, Reg::RBP, Reg::RSP);
            steps.push((self.a.pos() as u32, Step::Cfa(Reg::RBP, 16)));
            cfa = 16;
        }
        for r in self.saved.clone() {
            self.a.push(r);
            cfa += 8;
            if self.frameless && !arm {
                steps.push((self.a.pos() as u32, Step::Cfa(Reg::RSP, cfa)));
            }
            steps.push((self.a.pos() as u32, Step::Saved(r, cfa)));
        }
        let mut frame = slots as i32 * 8;
        // The return address and the saved registers (and the frame pointer) must leave rsp 16-aligned.
        let pushed = self.saved.len() as i32 + i32::from(!self.frameless);
        if !simple && (pushed * 8 + frame) % 16 != 8 {
            frame += 8;
        }
        if frame > 0 {
            self.a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, frame);
            if self.frameless && !arm {
                steps.push((self.a.pos() as u32, Step::Cfa(Reg::RSP, cfa + frame as u32)));
            }
            steps.push((self.a.pos() as u32, Step::Alloc(frame as u32)));
        }
        // AArch64: x28 takes the frame now, in the lowest push when it can.
        self.a.settle();
        if arm && self.frameless {
            steps.push((self.a.pos() as u32, Step::Cfa(Reg::RSP, cfa + frame as u32)));
        }
        for (k, x) in self.saved_f.clone().into_iter().enumerate() {
            let m = self.mem(self.fsave + k as u32);
            self.a.movsd_store(m, Xmm(x));
        }
        self.frame = frame;
        self.trace.frames.push((self.a.pos() as u32, steps));
    }

    /// The leaf exit: the comparison on the argument registers, a jump to the prologue unless it
    /// takes the exit, the result in rax and a return.
    fn emit_leaf_exit(&mut self, l: LeafExit) {
        let entry_tys: Vec<TyId> = self.f.block(self.f.entry()).params.iter().map(|p| self.f.ty(*p)).collect();
        let places = plan(self.cx, &entry_tys);
        let params = self.f.block(self.f.entry()).params.clone();
        let arg = |v: Value| -> Option<Reg> {
            let k = params.iter().position(|p| *p == v)?;
            match places[k] {
                Some(Loc::Reg(r)) => Some(r),
                _ => None,
            }
        };
        let full = self.a.new_label();
        let xr = match arg(l.x) {
            Some(r) => r,
            None => {
                self.a.mov_ri(Reg::RAX, self.imm[l.x.0 as usize].unwrap());
                Reg::RAX
            }
        };
        if matches!(l.op, BinOp::Eq | BinOp::Ne) && self.imm[l.y.0 as usize] == Some(0) {
            // The exit is taken when `x == 0` holds as `op` wants it.
            let exit_on_zero = (l.op == BinOp::Eq) == l.on_true;
            self.a.jz_cmp(xr, !exit_on_zero, full);
        } else {
            match (arg(l.y), self.imm[l.y.0 as usize]) {
                (Some(r), _) => self.a.alu_rr(Alu::Cmp, Size::B64, xr, r),
                (None, Some(c)) => match i32::try_from(c) {
                    Ok(c32) => self.a.alu_ri(Alu::Cmp, Size::B64, xr, c32),
                    Err(_) => {
                        self.a.mov_ri(Reg::RCX, c);
                        self.a.alu_rr(Alu::Cmp, Size::B64, xr, Reg::RCX);
                    }
                },
                (None, None) => unreachable!("leaf exits compare arguments and constants"),
            }
            let c = cond_of(l.op, l.signed);
            self.a.jcc(if l.on_true { invert(c) } else { c }, full);
        }
        match arg(l.ret) {
            Some(r) => self.a.mov_rr(Size::B64, Reg::RAX, r),
            None => self.a.mov_ri(Reg::RAX, self.imm[l.ret.0 as usize].unwrap()),
        }
        self.a.leaf_ret();
        self.a.bind(full);
    }

    fn emit_function(&mut self) {
        // Incoming arguments -> entry block parameters.
        let params = self.f.block(self.f.entry()).params.clone();
        let tys: Vec<TyId> = params.iter().map(|p| self.f.ty(*p)).collect();
        let slots = plan(self.cx, &tys);
        let mut moves = vec![];
        let mut from_stack = vec![];
        for (p, slot) in params.iter().zip(&slots) {
            match slot {
                Some(src) => moves.push((self.loc[p.0 as usize], *src, self.mv(*p))),
                None => from_stack.push(*p),
            }
        }
        self.parallel_moves(moves);
        // Arguments passed on the stack sit above the saved frame pointer and the return address.
        for (k, p) in from_stack.into_iter().enumerate() {
            let at = Mem::base(Reg::RBP, 16 + 8 * k as i32);
            if self.class(p) == Class::Float {
                self.a.movsd_load(FSCRATCH, at);
                self.fstore(p, FSCRATCH);
            } else {
                self.a.load(Size::B64, SCRATCH, at);
                self.store(p, SCRATCH);
            }
        }
        for (c, r, _) in self.consts.clone() {
            self.a.mov_ri(r, c);
        }
        let skip = self.leaf.and_then(|l| l.skip);
        let order: Vec<BlockId> = self.order.iter().copied().filter(|b| !self.rets.contains_key(b) && Some(*b) != skip).collect();
        // Targets of back edges start on a 16-byte boundary.
        let mut headers = vec![];
        for (i, &b) in order.iter().enumerate() {
            for s in self.f.block(b).term.as_ref().unwrap().successors() {
                if let Some(j) = order.iter().position(|&x| x == s)
                    && j <= i
                    && !headers.contains(&s)
                {
                    headers.push(s);
                }
            }
        }
        for (i, &b) in order.iter().enumerate() {
            let next = order.get(i + 1).copied();
            if headers.contains(&b) {
                self.a.align(16, 0x90);
            }
            self.a.bind(self.blocks[&b]);
            // The constants whose registers hold them through this block.
            let end = self.ends[&b];
            self.a.arm_consts = self.consts.iter().filter(|k| k.2 >= end).map(|k| (k.0, k.1)).collect();
            self.block(b, next);
        }
        self.a.arm_consts.clear();
        // Out-of-line failure paths.
        for (l, c) in std::mem::take(&mut self.cold) {
            self.a.bind(l);
            match c {
                Cold::Trap(msg, at) => {
                    self.locate(at);
                    self.trap(&msg)
                }
                Cold::Call { target, args, extra, result, back } => {
                    self.call_rt_then(target, &args, &extra);
                    if let Some(v) = result {
                        self.store(v, Reg::RAX);
                    }
                    self.a.jmp(back);
                }
            }
        }
    }

    fn epilogue(&mut self) {
        for (k, x) in self.saved_f.clone().into_iter().enumerate() {
            let m = self.mem(self.fsave + k as u32);
            self.a.movsd_load(Xmm(x), m);
        }
        if self.frame > 0 {
            self.a.alu_ri(Alu::Add, Size::B64, Reg::RSP, self.frame);
        }
        for r in self.saved.clone().into_iter().rev() {
            self.a.pop(r);
        }
        if !self.frameless {
            self.a.pop(Reg::RBP);
        }
        self.a.ret();
    }

    // -------------------------------------------------------- moves

    fn load(&mut self, r: Reg, v: Value) {
        match self.loc[v.0 as usize] {
            Loc::Reg(s) if s == r => {}
            Loc::Reg(s) => self.a.mov_rr(Size::B64, r, s),
            Loc::Stack(i) => {
                let m = self.mem(i);
                self.a.load(Size::B64, r, m);
            }
            Loc::Xmm(x) => self.a.movq_rx(r, x),
        }
    }

    fn store(&mut self, v: Value, r: Reg) {
        match self.loc[v.0 as usize] {
            Loc::Reg(d) if d == r => {}
            Loc::Reg(d) => self.a.mov_rr(Size::B64, d, r),
            Loc::Stack(i) => {
                let m = self.mem(i);
                self.a.store(Size::B64, m, r);
            }
            Loc::Xmm(x) => self.a.movq_xr(x, r),
        }
    }

    fn fload(&mut self, x: Xmm, v: Value) {
        match self.loc[v.0 as usize] {
            Loc::Xmm(s) if s == x => {}
            Loc::Xmm(s) => self.a.movsd_rr(x, s),
            Loc::Stack(i) => {
                let m = self.mem(i);
                self.a.movsd_load(x, m);
            }
            Loc::Reg(r) => self.a.movq_xr(x, r),
        }
    }

    fn fstore(&mut self, v: Value, x: Xmm) {
        match self.loc[v.0 as usize] {
            Loc::Xmm(d) if d == x => {}
            Loc::Xmm(d) => self.a.movsd_rr(d, x),
            Loc::Stack(i) => {
                let m = self.mem(i);
                self.a.movsd_store(m, x);
            }
            Loc::Reg(r) => self.a.movq_rx(r, x),
        }
    }

    fn mov_loc(&mut self, dst: Loc, src: Loc, float: bool) {
        match (dst, src, float) {
            (Loc::Reg(d), Loc::Reg(s), _) => self.a.mov_rr(Size::B64, d, s),
            (Loc::Reg(d), Loc::Stack(i), _) => {
                let m = self.mem(i);
                self.a.load(Size::B64, d, m);
            }
            (Loc::Stack(i), Loc::Reg(s), _) => {
                let m = self.mem(i);
                self.a.store(Size::B64, m, s);
            }
            (Loc::Stack(i), Loc::Stack(j), false) => {
                let (mi, mj) = (self.mem(i), self.mem(j));
                self.a.load(Size::B64, Reg::RAX, mj);
                self.a.store(Size::B64, mi, Reg::RAX);
            }
            (Loc::Stack(i), Loc::Stack(j), true) => {
                let (mi, mj) = (self.mem(i), self.mem(j));
                self.a.movsd_load(Xmm(14), mj);
                self.a.movsd_store(mi, Xmm(14));
            }
            (Loc::Xmm(d), Loc::Xmm(s), _) => self.a.movsd_rr(d, s),
            (Loc::Xmm(d), Loc::Stack(i), _) => {
                let m = self.mem(i);
                self.a.movsd_load(d, m);
            }
            (Loc::Stack(i), Loc::Xmm(s), _) => {
                let m = self.mem(i);
                self.a.movsd_store(m, s);
            }
            (Loc::Xmm(d), Loc::Reg(s), _) => self.a.movq_xr(d, s),
            (Loc::Reg(d), Loc::Xmm(s), _) => self.a.movq_rx(d, s),
        }
    }

    /// Perform simultaneous moves `dst <- src` of integers (or floats, with `true`).
    fn parallel_move(&mut self, moves: Vec<(Loc, Loc, bool)>) {
        self.parallel_moves(moves.into_iter().map(|(d, s, fl)| (d, s, if fl { Mv::F } else { Mv::I })).collect());
    }

    /// A move of 16 bytes of a vector; the others go through `mov_loc`.
    fn mov_kind(&mut self, dst: Loc, src: Loc, kind: Mv) {
        if kind != Mv::V {
            return self.mov_loc(dst, src, kind == Mv::F);
        }
        match (dst, src) {
            (Loc::Xmm(d), Loc::Xmm(s)) => self.a.movaps_rr(d, s),
            (Loc::Xmm(d), Loc::Stack(i)) => {
                let m = self.vmem(i);
                self.a.movdqu_load(d, m);
            }
            (Loc::Stack(i), Loc::Xmm(s)) => {
                let m = self.vmem(i);
                self.a.movdqu_store(m, s);
            }
            (Loc::Stack(i), Loc::Stack(j)) => {
                let (mi, mj) = (self.vmem(i), self.vmem(j));
                self.a.movdqu_load(Xmm(14), mj);
                self.a.movdqu_store(mi, Xmm(14));
            }
            _ => unreachable!("vectors live in xmm registers or the frame"),
        }
    }

    /// Perform simultaneous moves `dst <- src`, breaking cycles through a scratch register.
    fn parallel_moves(&mut self, moves: Vec<(Loc, Loc, Mv)>) {
        let mut pending: Vec<(Loc, Loc, Mv)> = moves.into_iter().filter(|(d, s, _)| d != s).collect();
        while !pending.is_empty() {
            let ready = pending.iter().position(|(d, _, _)| !pending.iter().any(|(_, s, _)| s == d));
            match ready {
                Some(i) => {
                    let (d, s, kind) = pending.remove(i);
                    self.mov_kind(d, s, kind);
                }
                None => {
                    // A cycle: save one destination in scratch and redirect its readers.
                    let (d, _, kind) = pending[0];
                    let tmp = if kind == Mv::I { Loc::Reg(SCRATCH) } else { Loc::Xmm(FSCRATCH) };
                    self.mov_kind(tmp, d, kind);
                    for m in pending.iter_mut() {
                        if m.1 == d {
                            m.1 = tmp;
                        }
                    }
                }
            }
        }
    }

    fn edge(&mut self, target: BlockId, args: &[Value]) {
        let params = self.f.block(target).params.clone();
        let moves = params.iter().zip(args).map(|(p, a)| (self.loc[p.0 as usize], self.loc[a.0 as usize], self.mv(*p))).collect();
        self.parallel_moves(moves);
    }

    // -------------------------------------------------------- traps

    /// Record the return address of the call just emitted, for the trace of a trap; `extra` bytes
    /// of stack arguments sit between it and the body's stack pointer.
    fn site(&mut self, extra: i32) {
        if self.rt.is_none() {
            return;
        }
        let (file, line, inl) = self.position(self.at);
        self.trace.sites.push((self.a.pos() as u32, self.index, file, line, extra as u32, inl));
    }

    /// Make `at` the position of the code that follows, for traces and debuggers.
    fn locate(&mut self, at: u32) {
        self.at = at;
        let at = if at & INLINED != 0 { self.f.inlined[(at & !INLINED) as usize].at } else { at };
        let (file, line) = line_of(self.files, at);
        let pos = self.a.pos() as u32;
        let lines = &mut self.trace.lines;
        match lines.last() {
            Some(&(_, f, l)) if (f, l) == (file, line) => {}
            Some(&(p, ..)) if p == pos => *lines.last_mut().unwrap() = (pos, file, line),
            _ => lines.push((pos, file, line)),
        }
    }

    /// The file (+ 1), line and inlined call (+ 1, see `Trace::inline`) of position `at`.
    fn position(&mut self, at: u32) -> (u32, u32, u32) {
        if at & INLINED == 0 {
            let (file, line) = line_of(self.files, at);
            return (file, line, 0);
        }
        let e = self.f.inlined[(at & !INLINED) as usize].clone();
        let (file, line, outer) = self.position(e.call);
        let inl = self.trace.inline(&e.callee, file, line, outer);
        let (file, line) = line_of(self.files, e.at);
        (file, line, inl)
    }

    fn trap(&mut self, msg: &str) {
        self.traps.push((self.a.pos(), msg.to_string()));
        match self.rt {
            Some(rt) => {
                let l = self.strings.get(self.a, msg);
                self.a.lea(Reg::RDI, Mem::Label(l));
                self.a.call(rt.trap);
                self.site(0);
            }
            None => self.a.ud2(),
        }
    }

    /// Jump to an out-of-line trap (after the function's code) when `c` holds.
    fn trap_if(&mut self, c: Cond, msg: &str) {
        let l = self.trap_label(msg);
        self.a.jcc(c, l);
    }

    /// The out-of-line trap with `msg` at the current position.
    fn trap_label(&mut self, msg: &str) -> Label {
        // One stub per message and source line, so that the trace names the line.
        let here = self.position(self.at);
        let mut known = None;
        for k in 0..self.cold.len() {
            if let (l, Cold::Trap(m, at)) = &self.cold[k]
                && m == msg
            {
                let (l, at) = (*l, *at);
                if self.position(at) == here {
                    known = Some(l);
                    break;
                }
            }
        }
        match known {
            Some(l) => l,
            None => {
                let l = self.a.new_label();
                self.cold.push((l, Cold::Trap(msg.to_string(), self.at)));
                l
            }
        }
    }

    /// Trap unless the 64-bit value in `r` is a canonical `t`.
    fn check_range(&mut self, r: Reg, t: IntTy) {
        if t.bits() == 64 {
            return;
        }
        let size = match t.bits() {
            8 => Size::B8,
            16 => Size::B16,
            _ => Size::B32,
        };
        if t.signed() {
            self.a.movsx_rr(size, SCRATCH, r);
        } else {
            self.a.movzx_rr(size, SCRATCH, r);
        }
        self.a.alu_rr(Alu::Cmp, Size::B64, SCRATCH, r);
        self.trap_if(Cond::Ne, "integer overflow");
    }

    // -------------------------------------------------------- instructions

    fn block(&mut self, b: BlockId, next: Option<BlockId>) {
        for &v in &self.f.block(b).insts.clone() {
            let ValueDef::Inst(inst) = &self.f.values[v.0 as usize].def else { continue };
            if self.elided[v.0 as usize] {
                continue;
            }
            self.locate(self.f.values[v.0 as usize].at);
            self.inst(v, inst.clone());
        }
        match self.f.block(b).term.clone().unwrap() {
            Term::Jump(t, args) => self.go(t, &args, next),
            Term::Branch(_, t, ta, e, ea) if b == self.f.entry() && self.leaf.is_some() => {
                // The leaf exit took the other side before the prologue.
                if self.leaf.unwrap().on_true {
                    self.go(e, &ea, next)
                } else {
                    self.go(t, &ta, next)
                }
            }
            Term::Branch(c, t, ta, e, ea) => {
                let cond = if self.elided[c.0 as usize] {
                    // A comparison used only here: compare and branch on the flags (or, with zero, on
                    // the register: AArch64 `cbz`).
                    let ValueDef::Inst(Inst::Bin(op, x, y)) = self.f.values[c.0 as usize].def.clone() else { unreachable!() };
                    let Class::Int(it) = self.class(x) else { unreachable!() };
                    if matches!(op, BinOp::Eq | BinOp::Ne) && self.imm[y.0 as usize] == Some(0) && self.const_reg(y).is_none() {
                        Test::Zero(self.src(x, Reg::RAX), op == BinOp::Eq)
                    } else {
                        Test::Flags(self.compare(op, x, y, it.signed()))
                    }
                } else {
                    let r = self.src(c, Reg::RAX);
                    self.a.test_rr(Size::B8, r, r);
                    Test::Flags(Cond::Ne)
                };
                self.branch(cond, t, &ta, e, &ea, next);
            }
            Term::Switch(v, cases, d) => {
                let r = self.src(v, Reg::RAX);
                for (k, target) in cases {
                    if k == 0 {
                        self.a.jz_cmp(r, true, self.blocks[&target]);
                    } else {
                        self.a.alu_ri(Alu::Cmp, Size::B64, r, k as i32);
                        self.a.jcc(Cond::E, self.blocks[&target]);
                    }
                }
                if Some(d) != next {
                    self.a.jmp(self.blocks[&d]);
                }
            }
            Term::Return(v) => {
                match self.class(v) {
                    Class::Float => self.fload(Xmm(0), v),
                    Class::Vec(_) => self.vload(Xmm(0), v),
                    Class::Int(_) => self.load(Reg::RAX, v),
                }
                self.epilogue();
            }
            Term::Trap(m, at) => {
                self.locate(at);
                self.trap(&m)
            }
            Term::Unreachable => self.trap("entered unreachable code"),
        }
    }

    /// Take the edge to `t`: the moves, then a jump unless `t` follows. A block that only returns a
    /// parameter is not emitted: its edges load the result and return.
    fn go(&mut self, t: BlockId, args: &[Value], next: Option<BlockId>) {
        if let Some(&k) = self.rets.get(&t) {
            let v = args[k];
            match self.class(v) {
                Class::Float => self.fload(Xmm(0), v),
                Class::Vec(_) => self.vload(Xmm(0), v),
                Class::Int(_) => self.into(Reg::RAX, v),
            }
            self.epilogue();
            return;
        }
        self.edge(t, args);
        if Some(t) != next {
            self.a.jmp(self.blocks[&t]);
        }
    }

    /// True when the moves of an edge emit no code.
    fn edge_empty(&self, target: BlockId, args: &[Value]) -> bool {
        if self.rets.contains_key(&target) {
            return false;
        }
        let params = &self.f.block(target).params;
        params.iter().zip(args).all(|(p, a)| self.loc[p.0 as usize] == self.loc[a.0 as usize])
    }

    /// Branch to `t` when `c` holds, else to `e`, falling through to `next` where possible.
    fn branch(&mut self, c: Test, t: BlockId, ta: &[Value], e: BlockId, ea: &[Value], next: Option<BlockId>) {
        let (te, ee) = (self.edge_empty(t, ta), self.edge_empty(e, ea));
        let (tl, el) = (self.blocks[&t], self.blocks[&e]);
        if te && ee {
            if Some(t) == next {
                self.jump_if(c.invert(), el);
            } else {
                self.jump_if(c, tl);
                if Some(e) != next {
                    self.a.jmp(el);
                }
            }
        } else if te {
            self.jump_if(c, tl);
            self.go(e, ea, next);
        } else if ee {
            self.jump_if(c.invert(), el);
            self.go(t, ta, next);
        } else {
            let else_l = self.a.new_label();
            self.jump_if(c.invert(), else_l);
            self.go(t, ta, None);
            self.a.bind(else_l);
            self.go(e, ea, next);
        }
    }

    /// The conditional jump of a branch.
    fn jump_if(&mut self, c: Test, l: Label) {
        match c {
            Test::Flags(c) => self.a.jcc(c, l),
            Test::Zero(r, zero) => self.a.jz_cmp(r, zero, l),
        }
    }

    /// The register that receives the result of `v`: its own, or rax when it lives in memory.
    fn dest(&self, v: Value) -> Reg {
        match self.loc[v.0 as usize] {
            Loc::Reg(r) => r,
            _ => Reg::RAX,
        }
    }

    /// Put the integer value `x` into `r`.
    fn into(&mut self, r: Reg, x: Value) {
        match self.imm[x.0 as usize] {
            Some(c) => self.a.mov_ri(r, c),
            None => self.load(r, x),
        }
    }

    /// A register that holds `x`: its own, or `scratch` after loading it there.
    fn src(&mut self, x: Value, scratch: Reg) -> Reg {
        if self.imm[x.0 as usize].is_none()
            && let Loc::Reg(r) = self.loc[x.0 as usize]
        {
            return r;
        }
        if let Some(r) = self.const_reg(x) {
            return r;
        }
        self.into(scratch, x);
        scratch
    }

    /// `y` as the second operand of an instruction: a register, an immediate or a frame slot.
    /// AArch64: the register that holds the constant `x` here (`consts`), if any.
    fn const_reg(&self, x: Value) -> Option<Reg> {
        let c = self.imm[x.0 as usize]?;
        self.a.arm_consts.iter().find(|k| k.0 == c).map(|k| k.1)
    }

    fn operand(&mut self, y: Value, scratch: Reg) -> Opd {
        if let Some(r) = self.const_reg(y) {
            return Opd::R(r);
        }
        if let Some(c) = self.imm[y.0 as usize] {
            return match i32::try_from(c) {
                Ok(c32) => Opd::I(c32),
                Err(_) => {
                    self.a.mov_ri(scratch, c);
                    Opd::R(scratch)
                }
            };
        }
        match self.loc[y.0 as usize] {
            Loc::Reg(r) => Opd::R(r),
            Loc::Stack(i) => Opd::M(self.mem(i)),
            Loc::Xmm(_) => {
                self.load(scratch, y);
                Opd::R(scratch)
            }
        }
    }

    fn alu(&mut self, op: Alu, d: Reg, y: Opd) {
        match y {
            Opd::R(r) => self.a.alu_rr(op, Size::B64, d, r),
            Opd::I(c) => self.a.alu_ri(op, Size::B64, d, c),
            Opd::M(m) => self.a.alu_rm(op, Size::B64, d, m),
        }
    }

    /// Compare `x` with `y` and return the condition under which `op` holds.
    fn compare(&mut self, op: BinOp, x: Value, y: Value, signed: bool) -> Cond {
        let xr = self.src(x, Reg::RAX);
        let yo = self.operand(y, Reg::RCX);
        self.alu(Alu::Cmp, xr, yo);
        cond_of(op, signed)
    }

    fn inst(&mut self, v: Value, inst: Inst) {
        match inst {
            Inst::Const(c) => match c {
                Const::Int(_) | Const::Bool(_) | Const::Char(_) => {
                    let w = self.dest(v);
                    self.into(w, v);
                    self.store(v, w);
                }
                Const::Unit => {
                    let w = self.dest(v);
                    self.a.mov_ri(w, 0);
                    self.store(v, w);
                }
                Const::Float(x) => {
                    self.a.mov_ri(Reg::RAX, x.to_bits() as i64);
                    self.a.movq_xr(Xmm(0), Reg::RAX);
                    self.fstore(v, Xmm(0));
                }
                Const::Str(text) => {
                    let l = self.strings.get(self.a, &text);
                    self.a.lea(Reg::RAX, Mem::Label(l));
                    self.store(v, Reg::RAX);
                }
            },
            Inst::Bin(op, x, y) => match self.class(x) {
                Class::Float => self.fbin(v, op, x, y),
                Class::Int(t) => self.ibin(v, op, x, y, t),
                Class::Vec(_) => unreachable!("vector operations are builtins"),
            },
            Inst::Un(op, x) => match (op, self.class(x)) {
                (UnOp::Neg, Class::Float) => {
                    self.fload(Xmm(0), x);
                    self.a.mov_ri(Reg::RAX, i64::MIN);
                    self.a.movq_xr(Xmm(1), Reg::RAX);
                    self.a.xorpd(Xmm(0), Xmm(1));
                    self.fstore(v, Xmm(0));
                }
                (UnOp::Neg, Class::Int(t)) => {
                    let w = self.dest(v);
                    self.into(w, x);
                    self.a.unary(Unary::Neg, Size::B64, w);
                    if t.bits() == 64 {
                        self.trap_if(Cond::O, "integer overflow");
                    } else {
                        self.check_range(w, t);
                    }
                    self.store(v, w);
                }
                (UnOp::Not, _) => {
                    let w = self.dest(v);
                    self.into(w, x);
                    self.a.alu_ri(Alu::Xor, Size::B64, w, 1);
                    self.store(v, w);
                }
                (UnOp::BitNot, Class::Int(t)) => {
                    let w = self.dest(v);
                    self.into(w, x);
                    self.a.unary(Unary::Not, Size::B64, w);
                    if !t.signed() && t.bits() < 64 {
                        self.a.mov_ri(SCRATCH, (1i64 << t.bits()) - 1);
                        self.a.alu_rr(Alu::And, Size::B64, w, SCRATCH);
                    }
                    self.store(v, w);
                }
                (UnOp::BitNot, Class::Float) | (_, Class::Vec(_)) => unreachable!(),
            },
            Inst::Call(fid, args) => {
                let tys: Vec<TyId> = args.iter().map(|a| self.f.ty(*a)).collect();
                let slots = plan(self.cx, &tys);
                let mut moves = vec![];
                let mut stack = vec![];
                for (a, slot) in args.iter().zip(&slots) {
                    match slot {
                        Some(dst) => moves.push((*dst, self.loc[a.0 as usize], self.mv(*a))),
                        None => stack.push(*a),
                    }
                }
                // Stack arguments first: loading them may use scratch registers.
                let frame = self.push_stack_args(0, &stack);
                self.parallel_moves(moves);
                self.a.call_fn(self.funcs[&fid]);
                self.site(frame);
                if frame > 0 {
                    self.a.alu_ri(Alu::Add, Size::B64, Reg::RSP, frame);
                }
                match self.class(v) {
                    Class::Float => self.fstore(v, Xmm(0)),
                    Class::Vec(_) => self.vstore(v, Xmm(0)),
                    Class::Int(_) => self.store(v, Reg::RAX),
                }
            }
            Inst::CallExtern(name, args) => self.call_foreign(v, &name, &args),
            Inst::Asm(text, xs) => self.inline_asm(v, &text, &xs),
            Inst::Builtin(name, args) if name == "io.print" || name == "io.eprint" => {
                let rt = self.rt.expect("checked by check_supported");
                self.call_rt(if name == "io.print" { rt.print } else { rt.eprint }, &args, None);
                self.a.mov_ri(Reg::RAX, 0);
                self.store(v, Reg::RAX);
            }
            other => self.heap_inst(v, other),
        }
    }

    fn ibin(&mut self, v: Value, op: BinOp, x: Value, y: Value, t: IntTy) {
        let signed = t.signed();
        let wide = t.bits() == 64;
        match op {
            BinOp::Add | BinOp::Sub | BinOp::And | BinOp::Or | BinOp::Xor => {
                // Constants go to the right of a commutative operation.
                let (x, y) = if op != BinOp::Sub && self.imm[x.0 as usize].is_some() && self.imm[y.0 as usize].is_none() { (y, x) } else { (x, y) };
                let alu = match op {
                    BinOp::Add => Alu::Add,
                    BinOp::Sub => Alu::Sub,
                    BinOp::And => Alu::And,
                    BinOp::Or => Alu::Or,
                    _ => Alu::Xor,
                };
                let w = self.dest(v);
                // The result may take the register of the operand that dies here: keep that one in place.
                let (x, y) = if op != BinOp::Sub && self.imm[y.0 as usize].is_none() && self.loc[y.0 as usize] == Loc::Reg(w) && self.loc[x.0 as usize] != Loc::Reg(w) {
                    (y, x)
                } else {
                    (x, y)
                };
                self.into(w, x);
                let yo = self.operand(y, Reg::RCX);
                self.alu(alu, w, yo);
                if (op == BinOp::Add || op == BinOp::Sub) && !self.no_overflow[v.0 as usize] {
                    match (wide, signed) {
                        (true, true) => self.trap_if(Cond::O, "integer overflow"),
                        (true, false) => self.trap_if(Cond::B, "integer overflow"),
                        _ => self.check_range(w, t),
                    }
                }
                self.store(v, w);
            }
            BinOp::Mul => {
                if wide && !signed {
                    self.into(Reg::RAX, x);
                    self.into(Reg::RCX, y);
                    self.a.unary(Unary::Mul, Size::B64, Reg::RCX);
                    self.trap_if(Cond::O, "integer overflow");
                    self.store(v, Reg::RAX);
                } else {
                    let (x, y) = if self.imm[x.0 as usize].is_some() && self.imm[y.0 as usize].is_none() { (y, x) } else { (x, y) };
                    let w = self.dest(v);
                    // Narrow types check the range of the result, not the flags.
                    let flags = wide && !self.no_overflow[v.0 as usize];
                    match self.imm[y.0 as usize].and_then(|c| i32::try_from(c).ok()) {
                        Some(c) => {
                            let xr = self.src(x, w);
                            if flags {
                                self.a.imul_rri(Size::B64, w, xr, c);
                            } else {
                                self.a.mul_rri(Size::B64, w, xr, c);
                            }
                        }
                        None => {
                            self.into(w, x);
                            let yr = self.src(y, Reg::RCX);
                            if flags {
                                self.a.imul_rr(Size::B64, w, yr);
                            } else {
                                self.a.mul_rr(Size::B64, w, yr);
                            }
                        }
                    }
                    if flags {
                        self.trap_if(Cond::O, "integer overflow");
                    } else if !wide {
                        self.check_range(w, t);
                    }
                    self.store(v, w);
                }
            }
            BinOp::Div | BinOp::Rem => {
                // A constant divisor from 2 to i32::MAX (and, for signed types, from -i32::MAX to -2):
                // multiply by a magic number (values of the types whose 64-bit form is never above
                // 2^63 - 1: signed ones and narrow unsigned ones), or shift when it is a power of two.
                if let Some(d) = const_divisor(self.imm[y.0 as usize], signed, wide) {
                    self.divide_const(v, op == BinOp::Rem, x, d, signed);
                    return;
                }
                self.into(Reg::RAX, x);
                self.into(Reg::RCX, y);
                // A constant divisor needs no zero (or -1) test.
                let known = self.imm[y.0 as usize].filter(|&c| c != 0);
                if known.is_none() {
                    let l = self.trap_label("division by zero");
                    self.a.jz(Reg::RCX, true, l);
                }
                if signed {
                    if wide && known.is_none_or(|c| c == -1) {
                        // i64::MIN / -1 overflows (and faults in hardware).
                        let ok = self.a.new_label();
                        self.a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, -1);
                        self.a.jcc(Cond::Ne, ok);
                        self.a.mov_ri(SCRATCH, i64::MIN);
                        self.a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, SCRATCH);
                        self.trap_if(Cond::E, "integer overflow");
                        self.a.bind(ok);
                    }
                    self.a.cqo();
                    self.a.unary(Unary::Idiv, Size::B64, Reg::RCX);
                } else {
                    self.a.alu_rr(Alu::Xor, Size::B32, Reg::RDX, Reg::RDX);
                    self.a.unary(Unary::Div, Size::B64, Reg::RCX);
                }
                if op == BinOp::Rem {
                    self.a.mov_rr(Size::B64, Reg::RAX, Reg::RDX);
                }
                if !wide && op == BinOp::Div {
                    self.check_range(Reg::RAX, t);
                }
                self.store(v, Reg::RAX);
            }
            BinOp::Shl | BinOp::Shr => {
                let sh = match op {
                    BinOp::Shl => Shift::Shl,
                    _ if signed => Shift::Sar,
                    _ => Shift::Shr,
                };
                // A constant amount in range needs no test and no rcx.
                let by = self.imm[y.0 as usize].filter(|&c| 0 <= c && c < t.bits() as i64);
                let w = if by.is_some() { self.dest(v) } else { Reg::RAX };
                self.into(w, x);
                match by {
                    Some(c) => self.a.shift_ri(sh, Size::B64, w, c as u8),
                    None => {
                        self.into(Reg::RCX, y);
                        self.a.alu_ri(Alu::Cmp, Size::B64, Reg::RCX, t.bits() as i32);
                        self.trap_if(Cond::Ae, "shift amount out of range");
                        self.a.shift_cl(sh, Size::B64, w);
                    }
                }
                if op == BinOp::Shl && !wide {
                    // Wrap to the type's width, as the interpreter does.
                    let size = match t.bits() {
                        8 => Size::B8,
                        16 => Size::B16,
                        _ => Size::B32,
                    };
                    if signed {
                        self.a.movsx_rr(size, w, w);
                    } else {
                        self.a.movzx_rr(size, w, w);
                    }
                }
                self.store(v, w);
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let c = self.compare(op, x, y, signed);
                let w = self.dest(v);
                self.a.setcc(c, w);
                self.a.movzx_rr(Size::B8, w, w);
                self.store(v, w);
            }
        }
    }

    /// `x / d` or `x % d` for a constant `d >= 2`, without `idiv`: the high half of `x * magic`,
    /// shifted, plus one for a negative quotient (Hacker's Delight, section 10-4).
    fn divide_const(&mut self, v: Value, rem: bool, x: Value, d: i64, signed: bool) {
        // A negative divisor: the remainder is that of its absolute value, the quotient its negation
        // (which cannot overflow: the dividend's magnitude is halved at least).
        let negate = d < 0 && !rem;
        let d = d.abs();
        if d & (d - 1) == 0 {
            let k = d.trailing_zeros() as u8;
            self.into(Reg::RCX, x);
            if !signed {
                // Unsigned: a shift or a mask.
                if rem {
                    self.and_mask(Reg::RCX, d - 1);
                } else {
                    self.a.shift_ri(Shift::Shr, Size::B64, Reg::RCX, k);
                }
                self.store(v, Reg::RCX);
                return;
            }
            // Signed: bias a negative dividend by d - 1 so that the shift rounds toward zero.
            self.a.mov_rr(Size::B64, Reg::RAX, Reg::RCX);
            self.a.shift_ri(Shift::Sar, Size::B64, Reg::RAX, 63);
            self.a.shift_ri(Shift::Shr, Size::B64, Reg::RAX, 64 - k);
            if rem {
                self.a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
                self.a.alu_rr(Alu::Add, Size::B64, Reg::RDX, Reg::RAX);
                self.and_mask(Reg::RDX, d - 1);
                self.a.alu_rr(Alu::Sub, Size::B64, Reg::RDX, Reg::RAX);
                self.store(v, Reg::RDX);
            } else {
                self.a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RCX);
                self.a.shift_ri(Shift::Sar, Size::B64, Reg::RAX, k);
                if negate {
                    self.a.unary(Unary::Neg, Size::B64, Reg::RAX);
                }
                self.store(v, Reg::RAX);
            }
            return;
        }
        let (m, s) = magic(d as u64);
        if self.a.arm && rem {
            // AArch64 takes the dividend and leaves the remainder in any register.
            let xr = self.src(x, Reg::RCX);
            self.a.magic_quotient_of(xr, m, s);
            let w = self.dest(v);
            self.a.sub_product_of(w, xr, Reg::RDX, d as i32);
            self.store(v, w);
            return;
        }
        self.into(Reg::RCX, x);
        self.a.magic_quotient(m, s);
        if rem {
            self.a.sub_product(Reg::RCX, Reg::RDX, d as i32);
            self.store(v, Reg::RCX);
        } else {
            if negate {
                self.a.unary(Unary::Neg, Size::B64, Reg::RDX);
            }
            self.store(v, Reg::RDX);
        }
    }

    /// `r &= mask`.
    fn and_mask(&mut self, r: Reg, mask: i64) {
        match i32::try_from(mask) {
            Ok(m) => self.a.alu_ri(Alu::And, Size::B64, r, m),
            Err(_) => {
                self.a.mov_ri(SCRATCH, mask);
                self.a.alu_rr(Alu::And, Size::B64, r, SCRATCH);
            }
        }
    }

    fn fbin(&mut self, v: Value, op: BinOp, x: Value, y: Value) {
        self.fload(Xmm(0), x);
        self.fload(Xmm(1), y);
        let arith = match op {
            BinOp::Add => Some(Sse::Add),
            BinOp::Sub => Some(Sse::Sub),
            BinOp::Mul => Some(Sse::Mul),
            BinOp::Div => Some(Sse::Div),
            _ => None,
        };
        if let Some(s) = arith {
            self.a.sse_sd(s, Xmm(0), Xmm(1));
            self.fstore(v, Xmm(0));
            return;
        }
        if op == BinOp::Rem {
            // x - trunc(x / y) * y
            self.a.movsd_rr(Xmm(2), Xmm(0));
            self.a.sse_sd(Sse::Div, Xmm(2), Xmm(1));
            self.a.cvttsd2si(Reg::RAX, Xmm(2));
            self.a.cvtsi2sd(Xmm(2), Reg::RAX);
            self.a.sse_sd(Sse::Mul, Xmm(2), Xmm(1));
            self.a.sse_sd(Sse::Sub, Xmm(0), Xmm(2));
            self.fstore(v, Xmm(0));
            return;
        }
        // Comparisons; unordered (NaN) compares false except `!=`.
        match op {
            BinOp::Eq | BinOp::Ne => {
                self.a.ucomisd(Xmm(0), Xmm(1));
                let (c, p) = if op == BinOp::Eq { (Cond::E, Cond::Np) } else { (Cond::Ne, Cond::P) };
                self.a.setcc(c, Reg::RAX);
                self.a.setcc(p, Reg::RCX);
                let alu = if op == BinOp::Eq { Alu::And } else { Alu::Or };
                self.a.alu_rr(alu, Size::B8, Reg::RAX, Reg::RCX);
            }
            BinOp::Lt | BinOp::Le => {
                self.a.ucomisd(Xmm(1), Xmm(0));
                self.a.setcc(if op == BinOp::Lt { Cond::A } else { Cond::Ae }, Reg::RAX);
            }
            _ => {
                self.a.ucomisd(Xmm(0), Xmm(1));
                self.a.setcc(if op == BinOp::Gt { Cond::A } else { Cond::Ae }, Reg::RAX);
            }
        }
        self.a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX);
        self.store(v, Reg::RAX);
    }
}

/// Multiplier and shift for signed 64-bit division by the constant `d >= 2`.
impl FnGen<'_> {
    /// Inline `asm`: the operands in r8, r9, r10, r11, rsi, rdi (in order), the instructions through the
    /// encoder (so the AArch64 translation takes them too), the result in rax. It counts as a call: the
    /// values living across it are in callee-saved registers or the frame.
    fn inline_asm(&mut self, v: Value, text: &str, xs: &[Value]) {
        use crate::asm::Opd;
        const REGS: [Reg; 6] = [Reg::R8, Reg::R9, Reg::R10, Reg::R11, Reg::RSI, Reg::RDI];
        let moves = xs.iter().enumerate().map(|(k, x)| (Loc::Reg(REGS[k]), self.loc[x.0 as usize], false)).collect();
        self.parallel_move(moves);
        let r = |o: &Opd| match o {
            Opd::Reg(n) => Reg(*n),
            Opd::Arg(k) => REGS[*k as usize],
            _ => Reg::RAX,
        };
        let mem = |o: &Opd| match o {
            Opd::Mem(b, None, d) => Mem::base(r(b), *d),
            Opd::Mem(b, Some((i, s)), d) => Mem::indexed(r(b), r(i), *s, *d),
            _ => Mem::base(Reg::RAX, 0),
        };
        for ins in crate::asm::parse(text, xs.len()).expect("checked by check_supported") {
            let alu = match ins.op.as_str() {
                "add" => Some(Alu::Add),
                "sub" => Some(Alu::Sub),
                "and" => Some(Alu::And),
                "or" => Some(Alu::Or),
                "xor" => Some(Alu::Xor),
                "cmp" => Some(Alu::Cmp),
                _ => None,
            };
            match (ins.op.as_str(), ins.args.as_slice()) {
                (op, []) => self.a.plain(op),
                ("mov", [d @ Opd::Mem(..), Opd::Imm(c)]) => self.a.store_imm(Size::B64, mem(d), *c as i32),
                ("mov", [d @ Opd::Mem(..), s]) => self.a.store(Size::B64, mem(d), r(s)),
                ("mov", [d, Opd::Imm(c)]) => self.a.mov_ri(r(d), *c),
                ("mov", [d, s @ Opd::Mem(..)]) => self.a.load(Size::B64, r(d), mem(s)),
                ("mov", [d, s]) => self.a.mov_rr(Size::B64, r(d), r(s)),
                ("lea", [d, s]) => self.a.lea(r(d), mem(s)),
                ("test", [d, s]) => self.a.test_rr(Size::B64, r(d), r(s)),
                ("imul", [d, s]) => self.a.imul_rr(Size::B64, r(d), r(s)),
                ("shl" | "shr" | "sar", [d, s]) => {
                    let op = match ins.op.as_str() {
                        "shl" => Shift::Shl,
                        "shr" => Shift::Shr,
                        _ => Shift::Sar,
                    };
                    match s {
                        Opd::Imm(n) => self.a.shift_ri(op, Size::B64, r(d), *n as u8),
                        _ => self.a.shift_cl(op, Size::B64, r(d)),
                    }
                }
                ("neg", [d]) => self.a.unary(Unary::Neg, Size::B64, r(d)),
                ("not", [d]) => self.a.unary(Unary::Not, Size::B64, r(d)),
                (_, [d @ Opd::Mem(..), Opd::Imm(c)]) => self.a.alu_mi(alu.unwrap(), Size::B64, mem(d), *c as i32),
                (_, [d, Opd::Imm(c)]) => self.a.alu_ri(alu.unwrap(), Size::B64, r(d), *c as i32),
                (_, [d, s @ Opd::Mem(..)]) => self.a.alu_rm(alu.unwrap(), Size::B64, r(d), mem(s)),
                (_, [d, s]) => self.a.alu_rr(alu.unwrap(), Size::B64, r(d), r(s)),
                _ => {}
            }
        }
        self.store(v, Reg::RAX);
    }

    /// An operation of a SIMD vector type: the operands in xmm0 and xmm1, the result in xmm0 (xmm13 and
    /// xmm14 are scratch).
    fn vector(&mut self, v: Value, lane: Lane, op: &str, args: &[Value]) {
        let p = pk(lane);
        let (x0, x1, t1, t2) = (Xmm(0), Xmm(1), Xmm(13), Xmm(14));
        let two = |g: &mut Self, a: Value, b: Value| {
            g.vload(x0, a);
            g.vload(x1, b);
        };
        match op {
            "splat" if lane.float() => {
                self.fload(x1, args[0]);
                if lane == Lane::F32 {
                    self.a.cvtsd2ss(x1, x1);
                }
                self.a.vsplatf(p, x0, x1);
            }
            "splat" => {
                let r = self.src(args[0], Reg::RAX);
                self.a.vsplat(p, x0, r);
            }
            "load" | "load_text" => {
                // List elements are 8-byte words from offset 24; bytes start at offset 16.
                let l = self.src(args[0], Reg::RCX);
                let i = self.src(args[1], Reg::RAX);
                let (scale, off) = if lane == Lane::U8 { (1, 16) } else { (8, 24) };
                self.a.alu_rm(Alu::Cmp, Size::B64, i, Mem::base(l, 8));
                self.trap_if(Cond::Ae, "index out of bounds");
                self.a.lea(Reg::RDX, Mem::base(i, lane.count() as i32));
                self.a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(l, 8));
                self.trap_if(Cond::A, "index out of bounds");
                self.a.movdqu_load(x0, Mem::indexed(l, i, scale, off));
            }
            "add" | "sub" if !lane.float() => {
                // Lanes that overflow trap, as integers do everywhere.
                two(self, args[0], args[1]);
                let sub = op == "sub";
                if lane == Lane::U8 {
                    // Unsigned: the saturated result differs from the wrapped one.
                    self.a.movaps_rr(t1, x0);
                    self.a.vop(if sub { Vop::SubSat } else { Vop::AddSat }, p, t1, x1);
                    self.a.vop(if sub { Vop::Sub } else { Vop::Add }, p, x0, x1);
                    self.a.vop(Vop::Eq, p, t1, x0);
                    self.a.vmask(p, Reg::RAX, t1, t2);
                    self.a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 0xFFFF);
                } else if sub {
                    // `a - b` overflows where `a ^ b` and `a ^ r` are negative.
                    self.a.movaps_rr(t1, x0);
                    self.a.vop(Vop::Sub, p, x0, x1);
                    self.a.movaps_rr(t2, t1);
                    self.a.vop(Vop::Xor, p, t2, x1);
                    self.a.vop(Vop::Xor, p, t1, x0);
                    self.a.vop(Vop::And, p, t1, t2);
                    self.a.vmask(p, Reg::RAX, t1, t2);
                    self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                } else {
                    // `a + b` overflows where `a ^ r` and `b ^ r` are negative.
                    self.a.movaps_rr(t1, x0);
                    self.a.vop(Vop::Add, p, x0, x1);
                    self.a.vop(Vop::Xor, p, t1, x0);
                    self.a.movaps_rr(t2, x1);
                    self.a.vop(Vop::Xor, p, t2, x0);
                    self.a.vop(Vop::And, p, t1, t2);
                    self.a.vmask(p, Reg::RAX, t1, t2);
                    self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                }
                self.trap_if(Cond::Ne, "integer overflow");
            }
            "add" | "sub" | "mul" | "div" | "wrap_add" | "wrap_sub" | "and" | "or" | "xor" | "min" | "max" => {
                two(self, args[0], args[1]);
                let o = match op {
                    "add" | "wrap_add" => Vop::Add,
                    "sub" | "wrap_sub" => Vop::Sub,
                    "mul" => Vop::Mul,
                    "div" => Vop::Div,
                    "and" => Vop::And,
                    "or" => Vop::Or,
                    "xor" => Vop::Xor,
                    "min" => Vop::Min,
                    _ => Vop::Max,
                };
                self.a.vop(o, p, x0, x1);
            }
            "select" => {
                // (mask & a) | (!mask & b)
                two(self, args[0], args[1]);
                self.vload(t1, args[2]);
                self.a.movaps_rr(t2, x0);
                self.a.vop(Vop::And, p, t2, x1);
                self.a.vop(Vop::AndNot, p, x0, t1);
                self.a.vop(Vop::Or, p, x0, t2);
            }
            "mask" => {
                self.vload(x0, args[0]);
                self.a.vmask(p, Reg::RAX, x0, t1);
                return self.store(v, Reg::RAX);
            }
            _ if lane.float() => {
                // `pred`: 0 equal, 1 less, 2 less or equal, 4 not equal; greater ones swap the operands.
                let (swap, pred) = match op {
                    "cmp_eq" => (false, 0),
                    "cmp_ne" => (false, 4),
                    "cmp_lt" => (false, 1),
                    "cmp_le" => (false, 2),
                    "cmp_gt" => (true, 1),
                    _ => (true, 2),
                };
                if swap { two(self, args[1], args[0]) } else { two(self, args[0], args[1]) }
                self.a.vcmpf(p, pred, x0, x1);
            }
            _ => {
                // Equality or `>` (signed; unsigned bytes), the operands swapped for `<`, then negated.
                let (swap, gt, not) = match op {
                    "cmp_eq" => (false, false, false),
                    "cmp_ne" => (false, false, true),
                    "cmp_gt" => (false, true, false),
                    "cmp_lt" => (true, true, false),
                    "cmp_le" => (false, true, true),
                    _ => (true, true, true),
                };
                if swap { two(self, args[1], args[0]) } else { two(self, args[0], args[1]) }
                match (gt, lane) {
                    (false, Lane::I64) => self.a.veq_q(x0, x1, t1),
                    (false, _) => self.a.vop(Vop::Eq, p, x0, x1),
                    (true, Lane::I64) => self.a.vgt_q(x0, x1, t1, t2),
                    (true, Lane::U8) => self.a.vgt_ub(x0, x1, t1),
                    (true, _) => self.a.vop(Vop::Gt, p, x0, x1),
                }
                if not {
                    self.a.vnot(x0, t1);
                }
            }
        }
        self.vstore(v, x0);
    }

    /// `v[i]` of a vector, and `v[i] = x` (a new vector), in memory: the vector's own slots, or the two
    /// slots at `lane_base`.
    fn lane(&mut self, v: Value, lane: Lane, args: &[Value]) {
        let set = args.len() == 3;
        let base = match self.loc[args[0].0 as usize] {
            Loc::Stack(i) if !set => self.vmem(i),
            _ => {
                let m = self.vmem(self.lane_base);
                self.vload(Xmm(0), args[0]);
                self.a.movdqu_store(m, Xmm(0));
                m
            }
        };
        let Mem::Base { base: b, disp, .. } = base else { unreachable!() };
        let w = lane.bits() / 8;
        let at = match self.imm[args[1].0 as usize] {
            Some(c) if (0..lane.count() as i64).contains(&c) => Mem::base(b, disp + c as i32 * w as i32),
            _ => {
                let i = self.src(args[1], Reg::RCX);
                self.a.alu_ri(Alu::Cmp, Size::B64, i, lane.count() as i32);
                self.trap_if(Cond::Ae, "index out of bounds");
                Mem::indexed(b, i, w as u8, disp)
            }
        };
        let size = match lane {
            Lane::U8 => Size::B8,
            Lane::I32 | Lane::F32 => Size::B32,
            _ => Size::B64,
        };
        if set {
            match lane {
                Lane::F32 => {
                    self.fload(Xmm(1), args[2]);
                    self.a.cvtsd2ss(Xmm(1), Xmm(1));
                    self.a.movss_store(at, Xmm(1));
                }
                Lane::F64 => {
                    self.fload(Xmm(1), args[2]);
                    self.a.movsd_store(at, Xmm(1));
                }
                _ => {
                    let x = self.src(args[2], Reg::RAX);
                    self.a.store(size, at, x);
                }
            }
            self.a.movdqu_load(Xmm(0), base);
            return self.vstore(v, Xmm(0));
        }
        match lane {
            Lane::F32 => {
                self.a.movss_load(Xmm(0), at);
                self.a.cvtss2sd(Xmm(0), Xmm(0));
                self.fstore(v, Xmm(0));
            }
            Lane::F64 => {
                self.a.movsd_load(Xmm(0), at);
                self.fstore(v, Xmm(0));
            }
            _ => {
                let r = self.dest(v);
                if lane == Lane::I32 {
                    self.a.load_signed(size, r, at);
                } else {
                    self.a.load(size, r, at);
                }
                self.store(v, r);
            }
        }
    }
}

impl FnGen<'_> {
    /// `t + xs[lo] + ... + xs[len - 1]` of a list of `Int`s (`List.sum`: from 0, starting at 0), trapping
    /// where adding one at a time overflows. Eight elements at a time with SIMD, in four accumulators:
    /// when no element is negative and the sum cannot overflow there (x86-64: every element below 2^32 and
    /// fewer than 2^29 of them; AArch64: lanes added with unsigned saturation stay below 2^63), the sums of
    /// the lanes are exact and so is every partial sum one at a time. Otherwise, and for the last elements,
    /// one at a time. rsi: the list, rdx: the index, rax: the sum, r10: `t`, rcx: `lo`, r8: the count,
    /// rdi: the address (on x86-64 first moved by one element to a multiple of 16).
    fn sum_ints(&mut self, v: Value, args: &[Value]) {
        let mut moves = vec![(Loc::Reg(Reg::RSI), self.loc[args[0].0 as usize], false)];
        if args.len() == 3 {
            moves.push((Loc::Reg(Reg::RDX), self.loc[args[1].0 as usize], false));
            moves.push((Loc::Reg(Reg::RAX), self.loc[args[2].0 as usize], false));
        }
        self.parallel_move(moves);
        if args.len() == 1 {
            self.a.mov_ri(Reg::RDX, 0);
            self.a.mov_ri(Reg::RAX, 0);
        }
        let (top, tail, slow, done) = (self.a.new_label(), self.a.new_label(), self.a.new_label(), self.a.new_label());
        self.a.mov_rr(Size::B64, Reg::R10, Reg::RAX);
        self.a.mov_rr(Size::B64, Reg::RCX, Reg::RDX);
        self.a.load(Size::B64, Reg::R8, Mem::base(Reg::RSI, 8));
        self.a.alu_rr(Alu::Sub, Size::B64, Reg::R8, Reg::RDX);
        self.a.alu_ri(Alu::Cmp, Size::B64, Reg::R8, 9);
        self.a.jcc(Cond::L, tail);
        self.a.lea(Reg::RDI, Mem::indexed(Reg::RSI, Reg::RDX, 8, 24));
        let x = |k: u8| Xmm(k);
        if self.a.arm {
            // Lanes added with unsigned saturation: a negative element (2^63 and up) or a sum past 2^63 leaves
            // a lane at 2^63 or more.
            self.a.mov_rr(Size::B64, Reg::R9, Reg::R8);
            self.a.alu_ri(Alu::And, Size::B64, Reg::R9, -8);
            for k in 0..4 {
                self.a.vop(Vop::Xor, Pk::Q, x(k), x(k));
            }
            self.a.align(16, 0x90);
            self.a.bind(top);
            self.a.vload_pair(x(6), x(7), Reg::RDI);
            self.a.vload_pair(x(8), x(9), Reg::RDI);
            for k in 0..4u8 {
                self.a.vop(Vop::AddSat, Pk::Q, x(k), x(6 + k));
            }
            self.a.alu_ri(Alu::Sub, Size::B64, Reg::R9, 8);
            self.a.jz(Reg::R9, false, top);
            self.a.vop(Vop::AddSat, Pk::Q, x(0), x(1));
            self.a.vop(Vop::AddSat, Pk::Q, x(2), x(3));
            self.a.vop(Vop::AddSat, Pk::Q, x(0), x(2));
            self.a.vlane(Reg::R11, x(0), 0);
            self.a.vlane(Reg::R9, x(0), 1);
            self.a.mov_rr(Size::B64, Reg::RDI, Reg::R11);
            self.a.alu_rr(Alu::Or, Size::B64, Reg::RDI, Reg::R9);
            self.a.shift_ri(Shift::Shr, Size::B64, Reg::RDI, 63);
            self.a.jz(Reg::RDI, false, slow);
            self.a.alu_rr(Alu::Add, Size::B64, Reg::R11, Reg::R9);
            self.a.jcc(Cond::O, slow);
        } else {
            // An address of 8 modulo 16 takes one element first: the loads then stay within cache lines.
            let aligned = self.a.new_label();
            self.a.mov_rr(Size::B64, Reg::R11, Reg::RDI);
            self.a.alu_ri(Alu::And, Size::B64, Reg::R11, 8);
            self.a.jcc(Cond::E, aligned);
            self.a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::base(Reg::RDI, 0));
            self.a.jcc(Cond::O, slow);
            self.a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 8);
            self.a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
            self.a.alu_ri(Alu::Sub, Size::B64, Reg::R8, 1);
            self.a.bind(aligned);
            self.a.mov_rr(Size::B64, Reg::R9, Reg::R8);
            self.a.alu_ri(Alu::And, Size::B64, Reg::R9, -8);
            // xmm0-3: the sums, xmm4-5: the elements or-ed together (for their bound), xmm6-9: the elements.
            for k in 0..6 {
                self.a.vop(Vop::Xor, Pk::Q, x(k), x(k));
            }
            self.a.align(16, 0x90);
            self.a.bind(top);
            for k in 0..4u8 {
                self.a.movdqu_load(x(6 + k), Mem::base(Reg::RDI, 16 * k as i32));
            }
            for k in 0..4u8 {
                self.a.vop(Vop::Add, Pk::Q, x(k), x(6 + k));
            }
            for k in 0..4u8 {
                self.a.vop(Vop::Or, Pk::Q, x(4 + k % 2), x(6 + k));
            }
            self.a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 64);
            self.a.alu_ri(Alu::Sub, Size::B64, Reg::R9, 8);
            self.a.jcc(Cond::Ne, top);
            // Every element below 2^32 and fewer than 2^29 of them: the lanes are exact.
            self.a.vop(Vop::Or, Pk::Q, x(4), x(5));
            self.a.vhigh(x(5), x(4));
            self.a.vop(Vop::Or, Pk::Q, x(4), x(5));
            self.a.movq_rx(Reg::R11, x(4));
            self.a.shift_ri(Shift::Shr, Size::B64, Reg::R11, 32);
            self.a.mov_rr(Size::B64, Reg::R9, Reg::R8);
            self.a.shift_ri(Shift::Shr, Size::B64, Reg::R9, 29);
            self.a.alu_rr(Alu::Or, Size::B64, Reg::R11, Reg::R9);
            self.a.jcc(Cond::Ne, slow);
            self.a.vop(Vop::Add, Pk::Q, x(0), x(1));
            self.a.vop(Vop::Add, Pk::Q, x(2), x(3));
            self.a.vop(Vop::Add, Pk::Q, x(0), x(2));
            self.a.vhigh(x(1), x(0));
            self.a.vop(Vop::Add, Pk::Q, x(0), x(1));
            self.a.movq_rx(Reg::R11, x(0));
        }
        self.a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::R11);
        self.a.jcc(Cond::O, slow);
        self.a.mov_rr(Size::B64, Reg::R9, Reg::R8);
        self.a.alu_ri(Alu::And, Size::B64, Reg::R9, -8);
        self.a.alu_rr(Alu::Add, Size::B64, Reg::RDX, Reg::R9);
        self.a.jmp(tail);
        // From the start, one at a time.
        self.a.bind(slow);
        self.a.mov_rr(Size::B64, Reg::RAX, Reg::R10);
        self.a.mov_rr(Size::B64, Reg::RDX, Reg::RCX);
        self.a.bind(tail);
        self.a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(Reg::RSI, 8));
        self.a.jcc(Cond::Ge, done);
        self.a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::indexed(Reg::RSI, Reg::RDX, 8, 24));
        self.trap_if(Cond::O, "integer overflow");
        self.a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
        self.a.jmp(tail);
        self.a.bind(done);
        self.store(v, Reg::RAX);
    }
}

fn magic(d: u64) -> (i64, u32) {
    let two63: u64 = 1 << 63;
    let anc = two63 - 1 - two63 % d;
    let mut p = 63;
    let mut q1 = two63 / anc;
    let mut r1 = two63 - q1 * anc;
    let mut q2 = two63 / d;
    let mut r2 = two63 - q2 * d;
    loop {
        p += 1;
        q1 *= 2;
        r1 *= 2;
        if r1 >= anc {
            q1 += 1;
            r1 -= anc;
        }
        q2 *= 2;
        r2 *= 2;
        if r2 >= d {
            q2 += 1;
            r2 -= d;
        }
        let delta = d - r2;
        if !(q1 < delta || q1 == delta && r1 == 0) {
            break;
        }
    }
    (q2.wrapping_add(1) as i64, p - 64)
}

/// The condition under which comparison `op` holds after `cmp x, y`.
fn cond_of(op: BinOp, signed: bool) -> Cond {
    match (op, signed) {
        (BinOp::Eq, _) => Cond::E,
        (BinOp::Ne, _) => Cond::Ne,
        (BinOp::Lt, true) => Cond::L,
        (BinOp::Le, true) => Cond::Le,
        (BinOp::Gt, true) => Cond::G,
        (BinOp::Ge, true) => Cond::Ge,
        (BinOp::Lt, false) => Cond::B,
        (BinOp::Le, false) => Cond::Be,
        (BinOp::Gt, false) => Cond::A,
        _ => Cond::Ae,
    }
}

/// The leaf exit of `f`, if it has one (see `LeafExit`).
fn leaf_exit(f: &Func, cx: &TyCtx, imm: &[Option<i64>], elided: &[bool], rets: &HashMap<BlockId, usize>) -> Option<LeafExit> {
    let entry = f.block(f.entry());
    if f.blocks.iter().any(|b| b.term.as_ref().is_some_and(|t| t.successors().contains(&f.entry()))) {
        return None;
    }
    let tys: Vec<TyId> = entry.params.iter().map(|p| f.ty(*p)).collect();
    let places = plan(cx, &tys);
    let int = |v: Value| matches!(class_of(cx, f.ty(v)), Some(Class::Int(_)));
    // An integer argument in a register, or a constant.
    let plain = |v: Value| int(v) && (imm[v.0 as usize].is_some() || entry.params.iter().position(|p| *p == v).is_some_and(|k| matches!(places[k], Some(Loc::Reg(_)))));
    if !entry.insts.iter().all(|v| elided[v.0 as usize]) {
        return None;
    }
    let Some(Term::Branch(c, t, ta, e, ea)) = &entry.term else { return None };
    if !elided[c.0 as usize] {
        return None;
    }
    let ValueDef::Inst(Inst::Bin(op, x, y)) = f.values[c.0 as usize].def.clone() else { return None };
    let Some(Class::Int(it)) = class_of(cx, f.ty(x)) else { return None };
    if !is_compare(op) || !plain(x) || !plain(y) || (imm[x.0 as usize].is_some() && imm[y.0 as usize].is_some()) {
        return None;
    }
    // The value a side returns without code of its own.
    let returned = |b: BlockId, args: &[Value]| -> Option<Value> {
        if let Some(&k) = rets.get(&b) {
            return args.get(k).copied();
        }
        let blk = f.block(b);
        if !blk.insts.is_empty() {
            return None;
        }
        let param = |v: Value| blk.params.iter().position(|p| *p == v).map_or(Some(v), |k| args.get(k).copied());
        match blk.term.as_ref()? {
            Term::Return(v) => param(*v),
            Term::Jump(j, jargs) => {
                let k = *rets.get(j)?;
                param(*jargs.get(k)?)
            }
            _ => None,
        }
    };
    for (side, args, on_true) in [(*t, ta, true), (*e, ea, false)] {
        if let Some(r) = returned(side, args)
            && plain(r)
        {
            let preds: usize = f.blocks.iter().filter_map(|b| b.term.as_ref()).map(|t| t.successors().iter().filter(|s| **s == side).count()).sum();
            let skip = (preds == 1).then_some(side);
            return Some(LeafExit { op, x, y, signed: it.signed(), on_true, ret: r, skip });
        }
    }
    None
}

fn invert(c: Cond) -> Cond {
    use Cond::*;
    match c {
        O => No,
        No => O,
        B => Ae,
        Ae => B,
        E => Ne,
        Ne => E,
        Be => A,
        A => Be,
        S => Ns,
        Ns => S,
        P => Np,
        Np => P,
        L => Ge,
        Ge => L,
        Le => G,
        G => Le,
    }
}

#[cfg(all(test, target_arch = "x86_64", any(windows, target_os = "linux")))]
mod tests {
    use super::*;
    use crate::interp::{Interp, Val};
    use crate::source::SourceFile;

    struct Built {
        prog: Program,
        cx: TyCtx,
        base: *const u8,
        offsets: HashMap<String, usize>,
    }

    fn build(src: &str) -> Built {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        // The caches of `memo` need the data area of an executable.
        let opts = crate::lower::Options { opt: crate::opt::ALL & !crate::opt::MEMO, ..Default::default() };
        let (prog, mut cx) = crate::driver::build(&file, &mut diags, opts).unwrap_or_else(|| panic!("{}", crate::diag::render_human(&diags, &file)));
        let native = compile(&prog, &mut cx, Target::Jit, Default::default()).unwrap_or_else(|e| panic!("{}", e.join("\n")));
        let base = crate::jit::alloc(&native.asm.code);
        let mut offsets = HashMap::new();
        for (id, l) in &native.funcs {
            offsets.insert(prog.func(*id).name.clone(), native.asm.label_pos(*l).unwrap());
        }
        Built { prog, cx, base, offsets }
    }

    impl Built {
        fn addr(&self, name: &str) -> *const u8 {
            unsafe { self.base.add(self.offsets[name]) }
        }

        fn interp(&self, name: &str, args: Vec<Val>) -> Val {
            let id = self.prog.funcs.iter().position(|f| f.name == name).unwrap();
            let mut it = Interp::new(&self.prog, &self.cx);
            it.call(FuncId(id as u32), args).unwrap()
        }

        fn int2(&self, name: &str, a: i64, b: i64) -> i64 {
            let f: extern "sysv64" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(self.addr(name)) };
            let native = f(a, b);
            let Val::Int(want) = self.interp(name, vec![Val::Int(a as i128), Val::Int(b as i128)]) else { panic!() };
            assert_eq!(native as i128, want, "{name}({a}, {b}): native vs interpreter");
            native
        }
    }

    /// The multiply-and-shift sequence of `divide_const`, in Rust.
    fn divide_by_magic(n: i64, d: i64) -> (i64, i64) {
        let (m, s) = magic(d as u64);
        let mut q = ((m as i128 * n as i128) >> 64) as i64;
        if m < 0 {
            q = q.wrapping_add(n);
        }
        q >>= s;
        q += ((q as u64) >> 63) as i64;
        (q, n.wrapping_sub(q.wrapping_mul(d)))
    }

    #[test]
    fn division_by_constants_matches_idiv() {
        let mut ds: Vec<i64> = (2..3000).collect();
        for k in 2..31 {
            ds.extend([(1i64 << k) - 1, 1 << k, (1 << k) + 1]);
        }
        ds.extend([1_000_000_007, 2_147_483_647, 2_147_483_646, 999_999_999, 65_537]);
        let mut x: u64 = 0x9E37_79B9_7F4A_7C15;
        let mut ns = vec![0i64, 1, -1, 2, -2, 6, -6, 7, -7, i64::MAX, i64::MIN, i64::MAX - 1, i64::MIN + 1, 1 << 62, -(1 << 62), 4_294_967_295, -4_294_967_296];
        for _ in 0..2000 {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            ns.push(x as i64);
            ns.push((x >> 20) as i64 - (1 << 40));
            ns.push((x % 100_000) as i64 - 50_000);
        }
        for &d in &ds {
            for &n in &ns {
                assert_eq!(divide_by_magic(n, d), (n / d, n % d), "{n} / {d}");
            }
        }
    }

    #[test]
    fn recursion_and_loops() {
        let b = build("fn fib(n: Int, _u: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1, 0) + fib(n - 2, 0) }\n}\nfn sum(n: Int, step: Int) -> Int {\n    var s = 0\n    var i = 0\n    while i < n {\n        s += i * step\n        i += 1\n    }\n    s\n}\nfn gcd(a: Int, b: Int) -> Int {\n    if b == 0 { a } else { gcd(b, a % b) }\n}\nfn collatz(n: Int, _u: Int) -> Int {\n    var x = n\n    var steps = 0\n    while x != 1 {\n        x = if x % 2 == 0 { x / 2 } else { 3 * x + 1 }\n        steps += 1\n    }\n    steps\n}\n");
        assert_eq!(b.int2("fib", 20, 0), 6765);
        for (n, s) in [(0, 1), (10, 3), (1000, -7)] {
            b.int2("sum", n, s);
        }
        assert_eq!(b.int2("gcd", 1071, 462), 21);
        assert_eq!(b.int2("collatz", 27, 0), 111);
    }

    #[test]
    fn control_flow_and_comparisons() {
        let b = build("fn classify(n: Int, m: Int) -> Int {\n    match n {\n        0 => 100\n        1..=9 => 200 + m\n        x if x < 0 => -x\n        _ => n * m\n    }\n}\nfn logic(a: Int, b: Int) -> Int {\n    let p = a > 0 and b > 0\n    let q = a == b or not p\n    if p and q { 1 } else if p { 2 } else if q { 3 } else { 4 }\n}\nfn loop_break(n: Int, _u: Int) -> Int {\n    var i = 0\n    loop {\n        i += 1\n        if i * i >= n {\n            break i\n        }\n    }\n}\nfn ranges(n: Int, _u: Int) -> Int {\n    var s = 0\n    for i in 0..=n {\n        if i % 3 == 0 {\n            continue\n        }\n        s += i\n    }\n    s\n}\n");
        for n in [-5, 0, 1, 7, 9, 10, 42] {
            b.int2("classify", n, 3);
            b.int2("loop_break", n.abs() + 1, 0);
            b.int2("ranges", n.abs(), 0);
        }
        for (x, y) in [(1, 1), (1, 2), (-1, -1), (0, 5), (-3, 4)] {
            b.int2("logic", x, y);
        }
    }

    #[test]
    fn widths_shifts_and_bits() {
        let b = build("fn narrow(a: Int, b: Int) -> Int {\n    let x: U8 = 200\n    let y: I16 = -300\n    let z: U32 = 4000000000\n    if a > b { 1 } else { 0 }\n}\nfn bits(a: Int, b: Int) -> Int {\n    ((a & b) | (a ^ 255)) + (a << 3) + (b >> 1) + ~a\n}\nfn divs(a: Int, b: Int) -> Int {\n    a / b * 1000 + a % b\n}\n");
        b.int2("narrow", 3, 1);
        for (x, y) in [(5, 3), (-9, 4), (1 << 20, 77), (0, 1)] {
            b.int2("bits", x, y);
        }
        for (x, y) in [(7, 2), (-7, 2), (7, -2), (-7, -2), (1000000007, 13)] {
            b.int2("divs", x, y);
        }
    }

    #[test]
    fn register_pressure_spills() {
        // More simultaneously live values than registers, across calls.
        let b = build("fn id(x: Int, _u: Int) -> Int {\n    x\n}\nfn many(a: Int, b: Int) -> Int {\n    let c1 = a + 1\n    let c2 = a + 2\n    let c3 = a + 3\n    let c4 = a + 4\n    let c5 = a + 5\n    let c6 = a + 6\n    let c7 = a + 7\n    let c8 = a + 8\n    let c9 = a + 9\n    let c10 = a + 10\n    let c11 = b + 11\n    let c12 = b + 12\n    let c13 = id(b, 0)\n    let c14 = id(a, 0) * 2\n    c1 + c2 * 2 + c3 * 3 + c4 * 4 + c5 * 5 + c6 * 6 + c7 * 7 + c8 * 8 + c9 * 9 + c10 * 10 + c11 * 11 + c12 * 12 + c13 * 13 + c14 * 14\n}\nfn six(a: Int, b: Int, c: Int, d: Int, e: Int, f: Int) -> Int {\n    a - b + c * d - e * f\n}\nfn calls(a: Int, b: Int) -> Int {\n    six(b, a, b, a, b, a) + six(a, b, 1, 2, 3, 4)\n}\n");
        for (x, y) in [(1, 2), (-50, 17), (1000, -1000)] {
            b.int2("many", x, y);
            b.int2("calls", x, y);
        }
    }

    #[test]
    fn floats() {
        let b = build("fn poly(x: Float, y: Float) -> Float {\n    let a = x * x - 2.0 * x * y + y / 4.0\n    if a > 10.0 { a - 10.0 } else { -a }\n}\nfn cmp(x: Float, y: Float) -> Float {\n    var s = 0.0\n    if x < y { s += 1.0 }\n    if x <= y { s += 2.0 }\n    if x > y { s += 4.0 }\n    if x >= y { s += 8.0 }\n    if x == y { s += 16.0 }\n    if x != y { s += 32.0 }\n    s\n}\n");
        let poly: extern "sysv64" fn(f64, f64) -> f64 = unsafe { std::mem::transmute(b.addr("poly")) };
        let cmp: extern "sysv64" fn(f64, f64) -> f64 = unsafe { std::mem::transmute(b.addr("cmp")) };
        for (x, y) in [(1.5, 2.0), (10.0, -3.25), (0.0, 0.0), (f64::NAN, 1.0)] {
            for (name, f) in [("poly", poly), ("cmp", cmp)] {
                let native = f(x, y);
                let Val::Float(want) = b.interp(name, vec![Val::Float(x), Val::Float(y)]) else { panic!() };
                assert!(native == want || native.is_nan() && want.is_nan(), "{name}({x}, {y}): {native} vs {want}");
            }
        }
    }

    #[test]
    fn unsupported_functions_are_reported() {
        let file = SourceFile::new("t.sq", "fn s() -> List[Int] {\n    [1]\n}\n");
        let mut d = vec![];
        let (prog, mut cx) = crate::driver::build(&file, &mut d, crate::lower::Options::default()).unwrap();
        let e = compile(&prog, &mut cx, Target::Jit, Default::default()).err().unwrap();
        assert!(e[0].contains("not supported natively"), "{e:?}");
    }
}

// ------------------------------------------------------------ heap values

/// How an instruction interacts with calls, for register allocation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// No call.
    Pure,
    /// Reads its operands, then calls.
    CallArgs,
    /// Calls (e.g. to allocate), then reads its operands.
    CallInside,
}

fn inst_kind(i: &Inst, f: &Func, cx: &TyCtx) -> Kind {
    match i {
        Inst::Call(..) | Inst::CallIndirect(..) | Inst::CallExtern(..) | Inst::Drop(_) | Inst::Asm(..) => Kind::CallArgs,
        Inst::Struct(..) | Inst::Tuple(_) | Inst::Closure(..) | Inst::SetField(..) | Inst::PutField(..) => Kind::CallInside,
        Inst::Variant(_, _, xs) if !xs.is_empty() => Kind::CallInside,
        Inst::Reuse(..) => Kind::CallInside,
        Inst::Builtin(n, args) => match n.as_str() {
            n if vector_op(n).is_some() || n == "Int.trailing_zeros" => Kind::Pure,
            // The SIMD sum of a list of integers uses every caller-saved register.
            "List.sum_from" => Kind::CallArgs,
            "List.sum" if !matches!(cx.get(f.ty(*args.first().unwrap())), Ty::Builtin(_, a) if matches!(cx.get(a[0]), Ty::Float(_))) => Kind::CallArgs,
            "index_set" if is_vector(cx, f, args[0]) => Kind::Pure,
            "list" | "List.with_capacity" | "List.zeros" => Kind::CallInside,
            n if n.ends_with(".to") || is_wrap(n) => Kind::Pure,
            n if n.starts_with("memo.") || n.starts_with("pair.") => Kind::Pure,
            "Str.byte_len" | "Str.byte_at" | "Char.code" | "Char.from_code_unchecked" | "List.sum" | "Float.bits" | "F32.bits" | "Float.from_bits" | "Bytes.len" | "Bytes.byte_at" => Kind::Pure,
            // Reading a C struct allocates the Siqod value.
            "Ptr.read" if matches!(cx.get(f.ty(args[0])), Ty::Builtin(_, a) if cx.c_layout(a[0]).is_some()) => Kind::CallInside,
            "len" | "List.len" | "List.is_empty" | "Str.len" | "index" | "index_unchecked" | "math.sqrt" | "Ptr.null" | "Ptr.from_addr" | "Ptr.addr" | "Ptr.is_null" | "Ptr.read" | "Ptr.write" | "Ptr.offset" => {
                Kind::Pure
            }
            "show" if args.first().is_some_and(|a| matches!(cx.get(f.ty(*a)), Ty::Bool)) => Kind::Pure,
            _ => Kind::CallArgs,
        },
        _ => Kind::Pure,
    }
}

/// Trailing runtime-call arguments that are not SIR values.
#[derive(Clone, Copy)]
enum RtArg {
    Imm(i64),
    /// A function address, or null.
    Fn(Option<Label>),
}

/// Size of the values a raw-memory operation reads or writes, if supported.
fn pointee(cx: &TyCtx, f: &Func, args: &[Value], name: &str) -> Option<u32> {
    let elem = |t: TyId| match cx.get(t) {
        Ty::Builtin(crate::types::Builtin::Ptr, a) => Some(a[0]),
        _ => None,
    };
    let t = match name {
        "Ptr.write" => f.ty(*args.get(1)?),
        _ => elem(f.ty(*args.first()?))?,
    };
    cx.mem_size(t)
}

/// Relocation symbol of the first foreign function: Windows imports the
/// runtime's own kernel32 functions first.
pub fn import_base(target: Target) -> u32 {
    match target {
        Target::Windows => crate::runtime::WINDOWS_IMPORTS.len() as u32,
        Target::MacOS => crate::runtime::MACOS_IMPORTS.len() as u32,
        _ => 0,
    }
}

fn is_list(cx: &TyCtx, t: TyId) -> bool {
    matches!(cx.get(t), Ty::Builtin(crate::types::Builtin::List, _))
}

/// `wrap_add`, `wrap_sub` or `wrap_mul` of an integer type.
fn is_wrap(n: &str) -> bool {
    n.ends_with(".wrap_add") || n.ends_with(".wrap_sub") || n.ends_with(".wrap_mul")
}

/// Library operations the native backend implements.
fn builtin_supported(name: &str, args: &[Value], f: &Func, cx: &TyCtx, ret: TyId) -> bool {
    let ty = |i: usize| args.get(i).map(|a| f.ty(*a));
    if vector_op(name).is_some() {
        return true;
    }
    match name {
        "Int.trailing_zeros" => true,
        "index" | "index_set" if ty(0).is_some_and(|t| cx.vector(t).is_some()) => true,
        "io.print" | "io.eprint" | "list" | "concat" | "List.with_capacity" | "List.zeros" | "Ptr.null" | "Ptr.from_addr" | "Ptr.addr" | "Ptr.is_null" => true,
        "len" | "List.len" | "List.is_empty" | "List.push" | "List.insert" | "List.remove" | "List.set" => ty(0).is_some_and(|t| is_list(cx, t)),
        "Str.len" => ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Str)),
        "index" | "index_unchecked" => ty(0).is_some_and(|t| is_list(cx, t)) && ty(1).is_some_and(|t| matches!(cx.get(t), Ty::Int(_))),
        "show" => ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Int(_) | Ty::Bool | Ty::Char)),
        "Ptr.alloc" => matches!(cx.get(ret), Ty::Builtin(crate::types::Builtin::Ptr, a) if cx.mem_size(a[0]).is_some()),
        "Ptr.offset" | "Ptr.read" | "Ptr.write" => pointee(cx, f, args, name).is_some(),
        "Float.bits" | "F32.bits" | "Float.from_bits" => true,
        n if is_wrap(n) => true,
        n if n.starts_with("memo.table.") => true,
        "memo.load" | "memo.store" => true,
        "List.sum" => ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Builtin(crate::types::Builtin::List, a) if matches!(cx.get(a[0]), Ty::Int(IntTy::I64) | Ty::Float(crate::types::FloatTy::F64)))),
        "List.sum_from" => ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Builtin(crate::types::Builtin::List, a) if matches!(cx.get(a[0]), Ty::Int(IntTy::I64)))),
        "Ptr.free" | "Str.to_c" | "Str.from_c" | "Str.byte_len" | "Str.byte_at" | "Str.byte_slice" | "Str.join_all" | "Char.code" | "Char.from_code_unchecked" => true,
        "Bytes.len" | "Bytes.byte_at" | "Bytes.slice" | "Bytes.join_all" | "Bytes.of" | "Bytes.text_unchecked" | "Str.to_bytes" => true,
        "slice" => ty(0).is_some_and(|t| is_list(cx, t) || matches!(cx.get(t), Ty::Str)),
        n if n.ends_with(".to") => {
            let numeric = |t: TyId| matches!(cx.get(t), Ty::Int(_) | Ty::Float(_));
            ty(0).is_some_and(numeric) && numeric(ret)
        }
        "math.sqrt" | "fs.sys_read" | "fs.sys_write" | "fs.exists" | "fs.sys_remove" | "fs.sys_create_dir" | "fs.sys_list_dir" | "env.args" | "env.sys_get" => true,
        "time.sys_monotonic" | "time.sys_wall" | "time.sys_sleep" | "task.sys_now" | "task.sys_pause" => true,
        "net.sys_connect" | "net.sys_connected" | "net.sys_listen" | "net.sys_accept" | "net.sys_read" | "net.sys_write" | "net.sys_read_bytes" | "net.sys_write_bytes" | "net.sys_close" | "net.sys_shutdown" | "net.sys_wait" | "net.sys_port" | "net.sys_resolve" | "net.sys_dns" | "net.sys_udp" | "net.sys_file" | "net.sys_random" | "net.sys_roots" | "net.sys_wall" => true,
        "task.sys_global" | "task.sys_set_global" | "task.sys_box" | "task.sys_unbox" | "task.sys_try_step" | "task.sys_rethrow" | "task.sys_poll" => true,
        "task.sys_fail" => ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Str)),
        "panic" => ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Str)),
        // Lists of scalars or strings.
        "eq" if ty(0).is_some_and(|t| matches!(cx.get(t), Ty::Builtin(crate::types::Builtin::List, a) if cx.scalar_size(a[0]).is_some() || matches!(cx.get(a[0]), Ty::Str))) => true,
        // Bytes are laid out like text.
        "eq" | "cmp" => {
            let both = |want: &Ty| ty(0).is_some_and(|t| cx.get(t) == want) && ty(1).is_some_and(|t| cx.get(t) == want);
            both(&Ty::Str) || (name == "eq" && both(&Ty::Bytes))
        }
        _ => false,
    }
}

/// Field types of a struct or tuple, with generic parameters substituted.
fn field_types(cx: &mut TyCtx, t: TyId) -> Vec<TyId> {
    match cx.get(t).clone() {
        Ty::Tuple(ts) => ts,
        Ty::Adt(id, args) => {
            let def = cx.adt(id).clone();
            let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
            match &def.kind {
                crate::types::AdtKind::Struct(fs) => fs.iter().map(|f| cx.subst(f.ty, &map)).collect(),
                crate::types::AdtKind::Enum(_) => vec![],
            }
        }
        _ => vec![],
    }
}

/// The most fields a variant of `adt` has, when it is the frame of a function that waits (`coro`).
fn frame_fields(cx: &TyCtx, adt: AdtId) -> Option<usize> {
    let def = cx.adt(adt);
    match &def.kind {
        crate::types::AdtKind::Enum(vs) if def.name.ends_with("$frame") => vs.iter().map(|v| v.fields.len()).max(),
        _ => None,
    }
}

/// Field types of every variant of an enum, with generic parameters substituted.
fn variant_types(cx: &mut TyCtx, t: TyId) -> Vec<Vec<TyId>> {
    let Ty::Adt(id, args) = cx.get(t).clone() else { return vec![] };
    let def = cx.adt(id).clone();
    let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
    match &def.kind {
        crate::types::AdtKind::Enum(vs) => vs.iter().map(|v| v.fields.iter().map(|f| cx.subst(f.ty, &map)).collect()).collect(),
        crate::types::AdtKind::Struct(_) => vec![],
    }
}

/// Field types of the structs and tuples used by the compiled functions.
pub struct Layouts {
    fields: HashMap<TyId, Vec<TyId>>,
}

impl Layouts {
    fn build(prog: &Program, needed: &[usize], cx: &mut TyCtx) -> Layouts {
        let mut fields = HashMap::new();
        for &i in needed {
            for v in &prog.funcs[i].values {
                if !fields.contains_key(&v.ty) && matches!(cx.get(v.ty), Ty::Tuple(_) | Ty::Adt(..)) {
                    let fs = field_types(cx, v.ty);
                    fields.insert(v.ty, fs);
                }
            }
        }
        Layouts { fields }
    }
}

/// Where each argument of a direct call goes: a register, or `None` for the stack
/// (integers after the sixth, floats after the eighth, in order, at `[rsp + 8k]` at the call).
fn plan(cx: &TyCtx, tys: &[TyId]) -> Vec<Option<Loc>> {
    let (mut ni, mut nf) = (0, 0);
    let mut out = vec![];
    for t in tys {
        if matches!(class_of(cx, *t), Some(Class::Float | Class::Vec(_))) {
            out.push(if nf < 8 { Some(Loc::Xmm(Xmm(nf))) } else { None });
            nf += 1;
        } else {
            out.push(if ni < 6 { Some(Loc::Reg(INT_ARGS[ni as usize])) } else { None });
            ni += 1;
        }
    }
    out
}

/// Argument locations for a parameter list (None if it needs the stack).
fn classify(cx: &TyCtx, tys: &[TyId]) -> Option<Vec<Loc>> {
    let (mut ni, mut nf) = (0, 0);
    let mut out = vec![];
    for t in tys {
        if class_of(cx, *t) == Some(Class::Float) {
            if nf == 8 {
                return None;
            }
            out.push(Loc::Xmm(Xmm(nf)));
            nf += 1;
        } else {
            if ni == 6 {
                return None;
            }
            out.push(Loc::Reg(INT_ARGS[ni as usize]));
            ni += 1;
        }
    }
    Some(out)
}

/// Generated code shared between functions: drop functions, closure
/// trampolines and static payload-less variants.
pub struct HeapCtx {
    pub helpers: crate::runtime::Helpers,
    pub sys: crate::sys::Sys,
    /// Whether the scheduler's word is used; the data area grows by it only then.
    pub uses_tasks: bool,
    /// Whether any `sys` routine is called; they are emitted only then.
    pub uses_sys: bool,
    pub net: crate::net::Net,
    /// Whether any `net` routine is called (they need the `sys` ones).
    pub uses_net: bool,
    /// Whether the scheduler polls sockets (`task.sys_poll`): without the network, a stand-in.
    pub uses_poll: bool,
    /// Memo tables (`opt`): name and offset in the memo area; the bytes handed out so far.
    memo: Vec<(String, u32)>,
    pub memo_bytes: u32,
    /// Foreign function -> library, from the program.
    libs: HashMap<String, String>,
    target: Target,
    /// Foreign functions called so far, as (library, name).
    imports: Vec<(String, String)>,
    drops: HashMap<TyId, Label>,
    pending_drops: Vec<TyId>,
    /// Closure function -> (trampoline, capture drop, number of captures).
    thunks: HashMap<FuncId, (Label, Label, u32)>,
    pending_thunks: Vec<FuncId>,
    unit_variants: HashMap<u32, Label>,
}

impl HeapCtx {
    fn new(a: &mut Asm) -> HeapCtx {
        HeapCtx {
            helpers: crate::runtime::Helpers::new(a),
            sys: crate::sys::Sys::new(a),
            uses_tasks: false,
            uses_sys: false,
            net: crate::net::Net::new(a),
            uses_net: false,
            uses_poll: false,
            memo: vec![],
            memo_bytes: 0,
            drops: HashMap::new(),
            pending_drops: vec![],
            thunks: HashMap::new(),
            pending_thunks: vec![],
            unit_variants: HashMap::new(),
            libs: HashMap::new(),
            target: Target::Jit,
            imports: vec![],
        }
    }

    /// Offset in the data area of the memo table `name` of `bytes` bytes (the tables follow the runtime's data and the task area).
    fn memo_table(&mut self, name: &str, bytes: u32) -> u32 {
        if let Some((_, off)) = self.memo.iter().find(|(n, _)| n == name) {
            return *off;
        }
        let off = memo_base() + self.memo_bytes;
        self.memo.push((name.to_string(), off));
        self.memo_bytes += bytes.div_ceil(64) * 64;
        off
    }

    fn drop_label(&mut self, a: &mut Asm, t: TyId) -> Label {
        if let Some(l) = self.drops.get(&t) {
            return *l;
        }
        let l = a.new_label();
        self.drops.insert(t, l);
        self.pending_drops.push(t);
        l
    }

    fn thunk(&mut self, a: &mut Asm, f: FuncId, captures: u32) -> (Label, Label) {
        if let Some((t, d, _)) = self.thunks.get(&f) {
            return (*t, *d);
        }
        let (t, d) = (a.new_label(), a.new_label());
        self.thunks.insert(f, (t, d, captures));
        self.pending_thunks.push(f);
        (t, d)
    }

    fn unit_variant(&mut self, a: &mut Asm, tag: u32) -> Label {
        *self.unit_variants.entry(tag).or_insert_with(|| a.new_label())
    }

    /// Emit everything requested while compiling the functions (and what that requires).
    fn emit(&mut self, a: &mut Asm, prog: &Program, cx: &mut TyCtx, rt: Runtime, funcs: &HashMap<FuncId, Label>, _strings: &mut Strings) -> Result<(), String> {
        loop {
            if let Some(t) = self.pending_drops.pop() {
                self.emit_drop(a, cx, rt, t);
            } else if let Some(f) = self.pending_thunks.pop() {
                self.emit_thunk(a, prog, cx, rt, funcs, f)?;
            } else {
                break;
            }
        }
        let mut statics: Vec<(u32, Label)> = self.unit_variants.iter().map(|(t, l)| (*t, *l)).collect();
        statics.sort_by_key(|(t, _)| *t);
        for (tag, l) in statics {
            a.align(8, 0);
            a.bind(l);
            a.data(&(-1i64).to_le_bytes());
            a.data(&(tag as i64).to_le_bytes());
        }
        Ok(())
    }

    /// `drop_T(rdi)`: release one reference; at zero, release the children and free.
    fn emit_drop(&mut self, a: &mut Asm, cx: &mut TyCtx, rt: Runtime, t: TyId) {
        let label = self.drops[&t];
        a.align(16, 0xCC);
        a.bind(label);
        let ret = a.new_label();
        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RDI, 0));
        a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
        a.jcc(Cond::S, ret);
        a.alu_ri(Alu::Sub, Size::B64, Reg::RAX, 1);
        a.store(Size::B64, Mem::base(Reg::RDI, 0), Reg::RAX);
        a.jcc(Cond::Ne, ret);
        if let Ty::Fn { .. } = cx.get(t) {
            // A closure knows how to release its own captures (and frees itself).
            a.load(Size::B64, Reg::R11, Mem::base(Reg::RDI, 16));
            a.jmp_r(Reg::R11);
        } else {
            a.push(Reg::RBX);
            a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
            let release = |me: &mut Self, a: &mut Asm, cx: &TyCtx, off: i32, ft: TyId| {
                if crate::rc::is_heap(cx, ft) {
                    let l = me.drop_label(a, ft);
                    a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, off));
                    a.call(l);
                }
            };
            match cx.get(t).clone() {
                Ty::Builtin(crate::types::Builtin::List, args) => {
                    let et = args[0];
                    if crate::rc::is_heap(cx, et) {
                        let l = self.drop_label(a, et);
                        a.push(Reg::R12);
                        a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8);
                        a.mov_ri(Reg::R12, 0);
                        let (top, done) = (a.new_label(), a.new_label());
                        a.bind(top);
                        a.alu_rm(Alu::Cmp, Size::B64, Reg::R12, Mem::base(Reg::RBX, 8));
                        a.jcc(Cond::Ae, done);
                        a.load(Size::B64, Reg::RDI, Mem::indexed(Reg::RBX, Reg::R12, 8, 24));
                        a.call(l);
                        a.alu_ri(Alu::Add, Size::B64, Reg::R12, 1);
                        a.jmp(top);
                        a.bind(done);
                        a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 8);
                        a.pop(Reg::R12);
                    }
                }
                Ty::Adt(id, _) if matches!(cx.adt(id).kind, crate::types::AdtKind::Enum(_)) => {
                    let variants = variant_types(cx, t);
                    let freed = a.new_label();
                    for (vi, fields) in variants.iter().enumerate() {
                        if !fields.iter().any(|f| crate::rc::is_heap(cx, *f)) {
                            continue;
                        }
                        let next = a.new_label();
                        a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, 8));
                        a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, vi as i32);
                        a.jcc(Cond::Ne, next);
                        for (k, ft) in fields.iter().enumerate() {
                            release(self, a, cx, 16 + 8 * k as i32, *ft);
                        }
                        a.jmp(freed);
                        a.bind(next);
                    }
                    a.bind(freed);
                }
                Ty::Tuple(_) | Ty::Adt(..) => {
                    for (k, ft) in field_types(cx, t).into_iter().enumerate() {
                        release(self, a, cx, 8 + 8 * k as i32, ft);
                    }
                }
                _ => {} // strings: no children
            }
            a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
            a.call(rt.free);
            a.pop(Reg::RBX);
        }
        a.bind(ret);
        a.ret();
    }

    /// Trampoline (closure object in rdi, then the arguments) and capture drop for a closure function.
    fn emit_thunk(&mut self, a: &mut Asm, prog: &Program, cx: &TyCtx, rt: Runtime, funcs: &HashMap<FuncId, Label>, fid: FuncId) -> Result<(), String> {
        let (tramp, capdrop, n) = self.thunks[&fid];
        let f = prog.func(fid);
        let n = n as usize;
        let targets = classify(cx, &f.params).ok_or_else(|| format!("{}: too many parameters for a closure", f.name))?;
        let mut incoming_tys = vec![cx.common.int];
        incoming_tys.extend(f.params[n..].iter().copied());
        let incoming = classify(cx, &incoming_tys).ok_or_else(|| format!("{}: too many parameters for a closure", f.name))?;
        a.align(16, 0xCC);
        a.bind(tramp);
        a.mov_rr(Size::B64, Reg::R10, Reg::RDI);
        let moves: Vec<(Loc, Loc, bool)> = (n..f.params.len())
            .map(|k| (targets[k], incoming[k - n + 1], class_of(cx, f.params[k]) == Some(Class::Float)))
            .collect();
        move_regs(a, moves);
        for (k, target) in targets.iter().enumerate().take(n) {
            let m = Mem::base(Reg::R10, 24 + 8 * k as i32);
            match *target {
                Loc::Reg(r) => a.load(Size::B64, r, m),
                Loc::Xmm(x) => a.movsd_load(x, m),
                Loc::Stack(_) => unreachable!(),
            }
        }
        a.jmp_fn(funcs[&fid]);
        // Capture drop: entered with the closure's count already at zero.
        a.align(16, 0xCC);
        a.bind(capdrop);
        a.push(Reg::RBX);
        a.mov_rr(Size::B64, Reg::RBX, Reg::RDI);
        for (k, ct) in f.params.iter().enumerate().take(n) {
            if crate::rc::is_heap(cx, *ct) {
                let l = self.drop_label(a, *ct);
                a.load(Size::B64, Reg::RDI, Mem::base(Reg::RBX, 24 + 8 * k as i32));
                a.call(l);
            }
        }
        a.mov_rr(Size::B64, Reg::RDI, Reg::RBX);
        a.call(rt.free);
        a.pop(Reg::RBX);
        a.ret();
        Ok(())
    }
}

/// Parallel move between registers only (trampolines), using r11/xmm15 for cycles.
fn move_regs(a: &mut Asm, moves: Vec<(Loc, Loc, bool)>) {
    let mut pending: Vec<(Loc, Loc, bool)> = moves.into_iter().filter(|(d, s, _)| d != s).collect();
    let mov = |a: &mut Asm, d: Loc, s: Loc| match (d, s) {
        (Loc::Reg(d), Loc::Reg(s)) => a.mov_rr(Size::B64, d, s),
        (Loc::Xmm(d), Loc::Xmm(s)) => a.movsd_rr(d, s),
        (Loc::Reg(d), Loc::Xmm(s)) => a.movq_rx(d, s),
        (Loc::Xmm(d), Loc::Reg(s)) => a.movq_xr(d, s),
        _ => unreachable!("trampolines move registers only"),
    };
    while !pending.is_empty() {
        match pending.iter().position(|(d, _, _)| !pending.iter().any(|(_, s, _)| s == d)) {
            Some(i) => {
                let (d, s, _) = pending.remove(i);
                mov(a, d, s);
            }
            None => {
                let (d, _, fl) = pending[0];
                let tmp = if fl { Loc::Xmm(FSCRATCH) } else { Loc::Reg(SCRATCH) };
                mov(a, tmp, d);
                for m in pending.iter_mut() {
                    if m.1 == d {
                        m.1 = tmp;
                    }
                }
            }
        }
    }
}

impl<'a> FnGen<'a> {
    fn is_heap(&self, t: TyId) -> bool {
        crate::rc::is_heap(self.cx, t)
    }

    fn runtime(&self) -> Runtime {
        self.rt.expect("heap instructions need the runtime")
    }

    /// Move `args` into argument registers, optionally an immediate into the next
    /// integer register, and call `target`.
    fn call_rt(&mut self, target: Label, args: &[Value], imm: Option<i64>) {
        let extra: &[RtArg] = match imm {
            Some(x) => &[RtArg::Imm(x)],
            None => &[],
        };
        self.call_rt_then(target, args, extra);
    }

    /// Call a runtime helper with `args`, then `extra` in the following integer registers.
    fn call_rt_then(&mut self, target: Label, args: &[Value], extra: &[RtArg]) {
        self.call_rt_gen(target, args, extra, false);
    }

    /// With `bits`, floats travel as their bits in integer registers (list helpers store 8-byte elements).
    fn call_rt_gen(&mut self, target: Label, args: &[Value], extra: &[RtArg], bits: bool) {
        let tys: Vec<TyId> = args.iter().map(|a| self.f.ty(*a)).collect();
        let dests = if bits { Some((0..tys.len()).map(|i| Loc::Reg(INT_ARGS[i])).collect()) } else { classify(self.cx, &tys) }.expect("runtime calls take few arguments");
        let moves = args.iter().zip(&dests).map(|(a, d)| (*d, self.loc[a.0 as usize], !bits && self.class(*a) == Class::Float)).collect();
        self.parallel_move(moves);
        let used = dests.iter().filter(|d| matches!(d, Loc::Reg(_))).count();
        for (k, x) in extra.iter().enumerate() {
            let r = INT_ARGS[used + k];
            match *x {
                RtArg::Imm(n) => self.a.mov_ri(r, n),
                RtArg::Fn(Some(l)) => self.a.lea(r, Mem::Label(l)),
                RtArg::Fn(None) => self.a.mov_ri(r, 0),
            }
        }
        self.a.call(target);
    }

    /// `x.to[T]()` between numeric types, trapping when the value does not fit.
    fn convert(&mut self, v: Value, x: Value) {
        let (from, to) = (self.cx.get(self.f.ty(x)).clone(), self.cx.get(self.f.ty(v)).clone());
        const MSG: &str = "value does not fit in the target type";
        match (from, to) {
            (Ty::Int(src), Ty::Int(dst)) => {
                self.load(Reg::RAX, x);
                let (lo, hi) = int_range(dst);
                if src.signed() {
                    if !dst.signed() {
                        self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                        self.trap_if(Cond::S, MSG);
                    } else if dst.bits() < src.bits() {
                        self.a.mov_ri(SCRATCH, lo as i64);
                        self.a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, SCRATCH);
                        self.trap_if(Cond::L, MSG);
                    }
                    if hi < i64::MAX as i128 && (dst.bits() < src.bits() || !dst.signed() && dst.bits() < 64) {
                        self.a.mov_ri(SCRATCH, hi as i64);
                        self.a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, SCRATCH);
                        self.trap_if(Cond::G, MSG);
                    }
                } else if hi < (1i128 << src.bits()) - 1 {
                    // Unsigned source: only the upper bound can fail.
                    self.a.mov_ri(SCRATCH, hi as i64);
                    self.a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, SCRATCH);
                    self.trap_if(Cond::A, MSG);
                }
                self.store(v, Reg::RAX);
            }
            (Ty::Int(src), Ty::Float(dst)) => {
                self.load(Reg::RAX, x);
                if src == IntTy::U64 {
                    // Above 2^63: halve (keeping the low bit for rounding), convert, double.
                    let (small, done) = (self.a.new_label(), self.a.new_label());
                    self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                    self.a.jcc(Cond::Ns, small);
                    self.a.mov_rr(Size::B64, Reg::RCX, Reg::RAX);
                    self.a.shift_ri(Shift::Shr, Size::B64, Reg::RCX, 1);
                    self.a.alu_ri(Alu::And, Size::B64, Reg::RAX, 1);
                    self.a.alu_rr(Alu::Or, Size::B64, Reg::RCX, Reg::RAX);
                    self.a.cvtsi2sd(Xmm(0), Reg::RCX);
                    self.a.sse_sd(Sse::Add, Xmm(0), Xmm(0));
                    self.a.jmp(done);
                    self.a.bind(small);
                    self.a.cvtsi2sd(Xmm(0), Reg::RAX);
                    self.a.bind(done);
                } else {
                    self.a.cvtsi2sd(Xmm(0), Reg::RAX);
                }
                if dst == crate::types::FloatTy::F32 {
                    self.a.cvtsd2ss(Xmm(0), Xmm(0));
                    self.a.cvtss2sd(Xmm(0), Xmm(0));
                }
                self.fstore(v, Xmm(0));
            }
            (Ty::Float(_), Ty::Float(dst)) => {
                self.fload(Xmm(0), x);
                if dst == crate::types::FloatTy::F32 {
                    self.a.cvtsd2ss(Xmm(0), Xmm(0));
                    self.a.cvtss2sd(Xmm(0), Xmm(0));
                }
                self.fstore(v, Xmm(0));
            }
            (Ty::Float(_), Ty::Int(dst)) => {
                self.fload(Xmm(0), x);
                let (lo, hi) = int_range(dst);
                // Fits after truncation: lo - 1 < x < hi + 1 (NaN fails the first test).
                let bound = |g: &mut Self, f: f64| {
                    g.a.mov_ri(SCRATCH, f.to_bits() as i64);
                    g.a.movq_xr(FSCRATCH, SCRATCH);
                    g.a.ucomisd(Xmm(0), FSCRATCH);
                };
                if dst.bits() == 64 && dst.signed() {
                    bound(self, lo as f64);
                    self.trap_if(Cond::B, MSG);
                    self.trap_if(Cond::P, MSG);
                } else {
                    bound(self, lo as f64 - 1.0);
                    self.trap_if(Cond::Be, MSG);
                }
                bound(self, hi as f64 + 1.0);
                self.trap_if(Cond::Ae, MSG);
                if dst == IntTy::U64 {
                    // At or above 2^63: convert x - 2^63, then set the top bit.
                    let (small, done) = (self.a.new_label(), self.a.new_label());
                    bound(self, 9_223_372_036_854_775_808.0);
                    self.a.jcc(Cond::B, small);
                    self.a.sse_sd(Sse::Sub, Xmm(0), FSCRATCH);
                    self.a.cvttsd2si(Reg::RAX, Xmm(0));
                    self.a.mov_ri(SCRATCH, i64::MIN);
                    self.a.alu_rr(Alu::Or, Size::B64, Reg::RAX, SCRATCH);
                    self.a.jmp(done);
                    self.a.bind(small);
                    self.a.cvttsd2si(Reg::RAX, Xmm(0));
                    self.a.bind(done);
                } else {
                    self.a.cvttsd2si(Reg::RAX, Xmm(0));
                }
                self.store(v, Reg::RAX);
            }
            _ => unreachable!("checked by builtin_supported"),
        }
    }

    /// What the scheduler of `std.task` (Siqod code) needs from the machine: its word, values moved
    /// into words and back, a step of a task (a call: natively a failing task ends the program).
    fn task_builtin(&mut self, v: Value, name: &str, args: &[Value]) {
        match name {
            "task.sys_global" => {
                self.heap.uses_tasks = true;
                self.a.load(Size::B64, Reg::RAX, Mem::data(TASK_WORD));
                self.store(v, Reg::RAX);
            }
            "task.sys_set_global" => {
                self.heap.uses_tasks = true;
                self.load(Reg::RAX, args[0]);
                self.a.store(Size::B64, Mem::data(TASK_WORD), Reg::RAX);
            }
            "task.sys_box" | "task.sys_unbox" => {
                if self.class(args[0]) == Class::Float {
                    self.fload(Xmm(0), args[0]);
                    self.a.movq_rx(Reg::RAX, Xmm(0));
                } else {
                    self.load(Reg::RAX, args[0]);
                }
                if self.class(v) == Class::Float {
                    self.a.movq_xr(Xmm(0), Reg::RAX);
                    self.fstore(v, Xmm(0));
                } else {
                    self.store(v, Reg::RAX);
                }
            }
            "task.sys_try_step" => self.call_closure(v, args[0], &args[1..3]),
            "task.sys_poll" => {
                self.heap.uses_poll = true;
                let poll = self.heap.net.poll;
                self.call_rt(poll, args, None);
                self.store(v, Reg::RAX);
            }
            "task.sys_fail" => {
                let rt = self.runtime();
                self.call_rt(rt.trap, &args[..1], None);
                self.site(0);
            }
            _ => self.trap("a task failed"),
        }
    }

    /// Load a scalar of type `t` from `at`: integers into `r` (extended),
    /// floats into `x` as `F64`.
    fn load_scalar(&mut self, t: TyId, at: Mem, r: Reg, x: Xmm) {
        match self.cx.get(t).clone() {
            Ty::Float(crate::types::FloatTy::F32) => {
                self.a.movss_load(x, at);
                self.a.cvtss2sd(x, x);
            }
            Ty::Float(_) => self.a.movsd_load(x, at),
            Ty::Int(it) if it.signed() => self.a.load_signed(byte_size(it.bits() / 8), r, at),
            _ => self.a.load(byte_size(self.cx.scalar_size(t).unwrap()), r, at),
        }
    }

    /// Size of the values a `Ptr[T]` type points to.
    fn elem_size(&self, ptr: TyId) -> u32 {
        match self.cx.get(ptr) {
            Ty::Builtin(_, a) => self.cx.mem_size(a[0]).expect("checked by builtin_supported"),
            other => unreachable!("not a pointer: {other:?}"),
        }
    }

    /// Element type of a list value.
    fn elem_ty(&self, list: Value) -> TyId {
        match self.cx.get(self.f.ty(list)) {
            Ty::Builtin(_, a) => a[0],
            other => unreachable!("not a list: {other:?}"),
        }
    }

    fn elem_heap(&self, list: Value) -> bool {
        self.is_heap(self.elem_ty(list))
    }

    /// rax = a new object of `size` bytes with a count of 1.
    fn alloc_obj(&mut self, size: i32) {
        let rt = self.runtime();
        self.a.mov_ri(Reg::RDI, size as i64);
        self.a.call(rt.alloc);
        self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
    }

    /// rax = variant `tag` of enum type `t` with fields `xs`. A frame (`coro`) takes the size of its
    /// largest variant, so that `Reuse` can build any variant in it.
    fn variant(&mut self, t: TyId, adt: AdtId, tag: u32, xs: &[Value]) {
        if !self.is_heap(t) {
            self.a.mov_ri(Reg::RAX, tag as i64);
        } else if xs.is_empty() {
            let l = self.heap.unit_variant(self.a, tag);
            self.a.lea(Reg::RAX, Mem::Label(l));
        } else {
            self.alloc_obj(16 + 8 * frame_fields(self.cx, adt).unwrap_or(xs.len()) as i32);
            self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), tag as i32);
            for (k, x) in xs.iter().enumerate() {
                self.store_field(16 + 8 * k as i32, *x);
            }
        }
    }

    /// `[rax + off] = x`. Clobbers rcx.
    fn store_field(&mut self, off: i32, x: Value) {
        self.load(Reg::RCX, x);
        self.a.store(Size::B64, Mem::base(Reg::RAX, off), Reg::RCX);
    }

    /// `v = [obj + off]`, taking a new reference if it is a heap value (and not a borrowed load).
    fn load_field(&mut self, v: Value, obj: Value, off: i32) {
        self.load(Reg::RCX, obj);
        self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, off));
        if self.is_heap(self.f.ty(v)) && !self.f.borrowed_loads.get(v.0 as usize).copied().unwrap_or(false) {
            crate::runtime::emit_dup(self.a, Reg::RAX);
        }
        self.store(v, Reg::RAX);
    }

    /// A call to a foreign function through its import slot, with the C
    /// convention of the target. The callee preserves every register that
    /// System V code expects preserved.
    fn call_foreign(&mut self, v: Value, name: &str, args: &[Value]) {
        let lib = self.heap.libs.get(name).cloned().unwrap_or_else(|| "c".into());
        let index = match self.heap.imports.iter().position(|(_, n)| n == name) {
            Some(i) => i,
            None => {
                self.heap.imports.push((lib, name.to_string()));
                self.heap.imports.len() - 1
            }
        };
        let slot = Mem::Sym(import_base(self.heap.target) + index as u32);
        // The arguments of a variadic function after its parameters (`...`).
        let fixed = match self.cx.fns.get(name) {
            Some(s) if s.variadic => s.params.len(),
            _ => args.len(),
        };
        match self.heap.target {
            Target::Windows => self.call_win64(slot, args, fixed),
            Target::MacOS => self.call_aapcs64(slot, args, fixed, true),
            // Linux passes variadic arguments like the others.
            Target::LinuxArm64 => self.call_aapcs64(slot, args, args.len(), false),
            _ => self.call_sysv(slot, args),
        }
        self.foreign_result(v);
    }

    /// Windows x64: the first four arguments in rcx/rdx/r8/r9 or xmm0-3 by
    /// position, the rest on the stack above 32 bytes of shadow space. A float
    /// among the variadic arguments (from `fixed` on) goes in both registers,
    /// since the callee reads it as an integer.
    fn call_win64(&mut self, slot: Mem, args: &[Value], fixed: usize) {
        const REGS: [Reg; 4] = [Reg::RCX, Reg::RDX, Reg::R8, Reg::R9];
        let stack: Vec<Value> = args.iter().skip(4).copied().collect();
        let frame = self.push_stack_args(32, &stack);
        let moves = args
            .iter()
            .take(4)
            .enumerate()
            .map(|(i, a)| {
                let fl = self.class(*a) == Class::Float;
                (if fl { Loc::Xmm(Xmm(i as u8)) } else { Loc::Reg(REGS[i]) }, self.loc[a.0 as usize], fl)
            })
            .collect();
        self.parallel_move(moves);
        for (i, a) in args.iter().enumerate().take(4).skip(fixed) {
            if self.class(*a) == Class::Float {
                self.a.movq_rx(REGS[i], Xmm(i as u8));
            }
        }
        self.a.call_m(slot);
        self.a.alu_ri(Alu::Add, Size::B64, Reg::RSP, frame);
    }

    /// System V: six integer and eight float registers, then the stack; `al`
    /// holds the number of vector registers used, for variadic callees.
    fn call_sysv(&mut self, slot: Mem, args: &[Value]) {
        let (mut ni, mut nf) = (0, 0);
        let (mut moves, mut stack) = (vec![], vec![]);
        for a in args {
            let fl = self.class(*a) == Class::Float;
            let dst = if fl && nf < 8 {
                nf += 1;
                Loc::Xmm(Xmm(nf as u8 - 1))
            } else if !fl && ni < 6 {
                ni += 1;
                Loc::Reg(INT_ARGS[ni - 1])
            } else {
                stack.push(*a);
                continue;
            };
            moves.push((dst, self.loc[a.0 as usize], fl));
        }
        let frame = self.push_stack_args(0, &stack);
        self.parallel_move(moves);
        self.a.mov_ri(Reg::RAX, nf as i64);
        self.a.call_m(slot);
        if frame > 0 {
            self.a.alu_ri(Alu::Add, Size::B64, Reg::RSP, frame);
        }
    }

    /// AAPCS64: eight integer registers (x0-x7, which the translation calls rdi, rsi, rdx, rcx, r8,
    /// r9, r10 and r11) and eight float registers, then the stack, in 8-byte slots, or on Darwin
    /// (`darwin`) where each integer takes its own size at its own alignment. r11 is the scratch
    /// register of the moves, so the eighth integer argument waits on the stack until they are
    /// done. Variadic arguments (from `fixed` on) all go on the stack, each in an 8-byte slot.
    fn call_aapcs64(&mut self, slot: Mem, args: &[Value], fixed: usize, darwin: bool) {
        let (mut ni, mut nf) = (0, 0);
        let (mut moves, mut stack, mut eighth) = (vec![], vec![], None);
        for (i, a) in args.iter().enumerate() {
            let fl = self.class(*a) == Class::Float;
            if i >= fixed {
                stack.push(*a);
            } else if fl && nf < 8 {
                nf += 1;
                moves.push((Loc::Xmm(Xmm(nf as u8 - 1)), self.loc[a.0 as usize], true));
            } else if !fl && ni < 7 {
                let r = if ni < 6 { INT_ARGS[ni] } else { Reg::R10 };
                moves.push((Loc::Reg(r), self.loc[a.0 as usize], false));
                ni += 1;
            } else if !fl && ni == 7 {
                eighth = Some(*a);
                ni += 1;
            } else {
                stack.push(*a);
            }
        }
        let mut places = vec![];
        let mut off = 0;
        let named = stack.len() - (args.len() - fixed);
        for (i, a) in stack.iter().enumerate() {
            let size = match self.cx.get(self.f.ty(*a)) {
                _ if i >= named || !darwin => 8,
                Ty::Int(it) => it.bits() as i32 / 8,
                Ty::Bool => 1,
                Ty::Char => 4,
                _ => 8,
            };
            off = (off + size - 1) & -size;
            places.push((off, size));
            off += size;
        }
        let temp = (off + 7) & !7;
        let frame = (temp + if eighth.is_some() { 8 } else { 0 } + 15) & !15;
        if frame > 0 {
            self.a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, frame);
        }
        for (a, &(at, size)) in stack.iter().zip(&places) {
            let m = Mem::base(Reg::RSP, at);
            if self.class(*a) == Class::Float {
                self.fload(FSCRATCH, *a);
                self.a.movsd_store(m, FSCRATCH);
            } else {
                self.load(SCRATCH, *a);
                let size = match size {
                    1 => Size::B8,
                    2 => Size::B16,
                    4 => Size::B32,
                    _ => Size::B64,
                };
                self.a.store(size, m, SCRATCH);
            }
        }
        if let Some(a) = eighth {
            self.load(SCRATCH, a);
            self.a.store(Size::B64, Mem::base(Reg::RSP, temp), SCRATCH);
        }
        self.parallel_move(moves);
        if eighth.is_some() {
            self.a.load(Size::B64, Reg::R11, Mem::base(Reg::RSP, temp));
        }
        self.a.call_m(slot);
        if frame > 0 {
            self.a.alu_ri(Alu::Add, Size::B64, Reg::RSP, frame);
        }
    }

    /// Reserve an aligned area of `reserved` bytes plus `stack` arguments and
    /// store the arguments above the reserved part. Returns the area's size.
    fn push_stack_args(&mut self, reserved: i32, stack: &[Value]) -> i32 {
        let frame = (reserved + 8 * stack.len() as i32 + 15) & !15;
        if frame > 0 {
            self.a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, frame);
        }
        for (i, a) in stack.iter().enumerate() {
            let at = Mem::base(Reg::RSP, reserved + 8 * i as i32);
            if self.class(*a) == Class::Float {
                self.fload(FSCRATCH, *a);
                self.a.movsd_store(at, FSCRATCH);
            } else {
                self.load(SCRATCH, *a);
                self.a.store(Size::B64, at, SCRATCH);
            }
        }
        frame
    }

    fn foreign_result(&mut self, v: Value) {
        // C leaves the bits above a narrow result undefined.
        match self.cx.get(self.f.ty(v)).clone() {
            Ty::Float(_) => self.fstore(v, Xmm(0)),
            Ty::Int(it) if it.bits() < 64 => {
                let size = match it.bits() {
                    8 => Size::B8,
                    16 => Size::B16,
                    _ => Size::B32,
                };
                if it.signed() {
                    self.a.movsx_rr(size, Reg::RAX, Reg::RAX);
                } else {
                    self.a.movzx_rr(size, Reg::RAX, Reg::RAX);
                }
                self.store(v, Reg::RAX);
            }
            Ty::Bool => {
                self.a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX);
                self.store(v, Reg::RAX);
            }
            _ => self.store(v, Reg::RAX),
        }
    }

    fn heap_inst(&mut self, v: Value, inst: Inst) {
        let t = self.f.ty(v);
        match inst {
            Inst::Struct(_, xs) | Inst::Tuple(xs) => {
                self.alloc_obj(8 + 8 * xs.len() as i32);
                for (k, x) in xs.iter().enumerate() {
                    self.store_field(8 + 8 * k as i32, *x);
                }
                self.store(v, Reg::RAX);
            }
            Inst::Variant(adt, tag, xs) => {
                self.variant(t, adt, tag, &xs);
                self.store(v, Reg::RAX);
            }
            Inst::Reuse(old, adt, tag, xs) => {
                // Unique: the fields were taken, so the memory takes the new variant as it is.
                let (fresh, done) = (self.a.new_label(), self.a.new_label());
                self.load(Reg::RCX, old);
                self.a.alu_mi(Alu::Cmp, Size::B64, Mem::base(Reg::RCX, 0), 1);
                self.a.jcc(Cond::Ne, fresh);
                self.a.mov_rr(Size::B64, Reg::RAX, Reg::RCX);
                self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), tag as i32);
                for (k, x) in xs.iter().enumerate() {
                    self.store_field(16 + 8 * k as i32, *x);
                }
                self.a.jmp(done);
                // Shared (or static): one reference less, and a new frame.
                self.a.bind(fresh);
                let immortal = self.a.new_label();
                self.a.alu_mi(Alu::Cmp, Size::B64, Mem::base(Reg::RCX, 0), 0);
                self.a.jcc(Cond::L, immortal);
                self.a.alu_mi(Alu::Sub, Size::B64, Mem::base(Reg::RCX, 0), 1);
                self.a.bind(immortal);
                self.variant(t, adt, tag, &xs);
                self.a.bind(done);
                self.store(v, Reg::RAX);
            }
            Inst::Tag(x) => {
                if self.is_heap(self.f.ty(x)) {
                    self.load(Reg::RCX, x);
                    self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, 8));
                } else {
                    self.load(Reg::RAX, x);
                }
                self.store(v, Reg::RAX);
            }
            Inst::Field(x, i) | Inst::TupleGet(x, i) => self.load_field(v, x, 8 + 8 * i as i32),
            Inst::VariantField(x, _, i) => self.load_field(v, x, 16 + 8 * i as i32),
            Inst::TakeVariantField(x, _, i) => self.take_field(v, x, 16 + 8 * i as i32),
            Inst::SetField(x, i, y) => self.set_field(v, x, i, y, false),
            Inst::PutField(x, i, y) => self.set_field(v, x, i, y, true),
            Inst::TakeField(x, i) => self.take_field(v, x, 8 + 8 * i as i32),
            Inst::Closure(fid, caps) => {
                let (tramp, capdrop) = self.heap.thunk(self.a, fid, caps.len() as u32);
                self.alloc_obj(24 + 8 * caps.len() as i32);
                self.a.lea(Reg::RCX, Mem::Label(tramp));
                self.a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
                self.a.lea(Reg::RCX, Mem::Label(capdrop));
                self.a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::RCX);
                for (k, c) in caps.iter().enumerate() {
                    self.store_field(24 + 8 * k as i32, *c);
                }
                self.store(v, Reg::RAX);
            }
            Inst::CallIndirect(c, args) => self.call_closure(v, c, &args),
            Inst::Dup(x) => {
                if self.is_heap(self.f.ty(x)) {
                    let r = self.src(x, Reg::RAX);
                    self.dup_inline(r);
                }
            }
            Inst::Drop(x) => {
                let xt = self.f.ty(x);
                if self.is_heap(xt) {
                    // One reference less when others remain; the last one (or an immortal object) goes
                    // through the drop function.
                    let l = self.heap.drop_label(self.a, xt);
                    let r = self.src(x, Reg::RAX);
                    let (slow, back) = (self.a.new_label(), self.a.new_label());
                    self.cold.push((slow, Cold::Call { target: l, args: vec![x], extra: vec![], result: None, back }));
                    self.a.alu_mi(Alu::Cmp, Size::B64, Mem::base(r, 0), 1);
                    self.a.jcc(Cond::Le, slow);
                    self.a.alu_mi(Alu::Sub, Size::B64, Mem::base(r, 0), 1);
                    self.a.bind(back);
                }
            }
            Inst::Builtin(name, args) => self.builtin(v, &name, &args),
            other => unreachable!("rejected by check_supported: {other:?}"),
        }
    }

    /// `v = c(args)`: the closure object goes first, then the arguments; its trampoline is at offset 8.
    fn call_closure(&mut self, v: Value, c: Value, args: &[Value]) {
        let mut all = vec![c];
        all.extend(args);
        let tys: Vec<TyId> = all.iter().map(|a| self.f.ty(*a)).collect();
        let dests = classify(self.cx, &tys).expect("checked by check_supported");
        let moves = all.iter().zip(&dests).map(|(a, d)| (*d, self.loc[a.0 as usize], self.class(*a) == Class::Float)).collect();
        self.parallel_move(moves);
        self.a.load(Size::B64, SCRATCH, Mem::base(Reg::RDI, 8));
        self.a.call_r(SCRATCH);
        self.site(0);
        match self.class(v) {
            Class::Float => self.fstore(v, Xmm(0)),
            Class::Vec(_) => unreachable!("closures take and give no vectors"),
            Class::Int(_) => self.store(v, Reg::RAX),
        }
    }

    /// Copy-on-write field update: in place when the object is unique, else on a copy.
    /// `Field` that leaves the reference in the struct when it is unique (see `Inst::TakeField`).
    fn take_field(&mut self, v: Value, obj: Value, off: i32) {
        self.load(Reg::RCX, obj);
        self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, off));
        if self.is_heap(self.f.ty(v)) && !self.unique[v.0 as usize] {
            let unique = self.a.new_label();
            self.a.load(Size::B64, Reg::RDX, Mem::base(Reg::RCX, 0));
            self.a.alu_ri(Alu::Cmp, Size::B64, Reg::RDX, 1);
            self.a.jcc(Cond::E, unique);
            crate::runtime::emit_dup(self.a, Reg::RAX);
            self.a.bind(unique);
        }
        self.store(v, Reg::RAX);
    }

    /// `steal`: the old field was taken by `take_field`, so a unique struct does not release it.
    fn set_field(&mut self, v: Value, x: Value, i: u32, y: Value, steal: bool) {
        let fields = self.layouts.fields.get(&self.f.ty(x)).cloned().unwrap_or_default();
        let off = 8 + 8 * i as i32;
        let (copy, done) = (self.a.new_label(), self.a.new_label());
        let unique = self.unique[v.0 as usize];
        self.load(Reg::RCX, x);
        if !unique {
            self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, 0));
            self.a.alu_ri(Alu::Cmp, Size::B64, Reg::RAX, 1);
            self.a.jcc(Cond::Ne, copy);
        }
        // Unique: release the old field, store the new one.
        if let Some(ft) = fields.get(i as usize).copied()
            && self.is_heap(ft)
            && !steal
        {
            let l = self.heap.drop_label(self.a, ft);
            self.a.load(Size::B64, Reg::RDI, Mem::base(Reg::RCX, off));
            self.a.call(l);
        }
        self.load(Reg::RAX, x);
        self.store_field(off, y);
        if unique {
            self.store(v, Reg::RAX);
            return;
        }
        self.a.jmp(done);
        // Shared: copy, with new references to the fields that are kept.
        self.a.bind(copy);
        self.alloc_obj(8 + 8 * fields.len() as i32);
        for (k, ft) in fields.iter().enumerate() {
            let o = 8 + 8 * k as i32;
            if k == i as usize {
                self.store_field(o, y);
                continue;
            }
            self.load(Reg::RCX, x);
            self.a.load(Size::B64, Reg::RDX, Mem::base(Reg::RCX, o));
            self.a.store(Size::B64, Mem::base(Reg::RAX, o), Reg::RDX);
            if self.is_heap(*ft) {
                crate::runtime::emit_dup(self.a, Reg::RDX);
            }
        }
        // The original keeps its other owners: one reference less (cannot reach zero).
        self.load(Reg::RCX, x);
        self.a.load(Size::B64, Reg::RDX, Mem::base(Reg::RCX, 0));
        self.a.alu_ri(Alu::Sub, Size::B64, Reg::RDX, 1);
        self.a.store(Size::B64, Mem::base(Reg::RCX, 0), Reg::RDX);
        self.a.bind(done);
        self.store(v, Reg::RAX);
    }

    /// One more reference to the object `r` points to (immortal objects keep their negative count).
    fn dup_inline(&mut self, r: Reg) {
        let skip = self.a.new_label();
        self.a.alu_mi(Alu::Cmp, Size::B64, Mem::base(r, 0), 0);
        self.a.jcc(Cond::L, skip);
        self.a.alu_mi(Alu::Add, Size::B64, Mem::base(r, 0), 1);
        self.a.bind(skip);
    }

    fn builtin(&mut self, v: Value, name: &str, args: &[Value]) {
        let h = self.heap.helpers;
        if let Some((lane, op)) = vector_op(name) {
            return self.vector(v, lane, op, args);
        }
        if let Some(lane) = matches!(name, "index" | "index_set").then(|| self.cx.vector(self.f.ty(args[0]))).flatten() {
            return self.lane(v, lane, args);
        }
        match name {
            "Int.trailing_zeros" => {
                let x = self.src(args[0], Reg::RCX);
                let w = self.dest(v);
                self.a.tzcnt(w, x, SCRATCH);
                self.store(v, w);
            }
            // The second part of the pair the call before returned, and of the pair this block returns.
            "pair.second" => self.store(v, Reg::RDX),
            "pair.ret" => self.into(Reg::RDX, args[0]),
            "list" => {
                let n = args.len() as i32;
                self.alloc_obj(24 + 8 * n);
                self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), n);
                self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 16), n);
                for (k, x) in args.iter().enumerate() {
                    self.store_field(24 + 8 * k as i32, *x);
                }
                self.store(v, Reg::RAX);
            }
            "List.with_capacity" | "List.zeros" => {
                // Capacity max(n, 0); the operand is still readable after the allocation.
                let clamp = |g: &mut Self, r: Reg| {
                    g.load(r, args[0]);
                    g.a.mov_ri(SCRATCH, 0);
                    g.a.test_rr(Size::B64, r, r);
                    g.a.cmov(Cond::S, Size::B64, r, SCRATCH);
                };
                clamp(self, Reg::RDI);
                self.a.shift_ri(Shift::Shl, Size::B64, Reg::RDI, 3);
                self.a.alu_ri(Alu::Add, Size::B64, Reg::RDI, 24);
                let rt = self.runtime();
                self.a.call(rt.alloc);
                self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 0), 1);
                self.a.store_imm(Size::B64, Mem::base(Reg::RAX, 8), 0);
                clamp(self, Reg::RCX);
                self.a.store(Size::B64, Mem::base(Reg::RAX, 16), Reg::RCX);
                if name == "List.zeros" {
                    // Length n too, and every element 0.
                    self.a.store(Size::B64, Mem::base(Reg::RAX, 8), Reg::RCX);
                    let (top, done) = (self.a.new_label(), self.a.new_label());
                    self.a.mov_ri(Reg::RDX, 0);
                    self.a.mov_ri(SCRATCH, 0);
                    self.a.bind(top);
                    self.a.alu_rr(Alu::Cmp, Size::B64, Reg::RDX, Reg::RCX);
                    self.a.jcc(Cond::Ae, done);
                    self.a.store(Size::B64, Mem::indexed(Reg::RAX, Reg::RDX, 8, 24), SCRATCH);
                    self.a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
                    self.a.jmp(top);
                    self.a.bind(done);
                }
                self.store(v, Reg::RAX);
            }
            "len" | "List.len" => {
                let lr = self.src(args[0], Reg::RCX);
                let w = self.dest(v);
                self.a.load(Size::B64, w, Mem::base(lr, 8));
                self.store(v, w);
            }
            "List.is_empty" => {
                self.load(Reg::RCX, args[0]);
                self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, 8));
                self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                self.a.setcc(Cond::E, Reg::RAX);
                self.a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX);
                self.store(v, Reg::RAX);
            }
            "Str.len" => {
                // Count code points: every byte that is not a UTF-8 continuation byte.
                self.load(Reg::RCX, args[0]);
                self.a.load(Size::B64, Reg::RDX, Mem::base(Reg::RCX, 8));
                self.a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 16);
                self.a.mov_ri(Reg::RAX, 0);
                let (top, done, skip) = (self.a.new_label(), self.a.new_label(), self.a.new_label());
                self.a.bind(top);
                self.a.jz(Reg::RDX, true, done);
                self.a.load(Size::B8, SCRATCH, Mem::base(Reg::RCX, 0));
                self.a.alu_ri(Alu::And, Size::B64, SCRATCH, 0xC0);
                self.a.alu_ri(Alu::Cmp, Size::B64, SCRATCH, 0x80);
                self.a.jcc(Cond::E, skip);
                self.a.alu_ri(Alu::Add, Size::B64, Reg::RAX, 1);
                self.a.bind(skip);
                self.a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
                self.a.alu_ri(Alu::Sub, Size::B64, Reg::RDX, 1);
                self.a.jmp(top);
                self.a.bind(done);
                self.store(v, Reg::RAX);
            }
            "index" | "index_unchecked" => {
                let lr = self.src(args[0], Reg::RCX);
                let ir = self.src(args[1], Reg::RAX);
                // `index_unchecked`: the optimizer has shown the index to be in bounds.
                if name != "index_unchecked" {
                    self.a.alu_rm(Alu::Cmp, Size::B64, ir, Mem::base(lr, 8));
                    self.trap_if(Cond::Ae, "index out of bounds");
                }
                let w = self.dest(v);
                self.a.load(Size::B64, w, Mem::indexed(lr, ir, 8, 24));
                if self.is_heap(self.f.ty(v)) {
                    self.dup_inline(w);
                }
                self.store(v, w);
            }
            "List.push" if self.class(args[1]) != Class::Float => {
                // In place when the list is unique and has room; the helper grows or copies.
                let heap = self.elem_heap(args[0]);
                let lr = self.src(args[0], Reg::RAX);
                let er = self.src(args[1], Reg::RDX);
                let (slow, back) = (self.a.new_label(), self.a.new_label());
                self.cold.push((slow, Cold::Call { target: h.list_push, args: vec![args[0], args[1]], extra: vec![RtArg::Imm(heap as i64)], result: Some(v), back }));
                self.a.alu_mi(Alu::Cmp, Size::B64, Mem::base(lr, 0), 1);
                self.a.jcc(Cond::Ne, slow);
                self.a.load(Size::B64, Reg::RCX, Mem::base(lr, 8));
                self.a.alu_rm(Alu::Cmp, Size::B64, Reg::RCX, Mem::base(lr, 16));
                self.a.jcc(Cond::Ae, slow);
                if heap {
                    self.dup_inline(er);
                }
                self.a.store(Size::B64, Mem::indexed(lr, Reg::RCX, 8, 24), er);
                self.a.alu_ri(Alu::Add, Size::B64, Reg::RCX, 1);
                self.a.store(Size::B64, Mem::base(lr, 8), Reg::RCX);
                self.store(v, lr);
                self.a.bind(back);
            }
            "List.push" => {
                let heap = self.elem_heap(args[0]);
                self.call_rt_gen(h.list_push, &args[..2], &[RtArg::Imm(heap as i64)], true);
                self.store(v, Reg::RAX);
            }
            "List.insert" => {
                let heap = self.elem_heap(args[0]);
                self.call_rt_gen(h.insert, &args[..3], &[RtArg::Imm(heap as i64)], true);
                self.store(v, Reg::RAX);
            }
            "List.remove" => {
                let heap = self.elem_heap(args[0]);
                self.call_rt(h.remove, &args[..2], Some(heap as i64));
                self.store(v, Reg::RAX);
            }
            "List.set" => {
                // The element drop function follows the heap flag.
                let elem = self.elem_ty(args[0]);
                let drop = if self.is_heap(elem) { Some(self.heap.drop_label(self.a, elem)) } else { None };
                if drop.is_none() && self.class(args[2]) != Class::Float {
                    // A scalar element of a unique list, in range: store it in place.
                    let lr = self.src(args[0], Reg::RAX);
                    let ir = self.src(args[1], Reg::RCX);
                    let er = self.src(args[2], Reg::RDX);
                    let (slow, back) = (self.a.new_label(), self.a.new_label());
                    self.cold.push((slow, Cold::Call { target: h.set, args: args[..3].to_vec(), extra: vec![RtArg::Imm(0), RtArg::Fn(None)], result: Some(v), back }));
                    self.a.alu_mi(Alu::Cmp, Size::B64, Mem::base(lr, 0), 1);
                    self.a.jcc(Cond::Ne, slow);
                    self.a.alu_rm(Alu::Cmp, Size::B64, ir, Mem::base(lr, 8));
                    self.a.jcc(Cond::Ae, slow);
                    self.a.store(Size::B64, Mem::indexed(lr, ir, 8, 24), er);
                    self.store(v, lr);
                    self.a.bind(back);
                } else {
                    self.call_rt_gen(h.set, &args[..3], &[RtArg::Imm(drop.is_some() as i64), RtArg::Fn(drop)], true);
                    self.store(v, Reg::RAX);
                }
            }
            "concat" => {
                let n = args.len() as u32;
                for (k, p) in args.iter().enumerate() {
                    self.load(Reg::RCX, *p);
                    let m = self.mem(self.concat_base + n - 1 - k as u32);
                    self.a.store(Size::B64, m, Reg::RCX);
                }
                let first = self.mem(self.concat_base + n - 1);
                self.a.lea(Reg::RDI, first);
                self.a.mov_ri(Reg::RSI, n as i64);
                self.a.call(h.concat);
                self.store(v, Reg::RAX);
            }
            "show" => match self.cx.get(self.f.ty(args[0])).clone() {
                Ty::Int(it) => {
                    self.call_rt(h.show_int, &args[..1], Some(it.signed() as i64));
                    self.store(v, Reg::RAX);
                }
                Ty::Char => {
                    self.call_rt(h.show_char, &args[..1], None);
                    self.store(v, Reg::RAX);
                }
                _ => {
                    let (t, f) = (self.strings.get(self.a, "true"), self.strings.get(self.a, "false"));
                    self.load(Reg::RAX, args[0]);
                    self.a.lea(Reg::RCX, Mem::Label(t));
                    self.a.lea(Reg::RDX, Mem::Label(f));
                    self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                    self.a.cmov(Cond::E, Size::B64, Reg::RCX, Reg::RDX);
                    self.store(v, Reg::RCX);
                }
            },
            "eq" if is_list(self.cx, self.f.ty(args[0])) => {
                let strings = matches!(self.cx.get(self.elem_ty(args[0])), Ty::Str);
                self.call_rt(h.list_eq, &args[..2], Some(strings as i64));
                self.store(v, Reg::RAX);
            }
            "eq" => {
                self.call_rt(h.str_eq, &args[..2], None);
                self.store(v, Reg::RAX);
            }
            "cmp" => {
                self.call_rt(h.str_cmp, &args[..2], None);
                self.store(v, Reg::RAX);
            }
            "panic" => {
                let rt = self.runtime();
                self.call_rt(rt.trap, &args[..1], None);
            }
            "fs.sys_read" | "fs.sys_write" | "fs.exists" | "fs.sys_remove" | "fs.sys_create_dir" | "fs.sys_list_dir" | "env.args" | "env.sys_get" | "time.sys_monotonic" | "time.sys_wall" | "time.sys_sleep" | "task.sys_now" | "task.sys_pause" => {
                let s = self.heap.sys;
                let target = match name {
                    "time.sys_monotonic" | "task.sys_now" => s.monotonic,
                    "time.sys_wall" => s.wall,
                    "time.sys_sleep" | "task.sys_pause" => s.sleep,
                    "fs.sys_read" => s.read,
                    "fs.sys_write" => s.write,
                    "fs.exists" => s.exists,
                    "fs.sys_remove" => s.remove,
                    "fs.sys_create_dir" => s.create_dir,
                    "fs.sys_list_dir" => s.list_dir,
                    "env.args" => s.args,
                    _ => s.env_get,
                };
                self.heap.uses_sys = true;
                self.call_rt(target, args, None);
                self.store(v, Reg::RAX);
            }
            "net.sys_file" | "net.sys_wall" => {
                self.heap.uses_sys = true;
                let target = if name == "net.sys_file" { self.heap.sys.read } else { self.heap.sys.wall };
                self.call_rt(target, args, None);
                self.store(v, Reg::RAX);
            }
            n if n.starts_with("net.sys_") => {
                let s = self.heap.net;
                let target = match n {
                    "net.sys_connect" => s.connect,
                    "net.sys_connected" => s.connected,
                    "net.sys_listen" => s.listen,
                    "net.sys_accept" => s.accept,
                    // Bytes are laid out like text: the same routines.
                    "net.sys_read" | "net.sys_read_bytes" => s.read,
                    "net.sys_write" | "net.sys_write_bytes" => s.write,
                    "net.sys_close" => s.close,
                    "net.sys_shutdown" => s.shutdown,
                    "net.sys_wait" => s.wait,
                    "net.sys_port" => s.port,
                    "net.sys_resolve" => s.resolve,
                    "net.sys_dns" => s.dns,
                    "net.sys_random" => s.random,
                    "net.sys_roots" => s.roots,
                    _ => s.udp,
                };
                self.heap.uses_sys = true;
                self.heap.uses_net = true;
                self.call_rt(target, args, None);
                self.store(v, Reg::RAX);
            }
            "Ptr.null" => {
                self.a.mov_ri(Reg::RAX, 0);
                self.store(v, Reg::RAX);
            }
            n if n.ends_with(".to") => self.convert(v, args[0]),
            "List.sum" | "List.sum_from" if !matches!(self.cx.get(self.f.ty(v)), Ty::Float(_)) => self.sum_ints(v, args),
            "List.sum" => {
                // rcx: list, rdx: index; integers trap on overflow, as everywhere.
                let float = matches!(self.cx.get(self.f.ty(v)), Ty::Float(_));
                let (top, done) = (self.a.new_label(), self.a.new_label());
                self.load(Reg::RCX, args[0]);
                self.a.mov_ri(Reg::RDX, 0);
                self.a.mov_ri(Reg::RAX, 0);
                self.a.movq_xr(Xmm(0), Reg::RAX);
                self.a.bind(top);
                self.a.alu_rm(Alu::Cmp, Size::B64, Reg::RDX, Mem::base(Reg::RCX, 8));
                self.a.jcc(Cond::Ae, done);
                if float {
                    self.a.movsd_load(FSCRATCH, Mem::indexed(Reg::RCX, Reg::RDX, 8, 24));
                    self.a.sse_sd(Sse::Add, Xmm(0), FSCRATCH);
                } else {
                    self.a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::indexed(Reg::RCX, Reg::RDX, 8, 24));
                    self.trap_if(Cond::O, "integer overflow");
                }
                self.a.alu_ri(Alu::Add, Size::B64, Reg::RDX, 1);
                self.a.jmp(top);
                self.a.bind(done);
                if float {
                    self.fstore(v, Xmm(0));
                } else {
                    self.store(v, Reg::RAX);
                }
            }
            n if n.starts_with("task.sys_") => self.task_builtin(v, n, args),
            n if is_wrap(n) => {
                // The 64-bit operation (its low bits are the same signed or not), then the
                // type's width, as the interpreter wraps.
                self.load(Reg::RAX, args[0]);
                self.load(Reg::RCX, args[1]);
                match &n[n.len() - 3..] {
                    "add" => self.a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RCX),
                    "sub" => self.a.alu_rr(Alu::Sub, Size::B64, Reg::RAX, Reg::RCX),
                    _ => self.a.imul_rr(Size::B64, Reg::RAX, Reg::RCX),
                }
                if let Ty::Int(t) = *self.cx.get(self.f.ty(v)) {
                    let size = match t.bits() {
                        8 => Some(Size::B8),
                        16 => Some(Size::B16),
                        32 => Some(Size::B32),
                        _ => None,
                    };
                    if let Some(size) = size {
                        if t.signed() {
                            self.a.movsx_rr(size, Reg::RAX, Reg::RAX);
                        } else {
                            self.a.movzx_rr(size, Reg::RAX, Reg::RAX);
                        }
                    }
                }
                self.store(v, Reg::RAX);
            }
            "Float.from_bits" => {
                self.load(Reg::RAX, args[0]);
                self.a.movq_xr(Xmm(0), Reg::RAX);
                self.fstore(v, Xmm(0));
            }
            "Float.bits" => {
                self.fload(Xmm(0), args[0]);
                self.a.movq_rx(Reg::RAX, Xmm(0));
                self.store(v, Reg::RAX);
            }
            "F32.bits" => {
                // F32 values are held as F64; narrow, then keep the low 32 bits.
                self.fload(Xmm(0), args[0]);
                self.a.cvtsd2ss(Xmm(0), Xmm(0));
                self.a.movq_rx(Reg::RAX, Xmm(0));
                self.a.mov_rr(Size::B32, Reg::RAX, Reg::RAX);
                self.store(v, Reg::RAX);
            }
            n if n.starts_with("memo.table.") => {
                let bytes: u32 = n.rsplit('.').next().and_then(|x| x.parse().ok()).unwrap_or(0);
                let off = self.heap.memo_table(n, bytes);
                self.a.lea(Reg::RAX, Mem::data(off));
                self.store(v, Reg::RAX);
            }
            "memo.load" => {
                self.load(Reg::RAX, args[0]);
                self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RAX, 0));
                self.store(v, Reg::RAX);
            }
            "memo.store" => {
                self.load(Reg::RAX, args[0]);
                self.load(Reg::RCX, args[1]);
                self.a.store(Size::B64, Mem::base(Reg::RAX, 0), Reg::RCX);
            }
            "Str.byte_len" | "Bytes.len" => {
                self.load(Reg::RCX, args[0]);
                self.a.load(Size::B64, Reg::RAX, Mem::base(Reg::RCX, 8));
                self.store(v, Reg::RAX);
            }
            "Str.byte_at" | "Bytes.byte_at" => {
                self.load(Reg::RCX, args[0]);
                self.load(Reg::RAX, args[1]);
                self.a.alu_rm(Alu::Cmp, Size::B64, Reg::RAX, Mem::base(Reg::RCX, 8));
                self.trap_if(Cond::Ae, "index out of bounds");
                self.a.load(Size::B8, Reg::RAX, Mem::indexed(Reg::RCX, Reg::RAX, 1, 16));
                self.store(v, Reg::RAX);
            }
            "Char.code" | "Char.from_code_unchecked" => {
                self.load(Reg::RAX, args[0]);
                self.store(v, Reg::RAX);
            }
            "Str.byte_slice" => {
                self.call_rt(h.byte_slice, &args[..3], None);
                self.store(v, Reg::RAX);
            }
            "Bytes.slice" => {
                self.call_rt(h.bytes_slice, &args[..3], None);
                self.store(v, Reg::RAX);
            }
            "Bytes.of" => {
                self.call_rt(h.bytes_of, &args[..1], None);
                self.store(v, Reg::RAX);
            }
            // The same object, as the other type: one more reference.
            "Str.to_bytes" | "Bytes.text_unchecked" => {
                let w = self.dest(v);
                self.load(w, args[0]);
                self.dup_inline(w);
                self.store(v, w);
            }
            "Str.join_all" | "Bytes.join_all" => {
                // The list's elements are the pointer array `concat` takes.
                self.load(Reg::RCX, args[0]);
                self.a.load(Size::B64, Reg::RSI, Mem::base(Reg::RCX, 8));
                self.a.lea(Reg::RDI, Mem::base(Reg::RCX, 24));
                self.a.call(h.concat);
                self.store(v, Reg::RAX);
            }
            "slice" if matches!(self.cx.get(self.f.ty(args[0])), Ty::Str) => {
                self.call_rt(h.str_slice, &args[..3], None);
                self.store(v, Reg::RAX);
            }
            "slice" => {
                let heap = self.elem_heap(args[0]);
                self.call_rt(h.list_slice, &args[..3], Some(heap as i64));
                self.store(v, Reg::RAX);
            }
            "Ptr.alloc" => {
                let size = self.elem_size(self.f.ty(v));
                self.load(Reg::RDI, args[0]);
                self.a.test_rr(Size::B64, Reg::RDI, Reg::RDI);
                self.trap_if(Cond::S, "cannot allocate a negative number of values");
                self.a.imul_rri(Size::B64, Reg::RDI, Reg::RDI, size as i32);
                self.a.call(h.zalloc);
                self.store(v, Reg::RAX);
            }
            "Ptr.free" => {
                let rt = self.runtime();
                let skip = self.a.new_label();
                self.load(Reg::RDI, args[0]);
                self.a.jz(Reg::RDI, true, skip);
                self.a.call(rt.free);
                self.a.bind(skip);
                self.a.mov_ri(Reg::RAX, 0);
                self.store(v, Reg::RAX);
            }
            "Ptr.offset" => {
                let size = self.elem_size(self.f.ty(args[0]));
                self.load(Reg::RAX, args[1]);
                self.a.imul_rri(Size::B64, Reg::RAX, Reg::RAX, size as i32);
                self.load(Reg::RCX, args[0]);
                self.a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RCX);
                self.store(v, Reg::RAX);
            }
            "Ptr.read" if self.cx.c_layout(self.f.ty(v)).is_some() => {
                // Fields go from their C offsets into the object's 8-byte slots.
                let layout = self.cx.c_layout(self.f.ty(v)).unwrap();
                self.alloc_obj(8 + 8 * layout.fields.len() as i32);
                self.load(Reg::RCX, args[0]);
                for (k, &(off, ft)) in layout.fields.iter().enumerate() {
                    self.load_scalar(ft, Mem::base(Reg::RCX, off as i32), Reg::RDX, FSCRATCH);
                    let slot = Mem::base(Reg::RAX, 8 + 8 * k as i32);
                    if matches!(self.cx.get(ft), Ty::Float(_)) {
                        self.a.movsd_store(slot, FSCRATCH);
                    } else {
                        self.a.store(Size::B64, slot, Reg::RDX);
                    }
                }
                self.store(v, Reg::RAX);
            }
            "Ptr.write" if self.cx.c_layout(self.f.ty(args[1])).is_some() => {
                let layout = self.cx.c_layout(self.f.ty(args[1])).unwrap();
                self.load(Reg::RAX, args[1]);
                self.load(Reg::RCX, args[0]);
                for (k, &(off, ft)) in layout.fields.iter().enumerate() {
                    let slot = Mem::base(Reg::RAX, 8 + 8 * k as i32);
                    let at = Mem::base(Reg::RCX, off as i32);
                    match self.cx.get(ft).clone() {
                        Ty::Float(crate::types::FloatTy::F32) => {
                            self.a.movsd_load(FSCRATCH, slot);
                            self.a.cvtsd2ss(FSCRATCH, FSCRATCH);
                            self.a.movss_store(at, FSCRATCH);
                        }
                        Ty::Float(_) => {
                            self.a.movsd_load(FSCRATCH, slot);
                            self.a.movsd_store(at, FSCRATCH);
                        }
                        _ => {
                            self.a.load(Size::B64, Reg::RDX, slot);
                            self.a.store(byte_size(self.cx.scalar_size(ft).unwrap()), at, Reg::RDX);
                        }
                    }
                }
                self.a.mov_ri(Reg::RAX, 0);
                self.store(v, Reg::RAX);
            }
            "Ptr.read" => {
                let t = self.f.ty(v);
                self.load(Reg::RCX, args[0]);
                let at = Mem::base(Reg::RCX, 0);
                match self.cx.get(t).clone() {
                    Ty::Float(crate::types::FloatTy::F32) => {
                        self.a.movss_load(Xmm(0), at);
                        self.a.cvtss2sd(Xmm(0), Xmm(0));
                        self.fstore(v, Xmm(0));
                    }
                    Ty::Float(_) => {
                        self.a.movsd_load(Xmm(0), at);
                        self.fstore(v, Xmm(0));
                    }
                    Ty::Int(it) if it.signed() => {
                        self.a.load_signed(byte_size(it.bits() / 8), Reg::RAX, at);
                        self.store(v, Reg::RAX);
                    }
                    _ => {
                        let n = self.cx.scalar_size(t).unwrap();
                        self.a.load(byte_size(n), Reg::RAX, at);
                        self.store(v, Reg::RAX);
                    }
                }
            }
            "Ptr.write" => {
                let t = self.f.ty(args[1]);
                self.load(Reg::RCX, args[0]);
                let at = Mem::base(Reg::RCX, 0);
                match self.cx.get(t).clone() {
                    Ty::Float(crate::types::FloatTy::F32) => {
                        self.fload(FSCRATCH, args[1]);
                        self.a.cvtsd2ss(FSCRATCH, FSCRATCH);
                        self.a.movss_store(at, FSCRATCH);
                    }
                    Ty::Float(_) => {
                        self.fload(FSCRATCH, args[1]);
                        self.a.movsd_store(at, FSCRATCH);
                    }
                    _ => {
                        let n = self.cx.scalar_size(t).unwrap();
                        self.load(Reg::RAX, args[1]);
                        self.a.store(byte_size(n), at, Reg::RAX);
                    }
                }
                self.a.mov_ri(Reg::RAX, 0);
                self.store(v, Reg::RAX);
            }
            "Str.to_c" => {
                self.call_rt(h.to_c, &args[..1], None);
                self.store(v, Reg::RAX);
            }
            "Str.from_c" => {
                self.call_rt(h.from_c, &args[..1], None);
                self.store(v, Reg::RAX);
            }
            "Ptr.from_addr" | "Ptr.addr" => {
                self.load(Reg::RAX, args[0]);
                self.store(v, Reg::RAX);
            }
            "Ptr.is_null" => {
                self.load(Reg::RAX, args[0]);
                self.a.test_rr(Size::B64, Reg::RAX, Reg::RAX);
                self.a.setcc(Cond::E, Reg::RAX);
                self.a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX);
                self.store(v, Reg::RAX);
            }
            "math.sqrt" => {
                self.fload(Xmm(0), args[0]);
                self.a.sse_sd(crate::x64::Sse::Sqrt, Xmm(0), Xmm(0));
                self.fstore(v, Xmm(0));
            }
            other => unreachable!("rejected by check_supported: {other}"),
        }
    }
}

fn byte_size(n: u32) -> Size {
    match n {
        1 => Size::B8,
        2 => Size::B16,
        4 => Size::B32,
        _ => Size::B64,
    }
}

/// Smallest and largest value of an integer type.
fn int_range(it: IntTy) -> (i128, i128) {
    if it.signed() { (-(1i128 << (it.bits() - 1)), (1i128 << (it.bits() - 1)) - 1) } else { (0, (1i128 << it.bits()) - 1) }
}
