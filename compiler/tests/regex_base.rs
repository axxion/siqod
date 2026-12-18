//! The measurement and correctness base of the regex engine (`bench/regex`, item 9.799): the driver is built once, and Python 3 (where installed) runs
//! the harness of the directory against it. What is checked here is the part that does not depend on the speed of the machine: the counts of the
//! table of the benchmark on the 1 KB haystacks, the cross-check of `std.regex` against the reference matcher (a few thousand random cases by default,
//! `SIQOD_REGEX_FUZZ=100000` for the full run), and the resource limits. Disagreements that are findings of `docs/regex-findings.md` are listed in
//! `bench/regex/known_findings.json`: the harness reports them and does not fail on them, any other disagreement fails the test.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const SRC: &str = include_str!("../../bench/regex/driver.sq");

fn python() -> Option<&'static str> {
    ["python3", "python"].into_iter().find(|c| Command::new(c).args(["-c", "import sys; sys.exit(0 if sys.version_info >= (3, 9) else 1)"]).output().is_ok_and(|o| o.status.success()))
}

fn harness(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../bench/regex").join(name)
}

fn driver() -> PathBuf {
    common::build_exe("regex_base_driver", &SRC.replace("\r\n", "\n"), &[]).unwrap_or_else(|e| panic!("{e}"))
}

fn run(py: &str, script: &str, args: &[&str], driver: &Path) -> String {
    let out = Command::new(py)
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .arg(harness(script))
        .arg("--driver")
        .arg(driver)
        .args(args)
        .output()
        .expect("python runs");
    let text = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert!(out.status.success(), "{script} failed:\n{text}\n{}", String::from_utf8_lossy(&out.stderr));
    text
}

#[test]
fn the_harness_files_are_there_and_the_baseline_is_well_formed() {
    for f in ["driver.sq", "bench.py", "fuzz.py", "limits.py", "refmatch.py", "common.py", "baseline.json", "known_findings.json", "README.md"] {
        assert!(harness(f).exists(), "bench/regex/{f}");
    }
    let base = std::fs::read_to_string(harness("baseline.json")).unwrap();
    assert!(base.contains("\"rows\"") && base.contains("\"literal@1m\"") && base.contains("\"mbps\""), "baseline.json has rows with speeds");
    let known = std::fs::read_to_string(harness("known_findings.json")).unwrap();
    let findings = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/regex-findings.md")).unwrap();
    for id in known.split("\"id\": \"").skip(1).map(|r| r.split('"').next().unwrap()) {
        assert!(findings.contains(id), "docs/regex-findings.md lists {id}");
    }
}

#[test]
fn the_table_of_the_benchmark_counts_right_on_small_haystacks() {
    let Some(py) = python() else { return };
    let exe = driver();
    let text = run(py, "bench.py", &["--sizes", "1k", "--runs", "1", "--timeout", "60"], &exe);
    assert!(text.contains(" failures"), "{text}");
    assert!(text.trim_end().ends_with("0 failures"), "{text}");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn std_regex_agrees_with_the_reference_matcher() {
    let Some(py) = python() else { return };
    let exe = driver();
    let cases = std::env::var("SIQOD_REGEX_FUZZ").unwrap_or_else(|_| "3000".to_string());
    // once as it is (the texts are short, so the Pike VM and the backtracking matcher answer) and once with every search forced onto the lazy DFA
    for extra in [&[][..], &["--dfa"][..]] {
        let mut args = vec!["--cases", cases.as_str(), "--seed", "1"];
        args.extend_from_slice(extra);
        let text = run(py, "fuzz.py", &args, &exe);
        assert!(text.contains("(0 not in known_findings.json)"), "{text}");
        assert!(!text.contains("REFERENCE BUG") && !text.contains("REFERENCE DISAGREES"), "{text}");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn a_huge_or_deep_pattern_is_an_error_or_fast_never_a_hang() {
    let Some(py) = python() else { return };
    let exe = driver();
    let text = run(py, "limits.py", &["--budget-secs", "30", "--budget-mib", "1024"], &exe);
    assert!(text.trim_end().ends_with("0 cases failed"), "{text}");
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
