//! 9.350: native containment of a trap, `siq build --contain-traps` (x86-64 Windows and Linux; the tests build for the host and are left out elsewhere).
//!
//! A task under `task.supervise` that traps gives its trap up to the step that runs it: the registers and the stack pointer of the step come back, the failure is a value
//! (`try_join`), and the program goes on; a trap the step cannot give away ends the program as without the switch (`Shared.lock` and `update_owned`, a variable's cell that
//! a closure changes in place, the scheduler's word held, a callback that C called, a stack overflow, out of memory). The rows: the supervised programs of `tests/traps`
//! (`s*`) and the isolated servers of `tests/isolate` (`i*`) run natively with 1, 4 and 8 threads and say what the interpreter says, the programs of `tests/contain`
//! (`k*`: 1,000 traps in `modify` against readers, `Shared` values left whole and released, a handler that allocates, a lock held by another thread, 10,000 traps from the bottom of a recursion), the `--check-leaks`
//! note, and the refusals.

mod common;

use std::path::PathBuf;
use std::process::Command;

fn here() -> bool {
    cfg!(all(any(windows, target_os = "linux"), target_arch = "x86_64"))
}

fn traps_dir() -> PathBuf {
    common::root().join("compiler/tests/traps")
}

fn contain_dir() -> PathBuf {
    common::root().join("compiler/tests/contain")
}

