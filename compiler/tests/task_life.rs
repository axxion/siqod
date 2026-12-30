//! What is left of a task that has ended: nothing. The slots of tasks and scopes in the scheduler are used again, a handle is known by its number and holds its result itself, and a
//! handle that is older than the task in its slot does nothing to it. The programs are in `task_life/`.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn source(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/task_life").join(name)
}

fn build(dir: &Path, name: &str, flags: &[&str], envs: &[(&str, &str)]) -> PathBuf {
    std::fs::create_dir_all(dir).unwrap();
    let exe = dir.join(format!("p{}.exe", flags.concat() + &envs.iter().map(|e| e.0).collect::<String>()));
    let mut c = Command::new(common::siq());
    c.arg("build").arg(source(name)).arg("-o").arg(&exe).args(["--target", common::host_target()]).args(flags);
    for (k, v) in envs {
        c.env(k, v);
    }
    let o = c.output().unwrap();
    assert!(o.status.success(), "{name} {flags:?}: {}", common::text(&o.stderr));
    exe
}

fn run(exe: &Path, args: &[&str], threads: &str) -> (Option<i32>, String) {
    let mut c = Command::new(exe);
    c.args(args).env("SIQ_THREADS", threads);
    let o = common::output_within(&mut c).unwrap();
    (o.status.code(), common::text(&o.stdout) + &common::text(&o.stderr))
}

fn interpreted(name: &str, args: &[&str]) -> (Option<i32>, String) {
    let mut c = Command::new(common::siq());
    c.arg("run").arg(source(name)).arg("--").args(args);
    let o = common::output_within(&mut c).unwrap();
    (o.status.code(), common::text(&o.stdout) + &common::text(&o.stderr))
}

const WAYS: [&str; 24] = [
    "joined", "scopes", "untaken", "detached", "sleep", "recv", "send", "join", "inner", "intime", "late", "errs", "failscope", "failmany", "started", "parts", "live", "ready", "itself", "stopped",
    "defers", "select", "accept", "jobs",
];

