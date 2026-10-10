//! Commands that answer questions about code and repair it:
//! `siq fix`, `siq ctx`, `siq api`, `siq query`.
//!
//! Output is plain Siqod-shaped text: signatures with their documentation,
//! never bodies, so a reader gets exactly what it needs to use an item.

use crate::ast::{FnDecl, Item, ItemKind, Module, Type, TypeKind, Vis};
use crate::diag::Diag;
use crate::driver::{self, Checked};
use crate::resolve::Def;
use crate::source::{SourceFile, Span};

// ------------------------------------------------------------ fix

/// Result of `siq fix`.
pub struct Fixed {
    pub text: String,
    /// Patches applied.
    pub applied: usize,
    /// Diagnostics left after the last round.
    pub remaining: Vec<Diag>,
}

/// Apply diagnostic patches until none applies: safe ones, or all with `all`.
/// Each round re-checks the file, so patches never act on stale positions.
pub fn fix(file: &SourceFile, all: bool) -> Fixed {
    const ROUNDS: usize = 8;
    let mut text = file.text.clone();
    let mut applied = 0;
    for _ in 0..ROUNDS {
        let current = SourceFile::new(file.name.clone(), text.clone());
        let mut diags = vec![];
        driver::check(&current, &mut diags);
        let mut patches: Vec<&Diag> = diags.iter().filter(|d| !d.fixes.is_empty() && (all || d.safe_fix())).collect();
        patches.sort_by_key(|d| d.fixes.iter().map(|f| f.span.lo).min());
        // Non-overlapping patches only; the rest wait for the next round.
        let mut taken: Vec<Span> = vec![];
        let mut edits: Vec<(Span, &str)> = vec![];
        for d in patches {
            let clash = d.fixes.iter().any(|f| taken.iter().any(|t| overlaps(*t, f.span)));
            if clash {
                continue;
            }
            for f in &d.fixes {
                taken.push(f.span);
                edits.push((f.span, &f.with));
            }
            applied += 1;
        }
        if edits.is_empty() {
            return Fixed { text: tidy(text, applied), applied, remaining: diags };
        }
        edits.sort_by_key(|(s, _)| std::cmp::Reverse((s.lo, s.hi)));
        for (s, with) in edits {
            text.replace_range(s.lo as usize..s.hi as usize, with);
        }
    }
    let text = tidy(text, applied);
    let mut remaining = vec![];
    driver::check(&SourceFile::new(file.name.clone(), text.clone()), &mut remaining);
    Fixed { text, applied, remaining }
}

/// Inserted code (new match arms, method stubs) gets the canonical layout.
fn tidy(text: String, applied: usize) -> String {
    if applied == 0 {
        return text;
    }
    crate::fmt::format(&text).unwrap_or(text)
}

/// Two edits conflict when their ranges intersect or both insert at one point.
fn overlaps(a: Span, b: Span) -> bool {
    a.lo < b.hi && b.lo < a.hi || a.lo == b.lo
}

// ------------------------------------------------------------ rendering

/// A checked file with the standard library linked in.
pub struct Project {
    pub c: Checked,
    pub user_len: u32,
}

impl Project {
    /// Check `file`; `None` with diagnostics when it has syntax errors.
    pub fn load(file: &SourceFile) -> Result<Project, Vec<Diag>> {
        let mut diags = vec![];
        match driver::check(file, &mut diags) {
            Some(c) => Ok(Project { c, user_len: file.text.len() as u32 }),
            None => Err(diags),
        }
    }

    fn src(&self) -> &str {
        &self.c.combined.text
    }

    fn module(&self) -> &Module {
        &self.c.module
    }

    /// `/// doc` lines, indented.
    fn doc(&self, doc: &Option<String>, indent: &str) -> String {
        doc.as_deref().map_or(String::new(), |d| d.lines().map(|l| format!("{indent}///{}{l}\n", if l.is_empty() { "" } else { " " })).collect())
    }

