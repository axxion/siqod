//! Reference-count insertion (in the style of Perceus, Reinking et al. 2021).
//!
//! Every heap value has exactly one owner at each program point. An
//! instruction either *consumes* an operand (takes over its reference) or
//! *borrows* it. From precise liveness:
//! - a consumed operand that is still needed afterwards is `dup`ed first,
//! - an owned value is `drop`ped right after its last use,
//! - values that die on a control-flow edge are dropped at the start of the
//!   successor (critical edges are split first so that this is well defined).
//!
//! Ownership follows the language: `x: T` parameters are borrowed, `own` and
//! `mut` parameters are owned, results, block parameters and field loads are
//! owned. Constructors, `return`, block arguments and copy-on-write updates
//! consume their operands; reads, comparisons and borrowed arguments borrow.

use std::collections::{HashMap, HashSet};

use crate::sir::{BlockId, Func, Inst, Program, Term, Value, ValueDef};
use crate::tyctx::TyCtx;
use crate::types::{AdtKind, Ty, TyId};

/// Does a value of this type live on the heap (and so carry a reference count)?
pub fn is_heap(cx: &TyCtx, t: TyId) -> bool {
    match cx.get(t) {
        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Unit | Ty::Never | Ty::Error | Ty::Var(_) | Ty::Param(_) | Ty::Const(_) => false,
        // Raw pointers are addresses, not owned objects.
        Ty::Builtin(crate::types::Builtin::Ptr, _) => false,
        // SIMD vectors are register values.
        Ty::Builtin(crate::types::Builtin::Vec, _) => false,
        // Enums without payloads are plain tags.
        Ty::Adt(id, _) => match &cx.adt(*id).kind {
            AdtKind::Enum(vs) => vs.iter().any(|v| !v.fields.is_empty()),
            AdtKind::Struct(_) => true,
        },
        _ => true,
    }
}

/// Library operations that take over their first argument (they return the updated value).
fn builtin_consumes(name: &str, i: usize) -> bool {
    i == 0 && (name == "index_set" || name == "task.sys_box" || name.rsplit('.').next().is_some_and(|m| crate::lower::MUTATING_BUILTINS.contains(&m)) && name.contains('.'))
}

pub fn insert(prog: &mut Program, cx: &TyCtx) {
    let borrowed: Vec<Vec<bool>> = prog.funcs.iter().map(|f| f.borrowed.clone()).collect();
    for f in &mut prog.funcs {
        split_edges(f);
        take_fields(f, cx, &borrowed);
        insert_func(f, cx, &borrowed);
    }
}

