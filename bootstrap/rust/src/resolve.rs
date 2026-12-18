//! Name resolution.
//!
//! Binds every identifier use to its definition, and enforces the purely
//! syntactic naming rules of the language:
//! - unknown names / types / effects (with spelling suggestions),
//! - duplicate definitions, shadowing (forbidden: one name, one meaning per function),
//! - naming conventions (PascalCase types, snake_case values, SCREAMING_CASE consts),
//! - `self` / `Self` / `break` / `continue` placement,
//! - unused local bindings (warning).
//!
//! Enum variants in patterns (`Circle(r)`) and fields/methods (`x.len()`)
//! need type information and are resolved by the type checker.

use std::collections::HashMap;

use crate::ast::*;
use crate::diag::Diag;
use crate::source::Span;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Def {
    Local(u32),
    /// Index into `Module::items`.
    Item(u32),
    /// Generic type or effect parameter.
    Generic,
    Import(u32),
    Builtin,
}

#[derive(Debug)]
pub struct Local {
    pub name: String,
    pub span: Span,
    pub mutable: bool,
    pub used: bool,
}

#[derive(Debug, Default)]
pub struct Resolution {
    /// Identifier use (span start) -> definition.
    pub uses: HashMap<u32, Def>,
    pub locals: Vec<Local>,
}

pub const BUILTIN_TYPES: &[&str] = &[
    "Int", "I8", "I16", "I32", "I64", "U8", "U16", "U32", "U64", "F32", "F64", "Float", "Bool", "Char", "Str", "Bytes", "List",
    "Array", "Slice", "Opt", "Res", "Ref", "Weak", "Shared", "Atomic", "Ptr", "Never", "U8x16", "I32x4", "I64x2", "F32x4", "F64x2", "Arena", "Pool", "Range",
    // Standard traits.
    "Eq", "Ord", "Hash", "Show", "Clone", "Default", "Add", "Sub", "Mul", "Div", "Rem", "Neg", "Index", "From", "Iter", "Send",
    "Json", "Order",
];

pub const BUILTIN_VALUES: &[&str] = &["some", "none", "ok", "err", "panic", "todo", "unreachable", "asm", "type_info", "embed", "size_of"];

pub const EFFECTS: &[&str] = &["fs", "net", "env", "proc", "time", "rand", "io", "alloc", "async", "panic", "unsafe", "ffi"];

/// Attributes understood by the compiler.
pub const ATTRS: &[&str] =
    &["derive", "layout", "packed", "align", "inline", "cold", "no_mangle", "section", "interrupt", "export", "test_only", "intrinsic", "link"];