    /// The item's source without its body: attributes (except `@intrinsic`),
    /// signature, contracts. Library structs hide their private fields.
    fn header(&self, item: &Item) -> String {
        let src = self.src();
        let end = match &item.kind {
            ItemKind::Fn(f) => f.body.as_ref().map_or(item.span.hi, |b| b.span.lo),
            _ => item.span.hi,
        };
        let lo = item.attrs.iter().map(|a| a.span.lo).min().unwrap_or(item.span.lo).min(item.span.lo);
        // Lines holding private fields of a library struct.
        let hidden: Vec<u32> = match &item.kind {
            ItemKind::Struct(st) if item.origin.is_some() => st.fields.iter().filter(|f| f.vis == Vis::Private).map(|f| f.name.span.lo).collect(),
            _ => vec![],
        };
        let mut lines = vec![];
        let mut at = lo as usize;
        for line in src[lo as usize..end as usize].trim_end().split('\n') {
            let next = at + line.len() + 1;
            let private = hidden.iter().any(|&h| (at..next).contains(&(h as usize)));
            if !private && line.trim() != "@intrinsic" {
                lines.push(line.trim_end());
            }
            at = next;
        }
        // A struct whose fields are all hidden shows as `pub struct Name[T]`.
        if !hidden.is_empty() && lines.last().is_some_and(|l| l.trim() == "}") && lines.len() >= 2 && lines[lines.len() - 2].trim_end().ends_with('{') {
            lines.pop();
            let head = lines.pop().unwrap().trim_end().trim_end_matches('{').trim_end();
            lines.push(head);
        }
        lines.join("\n")
    }

    fn render(&self, item: &Item, indent: &str) -> String {
        let header = self.header(item);
        let mut out = self.doc(&item.doc, indent);
        for line in header.lines() {
            out.push_str(indent);
            out.push_str(line.strip_prefix(indent).unwrap_or(line));
            out.push('\n');
        }
        out
    }

    /// Methods of the impls whose target is named `ty`, grouped per impl.
    fn impls_of(&self, ty: &str, only_pub: bool, method: Option<&str>) -> String {
        let mut out = String::new();
        for item in &self.module().items {
            let ItemKind::Impl(im) = &item.kind else { continue };
            if type_head(&im.target) != Some(ty) {
                continue;
            }
            let src = self.src();
            let open = im.items.first().map_or(item.span.hi, |i| self.item_start(i));
            let head = src[item.span.lo as usize..open as usize].trim().trim_end_matches('{').trim_end();
            let methods: Vec<&Item> = im
                .items
                .iter()
                .filter(|m| matches!(&m.kind, ItemKind::Fn(f) if method.is_none_or(|n| f.name.name == n)))
                .filter(|m| !only_pub || m.vis != Vis::Private || im.trait_.is_some())
                .collect();
            if methods.is_empty() && (method.is_some() || im.trait_.is_none()) {
                continue;
            }
            if im.trait_.is_some() && method.is_none() {
                // Trait impls are summarized; the trait documents the methods.
                out.push_str(head);
                out.push_str(" { ... }\n");
                continue;
            }
            out.push_str(head);
            out.push_str(" {\n");
            for m in methods {
                out.push_str(&self.render(m, "    "));
            }
            out.push_str("}\n");
        }
        out
    }

    /// Where an item's text starts, including documentation and attributes.
    fn item_start(&self, item: &Item) -> u32 {
        let mut lo = item.attrs.iter().map(|a| a.span.lo).min().unwrap_or(item.span.lo).min(item.span.lo);
        if item.doc.is_some() {
            // Doc comments sit on the lines before; back up over them.
            let src = self.src().as_bytes();
            loop {
                let line_start = src[..lo as usize].iter().rposition(|&b| b == b'\n').map_or(0, |p| p + 1);
                let prev_start = if line_start == 0 { break } else { src[..line_start - 1].iter().rposition(|&b| b == b'\n').map_or(0, |p| p + 1) };
                if std::str::from_utf8(&src[prev_start..line_start]).is_ok_and(|l| l.trim_start().starts_with("///")) {
                    lo = prev_start as u32;
                } else {
                    break;
                }
            }
        }
        lo
    }

