//! What `siq test` refuses or finds in the blocks themselves.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn siq(dir: &Path, args: &[&str]) -> (String, i32) {
    let o = Command::new(common::siq()).current_dir(dir).args(args).env("SIQ_CACHE_DIR", common::cache_dir()).output().unwrap();
    (format!("{}{}", common::text(&o.stdout), common::text(&o.stderr)), o.status.code().unwrap_or(-1))
}

fn project(name: &str, source: &str) -> PathBuf {
    let dir = std::env::var_os("SIQOD_TEST_TMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(format!("siq-rules-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.sq"), source).unwrap();
    dir
}

#[test]
fn two_tests_of_a_file_cannot_share_a_name() {
    let dir = project("names", "test \"a\" {\n    assert true\n}\n\nprop \"a\"(n: Int) {\n    assert n == n\n}\n\nbench \"a\" {\n}\n");
    for args in [&["check", "t.sq"][..], &["test", "t.sq"][..]] {
        let (out, status) = siq(&dir, args);
        assert_eq!(status, 1, "{args:?}: {out}");
        assert_eq!(out.matches("error[E0201]").count(), 1, "{args:?}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_property_takes_the_constants_of_the_code_and_the_odd_floats() {
    let dir = project("values", "prop \"n\"(n: Int) {\n    assert n != 3600\n}\n\nprop \"s\"(s: Str) {\n    assert s != \"admin\"\n}\n\nprop \"nan\"(x: Float) {\n    assert x == x\n}\n\nprop \"inf\"(x: Float) {\n    assert x - x == 0.0\n}\n\nprop \"minus zero\"(x: Float) {\n    assert \"{x}\" != \"-0.0\"\n}\n");
    let (out, status) = siq(&dir, &["test", "t.sq", "--no-save"]);
    assert_eq!(status, 1, "{out}");
    assert!(out.contains("0 passed, 5 failed"), "{out}");
    for found in ["n = 3600", "s = \"admin\"", "x = NaN", "inf (case", "x = -0.0"] {
        assert!(out.contains(found), "{found}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_property_that_reaches_no_assert_fails() {
    let dir = project("guard", "prop \"never\"(n: Int) {\n    if n > 0 and n < 0 {\n        assert n == 0\n    }\n}\n\nprop \"short circuit\"(x: F32) {\n    assert x == x or x != x\n}\n\nprop \"sometimes\"(n: Int) {\n    if n > 0 {\n        assert n > 0\n    }\n}\n\nprop \"no assert\"(n: Int) {\n    let _ = n\n}\n");
    let (out, status) = siq(&dir, &["test", "t.sq", "--no-save"]);
    assert_eq!(status, 1, "{out}");
    assert!(out.contains("\"never\": none of the 100 inputs reached an `assert`"), "{out}");
    assert!(out.contains("3 passed, 1 failed"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_simulation_of_shared_cells_says_that_one_thread_is_simulated() {
    let dir = project(
        "cells",
        "use std.task\n\ntest \"shared\" {\n    let s = Shared.new(0)\n    s.update(|x| x + 1)\n    assert s.get() == 1\n}\n\ntest \"atomic\" {\n    let a = Atomic.new(0)\n    let _ = a.add(1)\n    assert a.load() == 1\n}\n\ntest \"channel\" {\n    let c: task.Channel[Int] = task.channel()\n    c.send(1)\n    assert c.recv().unwrap_or(0) == 1\n}\n",
    );
    let note = "does not overlap their steps on `Shared` or `Atomic`: `--sim-race` does";
    let (out, status) = siq(&dir, &["test", "t.sq", "--sim"]);
    assert_eq!(status, 0, "{out}");
    assert_eq!(out.matches(note).count(), 1, "{out}");
    // A channel holds cells of the library's own, a plain run has no simulation, and `--sim-race` does overlap the steps.
    for args in [&["test", "t.sq", "--sim", "--filter", "channel"][..], &["test", "t.sq"], &["test", "t.sq", "--sim", "--sim-race"]] {
        let (out, status) = siq(&dir, args);
        assert_eq!(status, 0, "{args:?}: {out}");
        assert!(!out.contains(note), "{args:?}: {out}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
