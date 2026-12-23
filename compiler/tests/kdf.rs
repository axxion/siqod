//! The key derivation functions and password hashes of `std.crypto` (BLAKE2b, PBKDF2, scrypt, Argon2, PHC strings): the package `tests/kdf` prints one line for each of 347 cases
//! (`src/main.sq`, written by `tools/gen_cases.py`) and `expected.txt` holds the lines, the same on the interpreter (the cheap cases: `expected_fast.txt`), natively and on wasm. The
//! answers are RFC 7693, RFC 7914 and RFC 9106 vectors and sweeps computed by Python's hashlib (OpenSSL) and, for Argon2, by the `cryptography` package (OpenSSL's Argon2) or, without it,
//! by `tools/argon2_ref.py` (a second implementation in pure Python); the PHC strings are built in Python from the specification's format.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/kdf"), &dir);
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

fn expected(file: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/kdf").join(file)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str, file: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(file);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/kdf/{file}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cheap_answers_are_the_same_on_the_interpreter() {
    let dir = package("kdf-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter", "expected_fast.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The committed lines are what Python computes (hashlib, `cryptography`'s Argon2 or `argon2_ref.py`, the PHC format written out by the script).
#[test]
fn python_agrees_with_the_expected_lines() {
    let tools = common::root().join("compiler/tests/kdf/tools");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).args(["-c", "import hashlib; hashlib.scrypt"]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg(tools.join("gen_cases.py")).arg("--check").output().unwrap();
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        let ran = Command::new(cmd).arg(tools.join("argon2_ref.py")).output().unwrap();
        assert!(ran.status.success(), "{}", String::from_utf8_lossy(&ran.stderr));
        return;
    }
    eprintln!("skipped: no Python with hashlib.scrypt");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_answers_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("kdf-native");
    let exe = dir.join(if cfg!(windows) { "answers.exe" } else { "answers" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"), "expected.txt");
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
    let dir = package("kdf-wasm");
    let module = dir.join("answers.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm", "expected.txt");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The password hash readers never trap on hostile text (the fuzz blocks of `examples/fuzz/parsers.sq` replay their seeds).
#[test]
fn the_fuzz_blocks_of_the_password_readers_pass() {
    let dir = common::root().join("examples/fuzz");
    let o = common::siq_in(&dir, &["test", "parsers.sq", "--filter", "password"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
}
