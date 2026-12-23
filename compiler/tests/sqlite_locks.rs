//! The file locks of the SQLite writer (item 9.242): the writer takes the reader's lock to read, the reserved lock to write, and the pending and exclusive locks to commit,
//! as stock SQLite does (`src/rwlocks.sq` on a memory file system, `src/rwpeer.sq` driven by `tools/rwpeer.py` against Python's `sqlite3`). The package is `tests/sqlite`.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/sqlite"), &dir);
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

fn want() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/sqlite/expected_locks.txt")).unwrap().replace("\r\n", "\n")
}

/// Two writers and a stock reader or writer on a memory file system: the same answers on the interpreter and natively.
#[test]
fn the_writer_takes_and_respects_the_locks_on_a_memory_disk() {
    let pkg = package("sqll-mem");
    let o = common::siq_in(&pkg, &["run", "src/rwlocks.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout.replace("\r\n", "\n"), want(), "the interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = pkg.join(format!("rwl{EXE}"));
        let b = common::siq_in(&pkg, &["build", "src/rwlocks.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(b.status, 0, "{}", b.stderr);
        let mut cmd = Command::new(&exe);
        cmd.current_dir(&pkg);
        let o = common::output_within(&mut cmd).unwrap();
        assert_eq!(common::text(&o.stdout).replace("\r\n", "\n"), want(), "native");
    }
}

fn python() -> Option<String> {
    for name in ["python", "python3"] {
        if let Ok(o) = Command::new(name).args(["-I", "-c", "import sqlite3"]).output() {
            if o.status.success() {
                return Some(name.to_string());
            }
        }
    }
    None
}

/// Python's `sqlite3` as the second process: its read transaction makes our commit busy, its write transaction our begin, our reserved lock its `BEGIN IMMEDIATE`, its
/// exclusive transaction our reads; a second writer of ours in another process; Python's integrity check of the file at the end.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_writer_and_stock_sqlite_share_one_file() {
    let Some(py) = python() else {
        eprintln!("skipped: no Python with sqlite3 on this machine");
        return;
    };
    let pkg = package("sqll-peer");
    let exe = pkg.join(format!("rwp{EXE}"));
    let b = common::siq_in(&pkg, &["build", "src/rwpeer.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(b.status, 0, "{}", b.stderr);
    let work = pkg.join("work");
    std::fs::create_dir_all(&work).unwrap();
    let mut cmd = Command::new(py);
    cmd.arg(pkg.join("tools/rwpeer.py")).arg(&exe).arg(&work);
    let o = common::output_within(&mut cmd).unwrap();
    let out = common::text(&o.stdout);
    assert!(o.status.success() && !out.contains("FAIL"), "status {:?}\n{out}{}", o.status.code(), common::text(&o.stderr));
    assert!(out.matches("ok ").count() >= 30, "too few scenarios ran:\n{out}");
}
