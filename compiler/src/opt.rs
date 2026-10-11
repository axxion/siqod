//! SIR optimizer: passes on the lowered program, after `comptime` evaluation and before reference
//! counting (so the `dup`/`drop` of removed values never exist).
//!
//! Every pass preserves what a program can observe: results, the traps (overflow, division, shifts,
//! bounds, `unwrap`, contracts) with their messages and their order, and effects. Instructions that
//! can trap are therefore never removed or reordered, and only folded when the result is known not
//! to trap. The passes are switchable (`passes` is a bit set) and run to a fixed point:
//!
//! - `FOLD`: constant folding and algebraic identities (`x + 0`, `x * 1`, `x - x`, `x * 0`, ...),
//! - `PARAMS`: block parameters that receive the same value on every edge are that value,
//! - `BRANCH`: `branch` and `switch` on constants, on equal targets, on `not`,
//! - `CFG`: unreachable blocks, jump threading (also through a `branch` on a block parameter that
//!   an edge sets to a constant: the `and`/`or` pattern), merging a block with its only predecessor,
//! - `DCE`: removal of unused pure instructions and of unused block parameters,
//! - `SROA`: a struct or tuple that travels through a block parameter and is only taken apart is
//!   passed as its fields (the allocation of every new value disappears),
//! - `INLINE`: small, single-use and `@inline` functions are copied into their callers (callees
//!   first, so each is optimized before it is copied),
//! - `LOOP`: instructions of a loop that cannot trap and do not change in it move in front of it, and
//!   `xs[i]` in `for i in 0..xs.len()` loses its bounds check.
//!
//! `selfhost/src/opt.sq` is the same algorithm, step by step: the two must produce the same SIR.

use crate::sir::{BinOp, BlockId, Const, Func, Inst, Program, Term, UnOp, Value, ValueDef, ValueData};
use crate::tyctx::TyCtx;
use crate::types::{IntTy, Ty};

pub const FOLD: u32 = 1;
pub const PARAMS: u32 = 2;
pub const BRANCH: u32 = 4;
pub const CFG: u32 = 8;
pub const DCE: u32 = 16;
pub const INLINE: u32 = 32;
pub const SROA: u32 = 64;
pub const LOOP: u32 = 128;
pub const ALL: u32 = 255;

/// Rounds of the pass pipeline at most.
const ROUNDS: usize = 16;
/// Constants are folded only when they are this small, so the arithmetic cannot overflow 64 bits.
const LIM: i64 = 1 << 31;

/// The passes named in a comma-separated list (`fold,params,dce`); `all` and `none` are accepted.
pub fn parse_passes(list: &str) -> Result<u32, String> {
    let mut mask = 0;
    for name in list.split(',') {
        mask |= match name.trim() {
            "fold" => FOLD,
            "params" => PARAMS,
            "branch" => BRANCH,
            "cfg" => CFG,
            "dce" => DCE,
            "sroa" => SROA,
            "inline" => INLINE,
            "loop" => LOOP,
            "all" => ALL,
            "none" | "" => 0,
            other => return Err(format!("unknown optimization pass `{other}`; expected fold, params, branch, cfg, dce, sroa, inline, loop, all or none")),
        };
    }
    Ok(mask)
}

pub fn run(prog: &mut Program, cx: &TyCtx, passes: u32) {
    if passes == 0 {
        return;
    }
    if passes & INLINE == 0 {
        for f in &mut prog.funcs {
            optimize(f, cx, passes);
        }
        return;
    }
    // Callees before callers: a function is optimized before it is copied anywhere.
    let mut info = CallInfo::new(prog);
    for fi in info.order.clone() {
        let ret = prog.funcs[fi].ret;
        let mut f = std::mem::replace(&mut prog.funcs[fi], Func::new(String::new(), vec![], ret, vec![]));
        inline_into(&mut f, fi, &prog.funcs, &info);
        check(&f, "inline");
        optimize(&mut f, cx, passes);
        info.record(fi, &f);
        prog.funcs[fi] = f;
    }
}

pub fn optimize(f: &mut Func, cx: &TyCtx, passes: u32) {
    if passes == 0 {
        return;
    }
    for _ in 0..ROUNDS {
        let mut changed = false;
        if passes & FOLD != 0 {
            changed |= fold(f, cx);
            check(f, "fold");
        }
        if passes & PARAMS != 0 {
            changed |= params(f);
            check(f, "params");
        }
        if passes & BRANCH != 0 {
            changed |= branches(f);
            check(f, "branch");
        }
        if passes & CFG != 0 {
            changed |= cfg(f);
            check(f, "cfg");
        }
        if passes & SROA != 0 {
            changed |= sroa(f);
            check(f, "sroa");
            changed |= vsplit(f, cx);
            check(f, "vsplit");
        }
        if passes & LOOP != 0 {
            changed |= loops(f, cx);
            check(f, "loops");
        }
        if passes & DCE != 0 {
            changed |= dce(f, cx);
            check(f, "dce");
        }
        if !changed {
            break;
        }
    }
    compact(f);
    check(f, "compact");
}

fn check(f: &Func, pass: &str) {
    if cfg!(debug_assertions) {
        let errs = f.verify();
        assert!(errs.is_empty(), "the `{pass}` pass broke `{}`:\n{}\n{}", f.name, errs.join("\n"), dump(f));
    }
}

fn dump(f: &Func) -> String {
    format!("{f:?}")
}

// ---------------------------------------------------------------------------------- helpers

fn find(rep: &[u32], mut v: u32) -> u32 {
    while rep[v as usize] != v {
        v = rep[v as usize];
    }
    v
}

fn identity(f: &Func) -> Vec<u32> {
    (0..f.values.len() as u32).collect()
}

fn remap_inst(inst: &Inst, r: &dyn Fn(Value) -> Value) -> Inst {
    let l = |xs: &Vec<Value>| xs.iter().map(|x| r(*x)).collect::<Vec<_>>();
    match inst {
        Inst::Const(c) => Inst::Const(c.clone()),
        Inst::Asm(s) => Inst::Asm(s.clone()),
        Inst::Bin(op, a, b) => Inst::Bin(*op, r(*a), r(*b)),
        Inst::Un(op, a) => Inst::Un(*op, r(*a)),
        Inst::Call(f, xs) => Inst::Call(*f, l(xs)),
        Inst::CallIndirect(c, xs) => Inst::CallIndirect(r(*c), l(xs)),
        Inst::CallExtern(n, xs) => Inst::CallExtern(n.clone(), l(xs)),
        Inst::Builtin(n, xs) => Inst::Builtin(n.clone(), l(xs)),
        Inst::Tuple(xs) => Inst::Tuple(l(xs)),
        Inst::TupleGet(a, i) => Inst::TupleGet(r(*a), *i),
        Inst::Struct(a, xs) => Inst::Struct(*a, l(xs)),
        Inst::Field(a, i) => Inst::Field(r(*a), *i),
        Inst::SetField(a, i, b) => Inst::SetField(r(*a), *i, r(*b)),
        Inst::TakeField(a, i) => Inst::TakeField(r(*a), *i),
        Inst::PutField(a, i, b) => Inst::PutField(r(*a), *i, r(*b)),
        Inst::Variant(a, i, xs) => Inst::Variant(*a, *i, l(xs)),
        Inst::Tag(a) => Inst::Tag(r(*a)),
        Inst::VariantField(a, i, j) => Inst::VariantField(r(*a), *i, *j),
        Inst::Closure(f, xs) => Inst::Closure(*f, l(xs)),
        Inst::Dup(a) => Inst::Dup(r(*a)),
        Inst::Drop(a) => Inst::Drop(r(*a)),
    }
}

fn remap_term(t: &Term, r: &dyn Fn(Value) -> Value) -> Term {
    let l = |xs: &Vec<Value>| xs.iter().map(|x| r(*x)).collect::<Vec<_>>();
    match t {
        Term::Jump(b, a) => Term::Jump(*b, l(a)),
        Term::Branch(c, x, a, y, b) => Term::Branch(r(*c), *x, l(a), *y, l(b)),
        Term::Switch(v, cs, d) => Term::Switch(r(*v), cs.clone(), *d),
        Term::Return(v) => Term::Return(r(*v)),
        other => other.clone(),
    }
}

/// The edges of a terminator in order: target and arguments (a `switch` edge has none).
fn edges(t: &Term) -> Vec<(BlockId, Vec<Value>)> {
    match t {
        Term::Jump(b, a) => vec![(*b, a.clone())],
        Term::Branch(_, x, a, y, b) => vec![(*x, a.clone()), (*y, b.clone())],
        Term::Switch(_, cs, d) => cs.iter().map(|(_, b)| (*b, vec![])).chain(std::iter::once((*d, vec![]))).collect(),
        _ => vec![],
    }
}

/// The terminator with the edges of `edges(t)` replaced.
fn with_edges(t: &Term, es: &[(BlockId, Vec<Value>)]) -> Term {
    match t {
        Term::Jump(..) => Term::Jump(es[0].0, es[0].1.clone()),
        Term::Branch(c, ..) => Term::Branch(*c, es[0].0, es[0].1.clone(), es[1].0, es[1].1.clone()),
        Term::Switch(v, cs, _) => Term::Switch(*v, cs.iter().enumerate().map(|(i, (k, _))| (*k, es[i].0)).collect(), es[cs.len()].0),
        other => other.clone(),
    }
}

