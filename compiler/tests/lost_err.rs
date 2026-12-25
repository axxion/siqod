//! 9.1006: an `err` of a task or a job outside every scope (`task.start`, `task.spawn_thread`, `JobPool.submit`) is not lost: `E0544` where the check
//! sees it (`compiler/tests/diag/e0544_lost_job_err.sq`), else the program fails when `main` or the test returns, on the interpreter, natively (with the
//! leak check) and on wasm, and `detach` gives the result up. Natively a program waits for its jobs first (`is_done`): one that still runs when
//! `main` returns is not asked.

mod common;

use std::path::Path;
use std::process::Command;

const LOST: &str = "a task or job started outside a scope returned `err` and nobody took its result";

const HEAD: &str = "use std.task\nfn bad(n: Int) -> Res[Int, Str] {\n    if n > 0 {\n        err(\"boom\")\n    } else {\n        ok(n)\n    }\n}\nfn wait(t: task.Thread[Res[Int, Str]]) {\n    while not t.is_done() {\n        let _n = task.worker_id()\n    }\n}\nfn wait_job(t: task.Job[Res[Int, Str]]) {\n    while not t.is_done() {\n        let _n = task.worker_id()\n    }\n}\nfn drive() {\n    let _d = task.sys_drive()\n}\n";

/// A program whose `main` runs `body` and prints `end`.
fn program(body: &str) -> String {
    format!("{HEAD}fn main() {{\n{body}\n    print(\"end\")\n}}\n")
}

/// The status, standard output and standard error natively, with 1 thread and 4.
fn natively(name: &str, src: &str) -> Vec<(i32, String, String)> {
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("t", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name} did not build:\n{e}\n{src}"));
        let out = ["1", "4"]
            .iter()
            .map(|threads| {
                let mut c = Command::new(&exe);
                c.env("SIQ_THREADS", threads);
                let o = common::run_limited(c, 60);
                (o.status, o.stdout.replace("\r\n", "\n"), o.stderr)
            })
            .collect();
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        out
    }
    #[cfg(not(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))))]
    {
        let _ = (name, src);
        Vec::new()
    }
}