/// Resolve the single file `text` (with the library it uses) and describe the result for the
/// part of the program that is the file itself; `None` when it has syntax errors.
pub fn dump(text: &str) -> Option<String> {
    let file = crate::source::SourceFile::new("t.sq", text);
    let mut diags = vec![];
    let mut module = crate::parser::parse(&file, &mut diags);
    if crate::diag::has_errors(&diags) {
        return None;
    }
    crate::stdlib::link(&file, &mut module, &mut diags);
    let mut found = vec![];
    let res = resolve(&module, &mut found);
    let user = text.len() as u32;
    let mut out = String::new();
    let mut uses: Vec<(&u32, &Def)> = res.uses.iter().filter(|(lo, _)| **lo < user).collect();
    uses.sort_by_key(|(lo, _)| **lo);
    for (lo, def) in uses {
        let what = match def {
            Def::Local(i) => format!("Local {i}"),
            Def::Item(i) => format!("Item {i}"),
            Def::Import(i) => format!("Import {i}"),
            Def::Generic => "Generic".to_string(),
            Def::Builtin => "Builtin".to_string(),
        };
        out.push_str(&format!("U {lo} {what}
"));
    }
    for (i, l) in res.locals.iter().enumerate().filter(|(_, l)| l.span.lo < user) {
        out.push_str(&format!("L {i} {} {} {} {}
", l.name, l.span.lo, l.mutable, l.used));
    }
    for d in found.iter().filter(|d| d.span.lo < user) {
        out.push_str(&format!("D {} {} {}
", d.code, d.span.lo, d.span.hi));
    }
    Some(out)
}

// ------------------------------------------------------------------ naming

pub fn is_pascal(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase()) && !s.contains('_') && (s.len() == 1 || s.chars().any(|c| c.is_ascii_lowercase()) || s.len() <= 3)
}

pub fn is_snake(s: &str) -> bool {
    let t = s.trim_start_matches('_');
    t.is_empty() || (t.starts_with(|c: char| c.is_ascii_lowercase()) && t.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_'))
}

pub fn is_screaming(s: &str) -> bool {
    s.starts_with(|c: char| c.is_ascii_uppercase()) && s.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

fn words(s: &str) -> Vec<String> {
    let mut out = vec![];
    let mut cur = String::new();
    let chars: Vec<char> = s.chars().collect();
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
            continue;
        }
        let boundary = c.is_ascii_uppercase()
            && !cur.is_empty()
            && (chars[i - 1].is_ascii_lowercase() || chars.get(i + 1).is_some_and(|n| n.is_ascii_lowercase()));
        if boundary {
            out.push(std::mem::take(&mut cur));
        }
        cur.push(c);
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

pub fn to_snake(s: &str) -> String {
    words(s).iter().map(|w| w.to_ascii_lowercase()).collect::<Vec<_>>().join("_")
}

pub fn to_pascal(s: &str) -> String {
    words(s)
        .iter()
        .map(|w| {
            let lower = w.to_ascii_lowercase();
            let mut c = lower.chars();
            c.next().map(|f| f.to_ascii_uppercase().to_string() + c.as_str()).unwrap_or_default()
        })
        .collect()
}

pub fn to_screaming(s: &str) -> String {
    words(s).iter().map(|w| w.to_ascii_uppercase()).collect::<Vec<_>>().join("_")
}

// ------------------------------------------------------------------ suggestions

/// Optimal string alignment distance (Levenshtein + adjacent transposition),
/// case-insensitive.
fn edit_distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().map(|c| c.to_ascii_lowercase()).collect();
    let b: Vec<char> = b.chars().map(|c| c.to_ascii_lowercase()).collect();
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            d[i][j] = (d[i - 1][j] + 1).min(d[i][j - 1] + 1).min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }
    d[n][m]
}

/// Closest candidate within a length-relative edit distance; the alphabetically first of equally close ones.
pub fn suggest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = (name.len() / 3).max(1);
    candidates
        .filter(|c| *c != name)
        .map(|c| (edit_distance(name, c), c))
        .filter(|(d, _)| *d <= limit)
        .min_by_key(|(d, c)| (*d, *c))
        .map(|(_, c)| c)
}

// ------------------------------------------------------------------ resolver

struct Scope {
    names: Vec<(String, u32)>,
}

struct Resolver<'a> {
    diags: &'a mut Vec<Diag>,
    /// Start of each enclosing `comptime` expression.
    comptime_start: Vec<u32>,
    res: Resolution,
    items: HashMap<String, Def>,
    scopes: Vec<Scope>,
    generics: Vec<Vec<String>>,
    in_self_method: bool,
    in_impl: bool,
    loop_depth: u32,
    /// Standard-library module of each `use std.<module>` import, by item index.
    std_imports: HashMap<u32, String>,
    /// Library modules as library code names them (`fs`), independent of user aliases.
    std_scope: HashMap<String, Def>,
    /// Resolving library code: its names are qualified and its style is trusted.
    in_std: bool,
    /// Module ids present in the program.
    known_modules: std::collections::HashSet<String>,
    /// Visibility and module of each item, by index.
    item_info: Vec<(Vis, Option<String>)>,
    /// The module of the item being resolved.
    current_origin: Option<String>,
}

pub fn resolve(module: &Module, diags: &mut Vec<Diag>) -> Resolution {
    let mut r = Resolver {
        diags,
        comptime_start: vec![],
        res: Resolution::default(),
        items: HashMap::new(),
        scopes: vec![],
        generics: vec![],
        in_self_method: false,
        in_impl: false,
        loop_depth: 0,
        std_imports: HashMap::new(),
        std_scope: HashMap::new(),
        in_std: false,
        known_modules: module.items.iter().filter_map(|i| i.origin.clone()).collect(),
        item_info: module.items.iter().map(|i| (i.vis, i.origin.clone())).collect(),
        current_origin: None,
    };
    r.collect(module);
    for item in &module.items {
        r.item(item);
    }
    r.res
}

impl<'a> Resolver<'a> {
    fn error(&mut self, code: &'static str, span: Span, msg: impl Into<String>) {
        self.diags.push(Diag::error(code, span, msg));
    }

    fn check_case(&mut self, id: &Ident, kind: &str, ok: fn(&str) -> bool, fix: fn(&str) -> String) {
        // A package module's names are qualified (`pkg.net.get`); the style is that of the last part.
        let plain = id.name.rsplit('.').next().unwrap_or(&id.name);
        if self.in_std || id.name == "_" || ok(plain) {
            return;
        }
        let want = fix(plain);
        let style = match kind {
            "type" | "trait" | "variant" | "type parameter" => "PascalCase",
            "constant" => "SCREAMING_CASE",
            _ => "snake_case",
        };
        let mut d = Diag::error("E0210", id.span, format!("{kind} `{plain}` must be {style}: `{want}`"))
            .note("naming is enforced so a name's kind is visible without looking it up");
        if !id.name.contains('.') {
            d = d.fix(id.span, want);
        }
        self.diags.push(d);
    }

    // -------------------------------------------------------- module level

    fn define_item(&mut self, name: &Ident, def: Def) {
        if let Some(prev) = self.items.get(&name.name) {
            let what = if matches!(prev, Def::Import(_)) { "an import" } else { "another item" };
            self.error("E0201", name.span, format!("`{}` is already defined by {what} in this module", name.name));
            return;
        }
        if BUILTIN_TYPES.contains(&name.name.as_str()) || BUILTIN_VALUES.contains(&name.name.as_str()) {
            self.error("E0201", name.span, format!("`{}` is a built-in name and cannot be redefined", name.name));
            return;
        }
        self.items.insert(name.name.clone(), def);
    }

    fn collect(&mut self, module: &Module) {
        for (i, item) in module.items.iter().enumerate() {
            let i = i as u32;
            match &item.kind {
                ItemKind::Use(u) if item.from_std() => {
                    self.std_scope.insert(u.path[1].name.clone(), Def::Import(i));
                    self.std_imports.insert(i, u.path[1].name.clone());
                }
                ItemKind::Use(u) => {
                    let name = u.alias.as_ref().unwrap_or(u.path.last().unwrap());
                    self.check_case(name, "module alias", is_snake, to_snake);
                    let id = crate::stdlib::use_module(module, u);
                    // Several files may import one module under one alias; that is a single import.
                    let same = matches!(self.items.get(&name.name), Some(Def::Import(j)) if id.is_some() && self.std_imports.get(j) == id.as_ref());
                    if !same {
                        self.define_item(name, Def::Import(i));
                    }
                    if let Some(id) = id {
                        self.std_imports.insert(i, id);
                    }
                }
                ItemKind::Fn(f) => self.define_item(&f.name, Def::Item(i)),
                ItemKind::Struct(s) => self.define_item(&s.name, Def::Item(i)),
                ItemKind::Enum(e) => self.define_item(&e.name, Def::Item(i)),
                ItemKind::Trait(t) => self.define_item(&t.name, Def::Item(i)),
                ItemKind::Const(c) => self.define_item(&c.name, Def::Item(i)),
                ItemKind::TypeAlias(t) => self.define_item(&t.name, Def::Item(i)),
                ItemKind::Extern(e) => {
                    for it in &e.items {
                        if let ItemKind::Fn(f) = &it.kind {
                            self.define_item(&f.name, Def::Item(i));
                        }
                    }
                }
                ItemKind::Impl(_) | ItemKind::Test(_) => {}
            }
        }
    }

    fn attrs(&mut self, attrs: &[Attr]) {
        for a in attrs {
            if !ATTRS.contains(&a.name.name.as_str()) {
                let mut d = Diag::error("E0207", a.name.span, format!("unknown attribute `@{}`", a.name.name));
                if let Some(s) = suggest(&a.name.name, ATTRS.iter().copied()) {
                    d = d.guess(a.name.span, s);
                }
                self.diags.push(d);
            }
            // Attribute arguments are trait/type names or literals; only check type-like names.
            for arg in &a.args {
                if let ExprKind::Ident(n) = &arg.kind
                    && n.starts_with(|c: char| c.is_ascii_uppercase())
                {
                    self.lookup_type_name(n, arg.span);
                }
            }
        }
    }

    fn item(&mut self, item: &Item) {
        self.in_std = item.from_std();
        self.current_origin = item.origin.clone();
        self.attrs(&item.attrs);
        match &item.kind {
            ItemKind::Use(_) => {}
            ItemKind::Fn(f) => self.fn_decl(f, false),
            ItemKind::Struct(s) => {
                self.check_case(&s.name, "type", is_pascal, to_pascal);
                self.push_generics(&s.generics);
                self.fields(&s.fields);
                // Invariants see the fields as plain names.
                self.scopes.push(Scope { names: vec![] });
                for f in &s.fields {
                    self.bind_quiet(&f.name);
                }
                for inv in &s.invariants {
                    self.expr(inv);
                }
                self.scopes.pop();
                self.generics.pop();
            }
            ItemKind::Enum(e) => {
                self.check_case(&e.name, "type", is_pascal, to_pascal);
                self.push_generics(&e.generics);
                let mut seen: Vec<&str> = vec![];
                for v in &e.variants {
                    self.check_case(&v.name, "variant", is_pascal, to_pascal);
                    if seen.contains(&v.name.name.as_str()) {
                        self.error("E0201", v.name.span, format!("duplicate variant `{}`", v.name.name));
                    }
                    seen.push(&v.name.name);
                    match &v.kind {
                        VariantKind::Unit => {}
                        VariantKind::Tuple(tys) => tys.iter().for_each(|t| self.ty(t)),
                        VariantKind::Struct(fs) => self.fields(fs),
                    }
                }
                self.generics.pop();
            }
            ItemKind::Trait(t) => {
                self.check_case(&t.name, "trait", is_pascal, to_pascal);
                self.push_generics(&t.generics);
                t.supertraits.iter().for_each(|s| self.ty(s));
                let saved = self.in_impl;
                self.in_impl = true;
                for it in &t.items {
                    self.member(it);
                }
                self.in_impl = saved;
                self.generics.pop();
            }
            ItemKind::Impl(i) => {
                self.push_generics(&i.generics);
                if let Some(t) = &i.trait_ {
                    self.ty(t);
                }
                self.ty(&i.target);
                let saved = self.in_impl;
                self.in_impl = true;
                for it in &i.items {
                    self.member(it);
                }
                self.in_impl = saved;
                self.generics.pop();
            }
            ItemKind::Const(c) => {
                self.check_case(&c.name, "constant", is_screaming, to_screaming);
                if let Some(t) = &c.ty {
                    self.ty(t);
                }
                self.expr(&c.value);
            }
            ItemKind::TypeAlias(t) => {
                self.check_case(&t.name, "type", is_pascal, to_pascal);
                self.push_generics(&t.generics);
                self.ty(&t.ty);
                self.generics.pop();
            }
            ItemKind::Test(t) => {
                self.scopes.push(Scope { names: vec![] });
                for p in &t.params {
                    if let Some(ty) = &p.ty {
                        self.ty(ty);
                    }
                    self.bind(&p.name, false, true);
                }
                self.block_inner(&t.body);
                self.pop_scope();
            }
            ItemKind::Extern(e) => {
                for it in &e.items {
                    if let ItemKind::Fn(f) = &it.kind {
                        self.fn_decl(f, true);
                    }
                }
            }
        }
    }

    fn member(&mut self, it: &Item) {
        self.attrs(&it.attrs);
        match &it.kind {
            ItemKind::Fn(f) => self.fn_decl(f, false),
            ItemKind::Const(c) => {
                self.check_case(&c.name, "constant", is_screaming, to_screaming);
                if let Some(t) = &c.ty {
                    self.ty(t);
                }
                self.expr(&c.value);
            }
            _ => {}
        }
    }

    fn fields(&mut self, fields: &[Field]) {
        let mut seen: Vec<&str> = vec![];
        for f in fields {
            self.check_case(&f.name, "field", is_snake, to_snake);
            if seen.contains(&f.name.name.as_str()) {
                self.error("E0201", f.name.span, format!("duplicate field `{}`", f.name.name));
            }
            seen.push(&f.name.name);
            self.ty(&f.ty);
        }
    }

    fn push_generics(&mut self, gs: &[GenericParam]) {
        let mut names = vec![];
        for g in gs {
            // Lowercase generic parameters are effect variables (`fn map[T, e](...)`).
            if !g.name.name.starts_with(|c: char| c.is_ascii_lowercase()) {
                self.check_case(&g.name, "type parameter", is_pascal, to_pascal);
            }
            if names.contains(&g.name.name) {
                self.error("E0201", g.name.span, format!("duplicate generic parameter `{}`", g.name.name));
            }
            names.push(g.name.name.clone());
        }
        self.generics.push(names);
        for g in gs {
            g.bounds.iter().for_each(|b| self.ty(b));
        }
    }

    fn is_generic(&self, name: &str) -> bool {
        self.generics.iter().any(|g| g.iter().any(|n| n == name))
    }

    fn fn_decl(&mut self, f: &FnDecl, is_extern: bool) {
        // Foreign functions keep the spelling of the symbol they bind to.
        if !is_extern {
            self.check_case(&f.name, "function", is_snake, to_snake);
        }
        self.push_generics(&f.generics);
        self.scopes.push(Scope { names: vec![] });
        let has_self = f.params.iter().any(|p| p.name.name == "self");
        let saved = self.in_self_method;
        self.in_self_method = has_self;
        for (i, p) in f.params.iter().enumerate() {
            if p.name.name == "self" {
                if i != 0 {
                    self.error("E0204", p.span, "`self` must be the first parameter");
                }
                if !self.in_impl {
                    self.error("E0204", p.span, "`self` parameters are only allowed in `impl` and `trait` methods");
                }
                continue;
            }
            if let Some(t) = &p.ty {
                self.ty(t);
            }
            self.check_case(&p.name, "parameter", is_snake, to_snake);
            self.bind(&p.name, p.mode == ParamMode::Mut, true);
        }
        if let Some(r) = &f.ret {
            self.ty(r);
        }
        self.effects(&f.effects);
        for r in &f.requires {
            self.expr(r);
        }
        for e in &f.ensures {
            self.scopes.push(Scope { names: vec![] });
            if let Some(b) = &e.binding {
                self.bind(b, false, true);
            }
            self.expr(&e.cond);
            self.pop_scope();
        }
        if is_extern && f.body.is_some() {
            self.error("E0105", f.name.span, "extern functions are declarations and cannot have a body");
        }
        if f.variadic && !is_extern {
            self.error("E0215", f.name.span, format!("`{}` ends its parameters with `...`, but only foreign (`extern \"c\"`) functions can be variadic", f.name.name));
        }
        if let Some(b) = &f.body {
            let saved_loop = self.loop_depth;
            self.loop_depth = 0;
            self.block_inner(b);
            self.loop_depth = saved_loop;
        }
        self.pop_scope();
        self.in_self_method = saved;
        self.generics.pop();
    }

    fn effects(&mut self, effects: &[Ident]) {
        for e in effects {
            if EFFECTS.contains(&e.name.as_str()) || self.is_generic(&e.name) {
                continue;
            }
            let mut d = Diag::error("E0203", e.span, format!("unknown effect `!{}`", e.name))
                .note(format!("known effects: {}", EFFECTS.join(", ")));
            if let Some(s) = suggest(&e.name, EFFECTS.iter().copied()) {
                d = d.guess(e.span, s);
            }
            self.diags.push(d);
        }
    }

    // -------------------------------------------------------- types

    fn lookup_type_name(&mut self, name: &str, span: Span) {
        if self.is_generic(name) || BUILTIN_TYPES.contains(&name) {
            return;
        }
        match self.items.get(name) {
            Some(d) => {
                self.res.uses.insert(span.lo, *d);
            }
            None => {
                let cands: Vec<String> = self
                    .items
                    .keys()
                    .filter(|k| k.starts_with(|c: char| c.is_ascii_uppercase()))
                    .cloned()
                    .chain(BUILTIN_TYPES.iter().map(|s| s.to_string()))
                    .chain(self.generics.iter().flatten().cloned())
                    .collect();
                let mut d = Diag::error("E0202", span, format!("unknown type `{name}`"));
                if let Some(s) = suggest(name, cands.iter().map(|s| s.as_str())) {
                    d = d.guess(span, s.to_string());
                }
                self.diags.push(d);
            }
        }
    }

    fn ty(&mut self, t: &Type) {
        match &t.kind {
            TypeKind::Path { path, args } => {
                if path.len() == 1 {
                    self.lookup_type_name(&path[0].name, path[0].span);
                } else {
                    // `module.Type`: the module must be imported.
                    self.value_name(&path[0].name, path[0].span);
                    if path.len() == 2 {
                        let base = Expr { kind: ExprKind::Ident(path[0].name.clone()), span: path[0].span };
                        self.module_member(&base, &path[1]);
                    }
                }
                for a in args {
                    match a {
                        TypeArg::Type(t) => self.ty(t),
                        TypeArg::Const(e) => self.expr(e),
                    }
                }
            }
            TypeKind::SelfType => {
                if !self.in_impl {
                    self.error("E0204", t.span, "`Self` is only available inside `impl` and `trait` blocks");
                }
            }
            TypeKind::Unit | TypeKind::Error => {}
            TypeKind::Tuple(ts) => ts.iter().for_each(|t| self.ty(t)),
            TypeKind::Fn { params, ret, effects } => {
                params.iter().for_each(|t| self.ty(t));
                self.ty(ret);
                self.effects(effects);
            }
            TypeKind::Dyn(t) => self.ty(t),
        }
    }

    // -------------------------------------------------------- locals

    fn lookup_local(&self, name: &str) -> Option<u32> {
        self.scopes.iter().rev().find_map(|s| s.names.iter().rev().find(|(n, _)| n == name).map(|(_, id)| *id))
    }

    /// Introduce a local. `quiet` bindings are never reported as unused.
    fn bind_with(&mut self, id: &Ident, mutable: bool, quiet: bool) -> u32 {
        if id.name != "_" {
            if let Some(prev) = self.lookup_local(&id.name) {
                let prev_span = self.res.locals[prev as usize].span;
                let _ = prev_span;
                self.diags.push(
                    Diag::error("E0205", id.span, format!("`{}` is already bound in this function; shadowing is not allowed", id.name))
                        .note("give the new value a distinct name (e.g. `text_trimmed`) so each name has exactly one meaning"),
                );
            } else if !self.in_std && self.current_origin.is_none() && self.items.get(&id.name).is_some_and(|d| !self.is_prelude(d)) {
                self.diags.push(Diag::error("E0205", id.span, format!("local `{}` shadows a module-level item", id.name)));
            } else if BUILTIN_VALUES.contains(&id.name.as_str()) {
                self.diags.push(Diag::error("E0201", id.span, format!("`{}` is a built-in name and cannot be redefined", id.name)));
            }
        }
        let lid = self.res.locals.len() as u32;
        self.res.locals.push(Local { name: id.name.clone(), span: id.span, mutable, used: quiet || id.name.starts_with('_') });
        self.scopes.last_mut().unwrap().names.push((id.name.clone(), lid));
        self.res.uses.insert(id.span.lo, Def::Local(lid));
        lid
    }

    /// Whether `def` is an item of the prelude, whose names a local may take.
    fn is_prelude(&self, def: &Def) -> bool {
        matches!(def, Def::Item(i) if self.item_info[*i as usize].1.as_deref() == Some("prelude"))
    }

    fn bind(&mut self, id: &Ident, mutable: bool, quiet: bool) -> u32 {
        self.bind_with(id, mutable, quiet)
    }

    fn bind_quiet(&mut self, id: &Ident) {
        let lid = self.res.locals.len() as u32;
        self.res.locals.push(Local { name: id.name.clone(), span: id.span, mutable: false, used: true });
        self.scopes.last_mut().unwrap().names.push((id.name.clone(), lid));
    }

    fn pop_scope(&mut self) {
        let scope = self.scopes.pop().unwrap();
        for (_, id) in scope.names {
            let l = &self.res.locals[id as usize];
            if !l.used {
                let span = l.span;
                let name = l.name.clone();
                self.diags.push(
                    Diag::warning("W0001", span, format!("unused binding `{name}`"))
                        .fix(span, format!("_{name}"))
                        .note("prefix with `_` to mark it intentionally unused, or remove it"),
                );
            }
        }
    }

    fn value_name(&mut self, name: &str, span: Span) {
        if let Some(id) = self.lookup_local(name) {
            // `comptime` runs before the program does: it cannot see the function's locals.
            if let Some(&start) = self.comptime_start.last()
                && self.res.locals[id as usize].span.lo < start
            {
                self.diags.push(Diag::error("E0442", span, format!("`comptime` code cannot use the local `{name}`; it runs before the program")).note("compute it from constants and functions only"));
            }
            self.res.locals[id as usize].used = true;
            self.res.uses.insert(span.lo, Def::Local(id));
            return;
        }
        if self.in_std
            && let Some(d) = self.std_scope.get(name)
        {
            self.res.uses.insert(span.lo, *d);
            return;
        }
        if let Some(d) = self.items.get(name) {
            self.res.uses.insert(span.lo, *d);
            return;
        }
        if self.is_generic(name) {
            self.res.uses.insert(span.lo, Def::Generic);
            return;
        }
        if BUILTIN_VALUES.contains(&name) || BUILTIN_TYPES.contains(&name) {
            self.res.uses.insert(span.lo, Def::Builtin);
            return;
        }
        let mut cands: Vec<String> = self.scopes.iter().flat_map(|s| s.names.iter().map(|(n, _)| n.clone())).collect();
        cands.extend(self.items.keys().cloned());
        cands.extend(BUILTIN_VALUES.iter().chain(BUILTIN_TYPES).map(|s| s.to_string()));
        let mut d = Diag::error("E0200", span, format!("unknown name `{name}`"));
        if let Some(s) = suggest(name, cands.iter().map(|s| s.as_str())) {
            d = d.guess(span, s.to_string());
        } else if name.contains(|c: char| c.is_ascii_lowercase()) && !name.contains('_') && name.len() > 2 {
            d = d.note("if this is a module, import it with `use`");
        }
        self.diags.push(d);
    }

    // -------------------------------------------------------- patterns

    fn pat(&mut self, p: &Pat) {
        match &p.kind {
            PatKind::Wild | PatKind::Error => {}
            PatKind::Bind(id) => {
                self.check_case(id, "variable", is_snake, to_snake);
                self.bind(id, false, false);
            }
            PatKind::Lit(e) => self.expr(e),
            PatKind::Range { lo, hi, .. } => {
                self.expr(lo);
                self.expr(hi);
            }
            PatKind::Tuple(ps) => ps.iter().for_each(|p| self.pat(p)),
            PatKind::Path(path) => self.pat_path(path),
            PatKind::Variant { path, args } => {
                self.pat_path(path);
                args.iter().for_each(|p| self.pat(p));
            }
            PatKind::Struct { path, fields, .. } => {
                self.pat_path(path);
                for (name, sub) in fields {
                    match sub {
                        Some(p) => self.pat(p),
                        None => {
                            self.bind(name, false, false);
                        }
                    }
                }
            }
            PatKind::Or(alts) => {
                // Every alternative must bind the same names; bind from the first only.
                let before = self.scopes.last().unwrap().names.len();
                self.pat(&alts[0]);
                let first: Vec<String> = self.scopes.last().unwrap().names[before..].iter().map(|(n, _)| n.clone()).collect();
                for alt in &alts[1..] {
                    let mut names = vec![];
                    collect_pat_bindings(alt, &mut names);
                    names.sort();
                    let mut f = first.clone();
                    f.sort();
                    if names != f {
                        self.error("E0208", alt.span, "every alternative of an `|` pattern must bind the same names");
                    }
                    // Mark the alternative's sub-expressions (literal patterns) as resolved.
                }
            }
        }
    }

    /// Only the first segment of a qualified pattern path is checked here;
    /// bare variant names (`Circle`) are resolved by the type checker.
    fn pat_path(&mut self, path: &[Ident]) {
        if path.len() > 1 {
            let first = &path[0];
            if first.name != "Self" {
                self.value_name(&first.name, first.span);
            } else if !self.in_impl {
                self.error("E0204", first.span, "`Self` is only available inside `impl` and `trait` blocks");
            }
        }
    }

    // -------------------------------------------------------- expressions

    fn block_inner(&mut self, b: &Block) {
        for s in &b.stmts {
            self.stmt(s);
        }
    }

    fn block(&mut self, b: &Block) {
        self.scopes.push(Scope { names: vec![] });
        self.block_inner(b);
        self.pop_scope();
    }

    fn stmt(&mut self, s: &Stmt) {
        match &s.kind {
            StmtKind::Let { pat, ty, init } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(init);
                // `let none = ...` reads as the pattern `none`, not a new name.
                if let PatKind::Path(path) = &pat.kind
                    && path.len() == 1
                    && BUILTIN_VALUES.contains(&path[0].name.as_str())
                {
                    self.diags.push(
                        Diag::error("E0201", path[0].span, format!("`{}` is a built-in name and cannot be redefined", path[0].name))
                            .note("choose another name for the binding"),
                    );
                }
                self.pat(pat);
            }
            StmtKind::Var { name, ty, init } => {
                if let Some(t) = ty {
                    self.ty(t);
                }
                self.expr(init);
                self.check_case(name, "variable", is_snake, to_snake);
                self.bind(name, true, false);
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

    fn expr(&mut self, e: &Expr) {
        match &e.kind {
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Char(_) | ExprKind::Bool(_) | ExprKind::Unit | ExprKind::Error => {}
            ExprKind::Str(parts) => {
                for p in parts {
                    if let StrPart::Expr(e) = p {
                        self.expr(e);
                    }
                }
            }
            ExprKind::Ident(name) => self.value_name(name, e.span),
            ExprKind::SelfValue => {
                if !self.in_self_method {
                    self.error("E0204", e.span, "`self` is only available in methods that take a `self` parameter");
                }
            }
            ExprKind::SelfType => {
                if !self.in_impl {
                    self.error("E0204", e.span, "`Self` is only available inside `impl` and `trait` blocks");
                }
            }
            ExprKind::Tuple(es) | ExprKind::List(es) => es.iter().for_each(|e| self.expr(e)),
            ExprKind::StructLit { ty, fields } => {
                self.expr(ty);
                for f in fields {
                    match &f.value {
                        Some(v) => self.expr(v),
                        None => self.value_name(&f.name.name, f.name.span),
                    }
                }
            }
            ExprKind::Unary { expr, .. } => self.expr(expr),
            ExprKind::Binary { lhs, rhs, .. } => {
                self.expr(lhs);
                self.expr(rhs);
            }
            ExprKind::Range { lo, hi, .. } => {
                if let Some(l) = lo {
                    self.expr(l);
                }
                if let Some(h) = hi {
                    self.expr(h);
                }
            }
            ExprKind::Call { callee, args } => {
                self.expr(callee);
                args.iter().for_each(|a| self.expr(&a.expr));
            }
            ExprKind::Index { base, args } => {
                self.expr(base);
                args.iter().for_each(|a| self.expr(a));
            }
            ExprKind::Field { base, name } => {
                self.expr(base);
                self.module_member(base, name);
            }
            ExprKind::TupleField { base, .. } => self.expr(base),
            ExprKind::Try(inner) => self.expr(inner),
            ExprKind::Comptime(inner) if crate::ast::reflect_loop(inner).is_some() => {
                // Unrolled when lowered: the body runs in the program and sees the locals, and
                // `break`/`continue` have no loop to leave.
                let (pat, base, _, body) = crate::ast::reflect_loop(inner).unwrap();
                self.expr(base);
                self.scopes.push(Scope { names: vec![] });
                self.pat(pat);
                let saved = self.loop_depth;
                self.loop_depth = 0;
                self.block(body);
                self.loop_depth = saved;
                self.pop_scope();
            }
            ExprKind::Comptime(inner) => {
                self.comptime_start.push(e.span.lo);
                self.expr(inner);
                self.comptime_start.pop();
            }
            ExprKind::If { cond, then, else_ } => {
                self.expr(cond);
                self.block(then);
                if let Some(e) = else_ {
                    self.expr(e);
                }
            }
            ExprKind::Match { scrutinee, arms } => {
                self.expr(scrutinee);
                for arm in arms {
                    self.scopes.push(Scope { names: vec![] });
                    self.pat(&arm.pat);
                    if let Some(g) = &arm.guard {
                        self.expr(g);
                    }
                    self.expr(&arm.body);
                    self.pop_scope();
                }
            }
            ExprKind::For { pat, iter, body } => {
                self.expr(iter);
                self.scopes.push(Scope { names: vec![] });
                self.pat(pat);
                self.loop_depth += 1;
                self.block(body);
                self.loop_depth -= 1;
                self.pop_scope();
            }
            ExprKind::While { cond, body } => {
                self.expr(cond);
                self.loop_depth += 1;
                self.block(body);
                self.loop_depth -= 1;
            }
            ExprKind::Loop(body) => {
                self.loop_depth += 1;
                self.block(body);
                self.loop_depth -= 1;
            }
            ExprKind::Block(b) | ExprKind::Unsafe(b) => self.block(b),
            ExprKind::Closure { params, ret, body } => {
                self.scopes.push(Scope { names: vec![] });
                for p in params {
                    if let Some(t) = &p.ty {
                        self.ty(t);
                    }
                    self.check_case(&p.name, "parameter", is_snake, to_snake);
                    self.bind(&p.name, false, false);
                }
                if let Some(r) = ret {
                    self.ty(r);
                }
                // `break`/`continue` cannot cross a closure boundary.
                let saved = self.loop_depth;
                self.loop_depth = 0;
                self.expr(body);
                self.loop_depth = saved;
                self.pop_scope();
            }
            ExprKind::Return(v) => {
                if let Some(v) = v {
                    self.expr(v);
                }
            }
            ExprKind::Break(v) => {
                if self.loop_depth == 0 {
                    self.error("E0206", e.span, "`break` outside of a loop");
                }
                if let Some(v) = v {
                    self.expr(v);
                }
            }
            ExprKind::Continue => {
                if self.loop_depth == 0 {
                    self.error("E0206", e.span, "`continue` outside of a loop");
                }
            }
            ExprKind::With { name, value, body } => {
                self.value_name(&name.name, name.span);
                self.expr(value);
                self.block(body);
            }
        }
    }
}

impl<'a> Resolver<'a> {
    /// `module.item` for an imported standard-library module.
    fn module_member(&mut self, base: &Expr, name: &Ident) {
        let ExprKind::Ident(_) = &base.kind else { return };
        let Some(Def::Import(i)) = self.res.uses.get(&base.span.lo).copied() else { return };
        let Some(module) = self.std_imports.get(&i).cloned() else { return };
        let qualified = format!("{module}.{}", name.name);
        match self.items.get(&qualified) {
            Some(d) => {
                // Items are private to their module unless marked `pub`.
                if let Def::Item(i) = d
                    && let (Vis::Private, origin) = &self.item_info[*i as usize]
                    && *origin != self.current_origin
                {
                    self.diags.push(
                        Diag::error("E0211", name.span, format!("`{}` is private to its module", name.name))
                            .note(format!("mark it `pub` in {module} to use it from other modules")),
                    );
                }
                self.res.uses.insert(name.span.lo, *d);
            }
            None => {
                let prefix = format!("{module}.");
                let members: Vec<String> = self.items.keys().filter_map(|k| k.strip_prefix(&prefix)).map(|k| k.to_string()).collect();
                let shown = if self.known_modules.contains(&module) && !module.contains('.') { format!("std.{module}") } else { module.clone() };
                let mut d = Diag::error("E0209", name.span, format!("module `{shown}` has no item `{}`", name.name));
                if let Some(s) = suggest(&name.name, members.iter().map(|s| s.as_str())) {
                    d = d.guess(name.span, s.to_string());
                }
                self.diags.push(d);
            }
        }
    }
}

fn collect_pat_bindings(p: &Pat, out: &mut Vec<String>) {
    match &p.kind {
        PatKind::Bind(id) => out.push(id.name.clone()),
        PatKind::Tuple(ps) | PatKind::Variant { args: ps, .. } => ps.iter().for_each(|p| collect_pat_bindings(p, out)),
        PatKind::Struct { fields, .. } => {
            for (n, sub) in fields {
                match sub {
                    Some(p) => collect_pat_bindings(p, out),
                    None => out.push(n.name.clone()),
                }
            }
        }
        PatKind::Or(alts) => collect_pat_bindings(&alts[0], out),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parser::parse;
    use crate::source::SourceFile;

    fn codes(src: &str) -> Vec<&'static str> {
        let f = SourceFile::new("t.sq", src);
        let mut d = vec![];
        let m = parse(&f, &mut d);
        assert!(d.is_empty(), "parse errors: {}", crate::diag::render_human(&d, &f));
        resolve(&m, &mut d);
        d.iter().map(|d| d.code).collect()
    }

    #[test]
    fn case_conversions() {
        assert_eq!(to_snake("loadUser"), "load_user");
        assert_eq!(to_snake("HTTPServer"), "http_server");
        assert_eq!(to_pascal("load_err"), "LoadErr");
        assert_eq!(to_screaming("maxSize"), "MAX_SIZE");
        assert!(is_pascal("T") && is_pascal("User") && !is_pascal("user_id"));
    }

    #[test]
    fn clean_program() {
        assert!(codes("struct P { x: Int, y: Int }\nfn f(p: P) -> Int {\n    let s = p.x + p.y\n    s\n}\n").is_empty());
    }

    #[test]
    fn unknown_name_with_suggestion() {
        let f = SourceFile::new("t.sq", "fn f(count: Int) -> Int {\n    cuont + 1\n}\n");
        let mut d = vec![];
        let m = parse(&f, &mut d);
        resolve(&m, &mut d);
        assert_eq!(d[0].code, "E0200");
        assert_eq!(d[0].fixes[0].with, "count");
    }

    #[test]
    fn unknown_type_and_effect() {
        assert_eq!(codes("fn f(x: Strng) -> Int !fss {\n    1\n}\n"), vec!["E0202", "E0203"]);
    }

    #[test]
    fn naming_rules() {
        assert_eq!(codes("fn loadUser() {\n}\nstruct my_type { A: Int }\nconst max = 1\n"), vec!["E0210", "E0210", "E0210", "E0210"]);
    }

    #[test]
    fn shadowing_forbidden() {
        assert_eq!(codes("fn f(x: Int) -> Int {\n    let x = 2\n    x\n}\n"), vec!["E0205"]);
    }

    #[test]
    fn unused_warning() {
        assert_eq!(codes("fn f() {\n    let a = 1\n    let _b = 2\n}\n"), vec!["W0001"]);
    }

    #[test]
    fn break_outside_loop_and_self() {
        assert_eq!(codes("fn f() {\n    break\n    self\n}\n"), vec!["E0206", "E0204"]);
    }

    #[test]
    fn duplicates() {
        assert_eq!(codes("fn a() {\n}\nfn a() {\n}\nstruct S { x: Int, x: Int }\n"), vec!["E0201", "E0201"]);
    }

    #[test]
    fn effect_generics_and_type_params() {
        assert!(codes("fn map[T, U, e](xs: List[T], f: |T| -> U !e) -> List[U] !e {\n    xs.map(f)\n}\n").is_empty());
    }

    #[test]
    fn match_bindings_scoped_per_arm() {
        assert!(codes("fn f(o: Opt[Int]) -> Int {\n    match o {\n        some(v) => v\n        none => 0\n    }\n}\nfn g(o: Opt[Int]) -> Int {\n    match o {\n        some(v) => v\n        none => 1\n    }\n}\n").is_empty());
    }
}
