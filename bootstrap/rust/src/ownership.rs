//! Ownership checks for mutable value semantics.
//!
//! Values are copied logically, so the only way to lose a value is to pass a
//! local with `own`, which moves it. This pass enforces:
//! - no use of a local after it was moved (flow-sensitive: branches merge,
//!   diverging branches do not, loops are checked for a second iteration),
//! - a captured local is never moved inside a closure,
//! - a `mut` argument is a mutable place,
//! - exclusivity: within one call, a place passed `mut` or `own` (or a `mut self`
//!   receiver) does not overlap any other place argument.

use std::collections::{BTreeMap, HashSet};

use crate::ast::*;
use crate::diag::Diag;
use crate::resolve::{Def, Resolution};
use crate::source::Span;
use crate::typeck::TypeckResult;
use crate::types::Ty;
use crate::tyctx::TyCtx;

/// Moved locals and where they were moved.
type Moved = BTreeMap<u32, Span>;

struct Checker<'a> {
    res: &'a Resolution,
    tr: &'a TypeckResult,
    cx: &'a TyCtx,
    diags: &'a mut Vec<Diag>,
    moved: Moved,
    /// Locals declared outside the innermost closure being checked.
    closure_outer: Vec<HashSet<u32>>,
    /// Locals declared so far (to compute closure boundaries).
    declared: HashSet<u32>,
    self_mutable: bool,
    reported: HashSet<u32>,
    /// Parameters taken by borrow or `mut`: they belong to the caller and cannot be moved.
    borrowed: HashSet<u32>,
}

/// A place: a local followed by field accesses (`a.b.c`).
#[derive(Clone)]
struct Place {
    root: PlaceRoot,
    path: Vec<String>,
    span: Span,
    name: String,
}

#[derive(Clone, Copy, PartialEq)]
enum PlaceRoot {
    Local(u32),
    SelfValue,
}

pub fn check(module: &Module, res: &Resolution, cx: &TyCtx, tr: &TypeckResult, diags: &mut Vec<Diag>) {
    let mut c = Checker {
        res,
        tr,
        cx,
        diags,
        moved: Moved::new(),
        closure_outer: vec![],
        declared: HashSet::new(),
        self_mutable: false,
        reported: HashSet::new(),
        borrowed: HashSet::new(),
    };
    for item in &module.items {
        match &item.kind {
            ItemKind::Fn(f) => c.func(f),
            ItemKind::Impl(i) => i.items.iter().for_each(|it| {
                if let ItemKind::Fn(f) = &it.kind {
                    c.func(f)
                }
            }),
            ItemKind::Trait(t) => t.items.iter().for_each(|it| {
                if let ItemKind::Fn(f) = &it.kind {
                    c.func(f)
                }
            }),
            ItemKind::Test(t) => {
                c.moved.clear();
                c.self_mutable = false;
                c.block(&t.body);
            }
            _ => {}
        }
    }
}

impl<'a> Checker<'a> {
    fn func(&mut self, f: &FnDecl) {
        let Some(b) = &f.body else { return };
        self.moved.clear();
        self.self_mutable = f.params.iter().any(|p| p.ty.is_none() && p.mode == ParamMode::Mut);
        self.borrowed = f.params.iter().filter(|p| p.ty.is_some() && p.mode != ParamMode::Own).filter_map(|p| self.local(p.name.span)).collect();
        self.declared = f.params.iter().filter_map(|p| self.local(p.name.span)).collect();
        self.block(b);
    }

    fn local(&self, span: Span) -> Option<u32> {
        match self.res.uses.get(&span.lo) {
            Some(Def::Local(l)) => Some(*l),
            _ => None,
        }
    }

    fn declare(&mut self, span: Span) {
        if let Some(l) = self.local(span) {
            self.declared.insert(l);
            self.moved.remove(&l);
        }
    }

    fn declare_pat(&mut self, p: &Pat) {
        match &p.kind {
            PatKind::Bind(id) => self.declare(id.span),
            PatKind::Tuple(ps) | PatKind::Variant { args: ps, .. } | PatKind::Or(ps) => ps.iter().for_each(|p| self.declare_pat(p)),
            PatKind::Struct { fields, .. } => {
                for (n, sub) in fields {
                    match sub {
                        Some(p) => self.declare_pat(p),
                        None => self.declare(n.span),
                    }
                }
            }
            _ => {}
        }
    }