/// Find `x = field s.i` ... `set_field s.i = y` pairs around a consuming update of `x`
/// (`s.items.push(v)`, or a call that takes it as a `mut` or `own` argument: `s.asm.emit(b)`), and turn them into `take_field`/`put_field`, which update a unique
/// struct's field in place instead of copying a field that looks shared only because the
/// struct still points at it. Both instructions must see the same count for `s`, so the
/// struct has to be owned here, not used between them, and dead after the second.
fn take_fields(f: &mut Func, cx: &TyCtx, borrowed: &[Vec<bool>]) {
    let nb = f.blocks.len();
    // Where each value is defined, and every use of it as (block, position; usize::MAX for the terminator).
    let mut def_block: HashMap<Value, usize> = HashMap::new();
    let mut uses: HashMap<Value, Vec<(usize, usize)>> = HashMap::new();
    for (b, blk) in f.blocks.iter().enumerate() {
        for &p in &blk.params {
            def_block.insert(p, b);
        }
        for (k, &v) in blk.insts.iter().enumerate() {
            def_block.insert(v, b);
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def {
                for u in i.uses() {
                    uses.entry(u).or_default().push((b, k));
                }
            }
        }
        if let Some(t) = &blk.term {
            for u in term_uses(t) {
                uses.entry(u).or_default().push((b, usize::MAX));
            }
        }
    }
    let entry_borrowed: HashSet<Value> = f.blocks[0].params.iter().zip(&f.borrowed).filter(|(_, b)| **b).map(|(v, _)| *v).collect();
    let mut rewrites = vec![];
    for b in 0..nb {
        let insts = f.blocks[b].insts.clone();
        for (p, &put) in insts.iter().enumerate() {
            let ValueDef::Inst(Inst::SetField(s, i, _)) = &f.values[put.0 as usize].def else { continue };
            let (s, i) = (*s, *i);
            if entry_borrowed.contains(&s) {
                continue;
            }
            // The nearest earlier `field s.i` in this block.
            let Some(q) = (0..p).rev().find(|&q| matches!(&f.values[insts[q].0 as usize].def, ValueDef::Inst(Inst::Field(s2, j)) if *s2 == s && *j == i)) else { continue };
            let take = insts[q];
            // Between the two, nothing else touches the struct, except observers: reads of its other
            // fields and calls that only borrow it and return plain data (the arguments of
            // `s.asm.emit(s.frame, s.mem(i))`). Those cannot keep a reference to the struct.
            let all = uses.get(&s).cloned().unwrap_or_default();
            let s_adt = match cx.get(f.values[s.0 as usize].ty) {
                Ty::Adt(id, _) => Some(*id),
                _ => None,
            };
            let observer = |uk: usize| {
                if uk == usize::MAX {
                    return false;
                }
                let v = insts[uk];
                match &f.values[v.0 as usize].def {
                    ValueDef::Inst(Inst::Field(s2, j)) => *s2 == s && *j != i,
                    ValueDef::Inst(Inst::Call(fid, args)) => {
                        let modes = &borrowed[fid.0 as usize];
                        (0..args.len()).all(|j| modes.get(j).copied().unwrap_or(true)) && plain_data(cx, f.values[v.0 as usize].ty, s_adt, &mut vec![])
                    }
                    _ => false,
                }
            };
            if all.iter().any(|&(ub, uk)| ub == b && uk > q && uk < p && !observer(uk)) {
                continue;
            }
            // The taken field is used once: consumed by an update between the two.
            let taken = uses.get(&take).cloned().unwrap_or_default();
            let [(tb, tk)] = taken[..] else { continue };
            let consumed = tb == b
                && tk > q
                && tk < p
                && match &f.values[insts[tk].0 as usize].def {
                    ValueDef::Inst(Inst::Builtin(n, args)) => args.first() == Some(&take) && builtin_consumes(n, 0),
                    // A user function that takes the field over (a `mut` or `own` parameter), exactly once.
                    ValueDef::Inst(Inst::Call(fid, args)) => {
                        let modes = &borrowed[fid.0 as usize];
                        args.iter().filter(|a| **a == take).count() == 1 && args.iter().enumerate().any(|(j, a)| *a == take && !modes.get(j).copied().unwrap_or(true))
                    }
                    _ => false,
                };
            if !consumed {
                continue;
            }
            // The struct is dead after the second: not used later in the block, and not
            // reachable from here in any block that reads it (its definition kills it).
            if all.iter().any(|&(ub, uk)| ub == b && (uk == usize::MAX || uk > p)) {
                continue;
            }
            let home = def_block.get(&s).copied().unwrap_or(0);
            let mut seen = vec![false; nb];
            let mut stack: Vec<usize> = f.blocks[b].term.as_ref().map(|t| t.successors().iter().map(|x| x.0 as usize).collect()).unwrap_or_default();
            let mut live = false;
            while let Some(c) = stack.pop() {
                if seen[c] || c == home {
                    continue;
                }
                seen[c] = true;
                if all.iter().any(|&(ub, _)| ub == c) {
                    live = true;
                    break;
                }
                if let Some(t) = &f.blocks[c].term {
                    stack.extend(t.successors().iter().map(|x| x.0 as usize));
                }
            }
            if live || (home == b && false) {
                continue;
            }
            rewrites.push((take, put, s, i));
        }
    }
    for (take, put, s, i) in rewrites {
        let ValueDef::Inst(Inst::SetField(_, _, y)) = f.values[put.0 as usize].def.clone() else { continue };
        f.values[take.0 as usize].def = ValueDef::Inst(Inst::TakeField(s, i));
        f.values[put.0 as usize].def = ValueDef::Inst(Inst::PutField(s, i, y));
    }
}

