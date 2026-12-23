//! 7.1 and 7.2: a NaN reads out of a float as one pattern (`0x7FF8000000000000`, `0x7FC00000` for `F32`) whatever made it, and floats
//! have the IEEE 754 totalOrder wherever a program orders them (`sort`, `min`, `max`, `sort_by`, `Ord.cmp`, the keys of `Map`,
//! `OrdMap` and `Set`) while the operators stay IEEE. The package `tests/float_order` prints one line per case; the same lines
//! are expected on the interpreter, native code (1, 2 and 8 threads), `wasm`, linux-arm64 and linux-riscv64 (under qemu on Linux).
//! `src/buf_main.sq` (the bytes of a `Buf` that held a NaN) needs the SIMD vectors, so it is not built for `wasm`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/float_order"), &dir);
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

fn expected(name: &str) -> Vec<String> {
    let text = std::fs::read_to_string(common::root().join("compiler/tests/float_order").join(name)).unwrap().replace("\r\n", "\n");
    text.lines().map(String::from).collect()
}

fn assert_lines(out: &str, name: &str, what: &str) {
    assert_eq!(out.lines().map(String::from).collect::<Vec<_>>(), expected(name), "{what}: the lines differ from {name}");
}

const PROGRAMS: [(&str, &str); 2] = [("src/main.sq", "expected.txt"), ("src/buf_main.sq", "expected_buf.txt")];

#[test]
fn the_interpreter_reads_one_nan_and_orders_floats() {
    let dir = package("float-order-interp");
    for (src, want) in PROGRAMS {
        for extra in [None, Some("--no-opt")] {
            let mut args = vec!["run", src];
            args.extend(extra);
            let o = common::siq_in(&dir, &args);
            assert_eq!((o.status, o.stderr.as_str()), (0, ""));
            assert_lines(&o.stdout, want, &format!("interpreter {src} {extra:?}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_gives_the_same_lines_whatever_the_threads() {
    let dir = package("float-order-native");
    for (src, want) in PROGRAMS {
        let exe = dir.join(if cfg!(windows) { "fo.exe" } else { "fo" });
        let o = common::siq_in(&dir, &["build", src, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "2", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{src} on {threads} threads");
            assert_lines(&common::text(&ran.stdout), want, &format!("native {src} {threads} threads"));
        }
    }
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
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn wasm_gives_the_same_lines() {
    let dir = package("float-order-wasm");
    let module = dir.join("fo.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match wasm_runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The first of the emulators that is installed (or none), for a target that needs one on this host.
fn qemu(names: &[&str], native: bool) -> Option<Vec<String>> {
    if native {
        return Some(vec![]);
    }
    if !cfg!(target_os = "linux") {
        return None;
    }
    names.iter().find(|q| Command::new(q).arg("--version").output().is_ok_and(|o| o.status.success())).map(|q| vec![q.to_string()])
}

fn linux_image(tag: &str, target: &str, runner: Option<Vec<String>>) {
    let dir = package(tag);
    for (src, want) in PROGRAMS {
        let exe = dir.join("fo-image");
        let o = common::siq_in(&dir, &["build", src, "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        match &runner {
            None => eprintln!("skipped: no host or emulator for {target}"),
            Some(r) => {
                let mut c = match r.split_first() {
                    Some((q, rest)) => {
                        let mut c = Command::new(q);
                        c.args(rest).arg(&exe);
                        c
                    }
                    None => Command::new(&exe),
                };
                let ran = c.output().unwrap();
                assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{target} {src}");
                assert_lines(&common::text(&ran.stdout), want, &format!("{target} {src}"));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn linux_arm64_gives_the_same_lines() {
    linux_image("float-order-arm64", "linux-arm64", qemu(&["qemu-aarch64-static", "qemu-aarch64"], cfg!(all(target_os = "linux", target_arch = "aarch64"))));
}

#[test]
fn linux_riscv64_gives_the_same_lines() {
    linux_image("float-order-riscv64", "linux-riscv64", qemu(&["qemu-riscv64-static", "qemu-riscv64"], cfg!(all(target_os = "linux", target_arch = "riscv64"))));
}
