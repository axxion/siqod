//! `proc.exit` in a test, a property or a fuzz block is a failure of that block, in every way of running them; and the call
//! is typed as not returning, so that it may end a branch of a value.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn siq(dir: &Path, args: &[&str]) -> (String, i32) {
    let o = Command::new(common::siq()).current_dir(dir).args(args).env("SIQ_CACHE_DIR", common::cache_dir()).output().unwrap();
    (format!("{}{}", common::text(&o.stdout), common::text(&o.stderr)), o.status.code().unwrap_or(-1))
}

fn project(name: &str, source: &str) -> PathBuf {
    let dir = std::env::var_os("SIQOD_TEST_TMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(format!("siq-exit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.sq"), source).unwrap();
    dir
}

const TESTS: &str = r#"use std.proc
use std.task

fn stop() {
    proc.exit(0)
}

test "a plain call" {
    proc.exit(0)
}

test "in a task" {
    task.scope(|s| {
        s.spawn(|| stop())
    })
}

test "contained by a supervisor" {
    task.supervise(|s| {
        let h = s.spawn(|| stop())
        let _ = h.try_join()
    })
}

test "on a thread" {
    let t = task.spawn_thread(|| stop())
    let _ = t.join()
}

prop "a property"(n: Int) {
    if n > 3 {
        proc.exit(2)
    }
}

test "the next test still runs" {
    assert false
}
"#;

#[test]
fn proc_exit_inside_a_test_fails_that_test() {
    let dir = project("modes", TESTS);
    let modes: [&[&str]; 6] = [&[], &["--jobs", "2"], &["--native"], &["--sim"], &["--coverage"], &["--json"]];
    for mode in modes {
        let mut args = vec!["test", "t.sq"];
        args.extend_from_slice(mode);
        let (out, status) = siq(&dir, &args);
        assert_eq!(status, 1, "{mode:?}: {out}");
        assert!(out.contains("a test cannot end the program"), "{mode:?}: {out}");
        assert!(out.contains("the next test still runs"), "{mode:?}: {out}");
        let count = if mode == ["--json"] { "\"failed\":6" } else { "0 passed, 6 failed" };
        assert!(out.contains(count), "{mode:?}: {out}");
    }
    // A built test program ends for good; the run of it is a failure all the same.
    let (out, status) = siq(&dir, &["test", "t.sq", "--sim", "--native"]);
    if cfg!(target_arch = "x86_64") {
        assert_eq!(status, 1, "{out}");
        assert!(out.contains("0 passed, 6 failed"), "{out}");
    } else {
        // `task.supervise` in a native program is `--contain-traps`, which is x86-64 only.
        assert!(status == 2 && out.contains("E0526"), "{out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn proc_exit_in_a_fuzz_block_is_a_crash() {
    let dir = project("fuzz", "use std.proc\n\nfuzz \"long input\"(data: Bytes) {\n    if data.len() > 2 {\n        proc.exit(0)\n    }\n}\n");
    for mode in [&["fuzz", "t.sq", "--runs", "2000", "--no-save"][..], &["fuzz", "t.sq", "--runs", "2000", "--no-save", "--native"][..]] {
        let (out, status) = siq(&dir, mode);
        assert_eq!(status, 1, "{mode:?}: {out}");
        assert!(out.contains("CRASH") && out.contains("a test cannot end the program"), "{mode:?}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_branch_that_ends_with_proc_exit_needs_no_value() {
    let source = r#"use std.proc

fn pick(x: Opt[Int]) -> Int {
    match x {
        some(v) => v
        none => proc.exit(3)
    }
}

fn sign(n: Int) -> Str {
    if n > 0 {
        "positive"
    } else {
        proc.exit(4)
    }
}

fn last(n: Int) -> Int {
    print("{n}")
    proc.exit(5)
}

fn main() {
    let v = match some(1) {
        some(v) => v
        none => proc.exit(6)
    }
    print("{pick(some(v + 1))} {sign(1)}")
    let _ = last(pick(none))
}
"#;
    let dir = project("never", source);
    for args in [&["run", "t.sq"][..], &["run", "t.sq", "--native"][..]] {
        let (out, status) = siq(&dir, args);
        assert_eq!(status, 3, "{args:?}: {out}");
        assert!(out.contains("2 positive"), "{args:?}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
