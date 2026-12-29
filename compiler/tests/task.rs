//! Structured concurrency (`std.task`) on the interpreter of the compiler under test.

mod common;

fn run(src: &'static str) -> Result<String, String> {
    common::interp(src)
}

fn codes(src: &str) -> Vec<String> {
    common::codes(src)
}

#[test]
fn scopes_spawn_and_join() {
    assert_eq!(run("use std.io\nuse std.task\n\nfn work(n: Int) -> Int {\n    n * n\n}\n\npub fn main() !io !async {\n    let total = task.scope(|s| {\n        let handles = [1, 2, 3].map(|n| s.spawn(|| work(n)))\n        handles.map(|h| h.join()).sum()\n    })\n    io.print(\"{total}\")\n}\n").unwrap(), "14\n");
}

/// Channels carry values in order; tasks take turns at every wait, the same way each run.
#[test]
fn channels_and_turns() {
    assert_eq!(run("use std.io\nuse std.task\n\npub fn main() !io !async {\n    // A producer and a consumer through a channel.\n    let ch: task.Channel[Int] = task.channel()\n    let sum = task.scope(|s| {\n        let consumer = s.spawn(|| {\n            var total = 0\n            loop {\n                match ch.recv() {\n                    some(n) => total += n\n                    none => break\n                }\n            }\n            total\n        })\n        for i in 1..=10 {\n            ch.send(i)\n        }\n        ch.close()\n        consumer.join()\n    })\n    io.print(\"sum {sum}\")\n    // Turns: tasks interleave at each yield, in a fixed order.\n    let log: task.Channel[Str] = task.channel()\n    task.scope(|s| {\n        for name in [\"a\", \"b\"] {\n            let _h = s.spawn(|| {\n                for i in 0..3 {\n                    log.send(\"{name}{i}\")\n                    task.yield_now()\n                }\n            })\n        }\n    })\n    log.close()\n    var order: List[Str] = []\n    loop {\n        match log.recv() {\n            some(x) => order.push(x)\n            none => break\n        }\n    }\n    io.print(order.join(\" \"))\n}\n").unwrap(), "sum 55\na0 b0 a1 b1 a2 b2\n");
}

#[test]
fn deadlocks_and_failures_are_reported() {
    assert_eq!(run("use std.task\npub fn main() !async {\n    let ch: task.Channel[Int] = task.channel()\n    let _x = ch.recv()\n}\n").unwrap_err(), "deadlock: every task is waiting");
    assert_eq!(run("use std.io\nuse std.task\npub fn main() !io !async {\n    let r = task.scope(|s| {\n        let h = s.spawn(|| {\n            let xs: List[Int] = []\n            xs[3]\n        })\n        h.join()\n    })\n    io.print(\"{r}\")\n}\n").unwrap_err(), "index 3 out of bounds for length 0");
}

#[test]
fn effects_flow_through_tasks() {
    // Starting tasks needs `!async`; the task body's effects are the caller's.
    assert_eq!(codes("use std.task\npub fn f() -> Int {\n    task.scope(|_s| 1)\n}\n"), vec!["E0440"]);
    assert_eq!(codes("use std.io\nuse std.task\npub fn f() !async {\n    task.scope(|s| {\n        let _h = s.spawn(|| io.print(\"x\"))\n    })\n}\n"), vec!["E0440"]);
    assert!(codes("use std.io\nuse std.task\npub fn f() !io !async {\n    task.scope(|s| {\n        let _h = s.spawn(|| io.print(\"x\"))\n    })\n}\n").is_empty());
}