    fn find(&self, name: &str) -> Option<&Item> {
        self.module().items.iter().find(|i| item_name(i) == Some(name))
    }

    fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = self.module().items.iter().filter_map(item_name).map(str::to_string).collect();
        for item in &self.module().items {
            if let ItemKind::Impl(im) = &item.kind
                && let Some(t) = type_head(&im.target)
            {
                for m in &im.items {
                    if let ItemKind::Fn(f) = &m.kind {
                        out.push(format!("{t}.{}", f.name.name));
                    }
                }
            }
        }
        out
    }
}

fn item_name(item: &Item) -> Option<&str> {
    Some(match &item.kind {
        ItemKind::Fn(f) => &f.name.name,
        ItemKind::Struct(s) => &s.name.name,
        ItemKind::Enum(e) => &e.name.name,
        ItemKind::Trait(t) => &t.name.name,
        ItemKind::Const(c) => &c.name.name,
        ItemKind::TypeAlias(t) => &t.name.name,
        _ => return None,
    })
}

/// `List` for `List[T]`, `Shape` for `Shape`.
fn type_head(t: &Type) -> Option<&str> {
    match &t.kind {
        TypeKind::Path { path, .. } => path.last().map(|i| i.name.as_str()),
        _ => None,
    }
}

/// Names of the types a signature mentions.
fn sig_types(f: &FnDecl, out: &mut Vec<String>) {
    fn walk(t: &Type, out: &mut Vec<String>) {
        match &t.kind {
            TypeKind::Path { path, args } => {
                out.push(path.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join("."));
                for a in args {
                    if let crate::ast::TypeArg::Type(t) = a {
                        walk(t, out);
                    }
                }
            }
            TypeKind::Tuple(ts) => ts.iter().for_each(|t| walk(t, out)),
            TypeKind::Fn { params, ret, .. } => {
                params.iter().for_each(|t| walk(t, out));
                walk(ret, out);
            }
            TypeKind::Dyn(t) => walk(t, out),
            _ => {}
        }
    }
    for p in &f.params {
        if let Some(t) = &p.ty {
            walk(t, out);
        }
    }
    if let Some(t) = &f.ret {
        walk(t, out);
    }
}

// ------------------------------------------------------------ ctx

/// The context needed to use `symbol`: its signature and documentation, the
/// definitions of the types it mentions, and for a type, its methods.
pub fn ctx(p: &Project, symbol: &str) -> Result<String, String> {
    // `Type.method` or `module.item`.
    if let Some((ty, method)) = symbol.rsplit_once('.')
        && p.find(symbol).is_none()
    {
        let out = p.impls_of(ty, false, Some(method));
        if !out.is_empty() {
            return Ok(out);
        }
    }
    let Some(item) = p.find(symbol) else {
        let impls = p.impls_of(symbol, true, None);
        if !impls.is_empty() {
            return Ok(impls);
        }
        let names = p.names();
        let hint = crate::resolve::suggest(symbol, names.iter().map(String::as_str)).map_or(String::new(), |s| format!("; did you mean `{s}`?"));
        return Err(format!("no item named `{symbol}`{hint}"));
    };
    let mut out = p.render(item, "");
    match &item.kind {
        ItemKind::Fn(f) => {
            let mut tys = vec![];
            sig_types(f, &mut tys);
            tys.dedup();
            for t in tys {
                if let Some(def) = p.find(&t)
                    && matches!(def.kind, ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::TypeAlias(_))
                    && !std::ptr::eq(def, item)
                {
                    out.push('\n');
                    out.push_str(&p.render(def, ""));
                }
            }
        }
        ItemKind::Struct(_) | ItemKind::Enum(_) | ItemKind::Trait(_) => {
            let impls = p.impls_of(symbol, true, None);
            if !impls.is_empty() {
                out.push('\n');
                out.push_str(&impls);
            }
        }
        _ => {}
    }
    Ok(out)
}

// ------------------------------------------------------------ api

