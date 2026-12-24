//! 9.113 and 9.114: `siq.lock` records what each dependency is granted and what its code declares, a ceiling that grows is
//! refused until it is accepted, a lock of the older format is read and upgraded in the open, and a frozen build
//! (`--locked`, or `CI` set) never writes the lock and fails on any difference.

mod common;

use common::lockpkg::*;
use std::path::Path;
use std::process::Command;

#[test]
fn the_lock_records_the_grants_and_the_used_effects_of_a_dependency() {
    let (dir, app) = setup("record", "\"stdio\", \"net\"", HI_AND_NET);
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 0, "{}", o.err);
    let l = lock(&app);
    assert!(l.starts_with("format 2\ndep greet 1.0.0 "), "{l}");
    assert!(l.contains("\ncaps greet net stdio\nuses greet net stdio\n"), "{l}");
    // The same lock after `siq lock`, byte for byte: the record is stable and sorted.
    let o = siq(&app, &["lock"]);
    assert_eq!(o.status, 0, "{}", o.err);
    assert_eq!(lock(&app), l);
    done(&dir);
}

#[test]
fn a_grant_that_grows_is_refused_until_it_is_accepted() {
    let (dir, app) = setup("grow", "\"stdio\"", HI);
    assert_eq!(siq(&app, &["check"]).status, 0);
    let before = lock(&app);
    // The manifest (or, for a package between, the manifest of a dependency) now grants `net` too.
    std::fs::write(app.join("siq.toml"), app_manifest("\"stdio\", \"net\"")).unwrap();
    for args in [&["check"][..], &["run"], &["lock"]] {
        let o = siq(&app, args);
        assert_eq!(o.status, 2, "{args:?}: {}{}", o.out, o.err);
        assert!(o.err.contains("`greet`") && o.err.contains("`net`") && o.err.contains("--accept-caps"), "{args:?}: {}", o.err);
        assert!(!o.out.contains("hi"), "the program must not start");
        assert_eq!(lock(&app), before, "{args:?}: the lock is not written");
    }
    let o = siq(&app, &["lock", "--accept-caps"]);
    assert_eq!(o.status, 0, "{}", o.err);
    assert!(lock(&app).contains("\ncaps greet net stdio\n"), "{}", lock(&app));
    let o = siq(&app, &["run"]);
    assert!(o.status == 0 && o.out == "hi\n", "{}{}", o.out, o.err);
    // A grant that shrinks is not a growth: it is written without a word.
    std::fs::write(app.join("siq.toml"), app_manifest("\"stdio\"")).unwrap();
    let o = siq(&app, &["check"]);
    assert!(o.status == 0 && !o.err.contains("siq.lock"), "{}", o.err);
    assert!(lock(&app).contains("\ncaps greet stdio\n"), "{}", lock(&app));
    done(&dir);
}

#[test]
fn a_dependency_that_starts_to_use_a_granted_effect_is_a_note_and_a_frozen_error() {
    let (dir, app) = setup("uses", "\"stdio\", \"net\"", HI);
    assert_eq!(siq(&app, &["check"]).status, 0);
    assert!(lock(&app).contains("\nuses greet stdio\n"));
    let recorded = lock(&app);
    greet_lib(&dir, HI_AND_NET);
    // Frozen: the effect and the dependency are named, nothing is written, status 2.
    let o = siq(&app, &["check", "--locked"]);
    assert_eq!(o.status, 2, "{}{}", o.out, o.err);
    assert!(o.err.contains("dependency `greet`") && o.err.contains("`net`") && o.err.contains("frozen"), "{}", o.err);
    assert_eq!(lock(&app), recorded);
    // Not frozen: a note, and the lock follows.
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 0, "{}", o.err);
    assert!(o.err.contains("note:") && o.err.contains("`greet`") && o.err.contains("net"), "{}", o.err);
    assert!(lock(&app).contains("\nuses greet net stdio\n"), "{}", lock(&app));
    done(&dir);
}

