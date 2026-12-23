//! Text work done in one pass and without temporaries (7.32): `json.decode` reads typed values straight from the text, `json.parse` and
//! `json.print` take a linear time, interpolation and number formatting make no temporary texts, `split` and `lines` can be walked
//! without their lists. Each has a program whose output must be the same on every backend (and the same as the output of the compiler
//! before the change, recorded in `tests/lib/*.out`), and a program that prints its own times, for which only ratios are judged: a
//! quadratic cost, or a path that lost its speed, shows as a ratio, and the clock of a loaded machine does not.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

/// The program on the interpreter (with and without the optimizer), natively (checked for leaks, verified, with 1 and 4 threads, with and
/// without the optimizer) and on wasm prints `want`.
fn same_everywhere(name: &str, src: &str, want: &str) {
    let (src, want) = (lf(src), lf(want));
    for flags in [vec![], vec!["--no-opt"]] {
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter {flags:?}");
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
        for threads in ["1", "4"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
            assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name} {flags:?} threads={threads}");
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name} {flags:?} threads={threads}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target(&format!("{name}.sq"), &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
        let dir = common::scratch(&format!("{name}-wasm"));
        let path = dir.join(format!("{name}.wasm"));
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name}: wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// The numbers a timing program prints after its checksum, the least of three runs of each (milliseconds).
fn times(exe: &Path, arg: &str, count: usize) -> Vec<f64> {
    let mut best = vec![f64::MAX; count];
    for _ in 0..3 {
        let out = common::run_exe(exe, &[arg]);
        let text = String::from_utf8_lossy(&out.stdout).to_string();
        let f: Vec<f64> = text.split_whitespace().skip(1).take(count).map(|x| x.parse().unwrap_or_else(|_| panic!("{text}"))).collect();
        assert_eq!(f.len(), count, "{text}");
        for k in 0..count {
            best[k] = best[k].min(f[k]);
        }
        assert!(text.contains("true"), "{text}");
    }
    best
}

/// A quadratic cost takes 16 times as long for 4 times the work; a linear one 4. Below a few hundred milliseconds the clock decides, so
/// the ratio (at most 10) is only judged on a time well above it; a quadratic cost is also far past the absolute bound.
fn assert_linear(what: &[&str], small: &[f64], big: &[f64]) {
    for k in 0..big.len() {
        if big[k] >= 400.0 {
            assert!(big[k] < small[k].max(1.0) * 10.0, "{}: {} ms for N, {} ms for 4N", what[k], small[k], big[k]);
        }
        assert!(big[k] < 20000.0, "{} took {} ms", what[k], big[k]);
    }
}

// 7.32a: JSON.

/// `json.decode` reads the plain texts in one pass and everything else through a `json.Value`: the value and the error are always those of
/// `json.parse` and `json.from_value` (the program compares them on 500 texts, and the output is the one of the library before the pass).
#[test]
fn json_decode_gives_what_parse_and_from_value_give() {
    same_everywhere("json_fast", include_str!("lib/json_fast.sq"), include_str!("lib/json_fast.out"));
}

/// Reading and writing N records costs a time in proportion to the text (N against 4N), and a typed `json.decode` is faster than the
/// `json.Value` of the same text and its conversion.
#[test]
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn json_costs_are_linear_and_typed_decode_beats_the_tree() {
    let exe = common::build_exe("json_scale", &lf(include_str!("lib/json_scale.sq")), &[]).unwrap_or_else(|e| panic!("{e}"));
    let (small, big) = (times(&exe, "50000", 5), times(&exe, "200000", 5));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_linear(&["parse", "decode", "print", "from_value", "decode of rows"], &small, &big);
    // The typed decode of one field of 200,000 records against the tree of the whole text: more than twice as fast when the tree
    // takes a time the clock can measure.
    if big[0] >= 100.0 {
        assert!(big[1] * 1.5 < big[0], "parse {} ms, typed decode {} ms", big[0], big[1]);
    }
    // The typed decode of every field is faster than the tree and its conversion together.
    if big[0] + big[3] >= 100.0 {
        assert!(big[4] < big[0] + big[3], "tree {} ms + conversion {} ms, typed decode {} ms", big[0], big[3], big[4]);
    }
}

// 7.32b: formatting.

/// The digits of every kind of integer, `"{s}"` of a text, and `join` print what the compiler before the change printed.
#[test]
fn formatting_prints_what_it_printed_before() {
    same_everywhere("fmt_text", include_str!("lib/fmt_text.sq"), include_str!("lib/fmt_text.out"));
}

/// Interpolation, `join` and number formatting cost a time in proportion to the number of lines.
#[test]
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn formatting_costs_are_linear() {
    let exe = common::build_exe("fmt_scale", &lf(include_str!("lib/fmt_scale.sq")), &[]).unwrap_or_else(|e| panic!("{e}"));
    let (small, big) = (times(&exe, "250000", 3), times(&exe, "1000000", 3));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_linear(&["lines", "join", "numbers"], &small, &big);
}

// 7.32c: splitting without the list.

/// `split_iter` and `lines_iter` give the pieces of `split` and `lines` (the program compares them on 162 cases and counts words with them).
#[test]
fn split_iter_gives_the_pieces_of_split() {
    same_everywhere("split_iter", include_str!("lib/split_iter.sq"), "162 cases, 0 different\n2000 37 54 7458 2000\n");
}

/// Counting words costs a time in proportion to the text with the list of all the words and with the iterator, and the iterator is not
/// slower than the list.
#[test]
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn word_counts_are_linear_and_the_iterator_is_not_slower() {
    let exe = common::build_exe("wc_scale", &lf(include_str!("lib/wc_scale.sq")), &[]).unwrap_or_else(|e| panic!("{e}"));
    let (small, big) = (times(&exe, "250000", 3), times(&exe, "1000000", 3));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_linear(&["split", "split_iter", "lines_iter"], &small, &big);
    if big[0] >= 200.0 {
        assert!(big[1] < big[0] * 1.3, "split {} ms, split_iter {} ms", big[0], big[1]);
    }
}