/// The public API of the user file, or of a library module (`std.fs`).
pub fn api(p: &Project, module: Option<&str>) -> String {
    let mut out = String::new();
    let mut types = vec![];
    for item in &p.module().items {
        let from = item.origin.as_deref();
        let wanted = match module {
            None => from.is_none(),
            Some(m) => from == Some(m),
        };
        if !wanted || item.vis == Vis::Private {
            continue;
        }
        if matches!(item.kind, ItemKind::Use(_) | ItemKind::Test(_) | ItemKind::Impl(_) | ItemKind::Extern(_)) {
            continue;
        }
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(&p.render(item, ""));
        if let ItemKind::Struct(_) | ItemKind::Enum(_) = &item.kind {
            types.push(item_name(item).unwrap().to_string());
        }
    }
    // Methods: of this module's types, and for `core`, of the built-in types.
    let mut heads: Vec<String> = types;
    if module == Some("core") {
        for item in &p.module().items {
            if let ItemKind::Impl(im) = &item.kind
                && item.origin.as_deref() == Some("core")
                && let Some(t) = type_head(&im.target)
                && !heads.iter().any(|h| h == t)
            {
                heads.push(t.to_string());
            }
        }
    }
    for t in heads {
        let impls = p.impls_of(&t, true, None);
        if !impls.is_empty() {
            out.push('\n');
            out.push_str(&impls);
        }
    }
    out
}

// ------------------------------------------------------------ query

/// Byte offset of 1-based `line` and `col` (in characters).
pub fn offset(file: &SourceFile, line: u32, col: u32) -> Option<u32> {
    let start: usize = file.text.split_inclusive('\n').take(line.checked_sub(1)? as usize).map(str::len).sum();
    let rest = file.text.get(start..)?;
    let line_text = rest.split('\n').next()?;
    let byte = line_text.char_indices().nth(col.checked_sub(1)? as usize).map_or(line_text.len(), |(i, _)| i);
    Some((start + byte) as u32)
}

/// Type of the innermost expression or binding at `pos`.
pub fn type_at(p: &Project, pos: u32) -> Option<(String, Span)> {
    let tr = &p.c.tr;
    let mut best: Option<(Span, crate::types::TyId)> = None;
    let mut consider = |s: Span, t| {
        if s.lo <= pos && pos < s.hi.max(s.lo + 1) && s.hi <= p.user_len && best.is_none_or(|(b, _)| s.len() < b.len()) {
            best = Some((s, t));
        }
    };
    for (&(lo, hi), &t) in &tr.expr_types {
        consider(Span::new(lo, hi), t);
    }
    for (i, l) in p.c.res.locals.iter().enumerate() {
        if let Some(&t) = tr.local_types.get(i) {
            consider(l.span, t);
        }
    }
    best.map(|(s, t)| (p.c.cx.show(t), s))
}

/// Uses of a function or method: `name` or `Type.method`.
pub fn callers(p: &Project, name: &str) -> Vec<Span> {
    let module = p.module();
    let mut out: Vec<Span> = vec![];
    let (ty, method) = match name.rsplit_once('.') {
        Some((t, m)) if p.find(name).is_none() => (Some(t), m),
        _ => (None, name),
    };
    if ty.is_none()
        && let Some(i) = module.items.iter().position(|it| item_name(it) == Some(name))
    {
        for (&at, def) in &p.c.res.uses {
            if *def == Def::Item(i as u32) && at < p.user_len {
                let len = name.rsplit('.').next().unwrap().len() as u32;
                out.push(Span::new(at, at + len));
            }
        }
    }
    for (&(lo, hi), target) in &p.c.tr.method_targets {
        let _ = lo;
        if target.name == method && lo < p.user_len {
            let owner = match &target.origin {
                crate::typeck::MethodOrigin::Impl(i) => match &module.items[p.c.cx.impls[*i].item as usize].kind {
                    ItemKind::Impl(im) => type_head(&im.target).map(str::to_string),
                    _ => None,
                },
                crate::typeck::MethodOrigin::Trait(t) => Some(t.clone()),
            };
            if ty.is_none_or(|t| owner.as_deref() == Some(t)) {
                // The span covers `recv.method`; point at the method name.
                out.push(Span::new(hi - method.len() as u32, hi));
            }
        }
    }
    out.sort_by_key(|s| s.lo);
    out.dedup();
    out
}

