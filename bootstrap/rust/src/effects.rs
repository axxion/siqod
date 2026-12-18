//! Effect checking.
//!
//! A function may only perform the effects its signature declares. Public
//! functions must declare them; private functions without a declaration have
//! their effects inferred (to a fixpoint across mutually recursive calls) and
//! exposed to their callers. Effect parameters (`fn map[T, e](f: |T| -> () !e) !e`)
//! make higher-order functions polymorphic: calling `f` performs `e`, and the
//! effects of a closure argument are charged to the function that writes it.
//!
//! Also enforced here:
//! - contracts and constant initializers are pure,
//! - `asm` and foreign calls appear inside `unsafe { }`,
//! - `with name = handler { }` discharges that effect inside its body,
//! - declared effects that are never performed are reported.

use std::collections::{BTreeSet, HashMap};

use crate::ast::*;
use crate::diag::Diag;
use crate::resolve::{Def, Resolution};
use crate::source::Span;
use crate::tyctx::{FnSig, TyCtx};
use crate::typeck::TypeckResult;
use crate::types::Ty;

/// Effects covered by the `!io` shorthand.
pub const IO: &[&str] = &["fs", "net", "env", "proc", "time", "rand"];

/// Expand `io` and drop `alloc` (only enforced on `freestanding` targets).
fn expand(es: &[String]) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for e in es {
        match e.as_str() {
            "io" => out.extend(IO.iter().map(|s| s.to_string())),
            "alloc" => {}
            _ => {
                out.insert(e.clone());
            }
        }
    }
    out
}

/// Effects performed by one function body.
#[derive(Default)]
struct Body {
    /// Effect and the first place it happens.
    sites: Vec<(String, Span)>,
    /// Calls to private functions whose effects are inferred.
    calls: Vec<(String, Span)>,
}

struct Walker<'a> {
    module: &'a Module,
    res: &'a Resolution,
    cx: &'a TyCtx,
    tr: &'a TypeckResult,
    diags: &'a mut Vec<Diag>,
    /// Private functions without declared effects.
    inferred: &'a HashMap<String, ()>,
    body: Body,
    unsafe_depth: u32,
    /// Effects discharged by enclosing `with` handlers.
    handled: Vec<String>,
}

impl<'a> Walker<'a> {
    fn perform(&mut self, effect: &str, span: Span) {
        for e in expand(&[effect.to_string()]) {
            if !self.handled.contains(&e) {
                self.body.sites.push((e, span));
            }
        }
    }

    fn def(&self, e: &Expr) -> Option<Def> {
        self.res.uses.get(&e.span.lo).copied()
    }

    /// The effects of a function item (declared, or charged later if inferred).
    fn fn_item(&mut self, name: &str, span: Span) {
        if self.inferred.contains_key(name) {
            self.body.calls.push((name.to_string(), span));
        } else if let Some(sig) = self.cx.fns.get(name) {
            let es: Vec<String> = sig.effects.iter().filter(|e| !sig.effect_params.contains(e)).cloned().collect();
            for e in es {
                self.perform(&e, span);
            }
        }
    }

    fn is_extern(&self, e: &Expr) -> bool {
        matches!(self.def(e), Some(Def::Item(i)) if matches!(self.module.items[i as usize].kind, ItemKind::Extern(_)))
    }

    fn require_unsafe_block(&mut self, span: Span, what: &str) {
        if self.unsafe_depth == 0 {
            self.diags.push(
                Diag::error("E0441", span, format!("{what} must be inside an `unsafe {{ }}` block"))
                    .fix(Span::new(span.lo, span.lo), "unsafe { ")
                    .fix(Span::new(span.hi, span.hi), " }"),
            );
        }
    }

