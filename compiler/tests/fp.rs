//! `std.fp` (8.2), the low-precision floats: FP16, BF16, OFP8 E4M3 and E5M2, FP6, FP4, the scale E8M0 and the block formats MXFP8, MXFP6, MXFP4 and NVFP4.
//!
//! The package `tests/fp` prints digests of 614 sections (every code of every format; every structured input and 200,000 random F32 patterns for
//! every format, rounding mode, overflow rule and reading of the specifications; random MX blocks and NVFP4 tensors; every pair of codes of E2M1, E2M3, E3M2, E4M3 and E5M2 through `mul_with` and `add_with` in five rounding modes, native and saturating, `tools/fppair.py`; one rounding of exact values, exact dot products: `tools/fpexact.py`; MXINT8: `tools/fpint8.py`): `expected_fp.txt` holds the
//! lines, made by `tools/gen_fp.py` from an independent oracle (`tools/fporacle.py`, `tools/fpmx.py`: Fractions and the formulas of the OCP
//! texts), and they must be the same on the interpreter, natively (1, 2 and 8 threads), on `wasm`, and under qemu for `linux-arm64` and
//! `linux-riscv64` where it is there. `golden/*.txt.gz` hold every code's F32 bits and the MX and NVFP4 vectors in full: `src/golden.sq`
//! compares them entry by entry (interpreter and native, they need files). `src/props.sq` holds the hand-derived cases and laws.
//! Python, where there is one, makes the oracle's lines again for a subset (`SIQ_FP_ORACLE=1`: all of them) and cross-checks the oracle
//! with numpy and torch (`tools/crosscheck_fp.py`).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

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

const CHECK: &str = "compiler/tests/fp";
const MAIN: &str = "src/main.sq";

fn expected() -> String {
    std::fs::read_to_string(common::root().join(CHECK).join("expected_fp.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected_fp.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_digests_are_the_same_on_the_interpreter() {
    let dir = package("fp-interp");
    let o = common::siq_in(&dir, &["run", MAIN]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_hand_derived_cases_hold() {
    let dir = package("fp-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_golden_tables_match_entry_by_entry_on_the_interpreter() {
    let dir = package("fp-golden");
    let o = common::siq_in(&dir, &["run", "src/golden.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("decode table: 131984 entries, 0 differ"), "{}", o.stdout);
    assert!(o.stdout.contains("block vectors: 72 vectors, 0 differ"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_digests_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("fp-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", MAIN, "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_golden_tables_match_entry_by_entry_natively() {
    let dir = package("fp-golden-native");
    let exe = dir.join(if cfg!(windows) { "golden_run.exe" } else { "golden_run" });
    let o = common::siq_in(&dir, &["build", "src/golden.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).current_dir(&dir)).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{out}");
    assert!(out.contains("decode table: 131984 entries, 0 differ") && out.contains("block vectors: 72 vectors, 0 differ"), "{out}");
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
fn the_digests_are_the_same_on_wasm() {
    let dir = package("fp-wasm");
    let module = dir.join("run.wasm");
    let o = common::siq_in(&dir, &["build", MAIN, "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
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

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

/// The programs built for `linux-arm64` and `linux-riscv64` print the same lines under qemu-user (skipped where it is missing).
#[test]
fn the_digests_are_the_same_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = package("fp-qemu");
        let exe = dir.join("run");
        let o = common::siq_in(&dir, &["build", MAIN, "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let ran = common::output_within(Command::new(&qemu).arg(&exe).env("SIQ_THREADS", "1")).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "on {target}");
        assert_lines(&common::text(&ran.stdout), &format!("{target} under {qemu}"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

fn python() -> Option<&'static str> {
    ["python", "python3"].into_iter().find(|p| Command::new(p).arg("-c").arg("import fractions, gzip").output().is_ok_and(|o| o.status.success()))
}

/// The oracle (Fractions, no library) makes the committed lines again: the 4- and 6-bit formats and the NVFP4 section by default, every file with
/// `SIQ_FP_ORACLE=1` (about four minutes).
#[test]
fn the_oracle_makes_the_committed_lines_again() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    let tools = common::root().join(CHECK).join("tools");
    if std::env::var("SIQ_FP_ORACLE").is_ok_and(|v| v == "1") {
        let o = common::output_within(Command::new(py).arg("-I").arg(tools.join("gen_fp.py")).arg("--check").arg(common::root().join(CHECK))).unwrap();
        let out = common::text(&o.stdout);
        assert!(o.status.success() && out.contains("golden files are current"), "{out}{}", common::text(&o.stderr));
        return;
    }
    let o = common::output_within(Command::new(py).current_dir(&tools).arg("gen_fp.py").args(["--only", "e2m1", "e2m3", "e3m2", "e8m0", "nvfp4"])).unwrap();
    assert!(o.status.success(), "{}", common::text(&o.stderr));
    let want = expected();
    let got = common::text(&o.stdout).replace("\r\n", "\n");
    for line in got.lines() {
        assert!(want.lines().any(|l| l == line), "the oracle's line is not in expected_fp.txt: {line}");
    }
    assert!(got.lines().count() > 100);
}

/// numpy's float16 and torch's bfloat16, float8_e4m3fn, float8_e5m2 and float8_e8m0fnu, where installed, agree with the oracle on every code
/// and on structured and random inputs (nothing is installed by the test; the script says what was there).
#[test]
fn the_oracle_agrees_with_numpy_and_torch_where_they_are_installed() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    if !Command::new(py).arg("-c").arg("import numpy").output().is_ok_and(|o| o.status.success()) {
        eprintln!("skipped: no numpy");
        return;
    }
    let tools = common::root().join(CHECK).join("tools");
    let o = common::output_within(Command::new(py).current_dir(&tools).arg("crosscheck_fp.py")).unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success(), "{out}{}", common::text(&o.stderr));
    assert!(out.contains("numpy float16 convert") && out.contains(" 0 differ"), "{out}");
}
