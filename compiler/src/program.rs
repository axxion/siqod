//! Loading a package program: the file it starts from and the modules it imports.
//!
//! Imports are followed from the starting file: `use pkg.net.http` is the file
//! `src/net/http.sq` of the same package, and `use http.client` the file
//! `src/client.sq` of the dependency `http` (`use http` alone is its `src/lib.sq`).
//! A missing file is left for the compiler to report where it is imported.

use std::collections::{HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};

use crate::manifest::{Package, Resolved};
use crate::source::{PackageInfo, SourceFile};

/// Every `use` path of a file.
fn imports(text: &str) -> Vec<Vec<String>> {
    let file = SourceFile::new("scan.sq", text);
    let mut ignored = vec![];
    let module = crate::parser::parse(&file, &mut ignored);
    module
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            crate::ast::ItemKind::Use(u) => Some(u.path.iter().map(|p| p.name.clone()).collect()),
            _ => None,
        })
        .collect()
}

/// The file a module path names inside a package.
pub fn module_file(root: &Path, path: &[String]) -> PathBuf {
    let mut file = root.join("src");
    path.iter().for_each(|p| file.push(p));
    file.set_extension("sq");
    file
}

/// The module id an import path of package `from` names: `(package, path inside it)`.
pub fn target(from: &str, deps: &[String], path: &[String]) -> Option<(String, Vec<String>)> {
    let first = path.first()?;
    if first == "pkg" {
        return (path.len() > 1).then(|| (from.to_string(), path[1..].to_vec()));
    }
    if deps.contains(first) {
        let rest = if path.len() > 1 { path[1..].to_vec() } else { vec!["lib".to_string()] };
        return Some((first.clone(), rest));
    }
    None
}

/// The program starting at `root_name`, whose text is `root_text`, in `package` with `deps`.
pub fn load(package: &Package, deps: &[Resolved], root_name: &str, root_text: &str) -> SourceFile {
    let root = &package.manifest;
    let mut info: HashMap<String, (PathBuf, Vec<String>)> = HashMap::new();
    info.insert(root.name.clone(), (package.root.clone(), root.deps.iter().map(|d| d.name.clone()).collect()));
    for r in deps {
        info.insert(r.package.manifest.name.clone(), (r.package.root.clone(), r.package.manifest.deps.iter().map(|d| d.name.clone()).collect()));
    }
    let mut graph: Vec<PackageInfo> = deps
        .iter()
        .map(|r| PackageInfo { name: r.package.manifest.name.clone(), deps: info[&r.package.manifest.name].1.clone(), caps: r.caps.clone() })
        .collect();
    graph.insert(0, PackageInfo { name: root.name.clone(), deps: info[&root.name].1.clone(), caps: vec![] });

    let mut modules: Vec<(String, String, String)> = vec![];
    let mut seen = HashSet::new();
    let mut queue: VecDeque<(String, Vec<String>)> = VecDeque::new();
    let enqueue = |from: &str, text: &str, queue: &mut VecDeque<(String, Vec<String>)>| {
        let deps = &info[from].1;
        queue.extend(imports(text).iter().filter_map(|p| target(from, deps, p)));
    };
    enqueue(&root.name, root_text, &mut queue);
    while let Some((pkg, path)) = queue.pop_front() {
        let id = format!("{pkg}.{}", path.join("."));
        if !seen.insert(id.clone()) {
            continue;
        }
        let dir = &info[&pkg].0;
        let file = module_file(dir, &path);
        let Ok(body) = std::fs::read_to_string(&file) else { continue };
        enqueue(&pkg, &body, &mut queue);
        modules.push((display(dir, &file, pkg == root.name), id, body));
    }
    SourceFile::program(&root.name, graph, root_name, root_text, modules)
}

/// A path relative to the package root, with `/` separators; a dependency's files
/// are shown with its directory so they cannot be mistaken for the root's.
fn display(root: &Path, file: &Path, own: bool) -> String {
    let rel = file.strip_prefix(root).unwrap_or(file).to_string_lossy().replace("\\", "/");
    if own {
        rel
    } else {
        format!("{}/{rel}", root.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default())
    }
}
