//! 8.5a: `proc.spawn` starts a program that runs while this one goes on. The program under test (`proc_spawn/main.sq`) is built
//! natively and runs the Python helper of `proc_capture`: lines as they come, a buffer smaller than the output, both streams past
//! what a pipe holds, input, the environment, other tasks running during a wait, `try_wait`, `kill`, a kill from another task, the
//! `with` block, a time limit on a tree. Every program it starts ends by itself after at most 120 s, so a failing run leaves none.
//! The fake (`proc.Child.fake`) is run on the interpreter, under `--sim` and natively; `siq run` builds a program that spawns one.

mod common;

use std::process::Command;

fn asset(path: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests").join(path)).unwrap().replace("\r\n", "\n")
}

fn python() -> Option<&'static str> {
    let name = if cfg!(windows) { "python" } else { "python3" };
    Command::new(name).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| name)
}

#[test]
fn a_spawned_program_is_read_waited_for_and_killed() {
    let Some(py) = python() else {
        eprintln!("no Python: skipped");
        return;
    };
    let dir = common::scratch("proc-spawn");
    std::fs::write(dir.join("main.sq"), asset("proc_spawn/main.sq")).unwrap();
    std::fs::write(dir.join("h.py"), asset("proc_capture/h.py")).unwrap();
    let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    let o = common::siq_in(&dir, &["build", "main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let dir_s = dir.to_string_lossy().replace('\\', "/");
    // One thread, then several.
    for threads in ["1", "4"] {
        for f in ["beat_kill", "beat_task", "beat_scope", "beat_tree", "meet_x", "meet_y", "meet_reader", "meet_ticks", "beat_probe", "daemon_go", "daemon_gone"] {
            let _ = std::fs::remove_file(dir.join(f));
        }
        let mut cmd = Command::new(&exe);
        cmd.args([py, dir_s.as_str()]).current_dir(&dir).env("SIQ_SPAWN_INHERITED", "from the test").env("SIQ_THREADS", threads);
        let out = common::run_limited(cmd, 240);
        let bad: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("FAIL ") || l.starts_with("unexpected")).collect();
        assert!(bad.is_empty() && out.status == 0, "threads {threads}, status {}: {bad:?}\n{}\n{}", out.status, out.stdout, out.stderr);
        let cases = out.stdout.lines().filter(|l| l.starts_with("ok ")).count();
        assert!(cases >= 49, "threads {threads}: {cases} cases:\n{}", out.stdout);
    }
}

// The fakes' times are on the clock of the test (the simulation's, else a fixed one), so what has ended when is the same on a loaded machine.
const FAKE: &str = r#"use std.proc
use std.sim
use std.task
use std.time

fn on_a_clock_of_the_test(body: || -> () !proc !time !async !panic) !proc !time !async !panic {
    if sim.active() {
        body()
    } else {
        with time = time.fixed(0) {
            body()
        }
    }
}

fn lines(c: proc.Child) -> List[Str] !proc !async {
    var out: List[Str] = []
    loop {
        match c.read_stdout_line() {
            ok(some(l)) => out.push(l)
            _ => break
        }
    }
    out
}

test "a fake tells its lines and ends" {
    on_a_clock_of_the_test(tells_its_lines)
}

fn tells_its_lines() {
    let c = proc.Child.fake().says("a").warns("w").takes(30).says("b").exits(3)
    assert c.try_wait() == ok(none)
    assert lines(c) == ["a", "b"]
    let o = c.wait().unwrap()
    assert o.status == 3
    assert o.stderr.text() == some("w\n")
    assert c.id() == 0
}

test "one task reads a fake that another kills" {
    on_a_clock_of_the_test(reads_and_kills)
}

fn reads_and_kills() {
    let c = proc.Child.fake().says("ready").hangs()
    task.scope(|s| {
        let r = s.spawn(|| lines(c))
        task.sleep(20)
        c.kill()
        assert r.join() == ["ready"]
    })
    let o = c.wait().unwrap()
    assert o.status == 137 and o.signal == 9
}

test "two fakes finish in the order of their clocks" {
    on_a_clock_of_the_test(in_order)
}

fn in_order() {
    let order: Shared[List[Str]] = Shared.new([])
    task.scope(|s| {
        s.spawn(|| {
            let _o = proc.Child.fake().takes(100).says("slow").wait()
            order.update(|v| v + ["slow"])
        })
        s.spawn(|| {
            let _o = proc.Child.fake().takes(10).says("fast").wait()
            order.update(|v| v + ["fast"])
        })
    })
    assert order.get() == ["fast", "slow"]
}
"#;

#[test]
fn the_fake_runs_everywhere() {
    let dir = common::program("t.sq", FAKE);
    for args in [&["test", "t.sq"][..], &["test", "t.sq", "--sim"], &["test", "t.sq", "--native"]] {
        let o = common::siq_in(&dir, args);
        assert!(o.status == 0 && o.stdout.contains("3 passed, 0 failed"), "{args:?}\n{}{}", o.stdout, o.stderr);
    }
}

#[test]
fn siq_run_builds_a_program_that_spawns() {
    let src = "use std.proc\n\nfn main() !proc !async {\n    match proc.spawn(\"git\", [\"--version\"]) {\n        ok(c) => {\n            let o = c.wait().unwrap()\n            print(\"status {o.status} bytes {o.stdout.len() > 0}\")\n        }\n        err(e) => print(\"err: {e.message()}\")\n    }\n}\n";
    let dir = common::program("t.sq", src);
    let git = Command::new("git").arg("--version").output().is_ok_and(|o| o.status.success());
    let want = if git { "status 0 bytes true\n" } else { "err: cannot start `git`: not found\n" };
    for args in [&["run", "t.sq"][..], &["run", "t.sq", "--opt=all"], &["run", "t.sq", "--no-opt"]] {
        let o = common::siq_in(&dir, args);
        assert!(o.status == 0 && o.stdout == want, "{args:?}\n{}{}", o.stdout, o.stderr);
    }
    // Held on the interpreter (as under a ceiling of `siq mcp`), nothing is started.
    let o = common::siq_in_env(&dir, &["run", "t.sq"], "SIQ_RUN_INTERPRETER", std::ffi::OsStr::new("1"));
    assert!(o.status == 0 && o.stdout.starts_with("err: starting a program needs a native build"), "{}{}", o.stdout, o.stderr);
}

/// A program on Windows is made inside its job. Made suspended, put into the job and then resumed it would stay suspended for ever when the
/// program that starts it ends in between; here that program is killed at many different moments while it starts one child after another, and
/// nothing may be left. The children have a name of their own (a copy of the program), so that only they are counted and, should the test fail, ended.
#[cfg(windows)]
#[test]
fn a_killed_starter_leaves_no_child_behind() {
    use std::time::{Duration, Instant};
    let source = asset("../std/proc.sq");
    for gone in ["AssignProcessToJobObject", "ResumeThread"] {
        assert!(!source.contains(gone), "std.proc calls {gone}: a child is made outside its job again");
    }
    let dir = common::scratch("proc-left");
    let src = "use std.env\nuse std.proc\nuse std.task\n\nfn main() !proc !env !stdio !async {\n    let a = env.args()\n    if a.len() == 1 and a[0] == \"nap\" {\n        task.sleep(20000)\n        return\n    }\n    if a.len() == 1 and a[0] == \"end\" {\n        return\n    }\n    loop {\n        let _o = proc.command(a[0]).args([\"end\"]).env(\"SIQ_DIE_WITH_PARENT\", \"1\").output()\n        let _t = proc.command(a[0]).args([\"nap\"]).env(\"SIQ_DIE_WITH_PARENT\", \"1\").timeout(30).output()\n    }\n}\n";
    std::fs::write(dir.join("main.sq"), src).unwrap();
    let exe = dir.join("main.exe");
    let o = common::siq_in(&dir, &["build", "main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let name = format!("siqleft{}.exe", std::process::id());
    let child = dir.join(&name);
    std::fs::copy(&exe, &child).unwrap();
    let left = || {
        let o = Command::new("tasklist").args(["/NH", "/FI", &format!("IMAGENAME eq {name}")]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).lines().filter(|l| l.starts_with("siqleft")).count()
    };
    let mut seen = 0;
    for turn in 0..40u64 {
        let mut starter = Command::new(&exe).arg(&child).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(60 + turn * 7 % 90));
        if turn == 0 {
            // The program does start children: without one the test would show nothing.
            let until = Instant::now() + Duration::from_secs(20);
            while seen == 0 && Instant::now() < until {
                seen = left();
            }
        }
        assert!(starter.try_wait().unwrap().is_none(), "the starter ended by itself");
        starter.kill().unwrap();
        let _ = starter.wait();
    }
    let until = Instant::now() + Duration::from_secs(10);
    let mut rest = left();
    while rest > 0 && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(200));
        rest = left();
    }
    if rest > 0 {
        let _ = Command::new("taskkill").args(["/F", "/IM", &name]).output();
    }
    assert!(seen > 0, "no child was seen");
    assert_eq!(rest, 0, "{rest} children are left of killed programs");
}
