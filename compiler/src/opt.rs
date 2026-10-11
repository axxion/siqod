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
//! - `DCE`: removal of unused pure instructions and of unused block parameters.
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
pub const ALL: u32 = 31;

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
            "all" => ALL,
            "none" | "" => 0,
            other => return Err(format!("unknown optimization pass `{other}`; expected fold, params, branch, cfg, dce, all or none")),
        };
    }
    Ok(mask)
}

pub fn run(prog: &mut Program, cx: &TyCtx, passes: u32) {
    if passes == 0 {
        return;
    }
    for f in &mut prog.funcs {
        optimize(f, cx, passes);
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
