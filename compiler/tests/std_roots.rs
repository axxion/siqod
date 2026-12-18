//! `selfhost/src/stdroots.sq` (9.805): the names of library functions and methods that the compiler itself may call, which the tree shaking of
//! the library (`stdlink.sq`) keeps whatever the program says. It is the string literals of the front end that spell a function of `compiler/std`
//! (`call_inherent(.., "hash_mix", ..)`, the `install` the parser writes for `with`), so a new call by name in the lowering is in the list the
//! next time this test is run with `SIQ_BLESS=1`; run without, it fails when the file is not what the sources give.

use std::collections::BTreeSet;

/// The files whose strings name what the compiler calls (the back ends and the tools do not).
const FRONT: [&str; 10] = ["lower", "parser", "tyctx", "typeck", "stdgen", "consteval", "ctfe", "coro", "builtins", "resolver"];

fn is_name_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

/// The contents of the string literals of a text that are written like names or paths (`name`, `mod.name`), as the segments between dots.
fn name_literals(text: &str, into: &mut BTreeSet<String>) {
    let b = text.as_bytes();
    let mut i = 0;
    while i < b.len() {
        if b[i] != b'"' {
            i += 1;
            continue;
        }
        let mut j = i + 1;
        let mut closed = false;
        while j < b.len() {
            match b[j] {
                b'\\' => j += 2,
                b'"' => {
                    closed = true;
                    break;
                }
                b'\n' => break,
                _ => j += 1,
            }
        }
        if !closed {
            i += 1;
            continue;
        }
        let s = &text[i + 1..j];
        let sb = s.as_bytes();
        if !sb.is_empty() && is_name_start(sb[0]) && sb.iter().all(|c| c.is_ascii_alphanumeric() || *c == b'_' || *c == b'.') {
            for seg in s.split('.').filter(|x| !x.is_empty()) {
                into.insert(seg.to_string());
            }
        }
        i = j + 1;
    }
}

fn library_functions(dir: &std::path::Path) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.extension().and_then(|x| x.to_str()) != Some("sq") {
            continue;
        }
        for line in std::fs::read_to_string(&p).unwrap().lines() {
            let t = line.trim_start();
            let t = t.strip_prefix("pub ").unwrap_or(t);
            if let Some(rest) = t.strip_prefix("fn ") {
                let name: String = rest.chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '_').collect();
                if !name.is_empty() && is_name_start(name.as_bytes()[0]) {
                    out.insert(name);
                }
            }
        }
    }
    out
}

fn expected() -> String {
    let root = common::root();
    let mut lits = BTreeSet::new();
    for f in FRONT.iter() {
        let p = root.join("selfhost/src").join(format!("{f}.sq"));
        name_literals(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())), &mut lits);
    }
    let fns = library_functions(&root.join("compiler/std"));
    let names: Vec<String> = fns.intersection(&lits).map(|n| format!("\"{n}\"")).collect();
    format!(
        "// Generated: the names of library functions and methods that a string of the compiler also spells (`selfhost/src/*.sq`), which the compiler may call without the program writing them: the roots of the library tree shaking in `stdlink.sq` (9.805).\n// Do not edit; `compiler/tests/std_roots.rs` checks that it is current (`SIQ_BLESS=1` writes it).\npub fn implicit()->List[Str]{{\n[{}]\n}}\n",
        names.join(",")
    )
}

mod common;

#[test]
fn the_roots_of_the_tree_shaking_are_what_the_sources_give() {
    let want = expected();
    let path = common::root().join("selfhost/src/stdroots.sq");
    if std::env::var_os("SIQ_BLESS").is_some() {
        std::fs::write(&path, &want).unwrap();
        return;
    }
    let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert!(have == want, "selfhost/src/stdroots.sq is not current: run `SIQ_BLESS=1 cargo test --test std_roots`");
}
