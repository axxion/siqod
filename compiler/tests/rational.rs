//! `std.rational` (8.18): the package `tests/rational` prints, for fractions a deterministic generator makes (zero, carries, 2^k +- 1, numbers
//! of 200 bits, negatives, unreduced forms), the result of every operation, the exact conversion of `Float`s, the rounding of `to_float`
//! at halves between two doubles, and the reading of text. `tools/golden_rational.py` writes the same lines with Python's
//! `fractions.Fraction`: the independent check, which this test runs when Python is there. `expected.txt` holds the lines: the same on the
//! interpreter, natively (1, 2 and 8 threads) and on wasm. The laws (`src/props.sq`) run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/rational"), &dir);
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

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/rational/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/rational/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_fractions_are_the_same_on_the_interpreter() {
    let dir = package("rational-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The lines are what Python's own integers, `decimal` and `fractions` give (skipped without Python).
#[test]
fn python_agrees_with_the_expected_lines() {
    let script = common::root().join("compiler/tests/rational/tools/golden_rational.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).arg("--version").output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(&script).output().unwrap();
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        assert_lines(&common::text(&ran.stdout), &format!("{cmd} (tools/golden_rational.py)"));
        return;
    }
    eprintln!("skipped: no Python");
}

#[test]
fn the_laws_hold() {
    let dir = package("rational-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_fractions_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("rational-native");
    let exe = dir.join(if cfg!(windows) { "fractions.exe" } else { "fractions" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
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
fn the_fractions_are_the_same_on_wasm() {
    let dir = package("rational-wasm");
    let module = dir.join("fractions.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Dividing by zero, and taking the reciprocal of zero, stop the program with a message and a status that is not 0 (as `/` of `Int`s does),
/// on the interpreter and natively.
#[test]
fn a_division_by_zero_stops_the_program() {
    let dir = package("rational-divzero");
    for file in ["divzero", "recip0"] {
        let o = common::siq_in(&dir, &["run", &format!("src/{file}.sq")]);
        assert_ne!(o.status, 0, "{file} on the interpreter");
        assert!(o.stderr.contains("rational: division by zero"), "{file}: {}", o.stderr);
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        {
            let exe = dir.join(if cfg!(windows) { format!("{file}.exe") } else { file.to_string() });
            let o = common::siq_in(&dir, &["build", &format!("src/{file}.sq"), "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{}", o.stderr);
            let ran = common::output_within(&mut Command::new(&exe)).unwrap();
            assert_ne!(ran.status.code(), Some(0), "{file} natively");
            assert!(String::from_utf8_lossy(&ran.stderr).contains("rational: division by zero"), "{file}: {}", String::from_utf8_lossy(&ran.stderr));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