/// The program built for wasm and run by node: whether it ended normally, and what it wrote; `None` without node.
fn on_wasm(name: &str, src: &str) -> Option<(bool, String)> {
    if !Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        return None;
    }
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["build", "t.sq", "--target", "wasm", "-o", "t.wasm"]);
    assert_eq!(o.status, 0, "{name} for wasm: {}{}", o.stdout, o.stderr);
    let mut c = Command::new("node");
    c.arg("--no-warnings").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs")).arg(dir.join("t.wasm"));
    let o = common::run_limited(c, 60);
    let _ = std::fs::remove_dir_all(&dir);
    Some((o.status == 0, format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n")))
}

const LOSING: [(&str, &str); 8] = [
    ("a thread", "    let t = task.spawn_thread(|| bad(1))\n    wait(t)"),
    ("a job of a pool", "    let pool = task.job_pool(2)\n    let j = pool.submit(|| bad(1))\n    pool.close()\n    print(j.is_done())"),
    ("a job of a pool that `with` closes", "    with pool = task.job_pool(2) {\n        let j = pool.submit(|| bad(1))\n        wait_job(j)\n    }"),
    ("a task of `start`", "    let h = task.start(|| bad(1))\n    drive()\n    if false {\n        print(h.poll().is_some())\n    }"),
    ("one of two", "    let a = task.spawn_thread(|| bad(1))\n    let b = task.spawn_thread(|| bad(1))\n    print(a.join().is_err())\n    wait(b)"),
    ("a `main` that waits", "    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    task.sleep(1)"),
    ("a task of `start` in a `main` that waits", "    let h = task.start(|| bad(1))\n    task.sleep(5)\n    if false {\n        print(h.join().is_ok())\n    }"),
    ("an early return", "    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    if t.is_done() {\n        print(\"early\")\n        return\n    }"),
];

const KEEPING: [(&str, &str, &str); 11] = [
    ("joined", "    print(task.spawn_thread(|| bad(1)).join().is_err())", "true\nend\n"),
    ("`ok` nobody took", "    let pool = task.job_pool(1)\n    let j = pool.submit(|| bad(0))\n    pool.close()\n    print(j.is_done())", "true\nend\n"),
    ("a detached thread that is done", "    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    t.detach()\n    t.detach()\n    print(t.is_done())", "false\nend\n"),
    ("a job detached before and one after its end", "    let pool = task.job_pool(1)\n    let a = pool.submit(|| bad(1))\n    a.detach()\n    let b = pool.submit(|| bad(1))\n    pool.close()\n    b.detach()", "end\n"),
    ("a task detached before its end", "    let h = task.start(|| bad(1))\n    h.detach()\n    drive()\n    task.sys_shutdown()", "end\n"),
    ("a task detached after its end", "    let h = task.start(|| bad(1))\n    drive()\n    h.detach()\n    task.sys_shutdown()", "end\n"),
    ("a cancelled task", "    let h = task.start(|| {\n        task.sleep(1000)\n        bad(1)\n    })\n    task.yield_now()\n    h.cancel()", "end\n"),
    ("polled", "    let h = task.start(|| bad(1))\n    drive()\n    print(h.poll().unwrap().is_err())\n    task.sys_shutdown()", "true\nend\n"),
    ("a detached task of a scope", "    task.scope(|s| {\n        s.spawn(|| bad(1)).detach()\n        let k = s.spawn(|| bad(2))\n        task.yield_now()\n        task.yield_now()\n        k.detach()\n    })", "end\n"),
    ("a detached list result", "    task.scope(|s| {\n        s.spawn(|| [\"a\", \"b\"].map(|x| \"{x}{x}\")).detach()\n    })", "end\n"),
    ("a job joined after a host loop ended", "    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    task.run_hosted(|| print(\"hosted\"))\n    print(t.join().is_err())", "hosted\ntrue\nend\n"),
];

#[test]
fn an_err_nobody_took_fails_the_end_of_the_program() {
    common::parallel(&LOSING, |(name, body)| {
        let src = program(body);
        let e = common::interp(&src).expect_err(name);
        assert!(e.contains(LOST), "{name}: {e}");
        for (status, stdout, stderr) in natively(name, &src) {
            assert!(status == 101 && stderr.contains(LOST), "{name} natively: {status} {stdout}{stderr}");
            assert_eq!(stderr.matches("error: ").count(), 1, "{name}: {stderr}");
        }
        if let Some((fine, out)) = on_wasm(name, &src) {
            assert!(!fine && out.contains(LOST), "{name} on wasm: {out}");
        }
    });
}

#[test]
fn a_result_that_was_taken_or_given_up_does_not() {
    common::parallel(&KEEPING, |(name, body, out)| {
        let src = program(body);
        assert_eq!(common::interp(&src).map_err(|e| format!("{name}: {e}")), Ok(out.to_string()), "{name}");
        for (status, stdout, stderr) in natively(name, &src) {
            assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, *out, ""), "{name} natively");
        }
        if let Some((fine, got)) = on_wasm(name, &src) {
            assert!(fine && got == *out, "{name} on wasm: {got}");
        }
    });
}

/// `main` that answers `err` itself reports that one; a `main` with an `Int` or an `ok` is asked before the status is given.
#[test]
fn the_result_of_main() {
    let main = |ret: &str, last: &str| format!("{HEAD}fn main() -> {ret} {{\n    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    {last}\n}}\n");
    for (src, status, says) in [
        (main("Res[Int, Str]", "err(\"mine\")"), 1, "error: mine"),
        (main("Res[Int, Str]", "ok(1)"), 101, LOST),
        (main("Int", "7"), 101, LOST),
        (main("Int", "t.detach()\n    7"), 7, ""),
    ] {
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, &["run", "t.sq"]);
        assert!(o.status == status && o.stderr.contains(says), "{} {}\n{src}", o.status, o.stderr);
        let _ = std::fs::remove_dir_all(&dir);
        for (got, _, stderr) in natively("main", &src) {
            assert!(got == status && stderr.contains(says), "natively {got} {stderr}\n{src}");
        }
    }
}

