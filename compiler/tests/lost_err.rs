//! 9.1006: an `err` of a task or a job outside every scope (`task.start`, `task.spawn_thread`, `JobPool.submit`) is not lost: `E0544` where the check
//! sees it (`compiler/tests/diag/e0544_lost_job_err.sq`), else the program fails when `main` or the test returns, on the interpreter, natively (with the
//! leak check) and on wasm, and `detach` gives the result up. The end waits for a job that still runs; a task of `start` that has not ended fails it.
//! The `err` may be anywhere in the result (9.1088): in a tuple, an `Opt`, a list, a map, a struct or an enum of the program, in a scope too.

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
    natively_with(name, src, &["--check-leaks"])
}

/// `natively` with the given flags of `siq build`: a handle that is kept to the end and never taken keeps its result, which `--check-leaks` reports.
fn natively_with(name: &str, src: &str, flags: &[&str]) -> Vec<(i32, String, String)> {
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("t", src, flags).unwrap_or_else(|e| panic!("{name} did not build:\n{e}\n{src}"));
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
        let _ = (name, src, flags);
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

/// Detached threads give their places back: 80 of them, 16 at a time, and then 80 that are joined, meet no `too many threads` (there are 64 places, so a place
/// kept stops the program at the 65th). A program that takes every `err` holds nothing (the leak check is on). No more than that, and 16 of them start
/// together: on a busy machine a thread waits its turn for a large part of a second, and 600 one after the other took longer than the limit of a run.
#[test]
fn detached_threads_give_their_places_back() {
    let src = program("    for b in 0..5 {\n        var ts: List[task.Thread[Res[Int, Str]]] = []\n        for i in 0..16 {\n            ts.push(task.spawn_thread(|| bad(b * 16 + i)))\n        }\n        for t in ts {\n            wait(t)\n            t.detach()\n        }\n    }\n    var n = 0\n    for b in 0..5 {\n        var ts: List[task.Thread[Res[Int, Str]]] = []\n        for i in 0..16 {\n            ts.push(task.spawn_thread(|| bad(b * 16 + i)))\n        }\n        for t in ts {\n            if t.join().is_err() {\n                n += 1\n            }\n        }\n    }\n    print(n)");
    assert_eq!(common::interp(&src), Ok("79\nend\n".to_string()));
    for (status, stdout, stderr) in natively("many", &src) {
        assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "79\nend\n", ""));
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

const STILL: &str = "a task or job started outside a scope was still running when the program ended";

const NESTED: &str = "use std.task\nstruct Kept {\n    n: Int\n    last: Opt[Res[Int, Str]]\n}\nstruct Chain {\n    next: List[Chain]\n    r: Res[Int, Str]\n}\nenum Tree {\n    Leaf(Res[Int, Str])\n    Fork(Tree, Tree)\n}\nstruct Turn {\n    r: Res[Int, Str]\n    e: Way\n}\nenum Way {\n    Stop(Res[Str, Str])\n    Go(Turn)\n}\nenum Ended {\n    Quiet\n    Some(Int, Res[Str, Str])\n    Tagged { r: Res[(), Int] }\n}\nfn bad(n: Int) -> Res[Int, Str] {\n    if n > 0 {\n        err(\"boom {n}\")\n    } else {\n        ok(n)\n    }\n}\n";

/// Results that hold a `Res` inside; `N` is 1 for an `err` and 0 for none.
const SHAPES: [(&str, &str); 17] = [
    ("(Int, Res[Int, Str])", "(7, bad(N))"),
    ("(Str, (Bool, Res[Int, Str]))", "(\"a{N}\", (true, bad(N)))"),
    ("Opt[Res[Int, Str]]", "some(bad(N))"),
    ("List[Res[Int, Str]]", "[bad(0), bad(N), bad(0)]"),
    ("Array[Res[Int, Str], 3]", "[bad(0), bad(0), bad(N)]"),
    ("Res[Res[Int, Str], Str]", "ok(bad(N))"),
    ("Res[List[(Int, Res[Int, Str])], Str]", "ok([(1, bad(0)), (2, bad(N))])"),
    ("Kept", "Kept { n: 1, last: some(bad(N)) }"),
    ("Ended", "Ended.Some(2, bad(N).map(|x| \"{x}\"))"),
    ("Ended", "Ended.Tagged { r: if N > 0 { err(N) } else { ok(()) } }"),
    ("(Ended, Ended)", "(Ended.Quiet, if N > 0 { Ended.Some(1, err(\"x{N}\")) } else { Ended.Quiet })"),
    ("Map[Str, Res[Int, Str]]", "{\n        var m: Map[Str, Res[Int, Str]] = Map.new()\n        let _ = m.insert(\"a\", bad(0))\n        let _ = m.insert(\"b\", bad(N))\n        m\n    }"),
    ("Chain", "Chain { next: [], r: bad(N) }"),
    ("Chain", "Chain { next: [Chain { next: [], r: bad(0) }, Chain { next: [], r: bad(N) }], r: bad(0) }"),
    ("Tree", "Tree.Fork(Tree.Leaf(bad(0)), Tree.Fork(Tree.Leaf(bad(N)), Tree.Leaf(bad(0))))"),
    ("Turn", "Turn { r: bad(0), e: Way.Go(Turn { r: bad(N), e: Way.Stop(ok(\"x\")) }) }"),
    ("Opt[(Str, List[Kept])]", "some((\"k\", [Kept { n: 1, last: none }, Kept { n: 2, last: some(bad(N)) }]))"),
];

/// 9.1088: an `err` inside the result of a task is as lost as one that is the result.
#[test]
fn an_err_inside_a_result_is_not_lost() {
    const IN_SCOPE: &str = "a task returned `err` and nobody joined it";
    let mut cases: Vec<(String, String, &str)> = Vec::new();
    for (ty, value) in SHAPES {
        for bad in [true, false] {
            let make = format!("fn make() -> {ty} {{\n    {}\n}}\n", value.replace('N', if bad { "1" } else { "0" }));
            for (how, body, says) in [
                ("scope", "    task.scope(|s| {\n        let h = s.spawn(|| make())\n        if false {\n            let _ = h.join()\n        }\n    })\n", IN_SCOPE),
                ("start", "    let h = task.start(|| make())\n    while task.sys_drive().live > 0 {\n    }\n    if false {\n        let _ = h.join()\n    }\n", LOST),
                ("thread", "    let h = task.spawn_thread(|| make())\n    if false {\n        let _ = h.join()\n    }\n", LOST),
                ("job", "    let pool = task.job_pool(2)\n    let h = pool.submit(|| make())\n    pool.close()\n    if false {\n        let _ = h.join()\n    }\n", LOST),
            ] {
                cases.push((format!("{ty}, {bad}, {how}"), format!("{NESTED}{make}fn main() {{\n{body}    print(\"end\")\n}}\n"), if bad { says } else { "" }));
            }
        }
    }
    common::parallel(&cases, |(name, src, says)| {
        match common::interp(src) {
            Ok(out) => assert!(says.is_empty() && out == "end\n", "{name}: {out}\n{src}"),
            Err(e) => assert!(!says.is_empty() && e.contains(says), "{name}: {e}\n{src}"),
        }
        for (status, stdout, stderr) in natively_with(name, src, if name.ends_with("scope") { &["--check-leaks"] } else { &[] }) {
            if says.is_empty() {
                assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "end\n", ""), "{name} natively");
            } else {
                assert!(status == 101 && stderr.contains(says), "{name} natively: {status} {stdout}{stderr}");
            }
        }
    });
}

