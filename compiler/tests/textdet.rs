//! The text path gives the same bytes on every target (5.6f10, the audit of research #13). The research asks for no floating point in the text core, so that
//! FMA or a reordering cannot change a glyph from one architecture to the next; Siqod's `Float` is IEEE and the compiler never fuses or reorders it, and this suite is the proof
//! that it holds where it matters: the package `tests/textdet` draws every glyph of Inter Regular, Inter SemiBold, Noto Sans Hebrew and Noto Sans at 11, 14, 18, 32 and 72 pixels with
//! `Canvas.text` (the quarter-pixel phases, the strips, the blending, in the encoded and the linear space) and mixed-script lines in both directions the way the painter draws
//! them, and prints a SHA-256 for each face and size. `expected.txt` holds the lines; the interpreter (every 16th glyph, `expected_quick.txt`), native code on this host, `wasm` (node or wasmtime), AArch64 and
//! RISC-V Linux (under qemu-user on a Linux host) must all give those bytes, and a run on the Mac (AArch64 macOS) is the native test there. `docs/verification.md` has the table of what was run.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/textdet"), &dir);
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

fn expected(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/textdet").join(name)).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, name: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected(name);
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/textdet/{name}, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_glyphs_are_the_same_on_the_interpreter() {
    let dir = package("textdet-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq", "--", "quick"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "expected_quick.txt", "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_glyphs_are_the_same_natively() {
    let dir = package("textdet-native");
    let exe = dir.join(if cfg!(windows) { "textdet.exe" } else { "textdet" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "expected.txt", "native");
    let quick = common::output_within(Command::new(&exe).arg("quick")).unwrap();
    assert_lines(&common::text(&quick.stdout), "expected_quick.txt", "native, quick");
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
fn the_glyphs_are_the_same_on_wasm() {
    let dir = package("textdet-wasm");
    let module = dir.join("textdet.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "expected.txt", "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

/// The programs built for `linux-arm64` and `linux-riscv64` print the same lines under qemu-user (skipped where it is missing; on an AArch64 Linux host the first runs directly).
#[test]
fn the_glyphs_are_the_same_on_arm64_and_riscv64() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let direct = cfg!(all(target_os = "linux", target_arch = "aarch64")) && target == "linux-arm64";
        let qemu = emulator(&names);
        if !direct && qemu.is_none() {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        }
        let dir = package("textdet-qemu");
        let exe = dir.join("run");
        let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let mut cmd = match (&qemu, direct) {
            (Some(q), false) => {
                let mut c = Command::new(q);
                c.arg(&exe);
                c
            }
            _ => Command::new(&exe),
        };
        let ran = common::output_within(cmd.env("SIQ_THREADS", "1")).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "on {target}");
        assert_lines(&common::text(&ran.stdout), "expected.txt", target);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
