//! A test has a time limit (`siq test --timeout S`): one that runs longer fails and is named.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn siq(dir: &Path, args: &[&str]) -> (String, i32) {
    let o = Command::new(common::siq()).current_dir(dir).args(args).env("SIQ_CACHE_DIR", common::cache_dir()).output().unwrap();
    (format!("{}{}", common::text(&o.stdout), common::text(&o.stderr)), o.status.code().unwrap_or(-1))
}

fn project(name: &str, source: &str) -> PathBuf {
    let dir = std::env::var_os("SIQOD_TEST_TMP").map(PathBuf::from).unwrap_or_else(std::env::temp_dir).join(format!("siq-limit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("t.sq"), source).unwrap();
    dir
}

const LOOPS: &str = "fn spin() {\n    var n = 0\n    while true {\n        n = (n + 1) % 7\n    }\n}\n\ntest \"first\" {\n    assert true\n}\n\ntest \"loops\" {\n    spin()\n}\n\ntest \"after\" {\n    assert true\n}\n";

#[test]
fn a_test_past_its_limit_fails_and_the_others_run() {
    let dir = project("loop", LOOPS);
    let modes: [&[&str]; 5] = [&[], &["--jobs", "2"], &["--native"], &["--sim", "--sim-runs", "2"], &["--coverage"]];
    for mode in modes {
        let mut args = vec!["test", "t.sq", "--timeout", "2"];
        args.extend_from_slice(mode);
        let (out, status) = siq(&dir, &args);
        assert_eq!(status, 1, "{mode:?}: {out}");
        assert!(out.contains("\"loops\": the test ran longer than its limit of 2 s"), "{mode:?}: {out}");
        assert!(out.contains("2 passed, 1 failed"), "{mode:?}: {out}");
    }
    let (out, status) = siq(&dir, &["test", "t.sq", "--timeout", "x"]);
    assert_eq!(status, 2, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_property_past_its_limit_is_not_shrunk_or_saved() {
    let dir = project("prop", "prop \"loops above three\"(n: Int) {\n    var k = 0\n    while n > 3 {\n        k = (k + 1) % 7\n    }\n}\n");
    let (out, status) = siq(&dir, &["test", "t.sq", "--timeout", "1"]);
    assert_eq!(status, 1, "{out}");
    assert!(out.contains("limit of 1 s") && !out.contains("shrinks"), "{out}");
    assert!(!dir.join("testdata").exists(), "an input was saved: {out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A wait for the system that never ends is cut short by the limit: the test fails, and the line it waits at is named.
#[test]
fn a_test_that_waits_in_the_system_fails_and_is_named() {
    let dir = project("wait", "use std.net\n\ntest \"accepts nobody\" {\n    let l = net.listen(\"127.0.0.1\", 0).unwrap()\n    let _c = l.accept()\n}\n");
    let (out, status) = siq(&dir, &["test", "t.sq", "--timeout", "1"]);
    assert_eq!(status, 1, "{out}");
    assert!(out.contains("\"accepts nobody\": the test ran longer than its limit of 1 s"), "{out}");
    assert!(out.contains("waiting: task 0 at t.sq:5:15") && out.contains("0 passed, 1 failed"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
