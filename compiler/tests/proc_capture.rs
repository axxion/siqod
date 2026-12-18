//! 8.5: `proc.command(..).output()` reads what a program writes. The program under test (`proc_capture/main.sq`) is built natively and
//! runs a helper written in Python (`proc_capture/h.py`): exit statuses (0, 3, a signal), standard output and standard error apart
//! and merged, 10 MB on each at once, input given while the output is read, the environment and the working directory, a time limit that
//! kills a program and the grandchild it started, a missing program, bytes that are not UTF-8, the size limit. `tool.sq` runs real
//! tools (`git`, `hostname` or `ls`, and Verilator when the machine has it).

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn asset(name: &str) -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/proc_capture").join(name)).unwrap().replace("\r\n", "\n")
}

/// The Python of this machine (`python` on Windows, `python3` elsewhere): `None` when there is none.
fn python() -> Option<&'static str> {
    let name = if cfg!(windows) { "python" } else { "python3" };
    Command::new(name).arg("--version").output().ok().filter(|o| o.status.success()).map(|_| name)
}

fn on_path(tool: &str) -> bool {
    Command::new(tool).arg("--version").output().is_ok_and(|o| o.status.success())
}

fn build(dir: &Path, file: &str) -> PathBuf {
    let exe = dir.join(if cfg!(windows) { format!("{file}.exe") } else { file.to_string() });
    let o = common::siq_in(dir, &["build", &format!("{file}.sq"), "-o", exe.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    exe
}

#[test]
fn a_program_reads_what_another_writes() {
    let Some(py) = python() else {
        eprintln!("no Python: skipped");
        return;
    };
    let dir = common::scratch("proc-capture");
    std::fs::write(dir.join("main.sq"), asset("main.sq")).unwrap();
    std::fs::write(dir.join("h.py"), asset("h.py")).unwrap();
    std::fs::create_dir_all(dir.join("sub")).unwrap();
    std::fs::write(dir.join("sub/marker.txt"), "x").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::write(dir.join("sub/hello.sh"), "#!/bin/sh\necho hello\n").unwrap();
        std::fs::set_permissions(dir.join("sub/hello.sh"), std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    let exe = build(&dir, "main");
    let dir_s = dir.to_string_lossy().replace('\\', "/");
    let mut cmd = Command::new(&exe);
    cmd.args([py, dir_s.as_str()]).current_dir(&dir);
    let out = common::run_limited(cmd, 240);
    let lines: Vec<&str> = out.stdout.lines().filter(|l| l.starts_with("ok ") || l.starts_with("FAIL ") || l.starts_with("unexpected")).collect();
    let failed: Vec<&&str> = lines.iter().filter(|l| !l.starts_with("ok ")).collect();
    assert!(failed.is_empty() && out.status == 0, "{failed:?}\n{}\n{}", out.stdout, out.stderr);
    // Every case ran (the signal case is only on Unix).
    assert!(lines.len() >= if cfg!(windows) { 32 } else { 34 }, "{} cases:\n{}", lines.len(), out.stdout);
    // Nothing is left of the tree the time limit killed: the grandchild beat a file, and stopped.
    let beat = dir.join("beat.txt");
    let n1 = std::fs::metadata(&beat).unwrap().len();
    std::thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(n1, std::fs::metadata(&beat).unwrap().len());
}

#[test]
fn real_tools_are_read() {
    let dir = common::scratch("proc-tools");
    std::fs::write(dir.join("tool.sq"), asset("tool.sq")).unwrap();
    std::fs::write(dir.join("verilator.sq"), asset("verilator.sq")).unwrap();
    let exe = build(&dir, "tool");
    let run = |args: &[&str]| {
        let mut cmd = Command::new(&exe);
        cmd.args(args);
        common::run_limited(cmd, 60)
    };
    if on_path("git") {
        let o = run(&["git", "--version"]);
        assert!(o.status == 0 && o.stdout.starts_with("status 0\ngit version "), "{}{}", o.stdout, o.stderr);
    }
    let (tool, args): (&str, &[&str]) = if cfg!(windows) { ("hostname", &[]) } else { ("ls", &["/"]) };
    let mut all = vec![tool];
    all.extend_from_slice(args);
    let o = run(&all);
    assert!(o.status == 0 && o.stdout.starts_with("status 0\n") && o.stdout.contains("stderr lines 0"), "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.trim().lines().count() >= 3, "{}", o.stdout);
    let o = run(&["siq-no-such-tool"]);
    assert!(o.status == 1 && o.stdout.starts_with("error cannot start `siq-no-such-tool`: not found"), "{}{}", o.stdout, o.stderr);
    // A tool that fails: its status and its message on standard error.
    let o = run(&["git", "no-such-subcommand-x"]);
    if on_path("git") {
        assert!(o.status == 0 && o.stdout.starts_with("status 1") && o.stdout.contains("stderr lines "), "{}{}", o.stdout, o.stderr);
    }
    // Verilator, when the machine has it: the version is the second word of the answer.
    if on_path("verilator") {
        let v = build(&dir, "verilator");
        let cmd = Command::new(&v);
        let o = common::run_limited(cmd, 60);
        assert!(o.status == 0 && o.stdout.starts_with("verilator "), "{}{}", o.stdout, o.stderr);
    }
}

/// The interpreter does not start programs: it answers `Unsupported`, as `run` answers `err` (`siq run` builds such a program, so the test keeps it on the interpreter with
/// `SIQ_RUN_INTERPRETER`).
#[test]
fn the_interpreter_answers_unsupported() {
    let src = "use std.proc\n\nfn main() !proc {\n    match proc.output(\"git\", [\"--version\"]) {\n        ok(_) => print(\"ran\")\n        err(proc.Err.Unsupported(why)) => print(\"unsupported: {why}\")\n        err(e) => print(\"other: {e.message()}\")\n    }\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in_env(&dir, &["run", "t.sq"], "SIQ_RUN_INTERPRETER", std::ffi::OsStr::new("1"));
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.starts_with("unsupported: starting a program needs a native build"), "{}", o.stdout);
    // Without it `siq run` builds the program and the call is made for real.
    let o = common::siq_in(&dir, &["run", "t.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(!o.stdout.starts_with("unsupported"), "{}", o.stdout);
}