/// Replace every value by its representative: uses, then drop the replaced instructions and the
/// replaced block parameters (with the arguments for them on every edge).
fn apply(f: &mut Func, rep: &[u32]) {
    let r = |v: Value| Value(find(rep, v.0));
    let nb = f.blocks.len();
    let mut strip: Vec<Vec<usize>> = vec![vec![]; nb];
    for b in 0..nb {
        let insts = std::mem::take(&mut f.blocks[b].insts);
        let mut kept = vec![];
        for v in insts {
            if rep[v.0 as usize] != v.0 {
                continue;
            }
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def {
                let n = remap_inst(i, &r);
                f.values[v.0 as usize].def = ValueDef::Inst(n);
            }
            kept.push(v);
        }
        f.blocks[b].insts = kept;
        if let Some(t) = &f.blocks[b].term {
            f.blocks[b].term = Some(remap_term(t, &r));
        }
        for (i, p) in f.blocks[b].params.iter().enumerate() {
            if rep[p.0 as usize] != p.0 {
                strip[b].push(i);
            }
        }
    }
    strip_params(f, &strip);
}

/// Remove the parameters at the given indices of each block, and the arguments for them on every edge.
fn strip_params(f: &mut Func, strip: &[Vec<usize>]) {
    if strip.iter().all(|s| s.is_empty()) {
        return;
    }
    let nb = f.blocks.len();
    for b in 0..nb {
        let Some(t) = f.blocks[b].term.clone() else { continue };
        let mut es = edges(&t);
        let mut touched = false;
        for e in es.iter_mut() {
            let s = &strip[e.0.0 as usize];
            if !s.is_empty() {
                e.1 = e.1.iter().enumerate().filter(|(i, _)| !s.contains(i)).map(|(_, v)| *v).collect();
                touched = true;
            }
        }
        if touched {
            f.blocks[b].term = Some(with_edges(&t, &es));
        }
    }
    for b in 0..nb {
        if strip[b].is_empty() {
            continue;
        }
        let params: Vec<Value> = f.blocks[b].params.iter().enumerate().filter(|(i, _)| !strip[b].contains(i)).map(|(_, v)| *v).collect();
        for (i, p) in params.iter().enumerate() {
            f.values[p.0 as usize].def = ValueDef::Param(BlockId(b as u32), i as u32);
        }
        f.blocks[b].params = params;
    }
}

fn const_of(f: &Func, v: Value) -> Option<&Const> {
    match &f.values[v.0 as usize].def {
        ValueDef::Inst(Inst::Const(c)) => Some(c),
        _ => None,
    }
}

fn int_ty(f: &Func, cx: &TyCtx, v: Value) -> Option<IntTy> {
    match cx.get(f.ty(v)) {
        Ty::Int(t) => Some(*t),
        _ => None,
    }
}

/// Range of an integer type, with 64-bit types cut to what folding handles.
fn range(t: IntTy) -> (i64, i64) {
    let bits = t.bits();
    if t.signed() {
        if bits == 64 { (i64::MIN, i64::MAX) } else { (-(1i64 << (bits - 1)), (1i64 << (bits - 1)) - 1) }
    } else if bits == 64 {
        (0, i64::MAX)
    } else {
        (0, (1i64 << bits) - 1)
    }
}

/// A small integer constant (of a type that holds it).
fn kint(f: &Func, cx: &TyCtx, v: Value) -> Option<i64> {
    let Some(Const::Int(i)) = const_of(f, v) else { return None };
    if *i <= -(LIM as i128) || *i >= LIM as i128 {
        return None;
    }
    let i = *i as i64;
    if let Some(t) = int_ty(f, cx, v) {
        let (lo, hi) = range(t);
        if i < lo || i > hi {
            return None;
        }
    }
    Some(i)
}

fn is_cmp(op: BinOp) -> bool {
    matches!(op, BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge)
}

fn compare(op: BinOp, c: std::cmp::Ordering) -> bool {
    use std::cmp::Ordering::*;
    match op {
        BinOp::Eq => c == Equal,
        BinOp::Ne => c != Equal,
        BinOp::Lt => c == Less,
        BinOp::Le => c != Greater,
        BinOp::Gt => c == Greater,
        _ => c != Less,
    }
}

enum Fold {
    No,
    Const(Const),
    Copy(Value),
    /// The instruction is replaced by another one.
    Inst(Inst),
}

fn simplify(f: &Func, cx: &TyCtx, rep: &[u32], inst: &Inst) -> Fold {
    let res = |v: &Value| Value(find(rep, v.0));
    match inst {
        Inst::Bin(op, a, b) => {
            let (a, b, op) = (res(a), res(b), *op);
            // Both constants.
            if let (Some(x), Some(y)) = (kint(f, cx, a), kint(f, cx, b)) {
                if is_cmp(op) {
                    return Fold::Const(Const::Bool(compare(op, x.cmp(&y))));
                }
                if let Some(t) = int_ty(f, cx, a) {
                    let (lo, hi) = range(t);
                    let r = match op {
                        BinOp::Add => Some(x + y),
                        BinOp::Sub => Some(x - y),
                        BinOp::Mul => Some(x * y),
                        BinOp::Div if y != 0 => Some(x / y),
                        BinOp::Rem if y != 0 => Some(x % y),
                        BinOp::And => Some(x & y),
                        BinOp::Or => Some(x | y),
                        BinOp::Xor => Some(x ^ y),
                        BinOp::Shl if x >= 0 && y >= 0 && y < t.bits() as i64 && y <= 31 => Some(x << y),
                        BinOp::Shr if x >= 0 && y >= 0 && y < t.bits() as i64 => Some(x >> y),
                        _ => None,
                    };
                    if let Some(r) = r
                        && r >= lo
                        && r <= hi
                    {
                        return Fold::Const(Const::Int(r as i128));
                    }
                }
                return Fold::No;
            }
            match (const_of(f, a), const_of(f, b)) {
                (Some(Const::Bool(x)), Some(Const::Bool(y))) => {
                    return match op {
                        BinOp::Eq => Fold::Const(Const::Bool(x == y)),
                        BinOp::Ne => Fold::Const(Const::Bool(x != y)),
                        _ => Fold::No,
                    };
                }
                (Some(Const::Char(x)), Some(Const::Char(y))) if is_cmp(op) => {
                    return Fold::Const(Const::Bool(compare(op, x.cmp(y))));
                }
                _ => {}
            }
            // Identities on integers.
            let Some(t) = int_ty(f, cx, a) else {
                // Booleans and characters compared with themselves.
                if a == b && is_cmp(op) && matches!(cx.get(f.ty(a)), Ty::Bool | Ty::Char) {
                    return Fold::Const(Const::Bool(matches!(op, BinOp::Eq | BinOp::Le | BinOp::Ge)));
                }
                return Fold::No;
            };
            let _ = t;
            let (x, y) = (kint(f, cx, a), kint(f, cx, b));
            if a == b {
                match op {
                    BinOp::Sub | BinOp::Xor => return Fold::Const(Const::Int(0)),
                    BinOp::Eq | BinOp::Le | BinOp::Ge => return Fold::Const(Const::Bool(true)),
                    BinOp::Ne | BinOp::Lt | BinOp::Gt => return Fold::Const(Const::Bool(false)),
                    BinOp::And | BinOp::Or => return Fold::Copy(a),
                    _ => {}
                }
            }
            match op {
                BinOp::Add | BinOp::Or | BinOp::Xor => {
                    if y == Some(0) {
                        return Fold::Copy(a);
                    }
                    if x == Some(0) {
                        return Fold::Copy(b);
                    }
                }
                BinOp::Sub | BinOp::Shl | BinOp::Shr => {
                    if y == Some(0) {
                        return Fold::Copy(a);
                    }
                }
                BinOp::Mul => {
                    if y == Some(1) {
                        return Fold::Copy(a);
                    }
                    if x == Some(1) {
                        return Fold::Copy(b);
                    }
                    if x == Some(0) || y == Some(0) {
                        return Fold::Const(Const::Int(0));
                    }
                }
                BinOp::Div => {
                    if y == Some(1) {
                        return Fold::Copy(a);
                    }
                }
                BinOp::Rem => {
                    if y == Some(1) {
                        return Fold::Const(Const::Int(0));
                    }
                }
                BinOp::And => {
                    if x == Some(0) || y == Some(0) {
                        return Fold::Const(Const::Int(0));
                    }
                }
                _ => {}
            }
            Fold::No
        }
        Inst::Un(op, a) => {
            let a = res(a);
            match op {
                UnOp::Not => match const_of(f, a) {
                    Some(Const::Bool(b)) => Fold::Const(Const::Bool(!b)),
                    _ => Fold::No,
                },
                UnOp::Neg => match (kint(f, cx, a), int_ty(f, cx, a)) {
                    (Some(x), Some(t)) => {
                        let (lo, hi) = range(t);
                        if -x >= lo && -x <= hi { Fold::Const(Const::Int(-x as i128)) } else { Fold::No }
                    }
                    _ => Fold::No,
                },
                UnOp::BitNot => match (kint(f, cx, a), int_ty(f, cx, a)) {
                    (Some(x), Some(t)) if t.signed() => Fold::Const(Const::Int((-x - 1) as i128)),
                    (Some(x), Some(t)) if t.bits() < 64 => Fold::Const(Const::Int(((1i64 << t.bits()) - 1 - x) as i128)),
                    _ => Fold::No,
                },
            }
        }
        // Parts of a value built right here.
        Inst::SetField(a, i, y) => match &f.values[find(rep, a.0) as usize].def {
            ValueDef::Inst(Inst::Struct(adt, xs)) => {
                let mut ys: Vec<Value> = xs.iter().map(|x| Value(find(rep, x.0))).collect();
                ys[*i as usize] = Value(find(rep, y.0));
                Fold::Inst(Inst::Struct(*adt, ys))
            }
            _ => Fold::No,
        },
        Inst::Tag(a) => match &f.values[find(rep, a.0) as usize].def {
            ValueDef::Inst(Inst::Variant(_, i, _)) => Fold::Const(Const::Int(*i as i128)),
            _ => Fold::No,
        },
        Inst::TupleGet(a, i) => match &f.values[find(rep, a.0) as usize].def {
            ValueDef::Inst(Inst::Tuple(xs)) => Fold::Copy(Value(find(rep, xs[*i as usize].0))),
            _ => Fold::No,
        },
        Inst::Field(a, i) => match &f.values[find(rep, a.0) as usize].def {
            ValueDef::Inst(Inst::Struct(_, xs)) => Fold::Copy(Value(find(rep, xs[*i as usize].0))),
            _ => Fold::No,
        },
        Inst::VariantField(a, vi, fi) => match &f.values[find(rep, a.0) as usize].def {
            ValueDef::Inst(Inst::Variant(_, vj, xs)) if vi == vj => Fold::Copy(Value(find(rep, xs[*fi as usize].0))),
            _ => Fold::No,
        },
        _ => Fold::No,
    }
}