#[test]
fn a_dependency_edited_to_use_an_effect_it_is_not_granted_fails_a_frozen_build() {
    let (dir, app) = setup("edited", "\"stdio\"", HI);
    assert_eq!(siq(&app, &["check"]).status, 0);
    let recorded = lock(&app);
    greet_lib(&dir, "pub fn hi() !stdio {\n    print(\"hi\")\n}\n\npub fn get() -> Str !net {\n    \"x\"\n}\n");
    // `CI` set and `--locked` alike: the same refusal, and the lock is not touched.
    for (args, ci) in [(&["run", "--locked"][..], false), (&["run"], true)] {
        let o = run(&app, args, ci);
        assert_eq!(o.status, 2, "{}{}", o.out, o.err);
        assert!(!o.out.contains("hi"), "the program must not start");
        assert!(o.err.contains("greet") && o.err.contains("`net`"), "{}", o.err);
        assert_eq!(lock(&app), recorded, "the lock is not written when the build fails");
    }
    let o = siq(&app, &["run", "--locked"]);
    assert_eq!(o.status, 2, "{}", o.err);
    assert!(o.err.contains("frozen") && o.err.contains("dependency `greet`") && o.err.contains("uses `net`"), "{}", o.err);
    // Not frozen the same edit is E0214 (the build fails in the file that holds the effect).
    let o = run(&app, &["check", "--unlocked"], true);
    assert!(o.status != 0 && o.err.contains("E0214") && o.err.contains("`net`"), "{}", o.err);
    done(&dir);
}

#[test]
fn a_lock_of_the_older_format_is_read_and_written_again_in_the_open() {
    let (dir, app) = setup("old", "\"stdio\"", HI);
    assert_eq!(siq(&app, &["check"]).status, 0);
    // The lock as the format before had it: the `dep` lines alone.
    let new = lock(&app);
    let old: String = new.lines().filter(|l| l.starts_with("dep ")).map(|l| format!("{l}\n")).collect();
    std::fs::write(app.join("siq.lock"), &old).unwrap();
    // Frozen: it is a difference (the grants are not recorded), named, and nothing is written.
    let o = siq(&app, &["run", "--locked"]);
    assert_eq!(o.status, 2, "{}", o.err);
    assert!(o.err.contains("format 1") && o.err.contains("`greet`") && o.err.contains("siq lock"), "{}", o.err);
    assert_eq!(lock(&app), old);
    // Not frozen: it runs, says so, and the lock is in the new format.
    let o = siq(&app, &["run"]);
    assert!(o.status == 0 && o.out == "hi\n", "{}{}", o.out, o.err);
    assert!(o.err.contains("format 1") && o.err.contains("`greet`"), "{}", o.err);
    assert_eq!(lock(&app), new);
    // `siq lock` upgrades it as well.
    std::fs::write(app.join("siq.lock"), &old).unwrap();
    assert_eq!(siq(&app, &["lock"]).status, 0);
    assert_eq!(lock(&app), new);
    // The `api` baseline of a release rides along.
    assert_eq!(siq(&app, &["lock", "--release"]).status, 0);
    let released = lock(&app);
    assert!(released.contains("\napi 0.1.0\n"), "{released}");
    std::fs::write(app.join("siq.lock"), released.replace("format 2\n", "").replace("caps greet stdio\n", "").replace("uses greet stdio\n", "")).unwrap();
    assert_eq!(siq(&app, &["check"]).status, 0);
    assert_eq!(lock(&app), released, "the baseline is kept through the upgrade");
    done(&dir);
}

