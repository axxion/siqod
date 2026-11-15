//! Debug information for debuggers (`siq build -g`): DWARF 4 for ELF and Mach-O.
//!
//! One compile unit covers the program's code. `.debug_info` names each function with its code
//! range, `.debug_line` maps code to file and line (where the line of the SIR values changes, the
//! prologue taking the first line of the body), `.debug_frame` says where the return address and
//! the saved registers are (the frame pointer after the prologue, or the stack pointer plus the
//! pushes). Epilogues are not described: a debugger stopped on the last instructions of a function
//! may show a wrong caller. On AArch64 the stack pointer of the frames is x28 (the translation's),
//! the return address arrives in x30, and the caller's x28 is the canonical frame address.

use crate::sir::SrcFile;
use crate::x64::Reg;

/// How an instruction of a prologue moves the frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Step {
    /// The canonical frame address (the stack pointer before the call) is the register plus this.
    Cfa(Reg, u32),
    /// The register is saved this many bytes below the canonical frame address (by a `push`).
    Saved(Reg, u32),
    /// The stack pointer goes down this many bytes (`sub rsp`).
    Alloc(u32),
    /// AArch64: the return address (x30) is saved this many bytes below the canonical frame address.
    Ret(u32),
}

/// A compiled function: its name, code offsets (start, body after the prologue, end) and prologue.
#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    pub start: u32,
    pub body: u32,
    pub end: u32,
    pub steps: Vec<(u32, Step)>,
}

/// What debuggers need of a compiled program.
#[derive(Clone, Debug, Default)]
pub struct Debug {
    pub funcs: Vec<Func>,
    /// (code offset, file + 1 or 0, line) where the line changes.
    pub lines: Vec<(u32, u32, u32)>,
    /// The program's files, with `/` between directories.
    pub files: Vec<String>,
}

impl Debug {
    pub fn new(trace: &crate::codegen::Trace, files: &[SrcFile]) -> Debug {
        let funcs = trace
            .funcs
            .iter()
            .zip(&trace.frames)
            .map(|((name, _, start, end), (body, steps))| Func { name: name.clone(), start: *start, body: *body, end: *end, steps: steps.clone() })
            .collect();
        Debug { funcs, lines: trace.lines.clone(), files: files.iter().map(|f| f.name.replace('\\', "/")).collect() }
    }
}

/// DWARF number of an x86-64 register, or of the AArch64 register the translation gives it.
fn dwarf_reg(r: Reg, arm: bool) -> u8 {
    if arm {
        return crate::a64::GPR[r.0 as usize] as u8;
    }
    [0, 2, 1, 3, 7, 6, 4, 5, 8, 9, 10, 11, 12, 13, 14, 15][r.0 as usize]
}

pub fn uleb(o: &mut Vec<u8>, mut v: u64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if v == 0 {
            o.push(b);
            return;
        }
        o.push(b | 0x80);
    }
}

pub fn sleb(o: &mut Vec<u8>, mut v: i64) {
    loop {
        let b = (v & 0x7F) as u8;
        v >>= 7;
        if (v == 0 && b & 0x40 == 0) || (v == -1 && b & 0x40 != 0) {
            o.push(b);
            return;
        }
        o.push(b | 0x80);
    }
}

fn put16(o: &mut Vec<u8>, v: u16) {
    o.extend(v.to_le_bytes());
}
fn put32(o: &mut Vec<u8>, v: u32) {
    o.extend(v.to_le_bytes());
}
fn put64(o: &mut Vec<u8>, v: u64) {
    o.extend(v.to_le_bytes());
}

