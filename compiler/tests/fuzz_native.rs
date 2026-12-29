//! `siq fuzz --native` (7.5a): the `fuzz` blocks run in a native program with the interpreter's edge counters, a round of inputs to
//! a child process, and leaks (`--check-leaks`) as crashes. The two ways to run a block count the same edges and keep the same
//! corpus, so the same seed and the same round size give the same report (`fuzz_blocks.rs` has the interpreter's tests).

mod common;

use common::{Out, scratch, siq_in, siq_in_env};
use std::path::{Path, PathBuf};

fn project(src: &str) -> PathBuf {
    let dir = scratch("fuzznative");
    std::fs::write(dir.join("t.sq"), src).unwrap();
    dir
}

fn fuzz(dir: &Path, args: &[&str]) -> Out {
    let mut a = vec!["fuzz", "t.sq"];
    a.extend_from_slice(args);
    siq_in(dir, &a)
}

/// The report line with the timing cut off (the rest is the same on every run).
fn stable(o: &Out) -> String {
    o.stdout.lines().map(|l| l.split(" (").next().unwrap_or(l).to_string()).collect::<Vec<_>>().join("\n")
}

const SCORE: &str = "fn score(data: Bytes) -> Int {
    var n = 0
    var i = 0
    while i < data.len() {
        let b = data.byte_at(i)
        if b == 65 {
            n += 3
        } else if b > 200 {
            n += 1
        } else if b % 7 == 0 {
            n += 2
        }
        i += 1
    }
    n
}

fn two(pattern: Str, data: Bytes) -> Int {
    if pattern.byte_len() > 2 and data.len() > 2 and pattern.byte_at(0) == data.byte_at(0) {
        return 1
    }
    0
}

fuzz \"score\" (data: Bytes) {
    let s = score(data)
    if s > 100000 {
        panic(\"never\")
    }
}

fuzz \"two\" (pattern: Str, data: Bytes) {
    let _x = two(pattern, data)
}
";

#[test]
fn the_native_program_counts_the_edges_the_interpreter_counts() {
    // The same seed and the same round size: the same inputs, the same edges, the same corpus, whichever way a block is run.
    let dir = project(SCORE);
    for seed in ["7", "8"] {
        let i = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", seed, "--batch", "4096"]);
        let n = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", seed, "--native"]);
        assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
        assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
        assert_eq!(stable(&i), stable(&n), "seed {seed}");
        assert!(n.stdout.contains("3000 execs"), "{}", n.stdout);
    }
    // The library's readers, whose code is larger (loops, calls through the library, text and bytes): every block of the example.
    let parsers = std::fs::read_to_string(common::root().join("examples/fuzz/parsers.sq")).unwrap();
    let dir = project(&parsers);
    let i = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "3", "--batch", "4096"]);
    let n = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "3", "--native"]);
    assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
    assert_eq!(stable(&i), stable(&n));
    assert!(n.stdout.lines().count() >= 9, "{}", n.stdout);
}

/// A program that hashes: the CPU's SHA-256 instructions (SHA-NI, x86-64) take the place of the compression's loops natively, and the
/// interpreter has none, so the native program that counted edges ran other blocks than the interpreter did on a CPU that has them (the
/// edges of `password_roundtrip` of `examples/fuzz/parsers.sq` differed by three on such a machine). The counting program runs the
/// portable code, and the two report the same.
#[test]
fn the_cpus_sha_instructions_do_not_change_the_edges_counted() {
    let dir = project("use std.crypto

fuzz \"sum\" (data: Bytes) {
    let text = \"{data.len()} and some more text to make blocks \".repeat(8)
    let h = crypto.sha256(text.to_bytes())
    assert h.len() == 32
}
");
    let i = fuzz(&dir, &["--no-save", "--runs", "300", "--seed", "4", "--batch", "4096"]);
    let n = fuzz(&dir, &["--no-save", "--runs", "300", "--seed", "4", "--native"]);
    assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
    assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
    assert_eq!(stable(&i), stable(&n));
    assert!(i.stdout.contains("300 execs"), "{}", i.stdout);
}

#[test]
fn a_native_run_is_the_same_for_the_same_seed() {
    let dir = project(SCORE);
    let a = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native"]);
    let b = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native"]);
    let c = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native", "--jobs", "2"]);
    let d = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native", "--jobs", "2"]);
    assert_eq!(stable(&a), stable(&b));
    assert_eq!(stable(&c), stable(&d));
    assert_eq!(a.status, 0, "{}{}", a.stdout, a.stderr);
    assert_eq!(c.status, 0, "{}{}", c.stdout, c.stderr);
}

