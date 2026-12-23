//! `Image.resize` (9.10): the package `tests/resize` resizes random premultiplied images (1 by N, N by 1, odd sizes, transparent and opaque pixels) by the five filters
//! and prints a digest, and the pixels of a small result, for each; `expected.txt` is what `tools/gen_resize.py` (an independent reference in Python: exact fractions for
//! `Area`, the two integer passes for the rest) writes. The same lines on the interpreter and natively (1, 2 and 8 threads). The laws (`src/resize_props.sq`) run on the
//! interpreter.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const CHECK: &str = "compiler/tests/resize";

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
    let dir = package("resize-interp");
    let o = common::siq_in(&dir, &["run", "src/resize_cases.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_and_the_known_values_hold() {
    let dir = package("resize-props");
    let o = common::siq_in(&dir, &["test", "src/resize_props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_cases_are_the_same_natively_for_every_number_of_threads() {
    let dir = package("resize-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/resize_cases.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8"] {
        let ran = common::output_within(Command::new(&exe).current_dir(&dir).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// T10-13: a size whose area does not fit an Int is a panic with a message, before anything is multiplied or allocated.
#[test]
fn an_image_size_that_does_not_fit_is_a_clear_panic() {
    let new = "use std.gfx\nfn main(){\nlet im=gfx.Image.new(4294967296,4294967296)\nprint(\"{im.width}\")\n}\n";
    let r = common::interp_named("n.sq", new, &[], &[]);
    assert!(r.as_ref().is_err_and(|m| m.starts_with("gfx.Image.new: 4294967296 x 4294967296 does not fit an Int")), "{r:?}");
    for (w, h) in [("0", "0"), ("1", "1"), ("3", "2")] {
        let src = format!("use std.gfx\nfn main(){{\nlet im=gfx.Image.new({w},{h})\nlet r=im.resize(2,9223372036854775807,gfx.Filter.Area)\nprint(\"{{r.width}}\")\n}}\n");
        let r = common::interp_named("r.sq", &src, &[], &[]);
        assert!(r.as_ref().is_err_and(|m| m.starts_with("gfx.Image.resize: 2 x 9223372036854775807 is above the limit of 2147483648")), "{w}x{h}: {r:?}");
    }
    // a size below 1 is still an empty image of that size, and an ordinary resize still works
    let ok = "use std.gfx\nfn main(){\nlet im=gfx.Image.new(0,0)\nlet a=im.resize(2,-1,gfx.Filter.Area)\nlet b=gfx.Image.new(2,2).resize(3,3,gfx.Filter.Nearest)\nprint(\"{a.width} {a.height} {b.width} {b.height}\")\n}\n";
    assert_eq!(common::interp_named("o.sq", ok, &[], &[]), Ok("2 0 3 3\n".to_string()));
}
