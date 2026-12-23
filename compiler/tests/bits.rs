//! The bit operations of the integer types (7.14): `popcount`, `leading_zeros`, `trailing_zeros`, `rotate_left`, `rotate_right`, `byte_swap`,
//! `reverse_bits` and the complement `~`, on `Int`, `I8`, `I16`, `I32`, `U8`, `U16`, `U32` and `U64`.
//!
//! The package `tests/bits` prints 64 digest lines (every type and operation over every single bit and its complement, the landmarks of every width
//! and 400 draws of a fixed generator, with rotations by 16 counts including 0, the width, negative and huge ones). `expected_bits.txt` holds the lines,
//! made by `tools/gen_bits.py` from a model in plain Python integers; they must be the same on the interpreter, natively, on `wasm` and under qemu for
//! `linux-arm64` and `linux-riscv64` where it is there. `src/props.sq` holds the laws and hand-derived cases.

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

const CHECK: &str = "compiler/tests/bits";
const MAIN: &str = "src/main.sq";

fn expected() -> String {
    std::fs::read_to_string(common::root().join(CHECK).join("expected_bits.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected_bits.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_lines_are_the_same_on_the_interpreter() {
    let dir = package("bits-interp");
    let o = common::siq_in(&dir, &["run", MAIN]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_hand_derived_cases_hold() {
    let dir = package("bits-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lines_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("bits-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", MAIN, "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    // With the optional CPU instructions switched off (`popcnt`): the software routines give the same lines.
    let ran = common::output_within(Command::new(&exe).arg("soft").env("SIQ_THREADS", "1")).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "soft");
    assert_lines(&common::text(&ran.stdout), "native, CPU instructions off");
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
fn the_lines_are_the_same_on_wasm() {
    let dir = package("bits-wasm");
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
fn the_lines_are_the_same_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = package("bits-qemu");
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
    ["python", "python3"].into_iter().find(|p| Command::new(p).arg("-c").arg("print(1)").output().is_ok_and(|o| o.status.success()))
}

/// The generator's model (plain Python integers) makes the committed program and lines again.
#[test]
fn the_model_makes_the_committed_files_again() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python");
        return;
    };
    let script = common::root().join(CHECK).join("tools").join("gen_bits.py");
    let o = common::output_within(Command::new(py).arg("-I").arg(script).arg("--check")).unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success() && out.contains("files are current"), "{out}{}", common::text(&o.stderr));
}