/// Whether a value of type `t` can hold neither a closure nor (a part of) a struct of the ADT `avoid`:
/// so a function returning it cannot have kept a reference to that struct.
fn plain_data(cx: &TyCtx, t: TyId, avoid: Option<crate::types::AdtId>, seen: &mut Vec<crate::types::AdtId>) -> bool {
    match cx.get(t) {
        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Bytes | Ty::Unit | Ty::Never | Ty::Const(_) | Ty::Param(_) => true,
        Ty::Tuple(ts) | Ty::Builtin(_, ts) => ts.iter().all(|x| plain_data(cx, *x, avoid, seen)),
        Ty::Adt(id, ts) => {
            if Some(*id) == avoid {
                return false;
            }
            if !ts.iter().all(|x| plain_data(cx, *x, avoid, seen)) {
                return false;
            }
            if seen.contains(id) {
                return true;
            }
            seen.push(*id);
            match &cx.adt(*id).kind {
                AdtKind::Struct(fields) => fields.iter().all(|fd| plain_data(cx, fd.ty, avoid, seen)),
                AdtKind::Enum(vs) => vs.iter().all(|v| v.fields.iter().all(|fd| plain_data(cx, fd.ty, avoid, seen))),
            }
        }
        Ty::Fn { .. } | Ty::Dyn(_) | Ty::Var(_) | Ty::Error => false,
    }
}

/// Split critical edges and move branch arguments onto trampoline blocks, so
/// that every edge into a block with several predecessors comes from a block
/// with a single successor, and `Branch`/`Switch` carry no arguments.
pub fn split_edges(f: &mut Func) {
    let preds = f.preds();
    let n = f.blocks.len();
    for b in 0..n {
        let Some(term) = f.blocks[b].term.clone() else { continue };
        let tramp = |f: &mut Func, target: BlockId, args: Vec<Value>| -> BlockId {
            if args.is_empty() && preds[target.0 as usize].len() <= 1 {
                return target;
            }
            let nb = f.new_block();
            f.blocks[nb.0 as usize].term = Some(Term::Jump(target, args));
            nb
        };
        let new = match term {
            Term::Branch(c, t, ta, e, ea) => {
                let t2 = tramp(f, t, ta);
                let e2 = tramp(f, e, ea);
                Term::Branch(c, t2, vec![], e2, vec![])
            }
            Term::Switch(v, cases, d) => {
                let cases = cases.into_iter().map(|(k, t)| (k, tramp(f, t, vec![]))).collect();
                let d2 = tramp(f, d, vec![]);
                Term::Switch(v, cases, d2)
            }
            other => other,
        };
        f.blocks[b].term = Some(new);
    }
}

/// Operands of an instruction, split into consumed and borrowed.
fn operand_modes(inst: &Inst, borrowed: &[Vec<bool>]) -> (Vec<Value>, Vec<Value>) {
    let (mut c, mut b) = (vec![], vec![]);
    match inst {
        Inst::Struct(_, xs) | Inst::Tuple(xs) | Inst::Variant(_, _, xs) | Inst::Closure(_, xs) => c.extend(xs),
        Inst::Reuse(old, _, _, xs) => {
            c.push(*old);
            c.extend(xs);
        }
        Inst::SetField(v, _, x) | Inst::PutField(v, _, x) => c.extend([*v, *x]),
        Inst::Call(fid, args) => {
            let modes = &borrowed[fid.0 as usize];
            for (i, a) in args.iter().enumerate() {
                if modes.get(i).copied().unwrap_or(true) { b.push(*a) } else { c.push(*a) }
            }
        }
        Inst::Builtin(name, args) => {
            for (i, a) in args.iter().enumerate() {
                if name == "list" || builtin_consumes(name, i) { c.push(*a) } else { b.push(*a) }
            }
        }
        Inst::Dup(_) | Inst::Drop(_) => {}
        other => b.extend(other.uses()),
    }
    (c, b)
}

