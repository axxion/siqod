//! `rand.at` and the exact and compensated float sums (9.38): the package `tests/exact` prints numbers at places of a SplitMix64 stream and the sums of lists over wide exponent ranges
//! (`src/at_cases.sq`, `src/sum_cases.sq`); `expected_at.txt` and `expected_sum.txt` are what `tools/gen_exact.py` writes from SplitMix64 in Python, CPython's `math.fsum`, exact
//! fractions and the compensated algorithms written out again (and it checks every error against its bound). The same lines on the interpreter and natively (1, 2 and 8 threads).
//! The laws and the published test vectors (`src/exact_props.sq`) run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/exact";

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

fn assert_lines(out: &str, what: &str, name: &str) {
    let got = out.replace("\r\n", "\n");
    let want = std::fs::read_to_string(common::root().join(CHECK).join(format!("expected_{name}.txt"))).unwrap().replace("\r\n", "\n");
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected_{name}.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cases_are_the_same_on_the_interpreter() {
    let dir = package("exact-interp");
    for name in ["at", "sum"] {
        let o = common::siq_in(&dir, &["run", &format!("src/{name}_cases.sq")]);
        assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{name}: {}", o.stdout);
        assert_lines(&o.stdout, &format!("interpreter, {name}"), name);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_test_vectors_hold() {
    let dir = package("exact-props");
    let o = common::siq_in(&dir, &["test", "src/exact_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("exact-native");
    for name in ["at", "sum"] {
        let exe = dir.join(if cfg!(windows) { format!("{name}.exe") } else { name.to_string() });
        let o = common::siq_in(&dir, &["build", &format!("src/{name}_cases.sq"), "-o", &exe.to_string_lossy(), "--check-leaks"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "2", "8"] {
            let ran = common::output_within(Command::new(&exe).current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
            assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{name}, {threads} threads");
            assert_lines(&common::text(&ran.stdout), &format!("native, {name}, {threads} threads"), name);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