    fn place(&self, e: &Expr) -> Option<Place> {
        match &e.kind {
            ExprKind::Ident(n) => self.local(e.span).map(|l| Place { root: PlaceRoot::Local(l), path: vec![], span: e.span, name: n.clone() }),
            ExprKind::SelfValue => Some(Place { root: PlaceRoot::SelfValue, path: vec![], span: e.span, name: "self".into() }),
            ExprKind::Field { base, name } => {
                let mut p = self.place(base)?;
                p.path.push(name.name.clone());
                p.name = format!("{}.{}", p.name, name.name);
                p.span = e.span;
                Some(p)
            }
            ExprKind::TupleField { base, index } => {
                let mut p = self.place(base)?;
                p.path.push(index.to_string());
                p.name = format!("{}.{index}", p.name);
                p.span = e.span;
                Some(p)
            }
            _ => None,
        }
    }

    fn use_local(&mut self, l: u32, name: &str, span: Span) {
        if let Some(&at) = self.moved.get(&l)
            && self.reported.insert(l)
        {
            self.diags.push(
                Diag::error("E0450", span, format!("`{name}` is used after it was moved"))
                    .fix(Span::new(at.hi, at.hi), ".clone()")
                    .note("`own` hands the value over; pass a copy with `own x.clone()` to keep using it"),
            );
        }
    }

    fn mov(&mut self, arg: &Expr) {
        let ExprKind::Ident(n) = &arg.kind else { return };
        let Some(l) = self.local(arg.span) else { return };
        if let Some(outer) = self.closure_outer.last()
            && outer.contains(&l)
        {
            self.diags.push(
                Diag::error("E0454", arg.span, format!("`{n}` is captured by this closure and cannot be moved out of it"))
                    .fix(Span::new(arg.span.hi, arg.span.hi), ".clone()"),
            );
            return;
        }
        if self.borrowed.contains(&l) {
            self.diags.push(
                Diag::error("E0453", arg.span, format!("`{n}` is borrowed from the caller and cannot be moved"))
                    .fix(Span::new(arg.span.hi, arg.span.hi), ".clone()")
                    .note(format!("move a copy, or take the parameter as `own {n}: T`")),
            );
            return;
        }
        self.moved.insert(l, arg.span);
    }

    fn mutable(&self, p: &Place) -> bool {
        match p.root {
            PlaceRoot::Local(l) => self.res.locals[l as usize].mutable,
            PlaceRoot::SelfValue => self.self_mutable,
        }
    }

    fn diverges(&self, b: &Block) -> bool {
        b.stmts.iter().any(|s| match &s.kind {
            StmtKind::Expr(e) => self.tr.expr_types.get(&(e.span.lo, e.span.hi)).is_some_and(|&t| matches!(self.cx.get(t), Ty::Never)),
            _ => false,
        })
    }

