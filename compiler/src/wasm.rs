//! `--target wasm`: SIR -> a WebAssembly 1.0 module for WASI preview 1 runtimes (wasmtime, wasmer,
//! node), mirrored step by step in `selfhost/src/wasm.sq` so that both compilers write the same bytes.
//!
//! - Every SIR value is a local of the function: integers, booleans, characters and addresses as
//!   i64 (canonical as natively: signed types sign-extended, unsigned ones zero-extended), floats as
//!   f64. Arithmetic traps where the native code does, with the same messages.
//! - Control flow: the blocks of a function are the arms of one `br_table` in a loop (block
//!   arguments are set on the edge, all read before any is written, so the moves are parallel).
//! - Memory is the native layout in linear memory: objects are `[rc | words]` of 8 bytes, strings
//!   `[rc | len | bytes]`, lists `[rc | len | cap | elements]`, closures `[rc | trampoline | capture
//!   drop | captures]` where the two functions are indices into the module's table; reference counts,
//!   drop functions and copy-on-write as in `codegen.rs`.
//! - The runtime (allocator, output, traps, string and list helpers, the WASI calls) is the text
//!   `compiler/std/wasm.wat`, assembled here (`assemble_runtime`) and by the Siqod compiler alike.
//! - A trap writes `error: message` to standard error and exits with status 101 (`proc_exit`).
//! - Not available: sockets, files, C functions, raw memory and `asm` (E0218).

use std::collections::HashMap;

use crate::sir::{BinOp, Const, Func, Inst, Program, Term, UnOp, Value, ValueDef};
use crate::tyctx::TyCtx;
use crate::types::{AdtId, AdtKind, FloatTy, IntTy, Ty, TyId};

const RUNTIME: &str = include_str!("../std/wasm.wat");

const I32: u8 = 0x7F;
const I64: u8 = 0x7E;
const F64: u8 = 0x7C;

/// Where the memo tables start; the program's static data follows them.
const MEMO_BASE: u32 = 2560;
/// The parts of a `concat` (at most `CONCAT_MAX`; more go through a block of their own).
const CONCAT_AT: u32 = 512;
const CONCAT_MAX: usize = 256;
/// The scheduler's word and the element `list_set` replaced.
const TASK_WORD: u32 = 144;
const SET_OLD: u32 = 152;