// ---------------------------------------------------------------------------------- fold

fn fold(f: &mut Func, cx: &TyCtx) -> bool {
    let mut rep = identity(f);
    let mut changed = false;
    let mut copies = false;
    for b in 0..f.blocks.len() {
        for k in 0..f.blocks[b].insts.len() {
            let v = f.blocks[b].insts[k];
            let ValueDef::Inst(inst) = f.values[v.0 as usize].def.clone() else { continue };
            match simplify(f, cx, &rep, &inst) {
                Fold::No => {}
                Fold::Const(c) => {
                    f.values[v.0 as usize].def = ValueDef::Inst(Inst::Const(c));
                    changed = true;
                }
                Fold::Copy(x) => {
                    rep[v.0 as usize] = find(&rep, x.0);
                    copies = true;
                    changed = true;
                }
                Fold::Inst(i) => {
                    f.values[v.0 as usize].def = ValueDef::Inst(i);
                    changed = true;
                }
            }
        }
    }
    if copies {
        apply(f, &rep);
    }
    changed
}

// ---------------------------------------------------------------------------------- params

/// Block parameters that get the same value (other than themselves) on every edge are that value.
fn params(f: &mut Func) -> bool {
    let order = f.rpo();
    let nb = f.blocks.len();
    let mut reach = vec![false; nb];
    for b in &order {
        reach[b.0 as usize] = true;
    }
    // Arguments per block parameter, from the reachable edges.
    let mut incoming: Vec<Vec<Vec<Value>>> = f.blocks.iter().map(|b| vec![vec![]; b.params.len()]).collect();
    for b in 0..nb {
        if !reach[b] {
            continue;
        }
        if let Some(t) = &f.blocks[b].term {
            for (target, args) in edges(t) {
                for (i, a) in args.iter().enumerate() {
                    incoming[target.0 as usize][i].push(*a);
                }
            }
        }
    }
    let mut rep = identity(f);
    let mut changed = false;
    for b in 1..nb {
        if !reach[b] {
            continue;
        }
        for i in 0..f.blocks[b].params.len() {
            let p = f.blocks[b].params[i];
            let mut same: Option<u32> = None;
            let mut trivial = true;
            for a in &incoming[b][i] {
                let a = find(&rep, a.0);
                if a == p.0 {
                    continue;
                }
                match same {
                    None => same = Some(a),
                    Some(s) if s == a => {}
                    Some(_) => {
                        trivial = false;
                        break;
                    }
                }
            }
            if trivial && let Some(s) = same {
                rep[p.0 as usize] = s;
                changed = true;
            }
        }
    }
    if changed {
        apply(f, &rep);
    }
    changed
}

// ---------------------------------------------------------------------------------- branches

fn branches(f: &mut Func) -> bool {
    let mut changed = false;
    for b in 0..f.blocks.len() {
        let Some(t) = f.blocks[b].term.clone() else { continue };
        let new = match &t {
            Term::Branch(c, t1, a1, t2, a2) => {
                if let Some(Const::Bool(k)) = const_of(f, *c) {
                    Some(if *k { Term::Jump(*t1, a1.clone()) } else { Term::Jump(*t2, a2.clone()) })
                } else if t1 == t2 && a1 == a2 {
                    Some(Term::Jump(*t1, a1.clone()))
                } else if let ValueDef::Inst(Inst::Un(UnOp::Not, x)) = &f.values[c.0 as usize].def {
                    Some(Term::Branch(*x, *t2, a2.clone(), *t1, a1.clone()))
                } else {
                    None
                }
            }
            Term::Switch(v, cases, d) => {
                if let Some(Const::Int(i)) = const_of(f, *v)
                    && *i > -(LIM as i128)
                    && *i < LIM as i128
                {
                    let target = cases.iter().find(|(k, _)| *k as i128 == *i).map(|(_, b)| *b).unwrap_or(*d);
                    Some(Term::Jump(target, vec![]))
                } else {
                    let kept: Vec<(u32, BlockId)> = cases.iter().filter(|(_, t)| t != d).cloned().collect();
                    if kept.is_empty() {
                        Some(Term::Jump(*d, vec![]))
                    } else if kept.len() != cases.len() {
                        Some(Term::Switch(*v, kept, *d))
                    } else {
                        None
                    }
                }
            }
            _ => None,
        };
        if let Some(n) = new {
            f.blocks[b].term = Some(n);
            changed = true;
        }
    }
    changed | facts(f)
}

/// A block entered only from the true (false) edge of a `branch` on `c` knows `c` is true (false):
/// its terminator uses a constant instead, which lets jumps be threaded and tests removed.
fn facts(f: &mut Func) -> bool {
    let nb = f.blocks.len();
    let mut count = vec![0usize; nb];
    for b in 0..nb {
        if let Some(t) = &f.blocks[b].term {
            for (target, _) in edges(t) {
                count[target.0 as usize] += 1;
            }
        }
    }
    let mut changed = false;
    for b in 0..nb {
        let Some(Term::Branch(c, t1, a1, t2, a2)) = f.blocks[b].term.clone() else { continue };
        if const_of(f, c).is_some() {
            continue;
        }
        // The arguments of each edge.
        let (mut n1, mut n2) = (a1.clone(), a2.clone());
        for (args, truth) in [(&mut n1, true), (&mut n2, false)] {
            if args.contains(&c) {
                let ty = f.ty(c);
                let k = f.push(BlockId(b as u32), Inst::Const(Const::Bool(truth)), ty);
                for a in args.iter_mut() {
                    if *a == c {
                        *a = k;
                    }
                }
                changed = true;
            }
        }
        if n1 != a1 || n2 != a2 {
            f.blocks[b].term = Some(Term::Branch(c, t1, n1, t2, n2));
        }
        for (target, truth) in [(t1, true), (t2, false)] {
            let ti = target.0 as usize;
            if ti == 0 || ti == b || count[ti] != 1 {
                continue;
            }
            let Some(term) = f.blocks[ti].term.clone() else { continue };
            if !term.uses().contains(&c) {
                continue;
            }
            let ty = f.ty(c);
            let k = f.push(target, Inst::Const(Const::Bool(truth)), ty);
            f.blocks[ti].term = Some(remap_term(&term, &|v| if v == c { k } else { v }));
            changed = true;
        }
    }
    changed
}

// ---------------------------------------------------------------------------------- cfg

fn prune(f: &mut Func) -> bool {
    let before = f.blocks.len();
    f.remove_unreachable();
    f.blocks.len() != before
}

fn cfg(f: &mut Func) -> bool {
    let mut changed = prune(f);
    changed |= thread(f);
    changed |= merge(f);
    changed |= prune(f);
    changed
}

/// Are the parameters of block `b` used by nothing but its terminator?
fn params_local(f: &Func, b: usize) -> bool {
    let ps = &f.blocks[b].params;
    if ps.is_empty() {
        return true;
    }
    let mine = |v: &Value| ps.contains(v);
    for (bi, blk) in f.blocks.iter().enumerate() {
        for &v in &blk.insts {
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def
                && i.uses().iter().any(mine)
            {
                return false;
            }
        }
        if bi != b
            && let Some(t) = &blk.term
            && t.uses().iter().any(mine)
        {
            return false;
        }
    }
    true
}