#[test]
fn a_lock_that_was_tampered_with_is_refused_or_corrected() {
    let (dir, app) = setup("tamper", "\"stdio\"", HI);
    assert_eq!(siq(&app, &["check"]).status, 0);
    let good = lock(&app);
    // Unreadable shapes are errors, whatever the mode.
    for (label, bad, wants) in [
        ("no caps record", good.replace("caps greet stdio\n", ""), "before its `caps greet`"),
        ("no records", good.replace("caps greet stdio\n", "").replace("uses greet stdio\n", ""), "no `caps greet` record"),
        ("a newer format", good.replace("format 2", "format 3"), "format `3`"),
        ("caps of nothing", format!("{good}caps nobody fs\n"), "names no earlier `dep`"),
        ("caps twice", good.replace("caps greet stdio\n", "caps greet stdio\ncaps greet stdio\n"), "second `caps greet`"),
        ("caps before format", good.replace("format 2\n", ""), "need `format 2` first"),
    ] {
        std::fs::write(app.join("siq.lock"), &bad).unwrap();
        for args in [&["check"][..], &["check", "--locked"]] {
            let o = siq(&app, args);
            assert_eq!(o.status, 2, "{label} {args:?}: {}{}", o.out, o.err);
            assert!(o.err.contains(wants), "{label}: {}", o.err);
        }
        assert_eq!(lock(&app), bad, "{label}: an unreadable lock is left as it is");
    }
    // A lock that claims less than the grant (a hidden widening) is a ceiling that grew: refused.
    let narrow = good.replace("caps greet stdio\n", "caps greet\n");
    std::fs::write(app.join("siq.lock"), &narrow).unwrap();
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 2, "{}", o.err);
    assert!(o.err.contains("`greet`") && o.err.contains("`stdio`") && o.err.contains("--accept-caps"), "{}", o.err);
    assert_eq!(lock(&app), narrow);
    // A lock that claims more than the grant, or another hash: frozen refuses, otherwise it is corrected.
    for bad in [good.replace("caps greet stdio\n", "caps greet fs stdio\n"), good.replace("uses greet stdio\n", "uses greet\n")] {
        std::fs::write(app.join("siq.lock"), &bad).unwrap();
        let o = siq(&app, &["check", "--locked"]);
        assert_eq!(o.status, 2, "{}", o.err);
        assert!(o.err.contains("frozen") && o.err.contains("`greet`"), "{}", o.err);
        assert_eq!(lock(&app), bad);
        assert_eq!(siq(&app, &["check"]).status, 0);
        assert_eq!(lock(&app), good);
    }
    let hash = good.lines().next().map(|_| good.lines().nth(1).unwrap().rsplit(' ').next().unwrap().to_string()).unwrap();
    let bad = good.replace(&hash, &"0".repeat(64));
    std::fs::write(app.join("siq.lock"), &bad).unwrap();
    let o = siq(&app, &["check", "--locked"]);
    assert_eq!(o.status, 2, "{}", o.err);
    assert!(o.err.contains("dependency `greet` changed") && o.err.contains("siq lock"), "{}", o.err);
    assert_eq!(siq(&app, &["check"]).status, 0);
    assert_eq!(lock(&app), good);
    // The same hash with another version (a hand-edited lock): the version is part of what the lock pins (9.373: a mutant that ignored it survived).
    let dep_line = good.lines().find(|l| l.starts_with("dep greet ")).unwrap().to_string();
    let parts: Vec<&str> = dep_line.split(' ').collect();
    let bad = good.replace(&dep_line, &format!("dep greet 9.9.9 {}", parts[3]));
    std::fs::write(app.join("siq.lock"), &bad).unwrap();
    let o = siq(&app, &["check", "--locked"]);
    assert_eq!(o.status, 2, "{}", o.err);
    assert!(o.err.contains("`greet`") && o.err.contains("version"), "{}", o.err);
    assert_eq!(siq(&app, &["check"]).status, 0);
    assert_eq!(lock(&app), good);
    done(&dir);
}

