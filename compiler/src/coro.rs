//! Functions that wait become stackless state machines (`docs/design.md` §7). This runs after
//! reference counting, on the program the interpreter and the code generator both take, so tasks
//! need neither threads nor stacks of their own: the scheduler of `std.task` is Siqod code that
//! runs frames.
//!
//! **Analysis.** A function *suspends* when it waits (`task.sys_suspend`, `net.sys_yield`), calls
//! a function that suspends, or calls a closure of a *frame shape*. A shape is a closure type
//! without its effects (parameter and result types); it is a frame shape when a closure of that
//! shape suspends. Closures of a frame shape all follow the frame convention, whatever their body
//! does, because a call cannot tell them apart; the two sets grow together to a fixed point.
//!
//! **Frames.** The frame of a suspending function `f` is an enum: variant 0 holds the result,
//! 1 the parameters before the start, `2 + k` the values live across suspension point `k` and,
//! for a call, the frame of the callee it waits for. Frames own what they hold (borrowed
//! parameters are taken over: the frame releases them when the function returns), so a frame
//! that never finishes is released like any value.
//!
//! **Resume.** `f` itself becomes `f(own frame) -> frame`: a `switch` on the variant, which
//! takes the values of the state out of the frame and continues; at a suspension point, and at
//! the end, it builds the next frame in the memory of the one it was given (`Reuse`: frames are
//! allocated at the size of their largest variant), so a function allocates its frame once per
//! call, when its caller starts it. A call of a suspending `g` builds `g`'s start frame and resumes it
//! until it is done (variant 0), storing it in `f`'s frame meanwhile. Values defined before a
//! point and used after it get a second definition where they are reloaded; uses are rewired to
//! the reaching definition (block parameters where definitions meet).
//!
//! **Closures.** A closure of a frame shape is built on `g$start`, which returns the frame as a
//! closure `|| -> task.Next[T]`: calling it runs a step and gives `Done(result)`, `More(rest)`, or
//! `Again` when the closure itself goes on (its frame stayed in the same word).
//! A suspending `g` steps through `g$step` over its boxed frame; any other through `g$lazy`, which
//! runs it whole. `task.sys_frame(f)` (a task's body) is such a frame. A `main` (or test) that
//! suspends becomes `main$run`, which hands its frame to `task.sys_run_main`.

use crate::sir::{Block, BlockId, Const, Func, FuncId, Inst, Program, Term, Value, ValueData, ValueDef};
use crate::tyctx::TyCtx;
use crate::types::{AdtDef, AdtId, AdtKind, FieldDef, Ty, TyId, VariantDef};

/// Parameter and result types of a closure type.
type Shape = (Vec<TyId>, TyId);

fn shape(cx: &TyCtx, t: TyId) -> Option<Shape> {
    match cx.get(t) {
        Ty::Fn { params, ret, .. } => Some((params.clone(), *ret)),
        _ => None,
    }
}

fn inst_of(f: &Func, v: Value) -> Option<&Inst> {
    match &f.values[v.0 as usize].def {
        ValueDef::Inst(i) => Some(i),
        ValueDef::Param(..) => None,
    }
}

/// A wait of the scheduler: the running task stops here.
fn waits(i: &Inst) -> bool {
    matches!(i, Inst::Builtin(n, _) if n == "task.sys_suspend" || n == "net.sys_yield")
}

/// Which functions suspend, and the frame shapes in the order they were found.
pub struct Analysis {
    pub suspends: Vec<bool>,
    pub shapes: Vec<Shape>,
}

fn is_point(f: &Func, cx: &TyCtx, v: Value, a: &Analysis) -> bool {
    match inst_of(f, v) {
        Some(i) if waits(i) => true,
        Some(Inst::Call(g, _)) => a.suspends[g.0 as usize],
        Some(Inst::CallIndirect(c, _)) => shape(cx, f.ty(*c)).is_some_and(|s| a.shapes.contains(&s)),
        _ => false,
    }
}

pub fn analyze(prog: &Program, cx: &TyCtx) -> Analysis {
    let mut a = Analysis { suspends: vec![false; prog.funcs.len()], shapes: vec![] };
    loop {
        let mut changed = false;
        for (i, f) in prog.funcs.iter().enumerate() {
            if !a.suspends[i] && f.blocks.iter().any(|b| b.insts.iter().any(|&v| is_point(f, cx, v, &a))) {
                a.suspends[i] = true;
                changed = true;
            }
        }
        for f in &prog.funcs {
            for b in &f.blocks {
                for &v in &b.insts {
                    if let Some(Inst::Closure(g, _)) = inst_of(f, v)
                        && a.suspends[g.0 as usize]
                        && let Some(s) = shape(cx, f.ty(v))
                        && !a.shapes.contains(&s)
                    {
                        a.shapes.push(s);
                        changed = true;
                    }
                }
            }
        }
        if !changed {
            return a;
        }
    }
}

/// `siq sir --async`: the functions that suspend and the frame shapes.
pub fn dump(prog: &Program, cx: &TyCtx) -> String {
    let a = analyze(prog, cx);
    let mut s = String::new();
    for (i, f) in prog.funcs.iter().enumerate() {
        if a.suspends[i] {
            s.push_str(&format!("suspends {}\n", f.name));
        }
    }
    for (params, ret) in &a.shapes {
        let ps: Vec<String> = params.iter().map(|t| cx.show(*t)).collect();
        s.push_str(&format!("frames |{}| -> {}\n", ps.join(", "), cx.show(*ret)));
    }
    s
}

/// A suspension point of a function: where it is, the values live across it (in increasing
/// order) and what it waits for.
struct Point {
    block: usize,
    index: usize,
    value: Value,
    live: Vec<Value>,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Wait,
    Call(FuncId),
    Indirect,
}