fn insert_func(f: &mut Func, cx: &TyCtx, borrowed: &[Vec<bool>]) {
    let heap: Vec<bool> = f.values.iter().map(|v| is_heap(cx, v.ty)).collect();
    // Borrowed parameters are never owned here: consuming them needs a `dup`, and they are never dropped.
    let entry_params = f.blocks[0].params.clone();
    let not_owned: HashSet<Value> = entry_params.iter().zip(&f.borrowed).filter(|(_, b)| **b).map(|(v, _)| *v).collect();
    let is_rc = |v: &Value| heap[v.0 as usize];

    // Block-level liveness of heap values.
    let order = f.rpo();
    let nb = f.blocks.len();
    let mut gen_kill: Vec<(HashSet<Value>, HashSet<Value>)> = vec![Default::default(); nb];
    for &b in &order {
        let blk = &f.blocks[b.0 as usize];
        let (g, k) = &mut gen_kill[b.0 as usize];
        k.extend(blk.params.iter().copied());
        for &v in &blk.insts {
            if let ValueDef::Inst(i) = &f.values[v.0 as usize].def {
                for u in i.uses() {
                    if is_rc(&u) && !k.contains(&u) {
                        g.insert(u);
                    }
                }
            }
            k.insert(v);
        }
        for u in term_uses(blk.term.as_ref().unwrap()) {
            if is_rc(&u) && !k.contains(&u) {
                g.insert(u);
            }
        }
    }
    let mut live_in: Vec<HashSet<Value>> = vec![HashSet::new(); nb];
    let mut live_out: Vec<HashSet<Value>> = vec![HashSet::new(); nb];
    let mut changed = true;
    while changed {
        changed = false;
        for &b in order.iter().rev() {
            let bi = b.0 as usize;
            let mut out = HashSet::new();
            for s in f.blocks[bi].term.as_ref().unwrap().successors() {
                out.extend(live_in[s.0 as usize].iter().copied());
            }
            let (g, k) = &gen_kill[bi];
            let mut inn: HashSet<Value> = out.difference(k).copied().collect();
            inn.extend(g.iter().copied());
            if inn != live_in[bi] || out != live_out[bi] {
                live_in[bi] = inn;
                live_out[bi] = out;
                changed = true;
            }
        }
    }
    f.borrowed_loads = borrowed_loads(f, &heap, &not_owned, &live_out, borrowed);
    let preds = f.preds();
    let unit = f.values.iter().find(|v| matches!(cx.get(v.ty), Ty::Unit)).map(|v| v.ty).unwrap_or(cx.common.unit);

    for &b in &order {
        let bi = b.0 as usize;
        let mut live: HashSet<Value> = live_out[bi].clone();
        // Rebuilt instruction list, collected in reverse.
        let mut rev: Vec<Inst> = vec![];
        let mut rev_vals: Vec<Option<Value>> = vec![];
        let push = |rev: &mut Vec<Inst>, rv: &mut Vec<Option<Value>>, i: Inst| {
            rev.push(i);
            rv.push(None);
        };
        // Terminator: `return` and jump arguments are consumed.
        let consumed: Vec<Value> = match f.blocks[bi].term.as_ref().unwrap() {
            Term::Return(v) => vec![*v],
            Term::Jump(_, args) => args.clone(),
            _ => vec![],
        };
        let mut seen: HashMap<Value, usize> = HashMap::new();
        for v in consumed.iter().filter(|v| is_rc(v)) {
            *seen.entry(*v).or_default() += 1;
        }
        let mut seen_sorted: Vec<(Value, usize)> = seen.iter().map(|(v, k)| (*v, *k)).collect();
        seen_sorted.sort();
        for (v, k) in &seen_sorted {
            let dups = if not_owned.contains(v) { *k } else { k - 1 + usize::from(live.contains(v)) };
            for _ in 0..dups {
                push(&mut rev, &mut rev_vals, Inst::Dup(*v));
            }
        }
        let _ = &seen;
        live.extend(seen.keys().copied());
        // Instructions, backwards.
        let insts = f.blocks[bi].insts.clone();
        for &r in insts.iter().rev() {
            let ValueDef::Inst(inst) = f.values[r.0 as usize].def.clone() else { continue };
            let mut after: Vec<Inst> = vec![];
            if is_rc(&r) && !live.contains(&r) {
                after.push(Inst::Drop(r));
            }
            live.remove(&r);
            let (cons, bor) = operand_modes(&inst, borrowed);
            let mut mult: HashMap<Value, usize> = HashMap::new();
            for v in cons.iter().filter(|v| is_rc(v)) {
                *mult.entry(*v).or_default() += 1;
            }
            let mut bor: Vec<Value> = bor.into_iter().filter(|v| is_rc(v)).collect();
            bor.sort();
            bor.dedup();
            let mut mult_sorted: Vec<(Value, usize)> = mult.iter().map(|(v, k)| (*v, *k)).collect();
            mult_sorted.sort();
            let mut before: Vec<Inst> = vec![];
            for (v, k) in &mult_sorted {
                let still_needed = live.contains(v) || bor.contains(v);
                let dups = if not_owned.contains(v) { *k } else { k - 1 + usize::from(still_needed) };
                for _ in 0..dups {
                    before.push(Inst::Dup(*v));
                }
            }
            for v in &bor {
                if !live.contains(v) && !mult.contains_key(v) && !not_owned.contains(v) {
                    after.push(Inst::Drop(*v));
                }
            }
            live.extend(mult_sorted.iter().map(|(v, _)| *v));
            live.extend(bor.iter().copied());
            for i in after.into_iter().rev() {
                push(&mut rev, &mut rev_vals, i);
            }
            rev.push(inst);
            rev_vals.push(Some(r));
            for i in before.into_iter().rev() {
                push(&mut rev, &mut rev_vals, i);
            }
        }
        // Block start: unused parameters, and values that die on the incoming edge.
        let mut start: Vec<Inst> = vec![];
        for p in f.blocks[bi].params.clone() {
            if is_rc(&p) && !live.contains(&p) && !not_owned.contains(&p) {
                start.push(Inst::Drop(p));
            }
        }
        if preds[bi].len() == 1 {
            let p = preds[bi][0].0 as usize;
            let mut dying: Vec<Value> = live_out[p].iter().filter(|v| !live_in[bi].contains(v) && !not_owned.contains(v)).copied().collect();
            dying.sort();
            start.extend(dying.into_iter().map(Inst::Drop));
        }
        // Materialize: new values for inserted instructions.
        let mut new_insts: Vec<Value> = vec![];
        for i in start {
            new_insts.push(f_push(f, i, unit));
        }
        for (inst, existing) in rev.into_iter().zip(rev_vals).rev() {
            match existing {
                Some(v) => new_insts.push(v),
                None => new_insts.push(f_push(f, inst, unit)),
            }
        }
        f.blocks[bi].insts = new_insts;
    }
}