/// Where an edge into block `t` with arguments `args` can go directly: through an empty block that
/// jumps on, or that branches on a parameter this edge sets to a constant.
fn forward(f: &Func, t: BlockId, args: &[Value], from: usize, plain: bool, local: &mut Vec<Option<bool>>) -> Option<(BlockId, Vec<Value>)> {
    let ti = t.0 as usize;
    if ti == 0 || ti == from || !f.blocks[ti].insts.is_empty() {
        return None;
    }
    let blk = &f.blocks[ti];
    let target = match blk.term.as_ref()? {
        Term::Jump(c, cargs) if c.0 as usize != ti => (*c, cargs.clone()),
        Term::Branch(cond, t1, a1, t2, a2) => {
            let k = blk.params.iter().position(|p| p == cond)?;
            let Some(Const::Bool(bv)) = const_of(f, *args.get(k)?) else { return None };
            let (c, ca) = if *bv { (*t1, a1) } else { (*t2, a2) };
            if c.0 as usize == ti {
                return None;
            }
            (c, ca.clone())
        }
        _ => return None,
    };
    if local[ti].is_none() {
        local[ti] = Some(params_local(f, ti));
    }
    if local[ti] != Some(true) {
        return None;
    }
    let new: Vec<Value> = target
        .1
        .iter()
        .map(|a| match blk.params.iter().position(|p| p == a) {
            Some(i) => args[i],
            None => *a,
        })
        .collect();
    if plain && !new.is_empty() {
        return None;
    }
    Some((target.0, new))
}

fn thread(f: &mut Func) -> bool {
    let n = f.blocks.len();
    let mut changed = false;
    let mut local: Vec<Option<bool>> = vec![None; n];
    for p in 0..n {
        let Some(term) = f.blocks[p].term.clone() else { continue };
        let plain = matches!(term, Term::Switch(..));
        let mut es = edges(&term);
        let mut touched = false;
        for e in es.iter_mut() {
            if let Some(next) = forward(f, e.0, &e.1, p, plain, &mut local) {
                *e = next;
                touched = true;
                // New uses of values: what was local to a block may not be any more.
                local = vec![None; n];
            }
        }
        if touched {
            f.blocks[p].term = Some(with_edges(&term, &es));
            changed = true;
        }
    }
    changed
}

/// Merge a block into its only predecessor when that one jumps to it.
fn merge(f: &mut Func) -> bool {
    let n = f.blocks.len();
    // Number of edges into each block, and the block of the last one.
    let mut count = vec![0usize; n];
    let mut pred = vec![0usize; n];
    for b in 0..n {
        if let Some(t) = &f.blocks[b].term {
            for (target, _) in edges(t) {
                count[target.0 as usize] += 1;
                pred[target.0 as usize] = b;
            }
        }
    }
    let mut rep = identity(f);
    let mut changed = false;
    for b in 1..n {
        if count[b] != 1 {
            continue;
        }
        let p = pred[b];
        if p == b {
            continue;
        }
        let Some(Term::Jump(target, args)) = f.blocks[p].term.clone() else { continue };
        if target.0 as usize != b {
            continue;
        }
        let params = std::mem::take(&mut f.blocks[b].params);
        for (i, q) in params.iter().enumerate() {
            rep[q.0 as usize] = find(&rep, args[i].0);
        }
        let insts = std::mem::take(&mut f.blocks[b].insts);
        f.blocks[p].insts.extend(insts);
        let term = f.blocks[b].term.take();
        f.blocks[b].term = Some(Term::Unreachable);
        if let Some(t) = &term {
            for (s, _) in edges(t) {
                if pred[s.0 as usize] == b {
                    pred[s.0 as usize] = p;
                }
            }
        }
        f.blocks[p].term = term;
        changed = true;
    }
    if changed {
        apply(f, &rep);
    }
    changed
}

// ---------------------------------------------------------------------------------- dce

const PURE_BUILTINS: &[&str] = &["list", "len", "concat", "eq", "cmp", "show"];

/// Can the instruction be dropped when its result is unused: no effect, and it cannot trap?
fn is_pure(f: &Func, cx: &TyCtx, inst: &Inst) -> bool {
    match inst {
        Inst::Const(_) | Inst::Tuple(_) | Inst::TupleGet(..) | Inst::Struct(..) | Inst::Field(..) | Inst::SetField(..) | Inst::Variant(..) | Inst::Tag(_) | Inst::VariantField(..) | Inst::Closure(..) => true,
        Inst::Un(op, a) => match op {
            UnOp::Not | UnOp::BitNot => true,
            UnOp::Neg => matches!(cx.get(f.ty(*a)), Ty::Float(_)),
        },
        Inst::Bin(op, a, b) => match op {
            BinOp::And | BinOp::Or | BinOp::Xor | BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => true,
            BinOp::Add | BinOp::Sub | BinOp::Mul => matches!(cx.get(f.ty(*a)), Ty::Float(_)),
            BinOp::Div | BinOp::Rem => match cx.get(f.ty(*a)) {
                Ty::Float(_) => true,
                Ty::Int(_) => matches!(const_of(f, *b), Some(Const::Int(i)) if *i > 0 && *i < LIM as i128),
                _ => false,
            },
            BinOp::Shl | BinOp::Shr => match cx.get(f.ty(*a)) {
                Ty::Int(t) => matches!(const_of(f, *b), Some(Const::Int(i)) if *i >= 0 && *i < t.bits() as i128),
                _ => false,
            },
        },
        Inst::Builtin(name, _) => PURE_BUILTINS.contains(&name.as_str()),
        _ => false,
    }
}

/// Remove unused pure instructions and unused block parameters (also those that only feed
/// each other around a loop).
fn dce(f: &mut Func, cx: &TyCtx) -> bool {
    let nv = f.values.len();
    let nb = f.blocks.len();
    let mut live = vec![false; nv];
    let mut work: Vec<u32> = vec![];
    // Arguments received by each block parameter.
    let mut incoming: Vec<Vec<Vec<Value>>> = f.blocks.iter().map(|b| vec![vec![]; b.params.len()]).collect();
    for blk in &f.blocks {
        if let Some(t) = &blk.term {
            for (target, args) in edges(t) {
                for (i, a) in args.iter().enumerate() {
                    incoming[target.0 as usize][i].push(*a);
                }
            }
        }
    }
    let mark = |v: Value, live: &mut Vec<bool>, work: &mut Vec<u32>| {
        if !live[v.0 as usize] {
            live[v.0 as usize] = true;
            work.push(v.0);
        }
    };
    for p in f.blocks[0].params.clone() {
        mark(p, &mut live, &mut work);
    }
    for blk in &f.blocks {
        for &v in &blk.insts {
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def
                && !is_pure(f, cx, i)
            {
                mark(v, &mut live, &mut work);
            }
        }
        match &blk.term {
            Some(Term::Branch(c, ..)) => mark(*c, &mut live, &mut work),
            Some(Term::Switch(v, ..)) => mark(*v, &mut live, &mut work),
            Some(Term::Return(v)) => mark(*v, &mut live, &mut work),
            _ => {}
        }
    }
    while let Some(v) = work.pop() {
        match &f.values[v as usize].def {
            ValueDef::Inst(i) => {
                for u in i.uses() {
                    mark(u, &mut live, &mut work);
                }
            }
            ValueDef::Param(b, i) => {
                for a in incoming[b.0 as usize][*i as usize].clone() {
                    mark(a, &mut live, &mut work);
                }
            }
        }
    }
    let mut changed = false;
    let mut strip: Vec<Vec<usize>> = vec![vec![]; nb];
    for b in 0..nb {
        let before = f.blocks[b].insts.len();
        let kept: Vec<Value> = f.blocks[b].insts.iter().copied().filter(|v| live[v.0 as usize]).collect();
        if kept.len() != before {
            changed = true;
            f.blocks[b].insts = kept;
        }
        for (i, p) in f.blocks[b].params.iter().enumerate() {
            if !live[p.0 as usize] {
                strip[b].push(i);
                changed = true;
            }
        }
    }
    strip_params(f, &strip);
    changed
}

// ---------------------------------------------------------------------------------- compact

/// Drop the values no block refers to, keeping the order of the others.
fn compact(f: &mut Func) {
    let nv = f.values.len();
    let mut used = vec![false; nv];
    for blk in &f.blocks {
        for p in &blk.params {
            used[p.0 as usize] = true;
        }
        for v in &blk.insts {
            used[v.0 as usize] = true;
        }
    }
    if used.iter().all(|u| *u) {
        return;
    }
    let mut map = vec![0u32; nv];
    let mut next = 0u32;
    for v in 0..nv {
        if used[v] {
            map[v] = next;
            next += 1;
        }
    }
    let r = |v: Value| Value(map[v.0 as usize]);
    let old = std::mem::take(&mut f.values);
    f.values = old
        .into_iter()
        .enumerate()
        .filter(|(i, _)| used[*i])
        .map(|(_, vd)| ValueData { ty: vd.ty, def: match &vd.def { ValueDef::Inst(i) => ValueDef::Inst(remap_inst(i, &r)), other => other.clone() } })
        .collect();
    for blk in &mut f.blocks {
        blk.params = blk.params.iter().map(|p| r(*p)).collect();
        blk.insts = blk.insts.iter().map(|p| r(*p)).collect();
        if let Some(t) = &blk.term {
            blk.term = Some(remap_term(t, &r));
        }
    }
}