    /// Until every library module ships with signatures: a call through an
    /// imported `std` module that has none, named after an effect, performs that effect.
    fn module_effect(&mut self, callee: &Expr, span: Span) {
        let mut root = callee;
        while let ExprKind::Field { base, .. } | ExprKind::Index { base, .. } = &root.kind {
            root = base;
        }
        if let Some(Def::Import(i)) = self.def(root)
            && let ItemKind::Use(u) = &self.module.items[i as usize].kind
        {
            // Shipped library modules declare their effects in their signatures.
            if u.path.first().is_none_or(|p| p.name != "std") || u.path.len() == 2 && crate::stdlib::source(&u.path[1].name).is_some() {
                return;
            }
            for seg in &u.path {
                match seg.name.as_str() {
                    "fs" | "net" | "env" | "proc" | "time" | "rand" | "io" => self.perform(&seg.name, span),
                    "task" => self.perform("async", span),
                    _ => {}
                }
            }
        }
    }

    fn block(&mut self, b: &Block) {
        for s in &b.stmts {
            match &s.kind {
                StmtKind::Let { init, .. } | StmtKind::Var { init, .. } => self.expr(init),
                StmtKind::Assign { place, value, .. } => {
                    self.expr(place);
                    self.expr(value);
                }
                StmtKind::Defer(e) | StmtKind::Expr(e) => self.expr(e),
                StmtKind::Assert { cond, msg } => {
                    self.expr(cond);
                    if let Some(m) = msg {
                        self.expr(m);
                    }
                    self.perform("panic", s.span);
                }
            }
        }
    }

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Call { callee, args } => {
                self.call(e, callee, args);
                // The callee itself is not a value reference; only walk its sub-expressions.
                match &callee.kind {
                    ExprKind::Ident(_) => {}
                    ExprKind::Index { base, args } if matches!(base.kind, ExprKind::Ident(_)) => args.iter().for_each(|a| self.expr(a)),
                    _ => self.expr(callee),
                }
                args.iter().for_each(|a| self.expr(&a.expr));
            }
            ExprKind::Ident(n) => {
                // A function used as a value: charge its effects where it is taken.
                if let Some(Def::Item(i)) = self.def(e)
                    && matches!(self.module.items[i as usize].kind, ItemKind::Fn(_))
                {
                    self.fn_item(n, e.span);
                }
            }
            ExprKind::Unsafe(b) => {
                self.perform("unsafe", e.span);
                self.unsafe_depth += 1;
                self.block(b);
                self.unsafe_depth -= 1;
            }
            ExprKind::With { name, value, body } => {
                self.expr(value);
                let handled: Vec<String> = expand(&[name.name.clone()]).into_iter().collect();
                let before = self.handled.len();
                self.handled.extend(handled);
                self.block(body);
                self.handled.truncate(before);
            }
            ExprKind::Str(parts) => parts.iter().for_each(|p| {
                if let StrPart::Expr(x) = p {
                    self.expr(x);
                }
            }),
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|x| self.expr(x)),
            ExprKind::StructLit { fields, .. } => fields.iter().filter_map(|f| f.value.as_ref()).for_each(|v| self.expr(v)),
            // A loop over fields or variants runs in the program.
            ExprKind::Comptime(inner) if crate::ast::reflect_loop(inner).is_some() => self.expr(inner),
            ExprKind::Comptime(inner) => {
                // Compile-time code must be pure, so builds stay reproducible.
                let before = self.body.sites.len();
                self.expr(inner);
                if let Some((effect, span)) = self.body.sites.split_off(before).into_iter().find(|(e, _)| e != "panic") {
                    self.diags.push(Diag::error("E0443", span, format!("`comptime` code must be pure, but it performs `!{effect}`")).note("move the effect out of the `comptime` expression"));
                }
            }
            ExprKind::Unary { expr, .. } | ExprKind::Try(expr) => self.expr(expr),
            ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } => self.expr(base),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Range { lo, hi, .. } => {
                lo.iter().chain(hi.iter()).for_each(|x| self.expr(x));
            }
            ExprKind::Index { base, args } => {
                self.expr(base);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(x) = else_ {
                    self.expr(x);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for a in arms {
                    if let Some(g) = &a.guard {
                        self.expr(g);
                    }
                    self.expr(&a.body);
                }
            }
            ExprKind::For { iter, body, .. } => {
                self.expr(iter);
                self.block(body);
            }
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.block(body);
            }
            ExprKind::Loop(b) | ExprKind::Block(b) => self.block(b),
            ExprKind::Closure { body, .. } => self.expr(body),
            ExprKind::Return(v) | ExprKind::Break(v) => {
                if let Some(v) = v {
                    self.expr(v);
                }
            }
            _ => {}
        }
    }

    fn call(&mut self, e: &Expr, callee: &Expr, args: &[Arg]) {
        let cx = self.cx;
        let named = match &callee.kind {
            ExprKind::Ident(n) => Some((n.as_str(), callee)),
            ExprKind::Index { base, .. } => match &base.kind {
                ExprKind::Ident(n) => Some((n.as_str(), base.as_ref())),
                _ => None,
            },
            _ => None,
        };
        if let Some((name, id)) = named {
            match self.def(id) {
                Some(Def::Item(_)) if self.is_extern(id) => {
                    self.require_unsafe_block(e.span, &format!("the foreign call `{name}`"));
                    self.perform("ffi", e.span);
                    self.perform("unsafe", e.span);
                    return;
                }
                Some(Def::Item(_)) => {
                    self.fn_item(name, e.span);
                    if let Some(sig) = cx.fns.get(name) {
                        self.pass_on(sig, args);
                    }
                    return;
                }
                Some(Def::Builtin) => {
                    match name {
                        "panic" | "todo" | "unreachable" => self.perform("panic", e.span),
                        "asm" => {
                            self.require_unsafe_block(e.span, "`asm`");
                            self.perform("unsafe", e.span);
                            self.check_asm(args);
                        }
                        _ => {}
                    }
                    return;
                }
                _ => {}
            }
        }
        // Function of an imported standard-library module.
        if let ExprKind::Field { base, name } = &callee.kind
            && let ExprKind::Ident(_) = &base.kind
            && matches!(self.def(base), Some(Def::Import(_)))
            && let Some(Def::Item(i)) = self.res.uses.get(&name.span.lo).copied()
            && let ItemKind::Fn(f) = &self.module.items[i as usize].kind
        {
            let n = f.name.name.clone();
            self.fn_item(&n, e.span);
            if let Some(sig) = cx.fns.get(&n) {
                self.pass_on(sig, args);
            }
            return;
        }
        // Methods and function values: the effects of the callee's type.
        if let Some(&t) = self.tr.expr_types.get(&(callee.span.lo, callee.span.hi))
            && let Ty::Fn { effects, .. } = self.cx.get(t)
        {
            for eff in effects.clone() {
                self.perform(&eff, e.span);
            }
        }
        if let Some(t) = self.tr.method_targets.get(&(callee.span.lo, callee.span.hi)) {
            let sig = match &t.origin {
                crate::typeck::MethodOrigin::Impl(i) => cx.impls[*i].methods.iter().find(|m| m.name == t.name),
                crate::typeck::MethodOrigin::Trait(tr) => cx.traits.get(tr).and_then(|d| d.method(&t.name)).map(|m| &m.sig),
            };
            if let Some(sig) = sig {
                self.pass_on(sig, args);
            }
        }
        self.module_effect(callee, e.span);
    }

    /// The text of `asm`: a string literal of instructions it knows, over 64-bit scalar operands.
    fn check_asm(&mut self, args: &[Arg]) {
        let Some(a) = args.first() else { return };
        let ExprKind::Str(parts) = &a.expr.kind else {
            self.diags.push(Diag::error("E0457", a.expr.span, "`asm` takes a string literal"));
            return;
        };
        let (mut text, mut n) = (String::new(), 0);
        for p in parts {
            match p {
                StrPart::Lit(s) => text.push_str(s),
                StrPart::Expr(x) => {
                    text.push_str(&format!("{{{n}}}"));
                    n += 1;
                    let scalar = self.tr.expr_types.get(&(x.span.lo, x.span.hi)).is_some_and(|t| matches!(self.cx.get(*t), Ty::Int(_) | Ty::Bool | Ty::Char | Ty::Builtin(crate::types::Builtin::Ptr, _)));
                    if !scalar {
                        self.diags.push(Diag::error("E0457", x.span, "an operand of `asm` is an integer, `Bool`, `Char` or `Ptr`"));
                    }
                }
            }
        }
        if let Err(msg) = crate::asm::parse(&text, n) {
            self.diags.push(Diag::error("E0457", a.expr.span, msg));
        }
    }

    /// A function value passed on to a callee that calls it (a parameter whose function type
    /// names an effect parameter the callee performs): the call performs the effects of the
    /// value's type there. Closures written at the call are charged where they are written.
    fn pass_on(&mut self, sig: &FnSig, args: &[Arg]) {
        let cx = self.cx;
        for (p, a) in sig.params.iter().zip(args) {
            let Ty::Fn { effects, .. } = cx.get(p.ty) else { continue };
            if !effects.iter().any(|x| sig.effect_params.contains(x) && sig.effects.contains(x)) || matches!(a.expr.kind, ExprKind::Closure { .. }) {
                continue;
            }
            if let Some(&t) = self.tr.expr_types.get(&(a.expr.span.lo, a.expr.span.hi))
                && let Ty::Fn { effects, .. } = cx.get(t)
            {
                for eff in effects {
                    self.perform(eff, a.expr.span);
                }
            }
        }
    }
}