/// Types the transform builds.
struct Types {
    unit: TyId,
    next: AdtId,
    /// Frame type of each suspending function.
    frames: Vec<Option<TyId>>,
    frame_adts: Vec<Option<AdtId>>,
    /// What each suspending function returns (its frame's `done` field).
    results: Vec<TyId>,
}

impl Types {
    fn next_of(&self, cx: &mut TyCtx, t: TyId) -> TyId {
        cx.intern(Ty::Adt(self.next, vec![t]))
    }

    /// The type of a frame as a closure, `|| -> task.Next[T]`.
    fn erased(&self, cx: &mut TyCtx, t: TyId) -> TyId {
        let next = self.next_of(cx, t);
        cx.intern(Ty::Fn { params: vec![], ret: next, effects: vec![] })
    }
}

fn push(f: &mut Func, b: usize, inst: Inst, ty: TyId, at: u32) -> Value {
    let v = Value(f.values.len() as u32);
    f.values.push(ValueData { ty, def: ValueDef::Inst(inst), at });
    f.blocks[b].insts.push(v);
    v
}

fn param(f: &mut Func, b: usize, ty: TyId) -> Value {
    let v = Value(f.values.len() as u32);
    f.values.push(ValueData { ty, def: ValueDef::Param(BlockId(b as u32), f.blocks[b].params.len() as u32), at: f.pos });
    f.blocks[b].params.push(v);
    v
}

fn new_block(f: &mut Func) -> usize {
    f.blocks.push(Block { params: vec![], insts: vec![], term: None });
    f.blocks.len() - 1
}

fn heap(cx: &TyCtx, f: &Func, v: Value) -> bool {
    crate::rc::is_heap(cx, f.ty(v))
}

/// The type a function really returns: a function with `mut` parameters returns them after its result.
fn result_ty(f: &Func) -> TyId {
    for b in &f.blocks {
        if let Some(Term::Return(v)) = &b.term {
            return f.ty(*v);
        }
    }
    f.ret
}

/// Liveness of every value (a `drop` counts as a use): the values live after instruction
/// `index` of block `block`, for each point, without the point's own value.
fn live_across(f: &Func, points: &[(usize, usize)]) -> Vec<Vec<Value>> {
    let nv = f.values.len();
    let nb = f.blocks.len();
    let mut live_in = vec![vec![false; nv]; nb];
    let succs: Vec<Vec<usize>> = f.blocks.iter().map(|b| b.term.as_ref().map(|t| t.successors().iter().map(|s| s.0 as usize).collect()).unwrap_or_default()).collect();
    let live_out = |live_in: &Vec<Vec<bool>>, b: usize| -> Vec<bool> {
        let mut out = vec![false; nv];
        for &s in &succs[b] {
            for (k, x) in live_in[s].iter().enumerate() {
                if *x {
                    out[k] = true;
                }
            }
        }
        if let Some(t) = &f.blocks[b].term {
            for u in t.uses() {
                out[u.0 as usize] = true;
            }
        }
        out
    };
    let mut changed = true;
    while changed {
        changed = false;
        for b in (0..nb).rev() {
            let mut live = live_out(&live_in, b);
            for &v in f.blocks[b].insts.iter().rev() {
                live[v.0 as usize] = false;
                if let Some(i) = inst_of(f, v) {
                    for u in i.uses() {
                        live[u.0 as usize] = true;
                    }
                }
            }
            for &p in &f.blocks[b].params {
                live[p.0 as usize] = false;
            }
            if live != live_in[b] {
                live_in[b] = live;
                changed = true;
            }
        }
    }
    let mut out = vec![];
    for &(b, index) in points {
        let mut live = live_out(&live_in, b);
        let insts = &f.blocks[b].insts;
        for &v in insts[index + 1..].iter().rev() {
            live[v.0 as usize] = false;
            if let Some(i) = inst_of(f, v) {
                for u in i.uses() {
                    live[u.0 as usize] = true;
                }
            }
        }
        live[insts[index].0 as usize] = false;
        out.push((0..nv).filter(|&k| live[k]).map(|k| Value(k as u32)).collect());
    }
    out
}

