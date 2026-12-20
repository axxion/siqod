//! 9.341: the corpus of trap and scope programs, run on every backend, with the disagreements pinned.
//!
//! `compiler/tests/traps/*.sq` is one small program per row of the probe table of 9.288 and 9.341 (a trap in a spawned task
//! while a sibling sleeps or reads a `Shared`, in a joined and in an unjoined task, nested scopes, `par_map`, `task.start`, a
//! server handler, a stack overflow, ...). Each runs on the interpreter (`siq run`), natively with one thread and with
//! `SIQ_THREADS=4` (the host's own: Windows, Linux, macOS), and as a `wasm` module under node's `wasi` (skipped without node).
//! What is compared is the oracle: the exit status, the first `error` line of standard error and standard output (traces
//! differ by design: native has `at file:line` and stops at the closure; the interpreter shows the spawner chain), and, as
//! the number of `error: ` reports, what a threaded run does to the stderr.
//!
//! `compiler/tests/traps/expected.txt` has one block per program: a row per backend with the value it has TODAY, and a line
//! `differs` where the backends do not agree on the oracle. The test fails when a row changes without the file changing, so a
//! later item flips its rows on purpose: read the difference, then `SIQ_BLESS=1 cargo test --release --test traps` writes the
//! file from the compiler under test. A threaded row (`native4`) depends on which thread ran first, so its output is not
//! compared (`*`) and, where several workers trap together, its first error line (which trap came first) is `*`; its number of reports is compared: one.
//!
//! `trap_placement_generator` is the small fuzz place: a program of ten scope shapes, run with a shape, a number of
//! checkpoints and the checkpoint that traps, for `SIQ_TRAPS_N` variants (200) from `SIQ_TRAPS_SEED`; the seed and the
//! variant are in every failure.

mod common;

use std::fmt::Write as _;
use std::path::PathBuf;
use std::process::{Command, Stdio};

/// What one backend did with one program.
#[derive(Clone, PartialEq, Debug)]
struct Seen {
    status: i32,
    reports: usize,
    error: String,
    out: String,
}

const BACKENDS: [&str; 4] = ["interp", "native", "native4", "wasm"];

fn dir() -> PathBuf {
    common::root().join("compiler/tests/traps")
}

fn escape(s: &str) -> String {
    s.replace('\\', "\\\\").replace('\n', "\\n")
}

/// The first line of standard error that is an error report (or a diagnostic of the compiler), without `error: `.
fn first_error(stderr: &str) -> String {
    match stderr.lines().find(|l| l.starts_with("error")) {
        Some(l) => l.strip_prefix("error: ").unwrap_or(l).to_string(),
        None => String::new(),
    }
}

fn seen(o: &common::Out) -> Seen {
    Seen { status: o.status, reports: o.stderr.matches("error: ").count(), error: first_error(&o.stderr), out: o.stdout.clone() }
}

/// The command run to the end (a hang is a finding: the status is `common::TIMED_OUT`), with no standard input.
fn limited(mut cmd: Command) -> common::Out {
    cmd.stdin(Stdio::null());
    common::run_limited(cmd, 180)
}

/// A WASI runtime for `wasm` rows: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn wasm_runtime() -> Option<Vec<String>> {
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

/// The programs of the corpus, by name (the file name without `.sq`).
fn programs() -> Vec<String> {
    let mut v: Vec<String> = std::fs::read_dir(dir())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().to_str().and_then(|n| n.strip_suffix(".sq")).map(String::from))
        .collect();
    v.sort();
    v
}

/// A program built for the host (the compile error of a program that does not build is what it "saw").
fn build(dir: &std::path::Path, name: &str, flags: &[&str], out: &str) -> Result<PathBuf, Seen> {
    let exe = dir.join(out);
    let mut args = vec!["build".to_string(), format!("{name}.sq"), "-o".to_string(), exe.to_string_lossy().into_owned()];
    args.extend(flags.iter().map(|s| s.to_string()));
    let o = common::siq_in(dir, &args.iter().map(String::as_str).collect::<Vec<_>>());
    if o.status == 0 { Ok(exe) } else { Err(seen(&o)) }
}

