//! `std.toml` (6.6): the package `tests/toml` reads the documents of `cases.json` (the specification's examples, one per rule and mistake, random valid documents, mutations of
//! them, hostile shapes) and prints what `std.toml` answers and what `toml.write` makes of it; `expected.txt` holds the lines, the same on the interpreter, natively
//! (1, 2 and 8 threads) and on wasm. `tools/golden_toml.py` checks them against Python's `tomllib` (skipped without Python 3.11). The laws and the hand-written
//! cases (`src/props.sq`) run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/toml"), &dir);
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

/// The program and the lines it must print: TOML 1.0 (`src/main.sq`, `expected.txt`) or TOML 1.1 (`src/main11.sq`, `expected11.txt`, 6.6d1).
const EDITIONS: [(&str, &str); 2] = [("src/main.sq", "expected.txt"), ("src/main11.sq", "expected11.txt")];

fn expected(file: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/toml").join(file)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str, file: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(file);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/toml/{file}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_answers_are_the_same_on_the_interpreter() {
    let dir = package("toml-interp");
    for (main, file) in EDITIONS {
        let o = common::siq_in(&dir, &["run", main]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{main}");
        assert_lines(&o.stdout, &format!("interpreter, {main}"), file);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `std.toml` reads exactly the documents Python's `tomllib` reads, with the same values (the differences it documents are named by the script).
#[test]
fn python_agrees_with_the_expected_lines() {
    let script = common::root().join("compiler/tests/toml/tools/golden_toml.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).args(["-c", "import tomllib"]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(&script).output().unwrap();
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        // TOML 1.1 (`--v11`): status 77 is a `tomllib` that reads 1.0 only, which skips this part.
        let ran = Command::new(cmd).arg(&script).arg("--v11").output().unwrap();
        match ran.status.code() {
            Some(0) => {}
            Some(77) => eprintln!("skipped TOML 1.1: {}", String::from_utf8_lossy(&ran.stderr).trim()),
            _ => panic!("{}", String::from_utf8_lossy(&ran.stderr)),
        }
        return;
    }
    eprintln!("skipped: no Python 3.11 with tomllib");
}

#[test]
fn the_laws_and_the_known_cases_hold() {
    let dir = package("toml-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_answers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("toml-native");
    let exe = dir.join(if cfg!(windows) { "answers.exe" } else { "answers" });
    for (main, file) in EDITIONS {
        let o = common::siq_in(&dir, &["build", main, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "2", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{main}, {threads} threads");
            assert_lines(&common::text(&ran.stdout), &format!("native, {main}, {threads} threads"), file);
        }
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
    let dir = package("toml-wasm");
    let module = dir.join("answers.wasm");
    for (main, file) in EDITIONS {
        let o = common::siq_in(&dir, &["build", main, "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        match runtime() {
            None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
            Some(cmd) => {
                let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
                assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{main}");
                assert_lines(&common::text(&ran.stdout), &format!("wasm, {main}"), file);
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