// ------------------------------------------------------------ editor queries

/// The name of an item and where it is written.
fn name_span(item: &Item) -> Option<Span> {
    Some(match &item.kind {
        ItemKind::Fn(f) => f.name.span,
        ItemKind::Struct(s) => s.name.span,
        ItemKind::Enum(e) => e.name.span,
        ItemKind::Trait(t) => t.name.span,
        ItemKind::Const(c) => c.name.span,
        ItemKind::TypeAlias(t) => t.name.span,
        _ => return None,
    })
}

/// An entry of a document's outline.
pub struct Symbol {
    pub name: String,
    /// LSP `SymbolKind`.
    pub kind: u8,
    pub range: Span,
    pub selection: Span,
    pub children: Vec<Symbol>,
}

/// A name offered by completion.
pub struct Completion {
    pub label: String,
    /// LSP `CompletionItemKind`.
    pub kind: u8,
    pub detail: String,
}

/// The identifier containing byte `at`, or ending there.
pub fn word_at(text: &str, at: usize) -> Option<(usize, usize)> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let at = at.min(text.len());
    let mut lo = at;
    while let Some(c) = text[..lo].chars().next_back().filter(|&c| is_word(c)) {
        lo -= c.len_utf8();
    }
    let mut hi = at;
    while let Some(c) = text[hi..].chars().next().filter(|&c| is_word(c)) {
        hi += c.len_utf8();
    }
    (hi > lo).then_some((lo, hi))
}

impl Project {
    fn user_item(&self, item: &Item) -> bool {
        item.origin.is_none() && item.span.lo < self.user_len
    }

    /// Where the name at byte `at` of the user file is defined, if in the file.
    pub fn definition(&self, text: &str, at: usize) -> Option<Span> {
        let (lo, hi) = word_at(text, at)?;
        let module = self.module();
        let span = match self.c.res.uses.get(&(lo as u32)) {
            Some(Def::Item(i)) => {
                let item = &module.items[*i as usize];
                match &item.kind {
                    // A foreign declaration: the function inside the block.
                    ItemKind::Extern(e) => e
                        .items
                        .iter()
                        .find_map(|f| match &f.kind {
                            ItemKind::Fn(d) if d.name.name == text[lo..hi] => Some(d.name.span),
                            _ => None,
                        })
                        .unwrap_or(item.span),
                    _ => name_span(item).unwrap_or(item.span),
                }
            }
            Some(Def::Local(l)) => self.c.res.locals[*l as usize].span,
            Some(Def::Import(i)) => module.items[*i as usize].span,
            _ => self.method_definition(&text[lo..hi], hi as u32)?,
        };
        (span.hi <= self.user_len).then_some(span)
    }

    /// The method named `name` called at a call ending at `end`.
    fn method_definition(&self, name: &str, end: u32) -> Option<Span> {
        let (_, target) = self.c.tr.method_targets.iter().find(|((_, hi), t)| *hi == end && t.name == name)?;
        let module = self.module();
        match &target.origin {
            crate::typeck::MethodOrigin::Impl(i) => {
                let ItemKind::Impl(im) = &module.items[self.c.cx.impls[*i].item as usize].kind else { return None };
                im.items.iter().find_map(|m| match &m.kind {
                    ItemKind::Fn(f) if f.name.name == name => Some(f.name.span),
                    _ => None,
                })
            }
            crate::typeck::MethodOrigin::Trait(tr) => {
                let item = module.items.iter().find(|i| matches!(&i.kind, ItemKind::Trait(t) if t.name.name == *tr))?;
                let ItemKind::Trait(t) = &item.kind else { return None };
                t.items.iter().find_map(|m| match &m.kind {
                    ItemKind::Fn(f) if f.name.name == name => Some(f.name.span),
                    _ => None,
                })
            }
        }
    }