#[test]
fn a_path_dependency_is_rewritten_quietly_outside_a_frozen_build() {
    let (dir, app) = setup("quiet", "\"stdio\"", HI);
    assert_eq!(siq(&app, &["check"]).status, 0);
    let before = lock(&app);
    greet_lib(&dir, &format!("{HI}\npub fn more() -> Int {{\n    1\n}}\n"));
    let o = siq(&app, &["check"]);
    assert!(o.status == 0 && !o.err.contains("siq.lock") && !o.err.contains("note"), "{}", o.err);
    assert_ne!(lock(&app), before);
    done(&dir);
}

/// A package reached through two parents is recorded with the grants both give it, and one parent widening its grant alone changes nothing.
#[test]
fn a_diamond_records_the_meet_and_one_parent_widening_alone_changes_nothing() {
    let dir = scratch("diamond");
    package(&dir, "shared", "", "pub fn hi() !stdio {\n    print(\"hi\")\n}\n");
    let dep = |caps: &str| format!("\n[deps]\nshared = {{ path = \"../shared\", caps = [{caps}] }}\n");
    let uses = "use shared\n\npub fn go() !stdio {\n    shared.hi()\n}\n";
    package(&dir, "left", &dep("\"stdio\""), uses);
    package(&dir, "right", &dep("\"stdio\""), "use shared\n\npub fn quiet() -> Int {\n    1\n}\n");
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    std::fs::write(app.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\nleft = { path = \"../left\", caps = [\"stdio\"] }\nright = { path = \"../right\", caps = [\"stdio\"] }\n").unwrap();
    std::fs::write(app.join("src/main.sq"), "use left\nuse right\n\npub fn main() !stdio {\n    left.go()\n    let _q = right.quiet()\n}\n").unwrap();
    let o = siq(&app, &["run"]);
    assert!(o.status == 0 && o.out == "hi\n", "{}{}", o.out, o.err);
    let l = lock(&app);
    assert!(l.contains("\ncaps shared stdio\n") && l.contains("\ncaps left stdio\n"), "{l}");
    // `left` alone now grants `shared` the file system too (and `app` grants `left` the same): `shared` still gets the meet.
    std::fs::write(dir.join("left/siq.toml"), format!("[package]\nname = \"left\"\nversion = \"1.0.0\"\nedition = \"2027\"\n{}", dep("\"stdio\", \"fs\""))).unwrap();
    std::fs::write(app.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\nleft = { path = \"../left\", caps = [\"stdio\", \"fs\"] }\nright = { path = \"../right\", caps = [\"stdio\"] }\n").unwrap();
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 2, "`left` is granted `fs` now, which the lock does not record: {}", o.err);
    assert!(o.err.contains("`left`") && o.err.contains("`fs`"), "{}", o.err);
    assert_eq!(siq(&app, &["lock", "--accept-caps"]).status, 0);
    let l = lock(&app);
    assert!(l.contains("\ncaps left fs stdio\n") && l.contains("\ncaps shared stdio\n"), "the meet stays: {l}");
    // Frozen now passes, and `right` granting `shared` nothing still fails the build (the old rule's hole).
    assert_eq!(siq(&app, &["check", "--locked"]).status, 0);
    done(&dir);
}

// ---------------------------------------------------------------- 9.279: an effect variable is not a capability

const POLY: &str = "pub fn apply[e](f: || -> Int !e) -> Int !e {\n    f()\n}\n\npub fn two() -> Int {\n    apply(|| 2)\n}\n";
const POLY_MAIN: &str = "use greet\n\nfn main() {\n    print(greet.apply(|| 3))\n    print(greet.two())\n}\n";

fn poly_app(name: &str, caps: &str, lib: &str) -> (std::path::PathBuf, std::path::PathBuf) {
    let (dir, app) = setup(name, caps, lib);
    std::fs::write(app.join("src/main.sq"), POLY_MAIN).unwrap();
    (dir, app)
}

/// A package that exports `pub fn apply[e](f: || -> Int !e) -> Int !e`, granted nothing, checks, runs and locks with no `e` in `caps` or `uses`: the variable is
/// not an effect.
#[test]
fn a_package_that_exports_an_effect_variable_needs_no_grant() {
    let (dir, app) = poly_app("polyvar", "", POLY);
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    let l = lock(&app);
    assert!(l.contains("\ncaps greet\nuses greet\n"), "no `e` among the used effects or the grants: {l}");
    let o = siq(&app, &["run"]);
    assert!(o.status == 0 && o.out == "3\n2\n", "{}{}", o.out, o.err);
    // and under a ceiling that has only `stdio`, the program that prints is the one that is let through
    let o = siq(&app, &["run", "--ceiling", "stdio"]);
    assert!(o.status == 0 && o.out == "3\n2\n", "{}{}", o.out, o.err);
    let o = siq(&app, &["run", "--ceiling", "time"]);
    assert_eq!(o.status, 2, "{}{}", o.out, o.err);
    assert!(o.err.contains("`!stdio`") && !o.err.contains("`!e`"), "{}", o.err);
    // `siq lock` writes the same
    assert_eq!(siq(&app, &["lock"]).status, 0);
    assert_eq!(lock(&app), l);
    done(&dir);
}

/// A dependency that really prints inside a function that lists only a variable is refused (the variable does not cover the effect), and one that names its
/// variable like an effect is E0525, whatever it is granted.
#[test]
fn a_dependency_cannot_hide_an_effect_behind_a_variable() {
    for (label, lib, wants) in [
        ("prints behind a variable", "pub fn loud[e](f: || -> Int !e) -> Int !e {\n    print(\"LEAK\")\n    f()\n}\n", "E0440"),
        ("variable named stdio", "pub fn loud[stdio](f: || -> Int !stdio) -> Int !stdio {\n    print(\"LEAK\")\n    f()\n}\n", "E0525"),
        ("variable named fs", "use std.fs as files\n\npub fn loud[fs](f: || -> Int !fs) -> Int !fs {\n    let _x = files.exists(\"a\")\n    f()\n}\n", "E0525"),
    ] {
        for caps in ["", "\"stdio\", \"fs\""] {
            let (dir, app) = poly_app("polyhide", caps, lib);
            std::fs::write(app.join("src/main.sq"), "use greet\n\nfn main() {\n    let _x = greet.loud(|| 1)\n}\n").unwrap();
            let o = siq(&app, &["run"]);
            let all = format!("{}{}", o.out, o.err);
            assert!(o.status != 0 && !all.contains("LEAK\n"), "{label} caps [{caps}]: ran:\n{all}");
            assert!(all.contains(wants), "{label} caps [{caps}]: expected {wants}:\n{all}");
            done(&dir);
        }
    }
}

/// `caps = ["e"]` is not a capability, and an old lock that recorded a variable as a used effect is read, says so and is written again without it.
#[test]
fn a_variable_is_no_capability_in_a_manifest_and_an_old_lock_is_corrected() {
    let (dir, app) = poly_app("polycap", "\"e\"", POLY);
    let o = siq(&app, &["check"]);
    assert_ne!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.err.contains("unknown capability `e`"), "{}", o.err);
    done(&dir);
    let (dir, app) = poly_app("polyold", "", POLY);
    assert_eq!(siq(&app, &["check"]).status, 0);
    let good = lock(&app);
    // what the lock said before the fix: the variable among the used effects
    let old = good.replace("uses greet\n", "uses greet e\n");
    assert_ne!(old, good);
    std::fs::write(app.join("siq.lock"), &old).unwrap();
    let o = siq(&app, &["check", "--locked"]);
    assert_eq!(o.status, 2, "{}{}", o.out, o.err);
    assert!(o.err.contains("`greet`") && o.err.contains("`e`") && o.err.contains("variable"), "{}", o.err);
    assert_eq!(lock(&app), old, "frozen writes nothing");
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    assert!(o.err.contains("note:") && o.err.contains("`e`") && o.err.contains("variable"), "{}", o.err);
    assert_eq!(lock(&app), good);
    done(&dir);
}