/// `select` takes from the first ready channel and ends when all are closed
/// and empty; `par_map` keeps the order of its input.
#[test]
fn select_and_par_map() {
    assert_eq!(run("use std.io\nuse std.task\n\npub fn main() !io !async {\n    // Two producers; the consumer reads whichever has a value, first channel first.\n    let evens: task.Channel[Int] = task.channel()\n    let odds: task.Channel[Int] = task.channel()\n    let log = task.scope(|s| {\n        let _e = s.spawn(|| {\n            for i in 0..3 {\n                evens.send(i * 2)\n                task.yield_now()\n            }\n            evens.close()\n        })\n        let _o = s.spawn(|| {\n            for i in 0..3 {\n                odds.send(i * 2 + 1)\n                task.yield_now()\n            }\n            odds.close()\n        })\n        var seen: List[Str] = []\n        loop {\n            match task.select([evens, odds]) {\n                some((from, n)) => seen.push(\"{from}:{n}\")\n                none => break\n            }\n        }\n        seen.join(\" \")\n    })\n    io.print(log)\n    let squares = task.par_map([1, 2, 3, 4, 5], |n| n * n)\n    io.print(\"{squares.join(\",\")}\")\n    let words = task.par_map([\"a\", \"bb\", \"ccc\"], |w| w.len())\n    io.print(\"{words.sum()}\")\n}\n").unwrap(), "0:0 1:1 0:2 1:3 0:4 1:5\n1,4,9,16,25\n6\n");
}

/// Waiting in `select` with nothing able to send is a deadlock.
#[test]
fn select_deadlock() {
    let src = "use std.task\npub fn main() !async {\n    let a: task.Channel[Int] = task.channel()\n    let b: task.Channel[Int] = task.channel()\n    let _x = task.select([a, b])\n}\n";
    assert_eq!(run(src).unwrap_err(), "deadlock: every task is waiting");
}

/// The task programs of the library tests, which wait for channels, scopes, times and sockets.
pub const HOSTED: &[(&str, &str)] = &[
    ("task_channels", include_str!("lib/task_channels.sq")),
    ("task_float_result", include_str!("lib/task_float_result.sq")),
    ("task_heap_results", include_str!("lib/task_heap_results.sq")),
    ("task_scope", include_str!("lib/task_scope.sq")),
    ("task_select_par", include_str!("lib/task_select_par.sq")),
    ("threads_tasks", include_str!("lib/threads_tasks.sq")),
    ("with_scope", include_str!("lib/with_scope.sq")),
    ("with_named", include_str!("lib/with_named.sq")),
    ("net_echo", include_str!("lib/net_echo.sq")),
    ("net_wait", include_str!("lib/net_wait.sq")),
    ("net_timeouts", include_str!("lib/net_timeouts.sq")),
    ("http_loopback", include_str!("lib/http_loopback.sq")),
];

/// The scheduler as a guest of a host loop (5.6c6): every task program prints what it prints under the
/// scheduler's own loop when a host loop written in Siqod drives it (`task.run_hosted`), failures and deadlocks
/// included.
#[test]
fn programs_give_the_same_output_driven_by_a_host_loop() {
    for (name, src) in HOSTED {
        let hosted = common::hosted(src).unwrap_or_else(|| panic!("{name}: no `main` to wrap"));
        assert_eq!(run_any(&hosted), run_any(src), "{name} driven by a host loop");
    }
    for src in [
        "use std.task\npub fn main() !async {\n    let ch: task.Channel[Int] = task.channel()\n    let _x = ch.recv()\n}\n",
        "use std.io\nuse std.task\npub fn main() !io !async {\n    let r = task.scope(|s| {\n        let h = s.spawn(|| {\n            let xs: List[Int] = []\n            xs[3]\n        })\n        h.join()\n    })\n    io.print(\"{r}\")\n}\n",
    ] {
        let hosted = common::hosted(src).unwrap();
        let (a, b) = (run_any(&hosted), run_any(src));
        assert!(a.is_err() && a == b, "{a:?} against {b:?}");
    }
}

fn run_any(src: &str) -> Result<String, String> {
    common::interp(src)
}

