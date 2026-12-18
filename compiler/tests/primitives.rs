//! 9.365: the effect of a primitive names its resource.
//!
//! Every `@intrinsic` of `compiler/std` (the functions the host or the native runtime implements) has one row in
//! `tests/primitives.table`: its module, name, visibility (`pub`, `internal` for `pub(pkg)`, `private`), the effects its
//! declaration lists, and the KIND of resource it touches, one of a short fixed list. The test reads the sources and fails
//!
//!   - for a primitive of the sources with no row (a new primitive must say what it touches), and a row with no primitive;
//!   - for a row whose visibility or effects differ from the declaration;
//!   - for a `pub` primitive whose effects are not the ones of its kind (a file read is `fs`, a clock `time`, ...);
//!   - for a primitive of a kind that user code must never reach (`thread`, `sched`, `support`, `config`, `rawcall`) that
//!     is `pub`;
//!   - for a row of an unknown kind.
//!
//! An `internal` primitive (`pub(pkg)`) is callable by the standard library only: user code, a dependency or a test that names one
//! performs `!unsafe` (see `internal_primitives_are_not_reachable_from_user_code`). The rule for a new primitive is in
//! `docs/design.md` and `CONTRIBUTING.md`: say the resource in the table, give a `pub` primitive the effect of its resource, and
//! make what only the library needs `pub(pkg)` or private.

mod common;

use std::collections::BTreeMap;
use std::path::PathBuf;

/// The effects each kind of resource is declared with when it is `pub`.
fn required(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "pure" | "instrument" | "state" => &[],
        "memory" => &["unsafe"],
        // 9.580: the privileged instructions of `std.x86`.
        "hardware" => &["ring0", "unsafe"],
        "console" => &["stdio"],
        "file" => &["fs"],
        "network" => &["net"],
        "clock" => &["time"],
        "entropy" => &["rand"],
        "process" => &["proc"],
        "environment" => &["env", "env:args"],
        // Never `pub`: the library's own business.
        "thread" | "sched" | "support" | "config" | "rawcall" => &[],
        _ => return None,
    })
}

fn never_pub(kind: &str) -> bool {
    matches!(kind, "thread" | "sched" | "support" | "config" | "rawcall")
}

fn std_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("std")
}

/// (module, name, visibility, effects) of every primitive of the sources, in file order.
fn primitives() -> Vec<(String, String, String, Vec<String>)> {
    let mut files: Vec<_> = std::fs::read_dir(std_dir()).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().map(|e| e == "sq").unwrap_or(false)).collect();
    files.sort();
    let mut out = vec![];
    for f in files {
        let module = f.file_stem().unwrap().to_string_lossy().to_string();
        let text = std::fs::read_to_string(&f).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        for (i, l) in lines.iter().enumerate() {
            if l.trim() != "@intrinsic" {
                continue;
            }
            let decl = lines[i + 1].trim();
            let (vis, rest) = if let Some(r) = decl.strip_prefix("pub(pkg) ") {
                ("internal", r)
            } else if let Some(r) = decl.strip_prefix("pub ") {
                ("pub", r)
            } else {
                ("private", decl)
            };
            let rest = rest.strip_prefix("fn ").unwrap_or_else(|| panic!("{module}: not a function after @intrinsic: {decl}"));
            let name: String = rest.chars().take_while(|c| c.is_alphanumeric() || *c == '_').collect();
            // The effects are after the closing parenthesis of the parameters.
            let close = rest.rfind(')').unwrap_or_else(|| panic!("{module}: {decl}"));
            let mut effects: Vec<String> = vec![];
            for part in rest[close..].split('!').skip(1) {
                let e: String = part.chars().take_while(|c| c.is_alphanumeric() || *c == '_' || *c == ':').collect();
                if e != "noalloc" && e != "nopanic" && !e.is_empty() {
                    effects.push(e);
                }
            }
            effects.sort();
            out.push((module.clone(), name, vis.to_string(), effects));
        }
    }
    out
}

type Key = (String, String, String, String);

/// The rows: (module, name, visibility, effects joined by `,` or `-`) with the kind and the number of declarations.
fn table() -> BTreeMap<Key, (String, usize)> {
    let text = include_str!("primitives.table");
    let mut rows = BTreeMap::new();
    for (n, line) in text.lines().enumerate() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let w: Vec<&str> = line.split_whitespace().collect();
        assert!(w.len() >= 6, "primitives.table line {}: `module name vis effects kind count [note]`: {line}", n + 1);
        let count: usize = w[5].parse().unwrap_or_else(|_| panic!("primitives.table line {}: the count: {line}", n + 1));
        let key = (w[0].to_string(), w[1].to_string(), w[2].to_string(), w[3].to_string());
        assert!(rows.insert(key, (w[4].to_string(), count)).is_none(), "primitives.table line {}: a row twice: {line}", n + 1);
    }
    rows
}

type Prim = (String, String, String, Vec<String>);

