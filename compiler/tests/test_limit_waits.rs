//! 9.1077: a run or a test whose time is up says where it was (the hung line and the lines that led to it) and where every task
//! waits, also where a sleeping task keeps a deadlock from being found (`--timeout`, on the interpreter).

mod common;

const HANG: &str = "fn step(n: Int) -> Int {\n    var i = n\n    while i > 0 {\n        i = i + 1 - 1\n    }\n    i\n}\ntest \"asili\" {\n    assert step(3) == 0\n}\n";

const STUCK: &str = "use std.task\nfn stuck(ch: task.Channel[Int]) -> Int !async {\n    ch.recv().unwrap_or(0)\n}\nfn beat() !async {\n    loop {\n        task.sleep(200)\n    }\n}\nfn both() !async !stdio {\n    let ch: task.Channel[Int] = task.channel()\n    task.scope(|s| {\n        s.spawn(|| beat())\n        let h = s.spawn(|| stuck(ch))\n        print(h.join())\n    })\n}\n";

fn has(text: &str, parts: &[&str]) {
    for p in parts {
        assert!(text.contains(p), "no `{p}` in:\n{text}");
    }
}

#[test]
fn a_test_out_of_time_names_the_hung_line_and_the_test_line() {
    let work = common::program("hang.sq", HANG);
    let o = common::siq_in(&work, &["test", "--timeout", "2", "hang.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{all}");
    has(&all, &["limit of 2 s", "hang.sq:3:", "(in step)", "hang.sq:9:"]);
}

#[test]
fn a_test_out_of_time_names_every_waiting_task() {
    let src = format!("{STUCK}test \"stuck\" {{\n    both()\n}}\n");
    let work = common::program("stuck.sq", &src);
    let o = common::siq_in(&work, &["test", "--timeout", "2", "stuck.sq"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{all}");
    has(&all, &["limit of 2 s", "waiting: task ", "stuck.sq:3:", "(in stuck)", "stuck.sq:7:", "(in beat)", "stuck.sq:15:"]);
}

#[test]
fn a_run_out_of_time_says_the_same() {
    let src = format!("{STUCK}fn main() {{\n    both()\n}}\n");
    let work = common::program("stuckrun.sq", &src);
    let o = common::siq_in(&work, &["run", "stuckrun.sq", "--timeout", "2"]);
    assert_eq!(o.status, 101, "{}", o.stderr);
    has(&o.stderr, &["error: the program ran longer than its limit of 2 s", "waiting: task ", "(in stuck)", "stuckrun.sq:3:", "(in beat)"]);
    let work = common::program("hangrun.sq", &HANG.replace("test \"asili\" {\n    assert step(3) == 0\n}", "fn main() {\n    print(step(3))\n}"));
    let o = common::siq_in(&work, &["run", "hangrun.sq", "--timeout=2"]);
    assert_eq!(o.status, 101, "{}", o.stderr);
    has(&o.stderr, &["ran longer", "in step at hangrun.sq:", "in main at hangrun.sq:9"]);
}

/// `siq test FILE --sim --seed 1 --filter NAME` with `more`: the trace file it writes.
fn sim_trace(work: &std::path::Path, file: &str, name: &str, more: &[&str]) -> String {
    let mut args = vec!["test", file, "--sim", "--seed", "1", "--filter", name, "--trace", "t.txt"];
    args.extend_from_slice(more);
    let o = common::siq_in(work, &args);
    assert_eq!(o.status, 0, "{name} {more:?}: {}{}", o.stdout, o.stderr);
    std::fs::read_to_string(work.join("t.txt")).unwrap()
}

const SLEEPS: &str = "use std.task\nuse std.time\ntest \"task sleep\" {\n    task.sleep(1000)\n}\ntest \"clock sleep\" {\n    time.sleep(time.Duration.from_millis(1000))\n}\ntest \"deadline\" {\n    let ch: task.Channel[Int] = task.channel()\n    let r = task.with_deadline(700, || ch.recv())\n    assert r.is_err()\n}\n";

/// The trace of a simulated run is made of the seed alone: a wait that a time limit cuts short outside the simulation is one entry in it.
#[test]
fn a_simulated_trace_is_the_same_with_and_without_a_limit() {
    let work = common::program("sleeps.sq", SLEEPS);
    for name in ["task sleep", "clock sleep", "deadline"] {
        let free = sim_trace(&work, "sleeps.sq", name, &["--timeout", "0"]);
        assert!(free.contains("sleep "), "{free}");
        assert_eq!(free, sim_trace(&work, "sleeps.sq", name, &[]), "{name}: the default limit is in the trace");
        assert_eq!(free, sim_trace(&work, "sleeps.sq", name, &["--timeout", "60"]), "{name}: the limit is in the trace");
    }
    let hashes = |more: &[&str]| {
        let mut args = vec!["test", "sleeps.sq", "--sim", "--native", "--seed", "1", "--json"];
        args.extend_from_slice(more);
        let o = common::siq_in(&work, &args);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let found: Vec<String> = o.stdout.split("\"hash\":\"").skip(1).map(|t| t[..16].to_string()).collect();
        assert_eq!(found.len(), 3, "{}", o.stdout);
        found
    };
    assert_eq!(hashes(&["--timeout", "0"]), hashes(&[]), "native: the limit is in the trace");
}

/// A simulated wait takes no real time, so a run that only waits never ends by itself: the limit still ends it and says where it was.
#[test]
fn a_simulated_test_out_of_time_says_where_it_was() {
    let src = format!("use std.time\n{STUCK}test \"stuck\" {{\n    both()\n}}\ntest \"clock\" {{\n    loop {{\n        time.sleep(time.Duration.from_millis(1000))\n    }}\n}}\n{}", HANG);
    let work = common::program("simhang.sq", &src);
    for (name, parts) in [
        ("stuck", &["waiting: task ", "simhang.sq:4:", "(in stuck)", "simhang.sq:8:", "(in beat)"][..]),
        ("clock", &["simhang.sq:24:"][..]),
        ("asili", &["simhang.sq:29:", "(in step)", "simhang.sq:35:"][..]),
    ] {
        let o = common::siq_in(&work, &["test", "simhang.sq", "--sim", "--seed", "1", "--timeout", "2", "--filter", name]);
        let all = format!("{}{}", o.stdout, o.stderr);
        assert_eq!(o.status, 1, "{all}");
        has(&all, &["limit of 2 s", "simulated with seed 1"]);
        has(&all, parts);
    }
}

/// With `--sim-allow net` a wait for a real socket takes real time: it is one entry of the trace however long it is, and the limit still ends it.
#[test]
fn a_simulated_wait_for_a_real_socket_is_one_entry_and_has_a_limit() {
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let port = l.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut c, _)) = l.accept() {
            std::thread::sleep(std::time::Duration::from_millis(1000));
            let _ = std::io::Write::write_all(&mut c, b"late\n");
        }
    });
    let src = format!("use std.net\ntest \"answered\" {{\n    let c = net.connect(\"127.0.0.1\", {port}).unwrap()\n    assert c.read_line().unwrap().unwrap_or(\"\") == \"late\"\n    c.close()\n}}\ntest \"nobody\" {{\n    let l = net.listen(\"127.0.0.1\", 0).unwrap()\n    let _c = l.accept()\n}}\n");
    let work = common::program("simnet.sq", &src);
    let trace = sim_trace(&work, "simnet.sq", "answered", &["--sim-allow", "net"]);
    let polls = trace.lines().filter(|l| l.contains("task.sys_poll")).count();
    assert!((1..=3).contains(&polls), "{polls} waits:\n{trace}");
    let o = common::siq_in(&work, &["test", "simnet.sq", "--sim", "--seed", "1", "--sim-allow", "net", "--timeout", "2", "--filter", "nobody"]);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{all}");
    has(&all, &["limit of 2 s", "waiting: task 0 at simnet.sq:9:", "simulated with seed 1", "0 passed, 1 failed"]);
}

