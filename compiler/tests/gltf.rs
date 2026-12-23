//! `std.gltf` (C41): the package `tests/gltf` writes small models with a writer of its own (a triangle, strips and fans, every accessor format, sparse accessors, a skinned arm under
//! a scaled armature with STEP, LINEAR and CUBICSPLINE animations, materials with PNG and JPEG images, files beside a model, and 30 models that must be refused) and prints what
//! the reader gives; `expected.txt` holds the lines: the same on the interpreter, natively (1, 2 and 8 threads) and on wasm. The skinned arm is also checked against 4 by 4
//! matrices written again in the test. `src/gltf_tests.sq` has the tests that need files (a memory file system), the write-and-read-back properties, and the fuzz blocks
//! (a valid model with its binary part or the digits of its JSON damaged, and raw bytes).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/gltf"), &dir);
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

fn assert_lines(out: &str, what: &str) {
    let want = std::fs::read_to_string(common::root().join("compiler/tests/gltf/expected.txt")).unwrap().replace("\r\n", "\n");
    assert_eq!(out.replace("\r\n", "\n"), want, "{what}: the lines differ from tests/gltf/expected.txt");
}

#[test]
fn the_models_are_read_the_same_on_the_interpreter() {
    let dir = package("gltf-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_file_tests_the_properties_and_the_fuzz_seeds_pass() {
    let dir = package("gltf-tests");
    let o = common::siq_in(&dir, &["test", "src/gltf_tests.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_models_are_read_the_same_natively_for_every_number_of_threads() {
    let dir = package("gltf-native");
    let exe = dir.join(if cfg!(windows) { "gltf_check.exe" } else { "gltf_check" });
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
fn the_models_are_read_the_same_on_wasm() {
    let dir = package("gltf-wasm");
    let module = dir.join("gltf_check.wasm");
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