pub fn transform(prog: &mut Program, cx: &mut TyCtx) {
    let a = analyze(prog, cx);
    let n = prog.funcs.len();
    let frames_built = prog.funcs.iter().any(|f| f.blocks.iter().any(|b| b.insts.iter().any(|&v| matches!(inst_of(f, v), Some(Inst::Builtin(n, _)) if n == "task.sys_frame"))));
    if !a.suspends.iter().any(|s| *s) && !frames_built {
        return;
    }
    let Some(&next) = cx.adt_by_name.get("task.Next") else { return };
    let mut ty = Types { unit: cx.common.unit, next, frames: vec![None; n], frame_adts: vec![None; n], results: prog.funcs.iter().map(result_ty).collect() };
    // Frame types first: callers need their callees' (recursion included).
    for i in 0..n {
        if a.suspends[i] {
            cx.adts.push(AdtDef { name: format!("{}$frame", prog.funcs[i].name), generics: vec![], kind: AdtKind::Enum(vec![]), item: None, public: false, c_layout: None });
            let id = AdtId(cx.adts.len() as u32 - 1);
            ty.frame_adts[i] = Some(id);
            ty.frames[i] = Some(cx.intern(Ty::Adt(id, vec![])));
        }
    }
    // Closures of a frame shape, and the helpers they need, in function order.
    let mut needs_start = vec![false; n];
    for f in &prog.funcs {
        for b in &f.blocks {
            for &v in &b.insts {
                if let Some(Inst::Closure(g, _)) = inst_of(f, v)
                    && shape(cx, f.ty(v)).is_some_and(|s| a.shapes.contains(&s))
                {
                    needs_start[g.0 as usize] = true;
                }
            }
        }
    }
    let mut roots: Vec<FuncId> = vec![];
    if let Some(m) = prog.main {
        roots.push(m);
    }
    roots.extend(prog.tests.iter().map(|t| t.1));
    roots.extend(prog.props.iter().map(|p| p.1));
    let roots: Vec<FuncId> = roots.into_iter().filter(|r| a.suspends[r.0 as usize]).collect();
    // Helper numbers: per function its start, step (or lazy); then the lazy frames of task bodies by
    // closure type; then the roots' wrappers.
    let mut next_id = n as u32;
    let mut take = || {
        next_id += 1;
        FuncId(next_id - 1)
    };
    let (mut start, mut step, mut lazy) = (vec![None; n], vec![None; n], vec![None; n]);
    for i in 0..n {
        if needs_start[i] {
            start[i] = Some(take());
        }
        if a.suspends[i] && (needs_start[i] || roots.contains(&FuncId(i as u32))) {
            step[i] = Some(take());
        }
        if !a.suspends[i] && needs_start[i] {
            lazy[i] = Some(take());
        }
    }
    let mut task_lazies: Vec<(TyId, FuncId)> = vec![];
    for f in &prog.funcs {
        for b in &f.blocks {
            for &v in &b.insts {
                if let Some(Inst::Builtin(name, args)) = inst_of(f, v)
                    && name == "task.sys_frame"
                {
                    let ft = f.ty(args[0]);
                    if !shape(cx, ft).is_some_and(|s| a.shapes.contains(&s)) && !task_lazies.iter().any(|(t, _)| *t == ft) {
                        task_lazies.push((ft, take()));
                    }
                }
            }
        }
    }
    let wrappers: Vec<FuncId> = roots.iter().map(|_| take()).collect();
    // Parameters and modes before the functions become resume functions.
    let origs: Vec<(Vec<TyId>, Vec<bool>)> = prog.funcs.iter().map(|f| (f.params.clone(), f.borrowed.clone())).collect();
    // Frames: every suspending function becomes its resume function.
    let mut plans: Vec<Option<Vec<Point>>> = (0..n).map(|_| None).collect();
    for i in 0..n {
        if a.suspends[i] {
            plans[i] = Some(prepare(&mut prog.funcs[i], cx, &a, &ty, i));
        }
    }
    for i in 0..n {
        if let Some(points) = &plans[i] {
            fill_frame(prog, cx, &mut ty, i, points);
        }
    }
    for i in 0..n {
        if let Some(points) = plans[i].take() {
            let old = std::mem::replace(&mut prog.funcs[i], Func::new(String::new(), vec![], ty.unit, vec![]));
            prog.funcs[i] = resume(old, &origs, cx, &mut ty, i, points);
        }
    }
    // Closures of frame shapes start frames; the body of a task is a frame.
    for i in 0..n {
        rewrite_closures(&mut prog.funcs[i], cx, &a, &start, &task_lazies);
    }
    // The helpers, in the order of their numbers.
    for i in 0..n {
        if let Some(s) = start[i] {
            let f = start_fn(prog, cx, &mut ty, &origs, i, step[i], lazy[i]);
            assert_eq!(prog.funcs.len() as u32, s.0);
            prog.funcs.push(f);
        }
        if let Some(s) = step[i] {
            let f = step_fn(prog, cx, &mut ty, i, s);
            prog.funcs.push(f);
        }
        if let Some(l) = lazy[i] {
            let f = lazy_fn(prog, cx, &mut ty, i, l);
            prog.funcs.push(f);
        }
    }
    for k in 0..task_lazies.len() {
        let (ft, _) = task_lazies[k];
        let f = task_lazy_fn(cx, &ty, ft, k);
        prog.funcs.push(f);
    }
    let run_main = prog.funcs.iter().position(|f| f.name == "task.sys_run_main").map(|i| FuncId(i as u32));
    for (k, &r) in roots.iter().enumerate() {
        let f = wrapper_fn(prog, cx, &mut ty, &origs, r.0 as usize, step[r.0 as usize].unwrap(), run_main.expect("std.task is lowered with a suspending main"));
        assert_eq!(prog.funcs.len() as u32, wrappers[k].0);
        prog.funcs.push(f);
        if prog.main == Some(r) {
            prog.main = Some(wrappers[k]);
        }
        for t in prog.tests.iter_mut().filter(|t| t.1 == r) {
            t.1 = wrappers[k];
        }
        for p in prog.props.iter_mut().filter(|p| p.1 == r) {
            p.1 = wrappers[k];
        }
    }
}

/// Before liveness: a `return` gives the frame of variant 0, after releasing the borrowed
/// parameters the frame holds. Then the points with the values live across them.
fn prepare(f: &mut Func, cx: &TyCtx, a: &Analysis, ty: &Types, me: usize) -> Vec<Point> {
    let frame = ty.frames[me].unwrap();
    let adt = ty.frame_adts[me].unwrap();
    let held: Vec<Value> = f.blocks[0].params.iter().enumerate().filter(|(j, p)| f.borrowed[*j] && heap(cx, f, **p)).map(|(_, p)| *p).collect();
    for b in 0..f.blocks.len() {
        if let Some(Term::Return(v)) = f.blocks[b].term.clone() {
            let at = f.values[v.0 as usize].at;
            for &p in &held {
                push(f, b, Inst::Drop(p), ty.unit, at);
            }
            let d = push(f, b, Inst::Variant(adt, 0, vec![v]), frame, at);
            f.blocks[b].term = Some(Term::Return(d));
        }
    }
    let mut at = vec![];
    let mut kinds = vec![];
    for (b, blk) in f.blocks.iter().enumerate() {
        for (k, &v) in blk.insts.iter().enumerate() {
            if is_point(f, cx, v, a) {
                at.push((b, k));
                kinds.push(match inst_of(f, v) {
                    Some(Inst::Call(g, _)) => Kind::Call(*g),
                    Some(Inst::CallIndirect(..)) => Kind::Indirect,
                    _ => Kind::Wait,
                });
            }
        }
    }
    let lives = live_across(f, &at);
    at.iter().zip(kinds).zip(lives).map(|((&(block, index), kind), live)| Point { block, index, value: f.blocks[block].insts[index], live, kind }).collect()
}

