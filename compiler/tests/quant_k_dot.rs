//! Fused K-quant dot products and matvec in `std.quant` (`dot_q4_k`, `dot_q6_k`, `matvec_q4_k`, `matvec_q6_k`):
//! verifies bit-exactness against `std.gguf.dequant_block` + index-order `F32` dot and against the independent Python reference
//! (`compiler/tests/quant/tools/check_kquant_dot.py`, reusing `compiler/tests/tools/gen_kquant.py`), edge F16 scales and quantized
//! extremes, and non-panicking error paths on the interpreter, natively (`--check-leaks`), and on wasm.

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

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = std::fs::read_to_string(common::root().join(CHECK).join("expected_kquant_dot.txt"))
        .unwrap()
        .replace("\r\n", "\n");
    if got != want {
        let first = got
            .lines()
            .zip(want.lines())
            .position(|(a, b)| a != b)
            .unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: output differs from {CHECK}/expected_kquant_dot.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn kquant_dot_props_pass_on_interpreter_and_native() {
    let dir = package("quant-k-dot-props");
    let o = common::siq_in(&dir, &["test", "src/kquant_dot_props.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let n = common::siq_in(&dir, &["test", "--native", "src/kquant_dot_props.sq"]);
    assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
    assert!(n.stdout.contains(" passed, 0 failed"), "{}", n.stdout);
    assert!(n.stderr.contains("native: ") && n.stderr.contains("tests ran natively"), "{}", n.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn kquant_dot_cases_match_reference_on_interpreter() {
    let dir = package("quant-k-dot-interp");
    let o = common::siq_in(&dir, &["run", "src/kquant_dot_cases.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn kquant_dot_cases_match_reference_natively() {
    let dir = package("quant-k-dot-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/kquant_dot_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).current_dir(&dir)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "native");
    let _ = std::fs::remove_dir_all(&dir);
}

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
fn kquant_dot_cases_match_reference_on_wasm() {
    let dir = package("quant-k-dot-wasm");
    let module = dir.join("run.wasm");
    let o = common::siq_in(&dir, &["build", "src/kquant_dot_cases.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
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
