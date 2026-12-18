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
    // The edition of a dependency is part of what `siq.lock` records: moving it rewrites the line of the (path) dependency by itself, quietly.
    let locked = std::fs::read_to_string(dir.join("app/siq.lock")).unwrap();
    write(&dir, "lib/siq.toml", &manifest("lib", "2028", ""));
    let out = siq(&app, &["check"]);
    assert!(!text(&out.stderr).contains("siq.lock"), "{}", text(&out.stderr));
    assert_ne!(std::fs::read_to_string(dir.join("app/siq.lock")).unwrap(), locked);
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
    // Migrating the dependency changes what the lock records; the dependent's next command writes it again, with no message.
    let locked = std::fs::read_to_string(dir.join("app/siq.lock")).unwrap();
    let out = siq(&dir.join("lib"), &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = siq(&app, &["check"]);
    assert!(out.status.success() && !text(&out.stderr).contains("siq.lock"), "{}", text(&out.stderr));
    assert_ne!(std::fs::read_to_string(dir.join("app/siq.lock")).unwrap(), locked);
    let out = siq(&app, &["run"]);
    assert!(out.status.success() && text(&out.stderr).trim().is_empty(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), text(&first.stdout));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every file below `dir`, relative, with its bytes: what "nothing was written" is compared against.
fn snapshot(dir: &Path) -> Vec<(String, Vec<u8>)> {
    fn walk(base: &Path, dir: &Path, out: &mut Vec<(String, Vec<u8>)>) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(base, &p, out);
            } else {
                out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), std::fs::read(&p).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out
}