    /// Run `f` from the current state and return the resulting state, restoring the current one.
    fn branch(&mut self, f: impl FnOnce(&mut Self)) -> Moved {
        let saved = self.moved.clone();
        f(self);
        std::mem::replace(&mut self.moved, saved)
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            match &s.kind {
                StmtKind::Let { pat, init, .. } => {
                    self.expr(init);
                    self.declare_pat(pat);
                }
                StmtKind::Var { name, init, .. } => {
                    self.expr(init);
                    self.declare(name.span);
                }
                StmtKind::Assign { op, place, value } => {
                    self.expr(value);
                    self.assign_target(place, *op);
                }
                StmtKind::Defer(e) | StmtKind::Expr(e) => self.expr(e),
                StmtKind::Assert { cond, msg } => {
                    self.expr(cond);
                    if let Some(m) = msg {
                        self.expr(m);
                    }
                }
            }
        }
    }

    /// The target of an assignment: plain assignment re-initializes a moved local, also inside `(a, b) = ...`.
    fn assign_target(&mut self, place: &Expr, op: AssignOp) {
        match (&place.kind, op) {
            (ExprKind::Ident(_), AssignOp::Set) => {
                if let Some(l) = self.local(place.span) {
                    self.moved.remove(&l);
                    self.reported.remove(&l);
                }
            }
            (ExprKind::Tuple(es), AssignOp::Set) => es.iter().for_each(|e| self.assign_target(e, op)),
            _ => self.expr(place),
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Ident(n) => {
                if let Some(l) = self.local(e.span) {
                    if self.closure_outer.last().is_some_and(|o| o.contains(&l)) && self.tr.expr_types.get(&(e.span.lo, e.span.hi)).is_some_and(|t| self.cx.vector(*t).is_some()) {
                        self.diags.push(
                            Diag::error("E0456", e.span, format!("`{n}` is a SIMD vector and cannot be captured by a closure"))
                                .note("vectors live in registers: pass it to the closure as an argument, or capture its lanes (`v.to_list()`)"),
                        );
                    }
                    self.use_local(l, n, e.span);
                }
            }
            ExprKind::Call { callee, args } => self.call(callee, args),
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                let a = self.branch(|c| c.block(then));
                let a_div = self.diverges(then);
                let b = self.branch(|c| {
                    if let Some(x) = else_ {
                        c.expr(x);
                    }
                });
                let b_div = match else_.as_deref() {
                    Some(Expr { kind: ExprKind::Block(bl), .. }) => self.diverges(bl),
                    _ => false,
                };
                self.moved = merge([(a, a_div), (b, b_div)]);
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                let mut outs = vec![];
                for arm in arms {
                    let out = self.branch(|c| {
                        c.declare_pat(&arm.pat);
                        if let Some(g) = &arm.guard {
                            c.expr(g);
                        }
                        c.expr(&arm.body);
                    });
                    let div = self.tr.expr_types.get(&(arm.body.span.lo, arm.body.span.hi)).is_some_and(|&t| matches!(self.cx.get(t), Ty::Never));
                    outs.push((out, div));
                }
                if !outs.is_empty() {
                    self.moved = merge(outs);
                }
            }
            ExprKind::For { pat, iter, body } => {
                self.expr(iter);
                self.declare_pat(pat);
                self.looped(body);
            }
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.looped(body);
            }
            ExprKind::Loop(body) => self.looped(body),
            ExprKind::Block(b) | ExprKind::Unsafe(b) => self.block(b),
            ExprKind::With { value, body, .. } => {
                self.expr(value);
                self.block(body);
            }
            ExprKind::Closure { params, body, .. } => {
                let outer: HashSet<u32> = self.declared.clone();
                for p in params {
                    self.declare(p.name.span);
                }
                self.closure_outer.push(outer);
                self.expr(body);
                self.closure_outer.pop();
            }
            ExprKind::Str(parts) => parts.iter().for_each(|p| {
                if let StrPart::Expr(x) = p {
                    self.expr(x);
                }
            }),
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|x| self.expr(x)),
            ExprKind::StructLit { fields, .. } => {
                for f in fields {
                    match &f.value {
                        Some(v) => self.expr(v),
                        None => {
                            if let Some(l) = self.local(f.name.span) {
                                self.use_local(l, &f.name.name, f.name.span);
                            }
                        }
                    }
                }
            }
            ExprKind::Unary { expr, .. } | ExprKind::Try(expr) | ExprKind::Comptime(expr) => self.expr(expr),
            ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } => self.expr(base),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Range { lo, hi, .. } => lo.iter().chain(hi.iter()).for_each(|x| self.expr(x)),
            ExprKind::Index { base, args } => {
                self.expr(base);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Return(v) | ExprKind::Break(v) => {
                if let Some(v) = v {
                    self.expr(v);
                }
            }
            _ => {}
        }
    }

    /// A loop body runs zero or more times: check it twice so that a move in one
    /// iteration is seen by the next, then merge with the zero-iteration state.
    fn looped(&mut self, body: &Block) {
        let entry = self.moved.clone();
        self.block(body);
        let once = self.moved.clone();
        let mut second = entry.clone();
        second.extend(once.clone());
        self.moved = second;
        self.block(body);
        let mut out = entry;
        out.extend(once);
        out.extend(std::mem::take(&mut self.moved));
        self.moved = out;
    }

    fn call(&mut self, callee: &Expr, args: &[Arg]) {
        // Receiver of a method call, with the method's `self` mode.
        let receiver = match &callee.kind {
            ExprKind::Field { base, .. } => self.tr.self_modes.get(&(callee.span.lo, callee.span.hi)).map(|m| (base.as_ref(), *m)),
            _ => None,
        };
        match receiver {
            Some((base, _)) => self.expr(base),
            None => {
                if !matches!(callee.kind, ExprKind::Ident(_)) {
                    self.expr(callee);
                }
            }
        }
        // Evaluate arguments left to right; moves take effect when the call happens.
        for a in args {
            self.expr(&a.expr);
        }
        // `mut` arguments must be mutable places.
        for a in args.iter().filter(|a| a.mode == ParamMode::Mut) {
            match self.place(&a.expr) {
                Some(p) if !self.mutable(&p) => {
                    let root = p.name.split('.').next().unwrap_or(&p.name).to_string();
                    let note = if root == "self" { "take `mut self` in this method".to_string() } else { format!("declare it with `var {root} = ...`") };
                    self.diags.push(Diag::error("E0451", a.expr.span, format!("`{}` is passed as `mut` but is immutable", p.name)).note(note));
                }
                Some(_) => {}
                None => self.diags.push(Diag::error("E0451", a.expr.span, "a `mut` argument must be a variable or one of its fields; a temporary would be discarded")),
            }
        }
        // Exclusivity among place arguments.
        let mut places: Vec<(Place, ParamMode)> = vec![];
        if let Some((base, mode)) = receiver
            && let Some(p) = self.place(base)
        {
            places.push((p, mode));
        }
        for a in args {
            if let Some(p) = self.place(&a.expr) {
                places.push((p, a.mode));
            }
        }
        'outer: for i in 0..places.len() {
            for j in i + 1..places.len() {
                let (a, am) = &places[i];
                let (b, bm) = &places[j];
                let exclusive = *am != ParamMode::Borrow || *bm != ParamMode::Borrow;
                if exclusive && overlaps(a, b) {
                    let (strong, other) = if *am != ParamMode::Borrow { (a, b) } else { (b, a) };
                    let mode = if *am != ParamMode::Borrow { *am } else { *bm };
                    let kw = if mode == ParamMode::Mut { "mut" } else { "own" };
                    self.diags.push(
                        Diag::error("E0452", other.span, format!("`{}` is also passed as `{kw} {}` in the same call", other.name, strong.name))
                            .note("a value lent as `mut` or moved with `own` cannot be accessed any other way during the call; pass a copy with `.clone()`"),
                    );
                    break 'outer;
                }
            }
        }
        // Moves.
        if let Some((base, ParamMode::Own)) = receiver {
            self.mov(base);
        }
        for a in args.iter().filter(|a| a.mode == ParamMode::Own) {
            self.mov(&a.expr);
        }
    }
}

