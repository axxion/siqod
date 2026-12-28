//! Values that cross from one thread to another (`docs/design.md` section 4, "Counts across threads"). A reference count is plain while one owner's thread
//! reaches the object, and atomic from the moment a second one may, which can be before there is a second thread: a value put into a channel, a `Shared`, the
//! file system of a test, a task or a job while the program has one thread is found there by the threads that start later. Each program of `crossing/` makes
//! such a value, keeps it, starts threads and lets both sides take and drop references as fast as they can: a plain count loses updates then, and the run
//! ends with a leak, a value that is freed twice, or wrong numbers. `stress.sq` does a little of everything (`crossing/stress.sh` runs it for hours on a machine).
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::process::Command;

const RUNS: usize = 5;

const PROGRAMS: &[(&str, &str, &str)] = &[
    ("borrowed", include_str!("crossing/borrowed.sq"), "120000 360000\n"),
    ("cell", include_str!("crossing/cell.sq"), "900000 900000 3\n"),
    ("channel", include_str!("crossing/channel.sq"), "1440000 3 30\n"),
    ("faked", include_str!("crossing/faked.sq"), "1500000 1500000 5\n"),
    ("jobs", include_str!("crossing/jobs.sq"), "192600 3\n"),
    ("lock", include_str!("crossing/lock.sq"), "6000\n"),
    ("pool", include_str!("crossing/pool.sq"), "3000000 3\n"),
    ("result", include_str!("crossing/result.sq"), "1200000\n"),
    ("stress", include_str!("crossing/stress.sq"), "3870 8000 350 720000 200\n"),
];

#[test]
fn a_value_that_crossed_before_the_first_thread_is_counted_by_both_sides() {
    for (name, src, want) in PROGRAMS {
        let src = src.replace("\r\n", "\n");
        for flags in [vec!["--check-leaks"], vec!["--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &src, &flags).expect("it builds");
            for run in 0..RUNS {
                // Without the variable `par_map`, `task.pool` and the like start the threads, after the values were made; with it (the fourth run)
                // the pool is there before `main`.
                let mut c = Command::new(&exe);
                c.env_remove("SIQ_THREADS");
                if run % 4 == 3 {
                    c.env("SIQ_THREADS", "4");
                }
                let out = common::output_within(&mut c).expect("it runs");
                let err = String::from_utf8_lossy(&out.stderr);
                assert_eq!((out.status.code(), err.as_ref()), (Some(0), ""), "{name} {flags:?}, run {run}");
                assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), *want, "{name} {flags:?}, run {run}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// The other backends run these programs on one thread: the interpreter prints the same.
#[test]
fn the_interpreter_prints_the_same() {
    for (name, src, want) in PROGRAMS {
        // (the loops of the others are long for it, and `lock.sq` and `borrowed.sq` wait for a counter that another thread moves)
        if ["jobs", "stress"].contains(name) {
            let (out, trap) = common::interp_full(&src.replace("\r\n", "\n"), &[]).expect("it compiles");
            assert_eq!((out.replace("\r\n", "\n").as_str(), trap), (*want, None), "{name}");
        }
    }
}
