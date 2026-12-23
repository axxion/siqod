//! The functions that 7.14 added to `std.math`: `tanh sinh cosh asinh acosh atanh erf erfc log2 log10 log1p exp2 expm1 hypot fmod rem` (and the
//! method forms, `copysign`, `signum`, `round_half_even`, `is_inf`), all deterministic: fixed algorithms, no `libm`, no fused multiply-add.
//!
//! The package `tests/mathfn` prints 32 digest lines (per function the results over 3000 arguments drawn by a fixed generator, and over about 70 special
//! values: zeros, infinities, NaN, the edges of every branch). `expected_math.txt` holds the lines: the program's own output, accepted only after
//! `tools/measure_math.py` (mpmath at 60 digits, exact Fractions for `fmod` and `rem`) found every function within 2 ulp of the correctly rounded result
//! (the committed table in `docs/tasks.md` is the 10^6-argument run); they must be the same on the interpreter, natively (1, 2 and 8 threads), on `wasm`
//! and under qemu for `linux-arm64` and `linux-riscv64` where it is there. `src/props.sq` holds the special values of IEEE 754 and C99, exact cases,
//! the odd and even symmetry and the monotonicity (`prop`).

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

const CHECK: &str = "compiler/tests/mathfn";
const MAIN: &str = "src/main.sq";

fn expected() -> String {
    std::fs::read_to_string(common::root().join(CHECK).join("expected_math.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected_math.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_lines_are_the_same_on_the_interpreter() {
    let dir = package("mathfn-interp");
    let o = common::siq_in(&dir, &["run", MAIN]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_hand_derived_cases_hold() {
    let dir = package("mathfn-props");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_lines_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("mathfn-native");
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
    let dir = package("mathfn-wasm");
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
        let dir = package("mathfn-qemu");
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
    ["python", "python3"].into_iter().find(|p| Command::new(p).arg("-c").arg("import mpmath").output().is_ok_and(|o| o.status.success()))
}

/// The accuracy oracle (mpmath, exact Fractions) finds every function within 2 ulp of the correctly rounded result over 1,500 drawn arguments each
/// (`SIQ_MATH_N` for more; the 10^6 run is `python tools/measure_math.py --exe PROGRAM --n 1000000`).
#[test]
fn every_function_is_within_two_ulp_of_the_correctly_rounded_result() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python with mpmath");
        return;
    };
    let n = std::env::var("SIQ_MATH_N").unwrap_or_else(|_| "1500".into());
    let dir = package("mathfn-oracle");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", MAIN, "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let script = common::root().join(CHECK).join("tools").join("measure_math.py");
    let o = common::output_within(Command::new(py).arg("-I").arg(script).arg("--exe").arg(&exe).args(["--n", &n, "--limit", "2"])).unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success() && out.contains("all within"), "{out}{}", common::text(&o.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
