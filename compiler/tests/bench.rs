//! 6.10d: `bench "name" { ... }` blocks and `siq bench`: the block is checked like a `test`, `siq test` leaves it alone and lists it, `siq bench`
//! builds the program natively and prints the median, the minimum, the 95th percentile and the deviation of the time of one iteration and the
//! allocations and bytes of one, `--save` and `--compare` tell a slowdown from noise, and `black_box` keeps a computation from being removed.
//! The timings are of a machine that runs other tests: the checks have wide margins.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use common::json::{self, Value};

fn json_of(out: &common::Out) -> Value {
    json::parse(out.stdout.trim()).unwrap_or_else(|| panic!("not JSON:\n{}\n{}", out.stdout, out.stderr))
}

fn num(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Num(x)) => *x,
        other => panic!("{key}: {other:?} in {v:?}"),
    }
}

fn bench_named<'a>(doc: &'a Value, name: &str) -> &'a Value {
    doc.get("benches").and_then(|b| b.as_array()).unwrap().iter().find(|b| b.get("name").and_then(|n| n.as_str()) == Some(name)).unwrap_or_else(|| panic!("no bench {name} in {doc:?}"))
}

const LOOPS: &str = r#"fn sum_to(n: Int) -> Int {
    var s = 0
    for i in 0..n {
        s += i * i % 7
    }
    s
}

fn make(n: Int) -> List[Int] {
    var xs: List[Int] = []
    for i in 0..n {
        xs.push(i)
    }
    xs
}

fn main() {
    print("main is not run by siq bench")
}

bench "sum 1000" {
    bench.black_box(sum_to(bench.black_box(SIZE)))
}

bench "make 100" {
    bench.black_box(make(100))
}

test "a test beside the benchmarks" {
    assert sum_to(10) == 19
}
"#;

fn loops(size: u32) -> String {
    LOOPS.replace("SIZE", &size.to_string())
}

/// The time of one iteration of the benchmark `name` in the document `siq bench --json` prints, in nanoseconds.
fn median_of(doc: &Value, name: &str) -> f64 {
    num(bench_named(doc, name), "median_ns")
}

