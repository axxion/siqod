//! 6.10d: `siq profile`: a native program built with a sampling profiler (a poll at function entries and loop heads, a sampler that
//! looks at the stack about once a millisecond, the samples written as the program runs) and the reports made of them: self and total
//! time per function, hot lines, callers and callees, collapsed stacks, a flame graph as SVG, a JSON, the frame times of a program that
//! calls `prof.frame`, a profile of a program that traps, and the threads of a program that has them.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

mod common;

use common::json::{self, Value};

const HOT_COLD: &str = r#"fn hot() -> Int {
    var s = 0
    for i in 0..150000000 {
        s += i % 7
    }
    s
}

fn cold() -> Int {
    var s = 0
    for i in 0..1000 {
        s += i % 3
    }
    s
}

fn main() {
    let a = hot()
    let b = cold()
    print("done {a} {b}")
}
"#;

fn profile(name: &str, src: &str, args: &[&str]) -> (common::Out, std::path::PathBuf) {
    let dir = common::program(name, src);
    let mut all = vec!["profile"];
    all.extend_from_slice(args);
    all.push(name);
    let o = common::siq_in(&dir, &all);
    (o, dir)
}

fn json_of(o: &common::Out) -> Value {
    json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("not JSON:\n{}\n{}", o.stdout, o.stderr))
}

fn num(v: &Value, key: &str) -> f64 {
    match v.get(key) {
        Some(Value::Num(x)) => *x,
        other => panic!("{key}: {other:?} in {v:?}"),
    }
}

fn function<'a>(doc: &'a Value, name: &str) -> Option<&'a Value> {
    doc.get("functions").and_then(|f| f.as_array()).unwrap().iter().find(|f| f.get("name").and_then(|n| n.as_str()) == Some(name))
}