/// The variants of the frame of function `me`.
fn fill_frame(prog: &Program, cx: &mut TyCtx, ty: &mut Types, me: usize, points: &[Point]) {
    let f = &prog.funcs[me];
    let field = |t: TyId| FieldDef { name: String::new(), ty: t, public: true };
    let mut variants = vec![VariantDef { name: "done".into(), fields: vec![field(ty.results[me])], named: false }, VariantDef { name: "start".into(), fields: f.params.iter().map(|t| field(*t)).collect(), named: false }];
    for (k, p) in points.iter().enumerate() {
        let mut fields: Vec<FieldDef> = p.live.iter().map(|v| field(f.ty(*v))).collect();
        match p.kind {
            Kind::Call(g) => fields.push(field(ty.frames[g.0 as usize].unwrap())),
            Kind::Indirect => {
                let e = ty.erased(cx, f.ty(p.value));
                fields.push(field(e));
            }
            Kind::Wait => {}
        }
        variants.push(VariantDef { name: format!("at{k}"), fields, named: false });
    }
    cx.adts[ty.frame_adts[me].unwrap().0 as usize].kind = AdtKind::Enum(variants);
}

/// The resume function of suspending function `me` (see the module comment).
fn resume(old: Func, origs: &[(Vec<TyId>, Vec<bool>)], cx: &mut TyCtx, ty: &mut Types, me: usize, points: Vec<Point>) -> Func {
    let frame = ty.frames[me].unwrap();
    let adt = ty.frame_adts[me].unwrap();
    let nb = old.blocks.len();
    let mut f = Func { name: old.name.clone(), params: vec![frame], ret: frame, mut_params: vec![], borrowed: vec![false], inline: false, blocks: vec![], values: old.values.clone(), pos: old.pos, inlined: old.inlined.clone(), borrowed_loads: vec![] };
    for v in &mut f.values {
        if let ValueDef::Param(b, i) = v.def {
            v.def = ValueDef::Param(BlockId(b.0 + 1), i);
        }
    }
    let dispatch = new_block(&mut f);
    let fr = param(&mut f, dispatch, frame);
    let shift = |b: &BlockId| BlockId(b.0 + 1);
    for blk in &old.blocks {
        let term = blk.term.as_ref().map(|t| match t {
            Term::Jump(b, a) => Term::Jump(shift(b), a.clone()),
            Term::Branch(c, x, xa, y, ya) => Term::Branch(*c, shift(x), xa.clone(), shift(y), ya.clone()),
            Term::Switch(v, cases, d) => Term::Switch(*v, cases.iter().map(|(k, b)| (*k, shift(b))).collect(), shift(d)),
            other => other.clone(),
        });
        f.blocks.push(Block { params: blk.params.clone(), insts: blk.insts.clone(), term });
    }
    // The start, then one block per point reloading its state.
    let start = new_block(&mut f);
    let mut ps = vec![];
    for (j, &t) in old.params.iter().enumerate() {
        ps.push(push(&mut f, start, Inst::TakeVariantField(fr, 1, j as u32), t, 0));
    }
    f.blocks[start].term = Some(Term::Jump(BlockId(1), ps));
    let cases: Vec<usize> = points.iter().map(|_| new_block(&mut f)).collect();
    let unreachable = new_block(&mut f);
    f.blocks[unreachable].term = Some(Term::Unreachable);
    let tag = push(&mut f, dispatch, Inst::Tag(fr), cx.common.int, 0);
    let mut targets = vec![(1u32, BlockId(start as u32))];
    targets.extend(cases.iter().enumerate().map(|(k, c)| (2 + k as u32, BlockId(*c as u32))));
    f.blocks[dispatch].term = Some(Term::Switch(tag, targets, BlockId(unreachable as u32)));
    // Split the blocks at their points. Each point gets its new definitions of the live values.
    let mut defs: Vec<(Value, usize, Value)> = vec![];
    let mut current: Vec<usize> = (0..nb).map(|b| b + 1).collect();
    // Per block: the first original instruction still in `current`, and where it is there.
    let mut base = vec![0usize; nb];
    let mut shift_by = vec![0usize; nb];
    for (k, p) in points.iter().enumerate() {
        let state = 2 + k as u32;
        let at = f.values[p.value.0 as usize].at;
        let cb = current[p.block];
        let index = p.index - base[p.block] + shift_by[p.block];
        let rest: Vec<Value> = f.blocks[cb].insts.split_off(index + 1);
        f.blocks[cb].insts.pop();
        base[p.block] = p.index + 1;
        let term = f.blocks[cb].term.take();
        let live_tys: Vec<TyId> = p.live.iter().map(|v| f.ty(*v)).collect();
        // The reloading block of the point.
        let case = cases[k];
        let mut reloaded = vec![];
        for (j, &t) in live_tys.iter().enumerate() {
            reloaded.push(push(&mut f, case, Inst::TakeVariantField(fr, state, j as u32), t, 0));
        }
        let point = f.values[p.value.0 as usize].def.clone();
        let result = f.ty(p.value);
        let cont;
        match p.kind {
            Kind::Wait => {
                let suspended = push(&mut f, cb, Inst::Variant(adt, state, p.live.clone()), frame, at);
                f.blocks[cb].term = Some(Term::Return(suspended));
                cont = new_block(&mut f);
                for (j, &t) in live_tys.iter().enumerate() {
                    let d = param(&mut f, cont, t);
                    defs.push((p.live[j], cont, d));
                }
                f.blocks[case].term = Some(Term::Jump(BlockId(cont as u32), reloaded));
                f.values[p.value.0 as usize].def = ValueDef::Inst(Inst::Const(Const::Unit));
                f.blocks[cont].insts.push(p.value);
            }
            Kind::Call(_) | Kind::Indirect => {
                let child_ty;
                let child = match (&p.kind, point) {
                    (Kind::Call(g), ValueDef::Inst(Inst::Call(_, args))) => {
                        for (j, &x) in args.iter().enumerate() {
                            if origs[g.0 as usize].1.get(j).copied().unwrap_or(true) && heap(cx, &f, x) {
                                push(&mut f, cb, Inst::Dup(x), ty.unit, at);
                            }
                        }
                        child_ty = ty.frames[g.0 as usize].unwrap();
                        push(&mut f, cb, Inst::Variant(ty.frame_adts[g.0 as usize].unwrap(), 1, args), child_ty, at)
                    }
                    (_, ValueDef::Inst(Inst::CallIndirect(c, args))) => {
                        child_ty = ty.erased(cx, result);
                        push(&mut f, cb, Inst::CallIndirect(c, args), child_ty, at)
                    }
                    _ => unreachable!("a point is a call"),
                };
                let resumed = new_block(&mut f);
                let mut jump_args = p.live.clone();
                jump_args.push(child);
                f.blocks[cb].term = Some(Term::Jump(BlockId(resumed as u32), jump_args));
                let child_reloaded = push(&mut f, case, Inst::TakeVariantField(fr, state, p.live.len() as u32), child_ty, 0);
                reloaded.push(child_reloaded);
                f.blocks[case].term = Some(Term::Jump(BlockId(resumed as u32), reloaded));
                let mut held = vec![];
                for (j, &t) in live_tys.iter().enumerate() {
                    let d = param(&mut f, resumed, t);
                    defs.push((p.live[j], resumed, d));
                    held.push(d);
                }
                let c = param(&mut f, resumed, child_ty);
                cont = new_block(&mut f);
                let pending = new_block(&mut f);
                // Resume the callee; done (variant 0) continues, otherwise this frame is pending too.
                let (stepped, more) = match p.kind {
                    Kind::Call(g) => {
                        let s = push(&mut f, resumed, Inst::Call(g, vec![c]), child_ty, at);
                        (s, s)
                    }
                    _ => {
                        // The closure goes on (`Again`) or gives the one that does (`More`).
                        let next_ty = ty.next_of(cx, result);
                        let s = push(&mut f, resumed, Inst::CallIndirect(c, vec![]), next_ty, at);
                        push(&mut f, pending, Inst::Drop(c), ty.unit, at);
                        let rest = push(&mut f, pending, Inst::VariantField(s, 1, 0), child_ty, at);
                        push(&mut f, pending, Inst::Drop(s), ty.unit, at);
                        push(&mut f, cont, Inst::Drop(c), ty.unit, at);
                        (s, rest)
                    }
                };
                let t = push(&mut f, resumed, Inst::Tag(stepped), cx.common.int, at);
                let mut cases = vec![(0, BlockId(cont as u32))];
                if matches!(p.kind, Kind::Indirect) {
                    let again = new_block(&mut f);
                    cases.push((2, BlockId(again as u32)));
                    push(&mut f, again, Inst::Drop(stepped), ty.unit, at);
                    let mut same = held.clone();
                    same.push(c);
                    let suspended = push(&mut f, again, Inst::Variant(adt, state, same), frame, at);
                    f.blocks[again].term = Some(Term::Return(suspended));
                }
                f.blocks[resumed].term = Some(Term::Switch(t, cases, BlockId(pending as u32)));
                held.push(more);
                let suspended = push(&mut f, pending, Inst::Variant(adt, state, held), frame, at);
                f.blocks[pending].term = Some(Term::Return(suspended));
                f.values[p.value.0 as usize].def = ValueDef::Inst(Inst::VariantField(stepped, 0, 0));
                f.blocks[cont].insts.push(p.value);
                push(&mut f, cont, Inst::Drop(stepped), ty.unit, at);
            }
        }
        shift_by[p.block] = f.blocks[cont].insts.len();
        f.blocks[cont].insts.extend(rest);
        f.blocks[cont].term = term;
        current[p.block] = cont;
    }
    let mut vars: Vec<Value> = points.iter().flat_map(|p| p.live.iter().copied()).collect();
    vars.sort();
    vars.dedup();
    for v in vars {
        let extra: Vec<(usize, Value)> = defs.iter().filter(|d| d.0 == v).map(|d| (d.1, d.2)).collect();
        repair(&mut f, v, &extra);
    }
    // Every frame returned (the next state, or the result) is built where the given one was.
    for b in 0..f.blocks.len() {
        if let Some(Term::Return(r)) = f.blocks[b].term
            && let ValueDef::Inst(Inst::Variant(a, k, xs)) = &f.values[r.0 as usize].def
            && *a == adt
        {
            f.values[r.0 as usize].def = ValueDef::Inst(Inst::Reuse(fr, *a, *k, xs.clone()));
        }
    }
    f
}

