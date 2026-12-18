//! Package modules: giving the items of a module their qualified names.
//!
//! A module `pkg.net.http` is merged into the program like a library module:
//! its top-level items are renamed `pkg.net.http.get`, and other modules reach
//! them as `h.get` through an import. Inside the module, items are written
//! plainly; this pass rewrites those references to the qualified names, so the
//! rest of the compiler sees one flat namespace and needs no scopes.
//!
//! Because a name never means a local in one place and an item in another (a
//! local may not shadow a module-level item), a plain name that matches an item
//! is always that item. The pass reports a binding that breaks this.

use std::collections::HashSet;

use crate::ast::*;
use crate::diag::Diag;
use crate::source::SourceFile;

/// The top-level names a module defines, which get qualified.
fn defined(items: &[Item]) -> HashSet<String> {
    let mut names = HashSet::new();
    for item in items {
        match &item.kind {
            ItemKind::Fn(f) => names.insert(f.name.name.clone()),
            ItemKind::Struct(s) => names.insert(s.name.name.clone()),
            ItemKind::Enum(e) => names.insert(e.name.name.clone()),
            ItemKind::Trait(t) => names.insert(t.name.name.clone()),
            ItemKind::Const(c) => names.insert(c.name.name.clone()),
            ItemKind::TypeAlias(t) => names.insert(t.name.name.clone()),
            _ => false,
        };
    }
    names
}

/// Point `use pkg.x.y` and `use dep.x.y` at the modules `<package>.x.y`, and
/// report imports of modules that do not exist or that import each other in a cycle.
pub fn wire_imports(module: &mut Module, file: &SourceFile, diags: &mut Vec<Diag>) {
    let root = file.package.clone().unwrap_or_default();
    let known: HashSet<String> = module.items.iter().filter_map(|i| i.origin.clone()).collect();
    // (importer module, imported module, where) for each import of a package module.
    let mut edges: Vec<(String, String, crate::source::Span)> = vec![];
    for item in &mut module.items {
        if item.from_std() {
            continue;
        }
        // A module id starts with its package's name; the root's own items have no id.
        let from = item.origin.as_deref().map_or(root.as_str(), |o| o.split('.').next().unwrap_or(o)).to_string();
        let ItemKind::Use(u) = &mut item.kind else { continue };
        let deps: &[String] = file.graph.iter().find(|p| p.name == from).map_or(&[], |p| &p.deps);
        let names: Vec<String> = u.path.iter().map(|p| p.name.clone()).collect();
        let Some((package, path)) = crate::program::target(&from, deps, &names) else { continue };
        let first = u.path[0].clone();
        if u.path.len() == 1 && u.alias.is_none() {
            u.alias = Some(first.clone());
        }
        let mut new_path = vec![Ident { name: package.clone(), span: first.span }];
        new_path.extend(path.iter().enumerate().map(|(i, n)| Ident { name: n.clone(), span: u.path.get(i + 1).map_or(first.span, |p| p.span) }));
        u.path = new_path;
        let id = u.path.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(".");
        if !known.contains(&id) {
            let at = crate::program::module_file(std::path::Path::new(""), &path);
            diags.push(Diag::error("E0212", item.span, format!("the package has no module `{id}`")).note(format!("it would be the file `{}`", at.to_string_lossy().replace("\\", "/"))));
        } else if let Some(from) = &item.origin {
            edges.push((from.clone(), id, item.span));
        }
    }
    // A depth-first walk; an edge back to a module on the current path closes a cycle.
    fn visit(at: &str, edges: &[(String, String, crate::source::Span)], path: &mut Vec<String>, done: &mut HashSet<String>, diags: &mut Vec<Diag>) {
        if done.contains(at) {
            return;
        }
        path.push(at.to_string());
        for (from, to, span) in edges.iter().filter(|e| e.0 == at) {
            if let Some(i) = path.iter().position(|p| p == to) {
                let cycle: Vec<&str> = path[i..].iter().map(String::as_str).chain(std::iter::once(to.as_str())).collect();
                diags.push(Diag::error("E0213", *span, format!("modules import each other: {}", cycle.join(" -> "))).note(format!("`{from}` imports `{to}`")));
            } else {
                visit(to, edges, path, done, diags);
            }
        }
        path.pop();
        done.insert(at.to_string());
    }
    let mut done = HashSet::new();
    let starts: Vec<String> = edges.iter().map(|e| e.0.clone()).collect();
    for s in starts {
        visit(&s, &edges, &mut vec![], &mut done, diags);
    }
}

