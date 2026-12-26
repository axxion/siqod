//! 9.402: the effect charged for the system calls of a library module is written down.
//!
//! The calls into the system that the library makes are `extern "c"` functions (their names are global, so each module prefixes its own) and,
//! on the page, `extern "host"` ones. The effect checker charges what a body of a system module does with `ffi` or `unsafe` to the effect the
//! module stands for (`effects.owned_effect`: `ui`, `audio`, `gpu`, `net`, `proc`, `fs`; in `std.task` only the functions of the allow list
//! `effects.task_owned`, as `stdio`); a `"host"` function is `web` (`audio_` ones `audio`: `tyctx`). Every extern of `compiler/std` has one row in
//! `tests/externs.table` (module, name, class). The test fails
//!
//!   - for an extern with no row (a new call into the system says what it is charged as) and a row with no extern;
//!   - for a row whose class differs from what the sources say: `core_lower.sq` for a module that owns its calls, the callers for `std.task` (an extern
//!     is `stdio` only when every function that calls it is on the allow list, else `declared`), `tyctx` for `"host"`;
//!   - for a function of `std.task` that has an `unsafe` block and is not in the allow list, and an allow-list name that has none.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

fn table() -> BTreeMap<(String, String), String> {
    let path = common::root().join("compiler/tests/externs.table");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let mut rows = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let f: Vec<&str> = line.split_whitespace().collect();
        assert_eq!(f.len(), 3, "externs.table line {}: want `module extern class`, got {line:?}", n + 1);
        let key = (f[0].to_string(), f[1].to_string());
        assert!(rows.insert(key, f[2].to_string()).is_none(), "externs.table line {}: {line:?} twice", n + 1);
    }
    rows
}

fn std_files() -> Vec<(String, String)> {
    let dir: PathBuf = common::root().join("compiler/std");
    let mut out = Vec::new();
    for e in std::fs::read_dir(&dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().is_some_and(|x| x == "sq") {
            let name = p.file_stem().unwrap().to_string_lossy().to_string();
            out.push((name, std::fs::read_to_string(&p).unwrap().replace("\r\n", "\n")));
        }
    }
    out.sort();
    out
}

/// The name after `fn ` (or `pub fn `) at the start of a line (indented or not).
fn fn_name(line: &str) -> Option<String> {
    let t = line.trim_start();
    let rest = t.strip_prefix("pub fn ").or_else(|| t.strip_prefix("fn "))?;
    let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
    if name.is_empty() { None } else { Some(name) }
}

/// Whether the line opens an extern block, and of which ABI (`extern"c"{`, `extern "host" {`; first column).
fn opens_extern(line: &str) -> Option<&'static str> {
    if line.starts_with(' ') {
        return None;
    }
    let t = line.replace(' ', "");
    if t.starts_with("extern\"c\"{") {
        Some("c")
    } else if t.starts_with("extern\"host\"{") {
        Some("host")
    } else {
        None
    }
}

/// The externs of the sources, with their ABI: blocks that open in the first column and end at a `}` in the first column.
fn externs() -> BTreeMap<(String, String), &'static str> {
    let mut found = BTreeMap::new();
    for (module, text) in std_files() {
        let mut inside: Option<&'static str> = None;
        for line in text.lines() {
            if inside.is_none() {
                inside = opens_extern(line);
                continue;
            }
            if line.trim() == "}" && !line.starts_with(' ') {
                inside = None;
            } else if let Some(n) = fn_name(line) {
                found.insert((module.clone(), n), inside.unwrap());
            }
        }
    }
    found
}