/// A timer and a channel make progress while the host loop does other work; a thread's `post` wakes the loop;
/// cancelled tasks, the scopes they opened and the functions they were in end, and whoever joins them fails.
#[test]
fn a_host_loop_drives_timers_channels_threads_and_cancellation() {
    assert_eq!(run(include_str!("host/progress.sq")).unwrap(), "sum 30 more than one drive true a deadline was reported true other work true\n");
    assert_eq!(run(include_str!("host/thread.sq")).unwrap(), "sum 15 posted 5\n");
    assert_eq!(run(include_str!("host/cancel.sq")).unwrap(), "live 2 deadline true\nlive 0 deadline -1\nlive 0\nscope done 7\ndone\n");
    let joined = "use std.task\npub fn main() !async {\n    task.scope(|s| {\n        let h = s.spawn(|| task.sleep(100000))\n        task.yield_now()\n        h.cancel()\n        h.join()\n    })\n}\n";
    assert_eq!(run(joined).unwrap_err(), "a task that was cancelled was joined");
}

/// A program in which `n` tasks each send one value on a shared channel and the scope's body receives them all, then joins every task.
fn round_trips(n: usize) -> String {
    format!("use std.task\nfn main() -> Unit !async {{\n    let ch = task.channel()\n    let r = task.scope(|s| {{\n        var hs: List[task.Handle[Int]] = []\n        for i in 0..{n} {{\n            hs.push(s.spawn(|| {{\n                ch.send(i)\n                i\n            }}))\n        }}\n        var sum = 0\n        for _ in 0..{n} {{\n            match ch.recv() {{\n                some(x) => sum += x\n                none => {{}}\n            }}\n        }}\n        for h in hs {{\n            sum += h.join()\n        }}\n        sum\n    }})\n    print(r)\n}}\n")
}

