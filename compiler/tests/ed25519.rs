//! Ed25519 of `std.crypto` (9.171, RFC 8032): the package `tests/ed25519` prints one line for each case (`src/main.sq`, written by
//! `tools/gen_cases.py`) and `expected.txt` holds the lines, the same on the interpreter (the cheap cases: `expected_fast.txt`), natively
//! and on wasm. The answers are those of OpenSSL (the `cryptography` package) for keys, signatures and every verdict, and of
//! `tools/ed_ref.py` (a plain-integer reference after RFC 8032 section 6) for the keys of small order, which the strict rule of
//! `crypto.ed25519_verify` refuses and OpenSSL's equation takes; the generator lists those divergences and stops at any other.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/ed25519"), &dir);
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
    std::fs::read_to_string(common::root().join("compiler/tests/ed25519").join(file)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str, file: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(file);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/ed25519/{file}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

/// The five vectors of RFC 8032 7.1, the edge cases of the verifier and a few random keys, on the interpreter.
#[test]
fn the_cheap_answers_are_the_same_on_the_interpreter() {
    let dir = package("ed25519-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter", "expected_fast.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The committed files are what the generator writes from OpenSSL and the reference (it needs Python with `cryptography`).
#[test]
fn openssl_agrees_with_the_expected_lines() {
    let script = common::root().join("compiler/tests/ed25519/tools/gen_cases.py");
    for cmd in ["python3", "python"] {
        let Ok(o) = Command::new(cmd).args(["-c", "import cryptography.hazmat.primitives.asymmetric.ed25519"]).output() else { continue };
        if !o.status.success() {
            continue;
        }
        let ran = Command::new(cmd).arg("-I").arg(&script).arg("--check").output().unwrap();
        assert!(ran.status.success(), "{}{}", String::from_utf8_lossy(&ran.stdout), String::from_utf8_lossy(&ran.stderr));
        return;
    }
    eprintln!("skipped: no Python with the cryptography package");
}

/// Everything, natively: 2,000 keys and signatures against OpenSSL, every bit of a signature, a key and a message flipped, and 100,000
/// damaged inputs of which none may verify.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_answers_are_the_same_natively() {
    let dir = package("ed25519-native");
    let exe = dir.join(if cfg!(windows) { "answers.exe" } else { "answers" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).arg("full")).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "native", "expected.txt");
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
    let dir = package("ed25519-wasm");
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