/// An unsigned LEB128 number.
fn uleb(out: &mut Vec<u8>, x: u64) {
    let mut x = x;
    loop {
        let b = (x & 0x7F) as u8;
        x >>= 7;
        if x == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

/// A signed LEB128 number.
fn sleb(out: &mut Vec<u8>, x: i64) {
    let mut x = x;
    loop {
        let b = (x & 0x7F) as u8;
        x >>= 7;
        if (x == 0 && b & 0x40 == 0) || (x == -1 && b & 0x40 != 0) {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn name_bytes(out: &mut Vec<u8>, s: &str) {
    uleb(out, s.len() as u64);
    out.extend_from_slice(s.as_bytes());
}

/// A section: its id, its size and its contents.
fn section(out: &mut Vec<u8>, id: u8, body: &[u8]) {
    out.push(id);
    uleb(out, body.len() as u64);
    out.extend_from_slice(body);
}

/// The class of a value: an integer type (held in an i64) or a float (f64); `None` for types the
/// module cannot hold.
#[derive(Clone, Copy, PartialEq)]
enum Class {
    Int(IntTy),
    Float,
}

fn class_of(cx: &TyCtx, t: TyId) -> Option<Class> {
    Some(match cx.get(t) {
        Ty::Int(i) => Class::Int(*i),
        Ty::Bool | Ty::Unit | Ty::Never => Class::Int(IntTy::U8),
        Ty::Str | Ty::Bytes | Ty::Adt(..) | Ty::Tuple(_) | Ty::Fn { .. } => Class::Int(IntTy::U64),
        Ty::Builtin(crate::types::Builtin::List, _) => Class::Int(IntTy::U64),
        Ty::Char => Class::Int(IntTy::U32),
        Ty::Float(_) => Class::Float,
        _ => return None,
    })
}

fn vtype(cx: &TyCtx, t: TyId) -> u8 {
    if class_of(cx, t) == Some(Class::Float) { F64 } else { I64 }
}

/// The result type of a function: a tuple with the `mut` parameters, or the declared result.
fn result_type(cx: &TyCtx, f: &Func) -> u8 {
    if f.mut_params.is_empty() { vtype(cx, f.ret) } else { I64 }
}

fn field_types(cx: &mut TyCtx, t: TyId) -> Vec<TyId> {
    match cx.get(t).clone() {
        Ty::Tuple(ts) => ts,
        Ty::Adt(id, args) => {
            let def = cx.adt(id).clone();
            let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
            match &def.kind {
                AdtKind::Struct(fs) => fs.iter().map(|f| cx.subst(f.ty, &map)).collect(),
                AdtKind::Enum(_) => vec![],
            }
        }
        _ => vec![],
    }
}

fn variant_types(cx: &mut TyCtx, t: TyId) -> Vec<Vec<TyId>> {
    let Ty::Adt(id, args) = cx.get(t).clone() else { return vec![] };
    let def = cx.adt(id).clone();
    let map: HashMap<String, TyId> = def.generics.iter().cloned().zip(args).collect();
    match &def.kind {
        AdtKind::Enum(vs) => vs.iter().map(|v| v.fields.iter().map(|f| cx.subst(f.ty, &map)).collect()).collect(),
        AdtKind::Struct(_) => vec![],
    }
}

/// The most fields a variant of `adt` has, when it is the frame of a function that waits (`coro`).
fn frame_fields(cx: &TyCtx, adt: AdtId) -> Option<usize> {
    let def = cx.adt(adt);
    match &def.kind {
        AdtKind::Enum(vs) if def.name.ends_with("$frame") => vs.iter().map(|v| v.fields.len()).max(),
        _ => None,
    }
}

/// 2^k as a float.
fn pow2(k: u32) -> f64 {
    let mut x = 1.0;
    for _ in 0..k {
        x *= 2.0;
    }
    x
}

// ------------------------------------------------------------ the module

/// A function defined by the module: its type, its local declarations and its code (with the final
/// `end`), and its name for the name section.
struct Defined {
    ty: u32,
    locals: Vec<u8>,
    code: Vec<u8>,
    name: String,
}

/// Work the code generator asked for: a drop function for a type, a closure's trampoline and the
/// release of its captures.
enum Pending {
    Drop(TyId, u32),
    Thunk(usize, u32, u32, u32),
}

struct Module {
    types: Vec<(Vec<u8>, Vec<u8>)>,
    /// (module, field, type) of each import.
    imports: Vec<(String, String, u32)>,
    import_names: Vec<String>,
    /// Defined functions in index order (after the imports); `None` until written.
    funcs: Vec<Option<Defined>>,
    /// Function indices of the table, which closures call through.
    table: Vec<u32>,
    /// The static data from `data_base`: strings and payload-less variants.
    data: Vec<u8>,
    data_base: u32,
    strings: HashMap<String, u32>,
    units: HashMap<u32, u32>,
    /// Runtime functions by name (indices).
    rt: HashMap<String, u32>,
    drops: HashMap<TyId, u32>,
    thunks: HashMap<usize, (u32, u32)>,
    pending: Vec<Pending>,
    memo: Vec<(String, u32)>,
}

impl Module {
    fn type_index(&mut self, params: &[u8], results: &[u8]) -> u32 {
        if let Some(k) = self.types.iter().position(|(p, r)| p == params && r == results) {
            return k as u32;
        }
        self.types.push((params.to_vec(), results.to_vec()));
        self.types.len() as u32 - 1
    }

    /// A function index for a body written later.
    fn reserve(&mut self) -> u32 {
        self.funcs.push(None);
        (self.imports.len() + self.funcs.len() - 1) as u32
    }

    fn define(&mut self, index: u32, d: Defined) {
        let k = index as usize - self.imports.len();
        self.funcs[k] = Some(d);
    }

    /// The address of a static string object `[-1 | len | bytes]`.
    fn string(&mut self, s: &str) -> u32 {
        if let Some(&a) = self.strings.get(s) {
            return a;
        }
        self.align8();
        let at = self.data_base + self.data.len() as u32;
        self.data.extend_from_slice(&(-1i64).to_le_bytes());
        self.data.extend_from_slice(&(s.len() as i64).to_le_bytes());
        self.data.extend_from_slice(s.as_bytes());
        self.strings.insert(s.to_string(), at);
        at
    }

    /// The static object `[-1 | tag]` of a payload-less variant of an enum with payloads.
    fn unit_variant(&mut self, tag: u32) -> u32 {
        if let Some(&a) = self.units.get(&tag) {
            return a;
        }
        self.align8();
        let at = self.data_base + self.data.len() as u32;
        self.data.extend_from_slice(&(-1i64).to_le_bytes());
        self.data.extend_from_slice(&(tag as i64).to_le_bytes());
        self.units.insert(tag, at);
        at
    }

    fn align8(&mut self) {
        while self.data.len() % 8 != 0 {
            self.data.push(0);
        }
    }

    fn rt(&self, name: &str) -> u32 {
        self.rt[name]
    }

    /// The drop function of heap type `t` (written later).
    fn drop_fn(&mut self, t: TyId) -> u32 {
        if let Some(&k) = self.drops.get(&t) {
            return k;
        }
        let k = self.reserve();
        self.drops.insert(t, k);
        self.pending.push(Pending::Drop(t, k));
        k
    }

    /// Table indices of the trampoline and the capture release of closure function `fid` with `n`
    /// captures.
    fn thunk(&mut self, fid: usize, n: u32) -> (u32, u32) {
        if let Some(&t) = self.thunks.get(&fid) {
            return t;
        }
        let (tramp, caps) = (self.reserve(), self.reserve());
        let at = self.table.len() as u32;
        self.table.push(tramp);
        self.table.push(caps);
        self.thunks.insert(fid, (at, at + 1));
        self.pending.push(Pending::Thunk(fid, n, tramp, caps));
        (at, at + 1)
    }
}

// ------------------------------------------------------------ the runtime text

/// The tokens of the runtime text: `(`, `)`, words and strings (kept with their quotes).
fn tokens(text: &str) -> Vec<String> {
    let b = text.as_bytes();
    let mut out = vec![];
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c == b';' && i + 1 < b.len() && b[i + 1] == b';' {
            while i < b.len() && b[i] != b'\n' {
                i += 1;
            }
        } else if c == b'(' || c == b')' {
            out.push((c as char).to_string());
            i += 1;
        } else if c == b'"' {
            let start = i;
            i += 1;
            while i < b.len() && b[i] != b'"' {
                if b[i] == b'\\' {
                    i += 1;
                }
                i += 1;
            }
            i += 1;
            out.push(text[start..i].to_string());
        } else if c == b' ' || c == b'\n' || c == b'\r' || c == b'\t' {
            i += 1;
        } else {
            let start = i;
            while i < b.len() && !matches!(b[i], b' ' | b'\n' | b'\r' | b'\t' | b'(' | b')') {
                i += 1;
            }
            out.push(text[start..i].to_string());
        }
    }
    out
}

/// The text of a string token, its escapes (`\n`, `\"`, `\\`) resolved.
fn unquote(tok: &str) -> String {
    let b = tok.as_bytes();
    let mut out = String::new();
    let mut i = 1;
    while i + 1 < b.len() {
        if b[i] == b'\\' {
            i += 1;
            out.push(if b[i] == b'n' { '\n' } else { b[i] as char });
        } else {
            out.push(b[i] as char);
        }
        i += 1;
    }
    out
}

fn val_type(name: &str) -> u8 {
    match name {
        "i32" => I32,
        "f64" => F64,
        _ => I64,
    }
}

/// Opcode of an instruction without immediates, or of a memory access (with its natural alignment);
/// -1 when it is neither.
fn opcode(name: &str) -> (i32, i32) {
    let plain = match name {
        "unreachable" => 0x00,
        "nop" => 0x01,
        "else" => 0x05,
        "end" => 0x0B,
        "return" => 0x0F,
        "drop" => 0x1A,
        "select" => 0x1B,
        "i32.eqz" => 0x45,
        "i32.eq" => 0x46,
        "i32.ne" => 0x47,
        "i32.lt_s" => 0x48,
        "i32.lt_u" => 0x49,
        "i32.gt_s" => 0x4A,
        "i32.gt_u" => 0x4B,
        "i32.le_s" => 0x4C,
        "i32.le_u" => 0x4D,
        "i32.ge_s" => 0x4E,
        "i32.ge_u" => 0x4F,
        "i64.eqz" => 0x50,
        "i64.eq" => 0x51,
        "i64.ne" => 0x52,
        "i64.lt_s" => 0x53,
        "i64.lt_u" => 0x54,
        "i64.gt_s" => 0x55,
        "i64.gt_u" => 0x56,
        "i64.le_s" => 0x57,
        "i64.le_u" => 0x58,
        "i64.ge_s" => 0x59,
        "i64.ge_u" => 0x5A,
        "f64.eq" => 0x61,
        "f64.ne" => 0x62,
        "f64.lt" => 0x63,
        "f64.gt" => 0x64,
        "f64.le" => 0x65,
        "f64.ge" => 0x66,
        "i32.add" => 0x6A,
        "i32.sub" => 0x6B,
        "i32.mul" => 0x6C,
        "i32.div_s" => 0x6D,
        "i32.div_u" => 0x6E,
        "i32.rem_s" => 0x6F,
        "i32.rem_u" => 0x70,
        "i32.and" => 0x71,
        "i32.or" => 0x72,
        "i32.xor" => 0x73,
        "i32.shl" => 0x74,
        "i32.shr_s" => 0x75,
        "i32.shr_u" => 0x76,
        "i64.add" => 0x7C,
        "i64.sub" => 0x7D,
        "i64.mul" => 0x7E,
        "i64.div_s" => 0x7F,
        "i64.div_u" => 0x80,
        "i64.rem_s" => 0x81,
        "i64.rem_u" => 0x82,
        "i64.and" => 0x83,
        "i64.or" => 0x84,
        "i64.xor" => 0x85,
        "i64.shl" => 0x86,
        "i64.shr_s" => 0x87,
        "i64.shr_u" => 0x88,
        "f64.neg" => 0x9A,
        "f64.trunc" => 0x9D,
        "f64.sqrt" => 0x9F,
        "f64.add" => 0xA0,
        "f64.sub" => 0xA1,
        "f64.mul" => 0xA2,
        "f64.div" => 0xA3,
        "i32.wrap_i64" => 0xA7,
        "i64.extend_i32_s" => 0xAC,
        "i64.extend_i32_u" => 0xAD,
        "i64.trunc_f64_s" => 0xB0,
        "i64.trunc_f64_u" => 0xB1,
        "f32.demote_f64" => 0xB6,
        "f64.convert_i64_s" => 0xB9,
        "f64.convert_i64_u" => 0xBA,
        "f64.promote_f32" => 0xBB,
        "i32.reinterpret_f32" => 0xBC,
        "i64.reinterpret_f64" => 0xBD,
        "f64.reinterpret_i64" => 0xBF,
        _ => -1,
    };
    if plain >= 0 {
        return (plain, -1);
    }
    match name {
        "i32.load" => (0x28, 2),
        "i64.load" => (0x29, 3),
        "f64.load" => (0x2B, 3),
        "i32.load8_u" => (0x2D, 0),
        "i64.load8_u" => (0x31, 0),
        "i32.store" => (0x36, 2),
        "i64.store" => (0x37, 3),
        "f64.store" => (0x39, 3),
        "i32.store8" => (0x3A, 0),
        "i64.store8" => (0x3C, 0),
        _ => (-1, -1),
    }
}

/// Assemble the runtime text into `m`: its imports and functions, in order, from index 0.
fn assemble_runtime(m: &mut Module, text: &str) -> Result<(), String> {
    let toks = tokens(text);
    // The names first: calls may go forward. Imports come first in the index space.
    let mut k = 0;
    let mut funcs: Vec<String> = vec![];
    while k < toks.len() {
        if toks[k] == "(" && toks[k + 1] == "import" {
            m.import_names.push(toks[k + 6].clone());
            let mut params = vec![];
            let mut results = vec![];
            let mut j = k + 7;
            while toks[j] == "(" {
                let kind = toks[j + 1].clone();
                j += 2;
                while toks[j] != ")" {
                    if kind == "param" {
                        params.push(val_type(&toks[j]));
                    } else {
                        results.push(val_type(&toks[j]));
                    }
                    j += 1;
                }
                j += 1;
            }
            let ty = m.type_index(&params, &results);
            let (module, field) = (unquote(&toks[k + 2]), unquote(&toks[k + 3]));
            m.imports.push((module, field, ty));
            k = j + 2;
        } else if toks[k] == "(" && toks[k + 1] == "func" {
            funcs.push(toks[k + 2][1..].to_string());
            k = skip_form(&toks, k);
        } else {
            return Err(format!("wasm runtime: unexpected `{}`", toks[k]));
        }
    }
    for (i, n) in m.import_names.clone().iter().enumerate() {
        m.rt.insert(n[1..].to_string(), i as u32);
    }
    for (i, n) in funcs.iter().enumerate() {
        m.rt.insert(n.clone(), (m.imports.len() + i) as u32);
    }
    let mut k = 0;
    while k < toks.len() {
        if toks[k + 1] == "import" {
            k = skip_form(&toks, k);
            continue;
        }
        let end = skip_form(&toks, k);
        let index = m.reserve();
        let d = assemble_func(m, &toks[k..end])?;
        m.define(index, d);
        k = end;
    }
    Ok(())
}

/// The token after the form that starts at `k` (a `(`).
fn skip_form(toks: &[String], k: usize) -> usize {
    let mut depth = 0;
    let mut j = k;
    loop {
        if toks[j] == "(" {
            depth += 1;
        } else if toks[j] == ")" {
            depth -= 1;
            if depth == 0 {
                return j + 1;
            }
        }
        j += 1;
    }
}

fn assemble_func(m: &mut Module, toks: &[String]) -> Result<Defined, String> {
    let name = toks[2][1..].to_string();
    let mut locals: Vec<String> = vec![];
    let mut params = vec![];
    let mut results = vec![];
    let mut decl: Vec<u8> = vec![];
    let mut j = 3;
    while toks[j] == "(" {
        let kind = toks[j + 1].as_str();
        if kind == "result" {
            results.push(val_type(&toks[j + 2]));
        } else {
            locals.push(toks[j + 2].clone());
            if kind == "param" {
                params.push(val_type(&toks[j + 3]));
            } else {
                decl.push(val_type(&toks[j + 3]));
            }
        }
        j = skip_form(toks, j);
    }
    let ty = m.type_index(&params, &results);
    let mut code = vec![];
    let mut labels: Vec<String> = vec![];
    let last = toks.len() - 1;
    while j < last {
        let w = toks[j].clone();
        j += 1;
        if w == "block" || w == "loop" || w == "if" {
            code.push(match w.as_str() {
                "block" => 0x02,
                "loop" => 0x03,
                _ => 0x04,
            });
            let mut label = String::new();
            if j < last && toks[j].starts_with('$') {
                label = toks[j].clone();
                j += 1;
            }
            if toks[j] == "(" {
                code.push(val_type(&toks[j + 2]));
                j += 4;
            } else {
                code.push(0x40);
            }
            labels.push(label);
        } else if w == "end" {
            code.push(0x0B);
            labels.pop();
        } else if w == "br" || w == "br_if" {
            code.push(if w == "br" { 0x0C } else { 0x0D });
            let target = &toks[j];
            j += 1;
            let depth = labels.iter().rev().position(|l| l == target).ok_or_else(|| format!("wasm runtime: {name}: no label {target}"))?;
            uleb(&mut code, depth as u64);
        } else if w == "local.get" || w == "local.set" || w == "local.tee" {
            code.push(match w.as_str() {
                "local.get" => 0x20,
                "local.set" => 0x21,
                _ => 0x22,
            });
            let k = locals.iter().position(|l| *l == toks[j]).ok_or_else(|| format!("wasm runtime: {name}: no local {}", toks[j]))?;
            j += 1;
            uleb(&mut code, k as u64);
        } else if w == "call" {
            code.push(0x10);
            let callee = &toks[j][1..];
            let k = *m.rt.get(callee).ok_or_else(|| format!("wasm runtime: {name}: no function {callee}"))?;
            j += 1;
            uleb(&mut code, k as u64);
        } else if w == "i32.const" || w == "i64.const" {
            code.push(if w == "i32.const" { 0x41 } else { 0x42 });
            let x: i64 = toks[j].parse().map_err(|_| format!("wasm runtime: {name}: bad number {}", toks[j]))?;
            j += 1;
            sleb(&mut code, x);
        } else if w == "str" {
            let a = m.string(&unquote(&toks[j]));
            j += 1;
            code.push(0x42);
            sleb(&mut code, a as i64);
        } else if w == "memory.grow" {
            code.push(0x40);
            code.push(0x00);
        } else {
            let (op, align) = opcode(&w);
            if op < 0 {
                return Err(format!("wasm runtime: {name}: unknown instruction `{w}`"));
            }
            code.push(op as u8);
            if align >= 0 {
                let mut offset = 0;
                if toks[j].starts_with("offset=") {
                    offset = toks[j][7..].parse().map_err(|_| format!("wasm runtime: {name}: bad offset"))?;
                    j += 1;
                }
                uleb(&mut code, align as u64);
                uleb(&mut code, offset);
            }
        }
    }
    code.push(0x0B);
    Ok(Defined { ty, locals: group_locals(&decl), code, name })
}

/// Local declarations: runs of one type, as (count, type).
fn group_locals(types: &[u8]) -> Vec<u8> {
    let mut groups: Vec<(u32, u8)> = vec![];
    for &t in types {
        match groups.last_mut() {
            Some((n, g)) if *g == t => *n += 1,
            _ => groups.push((1, t)),
        }
    }
    let mut out = vec![];
    uleb(&mut out, groups.len() as u64);
    for (n, t) in groups {
        uleb(&mut out, n as u64);
        out.push(t);
    }
    out
}

// ------------------------------------------------------------ checks

/// What the module cannot have, for E0218: a library facility, or `None` when `name` is fine.
fn unavailable_builtin(name: &str) -> Option<&'static str> {
    if name.starts_with("net.") {
        Some("`std.net` (sockets, and `std.http` and `std.tls` over them)")
    } else if name.starts_with("fs.") {
        Some("`std.fs` (files)")
    } else if name.starts_with("Ptr.") || name == "Str.to_c" || name == "Str.from_c" {
        Some("raw memory (`Ptr`)")
    } else {
        None
    }
}

fn unavailable(what: &str) -> String {
    format!("error[E0218]: {what} is not available on `--target wasm` (see `siq explain E0218`)")
}

fn builtin_supported(name: &str) -> bool {
    matches!(
        name,
        "io.print"
            | "io.eprint"
            | "list"
            | "List.with_capacity"
            | "List.zeros"
            | "len"
            | "List.len"
            | "List.is_empty"
            | "Str.len"
            | "Str.byte_len"
            | "Bytes.len"
            | "index"
            | "index_unchecked"
            | "List.push"
            | "List.insert"
            | "List.remove"
            | "List.set"
            | "concat"
            | "show"
            | "eq"
            | "cmp"
            | "panic"
            | "env.args"
            | "env.sys_get"
            | "time.sys_monotonic"
            | "time.sys_wall"
            | "time.sys_sleep"
            | "task.sys_now"
            | "task.sys_pause"
            | "List.sum"
            | "List.sum_from"
            | "task.sys_global"
            | "task.sys_set_global"
            | "task.sys_box"
            | "task.sys_unbox"
            | "task.sys_try_step"
            | "task.sys_poll"
            | "task.sys_fail"
            | "task.sys_rethrow"
            | "Float.from_bits"
            | "Float.bits"
            | "F32.bits"
            | "memo.load"
            | "memo.store"
            | "Str.byte_at"
            | "Bytes.byte_at"
            | "Char.code"
            | "Char.from_code_unchecked"
            | "Str.byte_slice"
            | "Bytes.slice"
            | "Bytes.of"
            | "Str.to_bytes"
            | "Bytes.text_unchecked"
            | "Str.join_all"
            | "Bytes.join_all"
            | "slice"
            | "math.sqrt"
    ) || name.ends_with(".to")
        || name.starts_with("memo.table.")
        || name.ends_with(".wrap_add")
        || name.ends_with(".wrap_sub")
        || name.ends_with(".wrap_mul")
}

/// The first thing of `f` the module cannot do: (E0218, the message) or (a plain error).
fn check(cx: &TyCtx, f: &Func) -> Option<(bool, String)> {
    for v in &f.values {
        if matches!(cx.get(v.ty), Ty::Builtin(crate::types::Builtin::Vec, _)) {
            return Some((true, unavailable("SIMD vectors (`U8x16`, `I32x4`, `I64x2`, `F32x4`, `F64x2`)")));
        }
        if let ValueDef::Inst(i) = &v.def {
            match i {
                Inst::CallExtern(..) => return Some((true, unavailable("C functions (`extern \"c\"`)"))),
                Inst::Asm(..) => return Some((true, unavailable("`asm`"))),
                Inst::Builtin(n, _) => {
                    if let Some(what) = unavailable_builtin(n) {
                        return Some((true, unavailable(what)));
                    }
                    if !builtin_supported(n) {
                        return Some((false, format!("{}: `builtin {n}` is not supported on `--target wasm`", f.name)));
                    }
                }
                _ => {}
            }
        }
        if class_of(cx, v.ty).is_none() {
            return Some((false, format!("{}: a value of type `{}` cannot be held on `--target wasm`", f.name, cx.show(v.ty))));
        }
    }
    None
}

/// Functions reachable from `root` through direct calls and closures.
fn reachable(prog: &Program, root: usize) -> Vec<usize> {
    let mut seen = vec![false; prog.funcs.len()];
    let mut stack = vec![root];
    while let Some(i) = stack.pop() {
        if seen[i] {
            continue;
        }
        seen[i] = true;
        for v in &prog.funcs[i].values {
            if let ValueDef::Inst(Inst::Call(f, _) | Inst::Closure(f, _)) = &v.def {
                stack.push(f.0 as usize);
            }
        }
    }
    (0..prog.funcs.len()).filter(|&i| seen[i]).collect()
}

// ------------------------------------------------------------ the module of a program

/// The module of `prog`: `_start` runs `main` (and with `check_leaks` exits with 102 when objects are
/// still alive).
pub fn module(prog: &Program, cx: &mut TyCtx, check_leaks: bool) -> Result<Vec<u8>, Vec<String>> {
    let Some(main) = prog.main else { return Err(vec!["the program has no `fn main`".into()]) };
    let needed = reachable(prog, main.0 as usize);
    let mut errs = vec![];
    for &i in &needed {
        if let Some((code, e)) = check(cx, &prog.funcs[i]) {
            if code {
                return Err(vec![e]);
            }
            errs.push(e);
        }
    }
    if !errs.is_empty() {
        return Err(errs);
    }
    // The memo tables, in the order of their first appearance.
    let mut memo: Vec<(String, u32)> = vec![];
    let mut memo_bytes = 0;
    for &i in &needed {
        for v in &prog.funcs[i].values {
            if let ValueDef::Inst(Inst::Builtin(n, _)) = &v.def
                && n.starts_with("memo.table.")
                && !memo.iter().any(|(x, _)| x == n)
            {
                let bytes: u32 = n.rsplit('.').next().and_then(|x| x.parse().ok()).unwrap_or(0);
                memo.push((n.clone(), MEMO_BASE + memo_bytes));
                memo_bytes += bytes.div_ceil(64) * 64;
            }
        }
    }
    let mut m = Module {
        types: vec![],
        imports: vec![],
        import_names: vec![],
        funcs: vec![],
        table: vec![],
        data: vec![],
        data_base: MEMO_BASE + memo_bytes,
        strings: HashMap::new(),
        units: HashMap::new(),
        rt: HashMap::new(),
        drops: HashMap::new(),
        thunks: HashMap::new(),
        pending: vec![],
        memo,
    };
    assemble_runtime(&mut m, RUNTIME).map_err(|e| vec![e])?;
    let mut index = vec![u32::MAX; prog.funcs.len()];
    for &i in &needed {
        index[i] = m.reserve();
    }
    let start = m.reserve();
    for &i in &needed {
        let f = &prog.funcs[i];
        let d = gen_function(&mut m, cx, prog, f, &index);
        m.define(index[i], d);
    }
    // `_start`.
    let mut code = vec![0x10];
    uleb(&mut code, index[main.0 as usize] as u64);
    code.push(0x1A);
    if check_leaks {
        code.push(0x10);
        uleb(&mut code, m.rt("leaks") as u64);
    }
    code.push(0x0B);
    let ty = m.type_index(&[], &[]);
    m.define(start, Defined { ty, locals: group_locals(&[]), code, name: "_start".into() });
    // What the functions asked for, in the order of their indices.
    let mut done = 0;
    while done < m.pending.len() {
        match m.pending[done] {
            Pending::Drop(t, k) => {
                let d = gen_drop(&mut m, cx, t);
                m.define(k, d);
            }
            Pending::Thunk(fid, n, tramp, caps) => {
                let (dt, dc) = gen_thunk(&mut m, cx, &prog.funcs[fid], fid, n, &index);
                m.define(tramp, dt);
                m.define(caps, dc);
            }
        }
        done += 1;
    }
    Ok(write_module(&m, start))
}

fn write_module(m: &Module, start: u32) -> Vec<u8> {
    let mut out = vec![0x00, 0x61, 0x73, 0x6D, 0x01, 0x00, 0x00, 0x00];
    let mut s = vec![];
    uleb(&mut s, m.types.len() as u64);
    for (p, r) in &m.types {
        s.push(0x60);
        uleb(&mut s, p.len() as u64);
        s.extend_from_slice(p);
        uleb(&mut s, r.len() as u64);
        s.extend_from_slice(r);
    }
    section(&mut out, 1, &s);
    let mut s = vec![];
    uleb(&mut s, m.imports.len() as u64);
    for (module, field, ty) in &m.imports {
        name_bytes(&mut s, module);
        name_bytes(&mut s, field);
        s.push(0x00);
        uleb(&mut s, *ty as u64);
    }
    section(&mut out, 2, &s);
    let mut s = vec![];
    uleb(&mut s, m.funcs.len() as u64);
    for f in &m.funcs {
        uleb(&mut s, f.as_ref().unwrap().ty as u64);
    }
    section(&mut out, 3, &s);
    // The table of closure functions.
    let mut s = vec![1, 0x70, 0x00];
    uleb(&mut s, m.table.len() as u64);
    section(&mut out, 4, &s);
    // Memory: the static data, then the heap grows.
    let end = m.data_base as usize + m.data.len();
    let mut s = vec![1, 0x00];
    uleb(&mut s, end.div_ceil(65536) as u64);
    section(&mut out, 5, &s);
    let mut s = vec![2];
    name_bytes(&mut s, "memory");
    s.push(0x02);
    s.push(0x00);
    name_bytes(&mut s, "_start");
    s.push(0x00);
    uleb(&mut s, start as u64);
    section(&mut out, 7, &s);
    if !m.table.is_empty() {
        let mut s = vec![1, 0x00, 0x41, 0x00, 0x0B];
        uleb(&mut s, m.table.len() as u64);
        for &k in &m.table {
            uleb(&mut s, k as u64);
        }
        section(&mut out, 9, &s);
    }
    let mut s = vec![];
    uleb(&mut s, m.funcs.len() as u64);
    for f in &m.funcs {
        let f = f.as_ref().unwrap();
        uleb(&mut s, (f.locals.len() + f.code.len()) as u64);
        s.extend_from_slice(&f.locals);
        s.extend_from_slice(&f.code);
    }
    section(&mut out, 10, &s);
    let mut s = vec![1, 0x00, 0x41];
    sleb(&mut s, m.data_base as i64);
    s.push(0x0B);
    uleb(&mut s, m.data.len() as u64);
    s.extend_from_slice(&m.data);
    section(&mut out, 11, &s);
    // Function names, for the traces of the runtime that runs the module.
    let mut names = vec![];
    let total = m.imports.len() + m.funcs.len();
    uleb(&mut names, total as u64);
    for (k, n) in m.import_names.iter().enumerate() {
        uleb(&mut names, k as u64);
        name_bytes(&mut names, &n[1..]);
    }
    for (k, f) in m.funcs.iter().enumerate() {
        uleb(&mut names, (m.imports.len() + k) as u64);
        name_bytes(&mut names, &f.as_ref().unwrap().name);
    }
    let mut s = vec![];
    name_bytes(&mut s, "name");
    s.push(1);
    uleb(&mut s, names.len() as u64);
    s.extend_from_slice(&names);
    section(&mut out, 0, &s);
    out
}

// ------------------------------------------------------------ functions

struct Gen<'a> {
    m: &'a mut Module,
    cx: &'a mut TyCtx,
    prog: &'a Program,
    f: &'a Func,
    index: &'a [u32],
    code: Vec<u8>,
    /// The local of each value.
    local: Vec<u32>,
    /// The program counter of the dispatch loop and the scratch locals: i32, i64, i64.
    pc: u32,
    s32: u32,
    t64: u32,
    u64: u32,
    /// The block being written; dispatch loop: the `if`s open inside it.
    cur: usize,
    depth: u32,
    /// Structured code: the labels around the code being written, innermost last (kind 0 a loop headed
    /// by the block, 1 a block the block follows, 2 an `if`), and the shape of the graph.
    ctx: Vec<(u8, usize)>,
    sh: Option<Shape>,
}

/// The shape of a reducible control-flow graph, for structured code (Ramsey, "Beyond Relooper",
/// 2022): reverse postorder numbers, the children of each block in the dominator tree (in that order),
/// loop headers (targets of back edges) and merge blocks (two or more forward edges). `None` when a back
/// edge enters a loop that does not dominate it (the code of `coro` resumes inside loops).
struct Shape {
    num: Vec<usize>,
    children: Vec<Vec<usize>>,
    header: Vec<bool>,
    merge: Vec<bool>,
}

fn shape(f: &Func) -> Option<Shape> {
    let n = f.blocks.len();
    let order = f.rpo();
    let mut num = vec![usize::MAX; n];
    for (k, b) in order.iter().enumerate() {
        num[b.0 as usize] = k;
    }
    let idom = f.idoms();
    let mut header = vec![false; n];
    let mut forward = vec![0; n];
    for &b in &order {
        let b = b.0 as usize;
        let succ = f.blocks[b].term.as_ref().map(|t| t.successors()).unwrap_or_default();
        for s in succ {
            let s = s.0 as usize;
            if num[s] <= num[b] {
                // A back edge: its target must dominate its source.
                let mut d = b;
                while d != s {
                    match idom[d] {
                        Some(p) if p.0 as usize != d => d = p.0 as usize,
                        _ => return None,
                    }
                }
                header[s] = true;
            } else {
                forward[s] += 1;
            }
        }
    }
    let mut children = vec![vec![]; n];
    for &b in &order {
        let b = b.0 as usize;
        if let Some(p) = idom[b]
            && p.0 as usize != b
        {
            children[p.0 as usize].push(b);
        }
    }
    let merge = forward.iter().map(|&k| k >= 2).collect();
    Some(Shape { num, children, header, merge })
}

fn gen_function(m: &mut Module, cx: &mut TyCtx, prog: &Program, f: &Func, index: &[u32]) -> Defined {
    let nparams = f.params.len();
    let mut local = vec![0u32; f.values.len()];
    let mut types: Vec<u8> = vec![];
    for (k, v) in f.values.iter().enumerate() {
        match v.def {
            ValueDef::Param(b, i) if b.0 == 0 => local[k] = i,
            _ => {
                local[k] = (nparams + types.len()) as u32;
                types.push(vtype(cx, v.ty));
            }
        }
    }
    let pc = (nparams + types.len()) as u32;
    types.push(I32);
    types.push(I32);
    types.push(I64);
    types.push(I64);
    let params: Vec<u8> = f.params.iter().map(|t| vtype(cx, *t)).collect();
    let ty = m.type_index(&params, &[result_type(cx, f)]);
    let sh = shape(f);
    let mut g = Gen { m, cx, prog, f, index, code: vec![], local, pc, s32: pc + 1, t64: pc + 2, u64: pc + 3, cur: 0, depth: 0, ctx: vec![], sh: None };
    let n = f.blocks.len();
    match sh {
        Some(sh) => {
            g.sh = Some(sh);
            g.tree(0);
        }
        None => {
            // loop { block_{n-1} { ... block_0 { br_table pc } code_0 } ... code_{n-1} }
            g.code.push(0x03);
            g.code.push(0x40);
            for _ in 0..n {
                g.code.push(0x02);
                g.code.push(0x40);
            }
            g.op(0x20);
            uleb(&mut g.code, pc as u64);
            g.op(0x0E);
            uleb(&mut g.code, n as u64);
            for k in 0..n {
                uleb(&mut g.code, k as u64);
            }
            uleb(&mut g.code, (n - 1) as u64);
            for b in 0..n {
                g.op(0x0B);
                g.depth = 0;
                g.block(b);
            }
            g.op(0x0B);
        }
    }
    g.op(0x00);
    g.op(0x0B);
    Defined { ty, locals: group_locals(&types), code: g.code, name: f.name.clone() }
}

impl<'a> Gen<'a> {
    fn op(&mut self, b: u8) {
        self.code.push(b);
    }

    fn get(&mut self, v: Value) {
        self.op(0x20);
        uleb(&mut self.code, self.local[v.0 as usize] as u64);
    }

    fn set(&mut self, v: Value) {
        self.op(0x21);
        uleb(&mut self.code, self.local[v.0 as usize] as u64);
    }

    fn get_local(&mut self, k: u32) {
        self.op(0x20);
        uleb(&mut self.code, k as u64);
    }

    fn set_local(&mut self, k: u32) {
        self.op(0x21);
        uleb(&mut self.code, k as u64);
    }

    fn tee_local(&mut self, k: u32) {
        self.op(0x22);
        uleb(&mut self.code, k as u64);
    }

    fn i64c(&mut self, x: i64) {
        self.op(0x42);
        sleb(&mut self.code, x);
    }

    fn i32c(&mut self, x: i64) {
        self.op(0x41);
        sleb(&mut self.code, x);
    }

    fn f64c(&mut self, x: f64) {
        self.op(0x44);
        self.code.extend_from_slice(&x.to_bits().to_le_bytes());
    }

    fn call(&mut self, k: u32) {
        self.op(0x10);
        uleb(&mut self.code, k as u64);
    }

    fn call_rt(&mut self, name: &str) {
        let k = self.m.rt(name);
        self.call(k);
    }

    /// A memory access: opcode, alignment, offset.
    fn mem(&mut self, op: u8, align: u8, off: u32) {
        self.op(op);
        self.op(align);
        uleb(&mut self.code, off as u64);
    }

    /// The address in `v` as an i32.
    fn addr(&mut self, v: Value) {
        self.get(v);
        self.op(0xA7);
    }

    /// After `get(v)`: the value as type `want` when its own class differs (a value of type `Never`
    /// where a float is expected, or the reverse; such code never runs).
    fn coerce(&mut self, v: Value, want: u8) {
        let have = vtype(self.cx, self.f.ty(v));
        if have != want {
            self.op(if have == F64 { 0xBD } else { 0xBF });
        }
    }

    fn is_float(&self, v: Value) -> bool {
        class_of(self.cx, self.f.ty(v)) == Some(Class::Float)
    }

    fn is_heap(&self, t: TyId) -> bool {
        crate::rc::is_heap(self.cx, t)
    }

    fn int_ty(&self, v: Value) -> IntTy {
        match class_of(self.cx, self.f.ty(v)) {
            Some(Class::Int(t)) => t,
            _ => IntTy::U64,
        }
    }

    /// `if; trap msg; end` on the i32 condition on the stack.
    fn trap_if(&mut self, msg: &str) {
        self.op(0x04);
        self.op(0x40);
        self.trap(msg);
        self.op(0x0B);
    }

    fn trap(&mut self, msg: &str) {
        let a = self.m.string(msg);
        self.i64c(a as i64);
        self.call_rt("trap");
        self.op(0x00);
    }

    /// `v = [obj + off]` of the value's class.
    fn load_into(&mut self, v: Value, obj: Value, off: u32) {
        self.addr(obj);
        if self.is_float(v) {
            self.mem(0x2B, 3, off);
        } else {
            self.mem(0x29, 3, off);
        }
        self.set(v);
    }

    /// `[obj + off] = x`.
    fn store_at(&mut self, obj: Value, off: u32, x: Value) {
        self.addr(obj);
        self.get(x);
        if self.is_float(x) {
            self.mem(0x39, 3, off);
        } else {
            self.mem(0x37, 3, off);
        }
    }

    /// One more reference to the object in `v`.
    fn dup(&mut self, v: Value) {
        self.addr(v);
        self.tee_local(self.s32);
        self.mem(0x29, 3, 0);
        self.tee_local(self.t64);
        self.i64c(0);
        self.op(0x59);
        self.op(0x04);
        self.op(0x40);
        self.get_local(self.s32);
        self.get_local(self.t64);
        self.i64c(1);
        self.op(0x7C);
        self.mem(0x37, 3, 0);
        self.op(0x0B);
    }

    /// One reference less to the object in `x` of type `t`: the last one (or an immortal object) goes
    /// through the drop function.
    fn release(&mut self, x: Value, t: TyId) {
        let d = self.m.drop_fn(t);
        self.addr(x);
        self.tee_local(self.s32);
        self.mem(0x29, 3, 0);
        self.tee_local(self.t64);
        self.i64c(1);
        self.op(0x55);
        self.op(0x04);
        self.op(0x40);
        self.get_local(self.s32);
        self.get_local(self.t64);
        self.i64c(1);
        self.op(0x7D);
        self.mem(0x37, 3, 0);
        self.op(0x05);
        self.get(x);
        self.call(d);
        self.op(0x0B);
    }

    /// Value `v` holds a new object of `size` bytes with a count of 1.
    fn alloc(&mut self, v: Value, size: u32) {
        self.i64c(size as i64);
        self.call_rt("alloc_obj");
        self.set(v);
    }

    /// The code of block `x` and of the blocks it dominates.
    fn tree(&mut self, x: usize) {
        let sh = self.sh.as_ref().unwrap();
        let merges: Vec<usize> = sh.children[x].iter().copied().filter(|&c| sh.merge[c]).collect();
        if sh.header[x] {
            self.op(0x03);
            self.op(0x40);
            self.ctx.push((0, x));
            self.within(x, &merges);
            self.ctx.pop();
            self.op(0x0B);
        } else {
            self.within(x, &merges);
        }
    }

    /// Block `x` inside a `block` per merge child (the last, latest in reverse postorder, outermost),
    /// each merge child's code after its `block`.
    fn within(&mut self, x: usize, merges: &[usize]) {
        match merges.split_last() {
            None => self.block(x),
            Some((&y, rest)) => {
                self.op(0x02);
                self.op(0x40);
                self.ctx.push((1, y));
                self.within(x, rest);
                self.ctx.pop();
                self.op(0x0B);
                self.tree(y);
            }
        }
    }

    fn block(&mut self, b: usize) {
        self.cur = b;
        let f = self.f;
        let blk = &f.blocks[b];
        for &v in &blk.insts {
            let ValueDef::Inst(inst) = &self.f.values[v.0 as usize].def else { continue };
            self.inst(v, inst.clone());
        }
        match blk.term.clone().unwrap() {
            Term::Jump(t, args) => self.jump(t.0 as usize, &args),
            Term::Branch(c, t, ta, e, ea) => {
                self.get(c);
                self.op(0xA7);
                self.op(0x04);
                self.op(0x40);
                self.depth += 1;
                self.ctx.push((2, 0));
                self.jump(t.0 as usize, &ta);
                self.op(0x05);
                self.jump(e.0 as usize, &ea);
                self.ctx.pop();
                self.depth -= 1;
                self.op(0x0B);
            }
            Term::Switch(v, cases, d) => {
                for (k, target) in cases {
                    self.get(v);
                    self.i64c(k as i64);
                    self.op(0x51);
                    self.op(0x04);
                    self.op(0x40);
                    self.depth += 1;
                    self.ctx.push((2, 0));
                    self.jump(target.0 as usize, &[]);
                    self.ctx.pop();
                    self.depth -= 1;
                    self.op(0x0B);
                }
                self.jump(d.0 as usize, &[]);
            }
            Term::Return(v) => {
                self.get(v);
                let want = result_type(self.cx, self.f);
                self.coerce(v, want);
                self.op(0x0F);
            }
            Term::Trap(m, _) => self.trap(&m),
            Term::Unreachable => self.trap("entered unreachable code"),
        }
    }

    /// The edge to block `t`: its parameters get `args` (all read first), then the loop goes on there.
    fn jump(&mut self, t: usize, args: &[Value]) {
        let params = self.f.blocks[t].params.clone();
        for (&a, &p) in args.iter().zip(&params) {
            self.get(a);
            let want = vtype(self.cx, self.f.ty(p));
            self.coerce(a, want);
        }
        for &p in params.iter().rev() {
            self.set(p);
        }
        let from = self.cur;
        let Some(sh) = &self.sh else {
            self.i32c(t as i64);
            self.set_local(self.pc);
            self.op(0x0C);
            let n = self.f.blocks.len();
            uleb(&mut self.code, (n - 1 - from) as u64 + self.depth as u64);
            return;
        };
        if sh.num[t] <= sh.num[from] || sh.merge[t] {
            // A loop around, or a block followed by `t`.
            let kind = if sh.num[t] <= sh.num[from] { 0 } else { 1 };
            let k = self.ctx.iter().rev().position(|&(c, b)| c == kind && b == t).expect("an enclosing label");
            self.op(0x0C);
            uleb(&mut self.code, k as u64);
        } else {
            // Only this edge enters `t`: its code goes here.
            self.tree(t);
            self.cur = from;
        }
    }

    fn inst(&mut self, v: Value, inst: Inst) {
        match inst {
            Inst::Const(c) => {
                match c {
                    Const::Int(x) => self.i64c(x as i64),
                    Const::Bool(b) => self.i64c(b as i64),
                    Const::Char(c) => self.i64c(c as u32 as i64),
                    Const::Unit => self.i64c(0),
                    Const::Float(x) => self.f64c(x),
                    Const::Str(s) => {
                        let a = self.m.string(&s);
                        self.i64c(a as i64);
                    }
                }
                self.set(v);
            }
            Inst::Bin(op, x, y) => {
                if self.is_float(x) {
                    self.fbin(v, op, x, y);
                } else {
                    let t = self.int_ty(x);
                    self.ibin(v, op, x, y, t);
                }
            }
            Inst::Un(op, x) => self.un(v, op, x),
            Inst::Call(fid, args) => {
                let callee = &self.prog.funcs[fid.0 as usize];
                for (&a, &t) in args.iter().zip(&callee.params) {
                    self.get(a);
                    let want = vtype(self.cx, t);
                    self.coerce(a, want);
                }
                let k = self.index[fid.0 as usize];
                self.call(k);
                // A result of type `Never` may stand where the callee has another class.
                let have = result_type(self.cx, callee);
                if have != vtype(self.cx, self.f.ty(v)) {
                    self.op(if have == F64 { 0xBD } else { 0xBF });
                }
                self.set(v);
            }
            Inst::CallIndirect(c, args) => self.call_closure(v, c, &args),
            Inst::Struct(_, xs) | Inst::Tuple(xs) => {
                self.alloc(v, 8 + 8 * xs.len() as u32);
                for (k, &x) in xs.iter().enumerate() {
                    self.store_at(v, 8 + 8 * k as u32, x);
                }
            }
            Inst::Variant(adt, tag, xs) => self.variant(v, adt, tag, &xs),
            Inst::Reuse(old, adt, tag, xs) => {
                // Unique: the fields were taken, so the memory takes the new variant as it is.
                self.addr(old);
                self.mem(0x29, 3, 0);
                self.i64c(1);
                self.op(0x51);
                self.op(0x04);
                self.op(0x40);
                self.get(old);
                self.set(v);
                self.addr(v);
                self.i64c(tag as i64);
                self.mem(0x37, 3, 8);
                for (k, &x) in xs.iter().enumerate() {
                    self.store_at(v, 16 + 8 * k as u32, x);
                }
                self.op(0x05);
                // Shared (or static): one reference less, and a new frame.
                self.addr(old);
                self.tee_local(self.s32);
                self.mem(0x29, 3, 0);
                self.tee_local(self.t64);
                self.i64c(0);
                self.op(0x59);
                self.op(0x04);
                self.op(0x40);
                self.get_local(self.s32);
                self.get_local(self.t64);
                self.i64c(1);
                self.op(0x7D);
                self.mem(0x37, 3, 0);
                self.op(0x0B);
                self.variant(v, adt, tag, &xs);
                self.op(0x0B);
            }
            Inst::Tag(x) => {
                if self.is_heap(self.f.ty(x)) {
                    self.addr(x);
                    self.mem(0x29, 3, 8);
                } else {
                    self.get(x);
                }
                self.set(v);
            }
            Inst::Field(x, i) | Inst::TupleGet(x, i) => self.load_field(v, x, 8 + 8 * i),
            Inst::VariantField(x, _, i) => self.load_field(v, x, 16 + 8 * i),
            Inst::TakeVariantField(x, _, i) => self.take_field(v, x, 16 + 8 * i),
            Inst::TakeField(x, i) => self.take_field(v, x, 8 + 8 * i),
            Inst::SetField(x, i, y) => self.set_field(v, x, i, y, false),
            Inst::PutField(x, i, y) => self.set_field(v, x, i, y, true),
            Inst::Closure(fid, caps) => {
                let (tramp, capdrop) = self.m.thunk(fid.0 as usize, caps.len() as u32);
                self.alloc(v, 24 + 8 * caps.len() as u32);
                self.addr(v);
                self.i64c(tramp as i64);
                self.mem(0x37, 3, 8);
                self.addr(v);
                self.i64c(capdrop as i64);
                self.mem(0x37, 3, 16);
                for (k, &c) in caps.iter().enumerate() {
                    self.store_at(v, 24 + 8 * k as u32, c);
                }
            }
            Inst::Dup(x) => {
                if self.is_heap(self.f.ty(x)) {
                    self.dup(x);
                }
            }
            Inst::Drop(x) => {
                let t = self.f.ty(x);
                if self.is_heap(t) {
                    self.release(x, t);
                }
            }
            Inst::Builtin(name, args) => self.builtin(v, &name, &args),
            Inst::CallExtern(..) | Inst::Asm(..) => unreachable!("refused by check"),
        }
    }

    /// `v` = variant `tag` of enum `adt` with fields `xs`. A frame (`coro`) takes the size of its largest
    /// variant, so that `Reuse` can build any variant in it.
    fn variant(&mut self, v: Value, adt: AdtId, tag: u32, xs: &[Value]) {
        let t = self.f.ty(v);
        if !self.is_heap(t) {
            self.i64c(tag as i64);
            self.set(v);
        } else if xs.is_empty() {
            let a = self.m.unit_variant(tag);
            self.i64c(a as i64);
            self.set(v);
        } else {
            let n = frame_fields(self.cx, adt).unwrap_or(xs.len()) as u32;
            self.alloc(v, 16 + 8 * n);
            self.addr(v);
            self.i64c(tag as i64);
            self.mem(0x37, 3, 8);
            for (k, &x) in xs.iter().enumerate() {
                self.store_at(v, 16 + 8 * k as u32, x);
            }
        }
    }

    /// `v = [obj + off]` with a new reference to a heap value.
    fn load_field(&mut self, v: Value, obj: Value, off: u32) {
        self.load_into(v, obj, off);
        if self.is_heap(self.f.ty(v)) {
            self.dup(v);
        }
    }

    /// A field load that leaves the reference in the object when it is unique (`Inst::TakeField`).
    fn take_field(&mut self, v: Value, obj: Value, off: u32) {
        self.load_into(v, obj, off);
        if self.is_heap(self.f.ty(v)) {
            self.addr(obj);
            self.mem(0x29, 3, 0);
            self.i64c(1);
            self.op(0x52);
            self.op(0x04);
            self.op(0x40);
            self.dup(v);
            self.op(0x0B);
        }
    }

    /// Copy-on-write field update; `steal`: the old field was taken, so a unique object does not
    /// release it.
    fn set_field(&mut self, v: Value, x: Value, i: u32, y: Value, steal: bool) {
        let tx = self.f.ty(x);
        let fields = field_types(self.cx, tx);
        let off = 8 + 8 * i;
        self.addr(x);
        self.mem(0x29, 3, 0);
        self.i64c(1);
        self.op(0x51);
        self.op(0x04);
        self.op(0x40);
        if let Some(&ft) = fields.get(i as usize)
            && self.is_heap(ft)
            && !steal
        {
            let d = self.m.drop_fn(ft);
            self.addr(x);
            self.mem(0x29, 3, off);
            self.call(d);
        }
        self.store_at(x, off, y);
        self.get(x);
        self.set(v);
        self.op(0x05);
        // Shared: a copy with new references to the fields that are kept.
        self.alloc(v, 8 + 8 * fields.len() as u32);
        for (k, &ft) in fields.iter().enumerate() {
            let o = 8 + 8 * k as u32;
            if k == i as usize {
                self.store_at(v, o, y);
                continue;
            }
            self.addr(v);
            self.addr(x);
            self.mem(0x29, 3, o);
            self.mem(0x37, 3, o);
            if self.is_heap(ft) {
                self.addr(x);
                self.mem(0x29, 3, o);
                self.call_rt("dup");
            }
        }
        // The original keeps its other owners: one reference less (cannot reach zero).
        self.addr(x);
        self.addr(x);
        self.mem(0x29, 3, 0);
        self.i64c(1);
        self.op(0x7D);
        self.mem(0x37, 3, 0);
        self.op(0x0B);
    }

    /// `v = c(args)`: the closure first, then the arguments, through the table entry at offset 8.
    fn call_closure(&mut self, v: Value, c: Value, args: &[Value]) {
        let mut params = vec![I64];
        self.get(c);
        for &a in args {
            self.get(a);
            params.push(vtype(self.cx, self.f.ty(a)));
        }
        self.addr(c);
        self.mem(0x29, 3, 8);
        self.op(0xA7);
        let ty = self.m.type_index(&params, &[vtype(self.cx, self.f.ty(v))]);
        self.op(0x11);
        uleb(&mut self.code, ty as u64);
        self.op(0x00);
        self.set(v);
    }

    /// Trap unless the narrow integer in `v` fits type `t`.
    fn check_range(&mut self, v: Value, t: IntTy) {
        if t.bits() == 64 {
            return;
        }
        if t.signed() {
            self.get(v);
            self.i64c(64 - t.bits() as i64);
            self.op(0x86);
            self.i64c(64 - t.bits() as i64);
            self.op(0x87);
            self.get(v);
            self.op(0x52);
        } else {
            self.get(v);
            self.i64c(t.bits() as i64);
            self.op(0x88);
            self.i64c(0);
            self.op(0x52);
        }
        self.trap_if("integer overflow");
    }

    /// Cut the integer in `v` to the width of `t` (sign- or zero-extended).
    fn wrap(&mut self, v: Value, t: IntTy) {
        if t.bits() == 64 {
            return;
        }
        self.get(v);
        if t.signed() {
            self.i64c(64 - t.bits() as i64);
            self.op(0x86);
            self.i64c(64 - t.bits() as i64);
            self.op(0x87);
        } else {
            self.i64c((1i64 << t.bits()) - 1);
            self.op(0x83);
        }
        self.set(v);
    }

    fn ibin(&mut self, v: Value, op: BinOp, x: Value, y: Value, t: IntTy) {
        let signed = t.signed();
        let wide = t.bits() == 64;
        match op {
            BinOp::Add | BinOp::Sub => {
                self.get(x);
                self.get(y);
                self.op(if op == BinOp::Add { 0x7C } else { 0x7D });
                self.set(v);
                if !wide {
                    self.check_range(v, t);
                } else if signed {
                    // Overflow: the result's sign differs from both operands' (add), or the operands
                    // differ in sign and the result's differs from the first (sub).
                    self.get(x);
                    self.get(v);
                    self.op(0x85);
                    if op == BinOp::Add {
                        self.get(y);
                        self.get(v);
                    } else {
                        self.get(x);
                        self.get(y);
                    }
                    self.op(0x85);
                    self.op(0x83);
                    self.i64c(0);
                    self.op(0x53);
                    self.trap_if("integer overflow");
                } else {
                    if op == BinOp::Add {
                        self.get(v);
                        self.get(x);
                    } else {
                        self.get(x);
                        self.get(y);
                    }
                    self.op(0x54);
                    self.trap_if("integer overflow");
                }
            }
            BinOp::And | BinOp::Or | BinOp::Xor => {
                self.get(x);
                self.get(y);
                self.op(match op {
                    BinOp::And => 0x83,
                    BinOp::Or => 0x84,
                    _ => 0x85,
                });
                self.set(v);
            }
            BinOp::Mul => {
                if wide && signed {
                    // Both operands within 32 bits: the product fits; otherwise the runtime checks.
                    self.get(x);
                    self.i64c(1 << 31);
                    self.op(0x7C);
                    self.get(y);
                    self.i64c(1 << 31);
                    self.op(0x7C);
                    self.op(0x84);
                    self.i64c(1 << 32);
                    self.op(0x54);
                    self.op(0x04);
                    self.op(I64);
                    self.get(x);
                    self.get(y);
                    self.op(0x7E);
                    self.op(0x05);
                    self.get(x);
                    self.get(y);
                    self.call_rt("mul_s");
                    self.op(0x0B);
                    self.set(v);
                    return;
                }
                self.get(x);
                self.get(y);
                if wide {
                    self.call_rt("mul_u");
                    self.set(v);
                } else {
                    self.op(0x7E);
                    self.set(v);
                    self.check_range(v, t);
                }
            }
            BinOp::Div | BinOp::Rem => {
                self.get(y);
                self.op(0x50);
                self.trap_if("division by zero");
                if signed && wide {
                    // i64::MIN / -1 overflows.
                    self.get(y);
                    self.i64c(-1);
                    self.op(0x51);
                    self.get(x);
                    self.i64c(i64::MIN);
                    self.op(0x51);
                    self.op(0x71);
                    self.trap_if("integer overflow");
                }
                self.get(x);
                self.get(y);
                self.op(match (op, signed) {
                    (BinOp::Div, true) => 0x7F,
                    (BinOp::Div, false) => 0x80,
                    (_, true) => 0x81,
                    _ => 0x82,
                });
                self.set(v);
                if !wide && op == BinOp::Div {
                    self.check_range(v, t);
                }
            }
            BinOp::Shl | BinOp::Shr => {
                self.get(y);
                self.i64c(t.bits() as i64);
                self.op(0x5A);
                self.trap_if("shift amount out of range");
                self.get(x);
                self.get(y);
                self.op(match (op, signed) {
                    (BinOp::Shl, _) => 0x86,
                    (_, true) => 0x87,
                    _ => 0x88,
                });
                self.set(v);
                if op == BinOp::Shl {
                    self.wrap(v, t);
                }
            }
            _ => {
                self.get(x);
                self.get(y);
                self.op(match (op, signed) {
                    (BinOp::Eq, _) => 0x51,
                    (BinOp::Ne, _) => 0x52,
                    (BinOp::Lt, true) => 0x53,
                    (BinOp::Lt, false) => 0x54,
                    (BinOp::Gt, true) => 0x55,
                    (BinOp::Gt, false) => 0x56,
                    (BinOp::Le, true) => 0x57,
                    (BinOp::Le, false) => 0x58,
                    (_, true) => 0x59,
                    _ => 0x5A,
                });
                self.op(0xAD);
                self.set(v);
            }
        }
    }

    fn fbin(&mut self, v: Value, op: BinOp, x: Value, y: Value) {
        if op == BinOp::Rem {
            // x - trunc(x / y) * y, as natively.
            self.get(x);
            self.get(x);
            self.get(y);
            self.op(0xA3);
            self.op(0x9D);
            self.get(y);
            self.op(0xA2);
            self.op(0xA1);
            self.set(v);
            return;
        }
        self.get(x);
        self.get(y);
        let (code, compare) = match op {
            BinOp::Add => (0xA0, false),
            BinOp::Sub => (0xA1, false),
            BinOp::Mul => (0xA2, false),
            BinOp::Div => (0xA3, false),
            BinOp::Eq => (0x61, true),
            BinOp::Ne => (0x62, true),
            BinOp::Lt => (0x63, true),
            BinOp::Gt => (0x64, true),
            BinOp::Le => (0x65, true),
            _ => (0x66, true),
        };
        self.op(code);
        if compare {
            self.op(0xAD);
        }
        self.set(v);
    }

    fn un(&mut self, v: Value, op: UnOp, x: Value) {
        if self.is_float(x) {
            self.get(x);
            self.op(0x9A);
            self.set(v);
            return;
        }
        let t = self.int_ty(x);
        match op {
            UnOp::Neg => {
                if t.bits() == 64 {
                    self.get(x);
                    self.i64c(i64::MIN);
                    self.op(0x51);
                    self.trap_if("integer overflow");
                }
                self.i64c(0);
                self.get(x);
                self.op(0x7D);
                self.set(v);
                self.check_range(v, t);
            }
            UnOp::Not => {
                self.get(x);
                self.i64c(1);
                self.op(0x85);
                self.set(v);
            }
            UnOp::BitNot => {
                self.get(x);
                self.i64c(-1);
                self.op(0x85);
                if !t.signed() && t.bits() < 64 {
                    self.i64c((1i64 << t.bits()) - 1);
                    self.op(0x83);
                }
                self.set(v);
            }
        }
    }

    /// `x.to[T]()` between numeric types, trapping when the value does not fit.
    fn convert(&mut self, v: Value, x: Value) {
        const MSG: &str = "value does not fit in the target type";
        let (from, to) = (self.cx.get(self.f.ty(x)).clone(), self.cx.get(self.f.ty(v)).clone());
        match (from, to) {
            (Ty::Int(src), Ty::Int(dst)) => {
                let hi_dst = |d: IntTy| if d.signed() { (1i64 << (d.bits() - 1)) - 1 } else { (1i64 << d.bits()) - 1 };
                if src.signed() {
                    if !dst.signed() {
                        self.get(x);
                        self.i64c(0);
                        self.op(0x53);
                        self.trap_if(MSG);
                    } else if dst.bits() < src.bits() {
                        self.get(x);
                        self.i64c(-(1i64 << (dst.bits() - 1)));
                        self.op(0x53);
                        self.trap_if(MSG);
                    }
                    if dst.bits() < 64 && (dst.bits() < src.bits() || !dst.signed()) {
                        self.get(x);
                        self.i64c(hi_dst(dst));
                        self.op(0x55);
                        self.trap_if(MSG);
                    }
                } else if (dst.signed() && dst.bits() <= src.bits()) || (!dst.signed() && dst.bits() < src.bits()) {
                    // Unsigned source: only the upper bound can fail.
                    self.get(x);
                    let hi = if dst.bits() == 64 { i64::MAX } else { hi_dst(dst) };
                    self.i64c(hi);
                    self.op(0x56);
                    self.trap_if(MSG);
                }
                self.get(x);
                self.set(v);
            }
            (Ty::Int(src), Ty::Float(dst)) => {
                self.get(x);
                self.op(if src == IntTy::U64 { 0xBA } else { 0xB9 });
                if dst == FloatTy::F32 {
                    self.op(0xB6);
                    self.op(0xBB);
                }
                self.set(v);
            }
            (Ty::Float(_), Ty::Float(dst)) => {
                self.get(x);
                if dst == FloatTy::F32 {
                    self.op(0xB6);
                    self.op(0xBB);
                }
                self.set(v);
            }
            (Ty::Float(_), Ty::Int(dst)) => {
                // Fits after truncation: lo - 1 < x < hi + 1 (NaN fails both).
                let b = dst.bits();
                self.get(x);
                if b == 64 && dst.signed() {
                    self.f64c(-pow2(63));
                    self.op(0x66);
                } else {
                    self.f64c(if dst.signed() { -pow2(b - 1) - 1.0 } else { -1.0 });
                    self.op(0x64);
                }
                self.op(0x45);
                self.trap_if(MSG);
                self.get(x);
                self.f64c(if dst.signed() { pow2(b - 1) } else { pow2(b) });
                self.op(0x63);
                self.op(0x45);
                self.trap_if(MSG);
                self.get(x);
                self.op(if dst == IntTy::U64 { 0xB1 } else { 0xB0 });
                self.set(v);
            }
            _ => unreachable!("numeric conversions only"),
        }
    }

    fn builtin(&mut self, v: Value, name: &str, args: &[Value]) {
        match name {
            "io.print" | "io.eprint" => {
                self.get(args[0]);
                self.call_rt(if name == "io.print" { "print" } else { "eprint" });
                self.i64c(0);
                self.set(v);
            }
            "list" => {
                let n = args.len() as u32;
                self.alloc(v, 24 + 8 * n);
                self.addr(v);
                self.i64c(n as i64);
                self.mem(0x37, 3, 8);
                self.addr(v);
                self.i64c(n as i64);
                self.mem(0x37, 3, 16);
                for (k, &x) in args.iter().enumerate() {
                    self.store_at(v, 24 + 8 * k as u32, x);
                }
            }
            "List.with_capacity" | "List.zeros" => {
                self.get(args[0]);
                self.i64c((name == "List.zeros") as i64);
                self.call_rt("list_new");
                self.set(v);
            }
            "len" | "List.len" | "Str.byte_len" | "Bytes.len" => {
                self.addr(args[0]);
                self.mem(0x29, 3, 8);
                self.set(v);
            }
            "List.is_empty" => {
                self.addr(args[0]);
                self.mem(0x29, 3, 8);
                self.op(0x50);
                self.op(0xAD);
                self.set(v);
            }
            "Str.len" => self.rt_call(v, "str_len", args, &[]),
            "index" | "index_unchecked" => {
                if name == "index" {
                    self.get(args[1]);
                    self.addr(args[0]);
                    self.mem(0x29, 3, 8);
                    self.op(0x5A);
                    self.trap_if("index out of bounds");
                }
                self.addr(args[0]);
                self.get(args[1]);
                self.op(0xA7);
                self.i32c(3);
                self.op(0x74);
                self.op(0x6A);
                if self.is_float(v) {
                    self.mem(0x2B, 3, 24);
                } else {
                    self.mem(0x29, 3, 24);
                }
                self.set(v);
                if self.is_heap(self.f.ty(v)) {
                    self.dup(v);
                }
            }
            "List.push" | "List.insert" | "List.remove" | "List.set" => {
                let elem = match self.cx.get(self.f.ty(args[0])) {
                    Ty::Builtin(_, a) => a[0],
                    _ => unreachable!("a list"),
                };
                let heap = self.is_heap(elem);
                if name == "List.push" || (name == "List.set" && !heap) {
                    // In place when the list is unique and has room (in range); the runtime grows or copies.
                    let push = name == "List.push";
                    self.addr(args[0]);
                    self.tee_local(self.s32);
                    self.mem(0x29, 3, 0);
                    self.i64c(1);
                    self.op(0x51);
                    if push {
                        self.get_local(self.s32);
                        self.mem(0x29, 3, 8);
                        self.tee_local(self.t64);
                        self.get_local(self.s32);
                        self.mem(0x29, 3, 16);
                    } else {
                        self.get(args[1]);
                        self.get_local(self.s32);
                        self.mem(0x29, 3, 8);
                    }
                    self.op(0x54);
                    self.op(0x71);
                    self.op(0x04);
                    self.op(0x40);
                    self.get_local(self.s32);
                    if push {
                        self.get_local(self.t64);
                    } else {
                        self.get(args[1]);
                    }
                    self.op(0xA7);
                    self.i32c(3);
                    self.op(0x74);
                    self.op(0x6A);
                    let e = args[args.len() - 1];
                    self.get(e);
                    if self.is_float(e) {
                        self.op(0xBD);
                    }
                    self.mem(0x37, 3, 24);
                    if push {
                        self.get_local(self.s32);
                        self.get_local(self.t64);
                        self.i64c(1);
                        self.op(0x7C);
                        self.mem(0x37, 3, 8);
                        if heap {
                            self.dup(e);
                        }
                    }
                    self.get(args[0]);
                    self.set(v);
                    self.op(0x05);
                }
                for &a in args {
                    self.get(a);
                    if self.is_float(a) {
                        self.op(0xBD);
                    }
                }
                self.i64c(heap as i64);
                self.call_rt(match name {
                    "List.push" => "list_push",
                    "List.insert" => "list_insert",
                    "List.remove" => "list_remove",
                    _ => "list_set",
                });
                self.set(v);
                if name == "List.push" || (name == "List.set" && !heap) {
                    self.op(0x0B);
                }
                if name == "List.set" && heap {
                    // The replaced element.
                    let d = self.m.drop_fn(elem);
                    self.i32c(SET_OLD as i64);
                    self.mem(0x29, 3, 0);
                    self.call(d);
                }
            }
            "concat" => {
                let n = args.len();
                if n <= CONCAT_MAX {
                    for (k, &p) in args.iter().enumerate() {
                        self.i32c((CONCAT_AT + 8 * k as u32) as i64);
                        self.get(p);
                        self.mem(0x37, 3, 0);
                    }
                    self.i32c(CONCAT_AT as i64);
                    self.i64c(n as i64);
                    self.call_rt("concat");
                    self.set(v);
                } else {
                    self.i64c(8 * n as i64);
                    self.call_rt("alloc");
                    self.set_local(self.u64);
                    for (k, &p) in args.iter().enumerate() {
                        self.get_local(self.u64);
                        self.op(0xA7);
                        self.get(p);
                        self.mem(0x37, 3, 8 * k as u32);
                    }
                    self.get_local(self.u64);
                    self.op(0xA7);
                    self.i64c(n as i64);
                    self.call_rt("concat");
                    self.set(v);
                    self.get_local(self.u64);
                    self.call_rt("free");
                }
            }
            "show" => match self.cx.get(self.f.ty(args[0])).clone() {
                Ty::Int(it) => self.rt_call(v, "show_int", args, &[it.signed() as i64]),
                Ty::Char => self.rt_call(v, "show_char", args, &[]),
                _ => {
                    let (t, f) = (self.m.string("true"), self.m.string("false"));
                    self.i64c(t as i64);
                    self.i64c(f as i64);
                    self.get(args[0]);
                    self.op(0xA7);
                    self.op(0x1B);
                    self.set(v);
                }
            },
            "eq" => {
                if let Ty::Builtin(_, a) = self.cx.get(self.f.ty(args[0])).clone() {
                    let strings = matches!(self.cx.get(a[0]), Ty::Str);
                    self.rt_call(v, "list_eq", args, &[strings as i64]);
                } else {
                    self.rt_call(v, "str_eq", args, &[]);
                }
            }
            "cmp" => self.rt_call(v, "str_cmp", args, &[]),
            "panic" | "task.sys_fail" => {
                self.get(args[0]);
                self.call_rt("trap");
                self.op(0x00);
            }
            "env.args" => self.rt_call(v, "args", args, &[]),
            "env.sys_get" => self.rt_call(v, "env_get", args, &[]),
            "time.sys_monotonic" | "task.sys_now" => self.rt_call(v, "monotonic", args, &[]),
            "time.sys_wall" => self.rt_call(v, "wall", args, &[]),
            "time.sys_sleep" | "task.sys_pause" => {
                self.get(args[0]);
                self.call_rt("sleep");
                self.i64c(0);
                self.set(v);
            }
            "List.sum" => self.rt_call(v, if self.is_float(v) { "sum_float" } else { "sum_int" }, args, &[]),
            "List.sum_from" => self.rt_call(v, "sum_from", args, &[]),
            "task.sys_global" => {
                self.i32c(TASK_WORD as i64);
                self.mem(0x29, 3, 0);
                self.set(v);
            }
            "task.sys_set_global" => {
                self.i32c(TASK_WORD as i64);
                self.get(args[0]);
                self.mem(0x37, 3, 0);
                self.i64c(0);
                self.set(v);
            }
            "task.sys_box" | "task.sys_unbox" => {
                self.get(args[0]);
                let (from, to) = (self.is_float(args[0]), self.is_float(v));
                if from && !to {
                    self.op(0xBD);
                } else if to && !from {
                    self.op(0xBF);
                }
                self.set(v);
            }
            "task.sys_try_step" => self.call_closure(v, args[0], &args[1..3]),
            "task.sys_poll" => self.rt_call(v, "poll_none", args, &[]),
            "task.sys_rethrow" => self.trap("a task failed"),
            "Float.from_bits" => {
                self.get(args[0]);
                self.op(0xBF);
                self.set(v);
            }
            "Float.bits" => {
                self.get(args[0]);
                self.op(0xBD);
                self.set(v);
            }
            "F32.bits" => {
                // F32 values are held as F64: narrow, then the 32 bits.
                self.get(args[0]);
                self.op(0xB6);
                self.op(0xBC);
                self.op(0xAD);
                self.set(v);
            }
            "memo.load" => {
                self.addr(args[0]);
                self.mem(0x29, 3, 0);
                self.set(v);
            }
            "memo.store" => {
                self.addr(args[0]);
                self.get(args[1]);
                self.mem(0x37, 3, 0);
                self.i64c(0);
                self.set(v);
            }
            "Str.byte_at" | "Bytes.byte_at" => self.rt_call(v, "byte_at", args, &[]),
            "Char.code" | "Char.from_code_unchecked" => {
                self.get(args[0]);
                self.set(v);
            }
            "Str.byte_slice" => self.rt_call(v, "byte_slice", args, &[]),
            "Bytes.slice" => self.rt_call(v, "bytes_slice", args, &[]),
            "Bytes.of" => self.rt_call(v, "bytes_of", args, &[]),
            // The same object, as the other type: one more reference.
            "Str.to_bytes" | "Bytes.text_unchecked" => {
                self.get(args[0]);
                self.set(v);
                self.dup(v);
            }
            "Str.join_all" | "Bytes.join_all" => {
                // The list's elements are the addresses `concat` takes.
                self.addr(args[0]);
                self.i32c(24);
                self.op(0x6A);
                self.addr(args[0]);
                self.mem(0x29, 3, 8);
                self.call_rt("concat");
                self.set(v);
            }
            "slice" => {
                if matches!(self.cx.get(self.f.ty(args[0])), Ty::Str) {
                    self.rt_call(v, "str_slice", args, &[]);
                } else {
                    let heap = match self.cx.get(self.f.ty(args[0])) {
                        Ty::Builtin(_, a) => self.is_heap(a[0]),
                        _ => false,
                    };
                    self.rt_call(v, "list_slice", args, &[heap as i64]);
                }
            }
            "math.sqrt" => {
                self.get(args[0]);
                self.op(0x9F);
                self.set(v);
            }
            n if n.ends_with(".to") => self.convert(v, args[0]),
            n if n.starts_with("memo.table.") => {
                let off = self.m.memo.iter().find(|(x, _)| x == n).map(|(_, o)| *o).unwrap_or(MEMO_BASE);
                self.i64c(off as i64);
                self.set(v);
            }
            n => {
                // `wrap_add`, `wrap_sub`, `wrap_mul`: the 64-bit operation, then the type's width.
                self.get(args[0]);
                self.get(args[1]);
                self.op(if n.ends_with("add") {
                    0x7C
                } else if n.ends_with("sub") {
                    0x7D
                } else {
                    0x7E
                });
                self.set(v);
                let t = self.int_ty(v);
                self.wrap(v, t);
            }
        }
    }

    /// `v = name(args, extra...)` of a runtime function.
    fn rt_call(&mut self, v: Value, name: &str, args: &[Value], extra: &[i64]) {
        for &a in args {
            self.get(a);
        }
        for &x in extra {
            self.i64c(x);
        }
        self.call_rt(name);
        self.set(v);
    }
}

// ------------------------------------------------------------ generated functions

/// Small code buffers for functions that are not SIR: drops and closure thunks.
fn op_get(code: &mut Vec<u8>, k: u32) {
    code.push(0x20);
    uleb(code, k as u64);
}

fn op_mem(code: &mut Vec<u8>, op: u8, align: u8, off: u32) {
    code.push(op);
    code.push(align);
    uleb(code, off as u64);
}

fn op_call(code: &mut Vec<u8>, k: u32) {
    code.push(0x10);
    uleb(code, k as u64);
}

/// `drop(o)` of heap type `t`: one reference less; at zero the children are released and the
/// object freed. Locals: 0 the object, 1 its address, 2 its count, 3 a counter.
fn gen_drop(m: &mut Module, cx: &mut TyCtx, t: TyId) -> Defined {
    let mut c = vec![];
    op_get(&mut c, 0);
    c.push(0xA7);
    c.push(0x22);
    uleb(&mut c, 1);
    op_mem(&mut c, 0x29, 3, 0);
    c.push(0x22);
    uleb(&mut c, 2);
    c.push(0x42);
    sleb(&mut c, 0);
    c.push(0x53);
    c.extend_from_slice(&[0x04, 0x40, 0x0F, 0x0B]);
    op_get(&mut c, 1);
    op_get(&mut c, 2);
    c.push(0x42);
    sleb(&mut c, 1);
    c.push(0x7D);
    c.push(0x22);
    uleb(&mut c, 2);
    op_mem(&mut c, 0x37, 3, 0);
    op_get(&mut c, 2);
    c.push(0x50);
    c.push(0x45);
    c.extend_from_slice(&[0x04, 0x40, 0x0F, 0x0B]);
    let release = |m: &mut Module, cx: &TyCtx, c: &mut Vec<u8>, off: u32, ft: TyId| {
        if crate::rc::is_heap(cx, ft) {
            let d = m.drop_fn(ft);
            op_get(c, 1);
            op_mem(c, 0x29, 3, off);
            op_call(c, d);
        }
    };
    let ty = cx.get(t).clone();
    match ty {
        Ty::Fn { .. } => {
            // A closure knows how to release its captures (and frees itself).
            op_get(&mut c, 0);
            op_get(&mut c, 1);
            op_mem(&mut c, 0x29, 3, 16);
            c.push(0xA7);
            let k = m.type_index(&[I64], &[]);
            c.push(0x11);
            uleb(&mut c, k as u64);
            c.push(0x00);
            c.push(0x0F);
        }
        Ty::Builtin(crate::types::Builtin::List, a) => {
            let et = a[0];
            if crate::rc::is_heap(cx, et) {
                let d = m.drop_fn(et);
                c.extend_from_slice(&[0x02, 0x40, 0x03, 0x40]);
                op_get(&mut c, 3);
                op_get(&mut c, 1);
                op_mem(&mut c, 0x28, 2, 8);
                c.push(0x4F);
                c.push(0x0D);
                uleb(&mut c, 1);
                op_get(&mut c, 1);
                op_get(&mut c, 3);
                c.push(0x41);
                sleb(&mut c, 3);
                c.push(0x74);
                c.push(0x6A);
                op_mem(&mut c, 0x29, 3, 24);
                op_call(&mut c, d);
                op_get(&mut c, 3);
                c.push(0x41);
                sleb(&mut c, 1);
                c.push(0x6A);
                c.push(0x21);
                uleb(&mut c, 3);
                c.push(0x0C);
                uleb(&mut c, 0);
                c.extend_from_slice(&[0x0B, 0x0B]);
            }
        }
        Ty::Adt(id, _) if matches!(cx.adt(id).kind, AdtKind::Enum(_)) => {
            let variants = variant_types(cx, t);
            for (vi, fields) in variants.iter().enumerate() {
                if !fields.iter().any(|f| crate::rc::is_heap(cx, *f)) {
                    continue;
                }
                op_get(&mut c, 1);
                op_mem(&mut c, 0x29, 3, 8);
                c.push(0x42);
                sleb(&mut c, vi as i64);
                c.push(0x51);
                c.extend_from_slice(&[0x04, 0x40]);
                for (k, &ft) in fields.iter().enumerate() {
                    release(m, cx, &mut c, 16 + 8 * k as u32, ft);
                }
                c.push(0x0B);
            }
        }
        Ty::Tuple(_) | Ty::Adt(..) => {
            for (k, ft) in field_types(cx, t).into_iter().enumerate() {
                release(m, cx, &mut c, 8 + 8 * k as u32, ft);
            }
        }
        _ => {}
    }
    op_get(&mut c, 0);
    op_call(&mut c, m.rt("free"));
    c.push(0x0B);
    let ty = m.type_index(&[I64], &[]);
    Defined { ty, locals: group_locals(&[I32, I64, I32]), code: c, name: format!("drop.{}", m.drops[&t]) }
}

/// The trampoline of closure function `f` with `n` captures (the closure, then the arguments: the
/// captures are loaded and `f` called) and the release of its captures (entered with the count at
/// zero).
fn gen_thunk(m: &mut Module, cx: &TyCtx, f: &Func, fid: usize, n: u32, index: &[u32]) -> (Defined, Defined) {
    let n = n as usize;
    let mut c = vec![];
    for (k, &t) in f.params.iter().enumerate().take(n) {
        op_get(&mut c, 0);
        c.push(0xA7);
        if vtype(cx, t) == F64 {
            op_mem(&mut c, 0x2B, 3, 24 + 8 * k as u32);
        } else {
            op_mem(&mut c, 0x29, 3, 24 + 8 * k as u32);
        }
    }
    let mut params = vec![I64];
    for k in n..f.params.len() {
        op_get(&mut c, (k - n + 1) as u32);
        params.push(vtype(cx, f.params[k]));
    }
    op_call(&mut c, index[fid]);
    c.push(0x0B);
    let ty = m.type_index(&params, &[result_type(cx, f)]);
    let tramp = Defined { ty, locals: group_locals(&[]), code: c, name: format!("{}.closure", f.name) };
    let mut c = vec![];
    for (k, &t) in f.params.iter().enumerate().take(n) {
        if crate::rc::is_heap(cx, t) {
            let d = m.drop_fn(t);
            op_get(&mut c, 0);
            c.push(0xA7);
            op_mem(&mut c, 0x29, 3, 24 + 8 * k as u32);
            op_call(&mut c, d);
        }
    }
    op_get(&mut c, 0);
    op_call(&mut c, m.rt("free"));
    c.push(0x0B);
    let ty = m.type_index(&[I64], &[]);
    (tramp, Defined { ty, locals: group_locals(&[]), code: c, name: format!("{}.captures", f.name) })
}
