//! The library and sheet findings of demo run 2 (items 9.566 to 9.571), with the programs of `tests/demo2/`:
//! `three.sq` (`Char.is_whitespace`, `task.worker_id` on the main thread) prints the same lines on the interpreter, natively and on wasm; `pool.sq` runs natively
//! and sees several worker ids; `sim_pool.sq`, `fs_faults.sq` and `tls_clock.sq` are `test` blocks run plain and under `--sim`.

mod common;

use std::process::Command;

fn copy_in(name: &str) -> std::path::PathBuf {
    let dir = common::scratch(&format!("demo2-{}", name.trim_end_matches(".sq")));
    let src = std::fs::read_to_string(common::root().join("compiler/tests/demo2").join(name)).unwrap();
    std::fs::write(dir.join(name), src.replace("\r\n", "\n")).unwrap();
    dir
}

fn native() -> bool {
    cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))
}

fn passes(dir: &std::path::Path, file: &str, args: &[&str], want: &str) {
    let mut a = vec!["test", file];
    a.extend_from_slice(args);
    let o = common::siq_in(dir, &a);
    assert_eq!(o.status, 0, "{file} {args:?}:\n{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(want), "{file} {args:?}:\n{}", o.stdout);
}

fn want_three() -> String {
    include_str!("demo2/three.out").replace("\r\n", "\n")
}

/// 9.566 and 9.569: `Char.is_whitespace` is the property White_Space (25 scalar values, each checked against `unicode.is_space`) and `task.worker_id()` is 0 on
/// the main thread, on the interpreter, natively and on wasm.
#[test]
fn whitespace_and_the_main_worker_are_the_same_on_the_interpreter_natively_and_on_wasm() {
    let dir = copy_in("three.sq");
    let o = common::siq_in(&dir, &["run", "three.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.replace("\r\n", "\n"), want_three(), "interpreter");
    if native() {
        let exe = dir.join(if cfg!(windows) { "three.exe" } else { "three" });
        let b = common::siq_in(&dir, &["build", "three.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(b.status, 0, "{}", b.stderr);
        let ran = common::output_within(&mut Command::new(&exe)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "native");
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want_three(), "native");
    }
    let module = dir.join("three.wasm");
    let b = common::siq_in(&dir, &["build", "three.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        let ran = Command::new("node").arg("--no-warnings").arg(script).arg(&module).output().unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "wasm");
        assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), want_three(), "wasm");
    } else {
        eprintln!("skipped the run on wasm: no node");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.569: a native pool of 4 workers given 64 jobs of about a millisecond is seen to run on more than one thread, none of them the main one (id 0); a pool of one
/// worker shows one id; `spawn_thread` is not on the main thread.
#[test]
fn a_native_pool_is_seen_to_run_on_several_threads() {
    if !native() {
        return;
    }
    let dir = copy_in("pool.sq");
    let exe = dir.join(if cfg!(windows) { "pool.exe" } else { "pool" });
    let b = common::siq_in(&dir, &["build", "pool.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    for round in 0..3 {
        let ran = common::output_within(&mut Command::new(&exe)).unwrap();
        assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "round {round}");
        assert_eq!(
            common::text(&ran.stdout).replace("\r\n", "\n"),
            "main 0\ndistinct ids of 64 jobs on 4 workers: true none is main: true at most 4: true\none worker: 1\nspawn_thread: true\npar_map ids: 8\n",
            "round {round}"
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.569: under `--sim` every task and job is on the one thread (id 0) and a seed repeats (`--verify` runs each twice).
#[test]
fn under_the_simulation_the_worker_is_zero_and_a_seed_repeats() {
    let dir = copy_in("sim_pool.sq");
    passes(&dir, "sim_pool.sq", &["--sim", "--sim-runs", "20", "--verify"], "2 passed, 0 failed");
    passes(&dir, "sim_pool.sq", &[], "2 passed, 0 failed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.567 and 9.568: a failing `rename` (bit 32) leaves the old name whole and answers `Io`, is not recorded for the power cut, `write_atomic` keeps the old file;
/// `with_faults` works without `with_power_loss`; `with_faults(0)` leaves the faults of `write_text`; `@sim(clean)` ends all.
#[test]
fn a_failing_rename_leaves_the_old_name_whole_and_faults_need_no_power_loss() {
    let dir = copy_in("fs_faults.sq");
    passes(&dir, "fs_faults.sq", &[], "7 passed, 0 failed");
    passes(&dir, "fs_faults.sq", &["--sim", "--sim-runs", "20"], "7 passed, 0 failed");
    passes(&dir, "fs_faults.sq", &["--sim", "--sim-runs", "3", "--verify"], "7 passed, 0 failed");
    let _ = std::fs::remove_dir_all(&dir);
}

/// 9.570: the date a TLS client checks a certificate against is `time.fixed` when one is installed, else the clock of the run (virtual under `--sim`); a clock at
/// the epoch makes a certificate its own verifier accepts.
#[test]
fn tls_checks_certificate_dates_by_the_clock_in_force() {
    let dir = copy_in("tls_clock.sq");
    passes(&dir, "tls_clock.sq", &[], "3 passed, 0 failed");
    passes(&dir, "tls_clock.sq", &["--sim"], "3 passed, 0 failed");
    let _ = std::fs::remove_dir_all(&dir);
}
