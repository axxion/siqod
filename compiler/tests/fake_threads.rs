//! 9.358: the effect fakes (`with net = net.fake(..)`, `fs.memory()`, `rand.seeded`, `time.fixed`, `io.input`) are safe with several threads.
//!
//! A fake lives in one word of the data area. Before 9.358 every operation took the value out of the word and put it back with plain
//! loads and stores, so two threads unboxed the same box (a double free: `invalid memory access`), lost updates (a parked task that
//! was never woken: a hang) and a third thread that found the word empty took the program for one with no fake at all (the real
//! network). The word is a lock now, and what crosses the lock is shared (atomic counts).
//!
//! `compiler/tests/fake_threads/*.sq` run natively with 1, 2, 4 and 8 threads, `SIQ_FAKE_RUNS` times each (30 at first), and must
//! print the same lines every time and finish (a hang is a failure: the limit is 60 s). The same programs run on the interpreter, which
//! is the oracle. `traps/p21_server_handler_traps.sq` (a `net.fake` server with tasks, which trapped with `invalid memory access` or
//! hung in most runs with a pool of 4) runs with a pool and must end with its one trap report.

mod common;

use std::path::PathBuf;
use std::process::Command;

/// The programs and the lines each prints, whatever the schedule. `rand.sq` draws the first 200 words of one stream (which task gets
/// which depends on the schedule, so it prints the sum and the xor, which do not): a fake generator under `par_*` is one shared stream,
/// not one stream per task, by design.
const PROGRAMS: [(&str, &str); 8] = [
    ("net", "bad 0 of 200\nnot found\n"),
    ("fs", "pieces wrote 200 whole true\ngood 4000 files 4000 log 200\n"),
    ("rand", "words 200 sum 2198125794282328641 xor -6887200103223376401\n"),
    ("time", "clock 1200 early 0\n"),
    ("io", "lines 200 distinct 200 bytes 1290 next end\n"),
    ("late_wake", "sleeps cut short 0\n"),
    ("overlap", "bad 0 of 200, on the disk 0, clock true, socket true\n"),
    ("udp", "bad 0 of 1000\n"),
];

fn runs() -> usize {
    std::env::var("SIQ_FAKE_RUNS").ok().and_then(|v| v.parse().ok()).unwrap_or(30)
}

fn source(name: &str) -> PathBuf {
    common::root().join(format!("compiler/tests/fake_threads/{name}.sq"))
}

fn lines(s: &str) -> String {
    s.replace("\r\n", "\n")
}

