//! The lazy DFA of `std.regex` (item 9.802): `tests/lib/regex_dfa.sq` computes 700 cases (32 patterns on texts of 150, 700 and 3,000 bytes over four alphabets, 300 generated patterns, four
//! patterns with thousands of DFA states on texts that fill the cache a little at a time and fast) with a regex that uses the DFA for every search and with one that never does, and compares
//! every match, every group, `count`, `matches`, `find_iter`, `replace` and `split`. Native (with the leak check) and `wasm` run the DFA; the interpreter has its own matcher, so there
//! both sides are the same code and the run only shows that the program works.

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

const SRC: &str = include_str!("lib/regex_dfa.sq");
const WANT: &str = "cases 700 differ 0\n";

#[test]
fn the_dfa_and_the_other_matchers_answer_alike_on_the_interpreter() {
    let got = common::interp_named("regex_dfa.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), WANT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_dfa_and_the_other_matchers_answer_alike_natively() {
    let exe = common::build_exe("regex_dfa", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), WANT);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_dfa_and_the_other_matchers_answer_alike_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_dfa.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-dfa-wasm");
    let path = dir.join("regex_dfa.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), WANT, "wasm: {}", String::from_utf8_lossy(&out.stderr));
}
