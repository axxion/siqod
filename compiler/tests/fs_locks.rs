//! Byte-range locks of `std.fs` (item 9.242), with the package `tests/fs_locks` (`src/main.sq`, a program that takes one command a line on standard input) as
//! the process under test and Python's `sqlite3` module (installed on the machine of the test; the tests say so and pass without it) as the second process
//! that must see our locks and whose locks we must see: `tools/lockpeer.py` has the scenarios.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/fs_locks"), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

const EXE: &str = if cfg!(windows) { ".exe" } else { "" };

fn build(pkg: &Path) -> PathBuf {
    let exe = pkg.join(format!("fsl{EXE}"));
    let o = common::siq_in(pkg, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    exe
}

fn python() -> Option<String> {
    for name in ["python", "python3"] {
        if let Ok(o) = Command::new(name).args(["-c", "import sqlite3"]).output() {
            if o.status.success() {
                return Some(name.to_string());
            }
        }
    }
    None
}

fn peer(tag: &str, extra: &[&str]) {
    let Some(py) = python() else {
        eprintln!("skipped: no Python with sqlite3 on this machine");
        return;
    };
    let pkg = package(tag);
    let exe = build(&pkg);
    let work = pkg.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut cmd = Command::new(py);
    cmd.arg(pkg.join("tools/lockpeer.py")).arg(&exe).arg(&work).args(extra);
    let o = common::output_within(&mut cmd).unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success() && !out.contains("FAIL"), "status {:?}\n{out}{}", o.status.code(), common::text(&o.stderr));
    assert!(out.matches("ok ").count() >= 40, "too few scenarios ran:\n{out}");
}

/// A Python read transaction, a Python write transaction, our reserved lock, the POSIX trap (a second handle opened and closed in our process), two handles
/// of ours: every answer is what stock SQLite and we agree on.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn our_locks_and_pythons_see_each_other() {
    peer("fsl-peer", &[]);
}

/// The same with the classic process locks (the fallback of a kernel that has no open file description locks), where the table of the library makes the trap
/// (a second handle opened and closed) and two handles of one program behave as with the other locks.
#[cfg(any(all(target_arch = "x86_64", target_os = "linux"), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_classic_process_locks_do_the_same() {
    peer("fsl-classic", &["classic"]);
}

/// A memory file system models the ranges: two handles of one program conflict as two processes do, a lock goes with its handle, a power cut loses all.
#[test]
fn a_memory_file_system_models_the_ranges() {
    let pkg = package("fsl-mem");
    let o = common::siq_in(&pkg, &["run", "src/main.sq", "--", "memory"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout.replace("\r\n", "\n"), std::fs::read_to_string(pkg.join("expected_memory.txt")).unwrap().replace("\r\n", "\n"));
}

/// The table of the classic locks needs no second process: two handles of one program conflict, a descriptor of the file opened and closed does not end their locks, and
/// the locks go when the last handle lets go (a handle with the open file description locks, which conflict with the classic ones of the same process, is the witness).
#[cfg(any(all(target_arch = "x86_64", target_os = "linux"), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_table_of_the_classic_locks_makes_handles_conflict_and_survives_a_close() {
    let pkg = package("fsl-table");
    let exe = build(&pkg);
    let work = pkg.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut cmd = Command::new(&exe);
    cmd.current_dir(&work).arg("table").arg(work.join("db.dat"));
    let o = common::output_within(&mut cmd).unwrap();
    assert_eq!((o.status.code(), common::text(&o.stderr).as_str()), (Some(0), ""));
    assert_eq!(common::text(&o.stdout), std::fs::read_to_string(pkg.join("expected_table.txt")).unwrap().replace("\r\n", "\n"));
}