fn overlaps(a: &Place, b: &Place) -> bool {
    a.root == b.root && a.path.iter().zip(&b.path).all(|(x, y)| x == y)
}

/// Merge branch states; diverging branches do not reach the join point.
fn merge(outs: impl IntoIterator<Item = (Moved, bool)>) -> Moved {
    let outs: Vec<(Moved, bool)> = outs.into_iter().collect();
    let live: Vec<&Moved> = outs.iter().filter(|(_, div)| !div).map(|(m, _)| m).collect();
    let mut merged = Moved::new();
    let sources: Vec<&Moved> = if live.is_empty() { outs.iter().map(|(m, _)| m).collect() } else { live };
    for m in sources {
        for (k, v) in m {
            merged.entry(*k).or_insert(*v);
        }
    }
    merged
}


/// Run the whole front end on the single file `text` and describe the findings of ownership
/// checking for the file itself: `X code lo hi` per finding. `None` when it has syntax errors.
pub fn dump(text: &str) -> Option<String> {
    let file = crate::source::SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let mut module = crate::parser::parse(&file, &mut diags);
    if crate::diag::has_errors(&diags) {
        return None;
    }
    crate::stdlib::link(&file, &mut module, &mut diags);
    let mut found = vec![];
    let res = crate::resolve::resolve(&module, &mut found);
    let mut cx = crate::tyctx::collect(&module, &mut found);
    let tr = crate::typeck::check(&module, &res, &mut cx, &mut found);
    let mut mine = vec![];
    check(&module, &res, &cx, &tr, &mut mine);
    let user = text.len() as u32;
    let mut out = String::new();
    for d in mine.iter().filter(|d| d.span.lo < user) {
        out.push_str(&format!("X {} {} {}
", d.code, d.span.lo, d.span.hi));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use crate::source::SourceFile;

    fn codes(src: &str) -> Vec<&'static str> {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        let m = crate::parser::parse(&f, &mut d);
        let r = crate::resolve::resolve(&m, &mut d);
        let mut cx = crate::tyctx::collect(&m, &mut d);
        let tr = crate::typeck::check(&m, &r, &mut cx, &mut d);
        assert!(d.is_empty(), "{}", crate::diag::render_human(&d, &f));
        super::check(&m, &r, &cx, &tr, &mut d);
        d.iter().map(|d| d.code).collect()
    }

    fn with_sinks(body: &str) -> Vec<&'static str> {
        codes(&format!("fn sink(own s: Str) {{\n}}\nfn look(s: Str) {{\n}}\nfn edit(mut s: Str) {{\n}}\n{body}"))
    }

    #[test]
    fn use_after_move() {
        assert_eq!(with_sinks("fn f(own s: Str) {\n    sink(own s)\n    look(s)\n}\n"), vec!["E0450"]);
        assert!(with_sinks("fn f(own s: Str) {\n    look(s)\n    sink(own s)\n}\n").is_empty());
        // Re-assignment revives a `var`.
        assert!(with_sinks("fn f() {\n    var s = \"a\"\n    sink(own s)\n    s = \"b\"\n    look(s)\n}\n").is_empty());
    }

    #[test]
    fn branches_and_divergence() {
        assert_eq!(with_sinks("fn f(own s: Str, c: Bool) {\n    if c {\n        sink(own s)\n    }\n    look(s)\n}\n"), vec!["E0450"]);
        assert!(with_sinks("fn f(own s: Str, c: Bool) {\n    if c {\n        sink(own s)\n        return\n    }\n    look(s)\n}\n").is_empty());
    }

    #[test]
    fn moves_in_loops() {
        assert_eq!(with_sinks("fn f(own s: Str) {\n    for _i in 0..3 {\n        sink(own s)\n    }\n}\n"), vec!["E0450"]);
        assert!(with_sinks("fn f() {\n    for _i in 0..3 {\n        let s = \"x\"\n        sink(own s)\n    }\n}\n").is_empty());
    }

    #[test]
    fn closures_cannot_move_captures() {
        assert_eq!(with_sinks("fn f(own s: Str) {\n    let g = || sink(own s)\n    g()\n}\n"), vec!["E0454"]);
    }

    #[test]
    fn borrowed_params_cannot_move() {
        assert_eq!(with_sinks("fn f(t: Str) {\n    sink(own t)\n}\n"), vec!["E0453"]);
    }

    #[test]
    fn mut_arguments_must_be_mutable() {
        assert_eq!(with_sinks("fn f(t: Str) {\n    edit(mut t)\n}\n"), vec!["E0451"]);
        assert!(with_sinks("fn f() {\n    var s = \"a\"\n    edit(mut s)\n}\n").is_empty());
    }

    #[test]
    fn exclusivity() {
        let src = "fn both(mut a: Str, b: Str) {\n}\nstruct P { x: Str, y: Str }\n";
        assert_eq!(codes(&format!("{src}fn f() {{\n    var s = \"a\"\n    both(mut s, s)\n}}\n")), vec!["E0452"]);
        assert_eq!(codes(&format!("{src}fn f() {{\n    var p = P {{ x: \"a\", y: \"b\" }}\n    both(mut p.x, p.x)\n}}\n")), vec!["E0452"]);
        assert!(codes(&format!("{src}fn f() {{\n    var p = P {{ x: \"a\", y: \"b\" }}\n    both(mut p.x, p.y)\n}}\n")).is_empty());
    }

    #[test]
    fn consuming_methods() {
        let src = "struct B { v: Int }\nimpl B {\n    fn done(own self) -> Int {\n        self.v\n    }\n}\n";
        assert_eq!(codes(&format!("{src}fn f(own b: B) -> Int {{\n    let x = b.done()\n    b.v + x\n}}\n")), vec!["E0450"]);
    }
}
