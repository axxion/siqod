//! The index loops of `std.task` (8.6): `parallel_for`, `parallel_map_range`, `parallel_reduce_range`, `parallel_find_first` and
//! `parallel_sweep`, and `par_map`, `par_filter` and `par_reduce` cut the work in chunks that do not depend on the number of threads, so the package `tests/par` prints the same
//! lines (float sums as bits) on the interpreter, natively with 1, 2 and 8 threads and on wasm. `src/main.sq` also checks each result
//! against a plain loop or against the reduction tree written out by hand; `src/tests.sq` runs under `--sim`; `src/boom.sq` and
//! `src/chunk0.sq` stop with a message.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/par"), &dir);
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

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/par/expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!(
            "{what}: the lines differ from tests/par/expected.txt, first at line {}:\n got: {}\nwant: {}",
            first + 1,
            got.lines().nth(first).unwrap_or("(none)"),
            want.lines().nth(first).unwrap_or("(none)")
        );
    }
}

#[test]
fn the_loops_give_the_same_lines_on_the_interpreter() {
    let dir = package("par-interp");
    let o = common::siq_in(&dir, &["run", "src/main.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_loops_give_the_same_lines_natively_for_every_number_of_threads() {
    let dir = package("par-native");
    let exe = dir.join(if cfg!(windows) { "loops.exe" } else { "loops" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    for threads in ["1", "2", "8", "24"] {
        let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
        assert_eq!((ran.status.code(), String::from_utf8_lossy(&ran.stderr).into_owned()), (Some(0), String::new()), "{threads} threads");
        assert_lines(&common::text(&ran.stdout), &format!("native, {threads} threads"));
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_panic_in_a_chunk_fails_the_call_and_a_chunk_below_one_is_refused() {
    let dir = package("par-panic");
    for (file, message) in [("boom", "boom at 3777"), ("chunk0", "the chunk size is below 1")] {
        let exe = dir.join(if cfg!(windows) { format!("{file}.exe") } else { file.to_string() });
        let o = common::siq_in(&dir, &["build", &format!("src/{file}.sq"), "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        for threads in ["1", "8"] {
            let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", threads)).unwrap();
            assert_ne!(ran.status.code(), Some(0), "{file}, {threads} threads");
            assert!(String::from_utf8_lossy(&ran.stderr).contains(message), "{file}, {threads} threads: {}", String::from_utf8_lossy(&ran.stderr));
        }
        let o = common::siq_in(&dir, &["run", &format!("src/{file}.sq")]);
        assert_ne!(o.status, 0, "{file} on the interpreter");
        assert!(o.stderr.contains(message), "{file}: {}", o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_results_do_not_depend_on_the_simulated_schedule() {
    let dir = package("par-sim");
    let o = common::siq_in(&dir, &["test", "src/tests.sq", "--sim", "--sim-runs", "6", "--seed", "11"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["test", "src/tests.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_loops_give_the_same_lines_on_wasm() {
    let dir = package("par-wasm");
    let module = dir.join("loops.wasm");
    let o = common::siq_in(&dir, &["build", "src/main.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Every range helper over a range that an `Int` cannot count stops with its own message, not `integer overflow`; `hi <= lo` is an empty range however far apart the two
/// are, and a short range at either end of `Int` gives what it says.
#[test]
fn a_range_longer_than_an_int_is_refused_and_a_reversed_one_is_empty() {
    const SRC: &str = r#"use std.task
fn run(which: Int, lo: Int, hi: Int) !async !stdio {
    if which == 0 {
        task.parallel_for(lo, hi, |_i| {})
    } else if which == 1 {
        task.parallel_for_chunked(lo, hi, 5, |_i| {})
    } else if which == 2 {
        print(task.parallel_map_range(lo, hi, |i| i))
    } else if which == 3 {
        print(task.parallel_map_range_chunked(lo, hi, 5, |i| i))
    } else if which == 4 {
        print(task.parallel_reduce_range(lo, hi, 0, |a, _i| a + 1, |a, b| a + b))
    } else if which == 5 {
        print(task.parallel_reduce_range_chunked(lo, hi, 5, 0, |a, _i| a + 1, |a, b| a + b))
    } else if which == 6 {
        print(task.parallel_find_first(lo, hi, |i| i == hi - 1).is_some())
    } else {
        print(task.parallel_find_first_chunked(lo, hi, 5, |i| i == hi - 1).is_some())
    }
}

fn main() !async !env !stdio {
    let which = args()[0].parse_int().unwrap()
    let max = 9223372036854775807
    let min = -9223372036854775807 - 1
    if which < 8 {
        run(which, min, max)
    } else if which < 16 {
        run(which - 8, -1, max)
    } else {
        for w in 0..8 {
            run(w, max, min)
            run(w, min, min + 3)
            run(w, max - 3, max)
        }
        print("end")
    }
}
"#;
    let dir = common::program("t.sq", SRC);
    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
    let o = common::siq_in(&dir, &["build", "t.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    // For `parallel_map_range` and its chunked form: the reversed range, three indexes at the bottom of `Int`, three at the top; then the counts and the finds.
    let map = "[]\n[-9223372036854775808, -9223372036854775807, -9223372036854775806]\n[9223372036854775804, 9223372036854775805, 9223372036854775806]\n";
    let want = format!("{map}{map}0\n3\n3\n0\n3\n3\nfalse\ntrue\ntrue\nfalse\ntrue\ntrue\nend\n");
    let check = |status: i32, stdout: String, stderr: String, which: usize, what: &str| {
        if which < 16 {
            assert!(status == 101 && stderr.contains("task: the range has more indexes than an Int holds"), "{what}, case {which}: {status} {stdout}{stderr}");
        } else {
            assert_eq!((status, stdout.replace("\r\n", "\n").as_str(), stderr.as_str()), (0, want.as_str(), ""), "{what}");
        }
    };
    common::parallel(&(0..17usize).collect::<Vec<_>>(), |&which| {
        let n = which.to_string();
        let o = common::siq_in(&dir, &["run", "t.sq", "--", &n]);
        check(o.status, o.stdout, o.stderr, which, "interpreter");
        for threads in ["1", "8"] {
            let ran = common::output_within(Command::new(&exe).arg(&n).env("SIQ_THREADS", threads)).unwrap();
            check(ran.status.code().unwrap_or(-1), common::text(&ran.stdout), String::from_utf8_lossy(&ran.stderr).into_owned(), which, threads);
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}
