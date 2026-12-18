//! 9.114: a frozen build (`--locked`, or `CI` set for `build`, `run`, `test` and `check`) never writes `siq.lock` and fails with
//! status 2 on any difference, naming the dependency and the command that accepts it.

mod common;

use common::lockpkg::*;
use std::path::Path;
use std::process::Command;

/// 9.114: each kind of difference, on the interpreter (`run`) and in a native build (`build`), and `test`.
#[test]
fn a_frozen_build_fails_on_every_kind_of_difference_and_writes_nothing() {
    let exe = if cfg!(windows) { "out.exe" } else { "out" };
    // (label, a change to the package after the lock, the words the message holds)
    type Change = fn(&Path, &Path);
    let cases: &[(&str, Change, &str)] = &[
        ("hash", |dir, _| greet_lib(dir, &format!("{HI}\npub fn more() -> Int {{\n    1\n}}\n")), "dependency `greet` changed"),
        ("grant", |_, app| std::fs::write(app.join("siq.toml"), app_manifest("\"stdio\", \"fs\"")).unwrap(), "`fs`"),
        (
            "added",
            |dir, app| {
                package(dir, "extra", "", "pub fn one() -> Int {\n    1\n}\n");
                let m = std::fs::read_to_string(app.join("siq.toml")).unwrap();
                std::fs::write(app.join("siq.toml"), format!("{m}extra = {{ path = \"../extra\" }}\n")).unwrap();
            },
            "dependency `extra` is a new dependency",
        ),
        (
            "removed",
            |dir, app| {
                package(dir, "extra", "", "pub fn one() -> Int {\n    1\n}\n");
                let m = std::fs::read_to_string(app.join("siq.toml")).unwrap();
                std::fs::write(app.join("siq.toml"), format!("{m}extra = {{ path = \"../extra\" }}\n")).unwrap();
                assert_eq!(siq(app, &["lock"]).status, 0);
                std::fs::write(app.join("siq.toml"), app_manifest("\"stdio\"")).unwrap();
            },
            "dependency `extra` is no longer a dependency",
        ),
    ];
    for (label, change, words) in cases {
        let (dir, app) = setup(&format!("frozen-{label}"), "\"stdio\"", HI);
        assert_eq!(siq(&app, &["lock"]).status, 0);
        change(&dir, &app);
        let before = lock(&app);
        for args in [vec!["run", "--locked"], vec!["build", "--locked", "-o", exe], vec!["test", "--locked"], vec!["check", "--locked"]] {
            let o = siq(&app, &args);
            assert_eq!(o.status, 2, "{label} {args:?}: {}{}", o.out, o.err);
            assert!(o.err.contains(words) || (*label == "grant" && o.err.contains("`fs`") && o.err.contains("`greet`")), "{label} {args:?}: {}", o.err);
            assert!(o.err.contains("siq lock"), "{label}: the message names the command that accepts the change: {}", o.err);
            assert_eq!(lock(&app), before, "{label} {args:?}: a frozen build writes nothing");
            assert!(!app.join(exe).exists(), "{label}: nothing was built");
        }
        // The same package builds when it is not frozen (the grant needs the explicit word).
        let accept = if *label == "grant" { vec!["lock", "--accept-caps"] } else { vec!["lock"] };
        assert_eq!(siq(&app, &accept).status, 0, "{label}");
        for args in [vec!["run", "--locked"], vec!["build", "--locked", "-o", exe]] {
            let o = siq(&app, &args);
            assert_eq!(o.status, 0, "{label} {args:?}: {}{}", o.out, o.err);
        }
        done(&dir);
    }
}