#[test]
fn a_bench_of_a_known_loop_matches_the_same_loop_timed_directly() {
    // The same loop, timed by a program of its own: the time of `sum_to(1000)` over many calls.
    let direct_src = r#"use std.time

fn sum_to(n: Int) -> Int {
    var s = 0
    for i in 0..n {
        s += i * i % 7
    }
    s
}

fn main() {
    // The fastest of 200 chunks of 2000 calls: a stall of the machine (other tests, a descheduled thread) spoils the chunks it falls
    // in, not the fastest one.
    var total = 0
    var best = 1000000000000
    for _c in 0..200 {
        let t0 = time.now()
        for k in 0..2000 {
            total += sum_to(1000 + k % 2)
        }
        let ns = time.elapsed(t0).nanos()
        if ns < best {
            best = ns
        }
    }
    print("{best / 2000} {total}")
}
"#;
    let exe = common::build_exe("direct_loop", direct_src, &[]).unwrap();
    let mut best_direct = f64::MAX;
    for _ in 0..3 {
        let o = common::run_exe(&exe, &[]);
        let text = String::from_utf8_lossy(&o.stdout).to_string();
        let ns: f64 = text.split_whitespace().next().unwrap().parse().unwrap();
        best_direct = best_direct.min(ns);
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let dir = common::program("bench_loop.sq", &loops(1000));
    let mut best_bench = f64::MAX;
    for _ in 0..3 {
        let o = common::siq_in(&dir, &["bench", "bench_loop.sq", "--json", "--millis", "150", "--filter", "sum 1000"]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        let doc = json_of(&o);
        let b = bench_named(&doc, "sum 1000");
        assert!(num(b, "samples") >= 10.0 && num(b, "iters") >= 1.0, "{b:?}");
        let (min, med, p95) = (num(b, "min_ns"), num(b, "median_ns"), num(b, "p95_ns"));
        assert!(min <= med && med <= p95 && num(b, "mad_ns") >= 0.0, "{b:?}");
        // The fastest sample is what a stall of the machine does not touch (the median of a run in which a stall fell in most of the
        // short samples would): it is the one compared with the fastest chunk of the direct timing.
        best_bench = best_bench.min(min);
    }
    let _ = std::fs::remove_dir_all(&dir);
    let ratio = best_bench / best_direct;
    assert!(ratio > 0.5 && ratio < 2.0,"bench {best_bench:.1} ns/op, timed directly {best_direct:.1} ns/op: ratio {ratio:.2}");
}

#[test]
fn compare_tells_a_deliberate_slowdown_from_the_same_program() {
    // The machine runs other tests, so its speed changes from one run to the next by a factor of two or three: the slowdown is a loop eight
    // times as long, which no load hides; a program against its own baseline is only checked to say something.
    let dir = common::program("bench_compare.sq", &loops(1000));
    let o = common::siq_in(&dir, &["bench", "bench_compare.sq", "--save", "before", "--filter", "sum", "--millis", "150"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("saved") && dir.join("target/bench/before.json").exists(), "{}", o.stdout);
    let o = common::siq_in(&dir, &["bench", "bench_compare.sq", "--compare", "before", "--json", "--filter", "sum", "--millis", "150"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let again = bench_named(&doc, "sum 1000");
    assert!(["same", "regression", "improvement"].contains(&again.get("verdict").and_then(|v| v.as_str()).unwrap()), "{again:?}");
    assert!(num(again, "baseline_ns") > 0.0, "{again:?}");
    // A loop eight times as long: a regression the intervals tell, with a change of hundreds of percent.
    std::fs::write(dir.join("bench_compare.sq"), loops(8000)).unwrap();
    let o = common::siq_in(&dir, &["bench", "bench_compare.sq", "--compare", "before", "--json", "--filter", "sum", "--millis", "150"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let slow = bench_named(&doc, "sum 1000");
    assert_eq!(slow.get("verdict").and_then(|v| v.as_str()), Some("regression"), "{slow:?}");
    assert!(num(slow, "change_pct") > 200.0, "{slow:?}");
    assert_eq!(num(&doc, "regressions"), 1.0, "{doc:?}");
    // `--fail` makes it the status; the text form says it too.
    let o = common::siq_in(&dir, &["bench", "bench_compare.sq", "--compare", "before", "--fail", "--filter", "sum", "--millis", "150"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("regression") && o.stdout.contains("1 regressions against before"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn allocations_and_bytes_per_operation_are_counted() {
    let dir = common::program("bench_alloc.sq", &loops(100));
    let o = common::siq_in(&dir, &["bench", "bench_alloc.sq", "--json", "--millis", "100"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let make = bench_named(&doc, "make 100");
    // A list grown by `push` from empty to 100: 6 allocations of doubling sizes (9.15: `[]` is one static empty list that allocates
    // nothing, so the first block is the one the first `push` makes; it was 7 before, with an allocation for the empty list).
    assert!((num(make, "allocs_per_op") - 6.0).abs() < 0.5, "{make:?}");
    assert!(num(make, "bytes_per_op") > 1000.0, "{make:?}");
    let sum = bench_named(&doc, "sum 1000");
    assert!(num(sum, "allocs_per_op") < 0.5, "{sum:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn black_box_keeps_a_computation_from_being_removed() {
    let src = r#"fn sum_to(n: Int) -> Int {
    var s = 0
    for i in 0..n {
        s += i * i % 7
    }
    s
}

bench "dropped" {
    sum_to(5000)
}

bench "kept" {
    bench.black_box(sum_to(bench.black_box(5000)))
}
"#;
    let dir = common::program("bench_box.sq", src);
    let o = common::siq_in(&dir, &["bench", "bench_box.sq", "--json", "--millis", "100"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let dropped = median_of(&doc, "dropped");
    let kept = median_of(&doc, "kept");
    assert!(kept > 20.0 * dropped.max(0.1), "dropped {dropped} ns, kept {kept} ns");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn siq_test_lists_but_does_not_run_benchmarks_and_siq_bench_filters_and_lists() {
    let dir = common::program("bench_list.sq", &loops(10));
    let o = common::siq_in(&dir, &["test", "bench_list.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"a test beside the benchmarks\"") && !o.stdout.contains("sum 1000") && o.stdout.ends_with("1 passed, 0 failed\n"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["test", "bench_list.sq", "--list"]);
    assert!(o.stdout.contains("bench \"sum 1000\"") && o.stdout.contains("bench \"make 100\"") && o.stdout.contains("test \"a test beside"), "{}", o.stdout);
    // `bench --list` names what would run; a filter keeps some.
    let o = common::siq_in(&dir, &["bench", "bench_list.sq", "--list", "--filter", "make"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "make 100\n"), "{}", o.stderr);
    let o = common::siq_in(&dir, &["bench", "bench_list.sq", "--filter", "no such bench"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("ns/op"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_bench_body_is_checked_like_a_test_in_every_kind_of_file() {
    // A single file, and a package whose bench is in a module that `main` does not import.
    let bad = "bench \"x\" {\n    nosuchname(3)\n}\nfn main() {\n}\n";
    let dir = common::program("bench_bad.sq", bad);
    let o = common::siq_in(&dir, &["check", "bench_bad.sq"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("E0200") && o.stderr.contains("nosuchname"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
    let pkg = common::scratch("bench_pkg");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"benchpkg\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "fn main() {\n    print(\"hi\")\n}\n").unwrap();
    std::fs::write(pkg.join("src/speed.sq"), "pub fn double(x: Int) -> Int {\n    x * 2\n}\n\nbench \"double\" {\n    bench.black_box(double(bench.black_box(21)))\n}\n").unwrap();
    let o = common::siq_in(&pkg, &["bench", "--json", "--millis", "50"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    assert!(median_of(&doc, "double") >= 0.0);
    // The baseline of a package is under its own `target/bench`.
    let o = common::siq_in(&pkg, &["bench", "--save", "one", "--millis", "50"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(pkg.join("target/bench/one.json").exists());
    let _ = std::fs::remove_dir_all(&pkg);
}

/// 7.28: operations on a big text allocate a small multiple of its size. `"a".repeat(n)` once built a list of `n` parts (16 bytes each, 16 times the
/// text) and `upper` and `replace` a part for every letter or match; the bound counts the bytes the allocator was asked for (the peak is the
/// system's to measure, and differs per target). Each body builds its own 8 MB text, which is counted too.
#[test]
fn operations_on_a_big_text_allocate_a_small_multiple_of_its_size() {
    let src = r#"fn main() {
    print("main is not run by siq bench")
}

bench "repeat" {
    bench.black_box("a".repeat(bench.black_box(8000000)).len())
}

bench "repeat then upper" {
    bench.black_box("ab".repeat(bench.black_box(4000000)).upper().len())
}

bench "repeat then replace each y" {
    let line = "x".repeat(999) + "y"
    bench.black_box(line.repeat(bench.black_box(8000)).replace("y", "zz").len())
}

bench "repeat then join of two" {
    let s = "ab".repeat(bench.black_box(4000000))
    bench.black_box((s + s).len())
}
"#;
    let dir = common::program("bench_bigstr.sq", src);
    let o = common::siq_in(&dir, &["bench", "bench_bigstr.sq", "--json", "--millis", "100"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let size = 8_000_000.0;
    // Limits in multiples of the 8 MB text (measured 1.2, 3.1, 5.1 and 3.1 times; `repeat` took 17.8 times before, `upper` a part for each letter). A replace with a match every other byte still
    // allocates a part for each: bounded in memory (chunks), not in allocations.
    for (name, limit) in [("repeat", 2.0), ("repeat then upper", 4.5), ("repeat then replace each y", 7.0), ("repeat then join of two", 4.5)] {
        let b = bench_named(&doc, name);
        let times = num(b, "bytes_per_op") / size;
        assert!(times <= limit, "{name}: {times:.1} times the text allocated (limit {limit})");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
/// The `instructions_per_op` of a benchmark of the document, or `None` where the system gives no counter (`null`).
fn instructions_of(doc: &Value, name: &str) -> Option<f64> {
    match bench_named(doc, name).get("instructions_per_op") {
        Some(Value::Num(x)) => Some(*x),
        Some(Value::Null) => None,
        other => panic!("instructions_per_op: {other:?}"),
    }
}

/// 9.65: the processor's counters. Every benchmark has the five fields, `null` where the system gives none (Windows has cycles only, a
/// machine without a counter unit none), and the text line says `counters n/a` then. Where retired instructions exist, two runs of one
/// binary agree within 1 percent while the times of the runs differ, and the count of a loop eight times as long is about eight times
/// as large; a comparison against a baseline goes by instructions (`verdict_by`), whatever the time did.
#[test]
fn counters_are_reported_and_instructions_are_steady_where_the_system_has_them() {
    let dir = common::program("bench_counters.sq", &loops(1000));
    let o = common::siq_in(&dir, &["bench", "bench_counters.sq", "--json", "--millis", "150", "--filter", "sum"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let first = json_of(&o);
    let b = bench_named(&first, "sum 1000");
    for key in ["instructions_per_op", "cycles_per_op", "branch_misses_per_op", "cache_misses_per_op", "ipc"] {
        assert!(matches!(b.get(key), Some(Value::Num(_)) | Some(Value::Null)), "{key} in {b:?}");
    }
    let text = common::siq_in(&dir, &["bench", "bench_counters.sq", "--millis", "100", "--filter", "sum"]);
    assert_eq!(text.status, 0, "{}{}", text.stdout, text.stderr);
    match instructions_of(&first, "sum 1000") {
        None => {
            // Windows gives cycles; a virtual machine without a counter unit gives nothing.
            assert!(text.stdout.contains("counters n/a") || text.stdout.contains("cycles/op"), "{}", text.stdout);
            eprintln!("no retired-instruction counter on this system: the steadiness of the count is not checked");
        }
        Some(a) => {
            assert!(text.stdout.contains("instr/op") && text.stdout.contains("IPC"), "{}", text.stdout);
            // `sum_to(1000)` is a loop of 1000 turns of a handful of instructions.
            assert!(a > 1000.0 && a < 200_000.0, "{a} instructions an iteration");
            let again = json_of(&common::siq_in(&dir, &["bench", "bench_counters.sq", "--json", "--millis", "150", "--filter", "sum"]));
            let b2 = instructions_of(&again, "sum 1000").expect("counters came and went");
            assert!((a - b2).abs() / a < 0.01, "two runs of one binary: {a} and {b2} instructions");
            // Against a baseline of itself: the verdict is by instructions and the code did not change.
            let o = common::siq_in(&dir, &["bench", "bench_counters.sq", "--save", "before", "--filter", "sum", "--millis", "100"]);
            assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
            let o = common::siq_in(&dir, &["bench", "bench_counters.sq", "--compare", "before", "--json", "--filter", "sum", "--millis", "100"]);
            let doc = json_of(&o);
            let same = bench_named(&doc, "sum 1000");
            assert_eq!(same.get("verdict_by").and_then(|v| v.as_str()), Some("instructions"), "{same:?}");
            assert_eq!(same.get("verdict").and_then(|v| v.as_str()), Some("same"), "{same:?}");
            assert!(num(same, "instructions_change_pct").abs() < 1.0, "{same:?}");
            // A loop eight times as long: about eight times the instructions, a regression by them.
            std::fs::write(dir.join("bench_counters.sq"), loops(8000)).unwrap();
            let o = common::siq_in(&dir, &["bench", "bench_counters.sq", "--compare", "before", "--json", "--filter", "sum", "--millis", "100"]);
            let doc = json_of(&o);
            let slow = bench_named(&doc, "sum 1000");
            let ratio = instructions_of(&doc, "sum 1000").unwrap() / a;
            assert!(ratio > 6.0 && ratio < 10.0, "eight times the loop: {ratio} times the instructions");
            assert_eq!(slow.get("verdict").and_then(|v| v.as_str()), Some("regression"), "{slow:?}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// T10-16: a value given to `--filter` reaches the benchmark program as it is, not through a shell line (a quote and `&` in it ran a command of their own).
#[test]
fn a_filter_with_a_quote_and_an_ampersand_runs_no_command() {
    let src = "bench \"sum\" {\n    var s = 0\n    for i in 0..100 {\n        s += i\n    }\n    s\n}\nfn main() {\n    print(\"main\")\n}\n";
    let dir = common::program("bench_inject.sq", src);
    let o = common::siq_in(&dir, &["bench", "bench_inject.sq", "--list", "--filter", "x\" & echo PWNED > pwned.txt & echo \"y"]);
    assert!(!dir.join("pwned.txt").exists(), "a filter ran a shell command:\n{}\n{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
