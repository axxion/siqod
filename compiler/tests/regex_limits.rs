//! A pattern or a template nested without limit is an error, not a stack overflow (item 9.623, finding F-006 of an independent review): `regex.compile` read
//! `"(" * 15000 + "a" + ")" * 15000` by recursion and `Regex.add` followed a chain of fifteen thousand alternatives by recursion. The program `tests/lib/regex_limits.sq` compiles
//! patterns of every depth up to 100,000 groups, quantifiers and alternatives, a template of 100,000 nested blocks, and a set of valid patterns whose answers must not change;
//! the lines are the same on the interpreter, natively (with the leak check) and on `wasm`.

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

const SRC: &str = include_str!("lib/regex_limits.sq");
const WANT: &str = include_str!("lib/regex_limits.out");

#[test]
fn the_deep_pattern_of_the_review_is_an_error() {
    let src = "use std.regex\nfn main() {\n    let p = \"(\".repeat(15000) + \"a\" + \")\".repeat(15000)\n    match regex.compile(p) {\n        ok(_) => print(\"ok\")\n        err(e) => print(\"err {e}\")\n    }\n}\n";
    let got = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), "err the pattern is nested too deeply at 201\n");
}

#[test]
fn nothing_overflows_the_stack_on_the_interpreter() {
    let got = common::interp_named("regex_limits.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn nothing_overflows_the_stack_natively() {
    let exe = common::build_exe("regex_limits", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn nothing_overflows_the_stack_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_limits.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-limits-wasm");
    let path = dir.join("regex_limits.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}
