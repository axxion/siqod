//! C52: `task.spawn_thread(|| T) -> task.Thread[T]` with `poll` (never waits), `join` and `is_done`: a job on a thread of the operating system
//! while the caller goes on (a frame loop). `compiler/tests/spawn_thread/*.sq` are the programs. The result is the same on the interpreter
//! (the job runs at the call), natively with any number of threads and on wasm (`compiler/tests/determinism/spawn_thread.sq`, and
//! `spawn_thread_sim.sq` under `--sim`); here are what only a real thread shows: `poll` of a job that cannot end yet, a trap in the job reported
//! once, the result given once, jobs spread over cores, the frame loop of `examples/background_worker.sq`.

mod common;

use std::process::Command;

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join(format!("compiler/tests/spawn_thread/{name}.sq"))).unwrap()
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

/// `poll` of a job that is still running (it waits for a flag only the caller sets) gives `none` a hundred thousand times at once; then the job ends and
/// `join` gives its result. With `SIQ_THREADS=1` ("no threads at all" for the tasks) the job still has a thread of its own.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn poll_never_waits_for_a_running_job() {
    let exe = native("poll", &source("poll"));
    for threads in [None, Some("1"), Some("4")] {
        let mut c = Command::new(&exe);
        if let Some(t) = threads {
            c.env("SIQ_THREADS", t);
        }
        let o = common::run_limited(c, 60);
        assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "none 100000, done false\ntrue\n42\n", ""), "threads {threads:?}");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// A value posted by a job ends the wait of the scheduler for a deadline that is two minutes away, for the task and for the end of the program. (The
