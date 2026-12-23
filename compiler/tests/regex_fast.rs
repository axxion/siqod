//! The backtracking matcher and the first-byte skip of `std.regex` (item 9.664): a program of no loops is matched by backtracking in the order of priority (a budget of steps for
//! a start, then the Pike VM), and a pattern that cannot begin with every byte skips the positions it cannot begin at. The answers must be those of the Pike VM that was the only
//! engine: `tests/lib/regex_fast.out` was recorded by the compiler before the change (with `find_all(t).len()` in place of `count`). One line changed with 9.801: the group 2 of `(c{0,2}(\d\d??a??|\w??a??){1,2}|\s{2})...` on `_a\ncbac _` is empty now (the iteration that makes the least count of a loop was empty, so the loop ends: Perl's rule; Python goes on and gives `a`). The lines are the same on the interpreter,
//! natively (with the leak check) and on `wasm`.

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

const SRC: &str = include_str!("lib/regex_fast.sq");
const WANT: &str = include_str!("lib/regex_fast.out");

#[test]
fn the_engines_answer_alike_on_the_interpreter() {
    let got = common::interp_named("regex_fast.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_engines_answer_alike_natively() {
    let exe = common::build_exe("regex_fast", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_engines_answer_alike_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_fast.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-fast-wasm");
    let path = dir.join("regex_fast.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}
