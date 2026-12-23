//! `std.unicode` bidirectional text (6.6c4, UAX #9): the package `tests/bidi` prints a checksum of the Bidi_Class of every code point (blocks of
//! 65536) and of the levels, the visual order and the paragraph levels of pseudo-random texts of every class (six pools, the base direction
//! automatic, left to right and right to left: 360,000 texts), `expected.txt`; the same on the interpreter (`expected_quick.txt`: 200 texts
//! a pool and every 16th code point, because the interpreter is slow), natively and on wasm. The Rust crate unicode-bidi 0.3.18 (Unicode 16.0.0,
//! `tools/oracle`, built offline from the cargo registry) prints the same lines from the other side. The official BidiCharacterTest.txt of Unicode
//! 16.0.0 is a CI test (5.6f10): `src/official.sq` runs every 40th of its 91,707 tests, compacted in `src/bididata.sq` by `tools/conformance.py` (the
//! file is private and not in the repository); `src/full.sq` runs the whole file when the maintainer's archive is there. The official BidiTest.txt (770,241 tests on
//! sequences of Bidi_Class values, each class stood for by a code point) is the same: `src/official_classes.sq` runs a sample (`src/biditest.sq`) and `src/full_classes.sq` the whole file. The hand-written cases and the laws (`src/props.sq`, with a `fuzz` block) run on the
//! interpreter. The tables are made by `tests/unicode/tools/gen_unicode.py`, which `tests/unicode.rs` runs again.

mod common;

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/bidi"), &dir);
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
    std::fs::read_to_string(common::root().join("compiler/tests/bidi").join(name)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, name: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(name);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/bidi/{name}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

/// Every line an oracle prints is the line of `expected.txt` with the same tag and block.
fn assert_oracle(out: &str, what: &str) {
    let want: HashMap<String, String> = expected("expected.txt").lines().map(|l| (l.rsplit_once(' ').unwrap().0.to_string(), l.to_string())).collect();
    let mut n = 0;
    for l in out.replace("\r\n", "\n").lines() {
        let key = l.rsplit_once(' ').unwrap().0;
        match want.get(key) {
            None => panic!("{what}: a line without a counterpart in expected.txt: {l}"),
            Some(w) => assert_eq!(w, l, "{what}: differs from expected.txt"),
        }
        n += 1;
    }
    assert!(n >= 80, "{what}: only {n} lines");
}

#[test]
fn the_answers_are_the_same_on_the_interpreter() {
    let dir = package("bidi-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--", "quick"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_quick.txt", "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_known_cases_the_laws_and_the_fuzz_block_hold() {
    let dir = package("bidi-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The official BidiCharacterTest of Unicode 16.0.0: the compacted sample passes in full, on the interpreter.
#[test]
fn the_official_bidi_character_test_sample_passes() {
    let dir = package("bidi-official");
    let o = common::siq_in(&dir, &["test", "src/official.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The official BidiTest of Unicode 16.0.0 (770,241 tests on class sequences, 5.6f10): the compacted sample passes in full, on the interpreter.
#[test]
fn the_official_bidi_test_sample_passes() {
    let dir = package("bidi-classes");
    let o = common::siq_in(&dir, &["test", "src/official_classes.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The whole BidiTest.txt (770,241 tests), built natively, when the maintainer's archive is in the tree (it is private: skipped otherwise).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_whole_official_bidi_test_passes_when_it_is_there() {
    let zip = common::root().join("docs/kituplar/serbest5/unicode-16.0.0-ucd.zip");
    let py = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false));
    let Some(py) = py.filter(|_| zip.exists()) else { return eprintln!("skipped: the Unicode archive is private and not in this tree") };
    let dir = package("bidi-classes-full");
    let file = dir.join("BidiTest.txt");
    let code = "import sys,zipfile;open(sys.argv[2],'wb').write(zipfile.ZipFile(sys.argv[1]).read('BidiTest.txt'))";
    let x = Command::new(py).args(["-I", "-c", code]).arg(&zip).arg(&file).output().unwrap();
    assert!(x.status.success(), "{}", String::from_utf8_lossy(&x.stderr));
    let exe = dir.join(if cfg!(windows) { "full_classes.exe" } else { "full_classes" });
    let o = common::siq_in(&dir, &["build", "src/full_classes.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = Command::new(&exe).arg(&file).output().unwrap();
    let out = common::text(&ran.stdout);
    assert!(ran.status.success() && out.contains("bidi classes 770241 tests 0 failed"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The whole official file (91,707 tests), built natively, when the maintainer's archive is in the tree (it is private: skipped otherwise).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_whole_official_bidi_character_test_passes_when_it_is_there() {
    let zip = common::root().join("docs/kituplar/serbest5/unicode-16.0.0-ucd.zip");
    let py = ["python3", "python"].into_iter().find(|p| Command::new(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false));
    let Some(py) = py.filter(|_| zip.exists()) else { return eprintln!("skipped: the Unicode archive is private and not in this tree") };
    let dir = package("bidi-full");
    let file = dir.join("BidiCharacterTest.txt");
    let code = "import sys,zipfile;open(sys.argv[2],'wb').write(zipfile.ZipFile(sys.argv[1]).read('BidiCharacterTest.txt'))";
    let x = Command::new(py).args(["-I", "-c", code]).arg(&zip).arg(&file).output().unwrap();
    assert!(x.status.success(), "{}", String::from_utf8_lossy(&x.stderr));
    let exe = dir.join(if cfg!(windows) { "full.exe" } else { "full" });
    let o = common::siq_in(&dir, &["build", "src/full.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = Command::new(&exe).arg(&file).output().unwrap();
    let out = common::text(&ran.stdout);
    assert!(ran.status.success() && out.contains("91707 tests 0 failed"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The Rust crate unicode-bidi 0.3.18 gives the same classes and the same levels, orders and paragraph levels for the same texts (built offline
/// from the cargo registry; skipped when cargo or the crate is missing).
#[test]
fn the_rust_crate_agrees() {
    let manifest = common::root().join("compiler/tests/bidi/tools/oracle/Cargo.toml");
    let target = common::scratch("bidi-oracle");
    let o = Command::new("cargo")
        .args(["run", "--release", "--offline", "--quiet", "--manifest-path"])
        .arg(&manifest)
        .env("CARGO_TARGET_DIR", &target)
        .output();
    match o {
        Ok(o) if o.status.success() => assert_oracle(&common::text(&o.stdout), "tools/oracle"),
        Ok(o) => eprintln!("skipped: the oracle did not build offline: {}", String::from_utf8_lossy(&o.stderr).lines().last().unwrap_or("")),
        Err(_) => eprintln!("skipped: no cargo"),
    }
    let _ = std::fs::remove_dir_all(&target);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_answers_are_the_same_natively() {
    let dir = package("bidi-native");
    let exe = dir.join(if cfg!(windows) { "bidi.exe" } else { "bidi" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "expected.txt", "native");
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
    let dir = package("bidi-wasm");
    let module = dir.join("bidi.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = common::output_within(Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("quick")).unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected_quick.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