/// Qualify the items of module `id` (parsed from one file) in place.
pub fn qualify(items: &mut [Item], id: &str, diags: &mut Vec<Diag>) {
    let mut names = defined(items);
    // A module cannot take a built-in name: qualified, it would hide `some` or `none` in its own patterns.
    for item in items.iter() {
        let name = match &item.kind {
            ItemKind::Fn(f) => &f.name,
            ItemKind::Struct(s) => &s.name,
            ItemKind::Enum(e) => &e.name,
            ItemKind::Trait(t) => &t.name,
            ItemKind::Const(c) => &c.name,
            ItemKind::TypeAlias(t) => &t.name,
            _ => continue,
        };
        if crate::resolve::BUILTIN_VALUES.contains(&name.name.as_str()) || crate::resolve::BUILTIN_TYPES.contains(&name.name.as_str()) {
            diags.push(Diag::error("E0201", name.span, format!("`{}` is a built-in name and cannot be redefined", name.name)));
        }
    }
    // An import alias belongs to the file that writes it: it is qualified like an item, so
    // another module may use the same name for a local or for another module.
    for item in items.iter_mut() {
        if let ItemKind::Use(u) = &mut item.kind
            && let Some(last) = u.path.last()
        {
            let (alias, span) = match &u.alias {
                Some(a) => (a.name.clone(), a.span),
                None => (last.name.clone(), last.span),
            };
            names.insert(alias.clone());
            u.alias = Some(Ident { name: format!("{id}.{alias}"), span });
        }
    }
    let mut q = Qualifier { id, names, generics: vec![], diags };
    for item in items.iter_mut() {
        item.origin = Some(id.to_string());
        q.item(item, true);
    }
}

struct Qualifier<'a> {
    id: &'a str,
    names: HashSet<String>,
    /// Generic parameters in scope: they may share a name with an item.
    generics: Vec<String>,
    diags: &'a mut Vec<Diag>,
}