/// The DWARF sections of a program whose code starts at address `base` and is `len` bytes long, as
/// (name, contents): `.debug_abbrev`, `.debug_info`, `.debug_line`, `.debug_str` and `.debug_frame`
/// (of AArch64 code with `arm`).
pub fn sections(d: &Debug, base: u64, len: u64, arm: bool) -> Vec<(&'static str, Vec<u8>)> {
    let mut strs: Vec<u8> = vec![];
    let mut str_at = |s: &str| -> u32 {
        let at = strs.len() as u32;
        strs.extend(s.as_bytes());
        strs.push(0);
        at
    };
    // Abbreviations: 1 the compile unit, 2 a function.
    let mut abbrev = vec![];
    for (code, tag, children, attrs) in [
        (1u8, 0x11u8, 1u8, &[(0x25u8, 0x0Eu8), (0x13, 0x05), (0x03, 0x0E), (0x11, 0x01), (0x12, 0x07), (0x10, 0x17)][..]),
        (2, 0x2E, 0, &[(0x03, 0x0E), (0x11, 0x01), (0x12, 0x07), (0x3F, 0x19), (0x40, 0x18)][..]),
    ] {
        abbrev.extend([code, tag, children]);
        for &(at, form) in attrs {
            abbrev.extend([at, form]);
        }
        abbrev.extend([0, 0]);
    }
    abbrev.push(0);
    // The compile unit (C99 for the language, which debuggers know), then the functions.
    let mut info = vec![];
    put32(&mut info, 0);
    put16(&mut info, 4);
    put32(&mut info, 0);
    info.push(8);
    info.push(1);
    put32(&mut info, str_at("siq"));
    put16(&mut info, 0x0C);
    put32(&mut info, str_at(d.files.first().map(|s| s.as_str()).unwrap_or("")));
    put64(&mut info, base);
    put64(&mut info, len);
    put32(&mut info, 0);
    for f in &d.funcs {
        info.push(2);
        put32(&mut info, str_at(&f.name));
        put64(&mut info, base + f.start as u64);
        put64(&mut info, (f.end - f.start) as u64);
        // The frame base is the canonical frame address (DW_OP_call_frame_cfa).
        info.extend([1, 0x9C]);
    }
    info.push(0);
    let n = info.len() as u32 - 4;
    info[..4].copy_from_slice(&n.to_le_bytes());
    vec![(".debug_abbrev", abbrev), (".debug_info", info), (".debug_line", line_program(d, base, len)), (".debug_str", strs), (".debug_frame", frames(d, base, arm))]
}

/// The rows of the line table: (code offset, file + 1, line, end of the prologue), in order.
fn rows(d: &Debug, len: u32) -> Vec<(u32, u32, u32, bool)> {
    let mut out: Vec<(u32, u32, u32, bool)> = vec![];
    let mut k = 0;
    for (i, f) in d.funcs.iter().enumerate() {
        while k < d.lines.len() && d.lines[k].0 < f.start {
            k += 1;
        }
        let mut body = vec![];
        while k < d.lines.len() && d.lines[k].0 < f.end {
            body.push(d.lines[k]);
            k += 1;
        }
        // The prologue takes the body's first line; the body starts there again, marked as such.
        let first = body.iter().find(|r| r.2 != 0).map(|r| (r.1, r.2)).unwrap_or((0, 0));
        if f.body > f.start {
            out.push((f.start, first.0, first.1, false));
        }
        if body.first().is_none_or(|r| r.0 > f.body) {
            out.push((f.body, first.0, first.1, true));
        }
        for (j, &(at, file, line)) in body.iter().enumerate() {
            out.push((at, file, line, j == 0 && at == f.body));
        }
        // Code between functions (padding, then the runtime after the last one) has no line.
        let next = d.funcs.get(i + 1).map(|g| g.start).unwrap_or(len);
        if next > f.end {
            out.push((f.end, 0, 0, false));
        }
    }
    out
}