/// Rewire the uses of `v` to the reaching definition: its own, or one of `extra` (block parameters
/// at the start of a block). Blocks where definitions meet get a parameter (Braun et al.), unless
/// every incoming value is the same.
fn repair(f: &mut Func, v: Value, extra: &[(usize, Value)]) {
    let nb = f.blocks.len();
    // The definition in each block, with its position (0: the start; i + 1: instruction i).
    let mut def_in: Vec<Option<(usize, Value)>> = vec![None; nb];
    for (b, blk) in f.blocks.iter().enumerate() {
        if blk.params.contains(&v) {
            def_in[b] = Some((0, v));
        }
        if let Some(i) = blk.insts.iter().position(|x| *x == v) {
            def_in[b] = Some((i + 1, v));
        }
    }
    for &(b, d) in extra {
        def_in[b] = Some((0, d));
    }
    let preds = f.preds();
    let mut r = Reader { v, ty: f.ty(v), def_in, preds, memo: vec![None; nb], phis: vec![], alias: vec![] };
    // Rewrite every use.
    for b in 0..nb {
        for i in 0..f.blocks[b].insts.len() {
            let x = f.blocks[b].insts[i];
            let uses = match &f.values[x.0 as usize].def {
                ValueDef::Inst(inst) => inst.uses().contains(&v),
                ValueDef::Param(..) => false,
            };
            if uses {
                let d = r.read(f, b, i + 1);
                if let ValueDef::Inst(inst) = &mut f.values[x.0 as usize].def {
                    replace_uses(inst, v, d);
                }
            }
        }
        if f.blocks[b].term.as_ref().is_some_and(|t| t.uses().contains(&v)) {
            let d = r.read(f, b, usize::MAX);
            if let Some(t) = &mut f.blocks[b].term {
                replace_term(t, v, d);
            }
        }
    }
    // Parameters whose incoming values are all one value (or themselves) are that value.
    let mut changed = true;
    while changed {
        changed = false;
        for k in 0..r.phis.len() {
            let (_, phi, _) = r.phis[k];
            if r.resolve(phi) != phi {
                continue;
            }
            let args: Vec<Value> = r.phis[k].2.iter().map(|x| r.resolve(*x)).collect();
            let mut same = None;
            let mut trivial = true;
            for x in args {
                if x == phi || Some(x) == same {
                    continue;
                }
                if same.is_some() {
                    trivial = false;
                    break;
                }
                same = Some(x);
            }
            if trivial && let Some(s) = same {
                r.alias.push((phi, s));
                changed = true;
            }
        }
    }
    if r.alias.is_empty() && r.phis.is_empty() {
        return;
    }
    // Uses of removed parameters take their value.
    for b in 0..nb {
        for i in 0..f.blocks[b].insts.len() {
            let x = f.blocks[b].insts[i];
            if let ValueDef::Inst(inst) = &f.values[x.0 as usize].def {
                for u in inst.uses() {
                    let to = r.resolve(u);
                    if to != u
                        && let ValueDef::Inst(inst) = &mut f.values[x.0 as usize].def
                    {
                        replace_uses(inst, u, to);
                    }
                }
            }
        }
        if let Some(t) = f.blocks[b].term.clone() {
            for u in t.uses() {
                let to = r.resolve(u);
                if to != u
                    && let Some(t) = &mut f.blocks[b].term
                {
                    replace_term(t, u, to);
                }
            }
        }
    }
    // The parameters that stay, with an argument on every incoming jump.
    for k in 0..r.phis.len() {
        let (b, phi, _) = r.phis[k];
        if r.resolve(phi) != phi {
            continue;
        }
        let idx = f.blocks[b].params.len() as u32;
        f.values[phi.0 as usize].def = ValueDef::Param(BlockId(b as u32), idx);
        f.blocks[b].params.push(phi);
        let args: Vec<Value> = r.phis[k].2.iter().map(|x| r.resolve(*x)).collect();
        for (p, x) in r.preds[b].clone().into_iter().zip(args) {
            match &mut f.blocks[p.0 as usize].term {
                Some(Term::Jump(t, a)) if t.0 as usize == b => a.push(x),
                _ => panic!("{}: an edge into b{b} that is not a jump", f.name),
            }
        }
    }
}

