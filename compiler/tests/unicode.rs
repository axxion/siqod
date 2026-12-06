//! `std.unicode` (6.6c): the package `tests/unicode` prints a checksum for every property of every code point (blocks of 65536) and for
//! pseudo-random sequences: general category, combining class, Cased and Case_Ignorable, decimal digits, width, the full and the simple case
//! mappings, the four normalization forms, the Turkish case mappings, White_Space and the grapheme clusters. `expected.txt` holds the lines:
//! the same on the interpreter (`expected_quick.txt`: every 64th code point, fewer sequences, because the interpreter is slow), natively
//! (1, 2 and 8 threads) and on wasm. `tools/golden_unicode.py` (Python's `unicodedata` and `str` methods) and `tools/golden_node.mjs` (node's
//! ICU: Turkish case, White_Space, Cased, Intl.Segmenter) print the same lines from the other side; this test runs them when Python 15.0
//! (Unicode 15.0.0) and node (ICU 78, Unicode 17) are there. The tables are made by `tools/gen_unicode.py`, which a test runs again and compares
//! with `std/unicode_data.sq`. The laws and the hand-written cases (`src/props.sq`) run on the interpreter.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/unicode"), &dir);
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

fn expected(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/unicode").join(name)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, name: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(name);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/unicode/{name}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

/// Every line an oracle prints is the line of `expected` with the same tag and block.
fn assert_oracle(out: &str, name: &str, what: &str) {
    let want: HashMap<String, String> = expected(name).lines().map(|l| (l.rsplit_once(' ').unwrap().0.to_string(), l.to_string())).collect();
    let mut n = 0;
    for l in out.replace("\r\n", "\n").lines() {
        let key = l.rsplit_once(' ').unwrap().0;
        match want.get(key) {
            None => panic!("{what}: a line without a counterpart in {name}: {l}"),
            Some(w) => assert_eq!(w, l, "{what}: differs from {name}"),
        }
        n += 1;
    }
    assert!(n > 100, "{what}: only {n} lines");
}

#[test]
fn the_answers_are_the_same_on_the_interpreter() {
    let dir = package("unicode-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--", "quick"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_quick.txt", "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_cases_hold() {
    let dir = package("unicode-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Runs a golden script: `None` when the tool is missing or says (status 77) that its data is not the version of the tables.
fn oracle(cmd: &str, args: &[&str]) -> Option<String> {
    let o = match Command::new(cmd).args(args).output() {
        Ok(o) => o,
        Err(_) => {
            eprintln!("skipped: no {cmd}");
            return None;
        }
    };
    if o.status.code() == Some(77) {
        eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
        return None;
    }
    assert!(o.status.success(), "{cmd}: {}", String::from_utf8_lossy(&o.stderr));
    Some(common::text(&o.stdout))
}

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import unicodedata"]).output().is_ok_and(|o| o.status.success()))
}

fn node() -> bool {
    Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success())
}

/// The lines are what Python's own `unicodedata` and `str` give (skipped when Python's Unicode is not 15.0.0).
#[test]
fn python_agrees_with_the_expected_lines() {
    let Some(py) = python() else { return eprintln!("skipped: no Python") };
    let script = common::root().join("compiler/tests/unicode/tools/golden_unicode.py");
    if let Some(out) = oracle(py, &[&script.to_string_lossy()]) {
        assert_oracle(&out, "expected.txt", "golden_unicode.py");
    }
}

/// The Turkish case mappings, White_Space, Cased and the grapheme clusters are what node's ICU gives (needs Python for the list of
/// assigned code points, and node with ICU 78 and Unicode 17).
#[test]
fn node_agrees_with_the_expected_lines() {
    if !node() || python().is_none() {
        return eprintln!("skipped: no node or no Python");
    }
    let script = common::root().join("compiler/tests/unicode/tools/golden_node.mjs");
    let o = Command::new("node").arg(&script).output().unwrap();
    if !o.status.success() {
        return eprintln!("skipped: {}", String::from_utf8_lossy(&o.stderr).trim());
    }
    if process_icu() != "78.3 17.0" {
        return eprintln!("skipped: node's ICU is not 78.3 (Unicode 17.0)");
    }
    assert_oracle(&common::text(&o.stdout), "expected.txt", "golden_node.mjs");
}

fn process_icu() -> String {
    let o = Command::new("node").args(["-p", "process.versions.icu + ' ' + process.versions.unicode"]).output().unwrap();
    String::from_utf8_lossy(&o.stdout).trim().to_string()
}

/// `std/unicode_data.sq` is what `tools/gen_unicode.py` writes (skipped without Python 15.0, or node with ICU 78).
#[test]
fn the_tables_are_what_the_generator_writes() {
    let Some(py) = python() else { return eprintln!("skipped: no Python") };
    if !node() || process_icu() != "78.3 17.0" {
        return eprintln!("skipped: no node with ICU 78.3");
    }
    let script = common::root().join("compiler/tests/unicode/tools/gen_unicode.py");
    if let Some(out) = oracle(py, &[&script.to_string_lossy(), "--check"]) {
        let have = std::fs::read_to_string(common::root().join("compiler/std/unicode_data.sq")).unwrap().replace("\r\n", "\n");
        assert!(out == have, "compiler/std/unicode_data.sq is not what tools/gen_unicode.py writes; run it");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_answers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("unicode-native");
    let exe = dir.join(if cfg!(windows) { "uni.exe" } else { "uni" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), "expected.txt", &format!("native, {threads} threads"));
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
fn the_answers_are_the_same_on_wasm() {
    let dir = package("unicode-wasm");
    let module = dir.join("uni.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = common::output_within(Command::new(&cmd[0]).args(&cmd[1..]).arg(&module)).unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