/// What `core_lower.sq` charges each module that owns its calls into the system (the chain of `owned_effect`, read as text; `task` apart: its
/// allow list is `task_owned`), and the names of that list.
fn charged() -> (BTreeMap<String, String>, BTreeSet<String>) {
    let src = std::fs::read_to_string(common::root().join("selfhost/src/core_lower.sq")).unwrap().replace("\r\n", "\n");
    let at = src.find("fn owned_effect(").expect("owned_effect");
    let chain = src[at..].lines().find(|l| l.contains("some(o)=>")).expect("the chain of owned_effect");
    let mut map = BTreeMap::new();
    for part in chain.split("else if") {
        let part = part.split('}').next().unwrap();
        let modules: Vec<String> = part.split("o==\"").skip(1).map(|s| s.split('"').next().unwrap().to_string()).collect();
        let after = part.rsplit_once('{').map(|x| x.1).unwrap_or("");
        if after.contains("task_owned") {
            assert_eq!(modules, ["task"], "task_owned is the rule of the module task only");
            continue;
        }
        let effect = after.split('"').nth(1).unwrap_or("").to_string();
        for m in modules {
            if !effect.is_empty() {
                map.insert(m, effect.clone());
            }
        }
    }
    let at = src.find("fn task_owned(").expect("task_owned");
    let body = src[at..].lines().nth(1).expect("the allow list");
    // Library items carry their module's name (`task.input_ready`).
    let names: BTreeSet<String> = body.split("name==\"task.").skip(1).map(|s| s.split('"').next().unwrap().to_string()).collect();
    (map, names)
}

/// The functions of `std.task` that name the extern `name` (outside the extern blocks).
fn callers_in_task(name: &str) -> BTreeSet<String> {
    let (_, text) = std_files().into_iter().find(|(m, _)| m == "task").expect("std/task.sq");
    let call = format!("{name}(");
    let mut out = BTreeSet::new();
    let mut current = String::new();
    let mut inside = false;
    for line in text.lines() {
        if opens_extern(line).is_some() {
            inside = true;
            continue;
        }
        if inside {
            if line.trim() == "}" && !line.starts_with(' ') {
                inside = false;
            }
            continue;
        }
        if !line.starts_with(' ') {
            if let Some(n) = fn_name(line) {
                current = n;
            }
        }
        let is_call = line.match_indices(&call).any(|(i, _)| !line[..i].chars().next_back().is_some_and(|c| c.is_alphanumeric() || c == '_'));
        if is_call {
            out.insert(current.clone());
        }
    }
    out
}

/// The class the sources give an extern.
fn class_of(module: &str, name: &str, abi: &str, owned: &BTreeMap<String, String>, allow: &BTreeSet<String>) -> String {
    if abi == "host" {
        return if name.starts_with("audio_") { "audio" } else { "web" }.to_string();
    }
    if module == "task" {
        let callers = callers_in_task(name);
        return if !callers.is_empty() && callers.is_subset(allow) { "stdio" } else { "declared" }.to_string();
    }
    owned.get(module).cloned().unwrap_or_else(|| "declared".to_string())
}

#[test]
fn every_extern_of_the_library_has_a_row_and_a_charged_class() {
    let rows = table();
    let found = externs();
    let have: BTreeSet<(String, String)> = rows.keys().cloned().collect();
    let want: BTreeSet<(String, String)> = found.keys().cloned().collect();
    let missing: Vec<String> = want.difference(&have).map(|(m, n)| format!("{m} {n}")).collect();
    assert!(missing.is_empty(), "externs with no row in compiler/tests/externs.table (say what the call is charged as): {missing:?}");
    let stale: Vec<String> = have.difference(&want).map(|(m, n)| format!("{m} {n}")).collect();
    assert!(stale.is_empty(), "rows of compiler/tests/externs.table without an extern: {stale:?}");
    let (owned, allow) = charged();
    assert!(owned.len() >= 8 && allow.len() >= 2, "the chain of owned_effect was not read: {owned:?} {allow:?}");
    let mut wrong = Vec::new();
    for ((m, n), class) in &rows {
        let want = class_of(m, n, found[&(m.clone(), n.clone())], &owned, &allow);
        if *class != want {
            wrong.push(format!("{m} {n}: the table says {class}, the sources charge {want}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// In `std.task` only the named functions call the system (`unsafe`), and each of them does: the allow list of `effects.task_owned` is exactly them.
#[test]
fn the_functions_of_task_that_call_the_system_are_the_allow_list() {
    let (_owned, allow) = charged();
    let (_, text) = std_files().into_iter().find(|(m, _)| m == "task").expect("std/task.sq");
    let mut users = BTreeSet::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        if !line.starts_with(' ') {
            if let Some(n) = fn_name(line) {
                current = Some(n);
            }
        }
        if line.trim_start().starts_with("unsafe{") || line.trim_start().starts_with("unsafe {") {
            users.insert(current.clone().expect("an unsafe block outside a function"));
        }
    }
    assert_eq!(users, allow, "functions of std.task with an `unsafe` block vs the names `effects.task_owned` charges as stdio");
}