const DEAD: &str = "use std.task\nfn take(ch: task.Channel[Int]) -> Int !async {\n    ch.recv().unwrap_or(0)\n}\nfn both() !async !stdio {\n    let a: task.Channel[Int] = task.channel()\n    let b: task.Channel[Int] = task.channel()\n    task.scope(|s| {\n        let _x = s.spawn(|| take(a))\n        let h = s.spawn(|| take(b))\n        print(h.join())\n    })\n}\n";

/// A deadlock says where each task waits, with a time limit and without one, as a run out of time does.
#[test]
fn a_deadlock_names_every_waiting_task() {
    let parts = ["deadlock: every task is waiting\n", "waiting: task ", "dead.sq:3:", "(in take)", "dead.sq:11"];
    let work = common::program("dead.sq", &format!("{DEAD}fn main() {{\n    both()\n}}\ntest \"dead\" {{\n    both()\n}}\n"));
    for more in [vec![], vec!["--timeout", "20"]] {
        let mut args = vec!["run", "dead.sq"];
        args.extend_from_slice(&more);
        let o = common::siq_in(&work, &args);
        let said = o.stderr.replace("\r\n", "\n");
        assert_eq!(o.status, 101, "{said}");
        has(&said, &parts);
        assert_eq!(said.matches("waiting: task ").count(), 2, "{said}");
    }
    for more in [vec![], vec!["--timeout", "0"], vec!["--sim", "--seed", "1"]] {
        let mut args = vec!["test", "dead.sq"];
        args.extend_from_slice(&more);
        let o = common::siq_in(&work, &args);
        let said = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
        assert_eq!(o.status, 1, "{said}");
        has(&said, &parts);
    }
}

/// Programs that wait for what still comes are not stopped: a timer, a thread's job, a socket, and a loop of `yield` that another task ends.
#[test]
fn a_wait_that_ends_is_no_deadlock() {
    let src = "use std.task\nuse std.net\nfn main() !async !net {\n    let ch: task.Channel[Int] = task.channel()\n    let flag = Shared.new(false)\n    task.scope(|s| {\n        s.spawn(|| {\n            task.sleep(50)\n            ch.send(1)\n            flag.set(true)\n        })\n        s.spawn(|| {\n            while not flag.get() {\n                task.yield_now()\n            }\n        })\n        print(ch.recv().unwrap_or(0))\n    })\n    print(task.spawn_thread(|| 2).join())\n    let l = net.listen(\"127.0.0.1\", 0).unwrap()\n    task.scope(|s| {\n        s.spawn(|| {\n            var c = l.accept().unwrap()\n            print(c.read_line().unwrap().unwrap_or(\"\"))\n            c.close()\n        })\n        task.sleep(30)\n        var c = net.connect(\"127.0.0.1\", l.port()).unwrap()\n        task.sleep(30)\n        c.write(\"3\\n\").unwrap()\n        c.close()\n    })\n}\n";
    let work = common::program("fine.sq", src);
    let o = common::siq_in(&work, &["run", "fine.sq"]);
    assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (0, "1\n2\n3\n"), "{}", o.stderr);
}