// ---------------------------------------------------------------------------------- sroa

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Struct(crate::types::AdtId),
    Tuple,
}

/// Where a field of an aggregate that reaches a block parameter comes from: a value, or the same
/// field of the parameter itself (a loop that did not change it).
#[derive(Clone, Copy)]
enum Src {
    V(Value),
    Q(usize),
}

/// The kind and size of the aggregate `a` if it is built by a constructor, or by `set_field`s on one
/// or on `p` itself; `Ok(None)` for `p`; `Err` for anything else.
fn kind_of(f: &Func, a: Value, p: Value, depth: u32) -> Result<Option<(Kind, usize)>, ()> {
    if a == p {
        return Ok(None);
    }
    if depth > 8 {
        return Err(());
    }
    match &f.values[a.0 as usize].def {
        ValueDef::Inst(Inst::Struct(adt, xs)) => Ok(Some((Kind::Struct(*adt), xs.len()))),
        ValueDef::Inst(Inst::Tuple(xs)) => Ok(Some((Kind::Tuple, xs.len()))),
        ValueDef::Inst(Inst::SetField(s, _, _)) => kind_of(f, *s, p, depth + 1),
        _ => Err(()),
    }
}

/// The `n` fields of `a` (see `kind_of`).
fn srcs_of(f: &Func, a: Value, p: Value, n: usize, depth: u32) -> Option<Vec<Src>> {
    if a == p {
        return Some((0..n).map(Src::Q).collect());
    }
    if depth > 8 {
        return None;
    }
    match &f.values[a.0 as usize].def {
        ValueDef::Inst(Inst::Struct(_, xs)) | ValueDef::Inst(Inst::Tuple(xs)) => Some(xs.iter().map(|x| Src::V(*x)).collect()),
        ValueDef::Inst(Inst::SetField(s, i, y)) => {
            let mut r = srcs_of(f, *s, p, n, depth + 1)?;
            if *i as usize >= n {
                return None;
            }
            r[*i as usize] = Src::V(*y);
            Some(r)
        }
        _ => None,
    }
}

struct Split {
    b: usize,
    i: usize,
    p: Value,
    kind: Kind,
    tys: Vec<crate::types::TyId>,
}

/// A block parameter that holds a struct or tuple built right before every jump to the block, and
/// that is read field by field, becomes one parameter per field. The value itself is rebuilt from
/// the new parameters at the start of the block; when nothing uses it whole, that is removed again.
fn sroa(f: &mut Func) -> bool {
    let nb = f.blocks.len();
    let mut proj = vec![0u32; f.values.len()];
    for blk in &f.blocks {
        for &v in &blk.insts {
            if let ValueDef::Inst(Inst::Field(a, _) | Inst::TupleGet(a, _)) = &f.values[v.0 as usize].def {
                proj[a.0 as usize] += 1;
            }
        }
    }
    let mut incoming: Vec<Vec<Vec<Value>>> = f.blocks.iter().map(|b| vec![vec![]; b.params.len()]).collect();
    for blk in &f.blocks {
        if let Some(t) = &blk.term {
            for (target, args) in edges(t) {
                for (i, a) in args.iter().enumerate() {
                    incoming[target.0 as usize][i].push(*a);
                }
            }
        }
    }
    let mut plan: Vec<Split> = vec![];
    for b in 1..nb {
        for i in 0..f.blocks[b].params.len() {
            let p = f.blocks[b].params[i];
            if proj[p.0 as usize] == 0 {
                continue;
            }
            let args = &incoming[b][i];
            let mut kind: Option<(Kind, usize)> = None;
            let mut good = true;
            for &a in args {
                match kind_of(f, a, p, 0) {
                    Ok(None) => {}
                    Ok(Some(k)) => match kind {
                        None => kind = Some(k),
                        Some(k0) if k0 == k => {}
                        _ => good = false,
                    },
                    Err(()) => good = false,
                }
                if !good {
                    break;
                }
            }
            let Some((kd, n)) = kind else { continue };
            if !good || n == 0 || n > 8 {
                continue;
            }
            let mut tys: Vec<Option<crate::types::TyId>> = vec![None; n];
            for &a in args {
                let Some(srcs) = srcs_of(f, a, p, n, 0) else {
                    good = false;
                    break;
                };
                for k in 0..n {
                    if let Src::V(x) = srcs[k] {
                        let t = f.ty(x);
                        match tys[k] {
                            None => tys[k] = Some(t),
                            Some(t0) if t0 == t => {}
                            _ => good = false,
                        }
                    }
                }
            }
            if !good || tys.iter().any(|t| t.is_none()) {
                continue;
            }
            plan.push(Split { b, i, p, kind: kd, tys: tys.into_iter().map(|t| t.unwrap()).collect() });
        }
    }
    if plan.is_empty() {
        return false;
    }
    // The new parameters, after the old ones.
    let mut qs_of: Vec<Vec<Value>> = vec![];
    let mut by_block: Vec<Vec<usize>> = vec![vec![]; nb];
    for (pi, sp) in plan.iter().enumerate() {
        let mut qs = vec![];
        for &t in &sp.tys {
            let idx = f.blocks[sp.b].params.len() as u32;
            let q = Value(f.values.len() as u32);
            f.values.push(ValueData { ty: t, def: ValueDef::Param(BlockId(sp.b as u32), idx) });
            f.blocks[sp.b].params.push(q);
            qs.push(q);
        }
        qs_of.push(qs);
        by_block[sp.b].push(pi);
    }
    // The fields travel on every edge too.
    for b in 0..nb {
        let Some(t) = f.blocks[b].term.clone() else { continue };
        let mut es = edges(&t);
        let mut touched = false;
        for e in es.iter_mut() {
            for &pi in &by_block[e.0.0 as usize] {
                let sp = &plan[pi];
                let a = e.1[sp.i];
                let srcs = srcs_of(f, a, sp.p, sp.tys.len(), 0).expect("checked");
                for s in srcs {
                    e.1.push(match s {
                        Src::V(x) => x,
                        Src::Q(j) => qs_of[pi][j],
                    });
                }
                touched = true;
            }
        }
        if touched {
            f.blocks[b].term = Some(with_edges(&t, &es));
        }
    }
    // The old parameters become the rebuilt values.
    let mut strip: Vec<Vec<usize>> = vec![vec![]; nb];
    let mut at = vec![0usize; nb];
    for (pi, sp) in plan.iter().enumerate() {
        let qs = qs_of[pi].clone();
        f.values[sp.p.0 as usize].def = ValueDef::Inst(match sp.kind {
            Kind::Struct(adt) => Inst::Struct(adt, qs),
            Kind::Tuple => Inst::Tuple(qs),
        });
        f.blocks[sp.b].insts.insert(at[sp.b], sp.p);
        at[sp.b] += 1;
        strip[sp.b].push(sp.i);
    }
    strip_params(f, &strip);
    true
}

// ---------------------------------------------------------------------------------- inline

/// Calls between the functions of a program.
struct CallInfo {
    /// Callees before callers.
    order: Vec<usize>,
    /// In a cycle of calls (or calling itself).
    recursive: Vec<bool>,
    /// Call sites, closures and entry points that refer to the function (closures and entry points count twice).
    sites: Vec<u32>,
    /// Size, whether it cannot be copied (no terminator, `asm`) and whether it has a loop: known once the function
    /// is done, which is before anything inlines it.
    sizes: Vec<usize>,
    blocked: Vec<bool>,
    loops: Vec<bool>,
}

struct Tarjan<'a> {
    succ: &'a [Vec<usize>],
    index: Vec<usize>,
    low: Vec<usize>,
    on: Vec<bool>,
    stack: Vec<usize>,
    next: usize,
    order: Vec<usize>,
    recursive: Vec<bool>,
}

impl Tarjan<'_> {
    fn strong(&mut self, v: usize) {
        self.index[v] = self.next;
        self.low[v] = self.next;
        self.next += 1;
        self.stack.push(v);
        self.on[v] = true;
        for k in 0..self.succ[v].len() {
            let w = self.succ[v][k];
            if self.index[w] == usize::MAX {
                self.strong(w);
                self.low[v] = self.low[v].min(self.low[w]);
            } else if self.on[w] {
                self.low[v] = self.low[v].min(self.index[w]);
            }
        }
        if self.low[v] == self.index[v] {
            let mut comp = vec![];
            loop {
                let w = self.stack.pop().unwrap();
                self.on[w] = false;
                comp.push(w);
                if w == v {
                    break;
                }
            }
            let rec = comp.len() > 1 || self.succ[v].contains(&v);
            for w in comp {
                self.recursive[w] = rec;
                self.order.push(w);
            }
        }
    }
}