#[test]
fn frozen_without_a_lock_is_an_error_with_the_fix_and_ci_is_the_default() {
    let (dir, app) = setup("nolock", "\"stdio\"", HI);
    for (args, ci) in [(&["run", "--locked"][..], false), (&["run"], true), (&["build"], true), (&["test"], true), (&["check"], true)] {
        let o = run(&app, args, ci);
        assert_eq!(o.status, 2, "{args:?} ci={ci}: {}{}", o.out, o.err);
        assert!(o.err.contains("no siq.lock") && o.err.contains("siq lock"), "{}", o.err);
        assert!(!app.join("siq.lock").exists(), "a frozen build does not write the lock");
        assert!(!o.out.contains("hi"));
    }
    // `--unlocked` opts out of the default of `CI`; the lock is then written as always.
    let o = run(&app, &["run", "--unlocked"], true);
    assert!(o.status == 0 && o.out == "hi\n", "{}{}", o.out, o.err);
    assert!(app.join("siq.lock").exists());
    // With the lock in place `CI` builds, and arguments after `--` are the program's, not flags of the lock.
    let o = run(&app, &["run"], true);
    assert!(o.status == 0 && o.out == "hi\n", "{}{}", o.out, o.err);
    let o = run(&app, &["run", "--", "--unlocked"], true);
    assert!(o.status == 0, "{}{}", o.out, o.err);
    // `CI` set to nothing or to `false` is not set; `siq lock` is not frozen by it.
    for v in ["", "false", "0"] {
        let mut c = Command::new(common::siq());
        let _ = std::fs::remove_file(app.join("siq.lock"));
        let o = c.current_dir(&app).args(["check"]).env("CI", v).output().unwrap();
        assert!(o.status.success(), "CI={v:?}: {}", String::from_utf8_lossy(&o.stderr));
    }
    let _ = std::fs::remove_file(app.join("siq.lock"));
    assert_eq!(run(&app, &["lock"], true).status, 0);
    assert!(app.join("siq.lock").exists());
    done(&dir);
}

/// 9.707 (F-010 of the fourth review): a lock that exists is read and compared also when the package has no dependency. It used to be skipped (`resolved.is_empty()`), so
/// a malformed or a stale lock was accepted under `--locked`. A package without dependencies has no lock or an empty one.
#[test]
fn a_lock_is_verified_when_the_package_has_no_dependencies() {
    const STALE: &str = "format 2\ndep d 1.0.0 0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef\ncaps d stdio\nuses d stdio\n";
    let dir = scratch("nodeps");
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(app.join("src/main.sq"), "pub fn main() !stdio {\n    print(\"hi\")\n}\n").unwrap();
    // no lock: nothing to verify, and none is written (frozen or not)
    for args in [vec!["check", "--locked"], vec!["run", "--locked"], vec!["check"]] {
        let o = siq(&app, &args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.out, o.err);
        assert!(!app.join("siq.lock").exists(), "{args:?}: a package without dependencies gets no lock");
    }
    // a malformed lock is an error for every command that loads the package, frozen or not
    for text in ["nonsense lock", "format 9\n", "dep d 1.0.0\n", "format 2\ncaps ghost stdio\n"] {
        std::fs::write(app.join("siq.lock"), text).unwrap();
        for args in [vec!["check"], vec!["check", "--locked"], vec!["run"], vec!["test"]] {
            let o = siq(&app, &args);
            assert_eq!(o.status, 2, "{text:?} {args:?}: {}{}", o.out, o.err);
            assert!(o.err.contains("siq.lock"), "{text:?} {args:?}: the message names the file: {}", o.err);
        }
        assert_eq!(std::fs::read_to_string(app.join("siq.lock")).unwrap(), text, "a lock that cannot be read is left as it is");
    }
    // a stale lock (a dependency that is no longer declared): an error when frozen, and the file is not touched
    std::fs::write(app.join("siq.lock"), STALE).unwrap();
    for args in [vec!["check", "--locked"], vec!["run", "--locked"], vec!["test", "--locked"], vec!["build", "--locked", "-o", "out.exe"]] {
        let o = siq(&app, &args);
        assert_eq!(o.status, 2, "{args:?}: {}{}", o.out, o.err);
        assert!(o.err.contains("dependency `d` is no longer a dependency") && o.err.contains("siq lock"), "{args:?}: {}", o.err);
        assert_eq!(std::fs::read_to_string(app.join("siq.lock")).unwrap(), STALE, "{args:?}: a frozen build writes nothing");
    }
    // not frozen, the lock is brought up to date quietly as for any removed dependency (a dependency that is gone widens nothing), then frozen builds pass
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(lock(&app), "format 2\n");
    for args in [vec!["check", "--locked"], vec!["run", "--locked"]] {
        let o = siq(&app, &args);
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.out, o.err);
    }
    // an empty lock with a comment in it is the same lock (the comparison is of what is read, as with dependencies), and `siq lock` writes it plainly
    std::fs::write(app.join("siq.lock"), "# edited\nformat 2\n").unwrap();
    let o = siq(&app, &["check", "--locked"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert_eq!(siq(&app, &["lock"]).status, 0);
    assert_eq!(lock(&app), "format 2\n");
    done(&dir);
}
