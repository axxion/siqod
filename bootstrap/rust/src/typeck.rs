//! Type checking and inference.
//!
//! Unification-based (Hindleyâ€“Milner style, no let-generalisation) with
//! bidirectional propagation of the expected type, so closures and literals
//! get their types from context:
//!
//! - integer literals are polymorphic over integer types and default to `Int`,
//! - float literals over float types and default to `Float` (no intâ†’float mixing),
//! - `Never` (return/break/panic) unifies with everything.
//!
//! Method calls, trait bounds and generic receivers are completed in 1.4c;
//! until then unknown methods yield an unconstrained type without an error.

use std::collections::HashMap;

use crate::ast::*;
use crate::diag::Diag;
use crate::consteval::{self, Val};
use crate::exhaust::{Ctor, Matcher, P, Wit};
use crate::resolve::{Def, Resolution, suggest};
use crate::source::Span;
use crate::tyctx::{self, Env, FnSig, Head, TyCtx};
use crate::types::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum VarKind {
    General,
    IntLit,
    FloatLit,
}

/// How `?` converts the error of a `Res` into the enclosing function's error type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TryConv {
    /// Same type, or `Opt` into `Opt`.
    Identity,
    /// Wrapped in the single variant of the target enum that holds exactly that error.
    Variant(AdtId, u32),
    /// Through `impl From[E1] for E2`.
    From,
}

pub struct TypeckResult {
    /// Resolved method or associated function, keyed by the callee (`x.m` / `T.m`) span.
    pub method_targets: HashMap<(u32, u32), MethodTarget>,
    /// `self` mode of each resolved method, keyed by the callee (`recv.method`) span.
    pub self_modes: HashMap<(u32, u32), ParamMode>,
    /// Error conversion performed by each `?`, keyed by the `?` expression span.
    pub try_convs: HashMap<(u32, u32), TryConv>,
    /// Type of every expression, keyed by its span.
    pub expr_types: HashMap<(u32, u32), TyId>,
    /// Type of every local binding (indexed by resolver local id).
    pub local_types: Vec<TyId>,
}

struct FnCtx {
    ret: TyId,
    /// Break type of each enclosing loop (`None` for `for`/`while`, which yield `()`).
    loops: Vec<Option<TyId>>,
    self_ty: Option<TyId>,
    self_mutable: bool,
    env: Env,
    /// Trait bounds of the generic parameters in scope (`T` -> [Ord, Show]).
    bounds: HashMap<String, Vec<String>>,
    /// Deferred "type implements trait" checks, solved when the context is popped.
    obligations: Vec<(TyId, String, Span)>,
}

impl FnCtx {
    fn new(ret: TyId, self_ty: Option<TyId>, self_mutable: bool, env: Env, bounds: HashMap<String, Vec<String>>) -> FnCtx {
        FnCtx { ret, loops: vec![], self_ty, self_mutable, env, bounds, obligations: vec![] }
    }
}

/// Pattern checks that need fully inferred types; run in `finish`.
enum Pending {
    Match { ty: TyId, arms: Vec<(Pat, bool, Span)> },
    /// `let` / `for` patterns must match every value.
    Irrefutable { ty: TyId, pat: Pat, what: &'static str },
    /// `?` on `inner` inside a function returning `ret`.
    Try { inner: TyId, ret: TyId, span: Span },
    /// An expression statement whose value is discarded.
    Discarded { ty: TyId, span: Span, ret: TyId },
    /// An argument passed through the `...` of a variadic C function.
    Variadic { ty: TyId, span: Span },
}

/// A resolved method or associated function.
struct MethodHit {
    sig: FnSig,
    map: HashMap<String, TyId>,
    origin: MethodOrigin,
}

/// Where a resolved method is defined.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MethodOrigin {
    /// Index into `TyCtx::impls`.
    Impl(usize),
    /// Declared by a trait: a default body, a derived or built-in implementation, or
    /// (for generic receivers) whichever impl the concrete type provides.
    Trait(String),
}

#[derive(Clone, Debug)]
pub struct MethodTarget {
    pub origin: MethodOrigin,
    pub name: String,
}

pub struct Checker<'a> {
    pub cx: &'a mut TyCtx,
    module: &'a Module,
    res: &'a Resolution,
    diags: &'a mut Vec<Diag>,
    vars: Vec<Option<TyId>>,
    kinds: Vec<VarKind>,
    locals: Vec<Option<TyId>>,
    expr_types: HashMap<(u32, u32), TyId>,
    fcx: Vec<FnCtx>,
    /// Parameter modes of method callees, keyed by the callee span.
    method_modes: HashMap<(u32, u32), Vec<ParamMode>>,
    /// Explicit generic arguments of a method, keyed by the span of its `recv.name`: `x.to[F64]()`.
    method_generics: Option<((u32, u32), Vec<TyId>)>,
    /// The spans of closure expressions.
    closures: Vec<(u32, u32)>,
    pending: Vec<Pending>,
    try_convs: HashMap<(u32, u32), TryConv>,
    self_modes: HashMap<(u32, u32), ParamMode>,
    method_targets: HashMap<(u32, u32), MethodTarget>,
    /// Span of the callee being checked: `x.f(...)` prefers a method `f` over a field `f`.
    callee: Option<(u32, u32)>,
    fn_decls: HashMap<&'a str, &'a FnDecl>,
    struct_decls: HashMap<&'a str, &'a StructDecl>,
    /// The module of the item being checked (`None`: the program's own file), for field privacy.
    origin: Option<String>,
}

pub fn check(module: &Module, res: &Resolution, cx: &mut TyCtx, diags: &mut Vec<Diag>) -> TypeckResult {
    let mut c = Checker {
        cx,
        module,
        res,
        diags,
        vars: vec![],
        kinds: vec![],
        locals: vec![None; res.locals.len()],
        expr_types: HashMap::new(),
        fcx: vec![],
        method_modes: HashMap::new(),
        pending: vec![],
        try_convs: HashMap::new(),
        self_modes: HashMap::new(),
        method_targets: HashMap::new(),
        callee: None,
        method_generics: None,
        closures: vec![],
        origin: None,
        fn_decls: module
            .items
            .iter()
            .filter_map(|i| match &i.kind {
                ItemKind::Fn(f) => Some((f.name.name.as_str(), f)),
                _ => None,
            })
            .collect(),
        struct_decls: module
            .items
            .iter()
            .filter_map(|i| match &i.kind {
                ItemKind::Struct(s) => Some((s.name.name.as_str(), s)),
                _ => None,
            })
            .collect(),
    };
    c.check_module();
    c.finish()
}

/// Turn an expression used as a type argument (`decode[User]`) into a type.
fn expr_as_type(e: &Expr) -> Option<Type> {
    let kind = match &e.kind {
        ExprKind::Ident(n) => TypeKind::Path { path: vec![Ident { name: n.clone(), span: e.span }], args: vec![] },
        ExprKind::Index { base, args } => {
            let ExprKind::Ident(n) = &base.kind else { return None };
            let mut targs = vec![];
            for a in args {
                match &a.kind {
                    ExprKind::Int(_) => targs.push(TypeArg::Const(Box::new(a.clone()))),
                    _ => targs.push(TypeArg::Type(expr_as_type(a)?)),
                }
            }
            TypeKind::Path { path: vec![Ident { name: n.clone(), span: base.span }], args: targs }
        }
        ExprKind::Unit => TypeKind::Unit,
        ExprKind::Tuple(es) => TypeKind::Tuple(es.iter().map(expr_as_type).collect::<Option<_>>()?),
        ExprKind::SelfType => TypeKind::SelfType,
        _ => return None,
    };
    Some(Type { kind, span: e.span })
}

impl<'a> Checker<'a> {
    // ------------------------------------------------------------ inference variables

    fn fresh(&mut self) -> TyId {
        self.fresh_kind(VarKind::General)
    }

    fn fresh_kind(&mut self, k: VarKind) -> TyId {
        let v = self.vars.len() as u32;
        self.vars.push(None);
        self.kinds.push(k);
        self.cx.intern(Ty::Var(v))
    }

    /// Follow variable bindings (shallow).
    fn shallow(&mut self, mut t: TyId) -> TyId {
        while let Ty::Var(v) = *self.cx.get(t) {
            match self.vars[v as usize] {
                Some(b) => t = b,
                None => break,
            }
        }
        t
    }

    /// Fully substitute bound variables.
    pub fn zonk(&mut self, t: TyId) -> TyId {
        let t = self.shallow(t);
        match self.cx.get(t).clone() {
            Ty::Tuple(ts) => {
                let ts = ts.into_iter().map(|t| self.zonk(t)).collect();
                self.cx.intern(Ty::Tuple(ts))
            }
            Ty::Adt(a, args) => {
                let args = args.into_iter().map(|t| self.zonk(t)).collect();
                self.cx.intern(Ty::Adt(a, args))
            }
            Ty::Builtin(b, args) => {
                let args = args.into_iter().map(|t| self.zonk(t)).collect();
                self.cx.intern(Ty::Builtin(b, args))
            }
            Ty::Fn { params, ret, effects } => {
                let params = params.into_iter().map(|t| self.zonk(t)).collect();
                let ret = self.zonk(ret);
                self.cx.intern(Ty::Fn { params, ret, effects })
            }
            _ => t,
        }
    }