/// A nested result that was joined, detached or cancelled is nobody's loss.
#[test]
fn a_nested_result_that_was_taken_or_given_up_is_fine() {
    let src = format!("{NESTED}fn main() {{\n    task.scope(|s| {{\n        let (n, r) = s.spawn(|| (3, bad(1))).join()\n        print(\"{{n}} {{r.is_err()}}\")\n        s.spawn(|| (3, bad(1))).detach()\n    }})\n    let t = task.spawn_thread(|| [bad(1)])\n    print(t.join()[0].is_err())\n    let done = task.start(|| (4, bad(0)))\n    while task.sys_drive().live > 0 {{\n    }}\n    print(done.poll().is_some())\n    let later = task.start(|| {{\n        task.sleep(1)\n        bad(0)\n    }})\n    print(later.join().is_ok())\n    task.spawn_thread(|| [bad(1)]).detach()\n    let h = task.start(|| {{\n        task.sleep(1000)\n        (1, bad(1))\n    }})\n    task.yield_now()\n    h.cancel()\n}}\n");
    assert_eq!(common::interp(&src), Ok("3 true\ntrue\ntrue\ntrue\n".to_string()));
    for (status, stdout, stderr) in natively_with("taken", &src, &[]) {
        assert_eq!((status, stdout.as_str(), stderr.as_str()), (0, "3 true\ntrue\ntrue\ntrue\n", ""));
    }
}

