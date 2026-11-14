//! The standard library: Siqod source compiled into the toolchain.
//!
//! `core` is always part of a program; other modules join when a file says
//! `use std.<name>`. Their items are merged into the program under qualified
//! names (`io.print`), so the rest of the compiler sees one module.

use crate::ast::{Ident, Item, ItemKind, Module, UseDecl, Vis};
use crate::diag::Diag;
use crate::source::{SourceFile, Span};

pub const MODULES: &[(&str, &str)] = &[
    ("core", include_str!("../std/core.sq")),
    ("io", include_str!("../std/io.sq")),
    ("math", include_str!("../std/math.sq")),
    ("fs", include_str!("../std/fs.sq")),
    ("env", include_str!("../std/env.sq")),
    ("time", include_str!("../std/time.sq")),
    ("json", include_str!("../std/json.sq")),
    ("task", include_str!("../std/task.sq")),
    ("net", include_str!("../std/net.sq")),
    ("url", include_str!("../std/url.sq")),
    ("http", include_str!("../std/http.sq")),
    ("base64", include_str!("../std/base64.sq")),
    ("hash", include_str!("../std/hash.sq")),
    ("compress", include_str!("../std/compress.sq")),
    ("crypto", include_str!("../std/crypto.sq")),
    ("tls", include_str!("../std/tls.sq")),
    ("template", include_str!("../std/template.sq")),
    ("csv", include_str!("../std/csv.sq")),
    ("regex", include_str!("../std/regex.sq")),
    ("date", include_str!("../std/date.sq")),
    ("cli", include_str!("../std/cli.sq")),
    ("log", include_str!("../std/log.sq")),
    ("simd", include_str!("../std/simd.sq")),
    ("prelude", include_str!("../std/prelude.sq")),
];

pub fn source(name: &str) -> Option<&'static str> {
    MODULES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// Whether `word` occurs in `text` as a name followed by `follow` (`.` or `(`) and
/// not as a member (`x.print(`) or part of a longer name (a range end, `0..min(`, is a name).
fn mentions(text: &str, word: &str, follow: char) -> bool {
    let bytes = text.as_bytes();
    let mut from = 0;
    while let Some(i) = text[from..].find(word) {
        let at = from + i;
        let end = at + word.len();
        let before = if at == 0 { b' ' } else { bytes[at - 1] };
        let name_char = |b: u8| b.is_ascii_alphanumeric() || b == b'_' || b == b'.';
        // `a..min(b, c)`: after a range operator the name stands alone.
        let range_end = before == b'.' && at >= 2 && bytes[at - 2] == b'.';
        if (!name_char(before) || range_end) && text[end..].starts_with(follow) {
            return true;
        }
        from = end;
    }
    false
}

/// The functions of the prelude a program calls by name (`print(`, `min(`) and does not define itself.
fn prelude_names(module: &Module, text: &str) -> Vec<&'static str> {
    // Functions the program declares itself, including `extern` ones (`pow` of the C library).
    let defined = |n: &str| {
        module.items.iter().any(|i| match &i.kind {
            ItemKind::Fn(f) => f.name.name == n,
            ItemKind::Extern(b) => b.items.iter().any(|e| matches!(&e.kind, ItemKind::Fn(f) if f.name.name == n)),
            _ => false,
        })
    };
    PRELUDE.iter().copied().filter(|n| mentions(text, n, '(') && !defined(n)).collect()
}

/// The functions `std/prelude.sq` defines.
const PRELUDE: &[&str] = &["print", "args", "arg", "min", "max", "abs", "gcd", "pow"];

