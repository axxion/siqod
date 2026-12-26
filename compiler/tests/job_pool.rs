//! 9.433: `task.job_pool(n)` with `submit(|| T) -> task.Job[T]`, `poll` (never waits), `join`, `is_done`, `queued` and `close`: jobs wait in a queue
//! and at most `n` run at a time, so a program that has a hundred jobs does not meet the 64 threads of `task.spawn_thread`.
//! `compiler/tests/job_pool/*.sq` are the programs. The results are the same on the interpreter (the job runs at the call), natively with any
//! number of threads and on wasm (`compiler/tests/determinism/job_pool.sq`, and `job_pool_sim.sq` under `--sim`); here are what only real
//! threads show: 200 jobs through 4 workers, `poll` while a job runs and another waits, a pool that runs dry again and again, a trap reported
//! once, and the frame loop of `examples/chunk_queue.sq`.

mod common;

use std::process::Command;

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join(format!("compiler/tests/job_pool/{name}.sq"))).unwrap()
}

fn lines(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// The program `name` built natively (with the leak check): its path.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn native(name: &str, src: &str) -> std::path::PathBuf {
    match common::build_exe(name, src, &["--check-leaks"]) {
        Ok(p) => p,
        Err(e) => panic!("{name} did not build:\n{e}"),
    }
}

const MANY: &str = "same true\npeak at most 4 true\nsum 101081420\n";

/// 200 jobs through a pool of 4 (the 64 threads of `spawn_thread` would end the program at 70): the results are those of calling the function
/// one after the other and no more than 4 jobs ran at once; on the interpreter the jobs run at the call and the output is the same.
#[test]
fn two_hundred_jobs_through_four_workers() {
    let dir = common::program("many.sq", &source("many"));
    let o = common::siq_in(&dir, &["run", "many.sq"]);
    assert_eq!((o.status, lines(&o.stdout).as_str()), (0, MANY), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = native("many", &source("many"));
        for threads in [None, Some("1"), Some("4"), Some("16")] {
            let mut c = Command::new(&exe);
            if let Some(t) = threads {
                c.env("SIQ_THREADS", t);
            }
            let o = common::run_limited(c, 60);
            assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, MANY, ""), "threads {threads:?}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// A job that cannot end holds the only worker and another job waits behind it: `poll` of both gives `none` a hundred thousand times at once,
/// `queued` says one waits, then the jobs end in order and `close` leaves nothing queued.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn poll_never_waits_for_a_running_or_a_queued_job() {
    let exe = native("poll", &source("poll"));
    for threads in [None, Some("1"), Some("4")] {
        let mut c = Command::new(&exe);
        if let Some(t) = threads {
            c.env("SIQ_THREADS", t);
        }
        let o = common::run_limited(c, 60);
        assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "none 200000, done false false, queued 1\ntrue\n1\n2\nqueued 0\n", ""), "threads {threads:?}");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// A pool that runs dry again and again (3,000 jobs one after the other, then a frame loop that submits and polls) does not pile up threads
/// (the ended workers are joined), and a `par_map` and a `spawn_thread` job after it still find threads.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_pool_that_runs_dry_again_and_again_keeps_no_slot() {
    let exe = native("churn", &source("churn"));
    for threads in [None, Some("1"), Some("8")] {
        let mut c = Command::new(&exe);
        if let Some(t) = threads {
            c.env("SIQ_THREADS", t);
        }
        let o = common::run_limited(c, 120);
        assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "sum 8997000\npolled 80200\n8 5\n", ""), "threads {threads:?}");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// Two jobs trap: one `error:` report, the first trap's message, status 101, on the interpreter and natively.
