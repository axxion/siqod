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