/// Standard modules named by `use std.<name>` in `module`, plus `core`, plus the
/// ones a program reaches without importing: `io.` and `env.` members, and the
/// prelude's functions (`print(`, `args(`, `min(`, ... unless the program defines one of that name).
fn wanted(module: &Module, text: &str) -> Vec<&'static str> {
    let mut out = vec!["core"];
    let add = |name: &'static str, out: &mut Vec<&'static str>| {
        if !out.contains(&name) {
            out.push(name);
        }
    };
    for item in &module.items {
        if let ItemKind::Use(u) = &item.kind
            && u.path.len() >= 2
            && u.path[0].name == "std"
            && let Some((name, _)) = MODULES.iter().find(|(n, _)| *n == u.path[1].name)
        {
            add(name, &mut out);
        }
    }
    let used = prelude_names(module, text);
    if !used.is_empty() {
        add("prelude", &mut out);
    }
    if used.contains(&"print") || mentions(text, "io", '.') {
        add("io", &mut out);
    }
    if used.contains(&"args") || used.contains(&"arg") || mentions(text, "env", '.') {
        add("env", &mut out);
    }
    if mentions(text, "math", '.') {
        add("math", &mut out);
    }
    // The methods of the SIMD vector types written in Siqod, for a program that names one.
    if crate::types::VECTORS.iter().any(|v| text.contains(v.0)) {
        add("simd", &mut out);
    }
    // Modules the linked ones build on, after them.
    let mut i = 0;
    while i < out.len() {
        if let Some((_, deps)) = DEPS.iter().find(|(m, _)| *m == out[i]) {
            for d in *deps {
                add(d, &mut out);
            }
        }
        i += 1;
    }
    out
}

/// The first line of the program `siq test std.<name>` runs: the library module whose tests it keeps.
const TEST_MARK: &str = "// siq test std.";

/// The program whose tests are those of the library module `name` (`siq test std.name`), or `None`
/// when there is no such module.
pub fn test_program(name: &str) -> Option<SourceFile> {
    if name == "core" || name == "prelude" {
        return None;
    }
    source(name)?;
    Some(SourceFile::new(format!("std.{name}"), format!("{TEST_MARK}{name}\nuse std.{name}\n")))
}

/// The library module whose tests the program keeps (see `test_program`).
fn tested_module(text: &str) -> Option<&str> {
    text.strip_prefix(TEST_MARK)?.split('\n').next()
}

/// Library modules written on top of other library modules.
const DEPS: &[(&str, &[&str])] = &[("http", &["net", "url", "tls"]), ("tls", &["net", "crypto", "base64"]), ("net", &["task"]), ("date", &["time"]), ("compress", &["hash"]), ("template", &["json"]), ("log", &["io", "env", "time", "date"])];

/// Append the standard modules `module` needs. The returned source file holds
/// the user text followed by the library text, so spans never collide; every
/// library span is at or beyond `file.text.len()`.
/// A syntax error in a library module is reported (`E0217`) into `diags`.
pub fn link(file: &SourceFile, module: &mut Module, out: &mut Vec<Diag>) -> SourceFile {
    link_with(file, module, out, &|name| source(name).unwrap().to_string())
}

/// `link` with the text of each module from `text_of` (a test breaks one).
fn link_with(file: &SourceFile, module: &mut Module, out: &mut Vec<Diag>, text_of: &dyn Fn(&str) -> String) -> SourceFile {
    let mods = wanted(module, &file.text);
    let tested = tested_module(&file.text);
    let used = prelude_names(module, &file.text);
    // `io.` and `env.` need no `use`: the program gets the import the file left out.
    for name in ["io", "env", "math"] {
        let imported = module.items.iter().any(|i| matches!(&i.kind, ItemKind::Use(u) if u.path.len() == 2 && u.path[0].name == "std" && u.path[1].name == name));
        if !imported && mentions(&file.text, name, '.') {
            let at = Span::new(0, 0);
            let ident = |n: &str| Ident { name: n.to_string(), span: at };
            module.items.push(Item {
                doc: None,
                attrs: vec![],
                vis: Vis::Private,
                kind: ItemKind::Use(UseDecl { path: vec![ident("std"), ident(name)], alias: None }),
                span: at,
                origin: None,
            });
        }
    }
    let mut text = file.text.clone();
    let mut ranges = vec![];
    for name in &mods {
        text.push('\n');
        let lo = text.len();
        text.push_str(&text_of(name));
        ranges.push((*name, lo, text.len()));
    }
    let combined = SourceFile::new(file.name.clone(), text);
    for (name, lo, hi) in ranges {
        let mut diags: Vec<Diag> = vec![];
        let m = crate::parser::parse_range(&combined, lo, hi, &mut diags);
        for d in diags.iter().filter(|d| d.severity == crate::diag::Severity::Error) {
            out.push(lib_error(name, &combined.text[lo..hi], d, lo));
        }
        for mut item in m.items {
            // Only the prelude functions the program calls join it.
            if name == "prelude" && matches!(&item.kind, ItemKind::Fn(f) if !used.contains(&f.name.name.as_str())) {
                continue;
            }
            // The tests of a library module run only in the program `test_program` makes for it.
            if matches!(item.kind, ItemKind::Test(_)) && tested != Some(name) {
                continue;
            }
            if name != "core" && name != "prelude" {
                let qualify = |n: &mut String| *n = format!("{name}.{n}");
                match &mut item.kind {
                    ItemKind::Fn(f) => qualify(&mut f.name.name),
                    ItemKind::Const(c) => qualify(&mut c.name.name),
                    ItemKind::Struct(s) => qualify(&mut s.name.name),
                    ItemKind::Enum(e) => qualify(&mut e.name.name),
                    _ => {}
                }
            }
            item.origin = Some(name.to_string());
            module.items.push(item);
        }
        // Library code names every module by its own name, whatever the user's aliases.
        if name != "core" && name != "prelude" {
            let at = Span::new(lo as u32, lo as u32);
            let ident = |n: &str| Ident { name: n.to_string(), span: at };
            module.items.push(Item {
                doc: None,
                attrs: vec![],
                vis: Vis::Private,
                kind: ItemKind::Use(UseDecl { path: vec![ident("std"), ident(name)], alias: None }),
                span: at,
                origin: Some(name.to_string()),
            });
        }
    }
    combined
}