#[test]
fn a_trap_in_a_pool_job_is_reported_once() {
    let dir = common::program("trap.sq", &source("trap"));
    let o = common::siq_in(&dir, &["run", "trap.sq"]);
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stderr.matches("error: ").count(), 1, "{}", o.stderr);
    assert!(o.stderr.contains("index 5 out of bounds for length 2"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = native("trap", &source("trap"));
        for threads in ["1", "4", "8"] {
            for _ in 0..5 {
                let mut c = Command::new(&exe);
                c.env("SIQ_THREADS", threads);
                let o = common::run_limited(c, 60);
                assert_eq!(o.status, 101, "{threads} threads: {}{}", o.stdout, o.stderr);
                assert_eq!(o.stderr.matches("error: ").count(), 1, "{threads} threads: {}", o.stderr);
                assert!(o.stderr.contains("index 5 out of bounds for length 2") || o.stderr.contains("index 7 out of bounds for length 2"), "{}", o.stderr);
                assert!(!o.stderr.contains("invalid memory access"), "{}", o.stderr);
            }
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The result is given once, whichever copy of the handle asks; a job submitted after `close` stops the program with a message.
#[test]
fn the_result_is_given_once_and_close_ends_submits() {
    let dir = common::program("twice.sq", &source("twice"));
    let o = common::siq_in(&dir, &["run", "twice.sq"]);
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
    assert_eq!(lines(&o.stdout), "5\n");
    assert!(o.stderr.contains("error: job: the result was taken already"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let dir = common::program("submit_after_close.sq", &source("submit_after_close"));
    let o = common::siq_in(&dir, &["run", "submit_after_close.sq"]);
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
    assert_eq!(lines(&o.stdout), "1\n");
    assert!(o.stderr.contains("error: job pool: submit after close"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A job that submits to its own pool (one worker) and a `close` called twice.
#[test]
fn a_job_may_submit_to_its_own_pool() {
    let dir = common::program("nested.sq", &source("nested"));
    let o = common::siq_in(&dir, &["run", "nested.sq"]);
    assert_eq!((o.status, lines(&o.stdout).as_str()), (0, "3\n7\nclosed\n"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = native("nested", &source("nested"));
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "3\n7\nclosed\n", ""));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// Tasks that wait share the program with the pool's jobs, with jobs that give a number and jobs that give `()` (the shape of the task's closure),
/// `spawn_thread` jobs and `with pool`: no job is called as a frame, on the interpreter and natively.
#[test]
fn waiting_tasks_and_pool_jobs_share_a_program() {
    let want = "[\"0:4\", \"1:9\", \"2:16\"]\n[0, 1, 2, 10, 11, 12]\n30\n";
    let dir = common::program("mixed.sq", &source("mixed"));
    let o = common::siq_in(&dir, &["run", "mixed.sq"]);
    assert_eq!((o.status, lines(&o.stdout).as_str()), (0, want), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = native("mixed", &source("mixed"));
        for threads in [None, Some("1"), Some("4")] {
            let mut c = Command::new(&exe);
            if let Some(t) = threads {
                c.env("SIQ_THREADS", t);
            }
            let o = common::run_limited(c, 60);
            assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, want, ""), "threads {threads:?}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// 3,000 jobs queue behind one that holds the only worker (the queue drops its taken prefix several times) and run first in, first out.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_long_queue_keeps_its_order() {
    let exe = native("long_queue", &source("long_queue"));
    let o = common::run_limited(Command::new(&exe), 120);
    assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "queued 3000\n-1\nin order true, sum 8997000, ran 3000\n", ""));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// `par_map` has started 47 threads (`SIQ_THREADS=48`) and a pool of `job_pool_cores` gets 100 jobs that all hold: the pool takes what is left of
/// the 64 threads (12 workers), the rest of the jobs wait, and the program does not end with `too many threads`.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_pool_of_the_cores_leaves_room_for_the_par_pool() {
    let exe = native("budget", &source("budget"));
    let mut c = Command::new(&exe);
    c.env("SIQ_THREADS", "48");
    let o = common::run_limited(c, 120);
    assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "300 4950\n", ""));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// A pool never closed and handles dropped: the program runs and ends with the right numbers, on the interpreter too. Built without the leak
/// check: the worker threads that ended and were not joined by a `close` are what it would report (see the sheet).
#[test]
fn a_pool_needs_no_close_to_run() {
    let want = "ran 40, kept 4, sum 1969589\n";
    let dir = common::program("no_close.sq", &source("no_close"));
    let o = common::siq_in(&dir, &["run", "no_close.sq"]);
    assert_eq!((o.status, lines(&o.stdout).as_str()), (0, want), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = match common::build_exe("no_close", &source("no_close"), &[]) {
            Ok(p) => p,
            Err(e) => panic!("no_close did not build:\n{e}"),
        };
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, want, ""));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// The example: 100 chunks of terrain on a pool while a 16 ms frame loop draws; the work of every frame stays under 16 ms (up to eight tries, stopping at the first that is clean: a machine busy with other tests can take a frame away from a run, at twice the cores in busy processes the worst frame of a run was 0.2 to 330 ms where an idle machine gives 0.2 ms, but a frame that calls the job takes 60 ms in every run), and the chunks are the same as on any target.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_frame_loop_of_the_example_stays_under_a_frame() {
    let src = std::fs::read_to_string(common::root().join("examples/chunk_queue.sq")).unwrap();
    let exe = native("chunk_queue", &src);
    let mut last = String::new();
    let mut ok = false;
    for _ in 0..8 {
        let o = common::run_limited(Command::new(&exe), 120);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
        last = lines(&o.stdout);
        assert!(last.starts_with("chunks 100, checksum "), "{last}");
        if last.contains("under 16 ms: true") {
            ok = true;
            break;
        }
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert!(ok, "a frame took 16 ms or more:\n{last}");
}

/// `src` with `siq run` and natively (each with a limit of 60 s, as what is tested is a hang): the same status and output, and the errors of each.
fn both_ways(name: &str, src: &str) -> (i32, String, Vec<String>) {
    let dir = common::program(&format!("{name}.sq"), src);
    let mut c = Command::new(common::siq());
    c.current_dir(&dir).args(["run", &format!("{name}.sq")]);
    let o = common::run_limited(c, 60);
    let mut errs = vec![lines(&o.stderr)];
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe(name, src, &[]).unwrap();
        for _ in 0..10 {
            let n = common::run_limited(Command::new(&exe), 60);
            assert_eq!((n.status, lines(&n.stdout)), (o.status, lines(&o.stdout)), "{name}: {}", n.stderr);
            errs.push(lines(&n.stderr));
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    let _ = std::fs::remove_dir_all(&dir);
    (o.status, lines(&o.stdout), errs)
}

/// A job that joins one queued behind it on a full pool hung for ever, on both; a job that closes its pool did natively.
#[test]
fn a_pool_whose_threads_wait_for_its_own_jobs_is_a_deadlock() {
    let full = "error: deadlock: every thread of the job pool waits in `join` for a job of the pool\n";
    let one = "use std.task\nfn main() {\n    let p = task.job_pool(1)\n    let a = p.submit(|| {\n        let b = p.submit(|| 2)\n        b.join() + 1\n    })\n    print(a.join())\n    p.close()\n}\n";
    let deep = "use std.task\nfn down(p: task.JobPool, n: Int) -> Int {\n    if n == 0 {\n        return 0\n    }\n    p.submit(|| down(p, n - 1)).join() + 1\n}\nfn main() {\n    let p = task.job_pool(3)\n    print(down(p, 3))\n    print(down(p, 4))\n}\n";
    let close = "use std.task\nfn main() {\n    let p = task.job_pool(2)\n    let a = p.submit(|| {\n        p.close()\n        1\n    })\n    print(a.join())\n}\n";
    for (name, src, out, want) in [
        ("pool_one", one, "", full),
        ("pool_deep", deep, "3\n", full),
        ("pool_close", close, "", "error: deadlock: a job closes the pool that runs it, and `close` waits for the job\n"),
    ] {
        let (status, stdout, errs) = both_ways(name, src);
        assert_eq!((status, stdout.as_str()), (101, out), "{name}: {errs:?}");
        assert!(errs.iter().all(|e| e.starts_with(want)), "{name}: {errs:?}");
    }
}

/// What looks like it and is none: jobs that wait for jobs while a thread of the pool is free or busy, for a job of another pool, and
/// for one that takes long.
#[test]
fn a_pool_that_can_go_on_is_no_deadlock() {
    let src = "use std.task\nuse std.time\nfn slow(n: Int) -> Int !time {\n    time.sleep(time.Duration.from_millis(60))\n    n\n}\nfn main() !time {\n    let p = task.job_pool(3)\n    let q = task.job_pool(1)\n    var hs: List[task.Job[Int]] = []\n    for i in 0..2 {\n        hs.push(p.submit(|| p.submit(|| slow(i)).join() + q.submit(|| slow(10)).join()))\n    }\n    var sum = 0\n    for h in hs {\n        sum += h.join()\n    }\n    let one = task.job_pool(1)\n    let other = task.job_pool(1)\n    sum += one.submit(|| other.submit(|| slow(100)).join()).join()\n    print(sum)\n}\n";
    let (status, stdout, errs) = both_ways("pool_fine", src);
    assert_eq!((status, stdout.as_str()), (0, "121\n"), "{errs:?}");
}