/// Every way a task ends (it returns; it is cancelled at each kind of wait, before its first step and in the middle of a step; a deadline in time and late; an `err`; its result is
/// never taken) leaves nothing: with a heap of 8 MiB a hundred thousand of each. (About 0.8 KB of each stayed when the scheduler kept a record of every task.)
#[test]
#[cfg(target_arch = "x86_64")]
fn a_task_that_has_ended_leaves_nothing_behind() {
    let dir = common::scratch("task-life-ways");
    let exe = build(&dir, "ways.sq", &["--check-leaks"], &[("SIQ_HEAP_LIMIT", "8388608")]);
    for kind in WAYS {
        for threads in ["1", "4"] {
            // (Each of these starts eight tasks on every thread, or a thread.)
            let count = if ["parts", "jobs"].contains(&kind) { "10000" } else { "100000" };
            assert_eq!(run(&exe, &[kind, count], threads), (Some(0), "ok\n".to_string()), "{kind}, {threads} threads");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same ways without the optimizer, under `--contain-traps`, on the interpreter, and where a freed block is never used again.
#[test]
fn every_way_a_task_ends_works_everywhere() {
    let dir = common::scratch("task-life-everywhere");
    let mut exes = vec![build(&dir, "ways.sq", &["--check-leaks", "--no-opt"], &[])];
    if cfg!(target_arch = "x86_64") {
        exes.push(build(&dir, "ways.sq", &["--check-leaks", "--contain-traps"], &[]));
        exes.push(build(&dir, "ways.sq", &[], &[("SIQ_QUARANTINE", "1")]));
    }
    for kind in WAYS {
        for exe in &exes {
            assert_eq!(run(exe, &[kind, "1000"], "4"), (Some(0), "ok\n".to_string()), "{kind}, {}", exe.display());
        }
    }
    // (`accept` opens a socket.)
    for kind in WAYS.iter().filter(|k| **k != "accept") {
        assert_eq!(interpreted("ways.sq", &[kind, "40"]).0, Some(0), "{kind}, interpreter");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Tasks that end in every way at once, while old handles are cancelled and detached: a task nobody cancelled gives its own number.
#[test]
fn an_old_handle_never_reaches_the_task_that_has_its_slot() {
    let dir = common::scratch("task-life-stress");
    let mut exes = vec![build(&dir, "stress.sq", &["--check-leaks"], &[]), build(&dir, "stress.sq", &["--check-leaks", "--no-opt"], &[])];
    // With a `defer` in the program a cancelled task waits for its turn to be released.
    let text = std::fs::read_to_string(source("stress.sq")).unwrap();
    let first = "if how==0{\nreturn n\n}\n";
    assert_eq!(text.matches(first).count(), 1);
    let with_defer = dir.join("defer.sq");
    std::fs::write(&with_defer, text.replace(first, &format!("let x=Shared.new(n)\ndefer x.update(|v|v+1)\n{first}"))).unwrap();
    let with_defer = with_defer.to_str().unwrap();
    let mut defers = vec![build(&dir.join("d"), with_defer, &["--check-leaks"], &[])];
    if cfg!(target_arch = "x86_64") {
        exes.push(build(&dir, "stress.sq", &["--check-leaks", "--contain-traps"], &[]));
        exes.push(build(&dir, "stress.sq", &[], &[("SIQ_QUARANTINE", "1")]));
        defers.push(build(&dir.join("d"), with_defer, &["--check-leaks", "--contain-traps"], &[]));
        defers.push(build(&dir.join("d"), with_defer, &[], &[("SIQ_QUARANTINE", "1")]));
    }
    exes.extend(defers);
    for exe in &exes {
        for (seed, threads) in [("1", "1"), ("2", "2"), ("3", "4"), ("4", "8")] {
            assert_eq!(run(exe, &[seed, "200"], threads), (Some(0), "ok\n".to_string()), "{}, seed {seed}, {threads} threads", exe.display());
        }
    }
    assert_eq!(interpreted("stress.sq", &["1", "20"]), (Some(0), "ok\n".to_string()));
    let _ = std::fs::remove_dir_all(&dir);
}

/// A handle or a scope that has ended says so, and never that of the task or the scope that has its slot now.
#[test]
fn an_old_handle_says_that_its_scope_has_ended() {
    let dir = common::scratch("task-life-stale");
    let exe = build(&dir, "stale.sq", &[], &[]);
    const ENDED: &str = "error: a task was joined after its scope ended";
    const SCOPE: &str = "error: a scope that has ended was used";
    for (kind, want) in [
        ("join", ENDED),
        ("cancel", "live twin\n"),
        ("detach", ENDED),
        ("poll", ENDED),
        ("twice", "error: a task was joined twice"),
        ("spawn", "error: a task was spawned on a scope that has ended"),
        ("stop", SCOPE),
    ] {
        for (status, text) in [run(&exe, &[kind], "1"), run(&exe, &[kind], "4"), interpreted("stale.sq", &[kind])] {
            assert!(text.starts_with("7\n") && text.contains(want), "{kind}: {text}");
            assert_eq!(status, Some(if want.starts_with("error") { 101 } else { 0 }), "{kind}: {text}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `main` that never waits releases what it left in the scheduler; a handle is shown by its number.
#[test]
fn a_main_that_never_waits_leaves_nothing_in_the_scheduler() {
    let dir = common::scratch("task-life-leave");
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"]] {
        let exe = build(&dir, "leave.sq", flags, &[]);
        assert_eq!(run(&exe, &[], "1"), (Some(0), "Holder { h: task.Handle { id: 1 } }\n".to_string()), "{flags:?}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A task that traps under a supervisor leaves its slot too, whether its failure is taken or not.
#[test]
#[cfg(target_arch = "x86_64")]
fn a_contained_trap_leaves_nothing_in_the_scheduler() {
    let dir = common::scratch("task-life-traps");
    let exe = build(&dir, "traps.sq", &["--contain-traps"], &[("SIQ_HEAP_LIMIT", "25165824")]);
    for kind in ["taken", "dropped", "caught"] {
        for threads in ["1", "4"] {
            assert_eq!(run(&exe, &[kind, "100000"], threads), (Some(0), "1\n".to_string()), "{kind}, {threads} threads");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A handle holds the result of its task, so a result that holds the handle, and that nobody takes, is a cycle (`docs/semantics.md`, D4).
#[test]
fn a_result_that_holds_its_own_handle_is_a_cycle() {
    let dir = common::scratch("task-life-self");
    let exe = build(&dir, "self.sq", &["--check-leaks"], &[]);
    let (status, text) = run(&exe, &[], "1");
    assert!(status == Some(102) && text.starts_with("end\n") && text.contains("memory leaked"), "{status:?} {text}");
    let _ = std::fs::remove_dir_all(&dir);
}