/// A finding inside the library module `name` (whose text `text` starts at byte `lo` of the text
/// `d` was found in) as an error of the program: the library ships with the compiler, so it is a
/// bug there, and code built on a library that does not check would be wrong.
pub fn lib_error(name: &str, text: &str, d: &Diag, lo: usize) -> Diag {
    let pos = (d.span.lo as usize).saturating_sub(lo).min(text.len());
    let before = &text.as_bytes()[..pos];
    let line = before.iter().filter(|&&b| b == b'\n').count() + 1;
    let start = before.iter().rposition(|&b| b == b'\n').map_or(0, |i| i + 1);
    let col = before[start..].iter().filter(|&&b| b & 0xC0 != 0x80).count() + 1;
    Diag::error("E0217", Span::new(0, 0), format!("the standard library does not compile: {name}.sq:{line}:{col}: {} ({})", d.msg, d.code))
        .note("this is a bug in the library, not in the program")
}

/// The library module holding byte `pos` of a text `link` combined (user text of `user_len`
/// bytes, then each module after a line break), with the offset where it starts.
pub fn module_at(text: &str, user_len: usize, pos: usize) -> Option<(&'static str, usize, usize)> {
    let mut at = user_len;
    while at < text.len() {
        at += 1;
        let (name, src) = MODULES.iter().find(|(_, src)| text[at..].starts_with(src))?;
        if pos < at + src.len() {
            return Some((name, at, at + src.len()));
        }
        at += src.len();
    }
    None
}

/// The module an import names: a library module (`use std.fs`) or a module of
/// the package (`use pkg.net.http`, written with the package name by then).
pub fn use_module(module: &Module, u: &crate::ast::UseDecl) -> Option<String> {
    if u.path.len() == 2 && u.path[0].name == "std" {
        return source(&u.path[1].name).map(|_| u.path[1].name.clone());
    }
    let id = u.path.iter().map(|p| p.name.as_str()).collect::<Vec<_>>().join(".");
    module.items.iter().any(|i| i.origin.as_deref() == Some(id.as_str())).then_some(id)
}

/// The module that `name` stands for in a `name.item` path: a module imported
/// anywhere in the program, under its own name or an alias.
pub fn module_of(module: &Module, name: &str) -> Option<String> {
    module.items.iter().find_map(|item| match &item.kind {
        ItemKind::Use(u) if u.alias.as_ref().or(u.path.last()).is_some_and(|a| a.name == name) => use_module(module, u),
        _ => None,
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn library_syntax_errors_are_reported() {
        let file = SourceFile::new("t.sq", "use std.csv\nfn main() {}\n");
        let mut diags = vec![];
        let mut module = crate::parser::parse(&file, &mut diags);
        let broken = |name: &str| {
            let text = super::source(name).unwrap().to_string();
            if name == "csv" { text.replacen("pub fn ", "pub fn (", 1) } else { text }
        };
        super::link_with(&file, &mut module, &mut diags, &broken);
        assert!(!diags.is_empty());
        assert!(diags.iter().all(|d| d.code == "E0217" && d.span.lo == 0), "{diags:?}");
        assert!(diags[0].msg.starts_with("the standard library does not compile: csv.sq:"), "{}", diags[0].msg);
    }
    use crate::source::SourceFile;
}
