//! `match` and chains of equality tests as one dispatch (9.61): the optimizer turns a run of tests of one value into a `switch` (a binary
//! search natively, a text is switched on its length first). `tests/dispatch/dispatch.sq` has the shapes the pass must keep (tags that are not
//! contiguous, negative and huge literals, `Char` and `U8` with ranges between the arms, empty and one-arm matches, the same constant twice,
//! a wildcard in the middle, guards that fall through, texts with common prefixes, an `else if` chain with a call in it, a wide enum) and
//! prints six lines (`dispatch.out`, made by the interpreter before the change): they must be the same on the interpreter, natively with and
//! without the optimizer, on wasm and under qemu for `linux-arm64` and `linux-riscv64` where it is there.

mod common;

use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("dispatch/dispatch.sq");
const WANT: &str = include_str!("dispatch/dispatch.out");

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    let got = common::interp_named("dispatch.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_same_with_and_without_the_optimizer() {
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("dispatch", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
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
fn wasm_prints_the_same() {
    let Some(cmd) = wasm_runtime() else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
        return;
    };
    let bytes = common::build_target("dispatch.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("dispatch-wasm");
    let path = dir.join("dispatch.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}

/// `qemu-aarch64` or `qemu-riscv64` (the static user-mode emulators), by name.
fn emulator(names: &[&str]) -> Option<String> {
    names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())).map(|n| n.to_string())
}

/// The programs built for `linux-arm64` and `linux-riscv64` print the same lines under qemu-user (skipped where it is missing).
#[test]
fn arm64_and_riscv64_print_the_same_under_qemu() {
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = emulator(&names) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let dir = common::program("dispatch.sq", &lf(SRC));
        let exe = dir.join("run");
        let o = common::siq_in(&dir, &["build", "dispatch.sq", "--target", target, "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        let ran = common::output_within(Command::new(&qemu).arg(&exe).env("SIQ_THREADS", "1")).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "on {target}");
        assert_eq!(lf(&common::text(&ran.stdout)), lf(WANT), "{target} under {qemu}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
