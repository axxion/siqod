//! `Array[T, N]` at a variable index (one bounds test and an indexed load or store, no call, no copy of the array that is only
//! read) and the folding of conversions between integer types for constants. The programs are `lib/array_index_read.sq`,
//! `lib/array_index_write.sq` and `lib/int_conv_fold.sq`; each takes a case number as its argument: 0 runs to the end, the others
//! end in the trap of one index (N, -1, a huge one, an element of an array of arrays, a field) or of one conversion that does
//! not fit. `array_index/*.out` holds what the interpreter of the compiler before the change printed for every case (its
//! output and the message of the trap); the interpreter, a native build, a build without the optimizer and a build with
//! debug information must all print it.
//!
//! `SIQ_BLESS=1 cargo test --release --test array_index` writes the files from the compiler under test; read the difference first.

mod common;

use std::path::Path;

const PROGRAMS: [(&str, &str, usize); 3] = [("array_index_read", include_str!("lib/array_index_read.sq"), 15), ("array_index_write", include_str!("lib/array_index_write.sq"), 15), ("int_conv_fold", include_str!("lib/int_conv_fold.sq"), 18)];

/// The record of one run: what it printed and the message of its trap.
fn entry(case: usize, out: &common::Out) -> String {
    let trap = if out.status == 0 { "none".to_string() } else { common::trap_message(&out.stderr) };
    format!("== case {case}\n{}trap: {trap}\n", out.stdout)
}

fn interp(name: &str, src: &str, cases: usize) -> String {
    let file = format!("{name}.sq");
    let dir = common::program(&file, src);
    let mut text = String::new();
    for c in 0..=cases {
        let o = common::siq_in(&dir, &["run", &file, "--", &c.to_string()]);
        text.push_str(&entry(c, &o));
    }
    let _ = std::fs::remove_dir_all(&dir);
    text
}

fn native(name: &str, src: &str, cases: usize, flags: &[&str]) -> String {
    let mut all = vec!["--check-leaks"];
    all.extend_from_slice(flags);
    let exe = common::build_exe(name, src, &all).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
    let mut text = String::new();
    for c in 0..=cases {
        let o = common::run_exe(&exe, &[&c.to_string()]);
        let out = common::Out { status: if o.status.success() { 0 } else { 101 }, stdout: common::text(&o.stdout), stderr: common::text(&o.stderr) };
        text.push_str(&entry(c, &out));
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    text
}

#[test]
fn indexing_and_conversions_print_what_was_recorded() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/array_index");
    let bless = std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty());
    let mut failures = vec![];
    for (name, src, cases) in PROGRAMS {
        let file = dir.join(format!("{name}.out"));
        let got = interp(name, src, cases);
        if bless {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&file, &got).unwrap();
        }
        let want = std::fs::read_to_string(&file).unwrap_or_default().replace("\r\n", "\n");
        if got != want {
            failures.push(format!("{name}: the interpreter prints other text than {}", file.display()));
        }
        for (mode, flags) in [("native", vec![]), ("no-opt", vec!["--no-opt"]), ("debug", vec!["-g"])] {
            let text = native(name, src, cases, &flags);
            if text != got {
                failures.push(format!("{name}: the {mode} build prints other text than the interpreter:\n{}", first_difference(&got, &text)));
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

/// The first line where the two texts differ, with both versions.
fn first_difference(a: &str, b: &str) -> String {
    for (x, y) in a.lines().zip(b.lines()) {
        if x != y {
            return format!("  interpreter: {x}\n  build:       {y}");
        }
    }
    format!("  lengths {} and {}", a.lines().count(), b.lines().count())
}