impl CallInfo {
    fn new(prog: &Program) -> CallInfo {
        let n = prog.funcs.len();
        let mut succ: Vec<Vec<usize>> = vec![vec![]; n];
        let mut sites = vec![0u32; n];
        for (i, f) in prog.funcs.iter().enumerate() {
            for blk in &f.blocks {
                for &v in &blk.insts {
                    match &f.values[v.0 as usize].def {
                        ValueDef::Inst(Inst::Call(g, _)) => {
                            succ[i].push(g.0 as usize);
                            sites[g.0 as usize] += 1;
                        }
                        ValueDef::Inst(Inst::Closure(g, _)) => sites[g.0 as usize] += 2,
                        _ => {}
                    }
                }
            }
        }
        let roots = prog.main.iter().copied().chain(prog.tests.iter().map(|t| t.1)).chain(prog.props.iter().map(|t| t.1)).chain(prog.comptime.iter().map(|t| t.0));
        for r in roots {
            sites[r.0 as usize] += 2;
        }
        let mut t = Tarjan { succ: &succ, index: vec![usize::MAX; n], low: vec![0; n], on: vec![false; n], stack: vec![], next: 0, order: vec![], recursive: vec![false; n] };
        for v in 0..n {
            if t.index[v] == usize::MAX {
                t.strong(v);
            }
        }
        CallInfo { order: t.order, recursive: t.recursive, sites, sizes: vec![0; n], blocked: vec![false; n], loops: vec![false; n] }
    }

    /// Note what inlining needs to know about function `fi`, which is finished.
    fn record(&mut self, fi: usize, f: &Func) {
        self.sizes[fi] = size(f);
        let asm = f.blocks.iter().any(|b| b.insts.iter().any(|v| matches!(f.values[v.0 as usize].def, ValueDef::Inst(Inst::Asm(_)))));
        self.blocked[fi] = asm || f.blocks.iter().any(|b| b.term.is_none());
        self.loops[fi] = has_loop(f);
    }
}

/// Instructions and blocks (one per terminator).
fn size(f: &Func) -> usize {
    f.blocks.iter().map(|b| b.insts.len() + 1).sum()
}

/// A callee at most this big is inlined at every call site...
const SMALL: usize = 12;
/// ...and this big when the call is in a loop.
const SMALL_LOOP: usize = 40;
/// Nothing is inlined into a function bigger than this (unless it is `@inline`): such functions are
/// straight-line code that is run once, and the compiler spends more time on them than on any other.
const BIG: usize = 1500;
/// A callee called from one place only is inlined if it is at most this big.
const SINGLE: usize = 150;
/// An `@inline` callee is inlined if it is at most this big.
const FORCED: usize = 2000;

fn eligible(callee: &Func, gi: usize, info: &CallInfo, in_loop: bool) -> bool {
    if info.recursive[gi] || info.blocked[gi] {
        return false;
    }
    let s = info.sizes[gi];
    if callee.inline {
        return s <= FORCED;
    }
    // A loop in the middle of the caller costs registers; the call it saves is cheap beside it.
    if info.loops[gi] {
        return false;
    }
    s <= (if in_loop { SMALL_LOOP } else { SMALL }) || (info.sites[gi] == 1 && s <= SINGLE)
}

/// The stretches of a block between a `x = field s.i` and a later `set_field s.i = y` (positions strictly
/// inside count): `s.items.push(g(v))`, `s.asm.emit(b)`. Reference counting turns such a pair into
/// `take_field`/`put_field`, so that the field is updated in place instead of copied, when everything
/// in between is straight-line code that only reads `s`; a call there that is replaced by a copy of the
/// callee's body, with its branches or its own updates, would break that and every update would copy.
fn update_hulls(f: &Func, b: usize) -> Vec<(usize, usize)> {
    let insts = &f.blocks[b].insts;
    let mut first: std::collections::HashMap<(u32, u32), usize> = std::collections::HashMap::new();
    let mut hull: std::collections::HashMap<(u32, u32), (usize, usize)> = std::collections::HashMap::new();
    for (pos, v) in insts.iter().enumerate() {
        match &f.values[v.0 as usize].def {
            ValueDef::Inst(Inst::Field(s, i)) => {
                first.entry((s.0, *i)).or_insert(pos);
            }
            ValueDef::Inst(Inst::SetField(s, i, _)) => {
                if let Some(&lo) = first.get(&(s.0, *i)) {
                    hull.insert((s.0, *i), (lo, pos));
                }
            }
            _ => {}
        }
    }
    hull.into_values().collect()
}

/// Does the control flow have a cycle: an edge to a block that does not come after its source in reverse postorder?
fn has_loop(f: &Func) -> bool {
    let order = f.rpo();
    let mut pos = vec![usize::MAX; f.blocks.len()];
    for (i, b) in order.iter().enumerate() {
        pos[b.0 as usize] = i;
    }
    for b in &order {
        if let Some(t) = &f.blocks[b.0 as usize].term {
            for s in t.successors() {
                if pos[s.0 as usize] <= pos[b.0 as usize] {
                    return true;
                }
            }
        }
    }
    false
}

/// The blocks inside a loop: those from the target to the source of an edge that goes back in reverse postorder.
fn loop_blocks(f: &Func) -> Vec<bool> {
    let order = f.rpo();
    let mut pos = vec![usize::MAX; f.blocks.len()];
    for (i, b) in order.iter().enumerate() {
        pos[b.0 as usize] = i;
    }
    let mut inside = vec![false; f.blocks.len()];
    for (i, b) in order.iter().enumerate() {
        if let Some(t) = &f.blocks[b.0 as usize].term {
            for s in t.successors() {
                let head = pos[s.0 as usize];
                if head <= i {
                    for j in head..=i {
                        inside[order[j].0 as usize] = true;
                    }
                }
            }
        }
    }
    inside
}

/// Inline the calls of `f` (function number `me`) to callees that are eligible, while `f` stays within
/// one and a half times its size (and 40 more).
fn inline_into(f: &mut Func, me: usize, funcs: &[Func], info: &CallInfo) {
    let orig = size(f);
    let cap = orig + orig / 2 + 40;
    let mut cur = orig;
    let n0 = f.blocks.len();
    let in_loop = loop_blocks(f);
    // Calls in loops first: they are the ones worth the room.
    for round in 0..2 {
        for b in 0..n0 {
            if in_loop[b] != (round == 0) {
                continue;
            }
            let hulls = update_hulls(f, b);
            let mut k = f.blocks[b].insts.len();
            while k > 0 {
                k -= 1;
                let v = f.blocks[b].insts[k];
                let ValueDef::Inst(Inst::Call(g, args)) = f.values[v.0 as usize].def.clone() else { continue };
                let gi = g.0 as usize;
                if gi == me {
                    continue;
                }
                let callee = &funcs[gi];
                if callee.blocks.is_empty() || args.len() != callee.blocks[0].params.len() {
                    continue;
                }
                let s = info.sizes[gi];
                if !eligible(callee, gi, info, in_loop[b]) || (orig > BIG && !callee.inline) || cur + s + 2 > cap || hulls.iter().any(|h| h.0 < k && k < h.1) {
                    continue;
                }
                inline_call(f, b, k, &args, callee);
                cur += s + 2;
            }
        }
    }
}

/// Replace the call at position `k` of block `b` by a copy of `callee`: the block is split there, the
/// copy's `return`s jump to the second half, whose first parameter is the call's result.
fn inline_call(f: &mut Func, b: usize, k: usize, args: &[Value], callee: &Func) {
    let v = f.blocks[b].insts[k];
    let tail = f.new_block();
    let rest = f.blocks[b].insts.split_off(k + 1);
    f.blocks[b].insts.truncate(k);
    let term = f.blocks[b].term.take();
    let ti = tail.0 as usize;
    f.blocks[ti].insts = rest;
    f.blocks[ti].term = term;
    f.blocks[ti].params = vec![v];
    f.values[v.0 as usize].def = ValueDef::Param(tail, 0);
    let base = f.blocks.len() as u32;
    for _ in 0..callee.blocks.len() {
        f.new_block();
    }
    let mut map = vec![u32::MAX; callee.values.len()];
    for (i, p) in callee.blocks[0].params.iter().enumerate() {
        map[p.0 as usize] = args[i].0;
    }
    // New values first (an operand may be defined in a block that comes later), then their operands.
    for (cb, blk) in callee.blocks.iter().enumerate() {
        let nb = base as usize + cb;
        if cb != 0 {
            for (i, p) in blk.params.iter().enumerate() {
                let nv = Value(f.values.len() as u32);
                f.values.push(ValueData { ty: callee.values[p.0 as usize].ty, def: ValueDef::Param(BlockId(nb as u32), i as u32) });
                f.blocks[nb].params.push(nv);
                map[p.0 as usize] = nv.0;
            }
        }
        for &iv in &blk.insts {
            let nv = Value(f.values.len() as u32);
            f.values.push(ValueData { ty: callee.values[iv.0 as usize].ty, def: callee.values[iv.0 as usize].def.clone() });
            f.blocks[nb].insts.push(nv);
            map[iv.0 as usize] = nv.0;
        }
    }
    let r = |x: Value| Value(map[x.0 as usize]);
    let blk_of = |t: BlockId| BlockId(base + t.0);
    for (cb, blk) in callee.blocks.iter().enumerate() {
        let nb = base as usize + cb;
        for i in 0..blk.insts.len() {
            let nv = f.blocks[nb].insts[i];
            if let ValueDef::Inst(inst) = f.values[nv.0 as usize].def.clone() {
                f.values[nv.0 as usize].def = ValueDef::Inst(remap_inst(&inst, &r));
            }
        }
        let new = match blk.term.as_ref().unwrap() {
            Term::Return(x) => Term::Jump(tail, vec![r(*x)]),
            Term::Jump(t, a) => Term::Jump(blk_of(*t), a.iter().map(|x| r(*x)).collect()),
            Term::Branch(c, x, a, y, bb) => Term::Branch(r(*c), blk_of(*x), a.iter().map(|x| r(*x)).collect(), blk_of(*y), bb.iter().map(|x| r(*x)).collect()),
            Term::Switch(s, cs, d) => Term::Switch(r(*s), cs.iter().map(|(k, t)| (*k, blk_of(*t))).collect(), blk_of(*d)),
            other => other.clone(),
        };
        f.blocks[nb].term = Some(new);
    }
    f.blocks[b].term = Some(Term::Jump(BlockId(base), vec![]));
}

