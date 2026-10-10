//! Loading a package program: the file it starts from and the modules it imports.
//!
//! Imports are followed from the starting file: `use pkg.net.http` is the file
//! `src/net/http.sq`. A missing file is left for the compiler to report where
//! it is imported.

use std::collections::{HashSet, VecDeque};
use std::path::Path;

use crate::manifest::Package;
use crate::source::SourceFile;

/// The module paths a file imports: `use pkg.net.http` gives `["net", "http"]`.
fn imports(text: &str) -> Vec<Vec<String>> {
    let file = SourceFile::new("scan.sq", text);
    let mut ignored = vec![];
    let module = crate::parser::parse(&file, &mut ignored);
    module
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            crate::ast::ItemKind::Use(u) if u.path.len() >= 2 && u.path[0].name == "pkg" => Some(u.path[1..].iter().map(|p| p.name.clone()).collect()),
            _ => None,
        })
        .collect()
}

/// The program starting at `root_name`, whose text is `root_text`, in `package`.
pub fn load(package: &Package, root_name: &str, root_text: &str) -> SourceFile {
    let src = package.root.join("src");
    let mut modules: Vec<(String, String, String)> = vec![];
    let mut seen = HashSet::new();
    let mut queue: VecDeque<Vec<String>> = imports(root_text).into();
    while let Some(path) = queue.pop_front() {
        let id = format!("{}.{}", package.manifest.name, path.join("."));
        if !seen.insert(id.clone()) {
            continue;
        }
        let mut file = src.clone();
        path.iter().for_each(|p| file.push(p));
        file.set_extension("sq");
        let Ok(body) = std::fs::read_to_string(&file) else { continue };
        queue.extend(imports(&body));
        modules.push((display(&package.root, &file), id, body));
    }
    SourceFile::program(&package.manifest.name, root_name, root_text, modules)
}

/// A path relative to the package root, with `/` separators.
fn display(root: &Path, file: &Path) -> String {
    file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace('\\', "/")
}
