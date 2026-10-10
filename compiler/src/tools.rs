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
