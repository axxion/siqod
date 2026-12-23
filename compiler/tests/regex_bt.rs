//! The bounded backtracker of `std.regex` (item R61): a pattern none of whose loops has an empty body is matched, on a short text, by backtracking in the order of priority with a table of the
//! states that were left without a match (`run_bt`; one op takes a whole run of one character class), instead of by the Pike VM, which still decides every other pattern; a pattern used
//! many times on short texts gets the lazy DFA to find the span first. `tests/regex_bt/diff.sq` compares every pattern of a generated sweep with `(?:)*P`, which only the Pike VM runs
//! (spans and groups of `find_all`, `count`, `matches`, the DFA forced, and the pattern used enough times to get the DFA by itself); `bench/logscan/logscan.sq` is the log analyser of the
//! benchmark (its `test` block and its output on a small file, on the interpreter and natively).

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SWEEP: &str = include_str!("regex_bt/diff.sq");
const LOGSCAN: &str = include_str!("../../bench/logscan/logscan.sq");
const LINES: &str = "1.1.1.1 - - [d/M/2024:00:00:00 +0000] \"GET /\" 200 5 \"-\" \"ua\"\n1.1.1.1 - - [d] \"POST /x\" 404 7 \"-\" \"ua\" 15ms\n2026-01-01T00:00:00Z ip=2.2.2.2 status=200 latency=12ms\n2026-01-01T00:00:01Z ip=2.2.2.2 status=500 latency=40ms\njunk line\n";
const ANSWER: &str = "lines=5 matched=4 timed=3\nip 1.1.1.1 2\nip 2.2.2.2 2\nstatus 200 2\nstatus 404 1\nstatus 500 1\np50=15 p95=40\n";

#[test]
fn the_nullable_counted_loop_of_the_sweep_is_not_eaten_by_interpolation() {
    // `"(?:a?){6}"` is the string `(?:a?)6` (`{6}` interpolates the number 6, warning W0007), so the nullable counted loop was never tried; the brace is written `\{`
    assert!(SWEEP.contains("\"(?:a?)\\{6}\""), "the nullable counted loop must be spelled with an escaped brace");
    assert!(!SWEEP.contains("\"(?:a?){6}\""), "an unescaped {{6}} in a string interpolates");
}

#[test]
fn the_sweep_agrees_with_the_pike_vm_on_the_interpreter() {
    // the interpreter runs the kernel of 9.694 for both patterns of a pair, so this only checks the program; the native run below is the one that tells the engines apart
    let got = common::interp_named("regex_bt.sq", &lf(SWEEP), &["small"], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert!(lf(&got).ends_with("differences 0\n"), "{got}");
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_sweep_agrees_with_the_pike_vm_natively() {
    let exe = common::build_exe("regex_bt", &lf(SWEEP), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    let text = lf(&String::from_utf8_lossy(&out.stdout));
    assert!(text.starts_with("comparisons ") && text.ends_with("differences 0\n"), "{text}");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_log_analyser_of_the_benchmark_passes_its_test_and_prints_the_expected_lines() {
    let results = common::tests(&lf(LOGSCAN));
    assert!(!results.is_empty() && results.iter().all(|t| t.ok), "{:?}", results.iter().map(|t| (&t.name, &t.error)).collect::<Vec<_>>());
    let dir = common::scratch("logscan");
    let file = dir.join("in.log");
    std::fs::write(&file, LINES).unwrap();
    let path = file.to_string_lossy().into_owned();
    let got = common::interp_named("logscan.sq", &lf(LOGSCAN), &[path.as_str()], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), ANSWER);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("logscan", &lf(LOGSCAN), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[path.as_str()]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), ANSWER);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