#[test]
fn a_crash_found_natively_is_the_interpreters_crash() {
    let dir = project("fn parse(data: Bytes) {\n    if data.len() >= 3 and data.byte_at(0) == 70 and data.byte_at(1) == 85 and data.byte_at(2) == 90 {\n        panic(\"magic reached\")\n    }\n}\n\nfuzz \"magic\" (data: Bytes) {\n    parse(data)\n}\n");
    let o = fuzz(&dir, &["--native", "--seed", "2"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("magic reached"), "{}", o.stdout);
    assert!(o.stdout.contains("input: 46 55 5a  \"FUZ\" (3 bytes"), "{}", o.stdout);
    // It is saved where `siq test` replays it, and the replay fails on the interpreter with the same message.
    assert!(o.stdout.contains("testdata/fuzz/magic/crash-"), "{}", o.stdout);
    let t = siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(t.status, 1, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains("magic reached"), "{}", t.stdout);
}

/// A run that fails once and not again (a file, a race of threads) is told as it failed, not with the status 0 of the run that was made to confirm it.
#[test]
fn a_failure_that_does_not_come_again_is_told_as_it_was() {
    let dir = project("use std.fs\nfuzz \"once\"(data: Bytes) {\n    if not fs.exists(\"mark.txt\") {\n        let _w = fs.write_text(\"mark.txt\", \"x\")\n        panic(\"only the first time\")\n    }\n    assert data.len() >= 0\n}\n");
    let o = fuzz(&dir, &["--native", "--runs", "50", "--no-save"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("only the first time") && o.stdout.contains("(once: "), "{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("status 0"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_input_that_runs_too_long_is_a_crash_natively_too() {
    let dir = project("fn spin(data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 1 {\n        while true {\n        }\n    }\n}\n\nfuzz \"spin\" (data: Bytes) {\n    spin(data)\n}\n");
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "20000", "--fuel", "100000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("evaluation budget exhausted"), "{}", o.stdout);
    assert!(o.stdout.contains("(2 bytes"), "{}", o.stdout);
}

#[test]
fn a_leak_is_a_crash() {
    let leaky = "fn grab(n: Int)!unsafe {\n    unsafe {\n        let p: Ptr[U8] = Ptr.alloc(n)\n        p.write(1)\n    }\n}\n\nfuzz \"leaky\" (data: Bytes) {\n    if data.len() > 2 and data.byte_at(0) == 42 and data.byte_at(1) == 7 {\n        grab(16)\n    }\n}\n";
    let dir = project(leaky);
    // Without `--check-leaks` the leak is not looked for (and the interpreter has no allocator to count).
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "20000", "--seed", "3"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = fuzz(&dir, &["--check-leaks", "--runs", "20000", "--seed", "3"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("memory leak"), "{}", o.stdout);
    // Minimized to the three bytes it needs, and saved; the next run starts from it and meets the leak at once.
    assert!(o.stdout.contains("input: 2a 07 00  \"*\\x07\\x00\" (3 bytes") || o.stdout.contains("input: 2a 07 00 (3 bytes"), "{}", o.stdout);
    let files: Vec<_> = std::fs::read_dir(dir.join("testdata/fuzz/leaky")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(files.iter().filter(|f| f.starts_with("crash-")).count(), 1, "{files:?}");
    let again = fuzz(&dir, &["--check-leaks", "--runs", "100", "--seed", "9"]);
    assert_eq!(again.status, 1, "{}{}", again.stdout, again.stderr);
    assert!(again.stdout.contains("CRASH at exec") && again.stdout.contains("memory leak"), "{}", again.stdout);
    // A block that frees what it takes is never flagged.
    let clean = project("fuzz \"clean\" (data: Bytes) {\n    var parts: List[Str] = []\n    for b in data {\n        parts.push(\"{b}\")\n    }\n    let s = Str.join_all(parts)\n    assert s.byte_len() >= data.len()\n}\n");
    let o = fuzz(&clean, &["--check-leaks", "--no-save", "--runs", "3000", "--seed", "1"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("no crash"), "{}", o.stdout);
}

#[test]
fn blocks_the_native_driver_cannot_feed_run_on_the_interpreter() {
    // The driver makes `Bytes` and `Str` parameters; a block of other types is fuzzed by the interpreter in the same run.
    let dir = project("fuzz \"typed\" (a: Int, b: Int, flag: Bool) {\n    if a == 7 and b == -3 and flag {\n        panic(\"typed\")\n    }\n}\n\nfuzz \"plain\" (data: Bytes) {\n    assert data.len() < 100000\n}\n");
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "200000", "--seed", "2", "typed"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("typed"), "{}", o.stdout);
    let o = fuzz(&dir, &["--check-leaks", "--no-save", "--runs", "10", "typed"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("`--check-leaks` runs the block `typed` natively"), "{}", o.stderr);
}

#[test]
fn a_block_in_a_module_of_a_package_and_a_block_that_uses_threads() {
    // A package whose `fuzz` block is in a module `main` does not import, and a block that starts tasks.
    let pkg = scratch("fuzznative_pkg");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"fuzzpkg\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "fn main() {\n    print(\"hi\")\n}\n").unwrap();
    std::fs::write(pkg.join("src/reader.sq"), "pub fn check(data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 77 and data.byte_at(1) == 78 {\n        panic(\"module reached\")\n    }\n}\n\nfuzz \"module\" (data: Bytes) {\n    check(data)\n}\n\nfuzz \"par\" (data: Bytes) {\n    let xs: List[Int] = [1, 2, 3]\n    let ys = xs.par_map(|x| x + data.len())\n    assert ys.len() == 3\n}\n").unwrap();
    let o = siq_in(&pkg, &["fuzz", ".", "module", "--native", "--no-save", "--runs", "20000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("module reached"), "{}", o.stdout);
    // The whole number of inputs the block in the module gets: an input starts a scheduler and no thread.
    let o = siq_in(&pkg, &["fuzz", ".", "par", "--native", "--no-save", "--runs", "20000", "--seed", "1"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("fuzz \"par\": 20000 execs"), "{}", o.stdout);
}

/// Blocks that run tasks and jobs in each of the ways the library has.
const TASKS: &str = r#"use std.task
use std.time

fn weigh(b: Int) -> Int {
    if b == 65 {
        3
    } else if b > 200 {
        1
    } else if b % 7 == 0 {
        2
    } else {
        0
    }
}

fuzz "score" (data: Bytes) {
    var xs: List[Int] = []
    for b in data {
        xs.push(b)
    }
    let ys = xs.par_map(weigh)
    let n = xs.par_reduce(0, |a, b| a + b)
    assert ys.len() == data.len() and n >= 0
}

fuzz "pipe" (data: Bytes) {
    let c: task.Channel[Int] = task.channel_bounded(2)
    let total = task.scope(|s| {
        let _w = s.spawn(|| {
            for b in data {
                c.send(weigh(b))
            }
            c.close()
        })
        let h = s.spawn(|| {
            var n = 0
            loop {
                match c.recv() {
                    some(x) => n += x
                    none => break
                }
            }
            n
        })
        h.join()
    })
    assert total >= 0
}

fuzz "pool" (data: Bytes) {
    task.pool(4)
    let n = data.len()
    let r = task.scope(|s| {
        let a = s.spawn(|| {
            task.yield_now()
            n + 1
        })
        let b = s.spawn(|| n + 2)
        b.detach()
        a.join()
    })
    assert r == n + 1
}

fuzz "jobs" (data: Bytes) {
    let t = task.spawn_thread(|| data.len().to[Float]() + 0.5)
    let p = task.job_pool(2)
    var jobs: List[task.Job[Int]] = []
    for b in data {
        jobs.push(p.submit(|| weigh(b)))
    }
    var n = 0
    for j in jobs {
        n += j.join()
    }
    p.close()
    assert t.join() > 0.0 and n >= 0
}

fuzz "deadline" (data: Bytes) {
    let r = task.with_deadline(600000, || {
        var n = 0
        for b in data {
            n += weigh(b)
            task.yield_now()
        }
        n
    })
    assert r.is_ok()
}

fuzz "naps" (data: Bytes) {
    with time = time.fixed(0) {
        let r = task.scope(|s| {
            let a = s.spawn(|| {
                task.sleep(3)
                data.len()
            })
            let b = s.spawn(|| {
                task.sleep(1)
                task.yield_now()
                1
            })
            a.join() + b.join()
        })
        assert r == data.len() + 1
    }
}

fuzz "outside" (data: Bytes) {
    let c: task.Channel[Int] = task.channel()
    for b in data {
        let _sent = c.try_send(b)
    }
    let t = task.spawn_thread(|| -> Res[Int, Str] {
        ok(data.len())
    })
    t.detach()
    assert not c.is_closed()
}
"#;

fn fuzz_threads(dir: &Path, args: &[&str], threads: &str) -> Out {
    let mut a = vec!["fuzz", "t.sq"];
    a.extend_from_slice(args);
    siq_in_env(dir, &a, "SIQ_THREADS", std::ffi::OsStr::new(threads))
}

/// The edges of a block that runs tasks are those of the interpreter, whose tasks run on one thread, whatever `SIQ_THREADS` says. With
/// threads the same input counted other edges each time (a `par_map` over the bytes: 338 with one thread, 1,703 with two and 7,682 with
/// eight), and most of the inputs were saved as if they had reached new code. `outside` leaves a channel and a detached job behind in every
/// input: the interpreter starts each from nothing, so an equal report says that the native program does too.
#[test]
fn a_block_that_runs_tasks_reports_what_the_interpreter_does_with_any_number_of_threads() {
    let dir = project(TASKS);
    let i = fuzz(&dir, &["--no-save", "--runs", "1500", "--seed", "6", "--batch", "4096"]);
    assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
    assert_eq!(i.stdout.lines().count(), 7, "{}", i.stdout);
    for threads in ["1", "2", "8"] {
        let n = fuzz_threads(&dir, &["--no-save", "--runs", "1500", "--seed", "6", "--native"], threads);
        assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
        assert_eq!(stable(&i), stable(&n), "SIQ_THREADS={threads}");
    }
}

/// No thread is made for an input, with eight asked for: a job is over when the call that starts it returns (it takes far longer than that),
/// and the parts of a `par_map` run in their order. (`task.worker_id()` would say nothing: it is a constant in the fuzzing program.)
#[test]
fn no_thread_is_made_for_an_input() {
    let dir = project(r#"use std.task

fn work(n: Int) -> Int {
    var x = n
    for i in 0..20000 {
        x = (x * 31 + i) % 1000003
    }
    x
}

fuzz "here" (data: Bytes) {
    task.pool(4)
    let n = data.len()
    let t = task.spawn_thread(|| work(n))
    assert t.is_done()
    let p = task.job_pool(3)
    let j = p.submit(|| work(n))
    assert j.is_done()
    let order: Shared[List[Int]] = Shared.new([])
    let xs: List[Int] = [1, 2, 3, 4, 5, 6, 7, 8]
    let ys = xs.par_map(|x| {
        order.lock(|mut o| o.push(x))
        x
    })
    p.close()
    assert t.join() == j.join() and ys == xs and order.get() == xs
}
"#);
    let o = fuzz_threads(&dir, &["--native", "--no-save", "--runs", "1000", "--seed", "1"], "8");
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1000 execs"), "{}", o.stdout);
}

/// A block that reaches no socket, file or C function has a clock that only its own sleeps and waits move, in both engines: which of two
/// timers has come due when the scheduler looks was the machine's doing (479, 482 or 483 edges for one seed), and an input that sleeps for
/// ten minutes takes no time. A block that reads a file keeps the machine's clock, on which a sleep ends too.
#[test]
fn the_clock_of_a_block_is_the_inputs_and_not_the_machines() {
    let dir = project(r#"use std.fs
use std.task
use std.time

fuzz "sleeps" (data: Bytes) {
    let order: Shared[List[Int]] = Shared.new([])
    let n = data.len()
    let start = time.now()
    task.scope(|s| {
        for k in [3, 1, 2] {
            let _h = s.spawn(|| {
                task.sleep(k * 200000 + n)
                order.lock(|mut o| o.push(k))
            })
        }
    })
    let ms = time.now().since(start).nanos() / 1000000
    assert order.get() == [1, 2, 3] and ms >= 600000 + n and ms < 600100 + n
}

fuzz "until" (data: Bytes) {
    let start = time.now()
    var looks = 0
    while time.now().since(start).nanos() < 10000000 {
        looks += 1
    }
    time.sleep(time.Duration.from_millis(5000 + data.len()))
    assert looks == 199
}

fuzz "spin" (data: Bytes) {
    let done: Shared[Bool] = Shared.new(false)
    let n = data.len() % 16
    task.scope(|s| {
        let _a = s.spawn(|| {
            task.sleep(20 + n)
            done.set(true)
        })
        let _b = s.spawn(|| {
            while not done.get() {
                task.yield_now()
            }
        })
    })
}

fuzz "file" (data: Bytes) {
    let there = fs.exists("no-such-file")
    task.scope(|s| {
        let _h = s.spawn(|| task.sleep(1))
    })
    assert not there or data.len() < 0
}
"#);
    let args = ["--no-save", "--runs", "300", "--seed", "3", "--batch", "4096"];
    for name in ["sleeps", "until", "spin"] {
        let i = fuzz(&dir, &[&[name][..], &args].concat());
        assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
        for threads in ["1", "8"] {
            let n = fuzz_threads(&dir, &[&[name, "--native"][..], &args].concat(), threads);
            assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
            assert_eq!(stable(&i), stable(&n), "{name}, SIQ_THREADS={threads}");
        }
    }
    let f = fuzz(&dir, &["file", "--native", "--no-save", "--runs", "100", "--seed", "3"]);
    assert_eq!(f.status, 0, "{}{}", f.stdout, f.stderr);
}

/// A trap in a task, in a part of a `par_map` and in a job is found, with the interpreter's message and input; so is a task that waits for
/// ever, and more jobs held at once than there may be threads.
#[test]
fn a_crash_in_a_task_or_a_job_is_found() {
    let dir = project("use std.task

fn check(data: Bytes) {
    assert data.len() < 2 or data.byte_at(0) != 7
}

fuzz \"task\" (data: Bytes) {
    task.scope(|s| {
        let _h = s.spawn(|| {
            task.yield_now()
            check(data)
        })
    })
}

fuzz \"part\" (data: Bytes) {
    let xs: List[Int] = [1, 2, 3]
    let _ys = xs.par_map(|x| {
        check(data)
        x
    })
}

fuzz \"job\" (data: Bytes) {
    task.spawn_thread(|| check(data)).join()
}

fuzz \"stuck\" (data: Bytes) {
    let c: task.Channel[Int] = task.channel()
    task.scope(|s| {
        let _h = s.spawn(|| {
            if data.len() < 2 or data.byte_at(0) != 7 {
                c.send(1)
            }
        })
        let _x = c.recv()
    })
}

fuzz \"held\" (data: Bytes) {
    var held: List[task.Thread[Int]] = []
    if data.len() > 1 and data.byte_at(0) == 7 {
        for i in 0..65 {
            held.push(task.spawn_thread(|| i))
        }
    }
    for h in held {
        let _x = h.join()
    }
}
");
    for (block, message) in [
        ("task", "assertion failed"),
        ("part", "assertion failed"),
        ("job", "assertion failed"),
        ("stuck", "deadlock: every task is waiting"),
        ("held", "too many threads: at most 64 run at once"),
    ] {
        let args = ["--no-save", "--runs", "20000", "--seed", "2", block];
        let i = fuzz(&dir, &[&args[..], &["--batch", "4096"]].concat());
        let n = fuzz_threads(&dir, &[&args[..], &["--native"]].concat(), "8");
        assert_eq!(n.status, 1, "{block}: {}{}", n.stdout, n.stderr);
        assert!(n.stdout.contains(message), "{block}: {}", n.stdout);
        assert!(n.stdout.contains("input: 07 00 (2 bytes") || n.stdout.contains("input: 07 00  "), "{block}: {}", n.stdout);
        assert_eq!(stable(&i), stable(&n), "{block}");
    }
}

/// What one input leaves behind (a detached task, a detached job, their notes in the scheduler) is not there for the next, and is no leak of it.
#[test]
fn what_an_input_detached_is_no_leak_of_the_next() {
    let dir = project("use std.task

fuzz \"left\" (data: Bytes) {
    let n = data.len()
    let t = task.spawn_thread(|| -> Res[Str, Str] {
        ok(\"{n}\")
    })
    if n % 2 == 1 {
        t.detach()
    } else {
        assert t.join().is_ok()
    }
}

fuzz \"left task\" (data: Bytes) {
    let n = data.len()
    task.scope(|s| {
        let h = s.spawn(|| {
            task.yield_now()
            \"{n}\"
        })
        if n % 2 == 1 {
            h.detach()
        }
    })
}
");
    let o = fuzz_threads(&dir, &["--check-leaks", "--no-save", "--runs", "3000", "--seed", "1"], "8");
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.matches("no crash").count(), 2, "{}", o.stdout);
}

#[test]
fn a_stack_overflow_is_a_crash_natively_too() {
    let dir = project("fn deep(n: Int) -> Int {\n    if n < 0 {\n        return 0\n    }\n    1 + deep(n + 1)\n}\n\nfuzz \"deep\" (data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 3 {\n        let _x = deep(0)\n    }\n}\n");
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "20000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("CRASH at exec") && o.stdout.contains("(2 bytes"), "{}", o.stdout);
}