/// The loads (`field`, `tuple_get`, `variant_field`) whose value the native code reads without a reference
/// of its own (`Func::borrowed_loads`): the value is never consumed, and the aggregate it comes from holds
/// it wherever it is used. That is, at each use the aggregate is a borrowed parameter, is used later or is
/// borrowed by the same instruction (so its drop comes after), and no `take_field` of it runs while the
/// loaded value is live. The program keeps its `drop`s of such values (the interpreters count them); the
/// code generator leaves out the `dup` of the load and those `drop`s.
fn borrowed_loads(f: &Func, heap: &[bool], not_owned: &HashSet<Value>, live_out: &[HashSet<Value>], borrowed: &[Vec<bool>]) -> Vec<bool> {
    let n = f.values.len();
    // Per candidate: the aggregate, and the field (`None` for a variant's).
    let mut parent: Vec<Option<(Value, Option<u32>)>> = vec![None; n];
    for (x, vd) in f.values.iter().enumerate() {
        if !heap[x] {
            continue;
        }
        parent[x] = match &vd.def {
            ValueDef::Inst(Inst::Field(s, i) | Inst::TupleGet(s, i)) => Some((*s, Some(*i))),
            ValueDef::Inst(Inst::VariantField(s, _, _)) => Some((*s, None)),
            _ => None,
        };
    }
    if parent.iter().all(|p| p.is_none()) {
        return vec![];
    }
    let mut ok: Vec<bool> = parent.iter().map(|p| p.is_some()).collect();
    for blk in &f.blocks {
        for &r in &blk.insts {
            if let ValueDef::Inst(inst) = &f.values[r.0 as usize].def {
                for c in operand_modes(inst, borrowed).0 {
                    ok[c.0 as usize] = false;
                }
            }
        }
        match blk.term.as_ref() {
            Some(Term::Return(v)) => ok[v.0 as usize] = false,
            Some(Term::Jump(_, args)) => args.iter().for_each(|a| ok[a.0 as usize] = false),
            _ => {}
        }
    }
    for (b, blk) in f.blocks.iter().enumerate() {
        let mut live: HashSet<Value> = live_out[b].clone();
        if let Some(t) = &blk.term {
            live.extend(term_uses(t).into_iter().filter(|u| heap[u.0 as usize]));
        }
        for &r in blk.insts.iter().rev() {
            let ValueDef::Inst(inst) = &f.values[r.0 as usize].def else { continue };
            let bor = operand_modes(inst, borrowed).1;
            for u in inst.uses() {
                let Some((s, _)) = parent[u.0 as usize] else { continue };
                if ok[u.0 as usize] && !(not_owned.contains(&s) || live.contains(&s) || bor.contains(&s)) {
                    ok[u.0 as usize] = false;
                }
            }
            if let Inst::TakeField(s, j) | Inst::TakeVariantField(s, _, j) = inst {
                let field = if matches!(inst, Inst::TakeField(..)) { Some(*j) } else { None };
                for x in &live {
                    if let Some((p, i)) = parent[x.0 as usize]
                        && p == *s
                        && (field.is_none() || i.is_none() || i == field)
                    {
                        ok[x.0 as usize] = false;
                    }
                }
            }
            live.remove(&r);
            live.extend(inst.uses().into_iter().filter(|u| heap[u.0 as usize]));
        }
    }
    ok
}

/// Create a value for an inserted instruction without placing it in a block.
fn f_push(f: &mut Func, inst: Inst, ty: TyId) -> Value {
    let v = Value(f.values.len() as u32);
    f.values.push(crate::sir::ValueData { ty, def: ValueDef::Inst(inst), at: 0 });
    v
}

fn term_uses(t: &Term) -> Vec<Value> {
    match t {
        Term::Jump(_, a) => a.clone(),
        Term::Branch(c, _, a, _, b) => std::iter::once(*c).chain(a.iter().copied()).chain(b.iter().copied()).collect(),
        Term::Switch(v, _, _) => vec![*v],
        Term::Return(v) => vec![*v],
        _ => vec![],
    }
}
