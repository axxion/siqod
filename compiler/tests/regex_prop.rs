//! Property escapes and the size of patterns made of them (findings T9-03 and T9-04 of an outside review). `\p{Lu}+` on `abc` did not match under `(?i)` while `[\p{Lu}]+` did (the bare
//! escape was not closed over case); both now fold the set first and `\P` complements the folded set (as inside a class, and as Rust's `regex` does), so `(?i)\P{Lu}` is every
//! character that is not a letter in any case of an upper-case letter. A pattern of 40,000 `(?:\p{L})` died with `out of memory` (each escape made its own list of ranges): equal properties
//! are one list and one class, and the ranges of all classes together are bounded while the pattern is read. `tests/regex_prop/corpus.sq` prints the first match of 35 patterns on ten texts
//! with the DFA used for every search and with one that never uses it (the lines are equal), the bare and the bracketed escape side by side, and the size cases; the lines are recorded in
//! `corpus.out` and are the same on the interpreter (without the three bracketed size cases: it runs the library at a few hundred nanoseconds an operation), natively (with the leak check) and on `wasm`.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

const SRC: &str = include_str!("regex_prop/corpus.sq");
const WANT: &str = include_str!("regex_prop/corpus.out");

#[test]
fn properties_fold_under_the_flag_and_big_patterns_are_refused_on_the_interpreter() {
    let got = common::interp_named("regex_prop.sq", &lf(SRC), &["quick"], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let want = lf(WANT);
    // the last three lines are the bracketed size cases, which the interpreter leaves out
    let kept: Vec<&str> = want.lines().collect();
    assert_eq!(lf(&got), kept[..kept.len() - 3].join("\n") + "\n");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn properties_fold_under_the_flag_and_big_patterns_are_refused_natively() {
    let exe = common::build_exe("regex_prop", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn properties_fold_under_the_flag_and_big_patterns_are_refused_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_prop.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-prop-wasm");
    let path = dir.join("regex_prop.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}