#[test]
fn the_hot_function_of_a_known_program_has_most_of_the_time() {
    let (o, dir) = profile("hot_cold.sq", HOT_COLD, &["--json"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // The program's own output went to standard error, the report to standard output.
    assert!(o.stderr.contains("done 449999994 999"), "{}", o.stderr);
    let doc = json_of(&o);
    assert!(num(&doc, "samples") >= 20.0, "{doc:?}");
    let hot = function(&doc, "hot").unwrap_or_else(|| panic!("no hot in {doc:?}"));
    assert!(num(hot, "self_pct") > 80.0, "{hot:?}");
    assert_eq!(hot.get("file").and_then(|f| f.as_str()), Some("hot_cold.sq"));
    assert_eq!(num(hot, "line"), 3.0, "the loop's line: {hot:?}");
    let cold_pct = function(&doc, "cold").map_or(0.0, |c| num(c, "self_pct"));
    assert!(cold_pct < 5.0, "{doc:?}");
    // The shape a model can rely on.
    for key in ["program", "samples", "duration_ms", "interval_us", "threads", "allocations", "functions", "lines", "edges", "frames"] {
        assert!(doc.get(key).is_some(), "{key} missing: {doc:?}");
    }
    for key in ["name", "self", "self_pct", "total", "total_pct", "file", "line"] {
        assert!(hot.get(key).is_some(), "{key} missing: {hot:?}");
    }
    assert!(doc.get("frames") == Some(&Value::Null) && doc.get("allocations") == Some(&Value::Null), "{doc:?}");
    // `main` has the time as total, none as self, and it calls `hot`.
    let main = function(&doc, "main").unwrap();
    assert!(num(main, "total_pct") > 80.0 && num(main, "self_pct") < 5.0, "{main:?}");
    let edges = doc.get("edges").and_then(|e| e.as_array()).unwrap();
    assert!(edges.iter().any(|e| e.get("caller").and_then(|c| c.as_str()) == Some("main") && e.get("callee").and_then(|c| c.as_str()) == Some("hot")), "{edges:?}");
    // The text form says it first, with the line of the loop.
    let o = common::siq_in(&dir, &["profile", "hot_cold.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let first = o.stdout.lines().skip_while(|l| !l.contains("self  total")).nth(1).unwrap_or("").to_string();
    assert!(first.contains("hot") && first.contains("hot_cold.sq:3"), "{}", o.stdout);
    // The callers of a function.
    let o = common::siq_in(&dir, &["profile", "--callers", "hot", "hot_cold.sq"]);
    assert!(o.stdout.contains("callers of hot:") && o.stdout.contains("main"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn collapsed_stacks_and_the_flame_graph_are_for_the_tools_that_read_them() {
    let (o, dir) = profile("flame.sq", HOT_COLD, &["--folded"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // `flamegraph.pl`'s input: frames joined by `;`, a space and a count.
    let mut total = 0;
    for line in o.stdout.lines() {
        let (stack, count) = line.rsplit_once(' ').unwrap_or_else(|| panic!("{line}"));
        assert!(!stack.is_empty() && stack.split(';').all(|f| !f.is_empty()), "{line}");
        total += count.parse::<i64>().unwrap();
    }
    assert!(total >= 20 && o.stdout.lines().any(|l| l.starts_with("main;hot ")), "{}", o.stdout);
    let o = common::siq_in(&dir, &["profile", "--svg", "flame.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let svg = o.stdout.trim();
    assert!(svg.starts_with("<svg ") && svg.ends_with("</svg>") && svg.contains("hot:"), "{svg}");
    well_formed(svg);
    // Written to a file.
    let o = common::siq_in(&dir, &["profile", "--svg", "-o", "flame.svg", "flame.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    well_formed(&std::fs::read_to_string(dir.join("flame.svg")).unwrap());
    let _ = std::fs::remove_dir_all(&dir);
}

/// A check that XML is well formed as far as an SVG written by the compiler can be wrong: tags opened and closed in order, quotes closed.
fn well_formed(xml: &str) {
    let mut stack: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(at) = rest.find('<') {
        rest = &rest[at + 1..];
        let end = rest.find('>').expect("a tag that does not end");
        let tag = &rest[..end];
        assert_eq!(tag.matches('"').count() % 2, 0, "a quote left open in <{tag}>");
        if let Some(name) = tag.strip_prefix('/') {
            assert_eq!(stack.pop().as_deref(), Some(name.trim()), "closing </{name}> without its tag");
        } else if !tag.ends_with('/') {
            stack.push(tag.split_whitespace().next().unwrap().to_string());
        }
        // Text between tags has no `<` or a stray `&`.
        let text_end = rest[end + 1..].find('<').map_or(rest.len(), |p| end + 1 + p);
        let text = &rest[end + 1..text_end];
        for (i, _) in text.match_indices('&') {
            assert!(["&amp;", "&lt;", "&gt;", "&quot;"].iter().any(|e| text[i..].starts_with(e)), "a bare & in {text}");
        }
        rest = &rest[end + 1..];
    }
    assert!(stack.is_empty(), "tags left open: {stack:?}");
}

#[test]
fn a_program_that_traps_leaves_a_partial_profile_and_its_status() {
    let src = r#"fn busy(n: Int) -> Int {
    var s = 0
    for i in 0..n {
        s += i % 5
    }
    s
}

fn fail(xs: List[Int]) -> Int {
    xs[10]
}

fn main() {
    let a = busy(250000000)
    print("before {a}")
    let b = fail([1, 2, 3])
    print("never {b}")
}
"#;
    let (o, dir) = profile("trap.sq", src, &["--json"]);
    // The program's status; the profile of what it did before.
    assert_eq!(o.status, 101, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("index out of bounds") && o.stderr.contains("the program ended with status 101"), "{}", o.stderr);
    let doc = json_of(&o);
    let busy = function(&doc, "busy").unwrap_or_else(|| panic!("no busy in {doc:?}"));
    assert!(num(busy, "self_pct") > 80.0 && num(&doc, "samples") >= 20.0, "{doc:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_threads_of_a_program_are_told_apart() {
    let src = r#"use std.task

fn alpha(n: Int) -> Int {
    var s = 0
    for i in 0..n {
        s += i % 3
    }
    s
}

fn beta(n: Int) -> Int {
    var s = 0
    for i in 0..n {
        s += i % 11
    }
    s
}

fn main() {
    task.pool(2)
    let total = task.scope(|s| {
        let a = s.spawn(|| alpha(300000000))
        let b = s.spawn(|| beta(300000000))
        a.join() + b.join()
    })
    print("total {total}")
}
"#;
    let (o, dir) = profile("threads.sq", src, &["--json"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let threads = doc.get("threads").and_then(|t| t.as_array()).unwrap();
    assert!(threads.len() >= 2 && threads.iter().all(|t| num(t, "samples") > 0.0), "{doc:?}");
    let alpha = function(&doc, "alpha").unwrap_or_else(|| panic!("no alpha in {doc:?}"));
    let beta = function(&doc, "beta").unwrap_or_else(|| panic!("no beta in {doc:?}"));
    assert!(num(alpha, "self_pct") > 20.0 && num(beta, "self_pct") > 20.0, "{doc:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_frame_times_of_a_frame_loop_come_with_percentiles_and_the_frames_over_budget() {
    // `window.frame_loop` calls `prof.frame` with the microsecond a frame starts at (nothing in a program that is not profiled); a
    // program without a window can call it itself.
    let src = r#"use std.time

fn work(ms: Int) {
    let t = time.now()
    var s = 0
    while time.elapsed(t).millis() < ms {
        s += 1
    }
}

fn main() {
    let start = time.now()
    for k in 0..60 {
        prof.frame(time.elapsed(start).nanos() / 1000)
        work(if k % 10 == 9 { 40 } else { 8 })
    }
    print("done")
}
"#;
    let (o, dir) = profile("frames.sq", src, &["--json", "--budget", "20"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    let frames = doc.get("frames").unwrap();
    assert!(num(frames, "count") >= 55.0, "{frames:?}");
    let (p50, p95, max) = (num(frames, "p50_ms"), num(frames, "p95_ms"), num(frames, "max_ms"));
    assert!(p50 >= 7.0 && p50 < 25.0 && p95 >= 35.0 && max >= p95 && max < 200.0, "{frames:?}");
    assert_eq!(num(frames, "over_budget"), 5.0, "six of the sixty frames are long ones: {frames:?}");
    assert_eq!(num(frames, "budget_ms"), 20.0);
    let o = common::siq_in(&dir, &["profile", "frames.sq"]);
    assert!(o.stdout.contains("frames: ") && o.stdout.contains("over the 16.70 ms budget"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn allocations_are_counted_on_request_and_a_program_can_be_ended_after_some_seconds() {
    let src = r#"fn label(k: Int) -> Int {
    let t = "item {k}"
    bench.black_box(t).byte_len()
}

fn main() -> Res[(), Str] {
    var n = 0
    var k = 0
    loop {
        k += 1
        n += label(k)
    }
}
"#;
    // This program never ends: `--seconds` ends it after the time asked, with the profile written. `main` returns a `Res`.
    let (o, dir) = profile("forever.sq", src, &["--json", "--allocs", "--seconds", "1"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let doc = json_of(&o);
    assert!((function(&doc, "label").is_some() || function(&doc, "main").is_some()) && num(&doc, "duration_ms") >= 900.0 && num(&doc, "duration_ms") < 20000.0, "{doc:?}");
    assert!(num(doc.get("allocations").unwrap(), "count") > 1000.0, "{doc:?}");
    let _ = std::fs::remove_dir_all(&dir);
}
