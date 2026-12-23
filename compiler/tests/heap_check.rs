//! `std.heap` (7.11): the package `tests/heap_check` prints the named cases and long runs checked at every step against a model;
//! `expected.txt` holds the lines: the same on the interpreter, natively (1, 2 and 8 threads) and on wasm, and, where `qemu-aarch64`
//! or `qemu-riscv64` is there, on `linux-arm64` and `linux-riscv64`. The cases include a shortest-path search with the heap as its queue. The laws and the hand-written cases (`src/heap_props.sq`) run
//! on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str, rel: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(rel), &dir);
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

fn expected(rel: &str) -> String {
    std::fs::read_to_string(common::root().join(rel).join("expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, rel: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(rel);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {rel}/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

const CHECK: &str = "compiler/tests/heap_check";

fn main_of(_rel: &str) -> &'static str {
    "src/heap_cases.sq"
}

#[test]
fn the_cases_and_runs_are_the_same_on_the_interpreter() {
    let dir = package("heap_check-interp", CHECK);
    let o = common::siq_in(&dir, &["run", main_of(CHECK)]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, CHECK, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_cases_hold() {
    let dir = package("heap_check-props", CHECK);
    let o = common::siq_in(&dir, &["test", "src/heap_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_and_runs_are_the_same_natively_for_every_number_of_threads() {
    for (rel, tag) in [(CHECK, "heap_check-native")] {
        let dir = package(tag, rel);
        let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
        let o = common::siq_in(&dir, &["build", main_of(rel), "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "2", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{rel}, {threads} threads");
            assert_lines(&common::text(&ran.stdout), rel, &format!("{rel}: native, {threads} threads"));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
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
fn the_cases_and_runs_are_the_same_on_wasm() {
    for (rel, tag) in [(CHECK, "heap_check-wasm")] {
        let dir = package(tag, rel);
        let module = dir.join("run.wasm");
        let o = common::siq_in(&dir, &["build", main_of(rel), "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        match runtime() {
            None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
            Some(cmd) => {
                let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
                assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
                assert_lines(&common::text(&ran.stdout), rel, &format!("{rel}: wasm"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

/// The programs built for `linux-arm64` and `linux-riscv64` print the same lines under qemu-user (skipped where it is missing).
#[test]
fn the_cases_and_runs_are_the_same_on_arm64_and_riscv64_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        for (rel, tag) in [(CHECK, "heap_check-qemu")] {
            let dir = package(tag, rel);
            let exe = dir.join("run");
            let o = common::siq_in(&dir, &["build", main_of(rel), "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
            assert_eq!(o.status, 0, "{}", o.stderr);
            let ran = common::output_within(Command::new(&qemu).arg(&exe).env("SIQ_THREADS", "1")).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{rel} on {target}");
            assert_lines(&common::text(&ran.stdout), rel, &format!("{rel}: {target} under {qemu}"));
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}