struct Reader {
    v: Value,
    ty: TyId,
    def_in: Vec<Option<(usize, Value)>>,
    preds: Vec<Vec<BlockId>>,
    memo: Vec<Option<Value>>,
    /// New parameters: block, value, incoming values (one per predecessor).
    phis: Vec<(usize, Value, Vec<Value>)>,
    /// Parameters found trivial, and the value each stands for.
    alias: Vec<(Value, Value)>,
}

impl Reader {
    fn resolve(&self, mut x: Value) -> Value {
        while let Some(&(_, to)) = self.alias.iter().find(|(p, _)| *p == x) {
            x = to;
        }
        x
    }

    /// The definition of the variable reaching position `pos` of block `b`.
    fn read(&mut self, f: &mut Func, b: usize, pos: usize) -> Value {
        if let Some((at, d)) = self.def_in[b]
            && at < pos
        {
            return d;
        }
        if let Some(x) = self.memo[b] {
            return x;
        }
        let preds = self.preds[b].clone();
        let x = match preds.len() {
            0 => self.v,
            1 => self.read(f, preds[0].0 as usize, usize::MAX),
            _ => {
                // A parameter, placed on the block once it is known to stay.
                let phi = Value(f.values.len() as u32);
                f.values.push(ValueData { ty: self.ty, def: ValueDef::Param(BlockId(b as u32), u32::MAX), at: f.pos });
                self.memo[b] = Some(phi);
                let k = self.phis.len();
                self.phis.push((b, phi, vec![]));
                let mut args = vec![];
                for p in preds {
                    args.push(self.read(f, p.0 as usize, usize::MAX));
                }
                self.phis[k].2 = args;
                phi
            }
        };
        self.memo[b] = Some(x);
        x
    }
}