/// A host loop entered inside a task (`web_task.run_fake`, `task.run_hosted` in a `main` that waits) leaves the scheduler to the loop that runs that task: with a pool,
/// the program used to hang (test 8 of `web_fake/basics.sq` under `SIQ_THREADS=4`), and a task that waits for what nothing brings must still fail. Every run is
/// killed after a time limit.
#[test]
fn a_host_loop_inside_a_task_leaves_the_scheduler_running() {
    let src = include_str!("host/nested.sq");
    assert_eq!(common::interp(src).unwrap(), "sibling 7\nafter 3\nwoken\n");
    let exe = common::build_exe("host_nested", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let stuck = "use std.task\nuse std.web\nuse std.web_task\nfn main() !web !audio !async {\n    let pg = web.fake()\n    with web = pg {\n        web_task.run_fake(pg, || {\n            let ch: task.Channel[Int] = task.channel()\n            let _v = ch.recv()\n        })\n    }\n}\n";
    let stuck = common::build_exe("host_nested_stuck", stuck, &[]).unwrap_or_else(|e| panic!("{e}"));
    for threads in ["1", "4"] {
        for _ in 0..10 {
            let mut c = std::process::Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = common::run_limited(c, 60);
            assert!(o.status == 0 && o.stdout == "sibling 7\nafter 3\nwoken\n", "SIQ_THREADS={threads}: {} {:?} {:?}", o.status, o.stdout, o.stderr);
        }
        let mut c = std::process::Command::new(&stuck);
        c.env("SIQ_THREADS", threads);
        let o = common::run_limited(c, 60);
        assert!(o.status == 101 && o.stderr.contains("deadlock: every task waits"), "SIQ_THREADS={threads}: {} {:?}", o.status, o.stderr);
    }
}

/// The cost of the scheduler grows with the number of tasks, not with its square: 4 times the tasks take about 4 times as long (a
/// quadratic scheduler takes 16 times, and 100,000 tasks seconds natively). Ratios, not seconds, so a slow machine does not fail it.
#[test]
fn many_tasks_scale_linearly_natively() {
    let small = common::build_exe("rt_small", &round_trips(20_000), &[]).unwrap_or_else(|e| panic!("{e}"));
    let large = common::build_exe("rt_large", &round_trips(80_000), &[]).unwrap_or_else(|e| panic!("{e}"));
    let time = |exe: &std::path::Path, want: &str| {
        let t = std::time::Instant::now();
        let o = common::output_within(&mut std::process::Command::new(exe)).unwrap();
        let secs = t.elapsed().as_secs_f64();
        assert_eq!(common::text(&o.stdout), want);
        secs
    };
    let a = time(&small, "399980000\n");
    let b = time(&large, "6399920000\n");
    assert!(b < 2.0 || b < a.max(0.02) * 8.0, "20000 tasks took {a:.3} s, 80000 tasks took {b:.3} s: super-linear");
}

/// A program in which each of `n` tasks sends its number on a shared channel and waits for the answer on a channel of its own, which the scope's body
/// sends after it receives the number (a round trip per task, the shape of the cross-language benchmark W15).
fn answered(n: usize) -> String {
    format!("use std.task\nconst N = {n}\nfn main() !async {{\n    let in_ch: task.Channel[Int] = task.channel()\n    var outs: List[task.Channel[Int]] = List.with_capacity(N)\n    for _i in 0..N {{\n        outs.push(task.channel())\n    }}\n    let total: Shared[Int] = Shared.new(0)\n    task.scope(|s| {{\n        for i in 0..N {{\n            s.spawn(|| {{\n                in_ch.send(i)\n                let v = outs[i].recv().unwrap()\n                total.update(|x| x + v)\n            }})\n        }}\n        for _j in 0..N {{\n            let i = in_ch.recv().unwrap()\n            outs[i].send(i * 2)\n        }}\n    }})\n    print(total.get())\n}}\n")
}

/// Waiting tasks cost the idle path of the scheduler nothing: 4 times the round trips take about 4 times as long (a quadratic idle path
/// takes 16 times; 100,000 tasks took 27 s of processor time on Windows when it spun over the waiters). Ratios, not seconds.
#[test]
fn answered_tasks_scale_linearly_natively() {
    let small = common::build_exe("ans_small", &answered(25_000), &[]).unwrap_or_else(|e| panic!("{e}"));
    let large = common::build_exe("ans_large", &answered(100_000), &[]).unwrap_or_else(|e| panic!("{e}"));
    let time = |exe: &std::path::Path, want: &str| {
        let t = std::time::Instant::now();
        let o = common::output_within(&mut std::process::Command::new(exe)).unwrap();
        let secs = t.elapsed().as_secs_f64();
        assert_eq!(common::text(&o.stdout), want);
        secs
    };
    let best = |exe: &std::path::Path, want: &str| (0..3).map(|_| time(exe, want)).fold(f64::MAX, f64::min);
    let a = best(&small, "624975000\n");
    let b = best(&large, "9999900000\n");
    assert!(b < 2.0 || b < a.max(0.02) * 8.0, "25000 tasks took {a:.3} s, 100000 tasks took {b:.3} s: super-linear");
}

#[test]
fn many_tasks_scale_linearly_interpreted() {
    let time = |n: usize, want: &str| {
        let t = std::time::Instant::now();
        assert_eq!(run(Box::leak(round_trips(n).into_boxed_str())).unwrap(), want);
        t.elapsed().as_secs_f64()
    };
    let a = time(1_000, "999000\n");
    let b = time(4_000, "15996000\n");
    assert!(b < 4.0 || b < a * 8.0, "1000 tasks took {a:.3} s, 4000 tasks took {b:.3} s: super-linear");
}
/// Runs `bench/tasks/idle.sq` (`mode`, `n` idle waits, `rounds` round trips of the active pair) natively, with the descriptor limit raised on
/// Unix, and gives its round trips a second.
fn idle_rate(exe: &std::path::Path, mode: &str, n: usize, rounds: usize) -> f64 {
    let (n, rounds) = (n.to_string(), rounds.to_string());
    let o = if cfg!(unix) {
        let mut cmd = std::process::Command::new("sh");
        cmd.args(["-c", "ulimit -n 65536 2>/dev/null || ulimit -n $(ulimit -Hn) 2>/dev/null; exec \"$0\" \"$@\""]).arg(exe).args([mode, n.as_str(), rounds.as_str()]);
        common::output_within(&mut cmd).unwrap()
    } else {
        common::output_within(std::process::Command::new(exe).args([mode, n.as_str(), rounds.as_str()])).unwrap()
    };
    let text = common::text(&o.stdout);
    assert!(o.status.success(), "idle {mode} {n}: {text} {}", common::text(&o.stderr));
    let at = text.find("round trips; ").unwrap_or_else(|| panic!("no rate in: {text}")) + "round trips; ".len();
    text[at..].split(' ').next().unwrap().parse::<f64>().unwrap_or_else(|_| panic!("no rate in: {text}"))
}

/// 9.58: a scheduling turn costs the same with 30,000 sleeping tasks as with 300 (the timers are a heap): the round trips of two tasks beside
/// them take at most four times as long (the timer lists that were rebuilt every turn made it 100 times). Ratios, not seconds.
#[test]
fn idle_timers_cost_nothing_per_scheduling_turn_natively() {
    let exe = common::build_exe("idle_timers", include_str!("../../bench/tasks/idle.sq"), &[]).unwrap_or_else(|e| panic!("{e}"));
    let best = |n: usize| (0..3).map(|_| idle_rate(&exe, "timers", n, 4000)).fold(0.0, f64::max);
    let (few, many) = (best(300), best(30_000));
    assert!(many * 4.0 > few, "300 sleepers: {few:.0} round trips a second, 30000 sleepers: {many:.0}: the cost of a turn grows with the timers");
}

/// 9.58, Linux (epoll), macOS (a kqueue) and Windows (socket notifications, from build 20348 on; an older one polls and is left out): 2,000 idle connections, each with a task waiting with a
/// time limit, slow the round trips of one busy connection by at most a factor of four against 100 (polling every socket made it 40).
#[test]
fn idle_sockets_cost_nothing_per_scheduling_turn() {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn LoadLibraryA(name: *const u8) -> *mut std::ffi::c_void;
            fn GetProcAddress(library: *mut std::ffi::c_void, name: *const u8) -> *mut std::ffi::c_void;
        }
        if unsafe { GetProcAddress(LoadLibraryA(c"ws2_32.dll".as_ptr().cast()), c"ProcessSocketNotifications".as_ptr().cast()) }.is_null() {
            eprintln!("skipped: this Windows has no socket notifications");
            return;
        }
    }
    let exe = common::build_exe("idle_conns", include_str!("../../bench/tasks/idle.sq"), &[]).unwrap_or_else(|e| panic!("{e}"));
    // `again`: the numbers of the sockets were used before (on Windows a socket is known to the completion port by its number and how often that was closed).
    let best = |n: usize| (0..3).map(|_| idle_rate(&exe, "again", n, 3000)).fold(0.0, f64::max);
    let (few, many) = (best(100), best(2000));
    assert!(many * 4.0 > few, "100 idle connections: {few:.0} round trips a second, 2000: {many:.0}: the cost of a turn grows with the sockets");
}

