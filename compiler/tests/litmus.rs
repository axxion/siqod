//! 9.691: litmus tests of `Atomic` on real threads (`tests/litmus/litmus.sq`, built natively). Store buffering, message passing, load
//! buffering and IRIW run `SIQ_LITMUS_ITERS` times (default 10 million) over two or four threads; every `Atomic` operation is sequentially
//! consistent, so the count of the outcome that sequential consistency forbids must be 0 on every target. The control runs the same shape over
//! plain loads and stores of raw memory: store buffering must show up there on every real machine, which is the proof that the test can fail.
//! `SIQ_LITMUS_LOG=FILE` appends the line of every run (the counts go into the Log of the item and `docs/verification.md`).

mod common;

use std::io::Write;

/// The two tests spin on every processor they can get: one at a time, or the spin barrier of one waits for threads the other keeps off the cores.
static ONE_AT_A_TIME: std::sync::Mutex<()> = std::sync::Mutex::new(());

fn built() -> Option<std::path::PathBuf> {
    if !cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))) {
        eprintln!("litmus: no native back end on this machine, not run");
        return None;
    }
    let cores = std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1);
    if cores < 4 {
        eprintln!("litmus: {cores} processors, IRIW needs 4 threads at once: not run");
        return None;
    }
    Some(common::build_exe("litmus", include_str!("litmus/litmus.sq"), &[]).unwrap_or_else(|e| panic!("{e}")))
}

fn iterations() -> String {
    std::env::var("SIQ_LITMUS_ITERS").ok().filter(|s| s.parse::<u64>().is_ok()).unwrap_or_else(|| "10000000".to_string())
}

/// Runs one shape and gives the number of forbidden outcomes.
fn run(exe: &std::path::Path, test: &str, mode: &str) -> u64 {
    let out = common::run_exe(exe, &[test, mode, &iterations()]);
    let text = common::text(&out.stdout);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned()), (Some(0), String::new()), "{test} {mode}: {text}");
    eprintln!("{}", text.trim_end());
    if let Ok(path) = std::env::var("SIQ_LITMUS_LOG") {
        let mut f = std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap();
        writeln!(f, "{}", text.trim_end()).unwrap();
    }
    let line = text.lines().find(|l| l.starts_with("litmus ")).unwrap_or_else(|| panic!("no result: {text}"));
    let mut words = line.split_whitespace();
    while let Some(w) = words.next() {
        if w == "forbidden" {
            return words.next().unwrap().parse().unwrap();
        }
    }
    panic!("no forbidden count: {line}")
}

#[test]
fn an_atomic_litmus_test_never_shows_a_forbidden_outcome() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(exe) = built() else { return };
    for test in ["sb", "mp", "lb", "iriw"] {
        assert_eq!(run(&exe, test, "atomic"), 0, "{test} over Atomic showed the outcome that sequential consistency forbids");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_plain_control_shows_store_buffering_so_the_test_can_fail() {
    let _one = ONE_AT_A_TIME.lock().unwrap_or_else(|e| e.into_inner());
    let Some(exe) = built() else { return };
    // The other shapes are run for the log only: a weak machine MAY show them (x86-64 shows none of them), but store buffering shows on every
    // machine there is, and a count of 0 here would mean that the barrier of the test makes no race at all.
    for test in ["mp", "lb", "iriw"] {
        let _ = run(&exe, test, "plain");
    }
    assert!(run(&exe, "sb", "plain") > 0, "plain stores and loads never showed store buffering: the test cannot fail");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