fn replace_uses(inst: &mut Inst, from: Value, to: Value) {
    let swap = |x: &mut Value| {
        if *x == from {
            *x = to;
        }
    };
    match inst {
        Inst::Const(_) => {}
        Inst::Bin(_, a, b) | Inst::SetField(a, _, b) | Inst::PutField(a, _, b) => {
            swap(a);
            swap(b);
        }
        Inst::Dup(a) | Inst::Drop(a) | Inst::Un(_, a) | Inst::TupleGet(a, _) | Inst::Field(a, _) | Inst::Tag(a) | Inst::VariantField(a, _, _) | Inst::TakeField(a, _) | Inst::TakeVariantField(a, _, _) => swap(a),
        Inst::Call(_, xs) | Inst::CallExtern(_, xs) | Inst::Builtin(_, xs) | Inst::Tuple(xs) | Inst::Struct(_, xs) | Inst::Variant(_, _, xs) | Inst::Closure(_, xs) | Inst::Asm(_, xs) => xs.iter_mut().for_each(swap),
        Inst::CallIndirect(c, xs) | Inst::Reuse(c, _, _, xs) => {
            swap(c);
            xs.iter_mut().for_each(swap);
        }
    }
}

fn replace_term(t: &mut Term, from: Value, to: Value) {
    let swap = |x: &mut Value| {
        if *x == from {
            *x = to;
        }
    };
    match t {
        Term::Jump(_, a) => a.iter_mut().for_each(swap),
        Term::Branch(c, _, a, _, b) => {
            swap(c);
            a.iter_mut().for_each(swap);
            b.iter_mut().for_each(swap);
        }
        Term::Switch(v, _, _) | Term::Return(v) => swap(v),
        Term::Trap(..) | Term::Unreachable => {}
    }
}

/// Closures of frame shapes are built on their start functions; `task.sys_frame(f)` gives the
/// frame of a task's body: a call of `f` when it is a frame already, otherwise a lazy frame.
fn rewrite_closures(f: &mut Func, cx: &TyCtx, a: &Analysis, start: &[Option<FuncId>], lazies: &[(TyId, FuncId)]) {
    let unit = cx.common.unit;
    for b in 0..f.blocks.len() {
        let mut out = vec![];
        for k in 0..f.blocks[b].insts.len() {
            let v = f.blocks[b].insts[k];
            match f.values[v.0 as usize].def.clone() {
                ValueDef::Inst(Inst::Closure(g, caps)) if start[g.0 as usize].is_some() && shape(cx, f.ty(v)).is_some_and(|s| a.shapes.contains(&s)) => {
                    f.values[v.0 as usize].def = ValueDef::Inst(Inst::Closure(start[g.0 as usize].unwrap(), caps));
                }
                ValueDef::Inst(Inst::Builtin(name, args)) if name == "task.sys_frame" => {
                    let body = args[0];
                    let ft = f.ty(body);
                    if shape(cx, ft).is_some_and(|s| a.shapes.contains(&s)) {
                        f.values[v.0 as usize].def = ValueDef::Inst(Inst::CallIndirect(body, vec![]));
                    } else {
                        let l = lazies.iter().find(|(t, _)| *t == ft).unwrap().1;
                        let d = Value(f.values.len() as u32);
                        let at = f.values[v.0 as usize].at;
                        f.values.push(ValueData { ty: unit, def: ValueDef::Inst(Inst::Dup(body)), at });
                        out.push(d);
                        f.values[v.0 as usize].def = ValueDef::Inst(Inst::Closure(l, vec![body]));
                    }
                }
                _ => {}
            }
            out.push(v);
        }
        f.blocks[b].insts = out;
    }
}

/// A function with every parameter borrowed and the given types.
fn helper(name: String, params: Vec<TyId>, ret: TyId, pos: u32) -> Func {
    let mut f = Func::new(name, params, ret, vec![]);
    f.borrowed = vec![true; f.params.len()];
    f.pos = pos;
    f
}

/// `g$start(params) -> || -> task.Next[T]`: the frame of a closure call before it starts. The
/// parameters (all borrowed, as closures take them) are copied into it.
fn start_fn(prog: &Program, cx: &mut TyCtx, ty: &mut Types, origs: &[(Vec<TyId>, Vec<bool>)], g: usize, step: Option<FuncId>, lazy: Option<FuncId>) -> Func {
    let src = &prog.funcs[g];
    let t = if ty.frames[g].is_some() { done_ty(cx, ty, g) } else { result_ty(src) };
    let erased = ty.erased(cx, t);
    let mut f = helper(format!("{}$start", src.name), origs[g].0.clone(), erased, src.pos);
    let ps = f.blocks[0].params.clone();
    for &p in &ps {
        if heap(cx, &f, p) {
            push(&mut f, 0, Inst::Dup(p), ty.unit, 0);
        }
    }
    let e = match (step, lazy) {
        (Some(s), _) => {
            let frame = ty.frames[g].unwrap();
            let fr = push(&mut f, 0, Inst::Variant(ty.frame_adts[g].unwrap(), 1, ps), frame, 0);
            let w = push(&mut f, 0, Inst::Builtin("task.sys_box".into(), vec![fr]), cx.common.int, 0);
            push(&mut f, 0, Inst::Closure(s, vec![w]), erased, 0)
        }
        (None, Some(l)) => push(&mut f, 0, Inst::Closure(l, ps), erased, 0),
        _ => unreachable!("a start function steps or runs whole"),
    };
    f.blocks[0].term = Some(Term::Return(e));
    f
}

