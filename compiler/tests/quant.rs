//! `std.quant` (9.819): the package `tests/quant` runs known answers of the fused `Q8_0` and `Q4_0` dot products, `matvec`, `rmsnorm`, `softmax`, `exp`, `silu`, `gelu` and the logits digest;
//! every line is a digest of result bits and `expected_*.txt` is what `tools/gen_quant.py` writes from a model of the contract that shares no code with the library (Python integers and
//! `struct`-rounded singles). The same lines on the interpreter (`small`), natively with 1, 2 and 8 threads and on wasm (`full`); the laws (`src/quant_props.sq`) on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/quant";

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

fn assert_lines(out: &str, what: &str, n: &str) {
    let got = out.replace("\r\n", "\n");
    let want = std::fs::read_to_string(common::root().join(CHECK).join(format!("expected_{n}.txt"))).unwrap().replace("\r\n", "\n");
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
fn the_cases_are_the_same_on_the_interpreter() {
    let dir = package("quant-interp");
    let o = common::siq_in(&dir, &["run", "src/quant_cases.sq", "--", "small"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter", "small");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.820b: the vector kernels (`U8x16.dot_i8`, `I32x4.sum`) against the loops of the contract on 1,000 random rows of each format, and the digest of the results against the model of `tools/gen_quant.py`.
#[test]
fn the_vector_kernels_equal_the_loops_on_the_interpreter() {
    let dir = package("quant-kernels-interp");
    let o = common::siq_in(&dir, &["run", "src/quant_cases.sq", "--", "kernels_small"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter", "kernels_small");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_values_hold() {
    let dir = package("quant-props");
    let o = common::siq_in(&dir, &["test", "src/quant_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("quant-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/quant_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).arg("full").current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"), "full");
    }
    // The vector kernels equal the loops on 10,000 random rows of each format (the line also holds the digest the model gives).
    let ran = common::output_within(Command::new(&exe).arg("kernels").current_dir(&dir)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "kernels");
    assert_lines(&common::text(&ran.stdout), "native kernels", "kernels");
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
    let dir = package("quant-wasm");
    let module = dir.join("run.wasm");
    let o = common::siq_in(&dir, &["build", "src/quant_cases.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("full").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm", "full");
            // On wasm the kernels are the scalar loops (no vectors there): the same digests, so the model agrees with both.
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).arg("kernels").output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm kernels", "kernels");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
