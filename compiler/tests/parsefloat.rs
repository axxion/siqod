//! `Str.parse_float` (7.35): the package `tests/parsefloat` reads `cases.txt` (6,000 decimal strings of every shape the parser has a path for, written
//! by `tests/tools/gen_floats.py`, each with the bits Python's float() gives it, or `none`) and compares; the interpreter and the native code both
//! must agree with every line. The long run (10 million strings) is `gen_floats.py` with `check.sq`, described in the script.

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/parsefloat"), &dir);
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

#[test]
fn parse_float_agrees_with_the_reference_on_the_interpreter() {
    let dir = package("parsefloat-interp");
    let o = common::siq_in(&dir, &["run", "src/check.sq", "--", "cases.txt"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains("checked 60") && o.stdout.contains(", 0 differ"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn parse_float_agrees_with_the_reference_natively() {
    let dir = package("parsefloat-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/check.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(std::process::Command::new(&exe).arg("cases.txt").current_dir(&dir)).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    assert!(out.contains("checked 60") && out.contains(", 0 differ"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