    fn show(&mut self, t: TyId) -> String {
        let z = self.zonk(t);
        let s = self.cx.show(z);
        // Unresolved inference variables: `{integer}`, `{float}` or `_`.
        let mut out = String::new();
        let mut chars = s.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '?' && chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                let mut n = 0usize;
                while let Some(d) = chars.peek().and_then(|c| c.to_digit(10)) {
                    n = n * 10 + d as usize;
                    chars.next();
                }
                out.push_str(match self.kinds.get(n) {
                    Some(VarKind::IntLit) => "{integer}",
                    Some(VarKind::FloatLit) => "{float}",
                    _ => "_",
                });
            } else {
                out.push(c);
            }
        }
        out
    }

    fn occurs(&mut self, v: u32, t: TyId) -> bool {
        let t = self.shallow(t);
        match self.cx.get(t).clone() {
            Ty::Var(w) => w == v,
            Ty::Tuple(ts) | Ty::Adt(_, ts) | Ty::Builtin(_, ts) => ts.into_iter().any(|t| self.occurs(v, t)),
            Ty::Fn { params, ret, .. } => params.into_iter().any(|t| self.occurs(v, t)) || self.occurs(v, ret),
            _ => false,
        }
    }

    fn bind(&mut self, v: u32, t: TyId) -> bool {
        let kind = self.kinds[v as usize];
        match self.cx.get(t).clone() {
            Ty::Var(w) => {
                let wk = self.kinds[w as usize];
                let merged = match (kind, wk) {
                    (VarKind::General, k) | (k, VarKind::General) => k,
                    (a, b) if a == b => a,
                    _ => return false,
                };
                self.kinds[w as usize] = merged;
                self.vars[v as usize] = Some(t);
                true
            }
            ty => {
                let ok = match kind {
                    VarKind::General => true,
                    VarKind::IntLit => matches!(ty, Ty::Int(_)),
                    VarKind::FloatLit => matches!(ty, Ty::Float(_)),
                };
                if !ok || self.occurs(v, t) {
                    return false;
                }
                self.vars[v as usize] = Some(t);
                true
            }
        }
    }

    pub fn unify(&mut self, a: TyId, b: TyId) -> bool {
        let a = self.shallow(a);
        let b = self.shallow(b);
        if a == b {
            return true;
        }
        match (self.cx.get(a).clone(), self.cx.get(b).clone()) {
            (Ty::Error, _) | (_, Ty::Error) | (Ty::Never, _) | (_, Ty::Never) => true,
            (Ty::Var(v), _) => self.bind(v, b),
            (_, Ty::Var(v)) => self.bind(v, a),
            (Ty::Tuple(xs), Ty::Tuple(ys)) => xs.len() == ys.len() && xs.into_iter().zip(ys).all(|(x, y)| self.unify(x, y)),
            (Ty::Adt(i, xs), Ty::Adt(j, ys)) => i == j && xs.into_iter().zip(ys).all(|(x, y)| self.unify(x, y)),
            (Ty::Builtin(i, xs), Ty::Builtin(j, ys)) => i == j && xs.into_iter().zip(ys).all(|(x, y)| self.unify(x, y)),
            (Ty::Fn { params: p1, ret: r1, .. }, Ty::Fn { params: p2, ret: r2, .. }) => {
                p1.len() == p2.len() && p1.into_iter().zip(p2).all(|(x, y)| self.unify(x, y)) && self.unify(r1, r2)
            }
            _ => false,
        }
    }

    /// Unify `found` (type of `e`) with `expected`, reporting a mismatch at `e`.
    fn expect(&mut self, e: &Expr, expected: TyId, found: TyId) {
        if self.unify(expected, found) {
            return;
        }
        let (es, fs) = (self.show(expected), self.show(found));
        let mut d = Diag::error("E0400", e.span, format!("mismatched types: expected `{es}`, found `{fs}`"));
        let exp = self.shallow(expected);
        if matches!(e.kind, ExprKind::Int(_)) && matches!(self.cx.get(exp), Ty::Float(_)) {
            d = d.fix(Span::new(e.span.hi, e.span.hi), ".0").note("integer literals do not convert to floats implicitly");
        } else if matches!(self.cx.get(exp), Ty::Float(_)) || matches!(self.cx.get(exp), Ty::Int(_)) {
            let fsh = self.shallow(found);
            if matches!(self.cx.get(fsh), Ty::Int(_) | Ty::Float(_)) {
                d = d.note(format!("numeric types never convert implicitly; use `.to[{es}]()`"));
            }
        } else if es.starts_with("Opt[") && !fs.starts_with("Opt[") && fs != "_" {
            d = d.fix(Span::new(e.span.lo, e.span.lo), "some(").fix(Span::new(e.span.hi, e.span.hi), ")").note("wrap the value: `some(...)`");
        } else if es.starts_with("Res[") && !fs.starts_with("Res[") && fs != "_" {
            d = d.fix(Span::new(e.span.lo, e.span.lo), "ok(").fix(Span::new(e.span.hi, e.span.hi), ")").note("wrap the value: `ok(...)` (or `err(...)` for a failure)");
        }
        self.diags.push(d);
    }

    fn mismatch(&mut self, span: Span, expected: TyId, found: TyId) {
        if !self.unify(expected, found) {
            let (es, fs) = (self.show(expected), self.show(found));
            self.diags.push(Diag::error("E0400", span, format!("mismatched types: expected `{es}`, found `{fs}`")));
        }
    }

    fn record(&mut self, e: &Expr, t: TyId) -> TyId {
        self.expr_types.insert((e.span.lo, e.span.hi), t);
        t
    }

    fn check_patterns(&mut self) {
        for p in std::mem::take(&mut self.pending) {
            match p {
                Pending::Match { ty, arms } => {
                    let ty = self.zonk(ty);
                    if matches!(self.cx.get(ty), Ty::Error) {
                        continue;
                    }
                    let mut m = Matcher { cx: &mut *self.cx, bad: false };
                    let lowered: Vec<P> = arms.iter().map(|(p, _, _)| m.lower(p, ty)).collect();
                    if m.bad {
                        continue;
                    }
                    let mut rows: Vec<Vec<P>> = vec![];
                    for (i, (pat, guarded, span)) in arms.iter().enumerate() {
                        let lp = &lowered[i];
                        if m.useful(&rows, std::slice::from_ref(lp), &[ty]).is_none() {
                            self.diags.push(
                                Diag::warning("W0002", *span, "unreachable arm: earlier arms already match every value it matches")
                                    .fix(*span, "")
                                    .note("remove it, or move it above the arm that covers it"),
                            );
                        } else if matches!(pat.kind, PatKind::Wild) && !guarded {
                            // `_` on a user enum silently swallows variants added later; name the few it covers.
                            if let Ty::Adt(id, _) = m.cx.get(ty).clone()
                                && m.cx.adt(id).item.is_some()
                                && let AdtKind::Enum(vs) = m.cx.adt(id).kind.clone()
                            {
                                let mut covered = vec![];
                                for i in 0..vs.len() {
                                    let c = Ctor::Variant(i);
                                    let probe = P::Ctor(c.clone(), vec![P::Wild; vs[i].fields.len()]);
                                    if m.useful(&rows, &[probe], &[ty]).is_some() {
                                        let w = Wit::Ctor(c, vec![Wit::Wild; vs[i].fields.len()]);
                                        covered.push(m.show(&w, ty));
                                    }
                                }
                                if (1..=3).contains(&covered.len()) {
                                    self.diags.push(
                                        Diag::warning("W0003", *span, format!("`_` stands for {}; name them so new variants are not silently swallowed", covered.join(", ")))
                                            .fix(pat.span, covered.join(" | ")),
                                    );
                                }
                            }
                        }
                        if !guarded {
                            rows.push(vec![lp.clone()]);
                        }
                    }
                    let flat: Vec<P> = rows.into_iter().map(|mut r| r.remove(0)).collect();
                    let missing = m.missing(&flat, ty, 6);
                    if !missing.is_empty() {
                        let shown = m.cx.show(ty);
                        let close = arms.last().map(|(_, _, s)| s.hi).unwrap_or(0);
                        let insert: String = missing.iter().map(|w| format!("\n{w} => todo()")).collect();
                        let list = missing.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", ");
                        let mut d = Diag::error("E0430", self.match_span(&arms), format!("non-exhaustive match on `{shown}`: {list} not covered"));
                        if close > 0 {
                            d = d.fix(Span::new(close, close), insert);
                        }
                        if missing.iter().any(|w| w == "_") {
                            d = d.note("this type has unlimited values; add a final `_ => ...` arm");
                        }
                        self.diags.push(d);
                    }
                }
                Pending::Try { inner, ret, span } => self.check_try(inner, ret, span),
                Pending::Discarded { ty, span, ret } => {
                    let ty = self.zonk(ty);
                    if let Ty::Adt(id, _) = self.cx.get(ty)
                        && *id == self.cx.res
                    {
                        let ret = self.zonk(ret);
                        let returns_res = matches!(self.cx.get(ret), Ty::Adt(r, _) if *r == self.cx.res);
                        let mut d = Diag::error("E0437", span, "this `Res` is discarded; an error here would go unnoticed");
                        d = if returns_res {
                            d.fix(Span::new(span.hi, span.hi), "?").note("propagate the error with `?`, or handle it with `match`")
                        } else {
                            d.fix(Span::new(span.lo, span.lo), "let _ = ").note("handle it with `match`, or discard it explicitly with `let _ = ...`")
                        };
                        self.diags.push(d);
                    }
                }
                Pending::Variadic { ty, span } => {
                    let ty = self.zonk(ty);
                    let ok = match self.cx.get(ty) {
                        Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Error => true,
                        Ty::Builtin(b, _) => *b == Builtin::Ptr,
                        _ => false,
                    };
                    if !ok {
                        let s = self.show(ty);
                        self.diags.push(
                            Diag::error("E0438", span, format!("`{s}` cannot be passed to a variadic C function"))
                                .note("pass a number, `Bool`, `Char` or `Ptr[T]`; text crosses as `s.to_c()`"),
                        );
                    }
                }
                Pending::Irrefutable { ty, pat, what } => {
                    let ty = self.zonk(ty);
                    if matches!(self.cx.get(ty), Ty::Error) {
                        continue;
                    }
                    let mut m = Matcher { cx: &mut *self.cx, bad: false };
                    let lp = m.lower(&pat, ty);
                    if m.bad {
                        continue;
                    }
                    let missing = m.missing(&[lp], ty, 3);
                    if !missing.is_empty() {
                        let list = missing.iter().map(|w| format!("`{w}`")).collect::<Vec<_>>().join(", ");
                        self.diags.push(
                            Diag::error("E0431", pat.span, format!("{what} pattern can fail: {list} not matched"))
                                .note("use `match` to handle every case"),
                        );
                    }
                }
            }
        }
    }

    fn check_try(&mut self, inner: TyId, ret: TyId, span: Span) {
        let inner = self.zonk(inner);
        let ret = self.zonk(ret);
        let (opt, res) = (self.cx.opt, self.cx.res);
        let (Ty::Adt(i, iargs), rt) = (self.cx.get(inner).clone(), self.cx.get(ret).clone()) else { return };
        if !matches!(rt, Ty::Adt(..)) || matches!(rt, Ty::Adt(r, _) if r != opt && r != res) {
            if matches!(rt, Ty::Var(_) | Ty::Error) {
                return;
            }
            let rs = self.cx.show(ret);
            let want = if i == opt { "Opt[...]".to_string() } else { format!("Res[{rs}, {}]", self.cx.show(iargs[1])) };
            self.diags.push(
                Diag::error("E0432", span, format!("`?` returns early on failure, but the enclosing function returns `{rs}`"))
                    .note(format!("change the return type to `{want}`, or handle the failure with `match`")),
            );
            return;
        }
        let Ty::Adt(r, rargs) = rt else { return };
        let key = (span.lo, span.hi);
        if i == opt && r == opt {
            self.try_convs.insert(key, TryConv::Identity);
            return;
        }
        if i != r {
            let (from, to, how) = if i == opt { ("an `Opt`", "a `Res`", "`x.ok_or(error)?`") } else { ("a `Res`", "an `Opt`", "`x.ok()?`") };
            self.diags.push(Diag::error("E0433", span, format!("`?` on {from} inside a function returning {to}")).note(format!("convert explicitly: {how}")));
            return;
        }
        let (e1, e2) = (iargs[1], rargs[1]);
        if matches!(self.cx.get(e1), Ty::Var(_) | Ty::Error) || matches!(self.cx.get(e2), Ty::Var(_) | Ty::Error) || e1 == e2 {
            self.try_convs.insert(key, TryConv::Identity);
            return;
        }
        // Automatic wrapping: the target error enum has exactly one variant holding exactly `e1`.
        if let Ty::Adt(eid, eargs) = self.cx.get(e2).clone()
            && let AdtKind::Enum(vs) = self.cx.adt(eid).kind.clone()
        {
            let map: HashMap<String, TyId> = self.cx.adt(eid).generics.iter().cloned().zip(eargs).collect();
            let mut hits = vec![];
            for (vi, v) in vs.iter().enumerate() {
                if !v.named && v.fields.len() == 1 && self.cx.subst(v.fields[0].ty, &map) == e1 {
                    hits.push(vi);
                }
            }
            if hits.len() == 1 {
                self.try_convs.insert(key, TryConv::Variant(eid, hits[0] as u32));
                return;
            }
        }
        // `impl From[E1] for E2`.
        if let Some(head) = self.cx.head(e2)
            && self.cx.impls.iter().any(|im| im.trait_.as_deref() == Some("From") && self.cx.head(im.target) == Some(head) && im.trait_args.first() == Some(&e1))
        {
            self.try_convs.insert(key, TryConv::From);
            return;
        }
        let (a, b) = (self.cx.show(e1), self.cx.show(e2));
        self.diags.push(
            Diag::error("E0432", span, format!("`?` cannot convert error `{a}` into `{b}`"))
                .note(format!("add a variant holding it to `{b}` (e.g. `Wrapped({a})`), or implement `From[{a}] for {b}`")),
        );
    }

    /// Check a contract against literal inputs. `bind` maps names to known values.
    fn static_contract(&mut self, cond: &Expr, bind: &HashMap<String, Val>, span: Span, what: &str) {
        let env = |n: &str| bind.get(n).cloned().or_else(|| self.const_val(n));
        if let Some(Val::Bool(false)) = consteval::eval(cond, &env) {
            let mut names: Vec<&String> = bind.keys().filter(|k| mentions(cond, k)).collect();
            names.sort();
            let given = names.iter().map(|n| format!("{n} = {}", bind[*n])).collect::<Vec<_>>().join(", ");
            let text = expr_text(cond);
            let mut d = Diag::error("E0435", span, format!("{what} violates `{text}`"));
            if !given.is_empty() {
                d = d.note(format!("with {given}"));
            }
            self.diags.push(d);
        }
    }

    /// Value of a module constant initialized with a literal expression.
    fn const_val(&self, name: &str) -> Option<Val> {
        self.module.items.iter().find_map(|i| match &i.kind {
            ItemKind::Const(c) if c.name.name == name => consteval::eval(&c.value, &|_| None),
            _ => None,
        })
    }

    /// Contracts that are constant regardless of inputs.
    fn constant_contracts(&mut self, f: &FnDecl) {
        let params: Vec<&str> = f.params.iter().map(|p| p.name.name.as_str()).collect();
        for r in &f.requires {
            if params.iter().any(|p| mentions(r, p)) {
                continue;
            }
            match consteval::eval(r, &|n| self.const_val(n)) {
                Some(Val::Bool(false)) => self.diags.push(Diag::error("E0435", r.span, "this `requires` is always false; the function can never be called")),
                Some(Val::Bool(true)) => self.diags.push(Diag::warning("W0005", r.span, "this contract is always true").fix(r.span, "true").note("remove it")),
                _ => {}
            }
        }
    }

    fn match_span(&self, arms: &[(Pat, bool, Span)]) -> Span {
        match (arms.first(), arms.last()) {
            (Some(a), Some(b)) => a.2.to(b.2),
            _ => Span::default(),
        }
    }

    fn finish(mut self) -> TypeckResult {
        // Default literal variables.
        for v in 0..self.vars.len() {
            if self.vars[v].is_none() {
                match self.kinds[v] {
                    VarKind::IntLit => self.vars[v] = Some(self.cx.common.int),
                    VarKind::FloatLit => self.vars[v] = Some(self.cx.common.float),
                    VarKind::General => {}
                }
            }
        }
        self.check_patterns();
        let mut keys: Vec<_> = self.expr_types.keys().copied().collect();
        keys.sort();
        let mut reported = vec![];
        for k in keys {
            let t = self.expr_types[&k];
            let z = self.zonk(t);
            self.expr_types.insert(k, z);
            // A SIMD vector inside a value's type (a list of vectors, a closure taking one); functions
            // named in calls may take and return vectors.
            if self.cx.nests_vector(z) && (!matches!(self.cx.get(z), Ty::Fn { .. }) || self.closures.contains(&k)) && !reported.contains(&z) {
                reported.push(z);
                self.diags.push(
                    Diag::error("E0456", Span::new(k.0, k.1), format!("`{}` holds a SIMD vector, which cannot be part of another value", self.cx.show(z)))
                        .note("vectors live in registers: keep them in locals and parameters, and take their lanes with `v.to_list()`"),
                );
            }
        }
        let mut local_types = vec![];
        for i in 0..self.locals.len() {
            let t = self.locals[i].unwrap_or(self.cx.common.error);
            local_types.push(self.zonk(t));
        }
        TypeckResult { method_targets: self.method_targets, expr_types: self.expr_types, local_types, try_convs: self.try_convs, self_modes: self.self_modes }
    }

    // ------------------------------------------------------------ helpers

    fn lower(&mut self, t: &Type) -> TyId {
        let env = self.fcx.last().map(|f| f.env.clone()).unwrap_or_default();
        tyctx::lower_type(self.cx, self.module, self.diags, t, &env)
    }

    fn local_id(&self, span: Span) -> Option<u32> {
        match self.res.uses.get(&span.lo) {
            Some(Def::Local(id)) => Some(*id),
            _ => None,
        }
    }

    fn set_local(&mut self, id: &Ident, t: TyId) {
        if let Some(l) = self.local_id(id.span) {
            self.locals[l as usize] = Some(t);
        }
    }

    /// Replace the generic parameters of a signature with fresh variables.
    fn instantiate(&mut self, generics: &[String], tys: &[TyId]) -> (Vec<TyId>, HashMap<String, TyId>) {
        let map: HashMap<String, TyId> = generics.iter().map(|g| (g.clone(), self.fresh())).collect();
        let out = tys.iter().map(|&t| self.cx.subst(t, &map)).collect();
        (out, map)
    }

    fn fn_type(&mut self, sig: &FnSig, span: Span) -> TyId {
        let names: Vec<String> = sig.generics.iter().map(|g| g.name.clone()).collect();
        let mut tys: Vec<TyId> = sig.params.iter().map(|p| p.ty).collect();
        tys.push(sig.ret);
        let (mut inst, map) = self.instantiate(&names, &tys);
        for g in &sig.generics {
            for b in &g.bounds {
                self.oblige(map[&g.name], b, span);
            }
        }
        let ret = inst.pop().unwrap();
        let effects = concrete_effects(sig);
        self.cx.intern(Ty::Fn { params: inst, ret, effects })
    }

    fn fresh_adt(&mut self, id: AdtId) -> (TyId, HashMap<String, TyId>) {
        let generics = self.cx.adt(id).generics.clone();
        let map: HashMap<String, TyId> = generics.iter().map(|g| (g.clone(), self.fresh())).collect();
        let args = generics.iter().map(|g| map[g]).collect();
        (self.cx.intern(Ty::Adt(id, args)), map)
    }

    /// Substitution map from an ADT's generic names to the arguments of `t`.
    fn adt_map(&self, id: AdtId, args: &[TyId]) -> HashMap<String, TyId> {
        self.cx.adt(id).generics.iter().cloned().zip(args.iter().copied()).collect()
    }

    /// `Str` or a list: the types `+` joins and `*` repeats.
    fn is_seq(&mut self, t: TyId) -> bool {
        let t = self.shallow(t);
        matches!(self.cx.get(t), Ty::Str | Ty::Builtin(Builtin::List, _))
    }

    fn is_numeric(&mut self, t: TyId) -> bool {
        let t = self.shallow(t);
        match self.cx.get(t) {
            Ty::Int(_) | Ty::Float(_) | Ty::Error | Ty::Never => true,
            Ty::Var(_) => true,
            _ => false,
        }
    }

    /// `v += w` and `v -= w` of vectors, `*=` and `/=` of float vectors.
    fn vector_assign(&mut self, op: AssignOp, t: TyId) -> bool {
        let t = self.shallow(t);
        self.cx.vector(t).is_some_and(|l| matches!(op, AssignOp::Add | AssignOp::Sub) || l.float() && matches!(op, AssignOp::Mul | AssignOp::Div))
    }

    fn is_integer(&mut self, t: TyId) -> bool {
        let t = self.shallow(t);
        match self.cx.get(t) {
            Ty::Int(_) | Ty::Error | Ty::Never => true,
            Ty::Var(v) => {
                let k = self.kinds[*v as usize];
                if k == VarKind::General {
                    self.kinds[*v as usize] = VarKind::IntLit;
                }
                k != VarKind::FloatLit
            }
            _ => false,
        }
    }

    // ------------------------------------------------------------ items

    fn check_module(&mut self) {
        let module = self.module;
        // Constants first, so functions see their (possibly inferred) types.
        for item in &module.items {
            if let ItemKind::Const(c) = &item.kind {
                self.origin = item.origin.clone();
                self.check_const(c, None);
            }
        }
        self.origin = None;
        self.check_derives();
        for (idx, item) in module.items.iter().enumerate() {
            self.origin = item.origin.clone();
            match &item.kind {
                ItemKind::Fn(f) => {
                    let sig = self.cx.fns[&f.name.name].clone();
                    self.check_fn(f, &sig, Env::default(), None, HashMap::new());
                }
                ItemKind::Impl(i) => {
                    let impl_bounds: HashMap<String, Vec<String>> = self
                        .cx
                        .impls
                        .iter()
                        .find(|d| d.item == idx as u32)
                        .map(|d| d.generics.iter().map(|g| (g.name.clone(), g.bounds.clone())).collect())
                        .unwrap_or_default();
                    let env = tyctx::env_for(&i.generics);
                    let self_ty = tyctx::lower_type(self.cx, module, self.diags, &i.target, &env);
                    let env = Env { self_ty: Some(self_ty), ..env };
                    for it in &i.items {
                        match &it.kind {
                            ItemKind::Fn(f) => {
                                let sig = tyctx::lower_sig(self.cx, module, self.diags, f, &env, it.vis != Vis::Private);
                                self.check_fn(f, &sig, env.clone(), Some(self_ty), impl_bounds.clone());
                            }
                            ItemKind::Const(c) => self.check_const(c, Some(&env)),
                            _ => {}
                        }
                    }
                }
                ItemKind::Trait(t) => {
                    let mut env = tyctx::env_for(&t.generics);
                    let self_ty = self.cx.intern(Ty::Param("Self".into()));
                    env.self_ty = Some(self_ty);
                    for it in &t.items {
                        if let ItemKind::Fn(f) = &it.kind
                            && f.body.is_some()
                        {
                            let sig = tyctx::lower_sig(self.cx, module, self.diags, f, &env, true);
                            let mut b = HashMap::new();
                            b.insert("Self".to_string(), vec![t.name.name.clone()]);
                            self.check_fn(f, &sig, env.clone(), Some(self_ty), b);
                        }
                    }
                }
                ItemKind::Struct(s) if !s.invariants.is_empty() => {
                    let id = self.cx.adt_by_name[&s.name.name];
                    let AdtKind::Struct(fields) = self.cx.adt(id).kind.clone() else { continue };
                    let env = tyctx::env_for(&s.generics);
                    self.fcx.push(FnCtx::new(self.cx.common.unit, None, false, env, HashMap::new()));
                    // Invariant field names were bound as quiet locals in declaration order.
                    for inv in &s.invariants {
                        self.bind_field_locals(inv, &fields);
                        let b = self.cx.common.bool;
                        self.check_expr(inv, Some(b));
                    }
                    self.pop_fcx();
                }
                ItemKind::Test(t) => {
                    self.fcx.push(FnCtx::new(self.cx.common.unit, None, false, Env::default(), HashMap::new()));
                    for p in &t.params {
                        let ty = match &p.ty {
                            Some(t) => self.lower(t),
                            None => self.cx.common.error,
                        };
                        self.set_local(&p.name, ty);
                    }
                    let u = self.cx.common.unit;
                    self.check_block(&t.body, Some(u));
                    self.pop_fcx();
                }
                _ => {}
            }
        }
    }

    /// Give the quiet field locals used by struct invariants their field types.
    fn bind_field_locals(&mut self, e: &Expr, fields: &[FieldDef]) {
        if let ExprKind::Ident(n) = &e.kind
            && let Some(Def::Local(l)) = self.res.uses.get(&e.span.lo)
            && let Some(f) = fields.iter().find(|f| &f.name == n)
        {
            self.locals[*l as usize] = Some(f.ty);
        }
        match &e.kind {
            ExprKind::Binary { lhs, rhs, .. } => {
                self.bind_field_locals(lhs, fields);
                self.bind_field_locals(rhs, fields);
            }
            ExprKind::Unary { expr, .. } | ExprKind::Field { base: expr, .. } => self.bind_field_locals(expr, fields),
            ExprKind::Call { callee, args } => {
                self.bind_field_locals(callee, fields);
                args.iter().for_each(|a| self.bind_field_locals(&a.expr, fields));
            }
            _ => {}
        }
    }

    fn check_const(&mut self, c: &ConstDecl, env: Option<&Env>) {
        let declared = match env {
            Some(env) => c.ty.as_ref().map(|t| tyctx::lower_type(self.cx, self.module, self.diags, t, env)),
            None => self.cx.consts.get(&c.name.name).copied().flatten(),
        };
        self.fcx.push(FnCtx::new(self.cx.common.unit, None, false, env.cloned().unwrap_or_default(), HashMap::new()));
        let t = self.check_expr(&c.value, declared);
        self.pop_fcx();
        if env.is_none() && declared.is_none() {
            // Inferred constant type: default literals now so functions see a concrete type.
            let t = self.shallow(t);
            let t = match self.cx.get(t) {
                Ty::Var(v) if self.kinds[*v as usize] == VarKind::IntLit => self.cx.common.int,
                Ty::Var(v) if self.kinds[*v as usize] == VarKind::FloatLit => self.cx.common.float,
                _ => self.zonk(t),
            };
            self.cx.consts.insert(c.name.name.clone(), Some(t));
        }
    }

    fn check_fn(&mut self, f: &FnDecl, sig: &FnSig, outer: Env, self_ty: Option<TyId>, outer_bounds: HashMap<String, Vec<String>>) {
        let Some(body) = &f.body else { return };
        let mut env = outer;
        let own = tyctx::env_for(&f.generics);
        env.generics.extend(own.generics);
        env.effect_params.extend(own.effect_params);
        let self_mutable = sig.self_mode == Some(ParamMode::Mut);
        let mut bounds = outer_bounds;
        for g in &sig.generics {
            bounds.insert(g.name.clone(), g.bounds.clone());
        }
        self.fcx.push(FnCtx::new(sig.ret, self_ty, self_mutable, env, bounds));
        let mut i = 0;
        for p in &f.params {
            if p.ty.is_none() {
                continue;
            }
            self.set_local(&p.name, sig.params[i].ty);
            i += 1;
        }
        for r in &f.requires {
            let b = self.cx.common.bool;
            self.check_expr(r, Some(b));
        }
        self.constant_contracts(f);
        for en in &f.ensures {
            if let Some(b) = &en.binding {
                self.set_local(b, sig.ret);
                if sig.ret == self.cx.common.unit {
                    self.diags.push(Diag::error("E0434", b.span, format!("`ensures |{}|` names the result, but `{}` returns nothing", b.name, f.name.name)));
                }
            }
            let b = self.cx.common.bool;
            self.check_expr(&en.cond, Some(b));
        }
        self.check_block(body, Some(sig.ret));
        self.pop_fcx();
    }

    // ------------------------------------------------------------ statements

    fn check_block(&mut self, b: &Block, expected: Option<TyId>) -> TyId {
        let n = b.stmts.len();
        let mut ty = self.cx.common.unit;
        let mut diverges = false;
        for (i, s) in b.stmts.iter().enumerate() {
            let last = i + 1 == n;
            match &s.kind {
                StmtKind::Expr(e) if last => {
                    ty = self.check_expr(e, expected);
                }
                StmtKind::Expr(e) => {
                    let t = self.check_expr(e, None);
                    let ret = self.fcx.last().map(|f| f.ret).unwrap_or(self.cx.common.unit);
                    self.pending.push(Pending::Discarded { ty: t, span: e.span, ret });
                    let t = self.shallow(t);
                    if matches!(self.cx.get(t), Ty::Never) {
                        diverges = true;
                    }
                }
                _ => self.check_stmt(s),
            }
        }
        let has_tail = matches!(b.stmts.last().map(|s| &s.kind), Some(StmtKind::Expr(_)));
        if diverges && !has_tail {
            return self.cx.common.never;
        }
        if !has_tail
            && let Some(exp) = expected
            && !self.unify(exp, ty)
        {
            let es = self.show(exp);
            let end = Span::new(b.span.hi.saturating_sub(1), b.span.hi.saturating_sub(1));
            self.diags.push(
                Diag::error("E0400", end, format!("this block must evaluate to `{es}`, but it ends without a value"))
                    .note("the last line of a block is its value; end it with an expression of that type"),
            );
        }
        ty
    }

    /// A loop body or an `if` without `else`: its last expression is a statement like the others, whatever its type.
    fn check_loop_body(&mut self, b: &Block) {
        let t = self.check_block(b, None);
        if let Some(Stmt { kind: StmtKind::Expr(e), .. }) = b.stmts.last() {
            let ret = self.fcx.last().map(|f| f.ret).unwrap_or(self.cx.common.unit);
            self.pending.push(Pending::Discarded { ty: t, span: e.span, ret });
        }
    }

    fn check_stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { pat, ty, init } => {
                let declared = ty.as_ref().map(|t| self.lower(t));
                let t = self.check_expr(init, declared);
                let t = declared.unwrap_or(t);
                self.check_pat(pat, t);
                if !matches!(pat.kind, PatKind::Bind(_) | PatKind::Wild) {
                    self.pending.push(Pending::Irrefutable { ty: t, pat: pat.clone(), what: "`let`" });
                }
            }
            StmtKind::Var { name, ty, init } => {
                let declared = ty.as_ref().map(|t| self.lower(t));
                let t = self.check_expr(init, declared);
                self.set_local(name, declared.unwrap_or(t));
            }
            StmtKind::Assign { op, place, value } => {
                self.check_assignable(place);
                let pt = self.check_expr(place, None);
                self.check_index_store(place);
                let seq = *op != AssignOp::Set && self.is_seq(pt);
                // `s += t`, `xs += ys` join; `s *= n`, `xs *= n` repeat.
                let vt = self.check_expr(value, Some(if seq && *op == AssignOp::Mul { self.cx.common.int } else { pt }));
                let mut bad_type = false;
                if seq && matches!(op, AssignOp::Add | AssignOp::Mul) {
                } else if *op != AssignOp::Set && !self.is_numeric(pt) && !self.vector_assign(*op, pt) {
                    let s = self.show(pt);
                    self.diags.push(Diag::error("E0401", place.span, format!("compound assignment needs a numeric type, found `{s}`")));
                    bad_type = true;
                }
                let _ = vt;
                // `m[k] += d` starts a missing key from the value type's `Default`.
                if *op != AssignOp::Set && !bad_type && self.is_map_index(place) {
                    match self.implements(pt, "Default") {
                        Some(false) => {
                            let s = self.show(pt);
                            self.diags.push(
                                Diag::error("E0428", place.span, format!("`{s}` does not implement `Default`: `m[k] += d` starts a missing key from its default value"))
                                    .note("insert the key first: `m.insert(k, v)`, or use `m.update(k, start, |v| ...)`"),
                            );
                        }
                        None => self.oblige(pt, "Default", place.span),
                        Some(true) => {}
                    }
                }
            }
            StmtKind::Defer(e) => {
                self.check_expr(e, None);
            }
            StmtKind::Assert { cond, msg } => {
                let b = self.cx.common.bool;
                self.check_expr(cond, Some(b));
                if let Some(m) = msg {
                    let st = self.cx.common.str;
                    self.check_expr(m, Some(st));
                }
            }
            StmtKind::Expr(e) => {
                self.check_expr(e, None);
            }
        }
    }

    fn is_map(&mut self, t: TyId) -> bool {
        let t = self.shallow(t);
        matches!(self.cx.get(t), Ty::Adt(id, _) if self.cx.adt(*id).name == "Map" && self.cx.adt(*id).item.is_some())
    }

    /// Is `place` an index into a `Map` (`m[k]`)?
    fn is_map_index(&mut self, place: &Expr) -> bool {
        if let ExprKind::Index { base, .. } = &place.kind
            && let Some(&t) = self.expr_types.get(&(base.span.lo, base.span.hi))
        {
            return self.is_map(t);
        }
        false
    }

    /// Lists and maps can be changed by index; other indexable types (`Index[K, V]`, strings) have no store.
    fn check_index_store(&mut self, place: &Expr) {
        if let ExprKind::Tuple(es) = &place.kind {
            es.iter().for_each(|e| self.check_index_store(e));
            return;
        }
        let mut cur = place;
        loop {
            match &cur.kind {
                ExprKind::Index { base, .. } => {
                    if let Some(&t) = self.expr_types.get(&(base.span.lo, base.span.hi)) {
                        let t = self.shallow(t);
                        if matches!(self.cx.get(t), Ty::Adt(..) | Ty::Param(_) | Ty::Str | Ty::Bytes) && !self.is_map(t) {
                            let s = self.show(t);
                            self.diags.push(Diag::error("E0408", place.span, format!("cannot assign through an index of `{s}`: only lists and maps can be changed by index")));
                            return;
                        }
                    }
                    cur = base;
                }
                ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } => cur = base,
                _ => return,
            }
        }
    }

    fn check_assignable(&mut self, place: &Expr) {
        // `(a, b) = ...`: every element is a place.
        if let ExprKind::Tuple(es) = &place.kind {
            es.iter().for_each(|e| self.check_assignable(e));
            return;
        }
        let mut root = place;
        loop {
            match &root.kind {
                ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } | ExprKind::Index { base, .. } => root = base,
                _ => break,
            }
        }
        match &root.kind {
            ExprKind::Ident(n) => {
                if let Some(Def::Local(l)) = self.res.uses.get(&root.span.lo)
                    && !self.res.locals[*l as usize].mutable
                {
                    let decl = self.res.locals[*l as usize].span;
                    self.diags.push(
                        Diag::error("E0408", place.span, format!("cannot assign to `{n}`: it is immutable"))
                            .note(format!("declare it with `var {n} = ...` (or take it as `mut {n}: T` if it is a parameter)"))
                            .note(format!("declared at offset {}", decl.lo)),
                    );
                } else if !matches!(self.res.uses.get(&root.span.lo), Some(Def::Local(_)) | None) {
                    self.diags.push(Diag::error("E0408", place.span, format!("cannot assign to `{n}`: only local variables can be assigned")));
                }
            }
            ExprKind::SelfValue => {
                if !self.fcx.last().is_some_and(|f| f.self_mutable) {
                    self.diags.push(Diag::error("E0408", place.span, "cannot assign through `self`: the method takes `self` immutably; use `mut self`"));
                }
            }
            ExprKind::Error => {}
            _ => self.diags.push(Diag::error("E0408", place.span, "this expression cannot be assigned to")),
        }
    }

    // ------------------------------------------------------------ patterns

    fn check_pat(&mut self, p: &Pat, expected: TyId) {
        match &p.kind {
            PatKind::Wild | PatKind::Error => {}
            PatKind::Bind(id) => self.set_local(id, expected),
            PatKind::Lit(e) => {
                self.check_expr(e, Some(expected));
            }
            PatKind::Range { lo, hi, .. } => {
                self.check_expr(lo, Some(expected));
                self.check_expr(hi, Some(expected));
                let t = self.shallow(expected);
                if !matches!(self.cx.get(t), Ty::Int(_) | Ty::Char | Ty::Var(_) | Ty::Error) {
                    let s = self.show(expected);
                    self.diags.push(Diag::error("E0412", p.span, format!("range patterns need an integer or `Char`, found `{s}`")));
                }
            }
            PatKind::Tuple(ps) => {
                let elems: Vec<TyId> = ps.iter().map(|_| self.fresh()).collect();
                let tt = self.cx.intern(Ty::Tuple(elems.clone()));
                self.mismatch(p.span, expected, tt);
                for (sub, t) in ps.iter().zip(elems) {
                    self.check_pat(sub, t);
                }
            }
            PatKind::Path(path) => {
                if let Some((adt_ty, vi, map)) = self.pat_variant(path, expected, p.span) {
                    let _ = adt_ty;
                    let (id, v) = vi;
                    let def = self.cx.adt(id).clone();
                    let AdtKind::Enum(vs) = &def.kind else { return };
                    if !vs[v].fields.is_empty() {
                        let name = &vs[v].name;
                        let blanks = vec!["_"; vs[v].fields.len()].join(", ");
                        let fix = if vs[v].named { format!("{name} {{ .. }}") } else { format!("{name}({blanks})") };
                        self.diags.push(Diag::error("E0413", p.span, format!("variant `{name}` has fields; match them")).fix(path.last().unwrap().span, fix));
                    }
                    let _ = map;
                }
            }
            PatKind::Variant { path, args } => {
                let Some((_, (id, v), map)) = self.pat_variant(path, expected, p.span) else {
                    for a in args {
                        let e = self.cx.common.error;
                        self.check_pat(a, e);
                    }
                    return;
                };
                let def = self.cx.adt(id).clone();
                let AdtKind::Enum(vs) = &def.kind else { return };
                let fields = &vs[v].fields;
                if vs[v].named {
                    self.diags.push(Diag::error("E0413", p.span, format!("variant `{}` has named fields; use `{} {{ field, .. }}`", vs[v].name, vs[v].name)));
                } else if fields.len() != args.len() {
                    self.diags.push(Diag::error(
                        "E0413",
                        p.span,
                        format!("variant `{}` has {} field{}, but the pattern has {}", vs[v].name, fields.len(), if fields.len() == 1 { "" } else { "s" }, args.len()),
                    ));
                }
                for (a, f) in args.iter().zip(fields.iter()) {
                    let ft = self.cx.subst(f.ty, &map);
                    self.check_pat(a, ft);
                }
                for a in args.iter().skip(fields.len()) {
                    let e = self.cx.common.error;
                    self.check_pat(a, e);
                }
            }
            PatKind::Struct { path, fields, rest } => {
                let last = path.last().unwrap();
                // Plain struct pattern (`Point { x, y }`) or struct variant (`Rect { w, h }`).
                let (field_defs, map, owner) = if path.len() == 1
                    && let Some(&id) = self.cx.adt_by_name.get(&last.name)
                    && matches!(self.cx.adt(id).kind, AdtKind::Struct(_))
                {
                    let (t, map) = self.fresh_adt(id);
                    self.mismatch(p.span, expected, t);
                    let AdtKind::Struct(fs) = self.cx.adt(id).kind.clone() else { unreachable!() };
                    (fs, map, last.name.clone())
                } else if let Some((_, (id, v), map)) = self.pat_variant(path, expected, p.span) {
                    let AdtKind::Enum(vs) = self.cx.adt(id).kind.clone() else { return };
                    (vs[v].fields.clone(), map, vs[v].name.clone())
                } else {
                    for (n, sub) in fields {
                        let e = self.cx.common.error;
                        match sub {
                            Some(s) => self.check_pat(s, e),
                            None => self.set_local(n, e),
                        }
                    }
                    return;
                };
                for (n, sub) in fields {
                    let ft = match field_defs.iter().find(|f| f.name == n.name) {
                        Some(f) => self.cx.subst(f.ty, &map),
                        None => {
                            let mut d = Diag::error("E0403", n.span, format!("`{owner}` has no field `{}`", n.name));
                            if let Some(s) = suggest(&n.name, field_defs.iter().map(|f| f.name.as_str())) {
                                d = d.guess(n.span, s.to_string());
                            }
                            self.diags.push(d);
                            self.cx.common.error
                        }
                    };
                    match sub {
                        Some(s) => self.check_pat(s, ft),
                        None => self.set_local(n, ft),
                    }
                }
                if !rest {
                    let missing: Vec<&str> =
                        field_defs.iter().filter(|f| !fields.iter().any(|(n, _)| n.name == f.name)).map(|f| f.name.as_str()).collect();
                    if !missing.is_empty() {
                        let close = Span::new(p.span.hi - 1, p.span.hi - 1);
                        self.diags.push(
                            Diag::error("E0402", p.span, format!("pattern does not mention field{} {}", if missing.len() == 1 { "" } else { "s" }, missing.iter().map(|m| format!("`{m}`")).collect::<Vec<_>>().join(", ")))
                                .fix(close, ", .. "),
                        );
                    }
                }
            }
            PatKind::Or(alts) => {
                for a in alts {
                    self.check_pat(a, expected);
                }
            }
        }
    }

    /// Resolve a variant pattern path against the expected type.
    /// Returns (enum type, (adt, variant index), generic substitution).
    #[allow(clippy::type_complexity)]
    fn pat_variant(&mut self, path: &[Ident], expected: TyId, span: Span) -> Option<(TyId, (AdtId, usize), HashMap<String, TyId>)> {
        let vname = &path.last().unwrap().name;
        let exp = self.shallow(expected);
        // Candidate enum: explicit (`Shape.Circle`), from the expected type, or by unique variant name.
        let adt = if path.len() >= 2 {
            // The enum may be qualified by its module: `fs.Err.NotFound`.
            let first = if path.len() > 2 { crate::stdlib::module_of(self.module, &path[0].name).unwrap_or_else(|| path[0].name.clone()) } else { path[0].name.clone() };
            let ename = std::iter::once(first.as_str()).chain(path[1..path.len() - 1].iter().map(|i| i.name.as_str())).collect::<Vec<_>>().join(".");
            let ename = if ename == "Self" {
                let st = self.fcx.last().and_then(|f| f.self_ty);
                match st.map(|t| self.cx.get(t).clone()) {
                    Some(Ty::Adt(id, _)) => Some(id),
                    _ => None,
                }
            } else {
                self.cx.adt_by_name.get(&ename).copied()
            };
            if ename.is_none() {
                self.diags.push(Diag::error("E0409", span, format!("`{}` is not an enum", path[path.len() - 2].name)));
                return None;
            }
            ename
        } else if let Ty::Adt(id, _) = self.cx.get(exp).clone() {
            Some(id)
        } else if matches!(vname.as_str(), "some" | "none") {
            Some(self.cx.opt)
        } else if matches!(vname.as_str(), "ok" | "err") {
            Some(self.cx.res)
        } else {
            let owners: Vec<AdtId> = (0..self.cx.adts.len() as u32).map(AdtId).filter(|&id| self.cx.adt(id).variant(vname).is_some()).collect();
            if owners.len() == 1 { Some(owners[0]) } else { None }
        };
        let Some(id) = adt else {
            if !matches!(self.cx.get(exp), Ty::Error) {
                self.diags.push(Diag::error("E0409", span, format!("cannot tell which enum variant `{vname}` belongs to; qualify it: `Enum.{vname}`")));
            }
            return None;
        };
        let def = self.cx.adt(id).clone();
        let Some((vi, _)) = def.variant(vname) else {
            let AdtKind::Enum(vs) = &def.kind else {
                let s = self.show(expected);
                self.diags.push(Diag::error("E0409", span, format!("`{vname}` is not a variant: `{s}` is a struct")));
                return None;
            };
            let mut d = Diag::error("E0409", path.last().unwrap().span, format!("enum `{}` has no variant `{vname}`", def.name));
            if let Some(s) = suggest(vname, vs.iter().map(|v| v.name.as_str())) {
                d = d.guess(path.last().unwrap().span, s.to_string());
            } else {
                d = d.note(format!("variants: {}", vs.iter().map(|v| v.name.as_str()).collect::<Vec<_>>().join(", ")));
            }
            self.diags.push(d);
            return None;
        };
        let (t, map) = self.fresh_adt(id);
        self.mismatch(span, expected, t);
        Some((t, (id, vi), map))
    }

    // ------------------------------------------------------------ expressions

    pub fn check_expr(&mut self, e: &Expr, expected: Option<TyId>) -> TyId {
        let t = self.infer(e, expected);
        if let Some(exp) = expected {
            // Control-flow expressions push the expected type into their branches,
            // which report mismatches themselves; don't report twice.
            let propagated = matches!(
                e.kind,
                ExprKind::Block(_) | ExprKind::Unsafe(_) | ExprKind::If { else_: Some(_), .. } | ExprKind::Match { .. } | ExprKind::Comptime(_) | ExprKind::With { .. }
            );
            if propagated {
                self.unify(exp, t);
            } else {
                self.expect(e, exp, t);
            }
        }
        self.record(e, t)
    }

    fn infer(&mut self, e: &Expr, expected: Option<TyId>) -> TyId {
        let c = self.cx.common;
        match &e.kind {
            ExprKind::Int(_) => self.fresh_kind(VarKind::IntLit),
            ExprKind::Float(_) => self.fresh_kind(VarKind::FloatLit),
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPart::Expr(x) = p {
                        self.check_expr(x, None);
                    }
                }
                c.str
            }
            ExprKind::Char(_) => c.char,
            ExprKind::Bool(_) => c.bool,
            ExprKind::Unit => c.unit,
            ExprKind::Error => c.error,
            ExprKind::Ident(name) => self.ident(name, e.span),
            ExprKind::SelfValue => self.fcx.last().and_then(|f| f.self_ty).unwrap_or(c.error),
            ExprKind::SelfType => self.fresh(),
            ExprKind::Tuple(es) => {
                let exp: Vec<Option<TyId>> = match expected.map(|t| self.shallow(t)).map(|t| self.cx.get(t).clone()) {
                    Some(Ty::Tuple(ts)) if ts.len() == es.len() => ts.into_iter().map(Some).collect(),
                    _ => vec![None; es.len()],
                };
                let ts = es.iter().zip(exp).map(|(e, x)| self.check_expr(e, x)).collect();
                self.cx.intern(Ty::Tuple(ts))
            }
            ExprKind::List(es) => {
                let elem = match expected.map(|t| self.shallow(t)).map(|t| self.cx.get(t).clone()) {
                    Some(Ty::Builtin(Builtin::List, a)) => a[0],
                    _ => self.fresh(),
                };
                for x in es {
                    self.check_expr(x, Some(elem));
                }
                self.cx.intern(Ty::Builtin(Builtin::List, vec![elem]))
            }
            ExprKind::StructLit { ty, fields } => self.struct_lit(e, ty, fields),
            ExprKind::Unary { op, expr } => {
                let t = self.check_expr(expr, expected);
                let ok = match op {
                    UnOp::Neg => {
                        let t2 = self.shallow(t);
                        if let Ty::Int(i) = self.cx.get(t2)
                            && !i.signed()
                        {
                            false
                        } else {
                            self.is_numeric(t)
                        }
                    }
                    UnOp::BitNot => self.is_integer(t),
                    UnOp::Not => {
                        self.mismatch(expr.span, c.bool, t);
                        true
                    }
                };
                if !ok {
                    let s = self.show(t);
                    let what = if *op == UnOp::Neg { "negation needs a signed number" } else { "`~` needs an integer" };
                    self.diags.push(Diag::error("E0401", e.span, format!("{what}, found `{s}`")));
                }
                t
            }
            ExprKind::Binary { op, lhs, rhs } => self.binary(e, *op, lhs, rhs, expected),
            ExprKind::Range { lo, hi, .. } => {
                let elem = self.fresh_kind(VarKind::IntLit);
                if let Some(l) = lo {
                    self.check_expr(l, Some(elem));
                }
                if let Some(h) = hi {
                    self.check_expr(h, Some(elem));
                }
                // A range with both ends is a list of its values; open ranges only slice.
                let kind = if lo.is_some() && hi.is_some() { Builtin::List } else { Builtin::Range };
                self.cx.intern(Ty::Builtin(kind, vec![elem]))
            }
            ExprKind::Call { callee, args } => {
                let t = self.call(e, callee, args);
                // `asm` where no value is wanted: its `rax` is dropped.
                let asm = matches!(&callee.kind, ExprKind::Ident(n) if n == "asm") && matches!(self.res.uses.get(&callee.span.lo), Some(Def::Builtin));
                if asm && expected.is_some_and(|x| self.shallow(x) == self.cx.common.unit) { self.cx.common.unit } else { t }
            }
            ExprKind::Index { base, args } => self.index(e, base, args),
            ExprKind::Field { base, name } => self.field(e, base, name),
            ExprKind::TupleField { base, index } => {
                let bt = self.check_expr(base, None);
                let bt = self.shallow(bt);
                match self.cx.get(bt).clone() {
                    Ty::Tuple(ts) if (*index as usize) < ts.len() => ts[*index as usize],
                    Ty::Var(_) | Ty::Error => self.fresh(),
                    _ => {
                        let s = self.show(bt);
                        self.diags.push(Diag::error("E0406", e.span, format!("`{s}` has no field `{index}`")));
                        c.error
                    }
                }
            }
            ExprKind::Try(inner) => {
                let t = self.check_expr(inner, None);
                let t = self.shallow(t);
                let ret = self.fcx.last().map(|f| f.ret).unwrap_or(c.unit);
                match self.cx.get(t).clone() {
                    Ty::Adt(id, args) if id == self.cx.opt || id == self.cx.res => {
                        // A closure whose return type is still open takes the shape `?` needs.
                        let rs = self.shallow(ret);
                        if matches!(self.cx.get(rs), Ty::Var(_)) {
                            let v = self.fresh();
                            let shape = if id == self.cx.opt { self.cx.opt_of(v) } else { self.cx.res_of(v, args[1]) };
                            self.unify(rs, shape);
                        }
                        self.pending.push(Pending::Try { inner: t, ret, span: e.span });
                        args[0]
                    }
                    Ty::Var(_) | Ty::Error => {
                        self.pending.push(Pending::Try { inner: t, ret, span: e.span });
                        self.fresh()
                    }
                    _ => {
                        let s = self.show(t);
                        self.diags.push(Diag::error("E0414", e.span, format!("`?` needs an `Opt` or `Res` value, found `{s}`")));
                        c.error
                    }
                }
            }
            ExprKind::If { cond, then, else_ } => {
                self.check_expr(cond, Some(c.bool));
                match else_ {
                    Some(els) => {
                        let tt = self.check_block(then, expected);
                        let target = expected.unwrap_or(tt);
                        let et = self.check_expr(els, Some(target));
                        let tt2 = self.shallow(tt);
                        if matches!(self.cx.get(tt2), Ty::Never) { et } else { tt }
                    }
                    None => {
                        self.check_loop_body(then);
                        c.unit
                    }
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                let st = self.check_expr(scrutinee, None);
                let result = expected.unwrap_or_else(|| self.fresh());
                let mut all_never = !arms.is_empty();
                for arm in arms {
                    self.check_pat(&arm.pat, st);
                    if let Some(g) = &arm.guard {
                        self.check_expr(g, Some(c.bool));
                    }
                    let at = self.check_expr(&arm.body, Some(result));
                    let at = self.shallow(at);
                    if !matches!(self.cx.get(at), Ty::Never) {
                        all_never = false;
                    }
                }
                self.pending.push(Pending::Match { ty: st, arms: arms.iter().map(|a| (a.pat.clone(), a.guard.is_some(), a.span)).collect() });
                if all_never { c.never } else { result }
            }
            ExprKind::For { pat, iter, body } => {
                let it = self.check_expr(iter, None);
                let elem = self.elem_type(iter, it);
                self.check_pat(pat, elem);
                self.pending.push(Pending::Irrefutable { ty: elem, pat: pat.clone(), what: "`for`" });
                self.fcx.last_mut().unwrap().loops.push(None);
                self.check_loop_body(body);
                self.fcx.last_mut().unwrap().loops.pop();
                c.unit
            }
            ExprKind::While { cond, body } => {
                self.check_expr(cond, Some(c.bool));
                self.fcx.last_mut().unwrap().loops.push(None);
                self.check_loop_body(body);
                self.fcx.last_mut().unwrap().loops.pop();
                c.unit
            }
            ExprKind::Loop(body) => {
                let bt = self.fresh();
                self.fcx.last_mut().unwrap().loops.push(Some(bt));
                self.check_loop_body(body);
                self.fcx.last_mut().unwrap().loops.pop();
                if contains_break(body) { bt } else { c.never }
            }
            ExprKind::Block(b) | ExprKind::Unsafe(b) => self.check_block(b, expected),
            ExprKind::Closure { params, ret, body } => {
                self.closures.push((e.span.lo, e.span.hi));
                self.closure(params, ret.as_ref(), body, expected)
            }
            ExprKind::Return(v) => {
                let ret = self.fcx.last().map(|f| f.ret).unwrap_or(c.unit);
                match v {
                    Some(v) => {
                        self.check_expr(v, Some(ret));
                    }
                    None => self.mismatch(e.span, ret, c.unit),
                }
                c.never
            }
            ExprKind::Break(v) => {
                let target = self.fcx.last().and_then(|f| f.loops.last().copied());
                match (target, v) {
                    (Some(Some(bt)), Some(v)) => {
                        self.check_expr(v, Some(bt));
                    }
                    (Some(Some(bt)), None) => self.mismatch(e.span, bt, c.unit),
                    (Some(None), Some(v)) => {
                        self.check_expr(v, None);
                        self.diags.push(Diag::error("E0415", e.span, "`break` with a value is only allowed in `loop`; `for`/`while` evaluate to `()`"));
                    }
                    _ => {}
                }
                c.never
            }
            ExprKind::Continue => c.never,
            ExprKind::Comptime(x) => match crate::ast::reflect_loop(x) {
                Some((pat, base, which, body)) => {
                    let t = self.reflect_for(pat, base, which, body);
                    if let Some(exp) = expected {
                        self.expect(x, exp, t);
                    }
                    t
                }
                None => self.check_expr(x, expected),
            },
            ExprKind::With { value, body, .. } => {
                self.check_expr(value, None);
                self.check_block(body, expected)
            }
        }
    }

    fn ident(&mut self, name: &str, span: Span) -> TyId {
        let c = self.cx.common;
        match self.res.uses.get(&span.lo).copied() {
            Some(Def::Local(l)) => self.locals[l as usize].unwrap_or_else(|| {
                // Used before its type is known (e.g. bound later in a closure); stay flexible.
                c.error
            }),
            Some(Def::Item(i)) => match &self.module.items[i as usize].kind {
                ItemKind::Fn(_) | ItemKind::Extern(_) => match self.cx.fns.get(name).cloned() {
                    Some(sig) => self.fn_type(&sig, span),
                    None => c.error,
                },
                ItemKind::Const(_) => self.cx.consts.get(name).copied().flatten().unwrap_or_else(|| self.fresh()),
                _ => {
                    self.diags.push(Diag::error("E0411", span, format!("`{name}` is a type, not a value")).note(format!("construct it with `{name} {{ ... }}` or call an associated function `{name}.new(...)`")));
                    c.error
                }
            },
            Some(Def::Builtin) => match name {
                "none" => {
                    let t = self.fresh();
                    self.cx.opt_of(t)
                }
                "some" => {
                    let t = self.fresh();
                    let o = self.cx.opt_of(t);
                    self.cx.intern(Ty::Fn { params: vec![t], ret: o, effects: vec![] })
                }
                "ok" | "err" => {
                    let (t, er) = (self.fresh(), self.fresh());
                    let r = self.cx.res_of(t, er);
                    let p = if name == "ok" { t } else { er };
                    self.cx.intern(Ty::Fn { params: vec![p], ret: r, effects: vec![] })
                }
                "panic" | "todo" | "unreachable" => {
                    let params = if name == "panic" { vec![c.str] } else { vec![] };
                    self.cx.intern(Ty::Fn { params, ret: c.never, effects: vec!["panic".into()] })
                }
                "asm" => self.cx.intern(Ty::Fn { params: vec![c.str], ret: c.int, effects: vec!["unsafe".into()] }),
                _ => self.fresh(),
            },
            // Modules, generic parameters as values, and std items are completed later.
            Some(Def::Import(_)) | Some(Def::Generic) | None => self.fresh(),
        }
    }


    fn binary(&mut self, e: &Expr, op: BinOp, lhs: &Expr, rhs: &Expr, expected: Option<TyId>) -> TyId {
        let c = self.cx.common;
        match op {
            BinOp::And | BinOp::Or => {
                self.check_expr(lhs, Some(c.bool));
                self.check_expr(rhs, Some(c.bool));
                c.bool
            }
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge => {
                let lt = self.check_expr(lhs, None);
                self.check_expr(rhs, Some(lt));
                let tr = if matches!(op, BinOp::Eq | BinOp::Ne) { "Eq" } else { "Ord" };
                self.oblige(lt, tr, e.span);
                c.bool
            }
            BinOp::Pow => {
                let lt = self.check_expr(lhs, expected);
                let st = self.shallow(lt);
                match self.cx.get(st).clone() {
                    Ty::Var(v) => {
                        let target = if self.kinds[v as usize] == VarKind::FloatLit { c.float } else { c.int };
                        self.unify(lt, target);
                    }
                    Ty::Int(IntTy::I64) | Ty::Float(FloatTy::F64) | Ty::Error | Ty::Never => {}
                    _ => {
                        let s = self.show(lt);
                        self.diags.push(
                            Diag::error("E0401", e.span, format!("`**` needs an `Int` or `Float` base, found `{s}`"))
                                .note("convert first: `x.to[Int]()`; other number types have no power operator"),
                        );
                    }
                }
                self.check_expr(rhs, Some(c.int));
                lt
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div | BinOp::Rem => {
                // `n * [x]` and `n * "ab"`: the expected type of the whole is not the type of the left operand.
                let seq_expected = expected.is_some_and(|x| {
                    let x = self.shallow(x);
                    self.is_seq(x) || matches!(self.cx.get(x), Ty::Var(v) if self.kinds[*v as usize] == VarKind::General)
                });
                let lt = self.check_expr(lhs, if op == BinOp::Mul && seq_expected { None } else { expected });
                let slt = self.shallow(lt);
                if self.is_seq(slt) && matches!(op, BinOp::Add | BinOp::Mul) {
                    if op == BinOp::Mul {
                        // `[x] * n`, `"ab" * n`
                        self.check_expr(rhs, Some(c.int));
                    } else if matches!(self.cx.get(slt), Ty::Str) {
                        let rt = self.check_expr(rhs, None);
                        if !self.unify(c.str, rt) {
                            let s = self.show(rt);
                            self.diags.push(
                                Diag::error("E0401", e.span, format!("`+` joins two strings, found `Str` and `{s}`"))
                                    .note("put other values into the text with interpolation: \"text{value}\""),
                            );
                        }
                    } else {
                        self.check_expr(rhs, Some(lt));
                    }
                    return lt;
                }
                if op == BinOp::Mul && matches!(self.cx.get(slt), Ty::Int(_) | Ty::Var(_)) {
                    let rt = self.check_expr(rhs, None);
                    let srt = self.shallow(rt);
                    if self.is_seq(srt) {
                        // `n * [x]`, `n * "ab"`
                        self.expect(lhs, c.int, lt);
                        return rt;
                    }
                    self.expect(rhs, lt, rt);
                } else {
                    self.check_expr(rhs, Some(lt));
                }
                let tr = match op {
                    BinOp::Add => "Add",
                    BinOp::Sub => "Sub",
                    BinOp::Mul => "Mul",
                    BinOp::Div => "Div",
                    _ => "Rem",
                };
                let st = self.shallow(lt);
                match self.cx.get(st).clone() {
                    Ty::Int(_) | Ty::Float(_) | Ty::Var(_) | Ty::Error | Ty::Never => {}
                    _ => match self.implements(lt, tr) {
                        Some(true) => {}
                        None => self.oblige(lt, tr, e.span),
                        Some(false) => {
                            let s = self.show(lt);
                            let mut d = Diag::error("E0401", e.span, format!("`{}` needs numbers or a type implementing `{tr}`, found `{s}`", op_text(op)));
                            if matches!(self.cx.get(st), Ty::Param(_)) {
                                d = d.note(format!("add a bound: `[{s}: {tr}]`"));
                            } else {
                                d = d.note(format!("implement it: `impl {tr} for {s} {{ ... }}`"));
                            }
                            self.diags.push(d);
                        }
                    },
                }
                lt
            }
            BinOp::BitAnd | BinOp::BitOr | BinOp::BitXor | BinOp::Shl | BinOp::Shr => {
                let lt = self.check_expr(lhs, expected);
                if matches!(op, BinOp::Shl | BinOp::Shr) {
                    let r = self.fresh_kind(VarKind::IntLit);
                    self.check_expr(rhs, Some(r));
                } else {
                    self.check_expr(rhs, Some(lt));
                }
                let sl = self.shallow(lt);
                let int_vector = !matches!(op, BinOp::Shl | BinOp::Shr) && self.cx.vector(sl).is_some_and(|l| !l.float());
                if !self.is_integer(lt) && !int_vector {
                    let s = self.show(lt);
                    self.diags.push(Diag::error("E0401", e.span, format!("bit operations need integers, found `{s}`")));
                }
                lt
            }
        }
    }

    fn src(&self, e: &Expr) -> String {
        // Spans index the file text; recover the snippet through the resolver-independent module is not
        // possible here, so reconstruct simple identifiers only.
        match &e.kind {
            ExprKind::Ident(n) => n.clone(),
            ExprKind::Field { base, name } => format!("{}.{}", self.src(base), name.name),
            _ => "...".into(),
        }
    }

    fn call(&mut self, e: &Expr, callee: &Expr, args: &[Arg]) -> TyId {
        let c = self.cx.common;
        if let ExprKind::Ident(n) = &callee.kind
            && let Some(Def::Item(_)) = self.res.uses.get(&callee.span.lo)
            && let Some(f) = self.fn_decls.get(n.as_str()).copied()
            && !f.requires.is_empty()
        {
            let mut bind = HashMap::new();
            for (p, a) in f.params.iter().zip(args) {
                if let Some(v) = consteval::eval(&a.expr, &|n| self.const_val(n)) {
                    bind.insert(p.name.name.clone(), v);
                }
            }
            if !bind.is_empty() {
                for r in &f.requires {
                    self.static_contract(r, &bind, e.span, &format!("this call to `{n}`"));
                }
            }
        }
        // Enum variant constructor through a path: `Shape.Circle(1.0)`.
        self.callee = Some((callee.span.lo, callee.span.hi));
        let ct = self.check_expr(callee, None);
        let ct = self.shallow(ct);
        match self.cx.get(ct).clone() {
            Ty::Fn { params, ret, .. } => {
                // A variadic C function takes any number of arguments after its parameters.
                let variadic = match &callee.kind {
                    ExprKind::Ident(n) if matches!(self.res.uses.get(&callee.span.lo), Some(Def::Item(_))) => self.cx.fns.get(n.as_str()).is_some_and(|s| s.variadic),
                    _ => false,
                };
                if variadic && args.len() < params.len() {
                    let fname = self.src(callee);
                    self.diags.push(Diag::error(
                        "E0404",
                        e.span,
                        format!("`{fname}` takes at least {} argument{}, but {} were given", params.len(), if params.len() == 1 { "" } else { "s" }, args.len()),
                    ));
                } else if !variadic && params.len() != args.len() {
                    let fname = self.src(callee);
                    self.diags.push(Diag::error(
                        "E0404",
                        e.span,
                        format!("`{fname}` takes {} argument{}, but {} were given", params.len(), if params.len() == 1 { "" } else { "s" }, args.len()),
                    ));
                }
                let modes = self.param_modes(callee);
                for (i, a) in args.iter().enumerate() {
                    let pt = params.get(i).copied();
                    let t = self.check_expr(&a.expr, pt);
                    if variadic && i >= params.len() {
                        self.pending.push(Pending::Variadic { ty: t, span: a.expr.span });
                    }
                    if let Some(Some(m)) = modes.as_ref().map(|ms| ms.get(i).copied())
                        && m != a.mode
                    {
                        let kw = |m: ParamMode| match m {
                            ParamMode::Mut => "mut ",
                            ParamMode::Own => "own ",
                            ParamMode::Borrow => "",
                        };
                        let d = match (m, a.mode) {
                            (ParamMode::Borrow, _) => Diag::error("E0405", a.expr.span, format!("parameter {} is passed by borrow; remove `{}`", i + 1, kw(a.mode).trim())),
                            _ => Diag::error("E0405", a.expr.span, format!("parameter {} takes `{}`; the call must say so", i + 1, kw(m).trim()))
                                .fix(Span::new(a.expr.span.lo, a.expr.span.lo), kw(m)),
                        };
                        self.diags.push(d);
                    }
                }
                ret
            }
            Ty::Var(_) | Ty::Error => {
                for a in args {
                    self.check_expr(&a.expr, None);
                }
                self.fresh()
            }
            _ => {
                let s = self.show(ct);
                self.diags.push(Diag::error("E0416", callee.span, format!("`{s}` is not a function")));
                for a in args {
                    self.check_expr(&a.expr, None);
                }
                c.error
            }
        }
    }

    /// Parameter passing modes of a directly named function.
    fn param_modes(&self, callee: &Expr) -> Option<Vec<ParamMode>> {
        if let ExprKind::Ident(n) = &callee.kind
            && let Some(Def::Item(_)) = self.res.uses.get(&callee.span.lo)
        {
            return self.cx.fns.get(n).map(|s| s.params.iter().map(|p| p.mode).collect());
        }
        if let ExprKind::Index { base, .. } = &callee.kind {
            return self.param_modes(base);
        }
        // A library function reached through its module: `json.write(v, mut out)`.
        if let ExprKind::Field { base, name } = &callee.kind
            && matches!(base.kind, ExprKind::Ident(_))
            && matches!(self.res.uses.get(&base.span.lo), Some(Def::Import(_)))
            && let Some(Def::Item(i)) = self.res.uses.get(&name.span.lo)
            && let ItemKind::Fn(f) = &self.module.items[*i as usize].kind
        {
            return self.cx.fns.get(&f.name.name).map(|s| s.params.iter().map(|p| p.mode).collect());
        }
        self.method_modes.get(&(callee.span.lo, callee.span.hi)).cloned()
    }

    /// `comptime for f in type_info[T].fields { .. }` (also `.variants`, and `v.fields` of a variant
    /// `v`): the body is checked once, the field's type being a generic parameter `f@<offset>` with
    /// the bounds of `T` (or the traits `T` derives or, for a tuple, has). A body whose value has
    /// that type makes the loop build a `T` from the values of its iterations.
    fn reflect_for(&mut self, pat: &Pat, base: &Expr, which: &str, body: &Block) -> TyId {
        let c = self.cx.common;
        let bt = self.check_expr(base, None);
        let bt = self.shallow(bt);
        let id = |s: &Self, n: &str| s.cx.adt_by_name.get(n).copied();
        let (ti, fi, vi) = (id(self, "TypeInfo"), id(self, "FieldInfo"), id(self, "VariantInfo"));
        let owner = match self.cx.get(bt).clone() {
            Ty::Adt(i, a) if Some(i) == ti => Some(a[0]),
            Ty::Adt(i, a) if Some(i) == vi && which == "fields" => Some(a[1]),
            _ => None,
        };
        let (Some(owner), Some(fi), Some(vi)) = (owner, fi, vi) else {
            if !matches!(self.cx.get(bt), Ty::Error) {
                let s = self.show(bt);
                self.diags.push(Diag::error("E0445", base.span, format!("`comptime for` goes over `type_info[T].fields`, `type_info[T].variants` or the `fields` of a variant, not `{s}`")));
            }
            self.check_pat(pat, c.error);
            self.check_block(body, None);
            return c.unit;
        };
        let name = match &pat.kind {
            PatKind::Bind(id) => id.name.clone(),
            _ => "_".into(),
        };
        let pname = format!("{name}@{}", pat.span.lo);
        let bounds = match self.cx.get(owner).clone() {
            Ty::Param(p) => self.bounds_of(&p),
            Ty::Adt(i, _) => self.cx.derives.get(&i).cloned().unwrap_or_default(),
            Ty::Tuple(_) => ["Eq", "Ord", "Hash", "Show", "Clone", "Default", "Json", "Send"].iter().filter(|t| self.implements(owner, t) == Some(true)).map(|t| t.to_string()).collect(),
            _ => vec![],
        };
        if let Some(f) = self.fcx.last_mut() {
            f.bounds.insert(pname.clone(), bounds);
        }
        let p = self.cx.intern(Ty::Param(pname.clone()));
        let elem = self.cx.intern(Ty::Adt(if which == "fields" { fi } else { vi }, vec![owner, p]));
        self.check_pat(pat, elem);
        let bt = self.check_block(body, None);
        let bt = self.shallow(bt);
        let builds = which == "fields"
            && match self.cx.get(bt).clone() {
                Ty::Param(n) => n == pname,
                Ty::Var(v) => matches!(self.kinds[v as usize], VarKind::General) && self.unify(bt, p),
                _ => false,
            };
        if builds { owner } else { c.unit }
    }

    fn index(&mut self, e: &Expr, base: &Expr, args: &[Expr]) -> TyId {
        let c = self.cx.common;
        // `type_info[T]`: what the compiler knows about `T` (see `reflect_for`).
        if let ExprKind::Ident(n) = &base.kind
            && n == "type_info"
            && matches!(self.res.uses.get(&base.span.lo), Some(Def::Builtin))
            && let Some(ti) = self.cx.adt_by_name.get("TypeInfo").copied()
        {
            let t = match args {
                [a] => match expr_as_type(a) {
                    Some(t) => self.lower(&t),
                    None => {
                        self.diags.push(Diag::error("E0108", a.span, "expected a type"));
                        c.error
                    }
                },
                _ => {
                    self.diags.push(Diag::error("E0300", e.span, format!("`type_info` takes 1 generic argument(s), found {}", args.len())));
                    c.error
                }
            };
            return self.cx.intern(Ty::Adt(ti, vec![t]));
        }
        // Explicit generic instantiation of a named function: `parse[Int](s)`,
        // or of a library function: `json.decode[User](text)`.
        let fn_name = match &base.kind {
            ExprKind::Ident(n) if matches!(self.res.uses.get(&base.span.lo), Some(Def::Item(_))) => Some(n.clone()),
            ExprKind::Field { base: m, name }
                if matches!(m.kind, ExprKind::Ident(_)) && matches!(self.res.uses.get(&m.span.lo), Some(Def::Import(_))) =>
            {
                match self.res.uses.get(&name.span.lo) {
                    Some(Def::Item(i)) => match &self.module.items[*i as usize].kind {
                        ItemKind::Fn(f) => Some(f.name.name.clone()),
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        };
        if let Some(n) = &fn_name
            && let Some(sig) = self.cx.fns.get(n).cloned()
            && !sig.generics.is_empty()
        {
            if args.len() != sig.generics.len() {
                self.diags.push(Diag::error("E0300", e.span, format!("`{n}` takes {} generic argument(s), found {}", sig.generics.len(), args.len())));
            }
            let mut map = HashMap::new();
            for (g, a) in sig.generics.iter().zip(args) {
                let t = match expr_as_type(a) {
                    // Recorded for lowering: a generic used only in the body (`size[T]()`).
                    Some(t) => {
                        let t = self.lower(&t);
                        self.record(a, t)
                    }
                    None => {
                        self.diags.push(Diag::error("E0108", a.span, "expected a type"));
                        c.error
                    }
                };
                map.insert(g.name.clone(), t);
            }
            for g in sig.generics.iter().skip(args.len()) {
                let v = self.fresh();
                map.insert(g.name.clone(), v);
            }
            let params = sig.params.iter().map(|p| self.cx.subst(p.ty, &map)).collect();
            let ret = self.cx.subst(sig.ret, &map);
            let t = self.cx.intern(Ty::Fn { params, ret, effects: concrete_effects(&sig) });
            return self.record(base, t);
        }
        // Explicit generic arguments of a method: `x.to[F64]()`. Naming rules
        // tell types (`UpperCamel`) from index values (`snake_case`, literals).
        if let ExprKind::Field { base: recv, name } = &base.kind
            && !args.is_empty()
            && args.iter().all(|a| expr_as_type(a).is_some() && n_of(a).starts_with(|c: char| c.is_ascii_uppercase()))
        {
            let tys: Vec<TyId> = args
                .iter()
                .map(|a| match expr_as_type(a) {
                    Some(t) => self.lower(&t),
                    None => {
                        self.diags.push(Diag::error("E0108", a.span, "expected a type"));
                        c.error
                    }
                })
                .collect();
            let _ = (recv, name);
            self.method_generics = Some(((base.span.lo, base.span.hi), tys));
            self.callee = Some((base.span.lo, base.span.hi));
            let t = self.check_expr(base, None);
            self.method_generics = None;
            return self.record(e, t);
        }
        let bt = self.check_expr(base, None);
        let bt = self.shallow(bt);
        let (key, val) = match self.cx.get(bt).clone() {
            Ty::Builtin(Builtin::List | Builtin::Array | Builtin::Slice | Builtin::Vec, a) => {
                let k = self.fresh_kind(VarKind::IntLit);
                (k, a[0])
            }
            Ty::Str => {
                let k = self.fresh_kind(VarKind::IntLit);
                (k, c.char)
            }
            Ty::Bytes => {
                let k = self.fresh_kind(VarKind::IntLit);
                (k, c.int)
            }
            Ty::Var(_) | Ty::Error => {
                // Unknown base (e.g. a std function): arguments may be types (`decode[User]`).
                for a in args {
                    match expr_as_type(a) {
                        Some(t) if n_of(a).starts_with(|c: char| c.is_ascii_uppercase()) => {
                            self.lower(&t);
                        }
                        _ => {
                            self.check_expr(a, None);
                        }
                    }
                }
                return self.fresh();
            }
            Ty::Adt(..) | Ty::Param(_) if self.trait_args_of(bt, "Index").is_some() => {
                let a = self.trait_args_of(bt, "Index").unwrap();
                (a[0], a[1])
            }
            _ => {
                let s = self.show(bt);
                self.diags.push(Diag::error("E0417", e.span, format!("`{s}` cannot be indexed")).note("implement `Index[K, V]` to make a type indexable"));
                return c.error;
            }
        };
        if args.len() != 1 {
            self.diags.push(Diag::error("E0417", e.span, "indexing takes exactly one index"));
        }
        if let Some(a) = args.first() {
            // Slicing with a range: `xs[1..3]` yields the same collection type.
            if let ExprKind::Range { .. } = a.kind {
                self.check_expr(a, None);
                return bt;
            }
            self.check_expr(a, Some(key));
        }
        // Map lookup may fail: `m[k]` returns `Opt[V]`.
        val
    }

    fn field(&mut self, e: &Expr, base: &Expr, name: &Ident) -> TyId {
        let c = self.cx.common;
        // Member of an imported standard-library module: `io.print`, `math.PI`.
        if let ExprKind::Ident(_) = &base.kind
            && matches!(self.res.uses.get(&base.span.lo), Some(Def::Import(_)))
            && let Some(Def::Item(i)) = self.res.uses.get(&name.span.lo).copied()
        {
            self.record(base, c.unit);
            match &self.module.items[i as usize].kind {
                ItemKind::Fn(f) => {
                    let sig = self.cx.fns[&f.name.name].clone();
                    return self.fn_type(&sig, e.span);
                }
                ItemKind::Const(k) => return self.cx.consts.get(&k.name.name).copied().flatten().unwrap_or(c.error),
                _ => return c.error,
            }
        }
        // Type path: `Enum.Variant` constructor or `Type.assoc_fn`, possibly
        // qualified by a library module (`time.Duration.from_secs`).
        if let Some(en) = self.type_path(base)
            && let Some(&id) = self.cx.adt_by_name.get(&en)
        {
            let en = &en;
            let def = self.cx.adt(id).clone();
            if let Some((_, v)) = def.variant(&name.name) {
                let (t, map) = self.fresh_adt(id);
                if v.named {
                    self.diags.push(Diag::error("E0418", e.span, format!("`{en}.{}` has named fields; construct it with `{en}.{} {{ ... }}`", name.name, name.name)));
                    return t;
                }
                if v.fields.is_empty() {
                    return t;
                }
                let params = v.fields.iter().map(|f| self.cx.subst(f.ty, &map)).collect();
                return self.cx.intern(Ty::Fn { params, ret: t, effects: vec![] });
            }
            let (t, _) = self.fresh_adt(id);
            if let Some(ft) = self.assoc(e, t, name) {
                return ft;
            }
            let mut cands = self.callable_names(t);
            if let AdtKind::Enum(vs) = &def.kind {
                cands.extend(vs.iter().map(|v| v.name.clone()));
            }
            self.unknown_member(name, &format!("`{en}` has no variant or associated function"), &cands, None);
            return c.error;
        }
        // Associated function of a built-in type: `Ptr.null()`, `Str.from_c(p)`.
        if let ExprKind::Ident(bn) = &base.kind
            && matches!(self.res.uses.get(&base.span.lo), Some(Def::Builtin))
            && let Some(t) = self.builtin_type(bn)
        {
            self.record(base, t);
            if let Some(ft) = self.assoc(e, t, name) {
                return ft;
            }
            let cands = self.callable_names(t);
            if cands.is_empty() {
                // No library impl yet: the type stays open, as for its methods.
                return self.fresh();
            }
            self.unknown_member(name, &format!("`{bn}` has no associated function"), &cands, None);
            return c.error;
        }
        // Generic parameter or `Self`: `T.default()`, `Self.new(...)`.
        let type_param = match &base.kind {
            ExprKind::Ident(g) if matches!(self.res.uses.get(&base.span.lo), Some(Def::Generic)) => Some(self.cx.intern(Ty::Param(g.clone()))),
            ExprKind::SelfType => self.fcx.last().and_then(|f| f.self_ty),
            _ => None,
        };
        if let Some(t) = type_param {
            if let Some(ft) = self.assoc(e, t, name) {
                return ft;
            }
            let shown = self.show(t);
            let cands = self.callable_names(t);
            self.unknown_member(name, &format!("`{shown}` has no associated function"), &cands, Some(t));
            return c.error;
        }
        let called = self.callee == Some((e.span.lo, e.span.hi));
        let bt = self.check_expr(base, None);
        let bt = self.shallow(bt);
        // Struct field, unless this is a call and a method of that name exists.
        if let Ty::Adt(id, args) = self.cx.get(bt).clone()
            && let AdtKind::Struct(fields) = self.cx.adt(id).kind.clone()
            && let Some(f) = fields.iter().find(|f| f.name == name.name)
            && !(called && self.lookup_method(bt, &name.name).is_some())
        {
            if !f.public && self.foreign_adt(id) {
                let shown = self.show(bt);
                self.diags.push(
                    Diag::error("E0216", name.span, format!("field `{}` of `{shown}` is private to its module", name.name))
                        .note("fields are private to the module of their struct unless marked `pub`"),
                );
            }
            let map = self.adt_map(id, &args);
            return self.cx.subst(f.ty, &map);
        }
        // Method.
        if let Some(hit) = self.lookup_method(bt, &name.name) {
            if hit.sig.self_mode.is_none() {
                let shown = self.show(bt);
                self.diags.push(
                    Diag::error("E0425", name.span, format!("`{}` is an associated function of `{shown}`, not a method", name.name))
                        .note(format!("call it on the type: `{}.{}(...)`", type_name(&shown), name.name)),
                );
                return c.error;
            }
            if hit.sig.self_mode == Some(ParamMode::Mut) {
                self.check_mut_receiver(base, &name.name);
            }
            return self.method_type(e, &hit);
        }
        match self.cx.get(bt).clone() {
            Ty::Adt(id, _) if self.cx.adt(id).item.is_some() => {
                let shown = self.show(bt);
                let mut cands = self.callable_names(bt);
                if let AdtKind::Struct(fs) = &self.cx.adt(id).kind {
                    cands.extend(fs.iter().map(|f| f.name.clone()));
                }
                self.unknown_member(name, &format!("`{shown}` has no field or method"), &cands, None);
                c.error
            }
            Ty::Param(_) | Ty::Dyn(_) => {
                let shown = self.show(bt);
                let cands = self.callable_names(bt);
                self.unknown_member(name, &format!("`{shown}` has no method"), &cands, Some(bt));
                c.error
            }
            // Built-in types get their methods from the standard library. For the ones
            // whose methods are all declared there, an unknown name is an error; the
            // others (pointers, arenas, ...) stay open.
            _ if self.closed_builtin(bt) => {
                let shown = self.show(bt);
                let cands = self.callable_names(bt);
                self.unknown_member(name, &format!("`{shown}` has no method"), &cands, None);
                c.error
            }
            _ => self.fresh(),
        }
    }

    /// Whether every method of `t` is declared in the standard library, so that a
    /// name no impl or trait provides cannot exist.
    fn closed_builtin(&self, t: TyId) -> bool {
        match self.cx.get(t) {
            Ty::Int(_) | Ty::Float(_) | Ty::Bool | Ty::Char | Ty::Str | Ty::Unit | Ty::Tuple(_) => true,
            Ty::Var(v) => matches!(self.kinds[*v as usize], VarKind::IntLit | VarKind::FloatLit),
            Ty::Builtin(Builtin::List, _) => true,
            Ty::Adt(id, _) => *id == self.cx.opt || *id == self.cx.res,
            _ => false,
        }
    }

    /// The type a built-in type name denotes, with fresh arguments: `Float`, `Ptr`.
    fn builtin_type(&mut self, name: &str) -> Option<TyId> {
        let c = self.cx.common;
        if let Some(&(_, b, arity)) = Builtin::ALL.iter().find(|(n, b, _)| *n == name && *b != Builtin::Vec) {
            let args = (0..arity).map(|_| self.fresh()).collect();
            return Some(self.cx.intern(Ty::Builtin(b, args)));
        }
        if let Some(&(_, lane, _)) = crate::types::VECTORS.iter().find(|v| v.0 == name) {
            return Some(self.cx.vector_ty(lane));
        }
        Some(match name {
            "Str" => c.str,
            "Bytes" => self.cx.intern(Ty::Bytes),
            "Char" => c.char,
            "Bool" => c.bool,
            "Int" | "I64" => c.int,
            "Float" | "F64" => c.float,
            "I8" => self.cx.intern(Ty::Int(IntTy::I8)),
            "I16" => self.cx.intern(Ty::Int(IntTy::I16)),
            "I32" => self.cx.intern(Ty::Int(IntTy::I32)),
            "U8" => self.cx.intern(Ty::Int(IntTy::U8)),
            "U16" => self.cx.intern(Ty::Int(IntTy::U16)),
            "U32" => self.cx.intern(Ty::Int(IntTy::U32)),
            "U64" => self.cx.intern(Ty::Int(IntTy::U64)),
            "F32" => self.cx.intern(Ty::Float(FloatTy::F32)),
            _ => return None,
        })
    }

    /// The name of the type `e` denotes: `Shape`, or `time.Duration` for a
    /// library type reached through its module (or an alias of it).
    fn type_path(&self, e: &Expr) -> Option<String> {
        match &e.kind {
            ExprKind::Ident(n) if matches!(self.res.uses.get(&e.span.lo), Some(Def::Item(_))) => Some(n.clone()),
            ExprKind::Field { base, name } if matches!(self.res.uses.get(&name.span.lo), Some(Def::Item(_))) => match &base.kind {
                ExprKind::Ident(m) if matches!(self.res.uses.get(&base.span.lo), Some(Def::Import(_))) => {
                    let module = crate::stdlib::module_of(self.module, m).unwrap_or_else(|| m.clone());
                    Some(format!("{module}.{}", name.name))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// The enum `e` names, plainly or through its module: `Shape`, `g.Shape`.
    fn enum_path(&self, e: &Expr) -> Option<String> {
        if let Some(n) = self.type_path(e)
            && self.cx.adt_by_name.contains_key(&n)
        {
            return Some(n);
        }
        match &e.kind {
            ExprKind::Ident(en) if self.cx.adt_by_name.contains_key(en) => Some(en.clone()),
            _ => None,
        }
    }

    /// Whether the struct or enum `id` belongs to another module than the item being checked.
    fn foreign_adt(&self, id: crate::types::AdtId) -> bool {
        match self.cx.adt(id).item {
            Some(i) => self.module.items[i as usize].origin != self.origin,
            None => false,
        }
    }

    fn struct_lit(&mut self, e: &Expr, ty: &Expr, fields: &[FieldInit]) -> TyId {
        let c = self.cx.common;
        let before = self.diags.len();
        // Determine the struct (or struct variant) being built.
        // `time.Duration { .. }`: a library struct named through its module.
        let qualified = if matches!(ty.kind, ExprKind::Field { .. }) { self.type_path(ty) } else { None };
        let path_name = qualified.clone().unwrap_or_else(|| n_of(ty).to_string());
        let target: Option<(TyId, Vec<FieldDef>, String, HashMap<String, TyId>)> = match &ty.kind {
            ExprKind::Ident(_) | ExprKind::Index { .. } | ExprKind::Field { .. }
                if (qualified.is_some() || !matches!(ty.kind, ExprKind::Field { .. })) && self.cx.adt_by_name.contains_key(&path_name) =>
            {
                let name = path_name.clone();
                let id = self.cx.adt_by_name[&name];
                match self.cx.adt(id).kind.clone() {
                    AdtKind::Struct(fs) => {
                        if fs.iter().any(|f| !f.public) && self.foreign_adt(id) {
                            self.diags.push(
                                Diag::error("E0216", ty.span, format!("`{name}` has private fields; it can only be built in its own module"))
                                    .note("fields are private to the module of their struct unless marked `pub`; use the module's functions to make one"),
                            );
                        }
                        let (t, map) = self.fresh_adt(id);
                        if let ExprKind::Index { args, .. } = &ty.kind {
                            let gens = self.cx.adt(id).generics.clone();
                            for (g, a) in gens.iter().zip(args) {
                                if let Some(at) = expr_as_type(a) {
                                    let lt = self.lower(&at);
                                    let v = map[g];
                                    self.unify(v, lt);
                                }
                            }
                        }
                        Some((t, fs, name, map))
                    }
                    AdtKind::Enum(_) => {
                        self.diags.push(Diag::error("E0418", ty.span, format!("`{name}` is an enum; build a variant: `{name}.Variant {{ ... }}` or `{name}.Variant(...)`")));
                        None
                    }
                }
            }
            ExprKind::Field { base, name } if self.enum_path(base).is_some() => {
                let en = &self.enum_path(base).unwrap();
                let id = self.cx.adt_by_name[en];
                match self.cx.adt(id).variant(&name.name).map(|(_, v)| v.clone()) {
                    Some(v) if v.named => {
                        let (t, map) = self.fresh_adt(id);
                        Some((t, v.fields, format!("{en}.{}", name.name), map))
                    }
                    Some(_) => {
                        self.diags.push(Diag::error("E0418", ty.span, format!("`{en}.{}` is not a struct variant; call it: `{en}.{}(...)`", name.name, name.name)));
                        None
                    }
                    None => {
                        self.diags.push(Diag::error("E0409", name.span, format!("enum `{en}` has no variant `{}`", name.name)));
                        None
                    }
                }
            }
            ExprKind::SelfType => {
                let st = self.fcx.last().and_then(|f| f.self_ty);
                match st.map(|t| (t, self.cx.get(t).clone())) {
                    Some((t, Ty::Adt(id, args))) => match self.cx.adt(id).kind.clone() {
                        AdtKind::Struct(fs) => {
                            let map = self.adt_map(id, &args);
                            Some((t, fs, "Self".into(), map))
                        }
                        _ => None,
                    },
                    _ => None,
                }
            }
            _ => None,
        };
        let Some((t, defs, owner, map)) = target else {
            if self.diags.len() == before {
                self.diags.push(Diag::error("E0418", ty.span, "this is not a struct or a struct variant, so it cannot be built with fields"));
            }
            for f in fields {
                if let Some(v) = &f.value {
                    self.check_expr(v, None);
                }
            }
            return c.error;
        };
        let mut seen: Vec<&str> = vec![];
        for f in fields {
            if seen.contains(&f.name.name.as_str()) {
                self.diags.push(Diag::error("E0403", f.name.span, format!("field `{}` given twice", f.name.name)).fix(f.name.span, ""));
            }
            seen.push(&f.name.name);
            let ft = match defs.iter().find(|d| d.name == f.name.name) {
                Some(d) => self.cx.subst(d.ty, &map),
                None => {
                    let mut d = Diag::error("E0403", f.name.span, format!("`{owner}` has no field `{}`", f.name.name));
                    if let Some(s) = suggest(&f.name.name, defs.iter().map(|d| d.name.as_str())) {
                        d = d.guess(f.name.span, s.to_string());
                    } else {
                        d = d.note(format!("fields: {}", defs.iter().map(|d| d.name.as_str()).collect::<Vec<_>>().join(", ")));
                    }
                    self.diags.push(d);
                    c.error
                }
            };
            match &f.value {
                Some(v) => {
                    self.check_expr(v, Some(ft));
                }
                None => {
                    // Shorthand `{ x }` refers to a local named `x`.
                    let vt = self.ident(&f.name.name, f.name.span);
                    self.mismatch(f.name.span, ft, vt);
                }
            }
        }
        let missing: Vec<&FieldDef> = defs.iter().filter(|d| !fields.iter().any(|f| f.name.name == d.name)).collect();
        if !missing.is_empty() {
            let names: Vec<String> = missing.iter().map(|m| format!("`{}`", m.name)).collect();
            let insert: Vec<String> = missing.iter().map(|m| format!("{}: todo()", m.name)).collect();
            let close = Span::new(e.span.hi - 1, e.span.hi - 1);
            let sep = if fields.is_empty() { " " } else { ", " };
            self.diags.push(
                Diag::error("E0402", e.span, format!("missing field{} {} in `{owner}`", if missing.len() == 1 { "" } else { "s" }, names.join(", ")))
                    .fix(close, format!("{sep}{} ", insert.join(", "))),
            );
        }
        if let Some(sd) = self.struct_decls.get(owner.as_str()).copied()
            && !sd.invariants.is_empty()
        {
            let mut bind = HashMap::new();
            for f in fields {
                if let Some(v) = f.value.as_ref().and_then(|v| consteval::eval(v, &|n| self.const_val(n))) {
                    bind.insert(f.name.name.clone(), v);
                }
            }
            for inv in &sd.invariants {
                self.static_contract(inv, &bind, e.span, &format!("this `{owner}` value"));
            }
        }
        t
    }

    fn elem_type(&mut self, iter: &Expr, it: TyId) -> TyId {
        let t = self.shallow(it);
        match self.cx.get(t).clone() {
            Ty::Builtin(Builtin::List | Builtin::Array | Builtin::Slice | Builtin::Range, a) => a[0],
            Ty::Str => self.cx.common.char,
            Ty::Bytes => self.cx.common.int,
            Ty::Var(_) | Ty::Error => self.fresh(),
            Ty::Adt(..) | Ty::Param(_) if self.trait_args_of(t, "Iter").is_some() => self.trait_args_of(t, "Iter").unwrap()[0],
            _ => {
                let s = self.show(t);
                self.diags.push(Diag::error("E0419", iter.span, format!("`{s}` cannot be iterated with `for`")));
                self.cx.common.error
            }
        }
    }


    // ------------------------------------------------------------ traits & methods

    fn pop_fcx(&mut self) {
        let obligations = std::mem::take(&mut self.fcx.last_mut().unwrap().obligations);
        for (t, tr, span) in obligations {
            if self.implements(t, &tr) == Some(false) {
                let s = self.show(t);
                let st = self.shallow(t);
                let mut d = Diag::error("E0428", span, format!("`{s}` does not implement `{tr}`"));
                match self.cx.get(st).clone() {
                    Ty::Param(_) => d = d.note(format!("add a bound to the generic parameter: `[{s}: {tr}]`")),
                    Ty::Adt(id, _) if self.cx.adt(id).item.is_some() => {
                        if tyctx::DERIVABLE.contains(&tr.as_str()) {
                            d = d.note(format!("derive it on the type: `@derive({tr})`"));
                        } else {
                            d = d.note(format!("implement it: `impl {tr} for {} {{ ... }}`", self.cx.adt(id).name));
                        }
                    }
                    _ => {}
                }
                self.diags.push(d);
            }
        }
        self.fcx.pop();
    }

    fn oblige(&mut self, t: TyId, tr: &str, span: Span) {
        if let Some(f) = self.fcx.last_mut() {
            f.obligations.push((t, tr.to_string(), span));
        }
    }

    fn bounds_of(&self, param: &str) -> Vec<String> {
        self.fcx.last().and_then(|f| f.bounds.get(param).cloned()).unwrap_or_default()
    }

    /// Does `t` implement trait `tr`? `None` while `t` is still an unresolved variable.
    fn implements(&mut self, t: TyId, tr: &str) -> Option<bool> {
        let t = self.shallow(t);
        match self.cx.get(t).clone() {
            Ty::Var(v) => match self.kinds[v as usize] {
                VarKind::IntLit => self.implements(self.cx.common.int, tr),
                VarKind::FloatLit => self.implements(self.cx.common.float, tr),
                VarKind::General => None,
            },
            Ty::Error | Ty::Never | Ty::Const(_) => Some(true),
            Ty::Param(p) => Some(self.bounds_of(&p).iter().any(|b| self.cx.trait_implies(b, tr))),
            Ty::Dyn(d) => Some(self.cx.trait_implies(&d, tr)),
            Ty::Adt(id, args) if self.cx.adt(id).item.is_some() => {
                // `Send` is automatic: values move between tasks whole, and tasks take turns.
                let derived = tr == "Send" || self.cx.derives.get(&id).is_some_and(|d| d.iter().any(|x| self.cx.trait_implies(x, tr)));
                if derived {
                    return self.all_impl(&args, tr);
                }
                let head = Some(Head::Adt(id));
                Some(self.cx.impls.iter().any(|im| im.trait_.as_deref().is_some_and(|n| self.cx.trait_implies(n, tr)) && self.cx.head(im.target) == head))
            }
            ty => self.builtin_impl(&ty, tr),
        }
    }

    fn all_impl(&mut self, args: &[TyId], tr: &str) -> Option<bool> {
        let mut unknown = false;
        for &a in args {
            match self.implements(a, tr) {
                Some(false) => return Some(false),
                None => unknown = true,
                Some(true) => {}
            }
        }
        if unknown { None } else { Some(true) }
    }

    /// Trait implementations the language provides for built-in types.
    fn builtin_impl(&mut self, ty: &Ty, tr: &str) -> Option<bool> {
        const VALUE: &[&str] = &["Eq", "Ord", "Hash", "Show", "Clone", "Default", "Json", "Send"];
        const ARITH: &[&str] = &["Add", "Sub", "Mul", "Div", "Rem"];
        const COLL: &[&str] = &["Eq", "Hash", "Show", "Clone", "Default", "Json", "Send"];
        let has = |list: &[&str]| list.contains(&tr);
        match ty {
            Ty::Int(i) => Some(has(VALUE) || has(ARITH) || (tr == "Neg" && i.signed())),
            Ty::Float(_) => Some((has(VALUE) && tr != "Hash") || has(ARITH) || tr == "Neg"),
            Ty::Bool | Ty::Char | Ty::Str | Ty::Unit => Some(has(VALUE)),
            Ty::Bytes => Some(has(COLL) && tr != "Json"),
            Ty::Tuple(ts) => {
                if has(VALUE) {
                    self.all_impl(ts, tr)
                } else {
                    Some(false)
                }
            }
            Ty::Adt(id, args) => {
                // Prelude enums: Opt, Res, Order.
                let is_opt = *id == self.cx.opt;
                if has(VALUE) && (tr != "Default" || is_opt) { self.all_impl(args, tr) } else { Some(false) }
            }
            Ty::Builtin(Builtin::Vec, args) => {
                // SIMD vectors: lane-wise arithmetic (`*` and `/` of floats), equality of all lanes, shown as a list.
                let float = matches!(self.cx.get(args[0]), Ty::Float(_));
                Some(matches!(tr, "Eq" | "Show" | "Clone" | "Send" | "Add" | "Sub") || float && matches!(tr, "Mul" | "Div"))
            }
            Ty::Builtin(b, args) => match b {
                Builtin::List | Builtin::Array | Builtin::Slice | Builtin::Vec => {
                    let ord = tr == "Ord" && matches!(b, Builtin::List | Builtin::Array);
                    if has(COLL) || ord { self.all_impl(args, tr) } else { Some(false) }
                }
                Builtin::Range => Some(matches!(tr, "Eq" | "Show" | "Clone" | "Send")),
                Builtin::Ref | Builtin::Weak => Some(matches!(tr, "Clone" | "Eq")),
                Builtin::Ptr => Some(matches!(tr, "Clone" | "Eq" | "Hash")),
                Builtin::Shared | Builtin::Atomic => Some(matches!(tr, "Clone" | "Send")),
                Builtin::Arena | Builtin::Pool => Some(false),
            },
            Ty::Fn { .. } => Some(matches!(tr, "Clone" | "Send")),
            _ => Some(false),
        }
    }

    /// All traits implemented by `t`, in a stable order.
    fn traits_of(&mut self, t: TyId) -> Vec<String> {
        let mut names: Vec<String> = self.cx.traits.keys().cloned().collect();
        names.sort();
        names.into_iter().filter(|n| self.implements(t, n) == Some(true)).collect()
    }

    /// Method `name` declared by trait `tr` (or its supertraits), with `Self = self_ty`.
    fn trait_method(&mut self, tr: &str, name: &str, self_ty: TyId) -> Option<MethodHit> {
        let def = self.cx.traits.get(tr)?.clone();
        if let Some(m) = def.method(name) {
            let mut map: HashMap<String, TyId> = def.generics.iter().map(|g| (g.clone(), self.fresh())).collect();
            map.insert("Self".into(), self_ty);
            return Some(MethodHit { sig: m.sig.clone(), map, origin: MethodOrigin::Trait(tr.to_string()) });
        }
        def.supertraits.iter().find_map(|s| self.trait_method(s, name, self_ty))
    }

    fn lookup_method(&mut self, t: TyId, name: &str) -> Option<MethodHit> {
        let t = self.shallow(t);
        match self.cx.get(t).clone() {
            // An unsuffixed literal finds the methods of the default numeric types.
            Ty::Var(v) if self.kinds[v as usize] == VarKind::IntLit => {
                let int = self.cx.common.int;
                self.lookup_method(int, name)
            }
            Ty::Var(v) if self.kinds[v as usize] == VarKind::FloatLit => {
                let float = self.cx.common.float;
                self.lookup_method(float, name)
            }
            Ty::Var(_) | Ty::Error | Ty::Never => None,
            Ty::Param(p) => {
                for b in self.bounds_of(&p) {
                    if let Some(h) = self.trait_method(&b, name, t) {
                        return Some(h);
                    }
                }
                None
            }
            Ty::Dyn(tr) => self.trait_method(&tr, name, t),
            _ => {
                let head = self.cx.head(t)?;
                for i in 0..self.cx.impls.len() {
                    if self.cx.head(self.cx.impls[i].target) != Some(head) {
                        continue;
                    }
                    let Some(sig) = self.cx.impls[i].methods.iter().find(|m| m.name == name).cloned() else { continue };
                    let im = self.cx.impls[i].clone();
                    let mut map: HashMap<String, TyId> = im.generics.iter().map(|g| (g.name.clone(), self.fresh())).collect();
                    let target = self.cx.subst(im.target, &map);
                    if !self.unify(target, t) {
                        continue;
                    }
                    map.insert("Self".into(), t);
                    return Some(MethodHit { sig, map, origin: MethodOrigin::Impl(i) });
                }
                // Default methods of implemented traits, derived and built-in trait methods.
                for tr in self.traits_of(t) {
                    if let Some(h) = self.trait_method(&tr, name, t) {
                        return Some(h);
                    }
                }
                None
            }
        }
    }

    /// Associated function `name` (no `self`) of type `t`, as a function type.
    fn assoc(&mut self, e: &Expr, t: TyId, name: &Ident) -> Option<TyId> {
        let hit = self.lookup_method(t, &name.name)?;
        if hit.sig.self_mode.is_some() {
            let shown = self.show(t);
            self.diags.push(
                Diag::error("E0425", name.span, format!("`{}` is a method of `{shown}`; call it on a value", name.name))
                    .note(format!("`value.{}(...)` instead of `{}.{}(...)`", name.name, type_name(&shown), name.name)),
            );
            return Some(self.cx.common.error);
        }
        Some(self.method_type(e, &hit))
    }

    /// Instantiate a resolved method as a function type (without `self`).
    fn method_type(&mut self, e: &Expr, hit: &MethodHit) -> TyId {
        let mut map = hit.map.clone();
        // Only the method the arguments were written on takes them, not one in its receiver.
        let explicit = match self.method_generics.take() {
            Some((at, tys)) if at == (e.span.lo, e.span.hi) => tys,
            other => {
                self.method_generics = other;
                vec![]
            }
        };
        if explicit.len() > hit.sig.generics.len() {
            self.diags.push(Diag::error("E0300", e.span, format!("`{}` takes {} generic argument(s), found {}", hit.sig.name, hit.sig.generics.len(), explicit.len())));
        }
        for (i, g) in hit.sig.generics.iter().enumerate() {
            let v = explicit.get(i).copied().unwrap_or_else(|| self.fresh());
            map.insert(g.name.clone(), v);
        }
        for g in &hit.sig.generics {
            for b in &g.bounds {
                self.oblige(map[&g.name], b, e.span);
            }
        }
        let params = hit.sig.params.iter().map(|p| self.cx.subst(p.ty, &map)).collect();
        let ret = self.cx.subst(hit.sig.ret, &map);
        self.method_modes.insert((e.span.lo, e.span.hi), hit.sig.params.iter().map(|p| p.mode).collect());
        if let Some(m) = hit.sig.self_mode {
            self.self_modes.insert((e.span.lo, e.span.hi), m);
        }
        self.method_targets.insert((e.span.lo, e.span.hi), MethodTarget { origin: hit.origin.clone(), name: hit.sig.name.clone() });
        let effects = concrete_effects(&hit.sig);
        self.cx.intern(Ty::Fn { params, ret, effects })
    }

    /// Generic arguments of trait `tr` as implemented by `t` (`Iter[Int]` -> [Int]).
    fn trait_args_of(&mut self, t: TyId, tr: &str) -> Option<Vec<TyId>> {
        let t = self.shallow(t);
        if let Ty::Param(p) = self.cx.get(t).clone() {
            if self.bounds_of(&p).iter().any(|b| b == tr) {
                let n = self.cx.traits.get(tr)?.generics.len();
                return Some((0..n).map(|_| self.fresh()).collect());
            }
            return None;
        }
        let head = self.cx.head(t)?;
        for i in 0..self.cx.impls.len() {
            let im = self.cx.impls[i].clone();
            if im.trait_.as_deref() != Some(tr) || self.cx.head(im.target) != Some(head) {
                continue;
            }
            let map: HashMap<String, TyId> = im.generics.iter().map(|g| (g.name.clone(), self.fresh())).collect();
            let target = self.cx.subst(im.target, &map);
            if !self.unify(target, t) {
                continue;
            }
            return Some(im.trait_args.iter().map(|&a| self.cx.subst(a, &map)).collect());
        }
        None
    }

    /// Methods and associated functions available on `t` (for suggestions).
    fn callable_names(&mut self, t: TyId) -> Vec<String> {
        let mut out = vec![];
        if let Some(head) = self.cx.head(t) {
            for im in &self.cx.impls {
                if self.cx.head(im.target) == Some(head) {
                    out.extend(im.methods.iter().map(|m| m.name.clone()));
                }
            }
        }
        let st = self.shallow(t);
        let traits = match self.cx.get(st).clone() {
            Ty::Param(p) => self.bounds_of(&p),
            Ty::Dyn(d) => vec![d],
            _ => self.traits_of(t),
        };
        for tr in traits {
            if let Some(def) = self.cx.traits.get(&tr) {
                out.extend(def.methods.iter().map(|m| m.sig.name.clone()));
            }
        }
        out
    }

    fn unknown_member(&mut self, name: &Ident, what: &str, cands: &[String], param: Option<TyId>) {
        let mut d = Diag::error("E0425", name.span, format!("{what} `{}`", name.name));
        if let Some(s) = suggest(&name.name, cands.iter().map(|s| s.as_str())) {
            d = d.guess(name.span, s.to_string());
        } else if let Some(p) = param {
            let shown = self.show(p);
            d = d.note(format!("methods of a generic parameter come from its bounds, e.g. `[{shown}: Show]`"));
        }
        self.diags.push(d);
    }

    fn check_mut_receiver(&mut self, base: &Expr, method: &str) {
        let mut root = base;
        while let ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } | ExprKind::Index { base, .. } = &root.kind {
            root = base;
        }
        match &root.kind {
            ExprKind::Ident(n) => {
                if let Some(Def::Local(l)) = self.res.uses.get(&root.span.lo)
                    && !self.res.locals[*l as usize].mutable
                {
                    self.diags.push(
                        Diag::error("E0426", base.span, format!("`{method}` changes `{n}`, but `{n}` is immutable"))
                            .note(format!("declare it with `var {n} = ...` (or take it as `mut {n}: T`)")),
                    );
                }
            }
            ExprKind::SelfValue => {
                if !self.fcx.last().is_some_and(|f| f.self_mutable) {
                    self.diags.push(Diag::error("E0426", base.span, format!("`{method}` changes `self`; this method must take `mut self`")));
                }
            }
            _ => {}
        }
    }

    /// `@derive(T)` requires every field to implement `T` (generic parameters are assumed to).
    fn check_derives(&mut self) {
        let mut derived: Vec<(AdtId, Vec<String>)> = self.cx.derives.iter().map(|(k, v)| (*k, v.clone())).collect();
        derived.sort_by_key(|(k, _)| k.0);
        for (id, traits) in derived {
            let def = self.cx.adt(id).clone();
            let Some(item) = def.item else { continue };
            let span = match &self.module.items[item as usize].kind {
                ItemKind::Struct(s) => s.name.span,
                ItemKind::Enum(e) => e.name.span,
                _ => continue,
            };
            let fields: Vec<FieldDef> = match &def.kind {
                AdtKind::Struct(fs) => fs.clone(),
                AdtKind::Enum(vs) => vs.iter().flat_map(|v| v.fields.clone()).collect(),
            };
            for tr in traits {
                let bounds = def.generics.iter().map(|g| (g.clone(), vec![tr.clone()])).collect();
                self.fcx.push(FnCtx::new(self.cx.common.unit, None, false, Env::default(), bounds));
                for f in &fields {
                    if self.implements(f.ty, &tr) == Some(false) {
                        let ft = self.show(f.ty);
                        let fname = if f.name.is_empty() { String::new() } else { format!(" `{}`", f.name) };
                        self.diags.push(Diag::error("E0428", span, format!("cannot derive `{tr}` for `{}`: field{fname} of type `{ft}` does not implement `{tr}`", def.name)));
                    }
                }
                self.fcx.pop();
            }
        }
    }

    fn closure(&mut self, params: &[ClosureParam], ret: Option<&Type>, body: &Expr, expected: Option<TyId>) -> TyId {
        let (exp_params, exp_ret, effects) = match expected.map(|t| self.shallow(t)).map(|t| self.cx.get(t).clone()) {
            Some(Ty::Fn { params: ps, ret, effects }) if ps.len() == params.len() => (ps.into_iter().map(Some).collect(), Some(ret), effects),
            _ => (vec![None; params.len()], None, vec![]),
        };
        let mut ptys = vec![];
        for (p, ep) in params.iter().zip(exp_params) {
            let t = match (&p.ty, ep) {
                (Some(ann), Some(ep)) => {
                    let at = self.lower(ann);
                    self.mismatch(p.name.span, ep, at);
                    at
                }
                (Some(ann), None) => self.lower(ann),
                (None, Some(ep)) => ep,
                (None, None) => self.fresh(),
            };
            self.set_local(&p.name, t);
            ptys.push(t);
        }
        let rt = match ret {
            Some(r) => self.lower(r),
            None => exp_ret.unwrap_or_else(|| self.fresh()),
        };
        let outer = self.fcx.last().map(|f| (f.self_ty, f.env.clone(), f.bounds.clone())).unwrap_or_default();
        self.fcx.push(FnCtx::new(rt, outer.0, false, outer.1, outer.2));
        self.check_expr(body, Some(rt));
        self.pop_fcx();
        self.cx.intern(Ty::Fn { params: ptys, ret: rt, effects })
    }
}

/// Effects of a function signature without its own effect parameters. Those are
/// instantiated by the arguments, whose effects are accounted for where they are written.
fn concrete_effects(sig: &FnSig) -> Effects {
    sig.effects.iter().filter(|e| !sig.effect_params.contains(e)).cloned().collect()
}

/// Does `e` mention the name `n`?
fn mentions(e: &Expr, n: &str) -> bool {
    match &e.kind {
        ExprKind::Ident(x) => x == n,
        ExprKind::Unary { expr, .. } | ExprKind::Field { base: expr, .. } => mentions(expr, n),
        ExprKind::Binary { lhs, rhs, .. } => mentions(lhs, n) || mentions(rhs, n),
        ExprKind::Call { callee, args } => mentions(callee, n) || args.iter().any(|a| mentions(&a.expr, n)),
        _ => false,
    }
}

/// Source-like rendering of a contract expression for messages.
fn expr_text(e: &Expr) -> String {
    match &e.kind {
        ExprKind::Ident(n) => n.clone(),
        ExprKind::Int(v) => v.to_string(),
        ExprKind::Float(v) => format!("{v:?}"),
        ExprKind::Bool(b) => b.to_string(),
        ExprKind::Unary { op, expr } => {
            let o = match op {
                UnOp::Neg => "-",
                UnOp::Not => "not ",
                UnOp::BitNot => "~",
            };
            format!("{o}{}", expr_text(expr))
        }
        ExprKind::Binary { op, lhs, rhs } => {
            let o = match op {
                BinOp::Or => "or",
                BinOp::And => "and",
                BinOp::Eq => "==",
                BinOp::Ne => "!=",
                BinOp::Lt => "<",
                BinOp::Le => "<=",
                BinOp::Gt => ">",
                BinOp::Ge => ">=",
                BinOp::BitOr => "|",
                BinOp::BitXor => "^",
                BinOp::BitAnd => "&",
                BinOp::Shl => "<<",
                BinOp::Shr => ">>",
                BinOp::Add => "+",
                BinOp::Sub => "-",
                BinOp::Mul => "*",
                BinOp::Div => "/",
                BinOp::Rem => "%",
                BinOp::Pow => "**",
            };
            format!("{} {o} {}", expr_text(lhs), expr_text(rhs))
        }
        ExprKind::Field { base, name } => format!("{}.{}", expr_text(base), name.name),
        _ => "...".into(),
    }
}

/// `Box[Int]` -> `Box`.
fn type_name(shown: &str) -> &str {
    shown.split('[').next().unwrap_or(shown)
}

fn op_text(op: BinOp) -> &'static str {
    match op {
        BinOp::Add => "+",
        BinOp::Sub => "-",
        BinOp::Mul => "*",
        BinOp::Div => "/",
        BinOp::Rem => "%",
        BinOp::Pow => "**",
        _ => "?",
    }
}

fn n_of(e: &Expr) -> &str {
    match &e.kind {
        ExprKind::Ident(n) => n,
        ExprKind::Index { base, .. } => n_of(base),
        _ => "",
    }
}

/// Does the loop body contain a `break` that targets this loop?
fn contains_break(b: &Block) -> bool {
    fn expr(e: &Expr) -> bool {
        match &e.kind {
            ExprKind::Break(_) => true,
            // Nested loops and closures own their breaks.
            ExprKind::Loop(_) | ExprKind::While { .. } | ExprKind::For { .. } | ExprKind::Closure { .. } => false,
            ExprKind::If { cond, then, else_ } => expr(cond) || block(then) || else_.as_ref().is_some_and(|e| expr(e)),
            ExprKind::Match { scrutinee, arms } => expr(scrutinee) || arms.iter().any(|a| expr(&a.body)),
            ExprKind::Block(b) | ExprKind::Unsafe(b) => block(b),
            _ => false,
        }
    }
    fn block(b: &Block) -> bool {
        b.stmts.iter().any(|s| match &s.kind {
            StmtKind::Expr(e) | StmtKind::Defer(e) => expr(e),
            StmtKind::Let { init, .. } | StmtKind::Var { init, .. } => expr(init),
            StmtKind::Assign { value, .. } => expr(value),
            StmtKind::Assert { .. } => false,
        })
    }
    block(b)
}

/// Resolve, collect and check the single file `text` with the library it uses, and describe the
/// result for the file itself: `E lo hi type` per expression (sorted by span, unresolved
/// variables shown as `_`) and `X code lo hi` per finding. `None` when it has syntax errors.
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
    let mut found = vec![];
    let mut cx = crate::tyctx::collect(&module, &mut found);
    let tr = check(&module, &res, &mut cx, &mut found);
    let user = text.len() as u32;
    let mut keys: Vec<_> = tr.expr_types.keys().copied().filter(|k| k.1 <= user).collect();
    keys.sort();
    let mut out = String::new();
    for k in keys {
        let shown = cx.show(tr.expr_types[&k]);
        let mut s = String::new();
        let mut chars = shown.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '?' && chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                while chars.peek().is_some_and(|c| c.is_ascii_digit()) {
                    chars.next();
                }
                s.push('_');
            } else {
                s.push(c);
            }
        }
        out.push_str(&format!("E {} {} {s}
", k.0, k.1));
    }
    for d in found.iter().filter(|d| d.span.lo < user) {
        out.push_str(&format!("X {} {} {}
", d.code, d.span.lo, d.span.hi));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceFile;

    fn run(src: &str) -> (Vec<Diag>, TypeckResult, TyCtx) {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        let m = crate::parser::parse(&f, &mut d);
        let r = crate::resolve::resolve(&m, &mut d);
        assert!(d.is_empty(), "{}", crate::diag::render_human(&d, &f));
        let mut cx = crate::tyctx::collect(&m, &mut d);
        let tr = check(&m, &r, &mut cx, &mut d);
        (d, tr, cx)
    }

    fn codes(src: &str) -> Vec<&'static str> {
        run(src).0.iter().map(|d| d.code).collect()
    }

    fn ok(src: &str) {
        let f = SourceFile::new("t.sq", src);
        let (d, _, _) = run(src);
        assert!(d.is_empty(), "{}", crate::diag::render_human(&d, &f));
    }

    #[test]
    fn literals_and_arithmetic() {
        ok("fn f(x: Int) -> Int {\n    x * 2 + 1\n}\nfn g(x: Float) -> Float {\n    x * 2.0\n}\nfn h(x: U8) -> U8 {\n    x + 1\n}\n");
    }

    #[test]
    fn int_literal_where_float_expected_has_fix() {
        let (d, _, _) = run("fn f(x: Float) -> Float {\n    x * 2\n}\n");
        assert_eq!(d[0].code, "E0400");
        assert_eq!(d[0].fixes[0].with, ".0");
    }

    #[test]
    fn mixing_numeric_types_is_error() {
        assert_eq!(codes("fn f(a: Int, b: I32) -> Int {\n    a + b\n}\n"), vec!["E0400"]);
    }

    #[test]
    fn return_type_mismatch() {
        assert_eq!(codes("fn f() -> Int {\n    \"x\"\n}\n"), vec!["E0400"]);
    }

    #[test]
    fn let_inference_and_locals() {
        let (d, tr, cx) = run("fn f() -> Float {\n    let a = 1.5\n    let b = [1, 2, 3]\n    let c = (a, b)\n    c.0\n}\n");
        assert!(d.is_empty(), "{d:?}");
        let shown: Vec<String> = tr.local_types.iter().map(|&t| cx.show(t)).collect();
        assert_eq!(shown, vec!["Float", "List[Int]", "(Float, List[Int])"]);
    }

    #[test]
    fn if_else_branches_unify() {
        assert_eq!(codes("fn f(b: Bool) -> Int {\n    if b { 1 } else { \"no\" }\n}\n"), vec!["E0400"]);
        ok("fn f(b: Bool) -> Int {\n    if b {\n        return 0\n    }\n    1\n}\n");
    }

    #[test]
    fn struct_literals() {
        ok("struct P { x: Int, y: Int }\nfn f() -> P {\n    let x = 1\n    P { x, y: 2 }\n}\n");
        let (d, _, _) = run("struct P { x: Int, y: Int }\nfn f() -> P {\n    P { x: 1, z: 2 }\n}\n");
        let c: Vec<_> = d.iter().map(|d| d.code).collect();
        assert_eq!(c, vec!["E0403", "E0402"]);
        assert!(d[1].fixes[0].with.contains("y: todo()"));
    }

    #[test]
    fn fields_and_generics() {
        ok("struct Box[T] { v: T }\nfn get(b: Box[Int]) -> Int {\n    b.v\n}\nfn id[T](x: T) -> T {\n    x\n}\nfn use_id() -> Str {\n    id(\"a\")\n}\n");
        assert_eq!(codes("fn id[T](x: T) -> T {\n    x\n}\nfn f() -> Int {\n    id(\"a\")\n}\n"), vec!["E0400"]);
    }

    #[test]
    fn enums_and_match() {
        ok("enum Shape { Circle(Float), Rect { w: Float, h: Float }, Empty }\nfn area(s: Shape) -> Float {\n    match s {\n        Circle(r) => r * r\n        Rect { w, h } => w * h\n        Empty => 0.0\n    }\n}\nfn mk() -> Shape {\n    Shape.Circle(1.0)\n}\nfn mk2() -> Shape {\n    Shape.Rect { w: 1.0, h: 2.0 }\n}\n");
        assert_eq!(
            codes("enum Shape { Circle(Float), Empty }\nfn f(s: Shape) -> Int {\n    match s {\n        Circel(_r) => 1\n        _ => 0\n    }\n}\n"),
            vec!["E0409"]
        );
    }

    #[test]
    fn opt_and_res() {
        ok("fn f(o: Opt[Int]) -> Int {\n    match o {\n        some(v) => v\n        none => 0\n    }\n}\nfn g(x: Int) -> Opt[Int] {\n    if x > 0 { some(x) } else { none }\n}\nfn h() -> Res[Int, Str] {\n    err(\"bad\")\n}\n");
        assert_eq!(codes("fn g(x: Int) -> Opt[Int] {\n    x\n}\n"), vec!["E0400"]);
    }

    #[test]
    fn closures_get_types_from_context() {
        ok("fn apply(f: |Int| -> Int, x: Int) -> Int {\n    f(x)\n}\nfn g() -> Int {\n    apply(|v| v + 1, 2)\n}\n");
        assert_eq!(codes("fn apply(f: |Int| -> Int, x: Int) -> Int {\n    f(x)\n}\nfn g() -> Int {\n    apply(|_v| \"s\", 2)\n}\n"), vec!["E0400"]);
    }

    #[test]
    fn loops() {
        ok("fn f(xs: List[Int]) -> Int {\n    var s = 0\n    for x in xs {\n        s += x\n    }\n    for i in 0..10 {\n        s += i\n    }\n    s\n}\nfn g() -> Int {\n    var i = 0\n    loop {\n        i += 1\n        if i > 10 {\n            break i\n        }\n    }\n}\n");
    }

    #[test]
    fn immutable_assignment() {
        let (d, _, _) = run("fn f() {\n    let x = 1\n    x = 2\n}\n");
        assert_eq!(d[0].code, "E0408");
    }

    #[test]
    fn call_arity_and_modes() {
        assert_eq!(codes("fn f(a: Int) -> Int {\n    a\n}\nfn g() -> Int {\n    f(1, 2)\n}\n"), vec!["E0404"]);
        let (d, _, _) = run("fn push(mut xs: List[Int]) {\n}\nfn g() {\n    var v = [1]\n    push(v)\n}\n");
        assert_eq!(d[0].code, "E0405");
        assert_eq!(d[0].fixes[0].with, "mut ");
    }

    #[test]
    fn strings_join_and_other_values_need_interpolation() {
        ok("fn f(a: Str, b: Str) -> Str {\n    a + b\n}\n");
        let (d, _, _) = run("fn f(a: Str, b: Int) -> Str {\n    a + b\n}\n");
        assert_eq!(d[0].code, "E0401");
        assert!(d[0].notes.iter().any(|n| n.contains("interpolation")), "{:?}", d[0].notes);
    }

    #[test]
    fn explicit_generic_call() {
        ok("fn zero[T: Default]() -> Opt[T] {\n    none\n}\nfn f() -> Opt[Int] {\n    zero[Int]()\n}\n");
    }


    #[test]
    fn methods_and_assoc_fns() {
        ok("struct P { x: Int, y: Int }\nimpl P {\n    fn new(x: Int) -> P {\n        P { x, y: 0 }\n    }\n    fn sum(self) -> Int {\n        self.x + self.y\n    }\n}\nfn f() -> Int {\n    let p = P.new(3)\n    p.sum()\n}\n");
        assert_eq!(codes("struct P { x: Int }\nimpl P {\n    fn sum(self) -> Int {\n        self.x\n    }\n}\nfn f(p: P) -> Int {\n    p.summ()\n}\n"), vec!["E0425"]);
    }

    #[test]
    fn trait_impl_conformance() {
        let (d, _, _) = run("struct S { v: Int }\ntrait Area {\n    fn area(self) -> Float\n    fn twice(self) -> Float {\n        self.area() * 2.0\n    }\n}\nimpl Area for S {\n}\n");
        assert_eq!(d[0].code, "E0420");
        assert!(d[0].fixes[0].with.contains("fn area(self) -> Float"), "{}", d[0].fixes[0].with);
        assert_eq!(codes("struct S { v: Int }\ntrait Area {\n    fn area(self) -> Float\n}\nimpl Area for S {\n    fn area(self) -> Int {\n        1\n    }\n}\n"), vec!["E0422"]);
    }

    #[test]
    fn orphan_rule() {
        assert_eq!(codes("impl Show for Int {\n    fn show(self) -> Str {\n        \"\"\n    }\n}\n"), vec!["E0423"]);
    }

    #[test]
    fn generic_bounds() {
        ok("fn max[T: Ord](a: T, b: T) -> T {\n    if a > b { a } else { b }\n}\nfn f() -> Int {\n    max(1, 2)\n}\n");
        assert_eq!(codes("fn gt[T](a: T, b: T) -> Bool {\n    a > b\n}\n"), vec!["E0428"]);
        assert_eq!(codes("struct P { x: Int }\nfn max[T: Ord](a: T, b: T) -> T {\n    a\n}\nfn f(a: P, b: P) -> P {\n    max(a, b)\n}\n"), vec!["E0428"]);
        ok("@derive(Eq, Ord)\nstruct P { x: Int }\nfn max[T: Ord](a: T, b: T) -> T {\n    a\n}\nfn f(a: P, b: P) -> P {\n    max(a, b)\n}\n");
    }

    #[test]
    fn methods_from_bounds() {
        ok("fn render[T: Show](x: T) -> Str {\n    x.show()\n}\nfn f() -> Str {\n    render(5)\n}\n");
        assert_eq!(codes("fn render[T](x: T) -> Str {\n    x.show()\n}\n"), vec!["E0425"]);
        ok("fn zero[T: Default]() -> T {\n    T.default()\n}\n");
    }

    #[test]
    fn mut_receiver() {
        let src = "struct C { n: Int }\nimpl C {\n    fn inc(mut self) {\n        self.n += 1\n    }\n}\n";
        assert_eq!(codes(&format!("{src}fn f() {{\n    let c = C {{ n: 0 }}\n    c.inc()\n}}\n")), vec!["E0426"]);
        ok(&format!("{src}fn f() {{\n    var c = C {{ n: 0 }}\n    c.inc()\n}}\n"));
    }

    #[test]
    fn operator_traits() {
        ok("struct V { x: Float }\nimpl Add for V {\n    fn add(self, other: V) -> V {\n        V { x: self.x + other.x }\n    }\n}\nfn f(a: V, b: V) -> V {\n    a + b\n}\n");
        assert_eq!(codes("struct V { x: Float }\nfn f(a: V, b: V) -> V {\n    a + b\n}\n"), vec!["E0401"]);
    }

    #[test]
    fn user_iterators() {
        ok("struct Count { n: Int }\nimpl Iter[Int] for Count {\n    fn next(mut self) -> Opt[Int] {\n        self.n += 1\n        some(self.n)\n    }\n}\nfn f(c: Count) -> Int {\n    var s = 0\n    for x in c {\n        s += x\n    }\n    s\n}\n");
    }

    #[test]
    fn derive_checks_fields() {
        assert_eq!(codes("@derive(Eq)\nstruct S { f: |Int| -> Int }\n"), vec!["E0428"]);
        assert_eq!(codes("@derive(Send)\nstruct S { f: Int }\n"), vec!["E0427"]);
    }

    #[test]
    fn exhaustiveness() {
        let (d, _, _) = run("enum S { A, B(Int), C { x: Int } }\nfn f(s: S) -> Int {\n    match s {\n        A => 1\n    }\n}\n");
        assert_eq!(d[0].code, "E0430");
        assert!(d[0].msg.contains("`B(_)`") && d[0].msg.contains("`C { .. }`"), "{}", d[0].msg);
        ok("fn f(o: Opt[Bool]) -> Int {\n    match o {\n        some(true) => 1\n        some(false) => 2\n        none => 3\n    }\n}\n");
        let (d, _, _) = run("fn f(o: Opt[Bool]) -> Int {\n    match o {\n        some(true) => 1\n        none => 3\n    }\n}\n");
        assert!(d[0].msg.contains("`some(false)`"), "{}", d[0].msg);
        assert_eq!(codes("fn f(n: Int) -> Int {\n    match n {\n        0 => 1\n        1..=9 => 2\n    }\n}\n"), vec!["E0430"]);
        ok("fn f(n: Int) -> Int {\n    match n {\n        0 => 1\n        x if x > 0 => 2\n        _ => 3\n    }\n}\n");
        ok("fn f(p: (Bool, Bool)) -> Int {\n    match p {\n        (true, _) => 1\n        (false, true) => 2\n        (false, false) => 3\n    }\n}\n");
    }

    #[test]
    fn guards_do_not_count() {
        assert_eq!(codes("fn f(b: Bool) -> Int {\n    match b {\n        true => 1\n        false if b => 2\n    }\n}\n"), vec!["E0430"]);
    }

    #[test]
    fn unreachable_arms() {
        assert_eq!(codes("fn f(n: Int) -> Int {\n    match n {\n        _ => 1\n        0 => 2\n    }\n}\n"), vec!["W0002"]);
        assert_eq!(codes("fn f(n: Int) -> Int {\n    match n {\n        1..=9 => 1\n        5 => 2\n        _ => 3\n    }\n}\n"), vec!["W0002"]);
    }

    #[test]
    fn wildcard_names_few_variants() {
        let (d, _, _) = run("enum S { A, B(Int), C }\nfn f(s: S) -> Int {\n    match s {\n        A => 1\n        _ => 2\n    }\n}\n");
        assert_eq!(d[0].code, "W0003");
        assert_eq!(d[0].fixes[0].with, "B(_) | C");
    }

    #[test]
    fn refutable_let() {
        assert_eq!(codes("fn f(o: Opt[Int]) -> Int {\n    let some(v) = o\n    v\n}\n"), vec!["E0431"]);
        ok("fn f(p: (Int, Int)) -> Int {\n    let (a, b) = p\n    a + b\n}\n");
    }

    #[test]
    fn try_operator_rules() {
        ok("enum AppErr { Io(Str), Bad }\nfn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f() -> Res[Int, AppErr] {\n    let v = read()?\n    ok(v)\n}\n");
        assert_eq!(codes("fn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f() -> Int {\n    read()?\n}\n"), vec!["E0432"]);
        assert_eq!(codes("fn get() -> Opt[Int] {\n    none\n}\nfn f() -> Res[Int, Str] {\n    ok(get()?)\n}\n"), vec!["E0433"]);
        assert_eq!(codes("enum E { A }\nfn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f() -> Res[Int, E] {\n    ok(read()?)\n}\n"), vec!["E0432"]);
        ok("struct E { msg: Str }\nimpl From[Str] for E {\n    fn from(value: Str) -> E {\n        E { msg: value }\n    }\n}\nfn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f() -> Res[Int, E] {\n    ok(read()?)\n}\n");
    }

    #[test]
    fn try_conversion_recorded() {
        let (d, tr, _) = run("enum AppErr { Io(Str) }\nfn read() -> Res[Int, Str] {\n    ok(1)\n}\nfn f() -> Res[Int, AppErr] {\n    ok(read()?)\n}\n");
        assert!(d.is_empty(), "{d:?}");
        assert!(tr.try_convs.values().any(|c| matches!(c, TryConv::Variant(_, 0))));
    }

    #[test]
    fn discarded_res() {
        let (d, _, _) = run("fn save() -> Res[(), Str] {\n    ok(())\n}\nfn f() -> Res[(), Str] {\n    save()\n    ok(())\n}\n");
        assert_eq!(d[0].code, "E0437");
        assert_eq!(d[0].fixes[0].with, "?");
        let (d, _, _) = run("fn save() -> Res[(), Str] {\n    ok(())\n}\nfn f() {\n    save()\n    let _ = 1\n}\n");
        assert_eq!(d[0].fixes[0].with, "let _ = ");
    }

    #[test]
    fn static_contracts() {
        let (d, _, _) = run("fn sqrt(x: Float) -> Float\n    requires x >= 0.0\n{\n    x\n}\nfn f() -> Float {\n    sqrt(-1.0)\n}\n");
        assert_eq!(d[0].code, "E0435");
        assert!(d[0].msg.contains("x >= 0.0") && d[0].notes[0].contains("x = -1.0"), "{:?}", d[0]);
        ok("fn sqrt(x: Float) -> Float\n    requires x >= 0.0\n{\n    x\n}\nfn f(y: Float) -> Float {\n    sqrt(y) + sqrt(4.0)\n}\n");
        assert_eq!(codes("struct R { lo: Int, hi: Int, invariant lo <= hi }\nfn f() -> R {\n    R { lo: 5, hi: 1 }\n}\n"), vec!["E0435"]);
        assert_eq!(codes("const MAX = 10\nfn g(n: Int) -> Int\n    requires n < MAX\n{\n    n\n}\nfn f() -> Int {\n    g(12)\n}\n"), vec!["E0435"]);
        assert_eq!(codes("fn f() -> Int\n    requires 1 > 2\n{\n    1\n}\n"), vec!["E0435"]);
        assert_eq!(codes("fn f() -> Int\n    requires 2 > 1\n{\n    1\n}\n"), vec!["W0005"]);
        assert_eq!(codes("fn f(x: Int)\n    ensures |r| x > 0\n{\n}\n"), vec!["E0434"]);
    }

    #[test]
    fn const_inference() {
        let (d, _, cx) = run("const N = 10\nconst PI = 3.14\nfn f() -> Int {\n    N\n}\n");
        assert!(d.is_empty(), "{d:?}");
        assert_eq!(cx.show(cx.consts["PI"].unwrap()), "Float");
    }
}
