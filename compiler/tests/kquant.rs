//! The K-quant dequantisation of `std.gguf` (9.783: Q2_K, Q3_K, Q4_K, Q5_K, Q6_K, Q8_K): the package `tests/kquant` decodes 20,000 random blocks of each type (edge scales: 0, subnormal,
//! largest, negative, infinite and NaN `F16` and `F32` patterns), every pair of edge scales over random bodies, and 86 hand-built blocks (the 6-bit scale unpacking, the high bit planes,
//! the 2-bit planes, the sixteen sub-block scales); every line is a digest of the `F32` bits. `expected_*.txt` is what `tools/gen_kquant.py` writes (a translation of ggml's
//! `dequantize_row_*` that shares no code with the library). The same lines on the interpreter (`small`), natively with 1, 2 and 8 threads and on wasm (`full`).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/kquant";

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(CHECK), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

/// The expected lines of `n` (`small` or `full`); without the hand-built blocks when `hand` is false.
fn want(n: &str, hand: bool) -> String {
    let text = std::fs::read_to_string(common::root().join(CHECK).join(format!("expected_{n}.txt"))).unwrap().replace("\r\n", "\n");
    if hand { text } else { text.lines().filter(|l| !l.starts_with("hand ")).map(|l| format!("{l}\n")).collect() }
}

fn assert_lines(out: &str, what: &str, n: &str, hand: bool) {
    let got = out.replace("\r\n", "\n");
    let want = want(n, hand);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected_{n}.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cases_are_the_references_lines_on_the_interpreter() {
    let dir = package("kquant-interp");
    let o = common::siq_in(&dir, &["run", "src/kquant_cases.sq", "--", "small"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter", "small", true);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same file as a test (`siq test`), so that a run of the suite checks it too.
#[test]
fn the_small_lines_hold_as_a_test() {
    let dir = package("kquant-test");
    let o = common::siq_in(&dir, &["test", "src/kquant_cases.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("kquant-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/kquant_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"), "full", true);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_cases_are_the_same_on_wasm() {
    let dir = package("kquant-wasm");
    let module = dir.join("run.wasm");
    let o = common::siq_in(&dir, &["build", "src/kquant_wasm.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            // a wasm program has no files: the random and edge lines only (the hand-built blocks are in a data file)
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm", "full", false);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The data file of the hand-built blocks is what the reference writes.
#[test]
fn the_hand_built_blocks_are_the_references() {
    let python = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().is_ok_and(|o| o.status.success()));
    let Some(python) = python else { return };
    let dir = common::scratch("kquant-oracle");
    std::fs::create_dir_all(&dir).unwrap();
    let script = common::root().join("compiler/tests/tools/gen_kquant.py");
    let hand = dir.join("hand.txt");
    let o = common::output_within(Command::new(python).arg("-I").arg(&script).arg("hand").arg(&hand)).unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let committed = common::root().join(CHECK);
    assert_eq!(std::fs::read(&hand).unwrap(), std::fs::read(committed.join("data/kquant_hand.txt")).unwrap(), "data/kquant_hand.txt");
    for n in ["small", "full"] {
        let o = common::output_within(Command::new(python).arg("-I").arg(&script).arg(n)).unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(common::text(&o.stdout).replace("\r\n", "\n"), want(n, true), "expected_{n}.txt");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