// ---------------------------------------------------------------------------------- vsplit

/// A constant of type `t` to pass where a variant has no such field, if the type has a cheap one.
fn default_const(cx: &TyCtx, t: crate::types::TyId) -> Option<Const> {
    match cx.get(t) {
        Ty::Int(_) => Some(Const::Int(0)),
        Ty::Float(_) => Some(Const::Float(0.0)),
        Ty::Bool => Some(Const::Bool(false)),
        Ty::Char => Some(Const::Char('\0')),
        Ty::Unit => Some(Const::Unit),
        Ty::Str => Some(Const::Str(String::new())),
        _ => None,
    }
}

struct VSplit {
    b: usize,
    i: usize,
    p: Value,
    /// The type of the tag, when it is read.
    tag: Option<crate::types::TyId>,
    /// The (variant, field) pairs that are read, with their types.
    fields: Vec<(u32, u32, crate::types::TyId)>,
    tag_uses: Vec<Value>,
    field_uses: Vec<(Value, u32, u32)>,
}

/// A block parameter that holds an enum value built right before every jump to the block, and that is
/// only asked for its variant and the fields of variants (`match`), becomes a parameter for the variant
/// index and one for each field that is read. A variant without such a field passes a constant.
fn vsplit(f: &mut Func, cx: &TyCtx) -> bool {
    let nv = f.values.len();
    let nb = f.blocks.len();
    let mut esc = vec![false; nv];
    let mut tag_uses: Vec<Vec<Value>> = vec![vec![]; nv];
    let mut field_uses: Vec<Vec<(Value, u32, u32)>> = vec![vec![]; nv];
    for blk in &f.blocks {
        for &v in &blk.insts {
            match &f.values[v.0 as usize].def {
                ValueDef::Inst(Inst::Tag(a)) => tag_uses[a.0 as usize].push(v),
                ValueDef::Inst(Inst::VariantField(a, vi, fi)) => field_uses[a.0 as usize].push((v, *vi, *fi)),
                ValueDef::Inst(other) => {
                    for u in other.uses() {
                        esc[u.0 as usize] = true;
                    }
                }
                ValueDef::Param(..) => {}
            }
        }
        if let Some(t) = &blk.term {
            match t {
                Term::Branch(c, ..) => esc[c.0 as usize] = true,
                Term::Switch(s, ..) => esc[s.0 as usize] = true,
                Term::Return(r) => esc[r.0 as usize] = true,
                _ => {}
            }
            for (target, args) in edges(t) {
                for (j, a) in args.iter().enumerate() {
                    if f.blocks[target.0 as usize].params.get(j) != Some(a) {
                        esc[a.0 as usize] = true;
                    }
                }
            }
        }
    }
    let mut incoming: Vec<Vec<Vec<Value>>> = f.blocks.iter().map(|b| vec![vec![]; b.params.len()]).collect();
    for blk in &f.blocks {
        if let Some(t) = &blk.term {
            for (target, args) in edges(t) {
                for (i, a) in args.iter().enumerate() {
                    incoming[target.0 as usize][i].push(*a);
                }
            }
        }
    }
    let mut plan: Vec<VSplit> = vec![];
    for b in 1..nb {
        for i in 0..f.blocks[b].params.len() {
            let p = f.blocks[b].params[i];
            let pu = p.0 as usize;
            if esc[pu] || (tag_uses[pu].is_empty() && field_uses[pu].is_empty()) {
                continue;
            }
            let mut adt = None;
            let mut good = true;
            let mut built: Vec<(u32, Vec<Value>)> = vec![];
            for &a in &incoming[b][i] {
                if a == p {
                    continue;
                }
                match &f.values[a.0 as usize].def {
                    ValueDef::Inst(Inst::Variant(d, vj, xs)) if adt.is_none() || adt == Some(*d) => {
                        adt = Some(*d);
                        built.push((*vj, xs.clone()));
                    }
                    _ => good = false,
                }
            }
            if !good || built.is_empty() {
                continue;
            }
            let mut fields: Vec<(u32, u32, crate::types::TyId)> = vec![];
            for &(v, vi, fi) in &field_uses[pu] {
                if !fields.iter().any(|(a, b2, _)| *a == vi && *b2 == fi) {
                    fields.push((vi, fi, f.ty(v)));
                }
            }
            let tag = tag_uses[pu].first().map(|v| f.ty(*v));
            if fields.len() + usize::from(tag.is_some()) > 6 {
                continue;
            }
            // Every variant that does not have a field that is read needs a constant for it.
            for (vj, xs) in &built {
                for &(vi, fi, t) in &fields {
                    if vi == *vj {
                        if xs.get(fi as usize).map(|x| f.ty(*x)) != Some(t) {
                            good = false;
                        }
                    } else if default_const(cx, t).is_none() {
                        good = false;
                    }
                }
            }
            if !good {
                continue;
            }
            plan.push(VSplit { b, i, p, tag, fields, tag_uses: tag_uses[pu].clone(), field_uses: field_uses[pu].clone() });
        }
    }
    if plan.is_empty() {
        return false;
    }
    // The new parameters, after the old ones: the tag, then the fields.
    let mut qs_of: Vec<Vec<Value>> = vec![];
    let mut by_block: Vec<Vec<usize>> = vec![vec![]; nb];
    for (pi, sp) in plan.iter().enumerate() {
        let tys: Vec<crate::types::TyId> = sp.tag.iter().copied().chain(sp.fields.iter().map(|x| x.2)).collect();
        let mut qs = vec![];
        for t in tys {
            let idx = f.blocks[sp.b].params.len() as u32;
            let q = Value(f.values.len() as u32);
            f.values.push(ValueData { ty: t, def: ValueDef::Param(BlockId(sp.b as u32), idx) });
            f.blocks[sp.b].params.push(q);
            qs.push(q);
        }
        qs_of.push(qs);
        by_block[sp.b].push(pi);
    }
    // They travel on every edge: constants for the tag and for the fields of other variants.
    for b in 0..nb {
        let Some(t) = f.blocks[b].term.clone() else { continue };
        let mut es = edges(&t);
        let mut touched = false;
        for e in es.iter_mut() {
            for &pi in &by_block[e.0.0 as usize] {
                let sp = &plan[pi];
                let a = e.1[sp.i];
                let qs = &qs_of[pi];
                let mut extra: Vec<Value> = vec![];
                let (vj, xs) = if a == sp.p {
                    (None, vec![])
                } else {
                    let ValueDef::Inst(Inst::Variant(_, vj, xs)) = f.values[a.0 as usize].def.clone() else { unreachable!() };
                    (Some(vj), xs)
                };
                let mut k = 0;
                if let Some(t) = sp.tag {
                    extra.push(match vj {
                        None => qs[0],
                        Some(vj) => f.push(BlockId(b as u32), Inst::Const(Const::Int(vj as i128)), t),
                    });
                    k = 1;
                }
                for (n, &(vi, fi, t)) in sp.fields.iter().enumerate() {
                    extra.push(match vj {
                        None => qs[k + n],
                        Some(vj) if vj == vi => xs[fi as usize],
                        Some(_) => f.push(BlockId(b as u32), Inst::Const(default_const(cx, t).expect("checked")), t),
                    });
                }
                e.1.extend(extra);
                touched = true;
            }
        }
        if touched {
            f.blocks[b].term = Some(with_edges(&t, &es));
        }
    }
    // The uses of the old parameters read the new ones; the old ones go.
    let mut rep = identity(f);
    let mut strip: Vec<Vec<usize>> = vec![vec![]; nb];
    for (pi, sp) in plan.iter().enumerate() {
        let qs = &qs_of[pi];
        let k = usize::from(sp.tag.is_some());
        for &v in &sp.tag_uses {
            rep[v.0 as usize] = qs[0].0;
        }
        for &(v, vi, fi) in &sp.field_uses {
            let n = sp.fields.iter().position(|(a, b2, _)| *a == vi && *b2 == fi).unwrap();
            rep[v.0 as usize] = qs[k + n].0;
        }
        strip[sp.b].push(sp.i);
    }
    apply(f, &rep);
    strip_params(f, &strip);
    true
}