pub fn check(module: &Module, res: &Resolution, cx: &TyCtx, tr: &TypeckResult, diags: &mut Vec<Diag>) {
    // Private top-level functions without declared effects are inferred.
    let mut inferred: HashMap<String, ()> = HashMap::new();
    for item in &module.items {
        if let ItemKind::Fn(f) = &item.kind
            && item.vis == Vis::Private
            && f.effects.is_empty()
        {
            inferred.insert(f.name.name.clone(), ());
        }
    }

    let walk = |diags: &mut Vec<Diag>, f: &dyn Fn(&mut Walker)| -> Body {
        let mut w = Walker { module, res, cx, tr, diags, inferred: &inferred, body: Body::default(), unsafe_depth: 0, handled: vec![] };
        f(&mut w);
        w.body
    };

    // Collect every function body, including methods.
    struct FnInfo<'m> {
        decl: &'m FnDecl,
        public: bool,
        is_member: bool,
        body: Body,
    }
    let mut fns: Vec<FnInfo> = vec![];
    for item in &module.items {
        let members: Vec<(&FnDecl, bool, bool)> = match &item.kind {
            ItemKind::Fn(f) => vec![(f, item.vis != Vis::Private, false)],
            ItemKind::Impl(i) => i.items.iter().filter_map(|it| if let ItemKind::Fn(f) = &it.kind { Some((f, true, true)) } else { None }).collect(),
            ItemKind::Trait(t) => t.items.iter().filter_map(|it| if let ItemKind::Fn(f) = &it.kind { Some((f, true, true)) } else { None }).collect(),
            _ => vec![],
        };
        for (decl, public, is_member) in members {
            let Some(b) = &decl.body else { continue };
            // Contracts must be pure.
            for c in decl.requires.iter().chain(decl.ensures.iter().map(|e| &e.cond)) {
                let cb = walk(diags, &|w| w.expr(c));
                if let Some((eff, span)) = cb.sites.first().cloned().or_else(|| cb.calls.first().map(|(n, s)| (format!("the effects of `{n}`"), *s))) {
                    diags.push(Diag::error("E0442", span, format!("contracts must be pure, but this performs {}", show_eff(&eff))));
                }
            }
            let body = walk(diags, &|w| w.block(b));
            fns.push(FnInfo { decl, public, is_member, body });
        }
    }

    // Fixpoint over inferred private functions.
    let mut effects: HashMap<String, BTreeSet<String>> = HashMap::new();
    loop {
        let mut changed = false;
        for f in fns.iter().filter(|f| !f.is_member && inferred.contains_key(&f.decl.name.name)) {
            let mut set: BTreeSet<String> = f.body.sites.iter().map(|(e, _)| e.clone()).collect();
            for (callee, _) in &f.body.calls {
                if let Some(s) = effects.get(callee) {
                    set.extend(s.iter().cloned());
                }
            }
            let entry = effects.entry(f.decl.name.name.clone()).or_default();
            // Two functions with one name (an error reported elsewhere) must not undo each other forever.
            set.extend(entry.iter().cloned());
            if *entry != set {
                *entry = set;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }

    // Declared functions: performed ⊆ declared.
    for f in &fns {
        if !f.is_member && inferred.contains_key(&f.decl.name.name) {
            continue;
        }
        let declared = expand(&f.decl.effects.iter().map(|e| e.name.clone()).collect::<Vec<_>>());
        let mut performed: Vec<(String, Span)> = f.body.sites.clone();
        for (callee, span) in &f.body.calls {
            for e in effects.get(callee).into_iter().flatten() {
                performed.push((e.clone(), *span));
            }
        }
        let mut missing: Vec<(String, Span)> = vec![];
        for (e, span) in &performed {
            if !declared.contains(e) && !missing.iter().any(|(m, _)| m == e) {
                missing.push((e.clone(), *span));
            }
        }
        // A whole `!io` group missing at one place is one problem, not six.
        let mut spans: Vec<crate::source::Span> = missing.iter().map(|(_, s)| *s).collect();
        spans.dedup();
        for sp in spans {
            if IO.iter().all(|e| missing.iter().any(|(m, s)| m == e && *s == sp)) {
                missing.retain(|(m, s)| !(*s == sp && IO.contains(&m.as_str())));
                missing.push(("io".to_string(), sp));
            }
        }
        for (e, span) in &missing {
            let what = if f.public { "declare" } else { "declare (or remove the effect list to have it inferred)" };
            diags.push(
                Diag::error("E0440", *span, format!("`{}` performs `!{e}` here, but its signature does not {what} it", f.decl.name.name))
                    .fix(Span::new(f.decl.sig_end, f.decl.sig_end), format!(" !{e}")),
            );
        }
        if f.is_member {
            continue; // trait signatures may declare more than one implementation uses
        }
        for d in &f.decl.effects {
            let covered: Vec<String> = expand(std::slice::from_ref(&d.name)).into_iter().collect();
            let used = d.name == "alloc" || performed.iter().any(|(e, _)| covered.contains(e));
            if !used {
                diags.push(
                    Diag::warning("W0006", d.span, format!("`{}` declares `!{}` but never performs it", f.decl.name.name, d.name))
                        .fix(Span::new(d.span.lo.saturating_sub(1), d.span.hi), "")
                        .note("precise effect lists let callers and the optimizer rely on them"),
                );
            }
        }
    }

    // Constants are evaluated at compile time and must be pure.
    for item in &module.items {
        if let ItemKind::Const(c) = &item.kind {
            let b = walk(diags, &|w| w.expr(&c.value));
            let first = b.sites.first().cloned().or_else(|| {
                b.calls.iter().find_map(|(n, s)| effects.get(n).and_then(|es| es.iter().next()).map(|e| (e.clone(), *s)))
            });
            if let Some((eff, span)) = first {
                diags.push(Diag::error("E0442", span, format!("constant `{}` must be pure, but this performs {}", c.name.name, show_eff(&eff))));
            }
        }
    }
    // Tests may perform any effect, but the `unsafe` block rules still apply.
    for item in &module.items {
        if let ItemKind::Test(t) = &item.kind {
            walk(diags, &|w| w.block(&t.body));
        }
    }
}

fn show_eff(e: &str) -> String {
    if e.starts_with("the effects") { e.to_string() } else { format!("`!{e}`") }
}

/// Run the whole front end on the single file `text` and describe the findings of effect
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

    /// `a` really uses the network and may panic.
    const A: &str = "use std.net.raw as net\npub fn a() !net !panic {\n    net.connect()\n    todo()\n}\n";

    #[test]
    fn declared_effects() {
        assert_eq!(codes("pub fn a() !panic {\n    todo()\n}\npub fn b() {\n    a()\n}\n"), vec!["E0440"]);
        assert!(codes(&format!("{A}pub fn b() !io !panic {{\n    a()\n}}\n")).is_empty());
        assert_eq!(codes(&format!("{A}pub fn b() {{\n    a()\n}}\n")), vec!["E0440", "E0440"]);
    }

    #[test]
    fn private_effects_are_inferred_transitively() {
        assert!(codes(&format!("{A}fn b() {{\n    a()\n}}\nfn c() {{\n    b()\n}}\npub fn d() !net !panic {{\n    c()\n}}\n")).is_empty());
        assert_eq!(codes(&format!("{A}fn b() {{\n    a()\n}}\nfn c() {{\n    b()\n}}\npub fn d() !panic {{\n    c()\n}}\n")), vec!["E0440"]);
        // Mutual recursion converges.
        assert_eq!(codes(&format!("{A}fn b(n: Int) {{\n    if n > 0 {{\n        c(n - 1)\n    }}\n}}\nfn c(n: Int) {{\n    a()\n    b(n)\n}}\npub fn d() {{\n    b(3)\n}}\n")), vec!["E0440", "E0440"]);
    }

    #[test]
    fn effect_polymorphism() {
        assert!(codes("fn apply[e](f: || -> () !e) !e {\n    f()\n}\npub fn g() !panic {\n    apply(|| todo())\n}\n").is_empty());
        assert_eq!(codes("pub fn call(f: || -> () !net) {\n    f()\n}\n"), vec!["E0440"]);
        // A function value passed on to a callee that calls it performs its effects.
        let apply = "fn apply[e](f: || -> () !e) !e {\n    f()\n}\n";
        assert_eq!(codes(&format!("{apply}pub fn g[e](f: || -> () !e) {{\n    apply(f)\n}}\n")), vec!["E0440"]);
        assert!(codes(&format!("{apply}pub fn g[e](f: || -> () !e) !e {{\n    apply(f)\n}}\n")).is_empty());
        assert_eq!(codes(&format!("{apply}pub fn g(f: || -> () !net) {{\n    apply(f)\n}}\n")), vec!["E0440"]);
        let each = "struct B {\n    v: Int\n}\nimpl B {\n    fn each[e](self, f: |Int| -> () !e) !e {\n        f(self.v)\n    }\n}\n";
        assert_eq!(codes(&format!("{each}pub fn g[e](b: B, f: |Int| -> () !e) {{\n    b.each(f)\n}}\n")), vec!["E0440"]);
        assert!(codes(&format!("{each}pub fn g[e](b: B, f: |Int| -> () !e) !e {{\n    b.each(f)\n}}\n")).is_empty());
        // A callee that only keeps the value does not perform its effects.
        assert!(codes("pub fn keep[T](x: T) -> List[T] {\n    [x]\n}\npub fn g(f: || -> () !net) -> List[|| -> () !net] {\n    keep(f)\n}\n").is_empty());
    }

    #[test]
    fn unsafe_rules() {
        assert_eq!(codes("pub fn f() {\n    asm(\"nop\")\n}\n"), vec!["E0441", "E0440"]);
        assert!(codes("pub fn f() !unsafe {\n    unsafe {\n        asm(\"nop\")\n    }\n}\n").is_empty());
        assert_eq!(codes("extern \"c\" {\n    fn puts(s: Ptr[U8]) -> I32\n}\npub fn f(p: Ptr[U8]) -> I32 !unsafe !ffi {\n    puts(p)\n}\n"), vec!["E0441"]);
    }

    #[test]
    fn purity_of_contracts_and_consts() {
        assert_eq!(codes("pub fn bad() -> Bool !panic {\n    todo()\n}\npub fn f(x: Int) -> Int\n    requires bad()\n{\n    x\n}\n"), vec!["E0442"]);
        assert_eq!(codes("fn bad() -> Int {\n    todo()\n}\nconst C = bad()\n"), vec!["E0442"]);
    }

    #[test]
    fn handlers_and_unused() {
        assert!(codes(&format!("{A}pub fn f() !panic {{\n    with net = 1 {{\n        a()\n    }}\n}}\n")).is_empty());
        assert_eq!(codes("pub fn f() !net {\n}\n"), vec!["W0006"]);
    }
}
