//! 9.272, cancellation and deadlines in `std.task`: `task.scope_fail_fast` (the first failure of a task cancels the others, the scope answers it), `task.with_deadline`
//! (the result or `TimedOut` by the clock of the scheduler, the virtual one under `--sim`), `net.Group` (the connections a cancelled task would leave open). `tests/cancel/`:
//! `sim_cancel.sq` is `test` blocks over `net.fake` run by `siq test` and by `--sim` with 100 seeds; `probe_cancel.sq` is step 1 of the item on the network for tests (a
//! cancelled task, or one that ends, closes nothing: pinned, so that 9.344 changes the file when it changes the fact); `fanout.sq` runs on every backend.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn dir() -> PathBuf {
    common::root().join("compiler/tests/cancel")
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn program(name: &str) -> String {
    lf(&std::fs::read_to_string(dir().join(format!("{name}.sq"))).unwrap())
}

fn expected(name: &str) -> String {
    lf(&std::fs::read_to_string(dir().join(format!("expected/{name}.txt"))).unwrap())
}

fn sim_run(args: &[&str]) -> common::Out {
    let scratch = common::scratch("cancel-sim");
    std::fs::write(scratch.join("sim_cancel.sq"), program("sim_cancel")).unwrap();
    let mut all = vec!["test", "sim_cancel.sq"];
    all.extend_from_slice(args);
    common::siq_in(&scratch, &all)
}

/// `siq test`, and `--sim` with 100 seeds: a task that fails cancels its siblings and, with the connections held by a `net.Group`, no connection stays open; the first
/// failure in time is the one given; a deadline falls at the virtual time given; the same seeds give the same traces in a second interpreter.
#[test]
fn failures_and_deadlines_under_the_simulation() {
    let plain = sim_run(&[]);
    assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
    assert!(plain.stdout.contains("9 passed, 0 failed"), "{}", plain.stdout);
    let hashes = |o: &common::Out| -> Vec<String> { o.stdout.lines().filter_map(|l| l.split("trace ").nth(1)).map(|h| h.trim_end_matches(')').to_string()).collect() };
    let first = sim_run(&["--sim", "--verify"]);
    assert_eq!(first.status, 0, "{}{}", first.stdout, first.stderr);
    assert!(first.stdout.contains("100 seeds") && first.stdout.contains("9 passed, 0 failed"), "{}", first.stdout);
    let second = sim_run(&["--sim", "--verify"]);
    assert_eq!(hashes(&first).len(), 9, "{}", first.stdout);
    assert_eq!(hashes(&first), hashes(&second), "the same seeds, the same traces");
}

/// Step 1 of the item: what stays open after 120 tasks that wait in `Conn.read` are cancelled, end, or are cancelled with their connections held by a group.
#[test]
fn a_cancelled_task_closes_nothing_a_group_closes_what_it_holds() {
    let scratch = common::scratch("cancel-probe");
    std::fs::write(scratch.join("probe_cancel.sq"), program("probe_cancel")).unwrap();
    let o = common::siq_in(&scratch, &["run", "probe_cancel.sq"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, expected("probe_cancel").as_str(), ""));
}

#[test]
fn the_fan_out_runs_on_every_backend() {
    let want = expected("fanout");
    let scratch = common::scratch("cancel-fanout");
    std::fs::write(scratch.join("fanout.sq"), program("fanout")).unwrap();
    let o = common::siq_in(&scratch, &["run", "fanout.sq"]);
    assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, want.as_str(), ""), "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let exe = common::build_exe("fanout", &program("fanout"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        for threads in ["1", "8"] {
            let o = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            let got = lf(&String::from_utf8_lossy(&o.stdout));
            assert_eq!((o.status.code(), got.as_str(), String::from_utf8_lossy(&o.stderr).as_ref()), (Some(0), want.as_str(), ""), "native, {threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
