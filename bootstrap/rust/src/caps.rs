//! Capabilities of dependencies.
//!
//! A package performs only the effects its dependents grant it in `[deps]`
//! (`panic` is always allowed). Every function states its effects in its
//! signature and the effect checker holds the body to them, so reading the
//! declared effects of a dependency's functions bounds everything it can do.

use crate::ast::*;
use crate::diag::Diag;
use crate::source::SourceFile;

pub fn check(module: &Module, file: &SourceFile, diags: &mut Vec<Diag>) {
    let root = file.package.as_deref().unwrap_or("");
    for item in &module.items {
        if item.from_std() {
            continue;
        }
        let Some(id) = &item.origin else { continue };
        let package = id.split('.').next().unwrap_or(id);
        if package == root {
            continue;
        }
        let granted: &[String] = file.graph.iter().find(|p| p.name == package).map_or(&[], |p| &p.caps);
        walk(item, package, granted, diags);
    }
}

fn walk(item: &Item, package: &str, granted: &[String], diags: &mut Vec<Diag>) {
    match &item.kind {
        ItemKind::Fn(f) => {
            for e in &f.effects {
                if e.name != "panic" && !granted.contains(&e.name) {
                    diags.push(denied(package, &e.name, e.span));
                }
            }
        }
        ItemKind::Impl(i) => i.items.iter().for_each(|x| walk(x, package, granted, diags)),
        ItemKind::Trait(t) => t.items.iter().for_each(|x| walk(x, package, granted, diags)),
        ItemKind::Extern(_) => {
            for e in ["ffi", "unsafe"] {
                if !granted.iter().any(|g| g == e) {
                    diags.push(denied(package, e, item.span));
                }
            }
        }
        _ => {}
    }
}

fn denied(package: &str, effect: &str, at: crate::source::Span) -> Diag {
    Diag::error("E0214", at, format!("package `{package}` is not granted the capability `{effect}`"))
        .note(format!("grant it where the package is declared: `{package} = {{ path = \"..\", caps = [\"{effect}\"] }}` in [deps]"))
}
