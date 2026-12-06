//! Editions (6.7): the `edition` of each package, packages of different editions in one build, and `siq migrate`.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn siq(dir: &Path, args: &[&str]) -> Output {
    Command::new(common::siq()).current_dir(dir).args(args).output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// A fresh scratch directory.
fn scratch(name: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("siqod-edition-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A manifest of edition `edition`, with `deps` as the lines of `[deps]`.
fn manifest(name: &str, edition: &str, deps: &str) -> String {
    format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"{edition}\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\n{deps}\n")
}

fn write(dir: &Path, rel: &str, body: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, body).unwrap();
}

#[test]
fn editions_coexist_in_one_build_each_package_read_by_its_own() {
    let dir = scratch("coexist");
    // The library writes a backslash that is no escape: a warning (`W0010`) in edition 2027, an error (`E0221`) in 2028.
    write(&dir, "lib/siq.toml", &manifest("lib", "2027", ""));
    write(&dir, "lib/src/lib.sq", "pub fn pat() -> Str {\n    \"a\\d\"\n}\n");
    write(&dir, "app/siq.toml", &manifest("app", "2028", "lib = { path = \"../lib\" }"));
    write(&dir, "app/src/main.sq", "use lib\n\nfn main() {\n    print(lib.pat())\n}\n");
    let app = dir.join("app");
    // The root is on 2028 and builds with a dependency on 2027: the dependency is read as 2027.
    let out = siq(&app, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("warning[W0010]") && text(&out.stderr).contains("lib/src/lib.sq:2:"), "{}", text(&out.stderr));
    let out = siq(&app, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "a\\d\n");
    // The edition of a dependency is part of what `siq.lock` pins: moving it fails the build until `siq lock` accepts it.
    write(&dir, "lib/siq.toml", &manifest("lib", "2028", ""));
    let out = siq(&app, &["check"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("differs from siq.lock"), "{}", text(&out.stderr));
    assert!(siq(&app, &["lock"]).status.success());
    // Now the dependency is 2028: the same text is an error, in the dependency's file, whatever edition the root is on.
    for root_edition in ["2028", "2027"] {
        write(&dir, "app/siq.toml", &manifest("app", root_edition, "lib = { path = \"../lib\" }"));
        assert!(siq(&app, &["lock"]).status.success());
        let out = siq(&app, &["check"]);
        assert!(!out.status.success(), "{root_edition}");
        let err = text(&out.stderr);
        assert!(err.contains("error[E0221]") && err.contains("lib/src/lib.sq:2:") && err.contains("`siq migrate`"), "{root_edition}: {err}");
    }
    // A root of 2027 that writes the same thing itself is only warned.
    write(&dir, "lib/siq.toml", &manifest("lib", "2027", ""));
    write(&dir, "app/src/main.sq", "fn main() {\n    print(\"x\\d\")\n}\n");
    write(&dir, "app/siq.toml", &manifest("app", "2027", ""));
    let out = siq(&app, &["check"]);
    assert!(out.status.success() && text(&out.stderr).contains("warning[W0010]"), "{}", text(&out.stderr));
    // An edition the compiler does not know is refused where the manifest is read.
    write(&dir, "app/siq.toml", &manifest("app", "2029", ""));
    let out = siq(&app, &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("unknown edition `2029`; this compiler knows 2027, 2028"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_rewrites_a_package_for_the_next_edition() {
    let dir = scratch("migrate");
    let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap();
    // Two files with such strings (one with CRLF line breaks), a comment in the manifest, a layout `fmt` would change.
    let manifest = "# the shop\n[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2027\"  # the language\n\n[caps]\nallow = [\"io\"]\n";
    let main = "use pkg.rules\nfn   main(){\nprint(\"a\\d+b {rules.root()}\")\nprint(\"C:\\path\\n\")\n}\n";
    let rules = "pub fn root()->Str{\r\n\"C:\\\\ok and \\q\"\r\n}\r\n";
    write(&dir, "siq.toml", manifest);
    write(&dir, "src/main.sq", main);
    write(&dir, "src/rules.sq", rules);
    write(&dir, "src/clean.sq", "pub fn one() -> Int {\n    1\n}\n");
    let before = siq(&dir, &["run"]);
    assert!(before.status.success(), "{}", text(&before.stderr));
    assert!(text(&before.stderr).contains("W0010"));
    // `--dry-run` says what it would do and writes nothing.
    let out = siq(&dir, &["migrate", "--dry-run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let err = text(&out.stderr);
    assert!(err.contains("src/main.sq: 2 fixes to apply") && err.contains("src/rules.sq: 1 fix to apply"), "{err}");
    assert!(err.contains("would migrate shop from edition 2027 to 2028: 3 fixes in 2 files"), "{err}");
    assert!(!err.contains("src/clean.sq"), "{err}");
    assert_eq!(read("siq.toml"), manifest);
    assert_eq!(read("src/main.sq"), main);
    // Edition 2028 would refuse the package as it is.
    write(&dir, "siq.toml", &manifest.replace("2027", "2028"));
    let out = siq(&dir, &["check"]);
    assert!(!out.status.success() && text(&out.stderr).contains("error[E0221]"), "{}", text(&out.stderr));
    // Not only `check`: the program is not run or built either.
    for args in [&["run"][..], &["build"], &["test"]] {
        let out = siq(&dir, args);
        assert!(!out.status.success() && text(&out.stderr).contains("error[E0221]"), "{args:?}: {}", text(&out.stderr));
    }
    assert!(!dir.join("target").join(if cfg!(windows) { "shop.exe" } else { "shop" }).exists());
    write(&dir, "siq.toml", manifest);
    // The migration: the patches, the edition, nothing else touched.
    let out = siq(&dir, &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let err = text(&out.stderr);
    assert!(err.contains("src/main.sq: 2 fixes applied") && err.contains("migrated shop from edition 2027 to 2028: 3 fixes in 2 files"), "{err}");
    assert_eq!(read("siq.toml"), manifest.replace("\"2027\"", "\"2028\""));
    assert_eq!(read("src/main.sq"), "use pkg.rules\nfn   main(){\nprint(\"a\\\\d+b {rules.root()}\")\nprint(\"C:\\\\path\\n\")\n}\n");
    assert_eq!(read("src/rules.sq"), "pub fn root()->Str{\r\n\"C:\\\\ok and \\\\q\"\r\n}\r\n");
    assert_eq!(read("src/clean.sq"), "pub fn one() -> Int {\n    1\n}\n");
    // It checks clean in 2028 and the program prints what it printed.
    let out = siq(&dir, &["check"]);
    assert!(out.status.success() && text(&out.stderr).trim() == "ok", "{}", text(&out.stderr));
    let after = siq(&dir, &["run"]);
    assert_eq!(text(&after.stdout), text(&before.stdout));
    // Nothing is left to do, and an edition is not left behind or made up.
    let out = siq(&dir, &["migrate"]);
    assert!(out.status.success());
    assert!(text(&out.stderr).contains("shop is on edition 2028, the last one this compiler knows (2027, 2028)"), "{}", text(&out.stderr));
    let out = siq(&dir, &["migrate", "--to", "2027"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("does not go back to edition 2027"), "{}", text(&out.stderr));
    let out = siq(&dir, &["migrate", "--to", "1999"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("unknown edition `1999`"), "{}", text(&out.stderr));
    let out = siq(&dir, &["migrate", "--to", "2028"]);
    assert!(out.status.success() && text(&out.stderr).contains("is on edition 2028 already"), "{}", text(&out.stderr));
    let out = siq(&dir.join("src"), &["migrate", "--to"]);
    assert_eq!(out.status.code(), Some(2));
    // Outside a package there is nothing to migrate.
    let outside = scratch("migrate-none");
    let out = siq(&outside, &["migrate"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("no `siq.toml`"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&outside);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fix_repairs_a_package_already_on_the_new_edition() {
    let dir = scratch("fix2028");
    write(&dir, "siq.toml", &manifest("late", "2028", ""));
    write(&dir, "src/main.sq", "fn main() {\n    print(\"a\\d\")\n}\n");
    let out = siq(&dir, &["check"]);
    assert!(!out.status.success() && text(&out.stderr).contains("`siq fix` applies the patch"), "{}", text(&out.stderr));
    let out = siq(&dir, &["fix"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    // `fix` also lays the file out as `fmt` does.
    assert_eq!(std::fs::read_to_string(dir.join("src/main.sq")).unwrap(), "fn main(){\nprint(\"a\\\\d\")\n}\n");
    assert!(siq(&dir, &["check"]).status.success());
    // Nothing to migrate: it is on the last edition already.
    assert!(text(&siq(&dir, &["migrate"]).stderr).contains("is on edition 2028"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn migrate_works_from_a_directory_inside_the_package_and_leaves_dependencies_alone() {
    let dir = scratch("migrate-deps");
    write(&dir, "lib/siq.toml", &manifest("lib", "2027", ""));
    write(&dir, "lib/src/lib.sq", "pub fn pat() -> Str {\n    \"a\\d\"\n}\n");
    write(&dir, "app/siq.toml", &manifest("app", "2027", "lib = { path = \"../lib\" }"));
    write(&dir, "app/src/main.sq", "use lib\n\nfn main() {\n    print(lib.pat())\n    print(\"b\\w\")\n}\n");
    let app = dir.join("app");
    let first = siq(&app, &["run"]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let out = siq(&app.join("src"), &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("migrated app from edition 2027 to 2028: 1 fix in 1 file"), "{}", text(&out.stderr));
    // The dependency is its own package: still on 2027, its text as it was.
    assert!(std::fs::read_to_string(dir.join("lib/siq.toml")).unwrap().contains("2027"));
    assert!(std::fs::read_to_string(dir.join("lib/src/lib.sq")).unwrap().contains("\"a\\d\""));
    let out = siq(&app, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), text(&first.stdout));
    // Migrating the dependency changes what the lock pins; the dependent accepts it with `siq lock`.
    let out = siq(&dir.join("lib"), &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = siq(&app, &["check"]);
    assert!(!out.status.success() && text(&out.stderr).contains("differs from siq.lock"), "{}", text(&out.stderr));
    assert!(siq(&app, &["lock"]).status.success());
    let out = siq(&app, &["run"]);
    assert!(out.status.success() && text(&out.stderr).trim().is_empty(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), text(&first.stdout));
    let _ = std::fs::remove_dir_all(&dir);
}
