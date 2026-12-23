//! `std.memh` (9.685): the package `tests/memh` reads a golden `$readmemh` file and a `$readmemb` file, writes the canonical text and compares it with
//! `golden/canonical.mem`, shows every rule and every error of the format, and writes and reads back 2,000 random images; `expected.txt` holds the
//! lines: the same on the interpreter and natively (1, 2 and 8 threads). The laws and the hand-written cases (`src/memh_props.sq`) run on the
//! interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/memh";

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(CHECK), &dir);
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

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = std::fs::read_to_string(common::root().join(CHECK).join("expected.txt")).unwrap().replace("\r\n", "\n");
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cases_are_the_same_on_the_interpreter() {
    let dir = package("memh-interp");
    let o = common::siq_in(&dir, &["run", "src/memh_cases.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_cases_hold() {
    let dir = package("memh-props");
    let o = common::siq_in(&dir, &["test", "src/memh_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("memh-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/memh_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