/// What is wrong between the table and the primitives (nothing when they agree and every `pub` primitive carries the effect of its resource).
fn problems(rows: &BTreeMap<Key, (String, usize)>, prims: &[Prim]) -> Vec<String> {
    let mut found: BTreeMap<Key, usize> = BTreeMap::new();
    for (m, n, v, e) in prims.iter().cloned() {
        let eff = if e.is_empty() { "-".to_string() } else { e.join(",") };
        *found.entry((m, n, v, eff)).or_insert(0) += 1;
    }
    let mut bad: Vec<String> = vec![];
    for (key, n) in &found {
        match rows.get(key) {
            None => bad.push(format!("no row for `{} {} {} {}` (x{n}): add it to tests/primitives.table with the kind of resource it touches", key.0, key.1, key.2, key.3)),
            Some((_, c)) if c != n => bad.push(format!("`{} {}`: {n} declarations, the row says {c}", key.0, key.1)),
            _ => {}
        }
    }
    for key in rows.keys() {
        if !found.contains_key(key) {
            bad.push(format!("the row `{} {} {} {}` matches no primitive (visibility and effects must be the declaration's)", key.0, key.1, key.2, key.3));
        }
    }
    for (key, (kind, _)) in rows {
        let want = match required(kind) {
            Some(w) => w,
            None => {
                bad.push(format!("`{} {}`: `{kind}` is not a kind of resource", key.0, key.1));
                continue;
            }
        };
        let effects: Vec<&str> = if key.3 == "-" { vec![] } else { key.3.split(',').collect() };
        if key.2 == "pub" {
            if never_pub(kind) {
                bad.push(format!("`{} {}` touches `{kind}` and is `pub`: make it `pub(pkg)` (the library only) or private", key.0, key.1));
            }
            let ok = if kind == "hardware" { effects == want } else if kind == "environment" { effects.len() == 1 && want.contains(&effects[0]) } else if want.is_empty() { effects.is_empty() } else { effects.len() == 1 && want.contains(&effects[0]) };
            if !ok {
                bad.push(format!("`{} {}` is `pub`, touches `{kind}` and declares `{}`: its effect must be {:?}", key.0, key.1, key.3, want));
            }
        }
        // A private primitive of a resource with an effect carries it too (the library's wrappers add nothing).
        if key.2 == "private" && !want.is_empty() && !never_pub(kind) && !effects.is_empty() && !effects.iter().all(|e| want.contains(e)) {
            bad.push(format!("`{} {}` is private, touches `{kind}` and declares `{}`: {:?} wanted", key.0, key.1, key.3, want));
        }
    }
    bad
}

#[test]
fn every_primitive_of_std_has_a_row_with_the_effect_of_its_resource() {
    let bad = problems(&table(), &primitives());
    assert!(bad.is_empty(), "the table of primitives and the sources disagree:\n  {}", bad.join("\n  "));
}

/// The test of the table is itself tested: a widened class, the historical hole (a file read declared as the network), a primitive made `pub` again, a
/// clock with no effect, a new primitive with no row and an effect dropped are each found.
#[test]
fn the_table_catches_a_widened_class_a_wrong_resource_and_a_new_primitive() {
    let rows = table();
    let real = primitives();
    assert!(problems(&rows, &real).is_empty(), "the real sources are clean");
    let mutate = |f: &dyn Fn(&mut Vec<Prim>)| {
        let mut p = real.clone();
        f(&mut p);
        problems(&rows, &p)
    };
    let set = |p: &mut Vec<Prim>, m: &str, n: &str, vis: Option<&str>, eff: Option<Vec<&str>>| {
        let mut hit = 0;
        for x in p.iter_mut().filter(|x| x.0 == m && x.1 == n) {
            hit += 1;
            if let Some(v) = vis {
                x.2 = v.to_string();
            }
            if let Some(e) = &eff {
                x.3 = e.iter().map(|s| s.to_string()).collect();
            }
        }
        assert_eq!(hit, 1, "{m}.{n} is one primitive");
    };
    assert!(!mutate(&|p| set(p, "io", "print", None, Some(vec!["net", "stdio"]))).is_empty(), "a widened class");
    assert!(!mutate(&|p| set(p, "net", "sys_file", None, Some(vec!["net"]))).is_empty(), "a file read declared as the network");
    assert!(!mutate(&|p| set(p, "task", "sys_now", Some("pub"), None)).is_empty(), "a clock made pub again");
    assert!(!mutate(&|p| p.push(("time".to_string(), "sys_tick".to_string(), "pub".to_string(), vec![]))).is_empty(), "a clock with no effect");
    assert!(!mutate(&|p| p.push(("fs".to_string(), "sys_link".to_string(), "private".to_string(), vec!["fs".to_string()]))).is_empty(), "a new primitive");
    assert!(!mutate(&|p| set(p, "fs", "sys_read", None, Some(vec![]))).is_empty(), "an effect dropped");
}

/// The kinds that can reach the host (a file, the network, a clock, entropy, a process, the environment) are the ones whose `pub`
/// primitives carry an effect: the table has at least one row of each, so the rule above is not empty.
#[test]
fn the_table_names_every_host_resource() {
    let rows = table();
    for kind in ["file", "network", "clock", "entropy", "process", "environment", "console", "memory"] {
        assert!(rows.values().any(|(k, _)| k == kind), "no row of kind `{kind}`");
    }
}