fn isolate_dir() -> PathBuf {
    common::root().join("compiler/tests/isolate")
}

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// The program `name` of `dir` copied to a scratch directory and built with `--contain-traps` and `flags`; the executable.
fn build(dir: &std::path::Path, name: &str, flags: &[&str]) -> (PathBuf, PathBuf) {
    let scratch = common::scratch("contain");
    std::fs::copy(dir.join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
    let ext = if cfg!(windows) { "exe" } else { "bin" };
    let exe = scratch.join(format!("{name}.{ext}"));
    let mut args = vec!["build".to_string(), format!("{name}.sq"), "--contain-traps".to_string(), "-o".to_string(), exe.to_string_lossy().into_owned()];
    args.extend(flags.iter().map(|s| s.to_string()));
    let o = common::siq_in(&scratch, &args.iter().map(String::as_str).collect::<Vec<_>>());
    assert_eq!(o.status, 0, "{name} does not build with --contain-traps: {}{}", o.stdout, o.stderr);
    (scratch, exe)
}

fn run_exe(exe: &std::path::Path, threads: &str) -> common::Out {
    let mut c = Command::new(exe);
    c.env("SIQ_THREADS", threads).stdin(std::process::Stdio::null());
    common::run_limited(c, 180)
}

fn interp(dir: &std::path::Path, name: &str) -> common::Out {
    let scratch = common::scratch("contain-interp");
    std::fs::copy(dir.join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
    let file = format!("{name}.sq");
    common::siq_in(&scratch, &["run", &file])
}

fn first_error(stderr: &str) -> String {
    stderr.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string()
}

fn sorted(s: &str) -> Vec<String> {
    let mut v: Vec<String> = lf(s).lines().map(String::from).collect();
    v.sort();
    v
}

/// The supervised programs of 9.346 and 9.348 give the interpreter's output and status natively, with 1, 4 and 8 threads (the lines of a threaded run in any order: tasks
/// on several threads print as they come).
#[test]
fn the_supervised_rows_say_what_the_interpreter_says() {
    if !here() {
        return;
    }
    for name in [
        "s01_supervise_sibling_finishes",
        "s02_supervise_unjoined",
        "s03_supervise_join_fails",
        "s04_supervise_nested_scope",
        "s05_supervise_shared_modify",
        "s12_supervise_par",
        "s13_supervise_closure_cells",
        "s15_supervise_producer_traps",
    ] {
        let want = interp(&traps_dir(), name);
        let (_scratch, exe) = build(&traps_dir(), name, &[]);
        for threads in ["1", "4", "8"] {
            let got = run_exe(&exe, threads);
            assert_eq!(got.status, want.status, "{name} with {threads} threads: {}{}", got.stdout, got.stderr);
            assert_eq!(first_error(&got.stderr), first_error(&want.stderr), "{name} with {threads} threads");
            if threads == "1" {
                assert_eq!(lf(&got.stdout), lf(&want.stdout), "{name}: {}", got.stderr);
            } else {
                assert_eq!(sorted(&got.stdout), sorted(&want.stdout), "{name} with {threads} threads: {}", got.stderr);
            }
        }
    }
}

/// What no step can give away ends the program with status 101 and the trap's own report, as the interpreter does under a supervisor: a change in place of a `Shared` value
/// (`lock`, `update_owned`), a stack overflow, out of memory, a deadlock and a `Shared` value taken again while it is held.
#[test]
fn what_always_ends_the_program_still_ends_it() {
    if !here() {
        return;
    }
    for name in ["s06_supervise_shared_lock", "s07_supervise_update_owned", "s08_supervise_always_ends", "s09_supervise_out_of_memory", "s11_supervise_deadlock", "s16_supervise_shared_again"] {
        let want = interp(&traps_dir(), name);
        let (_scratch, exe) = build(&traps_dir(), name, &[]);
        for threads in ["1", "4", "8"] {
            let got = run_exe(&exe, threads);
            assert_eq!(got.status, 101, "{name} with {threads} threads: {}{}", got.stdout, got.stderr);
            assert_eq!(want.status, 101, "{name} on the interpreter");
            assert_eq!(first_error(&got.stderr), first_error(&want.stderr), "{name} with {threads} threads");
            assert_eq!(got.stderr.matches("error: ").count(), 1, "{name}: one report: {}", got.stderr);
        }
    }
}

/// A closure of `read`, `update`, `modify`, `get` or `set` that changed a copy of the value and then trapped leaves the cell as it was, natively as on the interpreter,
/// with and without the optimizer (which inlines the closure).
#[test]
fn a_trap_leaves_a_shared_value_as_it_was() {
    if !here() {
        return;
    }
    let want = "list 0 4\nlist after [3, 1, 2, 7, 5]\nstruct [3, 1, 2] a2\nnested [[1], [2, 3]] 1 3\nothers 1 [1] ab2 ([1, 2], \"x3\") 2\nmany 101\n";
    let o = interp(&contain_dir(), "k07_shared_rollback");
    assert_eq!(lf(&o.stdout), want, "{}", o.stderr);
    for flags in [&[][..], &["--no-opt"]] {
        row("k07_shared_rollback", want, &["1", "8"], flags);
    }
}

/// With no trap, what the cells and the frames hold is released: no leak is reported, and a build that never uses a freed block again says the same.
#[test]
fn a_shared_value_under_containment_is_released() {
    if !here() {
        return;
    }
    let want = "3 [\"y3\"]\n[[9]]\n[1] [0, 1, 2]\n201\n";
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"]] {
        row("k08_shared_released", want, &["1", "8"], flags);
    }
    let scratch = common::scratch("contain-quarantine");
    std::fs::copy(contain_dir().join("k08_shared_released.sq"), scratch.join("p.sq")).unwrap();
    let exe = scratch.join(if cfg!(windows) { "p.exe" } else { "p.bin" });
    let out = exe.to_string_lossy().into_owned();
    let o = common::siq_in_env(&scratch, &["build", "p.sq", "--contain-traps", "-o", &out], "SIQ_QUARANTINE", "1".as_ref());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = run_exe(&exe, "8");
    assert_eq!((o.status, lf(&o.stdout).as_str()), (0, want), "{}", o.stderr);
}

/// A trap while the cell of an outer `var` with a heap value is changed in place, or with more locks held than the runtime notes, ends the program.
#[test]
fn a_captured_list_or_too_many_locks_end_the_program() {
    if !here() {
        return;
    }
    for name in ["k09_captured_list", "k10_eight_locks"] {
        for flags in [&[][..], &["--no-opt"]] {
            let (_scratch, exe) = build(&contain_dir(), name, flags);
            let o = run_exe(&exe, "1");
            assert_eq!((o.status, o.stdout.as_str()), (101, ""), "{name}: {}", o.stderr);
            assert_eq!(o.stderr.matches("error: ").count(), 1, "{name}: one report: {}", o.stderr);
        }
    }
}

/// A trap in a callback that C called ends the program, under a supervisor and with containment on.
#[test]
fn a_trap_in_a_callback_that_c_called_ends_the_program() {
    if !here() {
        return;
    }
    let (_scratch, exe) = build(&contain_dir(), "k04_ffi_under_supervise", &[]);
    for threads in ["1", "4"] {
        let got = run_exe(&exe, threads);
        assert_eq!(got.status, 101, "{}{}", got.stdout, got.stderr);
        assert_eq!(lf(&got.stdout), "start\n");
        assert_eq!(first_error(&got.stderr), "error: index 17 out of bounds for length 3");
        assert!(!got.stdout.contains("not reached") && !got.stdout.contains("contained"), "{}", got.stdout);
    }
}

/// Rows that hold texts (`--flat-lists`, 9.1096): 420 contained traps in a store, an insertion, a removal, a slice and a field update of a shared list leave its other owner whole.
#[test]
fn a_trap_in_a_change_of_text_rows_leaves_the_other_owner_whole() {
    if !here() {
        return;
    }
    let want = interp(&contain_dir(), "k06_text_rows");
    assert!(want.stdout.starts_with("traps 420 ok 140 bad 0 "), "{}{}", want.stdout, want.stderr);
    for flags in [&["--flat-lists"][..], &["--no-flat-lists"][..]] {
        let (_scratch, exe) = build(&contain_dir(), "k06_text_rows", flags);
        for threads in ["1", "4", "8"] {
            let got = run_exe(&exe, threads);
            assert_eq!(got.status, 0, "{flags:?} with {threads} threads: {}{}", got.stdout, got.stderr);
            assert_eq!(lf(&got.stdout), lf(&want.stdout), "{flags:?} with {threads} threads");
        }
    }
}

fn expected_of(dir: &std::path::Path, name: &str) -> String {
    lf(&std::fs::read_to_string(dir.join(format!("expected/{name}.txt"))).unwrap())
}

/// The log lines of an isolated server (standard error), each naming the trap and its function.
fn log_lines(stderr: &str) -> Vec<String> {
    stderr.lines().filter(|l| l.starts_with("http: request ")).map(String::from).collect()
}

fn isolate_row(name: &str, traps: usize) {
    let (_scratch, exe) = build(&isolate_dir(), name, &[]);
    for threads in ["1", "4", "8"] {
        let o = run_exe(&exe, threads);
        assert_eq!(o.status, 0, "{name} with {threads} threads: {}{}", o.stdout, o.stderr);
        assert_eq!(lf(&o.stdout), expected_of(&isolate_dir(), name), "{name} with {threads} threads\n{}", o.stderr);
        let log = log_lines(&o.stderr);
        assert_eq!(log.len(), traps, "{name} with {threads} threads: one log line for each contained trap:\n{}", o.stderr);
        for l in &log {
            assert!(l.contains("index") && l.contains("out of bounds") && l.contains("(in boom)"), "{name}: the log line names the trap and the function: {l}");
        }
    }
}

/// The rows of 9.347 on the native backend: the same programs, the same expected files as the interpreter's.
#[test]
fn isolated_servers_native_plain_handler() {
    if here() {
        isolate_row("i01_plain", 2);
    }
}

#[test]
fn isolated_servers_native_stream_handler() {
    if here() {
        isolate_row("i02_stream", 6);
    }
}

#[test]
fn isolated_servers_native_flood_of_connections() {
    if here() {
        isolate_row("i03_flood", 100);
    }
}

#[test]
fn isolated_servers_native_upgrade() {
    if here() {
        isolate_row("i05_upgrade", 2);
    }
}

#[test]
fn isolated_servers_native_http2() {
    if here() {
        let (_scratch, exe) = build(&isolate_dir(), "i07_h2", &[]);
        for threads in ["1", "4", "8"] {
            let o = run_exe(&exe, threads);
            assert_eq!(o.status, 0, "{threads} threads: {}{}", o.stdout, o.stderr);
            assert_eq!(lf(&o.stdout), expected_of(&isolate_dir(), "i07_h2"), "{threads} threads\n{}", o.stderr);
            assert_eq!(log_lines(&o.stderr).len(), 3, "{}", o.stderr);
        }
    }
}

#[test]
fn isolated_servers_native_fake_network() {
    if here() {
        let (_scratch, exe) = build(&isolate_dir(), "i10_fake_server", &[]);
        for threads in ["1", "4"] {
            let o = run_exe(&exe, threads);
            assert_eq!(o.status, 0, "{threads} threads: {}{}", o.stdout, o.stderr);
            assert_eq!(lf(&o.stdout), expected_of(&isolate_dir(), "i10_fake_server"), "{threads} threads\n{}", o.stderr);
        }
    }
}

/// The leak budget of 5: status 101, one report of the server's own, five log lines.
#[test]
fn the_budget_ends_a_native_server_with_status_101() {
    if !here() {
        return;
    }
    let (_scratch, exe) = build(&isolate_dir(), "i04_budget", &[]);
    for threads in ["1", "4"] {
        let o = run_exe(&exe, threads);
        assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
        assert_eq!(lf(&o.stdout), expected_of(&isolate_dir(), "i04_budget"), "{}", o.stderr);
        assert_eq!(log_lines(&o.stderr).len(), 5, "{}", o.stderr);
        assert_eq!(o.stderr.matches("error: ").count(), 1, "{}", o.stderr);
        assert!(o.stderr.contains("5 contained traps used up the budget of 5"), "{}", o.stderr);
    }
}

fn row(name: &str, want: &str, threads: &[&str], flags: &[&str]) {
    let (_scratch, exe) = build(&contain_dir(), name, flags);
    for t in threads {
        let o = run_exe(&exe, t);
        assert_eq!(o.status, 0, "{name} with {t} threads: {}{}", o.stdout, o.stderr);
        assert_eq!(lf(&o.stdout), want, "{name} with {t} threads: {}", o.stderr);
    }
}

/// 1,000 traps in `modify` while three readers poll the cell and 250 children change it, on 1, 4 and 8 threads: the cell is never locked for good, never seen half changed, and
/// ends with the 250 changes; the interpreter says the same.
#[test]
fn a_storm_of_traps_in_modify_against_readers() {
    if !here() {
        return;
    }
    let want = "traps 1000 ok 250 failures 1000 cell 250 bad 0 polled true\n";
    let o = interp(&contain_dir(), "k01_modify_storm");
    assert_eq!(lf(&o.stdout), want, "{}", o.stderr);
    row("k01_modify_storm", want, &["1", "4", "8"], &[]);
}

/// A handler that allocates lists, maps and strings at every level of a recursion and traps at the bottom, 2,000 times.
#[test]
fn a_handler_that_allocates_and_traps() {
    if !here() {
        return;
    }
    let want = "traps 1714 sum 103246 failures 1714\n";
    let o = interp(&contain_dir(), "k02_alloc_heavy");
    assert_eq!(lf(&o.stdout), want, "{}", o.stderr);
    row("k02_alloc_heavy", want, &["1", "4", "8"], &[]);
}

/// A trap in `modify` of a cell that another thread's task holds: it waits, gets the lock, traps, and the cell has its value.
#[test]
fn a_trap_in_a_cell_that_another_task_holds() {
    if !here() {
        return;
    }
    let want = "holder read 5\ntrapper: index 5 out of bounds for length 3 in boom\nreader 9\ncell 5 other [1, 2, 3, 4]\n";
    let o = interp(&contain_dir(), "k03_lock_elsewhere");
    assert_eq!(lf(&o.stdout), want, "{}", o.stderr);
    row("k03_lock_elsewhere", want, &["1", "4", "8"], &[]);
}

/// 10,000 contained traps from the bottom of a recursion, with recursions that finish in between.
#[test]
fn ten_thousand_traps_leave_the_stack_and_the_registers_right() {
    if !here() {
        return;
    }
    let want = "traps 6666 sum 503434\n";
    let o = interp(&contain_dir(), "k05_stack_reuse");
    assert_eq!(lf(&o.stdout), want, "{}", o.stderr);
    row("k05_stack_reuse", want, &["1", "4", "8"], &[]);
}

/// `--check-leaks` with traps that were contained: the frames of the dead tasks are not released, so the check says how many traps there were and does not call the
/// objects that are alive a leak. A program that traps in no row still finds a real leak.
#[test]
fn check_leaks_says_how_many_traps_were_contained() {
    if !here() {
        return;
    }
    let (_scratch, exe) = build(&contain_dir(), "k01_modify_storm", &["--check-leaks"]);
    for threads in ["1", "4"] {
        let o = run_exe(&exe, threads);
        assert_eq!(o.status, 0, "{threads} threads: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("1000 traps contained, leak check not exact"), "{threads} threads: {}", o.stderr);
    }
}

/// The switch is for the x86-64 Windows and Linux targets: the others, `freestanding` and `wasm` say so (`E0526`), and a program that does not use `supervise` builds
/// with it and runs as before.
#[test]
fn the_switch_is_refused_where_it_cannot_work() {
    let scratch = common::scratch("contain-refuse");
    std::fs::copy(contain_dir().join("k01_modify_storm.sq"), scratch.join("k01.sq")).unwrap();
    for target in ["wasm", "freestanding", "linux-arm64", "macos"] {
        let o = common::siq_in(&scratch, &["build", "k01.sq", "--contain-traps", "--target", target, "-o", "k01.out"]);
        assert_ne!(o.status, 0, "{target}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("E0526") && o.stderr.contains("--contain-traps"), "{target}: {}{}", o.stdout, o.stderr);
    }
    // Without the switch a supervising program is still refused, naming `--contain-traps`.
    let o = common::siq_in(&scratch, &["build", "k01.sq", "--target", "linux", "-o", "k01.out"]);
    assert_ne!(o.status, 0);
    assert!(o.stderr.contains("E0526") && o.stderr.contains("--contain-traps"), "{}{}", o.stdout, o.stderr);
}

/// A program that starts no task builds with the switch (the runtime has nothing to contain and ends at a trap as before): the traps of `tests/traps` without a supervisor
/// end the program with the same status and the same first line with the switch as without it, on 1 and 4 threads.
#[test]
fn programs_that_trap_without_a_supervisor_end_the_program_as_before() {
    if !here() {
        return;
    }
    for name in ["p06_defer_with_main", "p07_shared_lock_in_place", "p08_shared_modify", "p09_two_children_trap", "p21_server_handler_traps", "q04_main_traps_live_child"] {
        let (_scratch, plain) = {
            let scratch = common::scratch("contain-plain");
            std::fs::copy(traps_dir().join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
            let ext = if cfg!(windows) { "exe" } else { "bin" };
            let exe = scratch.join(format!("{name}.plain.{ext}"));
            let o = common::siq_in(&scratch, &["build", &format!("{name}.sq"), "-o", &exe.to_string_lossy()]);
            assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
            (scratch, exe)
        };
        let (_s2, contained) = build(&traps_dir(), name, &[]);
        for threads in ["1", "4"] {
            let a = run_exe(&plain, threads);
            let b = run_exe(&contained, threads);
            assert_eq!(a.status, 101, "{name}: {}{}", a.stdout, a.stderr);
            assert_eq!(b.status, a.status, "{name} with {threads} threads: {}{}", b.stdout, b.stderr);
            if name == "p09_two_children_trap" && threads == "4" {
                // Two children trap at once on two threads: either report is right, and two runs may name different ones.
                for r in [&a, &b] {
                    let e = first_error(&r.stderr);
                    assert!(e == "error: index 3 out of bounds for length 3" || e == "error: index 4 out of bounds for length 3", "{name}: {e}");
                }
            } else {
                assert_eq!(first_error(&b.stderr), first_error(&a.stderr), "{name} with {threads} threads");
            }
            assert_eq!(b.stderr.matches("error: ").count(), 1, "{name}: one report: {}", b.stderr);
        }
    }
}

/// The flags of a build that are no pass keep their effect on either side of `--no-opt` and `--opt=`, which replace the set of passes (`--contain-traps --no-opt` was refused with
/// `E0526`, as if the first were not there): both orders write the same file, and the table of the stages is printed in both.
#[test]
fn no_opt_and_opt_keep_the_flags_that_are_no_pass() {
    if !here() {
        return;
    }
    let dir = common::program(
        "p.sq",
        "use std.task\n\nfn main() {\n    let r = task.supervise(|_s| {\n        let xs = [1]\n        xs[xs.len()]\n    })\n    print(r)\n}\n",
    );
    let build = |file: &str, flags: &[&str]| {
        let out = dir.join("out.bin").to_string_lossy().into_owned();
        let mut args = vec!["build", file];
        args.extend(flags);
        args.extend(["-o", &out]);
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{flags:?}: {}{}", o.stdout, o.stderr);
        (std::fs::read(&out).unwrap(), o.stderr)
    };
    for set in ["--no-opt", "--opt=dce", "--opt=none"] {
        let (after, _) = build("p.sq", &[set, "--contain-traps"]);
        let (before, _) = build("p.sq", &["--contain-traps", set]);
        assert!(before == after, "{set}: the order of --contain-traps changes the file");
    }
    std::fs::write(dir.join("q.sq"), "fn main() {\n    let xs = [(1, 2), (3, 4)]\n    for x in xs {\n        print(x.0 + x.1)\n    }\n}\n").unwrap();
    for flag in ["--no-flat-lists", "--verify-regs", "--sim", "--verify", "--verify-each"] {
        let (after, _) = build("q.sq", &["--no-opt", flag]);
        let (before, _) = build("q.sq", &[flag, "--no-opt"]);
        assert!(before == after, "the order of {flag} changes the file");
    }
    for flag in ["--time-passes", "--stats"] {
        for order in [["--no-opt", flag], [flag, "--no-opt"]] {
            assert!(build("q.sq", &order).1.contains("codegen"), "{order:?}: no table of the stages");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