/// `.debug_line`: a version 4 header naming the program's files, then one sequence over the code.
fn line_program(d: &Debug, base: u64, len: u64) -> Vec<u8> {
    let mut o = vec![];
    put32(&mut o, 0);
    put16(&mut o, 4);
    put32(&mut o, 0);
    let header = o.len();
    // Minimum instruction length 1, one operation per instruction, rows are statements, line base
    // -5, line range 14, opcode base 13 and the operand counts of the standard opcodes.
    o.extend([1, 1, 1, 0xFB, 14, 13, 0, 1, 1, 1, 1, 0, 0, 0, 1, 0, 0, 1]);
    // No include directories; the files as named, in the current directory.
    o.push(0);
    for f in &d.files {
        o.extend(f.as_bytes());
        o.extend([0, 0, 0, 0]);
    }
    o.push(0);
    let header_len = (o.len() - header) as u32;
    o[6..10].copy_from_slice(&header_len.to_le_bytes());
    // DW_LNE_set_address
    o.extend([0, 9, 2]);
    put64(&mut o, base);
    let (mut addr, mut file, mut line) = (0u32, 1u32, 1i64);
    for (at, f, l, end) in rows(d, len as u32) {
        let f = f.max(1);
        if at > addr {
            o.push(2);
            uleb(&mut o, (at - addr) as u64);
            addr = at;
        }
        if f != file {
            o.push(4);
            uleb(&mut o, f as u64);
            file = f;
        }
        if l as i64 != line {
            o.push(3);
            sleb(&mut o, l as i64 - line);
            line = l as i64;
        }
        if end {
            o.push(10);
        }
        o.push(1);
    }
    if (len as u32) > addr {
        o.push(2);
        uleb(&mut o, len - addr as u64);
    }
    // DW_LNE_end_sequence
    o.extend([0, 1, 1]);
    let n = o.len() as u32 - 4;
    o[..4].copy_from_slice(&n.to_le_bytes());
    o
}

/// `.debug_frame`: a common entry (the return address at the canonical frame address minus 8, which
/// is rsp + 8 at the entry; AArch64: the address is x28 and the return address in x30), then each
/// function's prologue.
fn frames(d: &Debug, base: u64, arm: bool) -> Vec<u8> {
    let mut o = vec![];
    let entry = |o: &mut Vec<u8>, body: &[u8]| {
        let mut body = body.to_vec();
        while (body.len() + 4) % 8 != 0 {
            body.push(0); // DW_CFA_nop
        }
        put32(o, body.len() as u32);
        o.extend(body);
    };
    let mut cie = vec![];
    put32(&mut cie, 0xFFFF_FFFF);
    if arm {
        // Version 1, no augmentation, code alignment 4, data alignment -8, return address in x30;
        // DW_CFA_def_cfa x28, 0; DW_CFA_val_offset x28, 0 (the caller's x28 is the address);
        // DW_CFA_same_value x30 and sp (the real stack pointer, which the code leaves alone).
        cie.extend([1, 0, 4, 0x78, 30, 0x0C, 28, 0, 0x14, 28, 0, 0x08, 30, 0x08, 31]);
    } else {
        // Version 1, no augmentation, code alignment 1, data alignment -8, return address in register 16.
        cie.extend([1, 0, 1, 0x78, 16]);
        // DW_CFA_def_cfa rsp, 8; DW_CFA_offset rip, 8.
        cie.extend([0x0C, 7, 8, 0x90, 1]);
    }
    entry(&mut o, &cie);
    let unit = if arm { 4 } else { 1 };
    for f in &d.funcs {
        let mut fde = vec![];
        put32(&mut fde, 0);
        put64(&mut fde, base + f.start as u64);
        put64(&mut fde, (f.end - f.start) as u64);
        let mut at = f.start;
        for &(pos, step) in &f.steps {
            if pos > at {
                let delta = (pos - at) / unit;
                if delta < 64 {
                    fde.push(0x40 | delta as u8); // DW_CFA_advance_loc
                } else {
                    fde.push(4); // DW_CFA_advance_loc4
                    put32(&mut fde, delta);
                }
                at = pos;
            }
            match step {
                Step::Cfa(r, off) => {
                    fde.extend([0x0C, dwarf_reg(r, arm)]);
                    uleb(&mut fde, off as u64);
                }
                Step::Saved(r, off) => {
                    fde.push(0x80 | dwarf_reg(r, arm));
                    uleb(&mut fde, (off / 8) as u64);
                }
                Step::Ret(off) => {
                    fde.push(0x80 | 30);
                    uleb(&mut fde, (off / 8) as u64);
                }
                Step::Alloc(_) => {}
            }
        }
        entry(&mut o, &fde);
    }
    o
}