#[test]
fn a_migrate_that_cannot_finish_writes_nothing() {
    let dir = scratch("migrate-rollback");
    // The package has places the edition needs patched (two files) and an error that has nothing to do with editions.
    let manifest = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n";
    write(&dir, "siq.toml", manifest);
    write(&dir, "src/main.sq", "use pkg.price\nfn   main(){\nprint(\"a\\d {price.cents()}\")\n}\n");
    write(&dir, "src/price.sq", "pub fn cents()->Int{\r\nlet x:Int=\"seven\"\r\nx\r\n}\r\n");
    write(&dir, "src/other.sq", "pub fn root()->Str{\n\"C:\\path\"\n}\n");
    let before = snapshot(&dir);
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "--dry-run"], &["migrate", "--to", "2028"]] {
        let out = siq(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out.stderr));
        let err = text(&out.stderr);
        // The place that fails is named with its code, nothing says "applied" or "migrated".
        assert!(err.contains("src/price.sq:2:11: error[E0400]"), "{args:?}: {err}");
        assert!(err.contains("stays on edition 2027") || err.contains("would stay on edition 2027"), "{args:?}: {err}");
        assert!(err.contains("1 error in edition 2028") && err.contains("1 of other kinds"), "{args:?}: {err}");
        assert!(!err.contains("applied") && !err.contains("migrated"), "{args:?}: {err}");
        // Bytes identical: the manifest, the files with places to patch, the one with the mistake.
        assert_eq!(snapshot(&dir), before, "{args:?}");
    }
    assert!(text(&siq(&dir, &["migrate"]).stderr).contains("the files are as they were"));
    assert!(text(&siq(&dir, &["migrate", "--check"]).stderr).contains("would stay on edition 2027"));
    // Mend the mistake: the same command now goes through, and the unrelated file is untouched.
    write(&dir, "src/price.sq", "pub fn cents()->Int{\r\nlet x:Int=7\r\nx\r\n}\r\n");
    let fixed = snapshot(&dir);
    let out = siq(&dir, &["migrate", "--check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let err = text(&out.stderr);
    assert!(err.contains("would migrate shop from edition 2027 to 2028: 2 fixes in 2 files") && err.contains("src/other.sq: 1 fix to apply"), "{err}");
    assert_eq!(snapshot(&dir), fixed);
    let out = siq(&dir, &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("migrated shop from edition 2027 to 2028: 2 fixes in 2 files"), "{}", text(&out.stderr));
    let after = snapshot(&dir);
    for (name, bytes) in &after {
        let was = fixed.iter().find(|f| &f.0 == name).unwrap();
        match name.as_str() {
            "src/price.sq" => assert_eq!(&was.1, bytes, "{name}"),
            _ => assert_ne!(&was.1, bytes, "{name}"),
        }
    }
    assert!(siq(&dir, &["check"]).status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn check_and_dry_run_agree_and_a_dependency_does_not_block() {
    let dir = scratch("migrate-check");
    // The dependency has an error of its own: `siq migrate` does not own it, so it is only mentioned.
    write(&dir, "lib/siq.toml", &manifest("lib", "2027", ""));
    write(&dir, "lib/src/lib.sq", "pub fn pat() -> Int {\n    \"x\"\n}\n");
    write(&dir, "app/siq.toml", &manifest("app", "2027", "lib = { path = \"../lib\" }"));
    write(&dir, "app/src/main.sq", "use lib\n\nfn main() {\n    print(\"b\\w\")\n    print(lib.pat())\n}\n");
    let app = dir.join("app");
    let before = snapshot(&dir);
    let check = siq(&app, &["migrate", "--check"]);
    let dry = siq(&app, &["migrate", "--dry-run"]);
    assert_eq!(check.status.code(), dry.status.code());
    assert_eq!(text(&check.stderr), text(&dry.stderr));
    assert_eq!(check.status.code(), Some(0), "{}", text(&check.stderr));
    assert!(text(&check.stderr).contains("note: 1 error in dependencies") && text(&check.stderr).contains("would migrate app from edition 2027 to 2028: 1 fix in 1 file"), "{}", text(&check.stderr));
    assert_eq!(snapshot(&dir), before);
    let out = siq(&app, &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(std::fs::read_to_string(app.join("siq.toml")).unwrap().contains("2028"));
    assert!(std::fs::read_to_string(dir.join("lib/src/lib.sq")).unwrap().contains("\"x\""));
    // There is no workspace: a directory with several packages has no command of its own, each package is migrated by itself.
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_can_choose_the_edition() {
    let dir = scratch("new-edition");
    // The default is the edition the specification describes.
    let out = siq(&dir, &["new", "plain"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("created package `plain` in plain (edition 2027)"), "{}", text(&out.stdout));
    assert!(std::fs::read_to_string(dir.join("plain/siq.toml")).unwrap().contains("edition = \"2027\""));
    // `--edition 2028` before or after the name, and `--edition=2028`: the manifest says 2028, and it builds and runs.
    for (k, args) in [vec!["new", "--edition", "2028", "late"], vec!["new", "later", "--edition", "2028"], vec!["new", "--edition=2028", "latest"]].into_iter().enumerate() {
        let out = siq(&dir, &args);
        assert!(out.status.success(), "{args:?}: {}", text(&out.stderr));
        let name = args.iter().find(|a| !a.starts_with("--") && **a != "new" && **a != "2028").unwrap();
        assert!(text(&out.stdout).contains("(edition 2028)"), "{k}: {}", text(&out.stdout));
        let pkg = dir.join(name);
        assert!(std::fs::read_to_string(pkg.join("siq.toml")).unwrap().contains("edition = \"2028\""));
        let run = siq(&pkg, &["run"]);
        assert!(run.status.success(), "{}", text(&run.stderr));
        assert_eq!(text(&run.stdout), "Hello, world!\n");
        // Nothing to migrate in a package that starts on the last edition, and the build makes a program.
        assert!(text(&siq(&pkg, &["migrate"]).stderr).contains("is on edition 2028, the last one"));
        let build = siq(&pkg, &["build"]);
        assert!(build.status.success(), "{}", text(&build.stderr));
    }
    // A 2028 package takes the error the edition makes, a 2027 one the warning.
    write(&dir, "late/src/main.sq", "fn main() {\n    print(\"a\\d\")\n}\n");
    assert!(text(&siq(&dir.join("late"), &["check"]).stderr).contains("error[E0221]"));
    write(&dir, "plain/src/main.sq", "fn main() {\n    print(\"a\\d\")\n}\n");
    assert!(text(&siq(&dir.join("plain"), &["check"]).stderr).contains("warning[W0010]"));
    // Mixed editions still coexist: a 2028 package that depends on a 2027 one made by `siq new`.
    write(&dir, "late/siq.toml", &manifest("late", "2028", "plain = { path = \"../plain\" }"));
    write(&dir, "plain/src/lib.sq", "pub fn pat() -> Str {\n    \"ok\"\n}\n");
    write(&dir, "plain/src/main.sq", "fn main() {\n    print(\"a\")\n}\n");
    write(&dir, "late/src/main.sq", "use plain\n\nfn main() {\n    print(plain.pat())\n}\n");
    assert!(siq(&dir.join("late"), &["lock"]).status.success());
    let run = siq(&dir.join("late"), &["run"]);
    assert!(run.status.success(), "{}", text(&run.stderr));
    assert_eq!(text(&run.stdout), "ok\n");
    // An edition this compiler does not know, a missing value, a stray argument: refused, and nothing is created.
    for (args, want) in [
        (vec!["new", "--edition", "2029", "bad1"], "unknown edition `2029`; this compiler knows 2027, 2028"),
        (vec!["new", "--edition=1999", "bad2"], "unknown edition `1999`"),
        (vec!["new", "--edition", "", "bad3"], "unknown edition ``"),
        (vec!["new", "bad4", "--edition"], "`--edition` needs a value"),
        (vec!["new", "--editon", "2028", "bad5"], "unknown option `--editon`"),
        (vec!["new", "bad6", "extra"], "usage: siq new [--edition EDITION] <name>"),
        (vec!["new"], "usage: siq new [--edition EDITION] <name>"),
    ] {
        let out = siq(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{args:?}: {}", text(&out.stderr));
        assert!(text(&out.stderr).contains(want), "{args:?}: {}", text(&out.stderr));
    }
    for name in ["bad1", "bad2", "bad3", "bad4", "bad5", "bad6", "extra"] {
        assert!(!dir.join(name).exists(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn explain_and_check_json_say_which_edition_gates_a_diagnostic() {
    let dir = scratch("gate");
    write(&dir, "siq.toml", &manifest("gate", "2027", ""));
    write(&dir, "src/main.sq", "fn main() {\n    print(\"a\\d\")\n}\n");
    // The warning in 2027 names the edition that makes it an error and the command that fixes it.
    let out = siq(&dir, &["check", "--json"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let json = text(&out.stdout);
    assert!(json.contains("\"code\":\"W0010\"") && json.contains("\"edition\":{\"error_from\":\"2028\",\"migrate\":\"siq migrate --to 2028\"}"), "{json}");
    // The error in 2028 says the same.
    write(&dir, "siq.toml", &manifest("gate", "2028", ""));
    let json = text(&siq(&dir, &["check", "--json"]).stdout);
    assert!(json.contains("\"code\":\"E0221\"") && json.contains("\"edition\":{\"error_from\":\"2028\",\"migrate\":\"siq migrate --to 2028\"}"), "{json}");
    // A diagnostic no edition gates has no such field.
    write(&dir, "src/main.sq", "fn main() {\n    let x: Int = \"s\"\n}\n");
    let json = text(&siq(&dir, &["check", "--json"]).stdout);
    assert!(json.contains("\"code\":\"E0400\"") && !json.contains("\"edition\""), "{json}");
    // `siq explain` for both codes of the rule.
    let e = text(&siq(&dir, &["explain", "E0221"]).stdout);
    assert!(e.contains("error since edition 2028"), "{e}");
    assert!(e.contains("`siq migrate --to 2028`") && e.contains("`W0010`"), "{e}");
    let w = text(&siq(&dir, &["explain", "W0010"]).stdout);
    assert!(w.contains("Edition 2028 makes it an error (`E0221`)") && w.contains("`siq migrate --to 2028`"), "{w}");
    // The list holds the error code too, once.
    let all = text(&siq(&dir, &["explain"]).stdout);
    assert_eq!(all.lines().filter(|l| l.starts_with("E0221  ")).count(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The second rule: an empty `{}` in a string (`W0013` in 2027, `E0222` in 2028).
const SHOP: &str = "# the shop\n[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2027\"  # the language\n\n[caps]\nallow = [\"io\"]\n";

#[test]
fn empty_braces_are_a_warning_in_2027_and_an_error_in_2028_and_migrate_rewrites_them() {
    let dir = scratch("braces");
    let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap();
    // Golden "before": an empty JSON object, a `{ }`, a real interpolation, both rules in one string, a CRLF file, a clean file.
    let main = "use pkg.json_out\nfn   main(){\nlet x=3\nprint(\"{} {x} { } a\\d\")\nprint(json_out.empty())\n}\n";
    let json_out = "pub fn empty()->Str{\r\n\"obj={}\"\r\n}\r\n";
    write(&dir, "siq.toml", SHOP);
    write(&dir, "src/main.sq", main);
    write(&dir, "src/json_out.sq", json_out);
    write(&dir, "src/clean.sq", "pub fn one() -> Str {\n    \"\\{}\"\n}\n");
    // An old-edition program compiles unchanged: warnings only, the same output as before the rule existed.
    let before = siq(&dir, &["run"]);
    assert!(before.status.success(), "{}", text(&before.stderr));
    assert_eq!(text(&before.stdout), "{} 3 { } a\\d\nobj={}\n");
    assert!(text(&before.stderr).contains("warning[W0013]") && !text(&before.stderr).contains("E0222"), "{}", text(&before.stderr));
    assert!(siq(&dir, &["build"]).status.success());
    // `--check` and `--dry-run`: the same report, nothing written.
    let snap = snapshot(&dir);
    let check = siq(&dir, &["migrate", "--check"]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    assert!(text(&check.stderr).contains("would migrate shop from edition 2027 to 2028: 4 fixes in 2 files"), "{}", text(&check.stderr));
    assert_eq!(text(&check.stderr), text(&siq(&dir, &["migrate", "--dry-run"]).stderr));
    assert_eq!(snapshot(&dir), snap);
    // Edition 2028 refuses the package as it is: `check`, `run`, `build`, `test`.
    write(&dir, "siq.toml", &SHOP.replace("2027", "2028"));
    for args in [&["check"][..], &["run"], &["build"], &["test"]] {
        let out = siq(&dir, args);
        assert!(!out.status.success() && text(&out.stderr).contains("error[E0222]") && text(&out.stderr).contains("error[E0221]"), "{args:?}: {}", text(&out.stderr));
    }
    write(&dir, "siq.toml", SHOP);
    // Golden "after".
    let out = siq(&dir, &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("migrated shop from edition 2027 to 2028: 4 fixes in 2 files"), "{}", text(&out.stderr));
    assert_eq!(read("siq.toml"), SHOP.replace("\"2027\"", "\"2028\""));
    assert_eq!(read("src/main.sq"), "use pkg.json_out\nfn   main(){\nlet x=3\nprint(\"\\{} {x} \\{ } a\\\\d\")\nprint(json_out.empty())\n}\n");
    assert_eq!(read("src/json_out.sq"), "pub fn empty()->Str{\r\n\"obj=\\{}\"\r\n}\r\n");
    assert_eq!(read("src/clean.sq"), "pub fn one() -> Str {\n    \"\\{}\"\n}\n");
    // The migrated package means what it meant: clean in 2028, same output, and nothing is left to migrate.
    let out = siq(&dir, &["check"]);
    assert!(out.status.success() && text(&out.stderr).trim() == "ok", "{}", text(&out.stderr));
    let after = siq(&dir, &["run"]);
    assert_eq!(text(&after.stdout), text(&before.stdout));
    assert!(text(&siq(&dir, &["migrate"]).stderr).contains("is on edition 2028"));
    // The migrated text read as the old edition reads it: the patch means one thing in both (no warning is left either).
    write(&dir, "siq.toml", SHOP);
    let old = siq(&dir, &["run"]);
    assert!(old.status.success(), "{}", text(&old.stderr));
    assert_eq!(text(&old.stdout), text(&before.stdout));
    assert!(!text(&old.stderr).contains("W0013") && !text(&old.stderr).contains("W0010"), "{}", text(&old.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_migrate_with_empty_braces_and_an_unrelated_error_writes_nothing() {
    let dir = scratch("braces-rollback");
    write(&dir, "siq.toml", SHOP);
    write(&dir, "src/main.sq", "use pkg.price\nfn main(){\nprint(\"{} {price.cents()}\")\n}\n");
    write(&dir, "src/price.sq", "pub fn cents()->Int{\nlet x:Int=\"seven\"\nx\n}\n");
    let before = snapshot(&dir);
    for args in [&["migrate"][..], &["migrate", "--check"], &["migrate", "--dry-run"]] {
        let out = siq(&dir, args);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {}", text(&out.stderr));
        let err = text(&out.stderr);
        assert!(err.contains("src/price.sq:2:11: error[E0400]"), "{args:?}: {err}");
        assert!(err.contains("stays on edition 2027") || err.contains("would stay on edition 2027"), "{args:?}: {err}");
        assert!(!err.contains("migrated"), "{args:?}: {err}");
        assert_eq!(snapshot(&dir), before, "{args:?}");
    }
    // Mended, the same command goes through.
    write(&dir, "src/price.sq", "pub fn cents()->Int{\n7\n}\n");
    let out = siq(&dir, &["migrate"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(std::fs::read_to_string(dir.join("src/main.sq")).unwrap().contains("\\{} {price.cents()}"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_second_rule_is_explained_and_marked_and_the_lock_records_the_edition() {
    let dir = scratch("braces-gate");
    write(&dir, "siq.toml", &manifest("gate", "2027", ""));
    write(&dir, "src/main.sq", "fn main() {\n    print(\"{}\")\n}\n");
    let json = text(&siq(&dir, &["check", "--json"]).stdout);
    assert!(json.contains("\"code\":\"W0013\"") && json.contains("\"edition\":{\"error_from\":\"2028\",\"migrate\":\"siq migrate --to 2028\"}"), "{json}");
    write(&dir, "siq.toml", &manifest("gate", "2028", ""));
    let json = text(&siq(&dir, &["check", "--json"]).stdout);
    assert!(json.contains("\"code\":\"E0222\"") && json.contains("\"error_from\":\"2028\""), "{json}");
    let e = text(&siq(&dir, &["explain", "E0222"]).stdout);
    assert!(e.contains("error since edition 2028") && e.contains("`W0013`") && e.contains("`siq migrate --to 2028`"), "{e}");
    let w = text(&siq(&dir, &["explain", "W0013"]).stdout);
    assert!(w.contains("`E0222`") && w.contains("Edition 2028 makes it an error"), "{w}");
    assert_eq!(text(&siq(&dir, &["explain"]).stdout).lines().filter(|l| l.starts_with("E0222  ")).count(), 1);
    // `siq lock --release` records the edition of the root next to the version; an old lock has none and still reads.
    write(&dir, "src/main.sq", "pub fn one() -> Int {\n    1\n}\n\nfn main() {\n    print(\"ok\")\n}\n");
    let out = siq(&dir, &["lock", "--release"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("at version 0.1.0 (edition 2028)"), "{}", text(&out.stdout));
    let lock = std::fs::read_to_string(dir.join("siq.lock")).unwrap().replace("\r\n", "\n");
    assert!(lock.starts_with("format 2\napi 0.1.0\nedition 2028\n"), "{lock}");
    assert!(siq(&dir, &["semver"]).status.success());
    std::fs::write(dir.join("siq.lock"), lock.replace("edition 2028\n", "")).unwrap();
    let out = siq(&dir, &["semver"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    // `siq version` names the editions this compiler knows; the first line is what it was.
    let v = text(&siq(&dir, &["version"]).stdout);
    assert_eq!(v, "siq 0.0.1\neditions: 2027, 2028 (siq new: 2027)\n");
    let _ = std::fs::remove_dir_all(&dir);
}
