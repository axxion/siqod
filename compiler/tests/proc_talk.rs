//! Talking to a program started by `proc.spawn`: its standard input (`open_stdin`, `write`, `write_line`, `close_stdin`) and the
//! lines of its standard error (`read_stderr_line`). `proc_talk/main.sq` is built natively and runs `proc_talk/h.py`: requests and
//! replies, both pipes full, a program that ends, closes its input or never reads, two writing tasks. Every program it starts ends by
//! itself after at most 60 s. The fake is run on the interpreter, under `--sim` and natively.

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
fn a_spawned_program_is_written_to_and_its_errors_read() {
    let Some(py) = python() else {
        eprintln!("no Python: skipped");
        return;
    };
    let dir = common::scratch("proc-talk");
    std::fs::write(dir.join("main.sq"), asset("proc_talk/main.sq")).unwrap();
    std::fs::write(dir.join("h.py"), asset("proc_talk/h.py")).unwrap();
    let exe = dir.join(if cfg!(windows) { "main.exe" } else { "main" });
    let o = common::siq_in(&dir, &["build", "main.sq", "-o", exe.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let dir_s = dir.to_string_lossy().replace('\\', "/");
    // One thread, then several.
    for threads in ["1", "4"] {
        let mut cmd = Command::new(&exe);
        cmd.args([py, dir_s.as_str()]).current_dir(&dir).env("SIQ_THREADS", threads);
        let out = common::run_limited(cmd, 240);
        let bad: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("FAIL ") || l.starts_with("unexpected")).collect();
        assert!(bad.is_empty() && out.status == 0, "threads {threads}, status {}: {bad:?}\n{}\n{}", out.status, out.stdout, out.stderr);
        let cases = out.stdout.lines().filter(|l| l.starts_with("ok ")).count();
        assert!(cases >= 43, "threads {threads}: {cases} cases:\n{}", out.stdout);
    }
}

const FAKE: &str = r#"use std.proc
use std.task

test "a fake server answers what it is sent" {
    let c = proc.Child.fake().warns("up").reads("ping").says("pong").warns("saw ping").reads("quit").exits(0)
    assert c.read_stderr_line() == ok(some("up"))
    assert c.write_line("ping") == ok(())
    assert c.read_stdout_line() == ok(some("pong"))
    assert c.read_stderr_line() == ok(some("saw ping"))
    assert c.write("qu".to_bytes()) == ok(())
    assert c.write_line("it") == ok(())
    let o = c.wait().unwrap()
    assert o.status == 0 and o.stderr.len() == 0
    assert c.read_stderr_line() == ok(none)
    assert c.write_line("late").is_err()
}

test "a fake that gets another line says so and fails" {
    let c = proc.Child.fake().reads("yes").says("never")
    assert c.write_line("no") == ok(())
    let o = c.wait().unwrap()
    assert o.status == 1 and o.stdout.len() == 0
    assert o.stderr.text().unwrap_or("").contains("expected `yes`")
}

test "closing the input of a fake is its end of input" {
    let c = proc.Child.fake().reads("x").says("never")
    c.close_stdin()
    assert c.write_line("x").is_err()
    assert c.read_stdout_line() == ok(none)
    assert c.wait().unwrap().status == 1
}

test "a fake that ended takes no input" {
    let c = proc.Child.fake().exits(2)
    assert c.write_line("x").is_err()
    assert c.wait().unwrap().status == 2
}

test "a reading task and a writing one" {
    let c = proc.Child.fake().reads("a").takes(30).says("b")
    task.scope(|s| {
        let r = s.spawn(|| c.read_stdout_line())
        task.sleep(20)
        assert c.write_line("a") == ok(())
        assert r.join() == ok(some("b"))
    })
}
"#;

#[test]
fn the_fake_talks_everywhere() {
    let dir = common::program("t.sq", FAKE);
    for args in [&["test", "t.sq"][..], &["test", "t.sq", "--sim"], &["test", "t.sq", "--native"]] {
        let o = common::siq_in(&dir, args);
        assert!(o.status == 0 && o.stdout.contains("5 passed, 0 failed"), "{args:?}\n{}{}", o.stdout, o.stderr);
    }
}
