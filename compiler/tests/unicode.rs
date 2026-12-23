//! `std.unicode` (6.6c): the package `tests/unicode` prints a checksum for every property of every code point (blocks of 65536) and for
//! pseudo-random sequences: general category, combining class, Cased and Case_Ignorable, decimal digits, width, the full and the simple case
//! mappings, the four normalization forms, the Turkish case mappings, White_Space and the grapheme clusters. `expected.txt` holds the lines:
//! the same on the interpreter (`expected_quick.txt`: every 64th code point, fewer sequences, because the interpreter is slow), natively
//! (1, 2 and 8 threads) and on wasm. `tools/golden_unicode.py` (Python's `unicodedata` and `str` methods) and `tools/golden_node.mjs` (node's
//! ICU: Turkish case, White_Space, Cased, Intl.Segmenter) print the same lines from the other side; this test runs them when Python 15.0
//! (Unicode 15.0.0) and node (ICU 78, Unicode 17) are there. The tables are made by `tools/gen_unicode.py`, which a test runs again and compares
//! with `std/unicode_data.sq`. The laws and the hand-written cases (`src/props.sq`) run on the interpreter.
//!
//! 6.6c1 (word, sentence and line breaks, Alphabetic, Script, Numeric_Value) adds the oracles `tools/golden_break.py` (a second reading of the
//! sources of the tables and the official WordBreakTest and SentenceBreakTest), `tools/oracle` (the Rust crates unicode-segmentation and
//! unicode-linebreak, built offline from the cargo registry), more lines of `tools/golden_node.mjs` (Intl.Segmenter) and `tools/golden_icu_line.js`
//! (Chrome's `Intl.v8BreakIterator`: node has none, so that one only runs in a browser and its lines are recorded).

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
    assert!(n >= 8, "{what}: only {n} lines");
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

/// The official break tests of Unicode 16.0.0 and 18.0.0 (`src/conformance.sq`, compacted copies in `src/conformance_data.sq`): the line break test passes in full, the
/// word and sentence tests of 18.0.0 pass in full, and the tests that differ are the listed ones, which are differences of Unicode version in the data (5.6f10, 6.6c5, 9.160).
#[test]
fn the_official_break_tests_agree_except_where_the_version_differs() {
    let dir = package("unicode-conformance");
    let o = common::siq_in(&dir, &["test", "src/conformance.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The compacted copies are what `tools/conformance.py` makes of the archives (the archives are private, in `docs/kituplar`: skipped without them or without Python).
#[test]
fn the_compacted_conformance_files_are_what_the_archives_give() {
    let (a, b) = (common::root().join("docs/kituplar/serbest5/unicode-16.0.0-ucd.zip"), common::root().join("docs/kituplar/free3/unicode/UCD-18.0.0.zip"));
    let Some(py) = python() else { return eprintln!("skipped: no Python") };
    if !a.exists() || !b.exists() {
        return eprintln!("skipped: the Unicode archives are private and not in this tree");
    }
    let script = common::root().join("compiler/tests/unicode/tools/conformance.py");
    let o = Command::new(py).args(["-I"]).arg(&script).arg(&a).arg(&b).arg("--check").output().unwrap();
    assert!(o.status.success(), "the compacted conformance data is not what the archives give; run tools/conformance.py: {}", String::from_utf8_lossy(&o.stdout));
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

/// 6.6c1: the word, sentence and line break classes, Alphabetic, Script and Numeric_Value of every code point, and the official word and
/// sentence break tests of Unicode 17.0.0, read from the sources of the tables on their own (the crate unicode-segmentation in the cargo
/// registry and Perl's unicore; skipped when either is missing).
#[test]
fn the_break_properties_and_the_official_tests_agree() {
    let Some(py) = python() else { return eprintln!("skipped: no Python") };
    let script = common::root().join("compiler/tests/unicode/tools/golden_break.py");
    if let Some(out) = oracle(py, &[&script.to_string_lossy()]) {
        assert_oracle(&out, "expected.txt", "golden_break.py");
    }
}

/// The Rust crates unicode-segmentation (Unicode 17.0.0: words and sentences) and unicode-linebreak 0.1.5 (Unicode 15.0.0: lines, on the pools
/// of text without what Unicode 15.1 changed) cut the same pseudo-random sequences into the same pieces (`tools/oracle`, built offline from
/// the cargo registry; skipped when cargo or the crates are missing).
#[test]
fn the_rust_crates_agree_on_words_sentences_and_lines() {
    let manifest = common::root().join("compiler/tests/unicode/tools/oracle/Cargo.toml");
    let target = common::scratch("unicode-oracle");
    let o = Command::new("cargo")
        .args(["run", "--release", "--offline", "--quiet", "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", &target)
        .output();
    match o {
        Ok(o) if o.status.success() => assert_oracle(&common::text(&o.stdout), "expected.txt", "tools/oracle"),
        Ok(o) => eprintln!("skipped: the oracle did not build offline: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")),
        Err(_) => eprintln!("skipped: no cargo"),
    }
    let _ = std::fs::remove_dir_all(&target);
}

/// ICU's line breaks (`tools/golden_icu_line.js`) need Chrome's `Intl.v8BreakIterator`: node has none, so this only runs where there is one.
#[test]
fn icu_agrees_on_lines_where_it_can() {
    if !node() {
        return eprintln!("skipped: no node");
    }
    let script = common::root().join("compiler/tests/unicode/tools/golden_icu_line.js");
    if let Some(out) = oracle("node", &[&script.to_string_lossy()]) {
        assert_oracle(&out, "expected.txt", "golden_icu_line.js");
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

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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