/// 9.1088: a task that has not ended when the program does fails it (its `err`, or that it did nothing, would go unseen); a cancelled or detached one, or one
/// whose result can hold no `err`, does not.
#[test]
fn a_task_that_still_runs_at_the_end_is_not_lost() {
    let start = |ret: &str, rest: &str| program(&format!("    let h = task.start(|| {{\n        task.sleep(60000)\n        {ret}\n    }})\n    task.sleep(1)\n    print(h.poll().is_some())\n{rest}"));
    for (name, src, lost) in [
        ("a `Res`", start("bad(1)", ""), true),
        ("an `ok`", start("bad(0)", ""), true),
        ("inside", start("(1, bad(0))", ""), true),
        ("never driven", program("    let h = task.start(|| bad(1))\n    if false {\n        print(h.poll().is_some())\n    }"), true),
        ("cancelled", start("bad(1)", "    h.cancel()"), false),
        ("detached", start("bad(1)", "    h.detach()"), false),
        ("a number", start("1", ""), false),
    ] {
        match common::interp(&src) {
            Ok(out) => assert!(!lost && out == "false\nend\n", "{name}: {out}"),
            Err(e) => assert!(lost && e.contains(STILL), "{name}: {e}"),
        }
        for (status, _, stderr) in natively_with(name, &src, &[]) {
            assert!(if lost { status == 101 && stderr.contains(STILL) } else { status == 0 && stderr.is_empty() }, "{name} natively: {status} {stderr}");
        }
    }
}

/// A task of `start` that a thread of the pool is stepping when `main` returns is heard as a job is: the end waits for the step.
#[test]
fn the_end_waits_for_a_step_of_another_thread() {
    let src = |n: i32| format!("use std.time\n{HEAD}fn main() {{\n    let in_it = Atomic.new(0)\n    let h = task.start(|| {{\n        in_it.store(1)\n        let from = time.now()\n        while time.now().since(from).millis() < 300 {{\n        }}\n        bad({n})\n    }})\n    let from = time.now()\n    while in_it.load() == 0 and time.now().since(from).millis() < 200 {{\n        task.yield_now()\n    }}\n    if false {{\n        print(h.join().is_ok())\n    }}\n    print(\"end\")\n}}\n");
    for (n, status, says) in [(1, 101, LOST), (0, 0, "")] {
        for (got, stdout, stderr) in natively_with("a step", &src(n), &[]) {
            assert!(got == status && stdout == "end\n" && if says.is_empty() { stderr.is_empty() } else { stderr.contains(says) }, "{n}: {got} {stdout}{stderr}");
        }
    }
}

/// 9.1088: the end of a native program waits for a job that still runs, so it says what the interpreter says whichever thread is faster; a job that never ends
/// is named after five seconds, not waited for without end. A detached one is not waited for.
#[test]
fn the_end_waits_for_the_jobs() {
    let spin = "fn spin(ms: Int) {\n    let from = time.now()\n    while time.now().since(from).millis() < ms {\n        let _n = task.worker_id()\n    }\n}\n";
    let with = |body: &str| format!("use std.time\n{HEAD}{spin}fn main() {{\n{body}\n    print(\"end\")\n}}\n");
    for (name, body, status, says) in [
        ("an `err` that comes late", "    let t = task.spawn_thread(|| {\n        spin(300)\n        bad(1)\n    })\n    if false {\n        print(t.is_done())\n    }", 101, LOST),
        ("an `ok` that comes late", "    let t = task.spawn_thread(|| {\n        spin(300)\n        bad(0)\n    })\n    if false {\n        print(t.is_done())\n    }", 0, ""),
        ("a job of a pool", "    let pool = task.job_pool(1)\n    let a = pool.submit(|| {\n        spin(200)\n        bad(0)\n    })\n    let b = pool.submit(|| (1, bad(1)))\n    if false {\n        print(a.is_done() and b.is_done())\n    }", 101, LOST),
        ("a job without end", "    let t = task.spawn_thread(|| {\n        spin(40000)\n        bad(0)\n    })\n    if false {\n        print(t.is_done())\n    }", 101, STILL),
        ("a detached job without end", "    task.spawn_thread(|| {\n        spin(40000)\n        bad(0)\n    }).detach()", 0, ""),
    ] {
        for (got, stdout, stderr) in natively_with(name, &with(body), &[]) {
            assert!(got == status && stdout == "end\n" && if says.is_empty() { stderr.is_empty() } else { stderr.contains(says) }, "{name}: {got} {stdout}{stderr}");
        }
    }
}