    /// The outline of the user file: items, with fields, variants and methods inside.
    pub fn symbols(&self) -> Vec<Symbol> {
        let mut out = vec![];
        for item in self.module().items.iter().filter(|i| self.user_item(i)) {
            let leaf = |name: &str, kind: u8, range: Span, selection: Span| Symbol { name: name.into(), kind, range, selection, children: vec![] };
            let sym = match &item.kind {
                ItemKind::Fn(f) => leaf(&f.name.name, 12, item.span, f.name.span),
                ItemKind::Const(c) => leaf(&c.name.name, 14, item.span, c.name.span),
                ItemKind::TypeAlias(t) => leaf(&t.name.name, 5, item.span, t.name.span),
                ItemKind::Struct(s) => {
                    let mut sym = leaf(&s.name.name, 23, item.span, s.name.span);
                    sym.children = s.fields.iter().map(|f| leaf(&f.name.name, 8, f.name.span.to(f.ty.span), f.name.span)).collect();
                    sym
                }
                ItemKind::Enum(e) => {
                    let mut sym = leaf(&e.name.name, 10, item.span, e.name.span);
                    sym.children = e.variants.iter().map(|v| leaf(&v.name.name, 22, v.name.span, v.name.span)).collect();
                    sym
                }
                ItemKind::Trait(t) => {
                    let mut sym = leaf(&t.name.name, 11, item.span, t.name.span);
                    sym.children = methods(&t.items);
                    sym
                }
                ItemKind::Impl(im) => {
                    let target = type_head(&im.target).unwrap_or("?");
                    let name = match im.trait_.as_ref().and_then(type_head) {
                        Some(tr) => format!("impl {tr} for {target}"),
                        None => format!("impl {target}"),
                    };
                    let mut sym = leaf(&name, 5, item.span, im.target.span);
                    sym.children = methods(&im.items);
                    sym
                }
                ItemKind::Test(t) => leaf(&format!("{} \"{}\"", if t.is_prop { "prop" } else { "test" }, t.name), 12, item.span, item.span),
                ItemKind::Extern(e) => {
                    let mut sym = leaf("extern", 3, item.span, item.span);
                    sym.children = methods(&e.items);
                    sym
                }
                ItemKind::Use(_) => continue,
            };
            out.push(sym);
        }
        out
    }

    /// Methods and associated functions of the type named `head`, with their signatures.
    pub fn methods_of(&self, head: &str) -> Vec<Completion> {
        let mut out: Vec<Completion> = vec![];
        for item in &self.module().items {
            let ItemKind::Impl(im) = &item.kind else { continue };
            if type_head(&im.target) != Some(head) {
                continue;
            }
            for m in &im.items {
                let ItemKind::Fn(f) = &m.kind else { continue };
                if m.vis == Vis::Private && im.trait_.is_none() && item.origin.is_some() {
                    continue;
                }
                if out.iter().any(|c| c.label == f.name.name) {
                    continue;
                }
                let is_method = f.params.first().is_some_and(|p| p.name.name == "self");
                out.push(Completion { label: f.name.name.clone(), kind: if is_method { 2 } else { 3 }, detail: signature(self.src(), m) });
            }
        }
        out
    }

    /// Fields of the struct named `name`.
    pub fn fields_of(&self, name: &str) -> Vec<Completion> {
        let Some(id) = self.c.cx.adt_by_name.get(name) else { return vec![] };
        match &self.c.cx.adt(*id).kind {
            crate::types::AdtKind::Struct(fs) => fs.iter().map(|f| Completion { label: f.name.clone(), kind: 5, detail: self.c.cx.show(f.ty) }).collect(),
            _ => vec![],
        }
    }

    /// Variants and associated functions of the user or library type `name`.
    pub fn type_members(&self, name: &str) -> Vec<Completion> {
        let mut out: Vec<Completion> = self.methods_of(name).into_iter().filter(|c| c.kind == 3).collect();
        if let Some(id) = self.c.cx.adt_by_name.get(name)
            && let crate::types::AdtKind::Enum(vs) = &self.c.cx.adt(*id).kind
        {
            out.extend(vs.iter().map(|v| Completion { label: v.name.clone(), kind: 20, detail: String::new() }));
        }
        out
    }