#[test]
fn the_programs_print_the_same_lines_on_the_interpreter() {
    for (name, want) in PROGRAMS {
        let dir = common::scratch(&format!("fakethr-interp-{name}"));
        std::fs::copy(source(name), dir.join(format!("{name}.sq"))).unwrap();
        let o = common::siq_in(&dir, &["run", &format!("{name}.sq")]);
        // (a program that seeds the generator in `main` on purpose is told so by W0015: 9.296)
        assert_eq!((o.status, lines(&o.stdout).as_str(), common::without_warning(&o.stderr, "W0015").as_str()), (0, want, ""), "{name} on the interpreter");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn exe_of(dir: &std::path::Path, name: &str) -> PathBuf {
    dir.join(if cfg!(windows) { format!("{name}.exe") } else { format!("{name}.bin") })
}

/// One program, built once and run `runs()` times at each number of threads: the failures (status, lines, a hang), as text.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn run_program(name: &str, want: &str) -> Vec<String> {
    let dir = common::scratch(&format!("fakethr-native-{name}"));
    std::fs::copy(source(name), dir.join(format!("{name}.sq"))).unwrap();
    let exe = exe_of(&dir, name);
    let o = common::siq_in(&dir, &["build", &format!("{name}.sq"), "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
    let mut failures = Vec::new();
    for threads in ["1", "2", "4", "8"] {
        for run in 0..runs() {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads).stdin(std::process::Stdio::null());
            let o = common::run_limited(c, 60);
            if o.status == common::TIMED_OUT {
                failures.push(format!("{name}, {threads} threads, run {run}: hung"));
            } else if o.status != 0 || lines(&o.stdout) != want || !o.stderr.is_empty() {
                failures.push(format!("{name}, {threads} threads, run {run}: status {} stdout {:?} stderr {:?}", o.status, o.stdout, o.stderr));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    failures
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_fakes_hold_with_one_two_four_and_eight_threads() {
    let all = common::parallel(&PROGRAMS, |(name, want)| run_program(name, want));
    let failures: Vec<String> = all.into_iter().flatten().collect();
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

/// The trap corpus' server (`net.fake`, a listener, a handler that traps, `task.scope`) with a pool of 4 threads: one trap report,
/// the trap's message, no `invalid memory access`, no hang.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_server_of_the_trap_corpus_ends_with_its_one_trap_with_a_pool() {
    let name = "p21_server_handler_traps";
    let dir = common::scratch("fakethr-p21");
    std::fs::copy(common::root().join(format!("compiler/tests/traps/{name}.sq")), dir.join(format!("{name}.sq"))).unwrap();
    let exe = exe_of(&dir, name);
    let o = common::siq_in(&dir, &["build", &format!("{name}.sq"), "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let mut failures = Vec::new();
    for threads in ["1", "2", "4", "8"] {
        for run in 0..runs() {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads).stdin(std::process::Stdio::null());
            let o = common::run_limited(c, 60);
            let reports = o.stderr.matches("error: ").count();
            if o.status == common::TIMED_OUT {
                failures.push(format!("{threads} threads, run {run}: hung"));
            } else if o.status != 101 || reports != 1 || !o.stderr.contains("index 9 out of bounds for length 3") || o.stderr.contains("invalid memory access") {
                failures.push(format!("{threads} threads, run {run}: status {} reports {reports} stderr {:?}", o.status, o.stderr));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.iter().take(20).cloned().collect::<Vec<_>>().join("\n"));
}

/// 9.402: the split connection of `ws` over `net.fake` (a reader task and a writer task on one connection, a server task and a client
/// task), five rounds in each process, with 2, 4 and 8 threads. A task that registered itself as a waiter of a fake connection and was woken
/// by another thread before it parked was never woken (`task.sys_unpark` found it not waiting and dropped the wake): about 13 of 100 runs
/// hung with 8 threads on Windows, 3 of 60 ended in `deadlock: every task is waiting` on Linux. `SIQ_FAKE_RUNS` (30) sets the runs at 8 threads,
/// a half at 4 and a third at 2; a run is 30 seconds at most and the test stops after five failures, so a hang costs a bounded time.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_split_connection_over_the_fake_network_never_loses_a_wake_with_threads() {
    let name = "ws_split";
    let dir = common::scratch("fakethr-wssplit");
    std::fs::copy(source(name), dir.join(format!("{name}.sq"))).unwrap();
    let want = {
        let o = common::siq_in(&dir, &["run", &format!("{name}.sq")]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{name} on the interpreter: {}", o.stdout);
        lines(&o.stdout)
    };
    assert_eq!(want.lines().count(), 20, "{want}");
    let exe = exe_of(&dir, name);
    let o = common::siq_in(&dir, &["build", &format!("{name}.sq"), "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
    let mut failures = Vec::new();
    for (threads, n) in [("8", runs()), ("4", runs() / 2), ("2", runs() / 3)] {
        for run in 0..n {
            if failures.len() >= 5 {
                break;
            }
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads).stdin(std::process::Stdio::null());
            let o = common::run_limited(c, 30);
            if o.status == common::TIMED_OUT {
                failures.push(format!("{threads} threads, run {run}: hung"));
            } else if o.status != 0 || lines(&o.stdout) != want || !o.stderr.is_empty() {
                failures.push(format!("{threads} threads, run {run}: status {} stdout {:?} stderr {:?}", o.status, o.stdout, o.stderr));
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    assert!(failures.is_empty(), "{} failures:\n{}", failures.len(), failures.join("\n"));
}