/// `g$step(w: Int) -> task.Next[T]`: resumes the boxed frame `w` of `g` once. A frame built where
/// the last one was keeps its word, so the closure over `w` goes on (`Again`, nothing allocated);
/// otherwise a closure over the new word (`More`).
fn step_fn(prog: &Program, cx: &mut TyCtx, ty: &mut Types, g: usize, me: FuncId) -> Func {
    let frame = ty.frames[g].unwrap();
    let t = done_ty(cx, ty, g);
    let next = ty.next_of(cx, t);
    let erased = ty.erased(cx, t);
    let mut f = helper(format!("{}$step", prog.funcs[g].name), vec![cx.common.int], next, prog.funcs[g].pos);
    let w = f.blocks[0].params[0];
    let fr = push(&mut f, 0, Inst::Builtin("task.sys_unbox".into(), vec![w]), frame, 0);
    let fr2 = push(&mut f, 0, Inst::Call(FuncId(g as u32), vec![fr]), frame, 0);
    let tag = push(&mut f, 0, Inst::Tag(fr2), cx.common.int, 0);
    let (done, more) = (new_block(&mut f), new_block(&mut f));
    f.blocks[0].term = Some(Term::Switch(tag, vec![(0, BlockId(done as u32))], BlockId(more as u32)));
    let v = push(&mut f, done, Inst::VariantField(fr2, 0, 0), t, 0);
    push(&mut f, done, Inst::Drop(fr2), ty.unit, 0);
    let n = push(&mut f, done, Inst::Variant(ty.next, 0, vec![v]), next, 0);
    f.blocks[done].term = Some(Term::Return(n));
    let w2 = push(&mut f, more, Inst::Builtin("task.sys_box".into(), vec![fr2]), cx.common.int, 0);
    let same = push(&mut f, more, Inst::Bin(crate::sir::BinOp::Eq, w2, w), cx.common.bool, 0);
    let (again, moved) = (new_block(&mut f), new_block(&mut f));
    f.blocks[more].term = Some(Term::Branch(same, BlockId(again as u32), vec![], BlockId(moved as u32), vec![]));
    let n = push(&mut f, again, Inst::Variant(ty.next, 2, vec![]), next, 0);
    f.blocks[again].term = Some(Term::Return(n));
    let rest = push(&mut f, moved, Inst::Closure(me, vec![w2]), erased, 0);
    let n = push(&mut f, moved, Inst::Variant(ty.next, 1, vec![rest]), next, 0);
    f.blocks[moved].term = Some(Term::Return(n));
    f
}

/// The type in the `done` variant of the frame of `g`.
fn done_ty(cx: &TyCtx, ty: &Types, g: usize) -> TyId {
    match &cx.adt(ty.frame_adts[g].unwrap()).kind {
        AdtKind::Enum(vs) => vs[0].fields[0].ty,
        AdtKind::Struct(_) => unreachable!(),
    }
}

/// `g$lazy(params) -> task.Next[T]`: runs `g`, which does not suspend, as one step.
fn lazy_fn(prog: &Program, cx: &mut TyCtx, ty: &mut Types, g: usize, _me: FuncId) -> Func {
    let src = &prog.funcs[g];
    let t = result_ty(src);
    let next = ty.next_of(cx, t);
    let mut f = helper(format!("{}$lazy", src.name), src.params.clone(), next, src.pos);
    let ps = f.blocks[0].params.clone();
    for (j, &p) in ps.iter().enumerate() {
        if !src.borrowed.get(j).copied().unwrap_or(true) && heap(cx, &f, p) {
            push(&mut f, 0, Inst::Dup(p), ty.unit, 0);
        }
    }
    let v = push(&mut f, 0, Inst::Call(FuncId(g as u32), ps), t, 0);
    let n = push(&mut f, 0, Inst::Variant(ty.next, 0, vec![v]), next, 0);
    f.blocks[0].term = Some(Term::Return(n));
    f
}

/// `task.sys_lazy$k(f) -> task.Next[T]`: the body `f` of a task, a closure that does not suspend, as one step.
fn task_lazy_fn(cx: &mut TyCtx, ty: &Types, ft: TyId, k: usize) -> Func {
    let t = match cx.get(ft) {
        Ty::Fn { ret, .. } => *ret,
        _ => unreachable!("a task body is a closure"),
    };
    let next = ty.next_of(cx, t);
    let mut f = helper(format!("task.sys_lazy${k}"), vec![ft], next, 0);
    let body = f.blocks[0].params[0];
    let v = push(&mut f, 0, Inst::CallIndirect(body, vec![]), t, 0);
    let n = push(&mut f, 0, Inst::Variant(ty.next, 0, vec![v]), next, 0);
    f.blocks[0].term = Some(Term::Return(n));
    f
}

/// `main$run`: runs the frame of a suspending `main` (or test, or property) with the scheduler.
fn wrapper_fn(prog: &Program, cx: &mut TyCtx, ty: &mut Types, origs: &[(Vec<TyId>, Vec<bool>)], g: usize, step: FuncId, run_main: FuncId) -> Func {
    let src = &prog.funcs[g];
    let t = done_ty(cx, ty, g);
    let erased = ty.erased(cx, t);
    let (params, borrowed) = &origs[g];
    let mut f = Func::new(format!("{}$run", src.name), params.clone(), cx.common.unit, vec![]);
    f.borrowed = borrowed.clone();
    f.pos = src.pos;
    let ps = f.blocks[0].params.clone();
    // As for a call: the frame takes the parameters over, copying the borrowed ones.
    for (j, &p) in ps.iter().enumerate() {
        if borrowed[j] && heap(cx, &f, p) {
            push(&mut f, 0, Inst::Dup(p), ty.unit, 0);
        }
    }
    let frame = ty.frames[g].unwrap();
    let fr = push(&mut f, 0, Inst::Variant(ty.frame_adts[g].unwrap(), 1, ps), frame, 0);
    let w = push(&mut f, 0, Inst::Builtin("task.sys_box".into(), vec![fr]), cx.common.int, 0);
    let e = push(&mut f, 0, Inst::Closure(step, vec![w]), erased, 0);
    push(&mut f, 0, Inst::Call(run_main, vec![e]), cx.common.unit, 0);
    push(&mut f, 0, Inst::Drop(e), ty.unit, 0);
    let u = push(&mut f, 0, Inst::Const(Const::Unit), cx.common.unit, 0);
    f.blocks[0].term = Some(Term::Return(u));
    f
}
