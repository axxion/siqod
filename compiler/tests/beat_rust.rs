//! 9.183: the `beat-rust` suite (`bench/beat-rust/`). The harness `run.py --smoke` builds every program of the eight classes
//! (Siqod with the compiler under test, Rust with `rustc -O` when there is one) and runs each variant once on a hundredth of the
//! size; it exits with a failure when the checksums of the forms of a variant differ (Siqod against both Rust twins and against
//! its own copy) or a program fails to build or run. Without Python the test does nothing; without `rustc` the harness runs Siqod only.

mod common;

use std::process::Command;

fn python() -> Option<&'static str> {
    ["python", "python3"].into_iter().find(|p| Command::new(p).arg("--version").output().map(|o| o.status.success()).unwrap_or(false))
}

fn harness(args: &[&str]) -> Option<(bool, String)> {
    let py = python()?;
    let dir = common::root().join("bench/beat-rust");
    let tmp = common::tmp_base();
    let out = Command::new(py)
        .current_dir(&dir)
        .arg("run.py")
        .args(args)
        .arg("--siq")
        .arg(common::siq())
        .env("TMPDIR", &tmp)
        .env("TMP", &tmp)
        .env("TEMP", &tmp)
        .output()
        .expect("the harness starts");
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    Some((out.status.success(), text))
}

/// 9.184: `SIQ_BENCH_UNCHECKED` (hidden, bench only) leaves the bounds and overflow tests out of a native x86-64 build. A build with
/// it says so on standard error, a build that checks something (`--check-leaks`) and `siq test` refuse it, a wrong value is an
/// error, and `siq help` does not mention it. The program below only does arithmetic that does not overflow and indexes in
/// range, so the output is the same with and without the tests; one that does overflow is not run.
#[test]
fn the_unchecked_switch_warns_and_is_refused_where_tests_run() {
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    {
        let dir = common::scratch("unchecked");
        let src = "fn main() {\n    var xs: List[Int] = []\n    for i in 0..1000 {\n        xs.push(i * 3)\n    }\n    var t = 0\n    for i in 0..xs.len() {\n        t += xs[i]\n    }\n    print(t)\n}\n";
        std::fs::write(dir.join("p.sq"), src).unwrap();
        let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p" });
        let ex = exe.to_str().unwrap();
        let plain = common::siq_in(&dir, &["build", "p.sq", "-o", ex]);
        assert_eq!(plain.status, 0, "{}", plain.stderr);
        assert!(!plain.stderr.contains("SIQ_BENCH_UNCHECKED"), "a normal build says nothing: {}", plain.stderr);
        let want = common::text(&common::run_exe(&exe, &[]).stdout);
        assert_eq!(want.trim(), "1498500");
        for mode in ["bounds", "overflow", "both"] {
            let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex], "SIQ_BENCH_UNCHECKED", std::ffi::OsStr::new(mode));
            assert_eq!(o.status, 0, "{mode}: {}", o.stderr);
            assert!(o.stderr.contains(&format!("SIQ_BENCH_UNCHECKED={mode}")), "{mode}: the build must say what it is: {}", o.stderr);
            assert_eq!(common::text(&common::run_exe(&exe, &[]).stdout), want, "{mode}");
        }
        let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex, "--check-leaks"], "SIQ_BENCH_UNCHECKED", std::ffi::OsStr::new("both"));
        assert_ne!(o.status, 0, "{}", o.stderr);
        assert!(o.stderr.contains("refused"), "{}", o.stderr);
        let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex, "--verify"], "SIQ_BENCH_UNCHECKED", std::ffi::OsStr::new("both"));
        assert_ne!(o.status, 0, "{}", o.stderr);
        assert!(o.stderr.contains("--verify"), "{}", o.stderr);
        let wasm = dir.join("p.wasm");
        let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", wasm.to_str().unwrap(), "--target", "wasm"], "SIQ_BENCH_UNCHECKED", std::ffi::OsStr::new("both"));
        assert_ne!(o.status, 0, "a target without the switch must refuse it, not ignore it: {}", o.stderr);
        assert!(!wasm.exists());
        let o = common::siq_in_env(&dir, &["build", "p.sq", "-o", ex], "SIQ_BENCH_UNCHECKED", std::ffi::OsStr::new("nonsense"));
        assert_ne!(o.status, 0, "{}", o.stderr);
        let o = common::siq_in_env(&dir, &["test", "p.sq"], "SIQ_BENCH_UNCHECKED", std::ffi::OsStr::new("both"));
        assert_ne!(o.status, 0, "{}", o.stderr);
        assert!(o.stderr.contains("SIQ_BENCH_UNCHECKED"), "{}", o.stderr);
        let help = common::siq_in(&dir, &["help"]);
        assert!(!help.stdout.contains("SIQ_BENCH_UNCHECKED") && !help.stderr.contains("SIQ_BENCH_UNCHECKED"));
    }
}

#[test]
fn the_suite_lists_eight_classes() {
    let Some((ok, text)) = harness(&["--list"]) else { return };
    assert!(ok, "{text}");
    for n in 1..=8 {
        assert!(text.lines().any(|l| l.starts_with(&format!("{n} "))), "class {n} missing:\n{text}");
    }
}

#[test]
fn every_class_runs_one_smoke_round_with_equal_checksums() {
    let Some((ok, text)) = harness(&["--smoke"]) else { return };
    assert!(ok, "the smoke run failed:\n{text}");
    for n in 1..=8 {
        assert!(text.contains(&format!("class {n}:")), "class {n} did not run:\n{text}");
    }
    assert!(!text.contains("DIFFERENT"), "{text}");
    assert!(text.matches("equal").count() >= 29, "every variant must report its checksum as equal:\n{text}");
}
