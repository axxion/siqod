//! `std.hist` (9.78): the package `tests/hist` records 1,000,000 values (20,000 on the interpreter) in a histogram and checks every percentile against the sorted list, at five
//! precisions, and that the histograms of eight parts merge to one in any order and from tasks; `expected_N.txt` is what `tools/gen_hist.py` (its own bucket rule, exact fractions
//! for the rank) writes. Natively with 1, 2 and 8 threads. The laws (`src/hist_props.sq`) run on the interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/hist";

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

fn assert_lines(out: &str, what: &str, n: &str) {
    let got = out.replace("\r\n", "\n");
    let want = std::fs::read_to_string(common::root().join(CHECK).join(format!("expected_{n}.txt"))).unwrap().replace("\r\n", "\n");
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from {CHECK}/expected_{n}.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_cases_are_the_same_on_the_interpreter() {
    let dir = package("hist-interp");
    let o = common::siq_in(&dir, &["run", "src/hist_cases.sq", "--", "20000"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter", "20000");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_values_hold() {
    let dir = package("hist-props");
    let o = common::siq_in(&dir, &["test", "src/hist_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("hist-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/hist_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"), "1000000");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_precision_outside_one_to_ten_is_a_panic_with_a_message_in_width_too() {
    let src = "use std.hist\nfn main(){\nlet b=args()[0].parse_int().unwrap()\nprint(\"{hist.width(b,5)}\")\n}\n";
    for bits in ["0", "-1", "11", "64"] {
        let r = common::interp_named("w.sq", src, &[bits], &[]);
        assert_eq!(r, Err("hist.width: the precision must be 1 to 10 bits".to_string()), "bits {bits}");
    }
    assert_eq!(common::interp_named("w.sq", src, &["5"], &[]), Ok("1\n".to_string()));
}
