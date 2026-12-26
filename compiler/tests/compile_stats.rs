//! `siq check --stats` and `siq build --stats` (hidden, 9.794): the stages of the compiler with their time and the memory the process holds after each, on
//! standard error. The answer of the command is the same with and without the flag, and the effect check of a program that uses a big library module is a
//! small part of its compile, not three quarters of it (the quadratic search of `reaches_raw`, which ran again for every function).

mod common;

use std::process::Command;

fn run(tag: &str, src: &str, args: &[&str]) -> (bool, String, String) {
    let dir = common::scratch(tag);
    std::fs::write(dir.join("m.sq"), src).unwrap();
    let o = common::output_within(Command::new(common::siq()).current_dir(&dir).args(args)).unwrap();
    (o.status.success(), common::text(&o.stdout), common::text(&o.stderr))
}

const SMALL: &str = "fn main(){\nprint(\"hi\")\n}\n";

#[test]
fn check_stats_prints_the_stages_and_leaves_the_answer_alone() {
    let plain = run("stats-check-plain", SMALL, &["check", "m.sq"]);
    let stats = run("stats-check", SMALL, &["check", "--stats", "m.sq"]);
    assert!(plain.0 && stats.0, "{} {}", plain.2, stats.2);
    assert_eq!(plain.1, stats.1, "the answer on standard output is the same");
    assert!(!plain.2.contains("compile stats"), "no table without the flag: {}", plain.2);
    assert!(stats.2.contains("compile stats (--stats):"), "{}", stats.2);
    for stage in ["load, lex, parse", "link library text", "resolve", "typeck", "effects"] {
        assert!(stats.2.lines().any(|l| l.trim_start().starts_with(stage)), "stage `{stage}` missing:\n{}", stats.2);
    }
    assert!(stats.2.lines().any(|l| l.trim_start().starts_with("total")), "{}", stats.2);
    // Where the system tells the memory (Windows and Linux) every stage row says it; elsewhere the cells are `-`.
    for l in stats.2.lines().filter(|l| l.contains(" marks")) {
        assert!(l.contains("MiB held") && l.contains("MiB peak") && l.contains("MiB grew"), "{l}");
        if cfg!(any(windows, target_os = "linux")) {
            assert!(!l.contains("  - MiB"), "the memory of the process is known here: {l}");
        }
    }
}

#[test]
fn build_stats_has_the_codegen_stages_and_the_counters() {
    let (ok, _out, err) = run("stats-build", SMALL, &["build", "--stats", "-o", "m.exe", "m.sq"]);
    assert!(ok, "{err}");
    for stage in ["optimize", "codegen: emit", "link, write"] {
        assert!(err.lines().any(|l| l.trim_start().starts_with(stage)), "stage `{stage}` missing:\n{err}");
    }
    assert!(err.contains("lowerings of the program: 1"), "{err}");
    // `--time-passes` keeps its table as it was: no memory columns.
    let (ok, _out, err) = run("stats-time-passes", SMALL, &["build", "--time-passes", "-o", "m.exe", "m.sq"]);
    assert!(ok, "{err}");
    assert!(err.contains("time passes (--time-passes):") && !err.contains("MiB held"), "{err}");
}

#[test]
fn the_effect_check_of_a_program_using_the_crypto_module_is_a_small_part_of_its_compile() {
    // `std.crypto` holds hash functions written out round by round (a body of thousands of expressions each). The check of what a function reaches
    // searched the call graph again for every function and listed the expressions of a body by copying the list at every node: about 1.4 s of a 2 s
    // compile; after the fix the effect check is about a tenth of it.
    let src = "fn main(){\nlet d=crypto.sha256(\"abc\".to_bytes())\nprint(\"{d.len()}\")\n}\n";
    let (ok, _out, err) = run("stats-crypto", src, &["check", "--stats", "m.sq"]);
    assert!(ok, "{err}");
    let line = err.lines().find(|l| l.trim_start().starts_with("effects")).unwrap_or_else(|| panic!("no effects row:\n{err}"));
    let pct: f64 = line.split("ms").nth(1).unwrap().trim().split('%').next().unwrap().trim().parse().unwrap();
    assert!(pct < 50.0, "the effect check is {pct} percent of the compile:\n{err}");
}

/// The MiB a stage row says the process grew by.
fn grew(stats: &str, stage: &str) -> f64 {
    let row = stats.lines().find(|l| l.trim_start().starts_with(stage)).unwrap_or_else(|| panic!("no `{stage}` row:\n{stats}"));
    let at = row.find("MiB grew").unwrap();
    row[..at].split_whitespace().last().unwrap().parse().unwrap()
}

/// 9.805: the library functions a program cannot reach by name are not parsed (the library is shaken, `stdlink.sq`), so the library text of a small
/// program takes 10 MiB where the whole of `core`, `math` and `io` took 14, and a program of a few hundred lines of the library's
/// `std.hash` and `std.fs` takes 29 MiB where the whole library took 41. The library has grown since. Measured on 2026-12-26, shaken
/// against not shaken: the small program 12.2 to 12.4 MiB against 16.1 to 16.5, this package 32.3 to 35.2 MiB against 47.3 to 48.3;
/// the gates lie between, 14 and 40.
#[test]
fn the_library_a_program_does_not_reach_is_not_parsed() {
    if !cfg!(any(windows, target_os = "linux")) {
        return;
    }
    let small = run("stats-shake-small", SMALL, &["check", "--stats", "m.sq"]);
    assert!(small.0, "{}", small.2);
    let g = grew(&small.2, "link library text");
    assert!(g < 14.0, "hello world: the library text grew by {g} MiB, the gate is under 14:\n{}", small.2);
    let kv = common::root().join("examples/kvstore");
    let o = common::output_within(Command::new(common::siq()).current_dir(&kv).args(["check", "--stats"])).unwrap();
    let err = common::text(&o.stderr);
    assert!(o.status.success(), "{err}");
    let g = grew(&err, "link library text");
    assert!(g < 40.0, "kvstore: the library text grew by {g} MiB, the gate is under 40:\n{err}");
}