/// The connections of `idle.sq` hold no port of the client's side once they are closed. Windows has 16,384 ports for all connections of the machine and keeps the one of
/// the side that closed first for two minutes: when that was the client, two runs of the test above within that time left no port for any other program (`connect`: `InUse`),
/// and programs whose own server waited for that connection never ended. The table of the system is asked, so the load of the machine does not matter.
#[cfg(windows)]
#[test]
fn closed_idle_sockets_hold_no_client_port() {
    let exe = common::build_exe("idle_ports", include_str!("../../bench/tasks/idle.sq"), &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::output_within(std::process::Command::new(&exe).args(["conns", "300", "10"])).unwrap();
    let text = common::text(&o.stdout);
    assert!(o.status.success(), "{text} {}", common::text(&o.stderr));
    let port = text.lines().find_map(|l| l.trim().strip_prefix("listener on port ")).unwrap_or_else(|| panic!("no port in: {text}"));
    let table = common::output_within(std::process::Command::new("netstat").args(["-an", "-p", "tcp"])).unwrap();
    let end = format!(":{port}");
    let (mut server, mut client) = (0, 0);
    for line in common::text(&table.stdout).lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        if w.len() == 4 && w[3] == "TIME_WAIT" {
            server += usize::from(w[1].ends_with(&end));
            client += usize::from(w[2].ends_with(&end));
        }
    }
    assert!(server + client >= 250, "{server} and {client} closed connections of the listener in the table: nothing was looked at");
    assert!(client < 10, "{client} of 301 closed connections hold a port of the client's side ({server} the listener's)");
}

