//! 9.272, cancellation and deadlines in `std.task`: `task.scope_fail_fast` (the first failure of a task cancels the others, the scope answers it), `task.with_deadline`
//! (the result or `TimedOut` by the clock of the scheduler, the virtual one under `--sim`), `net.Group` (the connections a cancelled task would leave open). `tests/cancel/`:
//! `defer_cancel.sq` the `defer`s of cancelled tasks (9.344); `after_pad.sq` waits after the end of a `with`; `endless.sq` waits in loops without an end; `skipped_var.sq` a `defer` that is skipped and changes a variable; `mut_params.sq` a cancel inside functions with `mut` parameters; `many_waits.sq` a cancel at each wait of a function inlined under a `defer`; `lent_place.sq` one in a call that was lent an element; `captured_var.sq` one in a closure that changes a variable around it; `folded_defer.sq` a program whose only `defer` is folded away; `sim_cancel.sq` is `test` blocks over `net.fake` run by `siq test` and by `--sim` with 100 seeds; `probe_cancel.sq` is step 1 of the item on the network for tests (a
//! cancelled task, or one that ends, closes what a `defer` closes on a cancel (9.344) and else nothing); `fanout.sq` runs on every backend.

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
fn a_cancelled_task_closes_what_its_defer_closes_a_group_what_it_holds() {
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
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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

/// 9.344: a cancelled task runs the `defer`s that cannot wait: with the canceller holding a lock they take, children before parents, nothing leaked, the same
/// lines on the interpreter, natively with 1, 4 and 8 threads (run many times), and under `--sim --sim-race`.
#[test]
fn a_cancelled_task_runs_the_defers_that_cannot_wait() {
    let want = expected("defer_cancel");
    let scratch = common::scratch("cancel-defer");
    std::fs::write(scratch.join("defer_cancel.sq"), program("defer_cancel")).unwrap();
    let o = common::siq_in(&scratch, &["run", "defer_cancel.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, want.as_str()), "interpreter: {}", o.stderr);
    let o = common::siq_in(&scratch, &["test", "defer_cancel.sq", "--sim", "--sim-race"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("4 passed, 0 failed"), "{}", o.stdout);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("defer_cancel", &program("defer_cancel"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        for threads in ["1", "4", "8"] {
            for run in 0..(if threads == "1" { 1 } else { 20 }) {
                let mut c = Command::new(&exe);
                c.env("SIQ_THREADS", threads);
                let o = common::run_limited(c, 60);
                assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, want.as_str(), ""), "native, {threads} threads, run {run}");
            }
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// Waits after the end of a `with` or a `defer`, in a program that cancels: the function was cut one instruction too late for each mark that stood before the wait, so
/// the value made after the call was gone and the result was read before it was there (`variant field of Unit`, `invalid memory access`).
#[test]
fn a_wait_after_the_end_of_a_with_goes_on_with_every_value() {
    let want = expected("after_pad");
    let scratch = common::scratch("cancel-after-pad");
    std::fs::write(scratch.join("after_pad.sq"), program("after_pad")).unwrap();
    for flags in [&["run", "after_pad.sq"][..], &["run", "after_pad.sq", "--no-opt"][..]] {
        let o = common::siq_in(&scratch, flags);
        assert_eq!((o.status, o.stdout.as_str(), o.stderr.as_str()), (0, want.as_str(), ""), "{flags:?}");
    }
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let o = common::siq_in(&scratch, &["build", "after_pad.sq", "--target", "wasm", "-o", "after_pad.wasm"]);
        assert_eq!(o.status, 0, "wasm: {}{}", o.stdout, o.stderr);
        let mut c = Command::new("node");
        c.arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg(scratch.join("after_pad.wasm"));
        let o = common::run_limited(c, 60);
        assert_eq!((o.status, lf(&o.stdout).as_str()), (0, want.as_str()), "wasm: {}", o.stderr);
    } else {
        eprintln!("node is not here: the wasm part is skipped");
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"][..]] {
        let exe = common::build_exe("after_pad", &program("after_pad"), flags).unwrap_or_else(|e| panic!("{e}"));
        for threads in ["1", "8"] {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = common::run_limited(c, 60);
            assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, want.as_str(), ""), "native, {flags:?}, {threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// A task that waits in a loop without an end kept nothing of what it was given once it had used it for the last time in its text, so a cancel
/// left that behind; of two `defer`s that wait beside each other a cancel skipped the later one and started the other; the value of the last
/// line of a function without a result was never released.
#[test]
fn a_cancel_releases_a_loop_without_an_end_and_starts_no_defer_that_waits() {
    on_both("endless");
}

/// The part of a pad that is skipped is branched around: before, what it gave a variable was used after it though nothing had made it.
#[test]
fn a_skipped_defer_leaves_the_variables_as_they_were() {
    on_both("skipped_var");
}

/// A pad returned the result without the `mut` parameters: the program was refused with E0900, and leaked before that check was made.
#[test]
fn a_cancel_ends_a_function_with_mut_parameters() {
    on_both("mut_params");
}

/// A variable that the call under a `defer` takes and changes gets a reference for the pad; it was taken once and given up after each wait, right only for a call that
/// waits once on every way through it: with a function inlined there that waits twice or behind a condition the optimized build refused the program with E0900.
#[test]
fn a_defer_reads_a_variable_that_the_call_changes_over_many_waits() {
    on_both("many_waits");
}

/// An element lent to a call (`f(mut w.ns[0])`) is out of its container, with an empty value in its place: a `defer` that a cancel ran read that one, or an empty
/// container (the list of `f(mut w.ns[1])` had no element at all: `index out of bounds`).
#[test]
fn a_defer_finds_what_a_lent_element_held() {
    on_both("lent_place");
}

/// A cancelled closure gave up the value of a variable that it had taken out of the variable's cell, and the cell, which still held the old word, gave it up again.
/// A block freed twice shows in the lines of a program only now and then, so it is built with `SIQ_QUARANTINE`.
#[test]
fn a_cancelled_closure_gives_up_a_captured_variable_once() {
    on_both("captured_var");
    let dir = common::program("t.sq", &program("captured_var"));
    let exe = dir.join(format!("t{}", std::env::consts::EXE_SUFFIX));
    for flags in [&[][..], &["--no-opt"][..]] {
        let b = Command::new(common::siq()).current_dir(&dir).env("SIQ_QUARANTINE", "1").args(["build", "t.sq", "--check-leaks", "-o"]).arg(&exe).args(flags).output().unwrap();
        assert!(b.status.success(), "{}", common::text(&b.stderr));
        for threads in ["1", "2", "8"] {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = common::run_limited(c, 60);
            assert_eq!(o.status, 0, "{flags:?} on {threads}: {}{}", o.stdout, o.stderr);
        }
    }
    // (there the double release ended this program with `index 78384 out of bounds for length 3`)
    if Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        let b = common::siq_in(&dir, &["build", "t.sq", "--target", "wasm", "--check-leaks", "-o", "t.wasm"]);
        assert_eq!(b.status, 0, "wasm: {}{}", b.stdout, b.stderr);
        let mut c = Command::new("node");
        c.arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg(dir.join("t.wasm"));
        let o = common::run_limited(c, 60);
        assert_eq!((o.status, lf(&o.stdout)), (0, expected("captured_var")), "wasm: {}", o.stderr);
    } else {
        eprintln!("node is not here: the wasm part is skipped");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whether a program has pads was asked twice, before the optimizer for the scheduler and after it for the frames. With the only `defer` behind a condition that folds to false
/// the answers differed: frames were released with other threads running, all with one cancel flag for the program, so that a cancelled task could run on past its wait or
/// leave behind what it held (59 of 100 runs of this program on 2 threads of a loaded machine). The flags are looked for, as the race is rare.
#[test]
fn a_defer_that_is_folded_away_leaves_each_thread_its_cancel_flag() {
    on_both("folded_defer");
    let scratch = common::scratch("cancel-folded-defer");
    std::fs::write(scratch.join("folded_defer.sq"), program("folded_defer")).unwrap();
    let o = common::siq_in(&scratch, &["sir", "folded_defer.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.contains("task.sys_thread_flag(") && o.stdout.contains("task.sys_set_thread_flag("), "no flag of the thread");
    assert!(!o.stdout.contains("task.sys_cancel_flag(") && !o.stdout.contains("task.sys_set_cancel_flag("), "a flag of the program");
}

/// A task whose step was running when it was cancelled joined a task it had started, which was cancelled with it, and the program ended with `a task that was cancelled
/// was joined`: seen when the deadline of `with_deadline` fell while the task in it collected the parts of a `par_reduce` on 24 threads. Here the task cancels itself.
#[test]
fn a_cancelled_task_ends_where_it_joins_a_task_cancelled_with_it() {
    on_both("own_children");
}

/// The same found by threads: 400 deadlines of 0 to 3 ms over a `par_reduce`. Before the fix every run of the program ended with the trap.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_deadline_may_fall_while_the_parts_of_a_reduction_are_joined() {
    let exe = common::build_exe("deadline_parts", &program("deadline_parts"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    for threads in ["2", "4", "24"] {
        for _ in 0..5 {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = common::run_limited(c, 120);
            assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, "cut true\n", ""), "{threads} threads");
        }
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// The interpreter and the native program, with and without the optimizer, print what `expected/NAME.txt` holds; the native one leaks nothing.
fn on_both(name: &str) {
    let want = expected(name);
    let file = format!("{name}.sq");
    let scratch = common::scratch(&format!("cancel-{name}"));
    std::fs::write(scratch.join(&file), program(name)).unwrap();
    for flags in [&["run", &file][..], &["run", &file, "--no-opt"][..]] {
        let o = common::siq_in(&scratch, flags);
        assert_eq!((o.status, o.stdout.as_str()), (0, want.as_str()), "{flags:?}: {}", o.stderr);
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"][..]] {
        let exe = common::build_exe(name, &program(name), flags).unwrap_or_else(|e| panic!("{e}"));
        let mut c = Command::new(&exe);
        c.env("SIQ_THREADS", "1");
        let o = common::run_limited(c, 60);
        assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, want.as_str(), ""), "native, {flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// A cancel finds a task running inside the cancelled one: the scope waits for that step to end, so the task takes and writes nothing after it; one started
/// after the cancel, in the step it found running, is cancelled too. Before, the scope ended at once and a later `recv` of the program found its value gone.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_scope_ends_only_after_the_tasks_inside_a_cancelled_one() {
    let exe = common::build_exe("running_child", &program("running_child"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    for threads in ["1", "4", "8"] {
        let mut c = Command::new(&exe);
        c.env("SIQ_THREADS", threads);
        let o = common::run_limited(c, 120);
        assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, "got 3\nended\n", ""), "{threads} threads");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// The programs of 9.632 and how many variants each has (the numbers `0..n` are its argument). `race_supervised` needs `--contain-traps`: x86-64 Windows and Linux only.
const RACES: [(&str, usize); 2] = [("race_variants", 15), ("race_supervised", 2)];

/// 9.632: the interpreter is the oracle: every variant prints `ok N`.
#[test]
fn the_race_variants_pass_on_the_interpreter() {
    let scratch = common::scratch("cancel-race-interp");
    for (name, n) in RACES {
        std::fs::write(scratch.join(format!("{name}.sq")), program(name)).unwrap();
        for k in 0..n {
            let o = common::siq_in(&scratch, &["run", &format!("{name}.sq"), "--", &k.to_string()]);
            assert_eq!((o.status, lf(&o.stdout).as_str(), o.stderr.as_str()), (0, format!("ok {k}\n").as_str(), ""), "{name} variant {k}");
        }
    }
}

/// 9.632: cancellation, deadlines, traps and closes racing the waits of tasks, natively with 2, 4, 8 and 16 threads, `SIQ_RACE_RUNS` runs of every variant at each
/// (30 at first; the variant of the first report, a task that waits in `recv` and is cancelled by its handle, runs four times as often). Before the fix a task
/// cancelled while a step of it still ran (or that waited to send) stayed in the list of waiting tasks of its channel and a later wake made the dead task ready
/// (`invalid memory access`, or its second end counted the scope's task out twice: `deadlock: every task is waiting`), and the frame of a cancelled task was released
/// outside the scheduler by two threads at once: variants 1, 2 and 6 failed in every run, 0, 8 and 11 in one of ten with 16 threads.
/// A run is 20 seconds at most; the test stops after five failures.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn cancel_deadline_trap_and_close_racing_waits_never_hang_or_corrupt_with_threads() {
    let runs: usize = std::env::var("SIQ_RACE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(30);
    let contain = cfg!(any(windows, all(target_os = "linux", target_arch = "x86_64")));
    let dir = common::scratch("cancel-race-native");
    let mut failures = Vec::new();
    'all: for (name, n) in RACES {
        if name == "race_supervised" && !contain {
            continue;
        }
        std::fs::write(dir.join(format!("{name}.sq")), program(name)).unwrap();
        let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { format!("{name}.bin") });
        let exe_s = exe.to_string_lossy().to_string();
        let file = format!("{name}.sq");
        let mut build = vec!["build", file.as_str(), "-o", exe_s.as_str()];
        if contain {
            build.push("--contain-traps");
        }
        let o = common::siq_in(&dir, &build);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        for k in 0..n {
            for threads in ["2", "4", "8", "16"] {
                for run in 0..(if name == "race_variants" && k == 0 { runs * 4 } else { runs }) {
                    let mut c = Command::new(&exe);
                    c.arg(k.to_string()).env("SIQ_THREADS", threads).stdin(std::process::Stdio::null());
                    let o = common::run_limited(c, 20);
                    if o.status == common::TIMED_OUT {
                        failures.push(format!("{name} variant {k}, {threads} threads, run {run}: hung"));
                    } else if o.status != 0 || lf(&o.stdout) != format!("ok {k}\n") || !o.stderr.is_empty() {
                        failures.push(format!("{name} variant {k}, {threads} threads, run {run}: status {} stdout {:?} stderr {:?}", o.status, o.stdout, o.stderr));
                    }
                    if failures.len() >= 5 {
                        break 'all;
                    }
                }
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}