/// `join` and `poll` after `detach` stop the program.
#[test]
fn a_detached_result_cannot_be_taken() {
    for (name, body, says) in [
        ("a thread joined", "    let t = task.spawn_thread(|| bad(1))\n    t.detach()\n    print(t.join().is_ok())", "thread: the job was detached"),
        ("a job polled", "    let pool = task.job_pool(1)\n    let j = pool.submit(|| bad(1))\n    pool.close()\n    j.detach()\n    print(j.poll().is_some())", "job: the job was detached"),
        ("a task polled", "    let h = task.start(|| bad(1))\n    h.detach()\n    print(h.poll().is_some())", "joined after `detach`"),
        ("a task joined", "    task.scope(|s| {\n        let h = s.spawn(|| 1)\n        h.detach()\n        print(h.join())\n    })", "joined after `detach`"),
    ] {
        let src = program(body);
        let e = common::interp(&src).expect_err(name);
        assert!(e.contains(says), "{name}: {e}");
        for (status, _, stderr) in natively(name, &src) {
            assert!(status == 101 && stderr.contains(says), "{name} natively: {status} {stderr}");
        }
    }
}

/// Detached threads give their places back: 300 of them, a few at a time, and then a job that is joined, meet no `too many threads`. A program that takes every
/// `err` holds nothing (the leak check is on).
#[test]
fn detached_threads_give_their_places_back() {
    let src = program("    for i in 0..300 {\n        let t = task.spawn_thread(|| bad(i))\n        wait(t)\n        t.detach()\n    }\n    var n = 0\n    for i in 0..300 {\n        if task.spawn_thread(|| bad(i)).join().is_err() {\n            n += 1\n        }\n    }\n    print(n)");
    assert_eq!(common::interp(&src), Ok("299\nend\n".to_string()));
    for (status, stdout, stderr) in natively("many", &src) {
        assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "299\nend\n", ""));
    }
}

/// A test fails at its end as `main` does: on the interpreter, natively and in every run of a simulation, and the test after it is not touched.
#[test]
fn a_test_fails_at_its_end() {
    let src = format!("{HEAD}test \"lost thread\" {{\n    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n}}\ntest \"lost task\" {{\n    let h = task.start(|| bad(1))\n    task.sleep(5)\n    if false {{\n        print(h.join().is_ok())\n    }}\n}}\ntest \"early\" {{\n    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    if t.is_done() {{\n        return\n    }}\n    assert false\n}}\ntest \"given up\" {{\n    let t = task.spawn_thread(|| bad(1))\n    wait(t)\n    t.detach()\n}}\ntest \"nothing\" {{\n    assert bad(0).is_ok()\n}}\n");
    let dir = common::program("t.sq", &src);
    let mut ways: Vec<Vec<&str>> = vec![vec!["test", "t.sq", "--json"], vec!["test", "t.sq", "--json", "--sim", "--sim-runs", "3"]];
    if cfg!(all(target_arch = "x86_64", any(windows, target_os = "linux"))) {
        ways.push(vec!["test", "t.sq", "--json", "--native"]);
    }
    for args in ways {
        let o = common::siq_in(&dir, &args);
        assert!(o.stdout.contains("\"passed\":2,\"failed\":3"), "{args:?}: {}{}", o.stdout, o.stderr);
        assert_eq!(o.stdout.matches(LOST).count(), 3, "{args:?}: {}", o.stdout);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Threads detached while they run are joined by a later `spawn_thread` (the call the compiler puts there), with no other `detach` after their end: 40 of
/// them and then 40 that are held at once pass the 64 places. Natively only: elsewhere a job runs at the call and could not wait for the gate.
#[test]
fn spawn_thread_joins_the_threads_detached_while_they_ran() {
    let src = program(
        "    let gate = Atomic.new(0)\n    let ran = Atomic.new(0)\n    for _i in 0..40 {\n        task.spawn_thread(|| {\n            while gate.load() == 0 {\n                let _n = task.worker_id()\n            }\n            let _r = ran.add(1)\n            bad(1)\n        }).detach()\n    }\n    print(ran.load())\n    gate.store(1)\n    while ran.load() < 40 {\n        let _n = task.worker_id()\n    }\n    let one = task.spawn_thread(|| bad(1))\n    wait(one)\n    print(one.join().is_err())\n    var held: List[task.Thread[Res[Int, Str]]] = []\n    for _i in 0..40 {\n        held.push(task.spawn_thread(|| {\n            while gate.load() == 1 {\n                let _n = task.worker_id()\n            }\n            bad(1)\n        }))\n    }\n    gate.store(2)\n    var n = 0\n    for t in held {\n        if t.join().is_err() {\n            n += 1\n        }\n    }\n    print(n)",
    );
    for (status, stdout, stderr) in natively("gated", &src) {
        assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "0\ntrue\n40\nend\n", ""));
    }
}