// ---------------------------------------------------------------------------------- loops

/// Blocks reachable from the entry without entering `skip`.
fn reach_without(f: &Func, skip: usize) -> Vec<bool> {
    let mut seen = vec![false; f.blocks.len()];
    if skip == 0 {
        return seen;
    }
    seen[0] = true;
    let mut stack = vec![0usize];
    while let Some(b) = stack.pop() {
        if let Some(t) = &f.blocks[b].term {
            for s in t.successors() {
                let s = s.0 as usize;
                if s != skip && !seen[s] {
                    seen[s] = true;
                    stack.push(s);
                }
            }
        }
    }
    seen
}

/// A natural loop: its header, the blocks of its body (the header included) and the block that
/// enters the header from outside, which ends in a jump to it.
struct Loop {
    head: usize,
    body: Vec<bool>,
    pre: usize,
}

/// The loops of `f` that have a single outside entry, inner loops before the loops around them.
fn find_loops(f: &Func) -> Vec<Loop> {
    let nb = f.blocks.len();
    let order = f.rpo();
    let mut pos = vec![usize::MAX; nb];
    for (i, b) in order.iter().enumerate() {
        pos[b.0 as usize] = i;
    }
    let mut preds: Vec<Vec<usize>> = vec![vec![]; nb];
    for b in &order {
        if let Some(t) = &f.blocks[b.0 as usize].term {
            for s in t.successors() {
                preds[s.0 as usize].push(b.0 as usize);
            }
        }
    }
    let mut out = vec![];
    for hb in order.iter().rev() {
        let h = hb.0 as usize;
        if h == 0 || !preds[h].iter().any(|&p| pos[p] >= pos[h]) {
            continue;
        }
        let r = reach_without(f, h);
        let latches: Vec<usize> = preds[h].iter().copied().filter(|&p| !r[p]).collect();
        if latches.is_empty() {
            continue;
        }
        let mut body = vec![false; nb];
        body[h] = true;
        let mut stack = vec![];
        for &l in &latches {
            if !body[l] {
                body[l] = true;
                stack.push(l);
            }
        }
        while let Some(b) = stack.pop() {
            for &p in &preds[b] {
                if !body[p] {
                    body[p] = true;
                    stack.push(p);
                }
            }
        }
        // A loop that can be entered elsewhere than at its header is left alone.
        if (0..nb).any(|b| body[b] && b != h && r[b]) {
            continue;
        }
        let outside: Vec<usize> = preds[h].iter().copied().filter(|&p| !body[p]).collect();
        if outside.len() != 1 || !matches!(&f.blocks[outside[0]].term, Some(Term::Jump(t, _)) if t.0 as usize == h) {
            continue;
        }
        out.push(Loop { head: h, body, pre: outside[0] });
    }
    out
}

/// Instructions that can move out of a loop: no effect, no trap, no allocation.
fn hoistable(f: &Func, cx: &TyCtx, inst: &Inst) -> bool {
    match inst {
        Inst::Bin(..) | Inst::Un(..) => is_pure(f, cx, inst),
        Inst::Tag(_) | Inst::Field(..) | Inst::TupleGet(..) => true,
        Inst::Builtin(name, _) => matches!(name.as_str(), "len" | "List.len" | "Str.len"),
        _ => false,
    }
}

/// Move the instructions of the loop whose operands do not change in it to the block before it.
/// A constant operand is copied there (the constant stays for its other users).
fn hoist(f: &mut Func, cx: &TyCtx, lp: &Loop, pos: &[usize]) -> bool {
    let nb = f.blocks.len();
    let mut def_in = vec![usize::MAX; f.values.len()];
    for (b, blk) in f.blocks.iter().enumerate() {
        for p in &blk.params {
            def_in[p.0 as usize] = b;
        }
        for v in &blk.insts {
            def_in[v.0 as usize] = b;
        }
    }
    let mut blocks: Vec<usize> = (0..nb).filter(|&b| lp.body[b]).collect();
    blocks.sort_by_key(|&b| pos[b]);
    let mut changed = false;
    for b in blocks {
        for v in f.blocks[b].insts.clone() {
            let ValueDef::Inst(inst) = f.values[v.0 as usize].def.clone() else { continue };
            if !hoistable(f, cx, &inst) {
                continue;
            }
            let inside = |u: Value, f: &Func, def_in: &[usize]| def_in[u.0 as usize] != usize::MAX && lp.body[def_in[u.0 as usize]] && const_of(f, u).is_none();
            if inst.uses().iter().any(|&u| inside(u, f, &def_in)) {
                continue;
            }
            let mut copies: Vec<(Value, Value)> = vec![];
            for u in inst.uses() {
                if def_in[u.0 as usize] != usize::MAX && lp.body[def_in[u.0 as usize]] && !copies.iter().any(|c| c.0 == u) {
                    let c = const_of(f, u).cloned().unwrap();
                    let ty = f.ty(u);
                    let k = f.push(BlockId(lp.pre as u32), Inst::Const(c), ty);
                    def_in.push(lp.pre);
                    copies.push((u, k));
                }
            }
            if !copies.is_empty() {
                let moved = remap_inst(&inst, &|u| copies.iter().find(|c| c.0 == u).map_or(u, |c| c.1));
                f.values[v.0 as usize].def = ValueDef::Inst(moved);
            }
            f.blocks[b].insts.retain(|&x| x != v);
            f.blocks[lp.pre].insts.push(v);
            def_in[v.0 as usize] = lp.pre;
            changed = true;
        }
    }
    changed
}

/// `for i in 0..xs.len() { ... xs[i] ... }`: a counter that starts at a constant from zero up, only grows
/// by positive constants, and is below `len(xs)` where the body runs, indexes `xs` within bounds.
fn unchecked_indexing(f: &mut Func, cx: &TyCtx, lp: &Loop) -> bool {
    let nb = f.blocks.len();
    let h = lp.head;
    let Some(Term::Branch(c, t, _, _, _)) = f.blocks[h].term.clone() else { return false };
    let t = t.0 as usize;
    if !lp.body[t] {
        return false;
    }
    let ValueDef::Inst(Inst::Bin(op, x, y)) = f.values[c.0 as usize].def.clone() else { return false };
    let (i, n) = match op {
        BinOp::Lt => (x, y),
        BinOp::Gt => (y, x),
        _ => return false,
    };
    let ValueDef::Param(pb, k) = f.values[i.0 as usize].def else { return false };
    if pb.0 as usize != h || int_ty(f, cx, i).is_none() {
        return false;
    }
    let k = k as usize;
    // The length is that of a list.
    let ValueDef::Inst(Inst::Builtin(len, ys)) = f.values[n.0 as usize].def.clone() else { return false };
    if (len != "List.len" && len != "len") || ys.len() != 1 {
        return false;
    }
    // The body is entered from the test only.
    let mut entries = 0;
    for b in 0..nb {
        if let Some(term) = &f.blocks[b].term {
            entries += term.successors().iter().filter(|s| s.0 as usize == t).count();
        }
    }
    if entries != 1 {
        return false;
    }
    // The counter starts at a constant from zero up and grows by a positive constant on every back edge.
    let Some(Term::Jump(_, start)) = f.blocks[lp.pre].term.clone() else { return false };
    if !kint(f, cx, start[k]).is_some_and(|c0| c0 >= 0) {
        return false;
    }
    for b in 0..nb {
        if !lp.body[b] {
            continue;
        }
        let Some(term) = f.blocks[b].term.clone() else { continue };
        for (target, args) in edges(&term) {
            if target.0 as usize != h {
                continue;
            }
            let ValueDef::Inst(Inst::Bin(BinOp::Add, a, b2)) = f.values[args[k].0 as usize].def.clone() else { return false };
            let step = if a == i { b2 } else if b2 == i { a } else { return false };
            if !kint(f, cx, step).is_some_and(|s| s >= 1) {
                return false;
            }
        }
    }
    // Blocks where `i < n` holds: those that only the true edge of the test leads to.
    let r = reach_without(f, t);
    let mut changed = false;
    for b in 0..nb {
        if !lp.body[b] || (b != t && r[b]) {
            continue;
        }
        for v in f.blocks[b].insts.clone() {
            if let ValueDef::Inst(Inst::Builtin(name, args)) = &f.values[v.0 as usize].def
                && name == "index"
                && args[1] == i
                && args[0] == ys[0]
            {
                let args = args.clone();
                f.values[v.0 as usize].def = ValueDef::Inst(Inst::Builtin("index_unchecked".into(), args));
                changed = true;
            }
        }
    }
    changed
}

fn loops(f: &mut Func, cx: &TyCtx) -> bool {
    let ls = find_loops(f);
    if ls.is_empty() {
        return false;
    }
    let order = f.rpo();
    let mut pos = vec![usize::MAX; f.blocks.len()];
    for (i, b) in order.iter().enumerate() {
        pos[b.0 as usize] = i;
    }
    let mut changed = false;
    for lp in &ls {
        changed |= hoist(f, cx, lp, &pos);
    }
    for lp in &ls {
        changed |= unchecked_indexing(f, cx, lp);
    }
    changed
}