    /// Public members of a library module: `fs.read_text`, `math.PI`.
    pub fn module_members(&self, module: &str) -> Vec<Completion> {
        let prefix = format!("{module}.");
        self.module()
            .items
            .iter()
            .filter(|i| i.origin.as_deref() == Some(module) && i.vis != Vis::Private)
            .filter_map(|item| {
                let (name, kind) = match &item.kind {
                    ItemKind::Fn(f) => (&f.name.name, 3),
                    ItemKind::Const(c) => (&c.name.name, 21),
                    ItemKind::Struct(s) => (&s.name.name, 7),
                    ItemKind::Enum(e) => (&e.name.name, 13),
                    _ => return None,
                };
                Some(Completion { label: name.strip_prefix(&prefix)?.to_string(), kind, detail: signature(self.src(), item) })
            })
            .collect()
    }

    /// Names usable at byte `at`: the file's items, imports, prelude names, and
    /// the locals of the function around `at`.
    pub fn names_in_scope(&self, at: u32) -> Vec<Completion> {
        let mut out = vec![];
        for item in &self.module().items {
            if let ItemKind::Use(u) = &item.kind
                && self.user_item(item)
                && let Some(alias) = u.alias.as_ref().or(u.path.last())
            {
                out.push(Completion { label: alias.name.clone(), kind: 9, detail: u.path.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(".") });
            }
            if !self.user_item(item) {
                continue;
            }
            let (name, kind) = match &item.kind {
                ItemKind::Fn(f) => (&f.name.name, 3),
                ItemKind::Struct(s) => (&s.name.name, 7),
                ItemKind::Enum(e) => (&e.name.name, 13),
                ItemKind::Trait(t) => (&t.name.name, 8),
                ItemKind::Const(c) => (&c.name.name, 21),
                ItemKind::TypeAlias(t) => (&t.name.name, 7),
                _ => continue,
            };
            out.push(Completion { label: name.clone(), kind, detail: signature(self.src(), item) });
        }
        for name in ["some", "none", "ok", "err", "panic", "todo"] {
            out.push(Completion { label: name.into(), kind: 3, detail: "prelude".into() });
        }
        // Locals of the function containing `at`.
        let around = self.module().items.iter().find(|i| self.user_item(i) && i.span.lo <= at && at <= i.span.hi);
        if let Some(item) = around {
            for (i, l) in self.c.res.locals.iter().enumerate() {
                if l.span.lo >= item.span.lo && l.span.hi <= at && !l.name.starts_with('_') {
                    let detail = self.c.tr.local_types.get(i).map(|&t| self.c.cx.show(t)).unwrap_or_default();
                    out.push(Completion { label: l.name.clone(), kind: 6, detail });
                }
            }
        }
        out
    }

    /// Whether `name` is a module imported by the user file (possibly under an alias).
    pub fn is_module(&self, name: &str) -> Option<String> {
        crate::stdlib::module_of(self.module(), name).map(str::to_string)
    }
}

/// Methods and functions among `items`, as outline entries.
fn methods(items: &[Item]) -> Vec<Symbol> {
    items
        .iter()
        .filter_map(|m| match &m.kind {
            ItemKind::Fn(f) => Some(Symbol { name: f.name.name.clone(), kind: 6, range: m.span, selection: f.name.span, children: vec![] }),
            _ => None,
        })
        .collect()
}

/// The first line of an item's header: `pub fn name(params) -> Ret !effects`.
fn signature(src: &str, item: &Item) -> String {
    let end = match &item.kind {
        ItemKind::Fn(f) => f.body.as_ref().map_or(item.span.hi, |b| b.span.lo),
        ItemKind::Struct(s) => s.name.span.hi,
        ItemKind::Enum(e) => e.name.span.hi,
        _ => item.span.hi,
    };
    let text = &src[item.span.lo as usize..(end as usize).max(item.span.lo as usize)];
    text.lines().next().unwrap_or("").trim().trim_end_matches('{').trim().to_string()
}