fn run(dir: &std::path::Path, args: &[&str]) -> common::Out {
    common::siq_in(dir, args)
}

/// A primitive the library keeps to itself is not a way round a ceiling: a program, a dependency or a test that names one performs
/// `!unsafe`, which a ceiling without it refuses, and a `with` handler of the resource does not discharge (the fakes cover what the
/// library does, not a primitive named directly).
#[test]
fn internal_primitives_are_not_reachable_from_user_code() {
    let dir = common::scratch("primitives-internal");
    let calls: &[(&str, &str, &str)] = &[
        // (module, call, the effect a handler would claim)
        ("net", "net.sys_dns()", "net"),
        ("net", "net.sys_resolve(\"localhost\")", "net"),
        ("net", "net.sys_roots()", "net"),
        ("net", "net.sys_random(4)", "net"),
        ("net", "net.sys_wall()", "net"),
        ("net", "net.sys_yield()", "net"),
        ("task", "task.sys_now()", "time"),
        ("task", "task.sys_threads()", "time"),
        ("task", "task.sys_poll([], 0)", "net"),
        ("covrt", "covrt.sys_load(0)", "net"),
        ("fuzzrt", "fuzzrt.sys_load(0)", "net"),
    ];
    for (module, call, _) in calls {
        let body = format!("use std.{module}\nuse std.io\nfn main() !io {{\n    let _x = {call}\n    io.print(\"LEAK\")\n}}\n");
        let f = dir.join("p.sq");
        std::fs::write(&f, &body).unwrap();
        for ceiling in ["stdio", "stdio,time,rand", "stdio,net"] {
            let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", ceiling]);
            assert!(!out.stdout.contains("LEAK"), "{call} under {ceiling}: the program ran:\n{}{}", out.stdout, out.stderr);
            assert_eq!(out.status, 2, "{call} under {ceiling}: not refused:\n{}{}", out.stdout, out.stderr);
            assert!(out.stderr.starts_with("refused (effects)") && out.stderr.contains("`!unsafe`"), "{call} under {ceiling}:\n{}", out.stderr);
        }
        // A fake of the resource around the call does not hide it.
        let wrapped = format!("use std.{module}\nuse std.io\nuse std.net\nfn main() !io {{\n    with net = net.fake([]) {{\n        let _x = {call}\n    }}\n    io.print(\"LEAK\")\n}}\n");
        std::fs::write(&f, &wrapped).unwrap();
        let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
        assert!(!out.stdout.contains("LEAK"), "{call} inside a fake: the program ran:\n{}{}", out.stdout, out.stderr);
        assert!(out.stderr.contains("`!unsafe`") || out.stderr.contains("unsafe"), "{call} inside a fake:\n{}", out.stderr);
    }
    // A file read is `!fs`: a ceiling without `fs` refuses it, with or without a fake of the network around it.
    let f = dir.join("p.sq");
    std::fs::write(&f, "use std.net
use std.io
fn main() !io {
    with net = net.fake([]) {
        let _x = net.sys_file(\"secret.txt\")
    }
    io.print(\"LEAK\")
}
").unwrap();
    for ceiling in ["stdio", "stdio,net", "stdio,time,rand"] {
        let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", ceiling]);
        assert!(!out.stdout.contains("LEAK") && out.status == 2 && out.stderr.contains("`!fs`"), "{ceiling}: {}{}", out.stdout, out.stderr);
    }
    // A function value of one is the same call.
    let f = dir.join("p.sq");
    std::fs::write(&f, "use std.net\nuse std.io\nfn main() !io {\n    let f = net.sys_random\n    let _b = f(4)\n    io.print(\"LEAK\")\n}\n").unwrap();
    // Since 9.672 a primitive taken as a value is refused outright (E0536: it can be called, not taken), under every ceiling: it is neither run nor charged.
    for ceiling in ["stdio", "stdio,time,rand", "stdio,net"] {
        let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", ceiling]);
        assert!(!out.stdout.contains("LEAK"), "{ceiling}: the program ran:\n{}{}", out.stdout, out.stderr);
        assert_ne!(out.status, 0, "{ceiling}: not refused:\n{}{}", out.stdout, out.stderr);
        assert!(out.stderr.contains("E0536") && out.stderr.contains("`net.sys_random` is a primitive of the runtime"), "{ceiling}:\n{}", out.stderr);
    }
}

/// The wrappers of the library keep working for a program inside its ceiling: the primitives it needs are charged to no one.
#[test]
fn the_library_still_reaches_its_own_primitives() {
    let dir = common::scratch("primitives-wrappers");
    let f = dir.join("p.sq");
    std::fs::write(&f, "use std.time\nuse std.rand\nuse std.io\nfn main() !io !time !rand {\n    let t = time.unix_millis()\n    let b = rand.bytes(4)\n    io.print(\"{b.len()} {t > 0}\")\n}\n").unwrap();
    let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio,time,rand"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "4 true\n");
}