/// The Linux runtimes of AArch64 and RISC-V wait with epoll as the x86-64 one does: the system calls of 300 idle connections and 200 round trips, as
/// `qemu -strace` lists them. No `ppoll` is given more sockets than the scheduler polls before it goes over to epoll, and the round trips are waits of `epoll_pwait`.
#[cfg(target_os = "linux")]
#[test]
fn linux_arm64_and_riscv64_wait_with_epoll() {
    for (qemu, target) in [("qemu-aarch64-static", "linux-arm64"), ("qemu-riscv64-static", "linux-riscv64")] {
        if !std::process::Command::new(qemu).arg("--version").output().is_ok_and(|o| o.status.success()) {
            eprintln!("skipped: no {qemu} to list the system calls of a {target} program");
            continue;
        }
        let image = common::build_target_with("idle.sq", include_str!("../../bench/tasks/idle.sq"), target, &[]).unwrap().unwrap_or_else(|e| panic!("{e:?}"));
        let dir = common::program("unused.sq", "");
        let exe = dir.join(format!("idle-{target}"));
        std::fs::write(&exe, image).unwrap();
        #[cfg(unix)]
        std::fs::set_permissions(&exe, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let mut cmd = std::process::Command::new(qemu);
        let o = common::output_within(cmd.arg("-strace").arg(&exe).args(["conns", "300", "200"])).unwrap();
        let trace = common::text(&o.stderr);
        assert!(o.status.success(), "{target}: {} {}", common::text(&o.stdout), trace.lines().rev().take(5).collect::<Vec<_>>().join(" | "));
        let most = trace.lines().filter_map(|l| l.split_once(" ppoll(")?.1.split(',').nth(1)?.trim().parse::<usize>().ok()).max();
        assert!(most.is_some_and(|m| m < 100), "{target}: a `ppoll` over {most:?} sockets");
        let waits = trace.lines().filter(|l| l.contains(" epoll_pwait(")).count();
        assert!(waits >= 200, "{target}: {waits} calls of `epoll_pwait`");
    }
}

/// 9.60: a streaming response (the head, a piece, the end of the chunked body: three small writes) on a kept connection does not wait for the
/// peer's delayed acknowledgement (Nagle's algorithm: 44 ms a request on Linux before `TCP_NODELAY` was set; Windows loopback never showed it,
/// so there the test only keeps the numbers in bounds), and a one-write answer is as fast as ever.
#[test]
fn streaming_responses_do_not_stall_on_nagle() {
    let exe = common::build_exe("stall", include_str!("../../bench/tasks/stall.sq"), &[]).unwrap_or_else(|e| panic!("{e}"));
    for mode in ["pieces", "one"] {
        let o = common::output_within(std::process::Command::new(&exe).args(["60", mode])).unwrap();
        let text = common::text(&o.stdout);
        assert!(o.status.success(), "stall {mode}: {text} {}", common::text(&o.stderr));
        let at = text.find("median ").unwrap_or_else(|| panic!("no median in: {text}")) + "median ".len();
        let micros: f64 = text[at..].split(' ').next().unwrap().parse().unwrap();
        assert!(micros < 10_000.0, "stall {mode}: {text}");
    }
}
