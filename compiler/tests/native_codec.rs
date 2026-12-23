//! `siq test --native` on a small codec (a tag, a length and bytes, base-128 numbers; round trips of a seeded generator over the whole range of `Int`,
//! truncations and bad lengths): an outside writer saw the native test program of such a package stop with status -1073741819 (0xC0000005) on
//! Windows while the interpreter passed it. The same compiler built on the same files could not be made to do that (the exact program, 75 fresh builds, 150
//! runs in a row, 360 in parallel), so this test holds what must stay true: every test runs natively, none falls back to the interpreter, and the verdicts are
//! the interpreter's. `u64_text` is the other half of that report: a `U64` is text of its unsigned value on every backend.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    let from = common::root().join("compiler/tests/native_codec");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::copy(from.join("siq.toml"), dir.join("siq.toml")).unwrap();
    std::fs::copy(from.join("src/main.sq"), dir.join("src/main.sq")).unwrap();
    dir
}

fn verdicts(stdout: &str) -> Vec<String> {
    let mut v: Vec<String> = stdout
        .lines()
        .filter(|l| l.starts_with("ok ") || l.starts_with("FAIL "))
        .map(|l| l.split(" (").next().unwrap().to_string())
        .collect();
    v.sort();
    v
}

#[test]
fn every_test_of_a_codec_runs_natively_and_agrees_with_the_interpreter() {
    let dir = package("native-codec");
    let n = common::siq_in(&dir, &["test", "--native", "--jobs", "3"]);
    assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
    assert!(n.stderr.contains("native: 3 of 3 tests ran natively") && n.stderr.contains("0 ran on the interpreter"), "{}", n.stderr);
    assert!(n.stdout.contains("3 passed, 0 failed"), "{}", n.stdout);
    let i = common::siq_in(&dir, &["test"]);
    assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
    assert_eq!(verdicts(&n.stdout), verdicts(&i.stdout));
    let _ = std::fs::remove_dir_all(&dir);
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

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// A `U64` above 2^63 - 1 is text of its unsigned value (`{x}`, `to_str`, in a list or a tuple), and `fixint` carries the bits of a negative `Int` as one; the `Int` itself stays signed.
#[test]
fn a_u64_prints_as_an_unsigned_number_on_every_backend() {
    let src = lf(include_str!("lib/u64_text.sq"));
    let want = lf(include_str!("lib/u64_text.out"));
    let got = common::interp_named("u64_text.sq", &src, &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("u64_text", &src, &[]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "native");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target("u64_text.sq", &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
        let dir = common::scratch("u64-text-wasm");
        let path = dir.join("u64_text.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// A negative `Int` does not convert to `U64`: the trap names the `Int` it was given, which is a signed number on purpose (the source of the conversion).
#[test]
fn a_negative_int_does_not_convert_to_u64_and_the_trap_names_the_int() {
    let src = "fn main() {\n    let i = 0 - 3875493149215573712\n    let z = i.to[U64]()\n    print(\"{z}\")\n}\n";
    let err = common::interp_named("neg_u64.sq", src, &[], &[]).unwrap_err();
    assert!(err.contains("-3875493149215573712 does not fit in U64"), "{err}");
}
