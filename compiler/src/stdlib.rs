//! The standard library: Siqod source compiled into the toolchain.
//!
//! `core` is always part of a program; other modules join when a file says
//! `use std.<name>`. Their items are merged into the program under qualified
//! names (`io.print`), so the rest of the compiler sees one module.

use crate::ast::{ItemKind, Module};
use crate::diag::Diag;
use crate::source::SourceFile;

pub const MODULES: &[(&str, &str)] = &[
    ("core", include_str!("../std/core.sq")),
    ("io", include_str!("../std/io.sq")),
    ("math", include_str!("../std/math.sq")),
    ("fs", include_str!("../std/fs.sq")),
    ("env", include_str!("../std/env.sq")),
];

pub fn source(name: &str) -> Option<&'static str> {
    MODULES.iter().find(|(n, _)| *n == name).map(|(_, s)| *s)
}

/// Standard modules named by `use std.<name>` in `module`, plus `core`.
fn wanted(module: &Module) -> Vec<&'static str> {
    let mut out = vec!["core"];
    for item in &module.items {
        if let ItemKind::Use(u) = &item.kind
            && u.path.len() >= 2
            && u.path[0].name == "std"
            && let Some((name, _)) = MODULES.iter().find(|(n, _)| *n == u.path[1].name)
            && !out.contains(name)
        {
            out.push(name);
        }
    }
    out
}

/// Append the standard modules `module` needs. The returned source file holds
/// the user text followed by the library text, so spans never collide; every
/// library span is at or beyond `file.text.len()`.
pub fn link(file: &SourceFile, module: &mut Module) -> SourceFile {
    let mods = wanted(module);
    let mut text = file.text.clone();
    let mut ranges = vec![];
    for name in &mods {
        text.push('\n');
        let lo = text.len();
        text.push_str(source(name).unwrap());
        ranges.push((*name, lo, text.len()));
    }
    let combined = SourceFile::new(file.name.clone(), text);
    for (name, lo, hi) in ranges {
        let mut diags: Vec<Diag> = vec![];
        let m = crate::parser::parse_range(&combined, lo, hi, &mut diags);
        debug_assert!(diags.is_empty(), "std.{name}: {}", crate::diag::render_human(&diags, &combined));
        for mut item in m.items {
            if name != "core" {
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
    }
    combined
}
