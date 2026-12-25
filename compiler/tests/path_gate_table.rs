//! 9.627 (F-010 of the review of 2026-12): the file gate of the interpreter (`SIQ_FS_ROOTS`, `siq mcp --allow fs`) is a list of primitives in
//! `selfhost/src/host.sq` (`takes_path`, `writes_path`), and a primitive that takes a path and is missing from it opens any file. `net.sys_config` was
//! (it reads the same way as `net.sys_file`). Here the list is held to the primitives of the library: a table-driven check that fails when a primitive
//! that takes a path (a parameter `path`, `from` or `to`) is not in `takes_path`, when a primitive of a file or config kind that takes none is not
//! classified below (a new one must say what it touches), and when the list names a primitive that does not exist.

mod common;

use std::collections::BTreeSet;

fn host_list(function: &str) -> BTreeSet<String> {
    let text = std::fs::read_to_string(common::root().join("selfhost/src/host.sq")).unwrap();
    let at = text.find(&format!("fn {function}(name:Str)->Bool{{")).unwrap_or_else(|| panic!("no `{function}` in host.sq"));
    let rest = &text[at..];
    let open = rest.find('[').unwrap();
    let close = rest.find(']').unwrap();
    rest[open + 1..close].split(',').map(|s| s.trim().trim_matches('"').to_string()).filter(|s| !s.is_empty()).collect()
}

/// (module, name, parameters as written, visibility) of every `@intrinsic` of the library.
fn intrinsics() -> Vec<(String, String, String)> {
    let mut out = vec![];
    for e in std::fs::read_dir(common::root().join("compiler/std")).unwrap() {
        let p = e.unwrap().path();
        if !p.extension().map(|x| x == "sq").unwrap_or(false) {
            continue;
        }
        let module = p.file_stem().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&p).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.trim() != "@intrinsic" {
                continue;
            }
            let decl = lines[i + 1].trim();
            let rest = decl.trim_start_matches("pub(pkg) ").trim_start_matches("pub ").strip_prefix("fn ").unwrap();
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            let open = rest.find('(').unwrap();
            let mut depth = 0;
            let mut close = open;
            for (k, c) in rest.char_indices().skip(open) {
                match c {
                    '(' => depth += 1,
                    ')' => {
                        depth -= 1;
                        if depth == 0 {
                            close = k;
                            break;
                        }
                    }
                    _ => {}
                }
            }
            out.push((module.clone(), name, rest[open + 1..close].to_string()));
        }
    }
    out
}

/// The primitives of the file and config kinds (`primitives.table`).
fn file_kinds() -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in include_str!("primitives.table").lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() >= 6 && !line.starts_with('#') && (w[4] == "file" || w[4] == "config") {
            out.insert(format!("{}.{}", w[0], w[1]));
        }
    }
    out
}

/// A parameter that is a path.
fn takes_a_path(params: &str) -> bool {
    params.split(',').any(|p| {
        let mut it = p.splitn(2, ':');
        let (n, t) = (it.next().unwrap_or("").trim(), it.next().unwrap_or("").trim());
        t == "Str" && matches!(n, "path" | "from" | "to" | "dir" | "file" | "folder")
    })
}

/// File-kind primitives that take no path, and what they take: handles (a file opened through the gated `sys_fopen`), and the slots of the fakes.
const NOT_PATHS: &[(&str, &str)] = &[
    ("fs.sys_arch", "nothing: it says which build runs, and the interpreter answers that it has no `fs.Dir` of the disk"),
    ("fs.sys_fclose", "a handle"),
    ("fs.sys_ffsync", "a handle"),
    ("fs.sys_fmode", "a handle"),
    ("fs.sys_fident", "a handle"),
    ("fs.sys_fpread", "a handle"),
    ("fs.sys_fpwrite", "a handle"),
    ("fs.sys_fset_len", "a handle"),
    ("fs.sys_fsize", "a handle"),
    ("fs.sys_lockrange", "a handle"),
];

/// Names in `takes_path` that are not an `@intrinsic` of the library: the interpreter's own arm for a function of the library.
const HOST_ONLY: &[&str] = &["fs.exists"];

#[test]
fn every_primitive_that_takes_a_path_is_gated() {
    let takes = host_list("takes_path");
    let writes = host_list("writes_path");
    let prims = intrinsics();
    let mut wants = BTreeSet::new();
    for (m, n, params) in &prims {
        let full = format!("{m}.{n}");
        if takes_a_path(params) && !(m == "env" || m == "json") {
            wants.insert(full.clone());
            assert!(takes.contains(&full), "`{full}({params})` takes a path and is not in `takes_path` of selfhost/src/host.sq: under `siq mcp --allow fs` it would read or write outside the root");
        }
    }
    for k in file_kinds() {
        if !wants.contains(&k) {
            assert!(NOT_PATHS.iter().any(|(n, _)| *n == k), "`{k}` is a file or config primitive that takes no path parameter and is not classified in NOT_PATHS (what does it open?)");
        }
    }
    for t in &takes {
        assert!(wants.contains(t) || HOST_ONLY.contains(&t.as_str()), "`takes_path` names `{t}`, which is no primitive that takes a path");
    }
    for w in &writes {
        assert!(takes.contains(w), "`writes_path` names `{w}`, which `takes_path` does not");
    }
    // The two that read a file by name outside the file module.
    assert!(takes.contains("net.sys_file") && takes.contains("net.sys_config"));
    // The `NOT_PATHS` rows are real.
    let kinds = file_kinds();
    for (n, _) in NOT_PATHS {
        assert!(kinds.contains(*n), "NOT_PATHS lists `{n}`, which is not a file or config primitive");
    }
}

/// F-010 in a run: `net.sys_config` (the library's own configuration files; `pub(pkg)`, so only `unsafe` code of a program names it) under the gate of
/// `SIQ_FS_ROOTS` is refused outside the root, as `net.sys_file` is.
#[test]
fn net_sys_config_meets_the_file_gate() {
    let dir = common::scratch("gate-config");
    let root = dir.join("root");
    let outside = dir.join("outside");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(outside.join("secret.txt"), "SECRET-OUTSIDE").unwrap();
    std::fs::write(root.join("inside.txt"), "INSIDE-OK").unwrap();
    let slash = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/");
    for (call, path, want_refused) in [("sys_config", slash(&outside.join("secret.txt")), true), ("sys_file", slash(&outside.join("secret.txt")), true), ("sys_config", slash(&root.join("inside.txt")), false)] {
        let src = format!("use std.net\nfn main(){{\n  unsafe {{\n    print(net.{call}(\"{path}\").1)\n  }}\n}}\n");
        let f = root.join("p.sq");
        std::fs::write(&f, src).unwrap();
        let o = common::siq_in_env(&root, &["run", f.to_str().unwrap()], "SIQ_FS_ROOTS", root.as_os_str());
        let all = format!("{}{}", o.stdout, o.stderr);
        assert!(!all.contains("SECRET-OUTSIDE"), "net.{call} read a file outside the root: {all}");
        if want_refused {
            assert!(all.contains("refused (root)"), "net.{call}: {all}");
        } else {
            assert!(all.contains("INSIDE-OK"), "net.{call} inside the root: {all}");
        }
    }
}