impl Qualifier<'_> {
    fn qualified(&self, name: &str) -> Option<String> {
        (self.names.contains(name) && !self.generics.iter().any(|g| g == name)).then(|| format!("{}.{name}", self.id))
    }

    fn rename(&self, id: &mut Ident) {
        id.name = format!("{}.{}", self.id, id.name);
    }

    /// A name introduced by a binding must not be that of an item.
    fn binding(&mut self, id: &Ident) {
        if self.names.contains(&id.name) {
            self.diags.push(
                Diag::error("E0205", id.span, format!("local `{}` shadows a module-level item", id.name))
                    .note("give the local a distinct name so each name has exactly one meaning"),
            );
        }
    }

    fn with_generics<T>(&mut self, gs: &[GenericParam], f: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.generics.len();
        self.generics.extend(gs.iter().map(|g| g.name.name.clone()));
        let out = f(self);
        self.generics.truncate(before);
        out
    }

    fn generics_bounds(&mut self, gs: &mut [GenericParam]) {
        for g in gs {
            for b in &mut g.bounds {
                self.ty(b);
            }
        }
    }

    /// `rename_self`: whether the item's own name is qualified (top-level items).
    fn item(&mut self, item: &mut Item, rename_self: bool) {
        match &mut item.kind {
            ItemKind::Use(_) => {}
            ItemKind::Fn(f) => {
                if rename_self {
                    self.rename(&mut f.name);
                }
                self.fn_decl(f);
            }
            ItemKind::Struct(s) => {
                if rename_self {
                    self.rename(&mut s.name);
                }
                let gs = std::mem::take(&mut s.generics);
                self.with_generics(&gs, |q| {
                    for f in &mut s.fields {
                        q.ty(&mut f.ty);
                    }
                    for e in &mut s.invariants {
                        q.expr(e);
                    }
                });
                s.generics = gs;
                self.generics_bounds(&mut s.generics);
            }
            ItemKind::Enum(e) => {
                if rename_self {
                    self.rename(&mut e.name);
                }
                let gs = std::mem::take(&mut e.generics);
                self.with_generics(&gs, |q| {
                    for v in &mut e.variants {
                        match &mut v.kind {
                            VariantKind::Unit => {}
                            VariantKind::Tuple(ts) => ts.iter_mut().for_each(|t| q.ty(t)),
                            VariantKind::Struct(fs) => fs.iter_mut().for_each(|f| q.ty(&mut f.ty)),
                        }
                    }
                });
                e.generics = gs;
                self.generics_bounds(&mut e.generics);
            }
            ItemKind::Trait(t) => {
                if rename_self {
                    self.rename(&mut t.name);
                }
                let gs = std::mem::take(&mut t.generics);
                self.with_generics(&gs, |q| {
                    t.supertraits.iter_mut().for_each(|s| q.ty(s));
                    for it in &mut t.items {
                        q.item(it, false);
                    }
                });
                t.generics = gs;
                self.generics_bounds(&mut t.generics);
            }
            ItemKind::Impl(im) => {
                let gs = std::mem::take(&mut im.generics);
                self.with_generics(&gs, |q| {
                    if let Some(t) = &mut im.trait_ {
                        q.ty(t);
                    }
                    q.ty(&mut im.target);
                    for it in &mut im.items {
                        q.item(it, false);
                    }
                });
                im.generics = gs;
                self.generics_bounds(&mut im.generics);
            }
            ItemKind::Const(c) => {
                if rename_self {
                    self.rename(&mut c.name);
                }
                if let Some(t) = &mut c.ty {
                    self.ty(t);
                }
                self.expr(&mut c.value);
            }
            ItemKind::TypeAlias(t) => {
                if rename_self {
                    self.rename(&mut t.name);
                }
                let gs = std::mem::take(&mut t.generics);
                self.with_generics(&gs, |q| q.ty(&mut t.ty));
                t.generics = gs;
            }
            ItemKind::Test(t) => {
                for p in &mut t.params {
                    self.binding(&p.name.clone());
                    if let Some(ty) = &mut p.ty {
                        self.ty(ty);
                    }
                }
                self.block(&mut t.body);
            }
            // Foreign names keep their C spelling; only the types mentioned are qualified.
            ItemKind::Extern(e) => {
                for it in &mut e.items {
                    self.item(it, false);
                }
            }
        }
    }

    fn fn_decl(&mut self, f: &mut FnDecl) {
        let gs = std::mem::take(&mut f.generics);
        self.with_generics(&gs, |q| {
            for p in &mut f.params {
                if p.name.name != "self" {
                    q.binding(&p.name.clone());
                }
                if let Some(t) = &mut p.ty {
                    q.ty(t);
                }
            }
            if let Some(t) = &mut f.ret {
                q.ty(t);
            }
            for r in &mut f.requires {
                q.expr(r);
            }
            for e in &mut f.ensures {
                if let Some(b) = &e.binding {
                    q.binding(&b.clone());
                }
                q.expr(&mut e.cond);
            }
            if let Some(b) = &mut f.body {
                q.block(b);
            }
        });
        f.generics = gs;
        self.generics_bounds(&mut f.generics);
    }

    fn ty(&mut self, t: &mut Type) {
        match &mut t.kind {
            TypeKind::Path { path, args } => {
                // A lone name is an item of this module; `alias.Name` starts with an import alias.
                if let Some(q) = self.qualified(&path[0].name) {
                    path[0].name = q;
                }
                for a in args {
                    match a {
                        TypeArg::Type(t) => self.ty(t),
                        TypeArg::Const(e) => self.expr(e),
                    }
                }
            }
            TypeKind::Tuple(ts) => ts.iter_mut().for_each(|t| self.ty(t)),
            TypeKind::Fn { params, ret, .. } => {
                params.iter_mut().for_each(|t| self.ty(t));
                self.ty(ret);
            }
            TypeKind::Dyn(t) => self.ty(t),
            TypeKind::SelfType | TypeKind::Unit | TypeKind::Error => {}
        }
    }

    fn pat(&mut self, p: &mut Pat) {
        match &mut p.kind {
            PatKind::Wild | PatKind::Error => {}
            PatKind::Bind(id) => self.binding(&id.clone()),
            PatKind::Lit(e) => self.expr(e),
            PatKind::Range { lo, hi, .. } => {
                self.expr(lo);
                self.expr(hi);
            }
            PatKind::Tuple(ps) | PatKind::Or(ps) => ps.iter_mut().for_each(|p| self.pat(p)),
            // A lone name is a variant of the matched type, or a constant of this module.
            PatKind::Path(path) => self.pat_path(path, false),
            PatKind::Variant { path, args } => {
                self.pat_path(path, true);
                args.iter_mut().for_each(|p| self.pat(p));
            }
            PatKind::Struct { path, fields, .. } => {
                self.pat_path(path, false);
                for (name, sub) in fields {
                    match sub {
                        Some(p) => self.pat(p),
                        None => self.binding(&name.clone()),
                    }
                }
            }
        }
    }

    /// `Shape.Circle` names an item first; a lone name only when it is no variant.
    fn pat_path(&mut self, path: &mut [Ident], variant_call: bool) {
        if path.len() > 1 || !variant_call {
            if let Some(q) = self.qualified(&path[0].name) {
                path[0].name = q;
            }
        }
    }

    fn block(&mut self, b: &mut Block) {
        for s in &mut b.stmts {
            match &mut s.kind {
                StmtKind::Let { pat, ty, init } => {
                    self.expr(init);
                    if let Some(t) = ty {
                        self.ty(t);
                    }
                    self.pat(pat);
                }
                StmtKind::Var { name, ty, init } => {
                    self.expr(init);
                    if let Some(t) = ty {
                        self.ty(t);
                    }
                    self.binding(&name.clone());
                }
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
                }
            }
        }
    }

    fn expr(&mut self, e: &mut Expr) {
        match &mut e.kind {
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Char(_) | ExprKind::Bool(_) | ExprKind::Unit | ExprKind::SelfValue | ExprKind::SelfType | ExprKind::Continue | ExprKind::Error => {}
            ExprKind::Ident(n) => {
                if let Some(q) = self.qualified(n) {
                    *n = q;
                }
            }
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPart::Expr(x) = p {
                        self.expr(x);
                    }
                }
            }
            ExprKind::Tuple(xs) | ExprKind::List(xs) => xs.iter_mut().for_each(|x| self.expr(x)),
            ExprKind::StructLit { ty, fields } => {
                self.expr(ty);
                for f in fields {
                    if let Some(v) = &mut f.value {
                        self.expr(v);
                    }
                }
            }
            ExprKind::Unary { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Range { lo, hi, .. } => {
                if let Some(x) = lo {
                    self.expr(x);
                }
                if let Some(x) = hi {
                    self.expr(x);
                }
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                args.iter_mut().for_each(|a| self.expr(&mut a.expr));
            }
            ExprKind::Index { base, args } => {
                self.expr(base);
                args.iter_mut().for_each(|a| self.expr(a));
            }
            ExprKind::Field { base, .. } | ExprKind::TupleField { base, .. } => self.expr(base),
            ExprKind::Try(x) | ExprKind::Comptime(x) => self.expr(x),
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(x) = else_ {
                    self.expr(x);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.pat(&mut arm.pat);
                    if let Some(g) = &mut arm.guard {
                        self.expr(g);
                    }
                    self.expr(&mut arm.body);
                }
            }
            ExprKind::For { pat, iter, body } => {
                self.expr(iter);
                self.pat(pat);
                self.block(body);
            }
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.block(body);
            }
            ExprKind::Loop(b) | ExprKind::Block(b) | ExprKind::Unsafe(b) => self.block(b),
            ExprKind::Closure { params, ret, body } => {
                for p in params {
                    self.binding(&p.name.clone());
                    if let Some(t) = &mut p.ty {
                        self.ty(t);
                    }
                }
                if let Some(t) = ret {
                    self.ty(t);
                }
                self.expr(body);
            }
            ExprKind::Return(x) | ExprKind::Break(x) => {
                if let Some(x) = x {
                    self.expr(x);
                }
            }
            ExprKind::With { name, value, body } => {
                self.binding(&name.clone());
                self.expr(value);
                self.block(body);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::source::SourceFile;

    fn run(src: &str) -> (Vec<Item>, Vec<Diag>) {
        let file = SourceFile::new("m.sq", src);
        let mut diags = vec![];
        let mut m = crate::parser::parse(&file, &mut diags);
        assert!(diags.is_empty());
        qualify(&mut m.items, "p.m", &mut diags);
        (m.items, diags)
    }

    #[test]
    fn items_and_their_uses_are_qualified() {
        let (items, diags) = run("struct Point { x: Int }\nfn norm(p: Point) -> Int {\n    helper(p.x)\n}\nfn helper(n: Int) -> Int {\n    n\n}\nimpl Point {\n    fn zero() -> Point {\n        Point { x: 0 }\n    }\n}\n");
        assert!(diags.is_empty());
        let names: Vec<String> = items
            .iter()
            .filter_map(|i| match &i.kind {
                ItemKind::Fn(f) => Some(f.name.name.clone()),
                ItemKind::Struct(s) => Some(s.name.name.clone()),
                _ => None,
            })
            .collect();
        assert_eq!(names, ["p.m.Point", "p.m.norm", "p.m.helper"]);
        assert!(items.iter().all(|i| i.origin.as_deref() == Some("p.m")));
        // The body of `norm` calls the qualified helper, and its parameter has the qualified type.
        let ItemKind::Fn(f) = &items[1].kind else { panic!() };
        let TypeKind::Path { path, .. } = &f.params[0].ty.as_ref().unwrap().kind else { panic!() };
        assert_eq!(path[0].name, "p.m.Point");
        let StmtKind::Expr(call) = &f.body.as_ref().unwrap().stmts[0].kind else { panic!() };
        let ExprKind::Call { callee, .. } = &call.kind else { panic!() };
        assert!(matches!(&callee.kind, ExprKind::Ident(n) if n == "p.m.helper"));
        // Methods keep their names; the impl target is qualified.
        let ItemKind::Impl(im) = &items[3].kind else { panic!() };
        let TypeKind::Path { path, .. } = &im.target.kind else { panic!() };
        assert_eq!(path[0].name, "p.m.Point");
        let ItemKind::Fn(zero) = &im.items[0].kind else { panic!() };
        assert_eq!(zero.name.name, "zero");
    }

    #[test]
    fn generics_and_locals_that_share_a_name() {
        // A generic parameter named like an item is the parameter, not the item.
        let (items, diags) = run("struct T { x: Int }\nfn id[T](x: T) -> T {\n    x\n}\n");
        assert!(diags.is_empty());
        let ItemKind::Fn(f) = &items[1].kind else { panic!() };
        let TypeKind::Path { path, .. } = &f.ret.as_ref().unwrap().kind else { panic!() };
        assert_eq!(path[0].name, "T");
        // A local named like an item is rejected.
        let (_, diags) = run("fn count() -> Int {\n    1\n}\nfn f() -> Int {\n    let count = 2\n    count\n}\n");
        assert_eq!(diags.iter().map(|d| d.code).collect::<Vec<_>>(), ["E0205"]);
    }

    #[test]
    fn variants_and_extern_names_stay() {
        let (items, _) = run("enum Shape {\n    Circle(Float)\n}\nstruct Circle { r: Float }\nfn area(s: Shape) -> Float {\n    match s {\n        Circle(r) => r\n    }\n}\nextern \"c\" {\n    fn cos(x: Float) -> Float\n}\n");
        let ItemKind::Fn(f) = &items[2].kind else { panic!() };
        let StmtKind::Expr(m) = &f.body.as_ref().unwrap().stmts[0].kind else { panic!() };
        let ExprKind::Match { arms, .. } = &m.kind else { panic!() };
        // `Circle(r)` is the variant, though a struct `Circle` exists.
        assert!(matches!(&arms[0].pat.kind, PatKind::Variant { path, .. } if path[0].name == "Circle"));
        let ItemKind::Extern(e) = &items[3].kind else { panic!() };
        let ItemKind::Fn(c) = &e.items[0].kind else { panic!() };
        assert_eq!(c.name.name, "cos");
    }
}