/// limits are a minute apart from what is measured, so a busy machine does not matter.)
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_value_posted_by_a_job_ends_a_wait_for_a_time() {
    let exe = native("post_timed", &source("post_timed"));
    for threads in [None, Some("1"), Some("2"), Some("8")] {
        let mut c = Command::new(&exe);
        if let Some(t) = threads {
            c.env("SIQ_THREADS", t);
        }
        let began = std::time::Instant::now();
        let o = common::run_limited(c, 300);
        assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "true true\n", ""), "threads {threads:?}");
        assert!(began.elapsed().as_secs() < 90, "threads {threads:?}: the program ended {:?} after its start", began.elapsed());
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// Two jobs trap: one `error:` report, the first trap's message, status 101, on the interpreter (the job runs at the call: the first trap
/// ends the program there) and natively (whichever job traps first).
#[test]
fn a_trap_in_a_job_is_reported_once() {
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

/// The result is given once, whichever copy of the handle asks: a second `poll` or `join` stops the program with a message.
#[test]
fn the_result_is_given_once() {
    let dir = common::program("twice.sq", &source("twice"));
    let o = common::siq_in(&dir, &["run", "twice.sq"]);
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
    assert_eq!(lines(&o.stdout), "5\n");
    assert!(o.stderr.contains("error: thread: the result was taken already"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = native("twice", &source("twice"));
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
        assert_eq!(lines(&o.stdout), "5\n");
        assert!(o.stderr.contains("error: thread: the result was taken already"), "{}", o.stderr);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// Four jobs at once take about the time of one on a machine with four cores or more (one thread each), not four times it.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn jobs_spread_over_the_cores() {
    let exe = native("spread", &source("spread"));
    let cores = std::thread::available_parallelism().map_or(1, |n| n.get());
    let mut seen = Vec::new();
    let mut ok = false;
    for _ in 0..5 {
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
        let text = lines(&o.stdout);
        let parts: Vec<&str> = text.split_whitespace().collect();
        assert_eq!(parts.len(), 3, "{text}");
        assert_eq!(parts[2], "true", "the four results are four times the one: {text}");
        let (alone, four): (u64, u64) = (parts[0].parse().unwrap(), parts[1].parse().unwrap());
        seen.push((alone, four));
        // Four cores: about 1x (3x allows for a busy machine); fewer: the jobs only have to be right.
        if cores < 4 || four * 10 < alone * 30 {
            ok = true;
            break;
        }
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert!(ok, "four jobs took more than three times one on {cores} cores (alone ms, four ms): {seen:?}");
}

/// The example: while four jobs of about 60 ms run, the work of every frame of the loop stays under 16 ms (up to eight tries, stopping at the first that is clean: a machine busy with other tests can take a frame away from a run, at twice the cores in busy processes the worst frame of a run was 0.2 to 330 ms where an idle machine gives 0.2 ms, but a frame that calls the job takes 60 ms in every run), and the chunks are the same as on any target.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_frame_loop_of_the_example_stays_under_a_frame() {
    let src = std::fs::read_to_string(common::root().join("examples/background_worker.sq")).unwrap();
    let exe = native("background_worker", &src);
    let mut last = String::new();
    let mut ok = false;
    for _ in 0..8 {
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
        last = lines(&o.stdout);
        let mut it = last.lines();
        let chunks = it.next().unwrap();
        assert!(chunks.starts_with("chunks [") && chunks.matches(", ").count() == 3, "{last}");
        if last.contains("under 16 ms: true") {
            ok = true;
            break;
        }
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert!(ok, "a frame took 16 ms or more:\n{last}");
}

/// Past the 64 threads a program may run at once (the `par_*` pool's included) a new job ends the program with one message: no hang, no
/// `invalid memory access`.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn too_many_jobs_end_the_program_with_one_message() {
    let exe = native("many", &source("many"));
    for _ in 0..3 {
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
        assert_eq!(o.stderr.matches("error: ").count(), 1, "{}", o.stderr);
        assert!(o.stderr.contains("too many threads: at most 64 run at once"), "{}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// The same jobs on the interpreter: a job runs at the call, `poll` finds the result at once, and the chunks are the native ones.
#[test]
fn the_interpreter_runs_the_jobs_at_the_call() {
    let src = "use std.task\nfn square(k: Int) -> Int {\n    k * k\n}\npub fn main() {\n    let a = task.spawn_thread(|| square(6))\n    print(a.is_done())\n    print(a.poll().unwrap())\n    let b = task.spawn_thread(|| \"done\")\n    print(b.join())\n}\n";
    assert_eq!(common::interp(src).unwrap(), "true\n36\ndone\n");
}

/// A job of the shape `||->()` in a program that also has a task of that shape that waits: the job runs, on the interpreter and natively (before, the
/// thread called it as a frame: `tag of Closure`, `entered unreachable code`).
#[test]
fn a_job_runs_next_to_a_waiting_task_of_the_same_closure_type() {
    let want = "[10, 11, 12]\n";
    let dir = common::program("with_tasks.sq", &source("with_tasks"));
    let o = common::siq_in(&dir, &["run", "with_tasks.sq"]);
    assert_eq!((o.status, lines(&o.stdout).as_str()), (0, want), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = native("with_tasks", &source("with_tasks"));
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

/// A Linux program that links the C library has its threads from it (9.942): `par_map` runs its parts on several threads, and jobs call
/// into C. Before, such a program, the compiler among them, had one thread for `par_map`.
#[cfg(all(target_os = "linux", any(target_arch = "x86_64", target_arch = "aarch64")))]
#[test]
fn a_program_that_links_c_runs_par_map_on_several_threads() {
    let exe = native("linked", &source("linked"));
    let mut c = Command::new(&exe);
    c.env("SIQ_THREADS", "4");
    let o = common::run_limited(c, 60);
    assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "true\n15\n790\n", ""));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// What one thread allocates and another frees is allocated again: three pairs of threads hand 30,000 byte strings (170 MB) over with at most 32 a pair alive. The blocks freed stayed on the list of
/// the thread that freed them, for ever, and the program held all of it.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn blocks_freed_by_another_thread_are_used_again() {
    use std::io::{BufRead, BufReader};
    let exe = native("handed_over", &source("handed_over"));
    let mut child = Command::new(&exe).stdin(std::process::Stdio::piped()).stdout(std::process::Stdio::piped()).spawn().unwrap();
    let mut line = String::new();
    BufReader::new(child.stdout.take().unwrap()).read_line(&mut line).unwrap();
    let peak = common::memory_kb(child.id());
    drop(child.stdin.take());
    let status = child.wait().unwrap();
    assert_eq!((line.trim(), status.code()), ("30000 made, 0 wrong", Some(0)));
    eprintln!("peak memory {peak} KiB");
    assert!(peak < 48 * 1024, "the program used {peak} KiB");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// `task.worker_id` names the slot of a thread, 1 to 64, and the scheduler has a row for each. On Windows the numbers went up in twos after the blocks of the threads had grown, and a program with more
/// than 32 threads trapped in the library.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn every_thread_has_the_number_of_its_slot() {
    let exe = native("ids", &source("ids"));
    let o = common::run_limited(Command::new(&exe), 60);
    assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, "64 0 wrong 0\n", ""));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// A program whose tasks all wait while a job of a thread or a pool runs is no deadlock: the job may `post`, `close`, `cancel` or start the job that
/// does. It ended in `deadlock: every task is waiting` natively, where the interpreter (the job runs at the call) goes on. `wakes.sq` waits in every
/// way there is (`recv`, `select`, `join`, the end of a scope, a cancelled task), `hosted.sq` in a host loop.
#[test]
fn a_wait_for_what_a_job_will_do_is_no_deadlock() {
    for (name, want) in [("wakes", "bad 0\ntrue\n"), ("hosted", "12\n")] {
        let dir = common::program(&format!("{name}.sq"), &source(name));
        let o = common::siq_in(&dir, &["run", &format!("{name}.sq")]);
        assert_eq!((o.status, lines(&o.stdout).as_str()), (0, want), "{name}: {}", o.stderr);
        let _ = std::fs::remove_dir_all(&dir);
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        {
            let exe = native(name, &source(name));
            for threads in [None, Some("1"), Some("2"), Some("8")] {
                for run in 0..10 {
                    let mut c = Command::new(&exe);
                    if name == "wakes" {
                        c.arg("8");
                    }
                    if let Some(t) = threads {
                        c.env("SIQ_THREADS", t);
                    }
                    let o = common::run_limited(c, 120);
                    assert_eq!((o.status, lines(&o.stdout).as_str(), o.stderr.as_str()), (0, want, ""), "{name}, threads {threads:?}, run {run}");
                }
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// The other side: when no job is left that could wake a task, the program is in a deadlock and says so, also beside an idle pool, a thread nobody joined,
/// one given up and the threads of `par_map` and `task.pool`; and it says so when the last job ends, not at the next look of a thread that sleeps
/// (a second later: the fastest run of a kind is compared, so a busy machine does not matter).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_deadlock_is_found_when_the_last_job_is_over() {
    let kinds = ["joined", "unjoined", "detached", "idle_pool", "pool_late", "helpers", "threads", "scope", "join", "woken_once"];
    let (stuck, hosted) = (native("stuck", &source("stuck")), native("hosted", &source("hosted")));
    for (exe, kind) in kinds.iter().map(|k| (&stuck, *k)).chain([(&hosted, "stuck")]) {
        for threads in [None, Some("1"), Some("2"), Some("8")] {
            let mut fastest = std::time::Duration::MAX;
            for run in 0..5 {
                let mut c = Command::new(exe);
                c.arg(kind);
                if let Some(t) = threads {
                    c.env("SIQ_THREADS", t);
                }
                let began = std::time::Instant::now();
                let o = common::run_limited(c, 60);
                fastest = fastest.min(began.elapsed());
                assert_eq!((o.status, lines(&o.stdout).as_str()), (101, "over\n"), "{kind}, threads {threads:?}, run {run}: {}", o.stderr);
                assert!(o.stderr.starts_with("error: deadlock: every task is waiting\n"), "{kind}, threads {threads:?}, run {run}: {}", o.stderr);
            }
            assert!(fastest.as_millis() < 900, "{kind}, threads {threads:?}: the fastest run took {fastest:?}");
        }
    }
    let _ = std::fs::remove_dir_all(stuck.parent().unwrap());
    let _ = std::fs::remove_dir_all(hosted.parent().unwrap());
}

/// A job that traps while every task waits ends the program with its own message, with `--contain-traps` too (a job is no task of a supervised scope).
#[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
#[test]
fn a_job_that_traps_while_every_task_waits_ends_the_program() {
    let src = "use std.task\nuse std.time\nfn main() !async {\n    let ch: task.Channel[Int] = task.channel()\n    let r = task.supervise(|s| {\n        let t = s.spawn(|| {\n            let _h = task.spawn_thread(|| {\n                time.sleep(time.Duration.from_millis(30))\n                let xs = [1, 2]\n                xs[if ch.try_send(1) { 5 } else { 4 }]\n            })\n            let _first = ch.recv()\n            ch.recv().unwrap_or(0)\n        })\n        t.try_join()\n    })\n    print(r.is_ok())\n}\n";
    let exe = common::build_exe("job_trap_waits", &src, &["--contain-traps"]).unwrap();
    for run in 0..10 {
        let o = common::run_limited(Command::new(&exe), 60);
        assert_eq!((o.status, o.stdout.as_str()), (101, ""), "run {run}: {}", o.stderr);
        assert!(o.stderr.starts_with("error: index 5 out of bounds for length 2"), "run {run}: {}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
