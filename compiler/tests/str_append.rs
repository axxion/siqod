//! `s += x` and `s = s + x + y` grow a text in place when nothing else holds it (7.28a): the same output on every backend as
//! the compiler that copied the text at every step (`tests/lib/str_append.out`), and a cost that is linear in the number of
//! appends (N appends against 4N: a quadratic loop would cost 16 times as much, not 4).

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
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
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

const SRC: &str = include_str!("lib/str_append.sq");
const WANT: &str = include_str!("lib/str_append.out");
const SCALE: &str = include_str!("lib/str_append_scale.sq");

#[test]
fn appending_to_a_text_keeps_it_a_value_on_every_backend() {
    let (src, want) = (lf(SRC), lf(WANT));
    for flags in [vec![], vec!["--no-opt"]] {
        let got = common::interp_named("str_append.sq", &src, &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "interpreter {flags:?}");
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("str_append", &src, &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        for threads in ["1", "4"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
            assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?} threads={threads}");
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{flags:?} threads={threads}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target("str_append.sq", &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
        let dir = common::scratch("str-append-wasm");
        let path = dir.join("str_append.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// The three times (in ms) the program prints: the least of three runs of each.
fn times(run: &dyn Fn() -> String) -> [f64; 3] {
    let mut best = [f64::MAX; 3];
    for _ in 0..3 {
        let out = run();
        let f: Vec<f64> = out.split_whitespace().skip(1).map(|x| x.parse().unwrap()).collect();
        for k in 0..3 {
            best[k] = best[k].min(f[k]);
        }
    }
    best
}

/// A quadratic loop takes 16 times as long for 4 times the appends; a linear one 4. Below a few milliseconds the clock decides, so
/// the ratio (at most 10) is only judged on a time that is well above it; a quadratic loop is also far past the absolute bound.
fn assert_linear(what: &str, small: [f64; 3], big: [f64; 3]) {
    for k in 0..3 {
        if big[k] >= 400.0 {
            assert!(big[k] < small[k].max(1.0) * 10.0, "{what}: shape {k}: {} ms for N, {} ms for 4N", small[k], big[k]);
        }
        assert!(big[k] < 5000.0, "{what}: shape {k} took {} ms", big[k]);
    }
}

#[test]
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn appending_in_a_loop_is_linear_natively() {
    let exe = common::build_exe("str_append_scale", &lf(SCALE), &[]).unwrap_or_else(|e| panic!("{e}"));
    let run = |n: &str| times(&|| String::from_utf8_lossy(&common::run_exe(&exe, &[n]).stdout).to_string());
    let (small, big) = (run("1000000"), run("4000000"));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_linear("native", small, big);
}

#[test]
fn appending_in_a_loop_is_linear_on_the_interpreter() {
    let src = lf(SCALE);
    let run = |n: &'static str| times(&|| common::interp_named("str_append_scale.sq", &src, &[n], &[]).unwrap_or_else(|e| panic!("{e}")));
    let (small, big) = (run("200000"), run("800000"));
    assert_linear("interpreter", small, big);
}

/// The programs built for `linux-arm64` and `linux-riscv64` print the same lines under qemu-user (skipped where it is missing): the
/// helper of the append is translated for each of them.
#[test]
fn appending_is_the_same_on_arm64_and_riscv64_under_qemu() {
    let (src, want) = (lf(SRC), lf(WANT));
    for (target, names) in [("linux-arm64", ["qemu-aarch64-static", "qemu-aarch64"]), ("linux-riscv64", ["qemu-riscv64-static", "qemu-riscv64"])] {
        let Some(qemu) = names.iter().find(|n| Command::new(n).arg("--version").output().is_ok_and(|o| o.status.success())) else {
            eprintln!("skipped: no {} on this host", names[1]);
            continue;
        };
        let bytes = common::build_target("str_append.sq", &src, target, true).expect("it has a main").unwrap_or_else(|e| panic!("{target}: {e:?}"));
        let dir = common::scratch(&format!("str-append-{target}"));
        let path = dir.join("run");
        std::fs::write(&path, &bytes).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let out = common::output_within(Command::new(qemu).arg(&path).env("SIQ_THREADS", "1")).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned()), (Some(0), String::new()), "{target}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{target} under {qemu}");
    }
}