/// What the wasm row saw. The module cannot catch the engine's stack trap: the host maps it. `wasm_node.mjs` (and the page of `--web`)
/// answer a runaway recursion with the runtime's own words and status 101; the `wasmtime` command line has no hook, so it ends the
/// process with its own report (`wasm trap: call stack exhausted`, status 134), which is read here as the same stack overflow. Only that
/// one trap is read so; any other engine trap stays what the engine said.
fn wasm_seen(runtime: &str, mut o: common::Out) -> Seen {
    let wasmtime = std::path::Path::new(runtime).file_stem().is_some_and(|s| s == "wasmtime");
    if wasmtime && o.status == 134 && o.stderr.contains("wasm trap: call stack exhausted") {
        o.status = 101;
        o.stderr = "error: stack overflow: recursion too deep
".to_string();
    }
    seen(&o)
}

/// All backends on one program: `None` for a backend that cannot run here.
fn run_all(name: &str, wasm: &Option<Vec<String>>) -> Vec<Option<Seen>> {
    let scratch = common::scratch(&format!("traps-{name}"));
    std::fs::copy(dir().join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
    let file = format!("{name}.sq");
    let mut rows = Vec::new();
    let mut run = Command::new(common::siq());
    run.current_dir(&scratch).args(["run", &file]);
    rows.push(Some(seen(&limited(run))));
    let ext = if cfg!(windows) { "exe" } else { "bin" };
    match build(&scratch, name, &[], &format!("{name}.{ext}")) {
        Ok(exe) => {
            for threads in ["1", "4"] {
                let mut c = Command::new(&exe);
                c.env("SIQ_THREADS", threads);
                rows.push(Some(seen(&limited(c))));
            }
        }
        Err(s) => {
            rows.push(Some(s.clone()));
            rows.push(Some(s));
        }
    }
    match wasm {
        None => rows.push(None),
        Some(cmd) => match build(&scratch, name, &["--target", "wasm"], &format!("{name}.wasm")) {
            Ok(m) => {
                let mut c = Command::new(&cmd[0]);
                c.args(&cmd[1..]).arg(&m);
                rows.push(Some(wasm_seen(&cmd[0], limited(c))));
            }
            Err(s) => rows.push(Some(s)),
        },
    }
    rows
}

/// Programs in which several threads trap together (the workers of a `par_map` or `parallel_for`, two children): which trap
/// is the first one, and so the first error line, is not the same from run to run; the report is one whole report (9.343).
const REPORTS_VARY: &[&str] = &["p03_par_map_many", "p09_two_children_trap", "q06_parallel_for"];

/// What a threaded run (`native4`) gives is the status and the first error line: the output depends on which thread runs
/// first (a sibling that wakes at the instant of the trap may print one more line), so it is not compared (`*`); nor is the
/// first error line where several threads trap together (the first one is not the same each time). The number of reports is.
fn mask(name: &str, backend: &str, s: &Seen) -> Seen {
    if backend != "native4" {
        return s.clone();
    }
    let mut m = Seen { out: "*".into(), ..s.clone() };
    if REPORTS_VARY.contains(&name) {
        m.error = "*".into();
    }
    m
}

fn row(backend: &str, s: &Seen) -> String {
    let reports = s.reports.to_string();
    format!("  {backend}\t{}\t{reports}\t{}\t{}\n", s.status, escape(&s.error), escape(&s.out))
}

/// Whether the rows agree on the oracle: the status, the first error line and the output (a threaded run's output is
/// not compared, and its first error line only where the row does not vary).
fn agree(rows: &[(&str, Seen)]) -> bool {
    let mut it = rows.iter().filter(|(b, _)| *b != "native4");
    let Some((_, first)) = it.next() else { return true };
    let same = it.all(|(_, s)| (s.status, &s.error, &s.out) == (first.status, &first.error, &first.out));
    let threaded = rows.iter().filter(|(b, _)| *b == "native4").all(|(_, s)| s.status == first.status && (s.error == first.error || s.error == "*"));
    same && threaded
}

fn render(name: &str, rows: &[Option<Seen>]) -> String {
    let mut t = format!("{name}\n");
    let mut shown = Vec::new();
    for (b, r) in BACKENDS.iter().zip(rows) {
        if let Some(s) = r {
            let s = mask(name, b, s);
            t.push_str(&row(b, &s));
            shown.push((*b, s));
        }
    }
    if !agree(&shown) {
        t.push_str("  differs\n");
    }
    t
}

/// The file `expected.txt` as the compiler under test would write it (backends that cannot run here are left out).
fn actual() -> (String, bool) {
    let wasm = wasm_runtime();
    let names = programs();
    let all = common::parallel(&names, |n| run_all(n, &wasm));
    let mut t = String::from(
        "# The corpus of 9.341: what each backend does TODAY with each program of this directory. One block per program, a row per backend:\n# backend, exit status, number of `error: ` reports on standard error, the first error line, standard output (\\n escaped).\n# `differs` marks a program whose backends do not agree on status, first error line and output (a native4 row, with SIQ_THREADS=4,\n# gives the status and the first error line only: `*` is what is not compared, `?` a number of reports that varies from run to run).\n# Change it with SIQ_BLESS=1 after reading the difference.\n",
    );
    for (n, rows) in names.iter().zip(&all) {
        t.push_str(&render(n, rows));
    }
    (t, wasm.is_some())
}

/// Only the blocks of the backends that ran here (a host without node has no `wasm` rows to compare).
fn without_wasm(t: &str) -> String {
    t.lines().filter(|l| !l.starts_with("  wasm\t")).map(|l| format!("{l}\n")).collect()
}

#[test]
fn the_corpus_has_the_pinned_rows() {
    let (now, with_wasm) = actual();
    let path = dir().join("expected.txt");
    if std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty()) {
        assert!(with_wasm, "no WASI runtime: the wasm rows cannot be written");
        std::fs::write(&path, &now).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    let (a, w) = if with_wasm { (now, want) } else { (without_wasm(&now), without_wasm(&want)) };
    if a != w {
        let mut diff = String::new();
        let (al, wl): (Vec<&str>, Vec<&str>) = (a.lines().collect(), w.lines().collect());
        // Row by row where the files have the same lines (the usual change), else the lines that only one has.
        let mut program = "";
        if al.len() == wl.len() {
            for (x, y) in al.iter().zip(&wl) {
                if !x.starts_with("  ") {
                    program = x;
                }
                if x != y {
                    let _ = writeln!(diff, "{program}\n-{y}\n+{x}");
                }
            }
        } else {
            for l in &wl {
                if !al.contains(l) {
                    let _ = writeln!(diff, "- {l}");
                }
            }
            for l in &al {
                if !wl.contains(l) {
                    let _ = writeln!(diff, "+ {l}");
                }
            }
        }
        panic!("the rows of the corpus changed (- expected, + now); read them, then SIQ_BLESS=1:\n{diff}");
    }
}

/// What the generator does not hold a backend to TODAY, as `(backend, shape, property)`: the disagreements of the corpus,
/// in the places the generator reaches. `after` is output after the line `TRAP` (the program went on, as the interpreter
/// did until 9.342); `message` is a first error line that is not the trap's (`deadlock: ..`); `reports` is more than
/// one report on standard error (threads, until 9.343). A row that no longer disagrees is removed from this list with the
/// change that fixed it, so the generator holds it from then on.
const KNOWN_TODAY: &[(&str, u32, &str)] = &[];

fn known(backend: &str, shape: u32, what: &str) -> bool {
    KNOWN_TODAY.contains(&(backend, shape, what))
}

/// One variant of the generator: the shape of the scopes, the checkpoints of each task and the one that traps.
#[derive(Clone, Copy, Debug)]
struct Variant {
    shape: u32,
    n: u32,
    k: u32,
}

/// A small generator (splitmix64): the same seed, the same variants, on every host.
fn variants(seed: u64, count: usize) -> Vec<Variant> {
    let mut x = seed;
    let mut next = move || {
        x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = x;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    };
    (0..count)
        .map(|i| {
            // The first ten variants take each shape once; the rest are drawn.
            let shape = if i < 10 { i as u32 } else { (next() % 10) as u32 };
            let n = 2 + (next() % 5) as u32;
            let k = (next() % n as u64) as u32;
            Variant { shape, n, k }
        })
        .collect()
}

/// The checks on what a backend did with a variant: status 101, the first error line the trap's, nothing after `TRAP`, and one
/// report. A failure names the backend, the variant and what was seen.
fn check_variant(backend: &str, v: Variant, s: &Seen) -> Vec<String> {
    let mut bad = Vec::new();
    if s.status != 101 {
        bad.push(format!("status {} (not 101)", s.status));
    }
    let want = format!("index {} out of bounds for length 3", 3 + v.k);
    if s.error != want && !known(backend, v.shape, "message") {
        bad.push(format!("first error line `{}` (not `{want}`)", s.error));
    }
    // Several threads print in no fixed order: only a run on one thread has a last line.
    if backend != "native4" && !known(backend, v.shape, "after") && !s.out.ends_with("TRAP\n") {
        bad.push(format!("output after TRAP: {}", escape(s.out.rsplit("TRAP\n").next().unwrap_or(""))));
    }
    if s.reports != 1 && !known(backend, v.shape, "reports") {
        bad.push(format!("{} reports on standard error (not 1)", s.reports));
    }
    bad
}

/// The small fuzz place: `gen/place.sq` (ten scope shapes, N checkpoints, the K-th traps) run for `SIQ_TRAPS_N` variants (200)
/// drawn from `SIQ_TRAPS_SEED` (1) on every backend. The seed and the variant are in every failure, and
/// `siq run compiler/tests/traps/gen/place.sq -- SHAPE N K` repeats one.
#[test]
fn trap_placement_generator() {
    let seed: u64 = std::env::var("SIQ_TRAPS_SEED").ok().and_then(|s| s.parse().ok()).unwrap_or(1);
    let count: usize = std::env::var("SIQ_TRAPS_N").ok().and_then(|s| s.parse().ok()).unwrap_or(200);
    let wasm = wasm_runtime();
    let scratch = common::scratch("traps-gen");
    std::fs::copy(dir().join("gen/place.sq"), scratch.join("place.sq")).unwrap();
    let ext = if cfg!(windows) { "exe" } else { "bin" };
    let exe = build(&scratch, "place", &[], &format!("place.{ext}")).unwrap_or_else(|s| panic!("place.sq does not build: {s:?}"));
    let module = wasm.as_ref().map(|_| build(&scratch, "place", &["--target", "wasm"], "place.wasm").unwrap_or_else(|s| panic!("place.sq does not build for wasm: {s:?}")));
    let all = variants(seed, count);
    let results = common::parallel(&all, |v| {
        let a = [v.shape.to_string(), v.n.to_string(), v.k.to_string()];
        let mut rows: Vec<(&str, Seen)> = Vec::new();
        let mut run = Command::new(common::siq());
        run.current_dir(&scratch).args(["run", "place.sq", "--"]).args(&a);
        rows.push(("interp", seen(&limited(run))));
        for (name, threads) in [("native", "1"), ("native4", "4")] {
            let mut c = Command::new(&exe);
            c.args(&a).env("SIQ_THREADS", threads);
            rows.push((name, seen(&limited(c))));
        }
        if let (Some(cmd), Some(m)) = (&wasm, &module) {
            let mut c = Command::new(&cmd[0]);
            c.args(&cmd[1..]).arg(m).args(&a);
            rows.push(("wasm", seen(&limited(c))));
        }
        rows
    });
    let mut failures = Vec::new();
    for (i, (v, rows)) in all.iter().zip(&results).enumerate() {
        for (backend, s) in rows {
            let bad = check_variant(backend, *v, s);
            if !bad.is_empty() {
                failures.push(format!("seed {seed} variant {i} {v:?} on {backend}: {}", bad.join("; ")));
            }
        }
    }
    assert!(failures.is_empty(), "{} of {} runs break the oracle (SIQ_TRAPS_SEED={seed}):\n{}", failures.len(), all.len() * BACKENDS.len(), failures.join("\n"));
}

/// The programs of the corpus that trap in no row, built with `--check-leaks` (a cancelled task that holds lists, nested
/// scopes with a channel, a `Shared` value and a `par_map`): they end with status 0, and nothing on standard error.
#[test]
fn programs_without_a_trap_leak_nothing() {
    let scratch = common::scratch("traps-leaks");
    for name in ["q03_cancel_clean", "q07_clean_scopes"] {
        std::fs::copy(dir().join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
        let ext = if cfg!(windows) { "exe" } else { "bin" };
        let exe = build(&scratch, name, &["--check-leaks"], &format!("{name}.{ext}")).unwrap_or_else(|s| panic!("{name} does not build: {s:?}"));
        for threads in ["1", "4"] {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = limited(c);
            assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{name} with SIQ_THREADS={threads}: {}", o.stdout);
        }
    }
}

/// Whether standard error is one whole report: `error: ` once, at the start of the first line, a message that is whole (an
/// index out of range or a division by zero, the traps these programs have), and every other line a line of the trace.
fn one_whole_report(stderr: &str) -> Result<(), String> {
    let mut lines = stderr.lines();
    let head = lines.next().unwrap_or("");
    let whole = |m: &str| {
        m == "division by zero"
            || m.strip_prefix("index ").and_then(|r| r.split_once(" out of bounds for length ")).is_some_and(|(i, n)| i.parse::<i64>().is_ok() && n.parse::<u64>().is_ok())
    };
    if !head.strip_prefix("error: ").is_some_and(whole) || stderr.matches("error: ").count() != 1 {
        return Err(format!("not one whole report: {stderr:?}"));
    }
    match lines.find(|l| !l.starts_with("  in ")) {
        Some(l) => Err(format!("a line that is not of the trace: {l:?} in {stderr:?}")),
        None => Ok(()),
    }
}

/// 9.343: with several threads that trap together (`par_map`, `parallel_for`, two children, on a pool of 4 threads) the
/// first trap wins: `SIQ_TRAPS_RUNS` (200) runs of each, and standard error is one whole report every time, the status 101.
#[test]
fn threads_that_trap_together_write_one_whole_report() {
    let runs: usize = std::env::var("SIQ_TRAPS_RUNS").ok().and_then(|s| s.parse().ok()).unwrap_or(200);
    let scratch = common::scratch("traps-one");
    let ext = if cfg!(windows) { "exe" } else { "bin" };
    let mut bad = Vec::new();
    for name in REPORTS_VARY {
        std::fs::copy(dir().join(format!("{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
        let exe = build(&scratch, name, &[], &format!("{name}.{ext}")).unwrap_or_else(|s| panic!("{name} does not build: {s:?}"));
        let all: Vec<usize> = (0..runs).collect();
        let seen_all = common::parallel(&all, |_| {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", "4");
            limited(c)
        });
        for (i, o) in seen_all.iter().enumerate() {
            if o.status != 101 {
                bad.push(format!("{name} run {i}: status {}", o.status));
            } else if let Err(e) = one_whole_report(&o.stderr) {
                bad.push(format!("{name} run {i}: {e}"));
            }
        }
    }
    assert!(bad.is_empty(), "{} runs without one whole report:\n{}", bad.len(), bad.iter().take(10).cloned().collect::<Vec<_>>().join("\n"));
}

/// The output of `siq test` (`--sim`) with the timings taken out: `ok ... (15 us)` is `ok ...`.
fn test_output(flags: &[&str]) -> (i32, String) {
    let scratch = common::scratch("traps-tests");
    std::fs::copy(dir().join("tests/p23_test_blocks.sq"), scratch.join("p23_test_blocks.sq")).unwrap();
    let mut args = vec!["test", "p23_test_blocks.sq"];
    args.extend_from_slice(flags);
    let o = common::siq_in(&scratch, &args);
    let text: String = o.stdout.lines().map(|l| format!("{}\n", if l.starts_with("ok ") { l.rsplit_once(" (").map_or(l, |(a, _)| a) } else { l })).collect();
    (o.status, text)
}

/// `test` blocks (the 23rd probe): a trap, in the test or in a task it spawned, fails that test and the next one runs; under
/// `--sim` the failure names the seed that repeats it. 9.342 kept all of it and dropped the line of the sibling that went on.
#[test]
fn a_trapping_test_fails_and_the_next_one_runs() {
    let (status, text) = test_output(&[]);
    assert_eq!(status, 1);
    let want = "FAIL  p23_test_blocks.sq \"trap in spawned task, sibling continues\": index 7 out of bounds for length 3\n  at p23_test_blocks.sq:5:6 (in boom)\nok    p23_test_blocks.sq \"second test still runs\"\nFAIL  p23_test_blocks.sq \"trap in plain test\": index 5 out of bounds for length 3\n  at p23_test_blocks.sq:5:6 (in boom)\n  output:\n    plain trap\nok    p23_test_blocks.sq \"third test after plain trap\"\n\n2 passed, 2 failed\n";
    assert_eq!(text, want);
    let (_, sim) = test_output(&["--sim"]);
    assert!(sim.contains("simulated with seed 1: run it again with `siq test --sim --seed 1`"), "{sim}");
    assert!(sim.contains("ok    p23_test_blocks.sq \"second test still runs\"") && sim.contains("ok    p23_test_blocks.sq \"third test after plain trap\""), "{sim}");
    assert!(sim.ends_with("2 passed, 2 failed\n"), "{sim}");
}

/// `siq ARGS` on `tests/NAME.sq` of the corpus, in a scratch directory.
fn corpus_test_run(name: &str, args: &[&str]) -> common::Out {
    let scratch = common::scratch("traps-sup");
    std::fs::copy(dir().join(format!("tests/{name}.sq")), scratch.join(format!("{name}.sq"))).unwrap();
    let file = format!("{name}.sq");
    let mut all = vec!["test", file.as_str()];
    all.extend_from_slice(args);
    common::siq_in(&scratch, &all)
}

/// 9.346: a failure as a value, under `siq test` and under `--sim` with 100 seeds that reorder the tasks (the default number): every test passes, the trace
/// hash is the same twice (`--verify` runs each seed twice and the two must agree), and a second run of the whole thing prints the same traces.
#[test]
fn supervised_failures_are_values_under_the_simulation() {
    let plain = corpus_test_run("s10_supervise_sim", &[]);
    assert_eq!(plain.status, 0, "{}{}", plain.stdout, plain.stderr);
    assert!(plain.stdout.contains("4 passed, 0 failed"), "{}", plain.stdout);
    let hashes = |o: &common::Out| -> Vec<String> { o.stdout.lines().filter_map(|l| l.split("trace ").nth(1)).map(|h| h.trim_end_matches(')').to_string()).collect() };
    let first = corpus_test_run("s10_supervise_sim", &["--sim", "--verify"]);
    assert_eq!(first.status, 0, "{}{}", first.stdout, first.stderr);
    assert!(first.stdout.contains("100 seeds") && first.stdout.contains("4 passed, 0 failed"), "{}", first.stdout);
    let second = corpus_test_run("s10_supervise_sim", &["--sim", "--verify"]);
    assert_eq!(hashes(&first).len(), 4, "{}", first.stdout);
    assert_eq!(hashes(&first), hashes(&second), "the same seeds, the same traces");
    // One seed alone repeats too.
    let a = corpus_test_run("s10_supervise_sim", &["--sim", "--seed", "7"]);
    let b = corpus_test_run("s10_supervise_sim", &["--sim", "--seed", "7"]);
    assert_eq!(a.status, 0, "{}{}", a.stdout, a.stderr);
    assert_eq!(hashes(&a), hashes(&b));
}

/// 9.346: a native, freestanding or wasm build of a program that keeps a failure as a value is refused with `E0526` and a fix text, and `siq check`
/// accepts it (it runs on the interpreter); 9.349: the same trap-ending rows are unchanged without `supervise`.
#[test]
fn a_native_build_refuses_supervision_with_a_code() {
    let scratch = common::scratch("traps-refuse");
    std::fs::copy(dir().join("s01_supervise_sibling_finishes.sq"), scratch.join("s01.sq")).unwrap();
    let ok = common::siq_in(&scratch, &["check", "s01.sq"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    for target in ["windows", "linux", "freestanding", "wasm"] {
        let o = common::siq_in(&scratch, &["build", "s01.sq", "--target", target, "-o", "s01.out"]);
        assert_eq!(o.status, 1, "{target}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("error[E0526]") && o.stderr.contains("siq explain E0526"), "{target}: {}", o.stderr);
        assert!(o.stderr.contains("`task.scope`"), "the fix is named: {}", o.stderr);
    }
    let explain = common::siq_in(&scratch, &["explain", "E0526"]);
    assert_eq!(explain.status, 0);
    assert!(explain.stdout.contains("interpreter"), "{}", explain.stdout);
}

/// One request over a plain socket: what the server sent before it closed the connection (or reset it). A server that
/// says nothing and keeps the connection open fails the test at the read limit.
fn http_get(port: u16, path: &str) -> std::io::Result<Vec<u8>> {
    use std::io::{ErrorKind, Read, Write};
    let mut s = std::net::TcpStream::connect(("127.0.0.1", port))?;
    s.set_read_timeout(Some(std::time::Duration::from_secs(20)))?;
    s.write_all(format!("GET {path} HTTP/1.1\r\nHost: x\r\nConnection: close\r\n\r\n").as_bytes())?;
    let mut all = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match s.read(&mut chunk) {
            Ok(0) => return Ok(all),
            Ok(n) => all.extend_from_slice(&chunk[..n]),
            Err(e) if matches!(e.kind(), ErrorKind::ConnectionReset | ErrorKind::ConnectionAborted | ErrorKind::BrokenPipe) => return Ok(all),
            Err(e) => return Err(e),
        }
    }
}

/// The whole chain for the server row (the 21st and 22nd probes), with the server in a process of its own: a request whose
/// handler traps ends the process with status 101 and the trap's first error line, and its client sees the connection close
/// and no answer (not a status line after a wait for a limit); the one before it was answered, and no later one is.
fn server_in_a_process(mut server: Command) {
    use std::io::Read;
    let port = {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        l.local_addr().unwrap().port()
    };
    let mut child = server.arg(port.to_string()).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let start = std::time::Instant::now();
    let first = loop {
        match http_get(port, "/ok") {
            Ok(b) => break b,
            Err(_) if start.elapsed().as_secs() < 90 => std::thread::sleep(std::time::Duration::from_millis(100)),
            Err(e) => {
                let _ = child.kill();
                panic!("the server never answered: {e}");
            }
        }
    };
    let first = String::from_utf8_lossy(&first).into_owned();
    let boom = http_get(port, "/boom");
    let waited = start.elapsed();
    let mut status = None;
    for _ in 0..200 {
        if let Some(s) = child.try_wait().unwrap() {
            status = Some(s.code());
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if status.is_none() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let mut stderr = String::new();
    let _ = child.stderr.take().unwrap().read_to_string(&mut stderr);
    assert!(first.starts_with("HTTP/1.1 200") && first.ends_with("fine /ok"), "the request before: {first}");
    let boom = boom.unwrap_or_else(|e| panic!("the request that traps got no close after {waited:?}: {e}"));
    assert!(boom.is_empty(), "the request that traps was answered: {}", String::from_utf8_lossy(&boom));
    assert_eq!(status, Some(Some(101)), "the process must end with status 101: {stderr}");
    assert_eq!(first_error(&stderr), "index 9 out of bounds for length 3");
    assert!(http_get(port, "/ok").is_err(), "no later request is served");
}

#[test]
fn a_handler_that_traps_ends_the_server_process_on_the_interpreter() {
    let scratch = common::scratch("traps-srv-i");
    std::fs::copy(dir().join("tests/p22_server_process.sq"), scratch.join("p22_server_process.sq")).unwrap();
    let mut c = Command::new(common::siq());
    c.current_dir(&scratch).args(["run", "p22_server_process.sq", "--"]);
    server_in_a_process(c);
}

#[test]
fn a_handler_that_traps_ends_the_server_process_natively() {
    let scratch = common::scratch("traps-srv-n");
    std::fs::copy(dir().join("tests/p22_server_process.sq"), scratch.join("p22_server_process.sq")).unwrap();
    let ext = if cfg!(windows) { "exe" } else { "bin" };
    let exe = build(&scratch, "p22_server_process", &[], &format!("p22.{ext}")).unwrap_or_else(|s| panic!("does not build: {s:?}"));
    server_in_a_process(Command::new(exe));
}
