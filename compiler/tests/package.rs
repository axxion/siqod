//! Packages: `siq new`, the manifest, and commands that work from a package directory.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn siq(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_siq")).current_dir(dir).args(args).output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// A fresh scratch directory.
fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("siqod-pkg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_new_package_checks_runs_tests_and_builds() {
    let dir = scratch("new");
    let out = siq(&dir, &["new", "demo"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let pkg = dir.join("demo");
    for file in ["siq.toml", "src/main.sq", ".gitignore"] {
        assert!(pkg.join(file).is_file(), "{file}");
    }
    // Commands take the package from the directory, or from any directory inside it.
    for at in [pkg.clone(), pkg.join("src")] {
        let out = siq(&at, &["run"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "Hello, world!\n");
        assert!(siq(&at, &["check"]).status.success());
        assert!(siq(&at, &["fmt", "--check"]).status.success());
    }
    let out = siq(&pkg, &["test"]);
    assert!(text(&out.stdout).contains("0 passed, 0 failed"));
    // The executable lands in `target`, named after the package.
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "demo.exe" } else { "demo" });
    assert!(exe.is_file());
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(text(&out.stdout), "Hello, world!\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_refuses_bad_names_and_existing_directories() {
    let dir = scratch("refuse");
    let out = siq(&dir, &["new", "Bad-Name"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("package name `Bad-Name`"));
    assert!(!dir.join("Bad-Name").exists(), "nothing is created for a rejected name");
    let out = siq(&dir, &["new", "fs"]);
    assert!(text(&out.stderr).contains("standard library"));
    assert!(siq(&dir, &["new", "ok"]).status.success());
    let out = siq(&dir, &["new", "ok"]);
    assert!(text(&out.stderr).contains("already exists"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn outside_a_package_a_file_is_needed() {
    let dir = scratch("none");
    let out = siq(&dir, &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("no `siq.toml`"));
    // A broken manifest is reported with its path and line.
    std::fs::write(dir.join("siq.toml"), "[package\n").unwrap();
    let out = siq(&dir, &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("siq.toml") && text(&out.stderr).contains("line 1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_and_fix_cover_every_source_file() {
    let dir = scratch("sources");
    assert!(siq(&dir, &["new", "p"]).status.success());
    let pkg = dir.join("p");
    std::fs::create_dir_all(pkg.join("src/net")).unwrap();
    std::fs::write(pkg.join("src/net/http.sq"), "fn  f( ) ->Int{\n 1\n}\n").unwrap();
    let out = siq(&pkg, &["fmt", "--check"]);
    assert!(!out.status.success());
    assert!(text(&out.stdout).contains("http.sq"));
    assert!(siq(&pkg, &["fmt"]).status.success());
    assert_eq!(std::fs::read_to_string(pkg.join("src/net/http.sq")).unwrap().replace("\r\n", "\n"), "fn f() -> Int {\n    1\n}\n");
    assert!(siq(&pkg, &["fmt", "--check"]).status.success());
    let _ = std::fs::remove_dir_all(&dir);
}
