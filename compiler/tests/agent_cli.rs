//! What the command line gives a coding agent (R24: 9.222, 9.223, 9.225): `siq check` cut at the boundary of a diagnostic and not in
//! the middle of one, `siq test` as a contract (a filter that matches nothing is not a pass, `--json` without run times and with the
//! findings of the build as records, `--quiet`), and the bytes of what the agent-facing commands print being the same in two
//! directories, with another `TEMP` and another environment.
//!
//! The same through `siq mcp` is in `mcp.rs`.
mod common;

use common::json::{self, Value};
use std::path::Path;

/// A program of `n` type errors, one per line (each a record of about 350 characters in the JSON, a warning for each unused name too).
fn many_errors(n: usize) -> String {
    let mut s = String::from("fn main() {\n");
    for i in 0..n {
        s.push_str(&format!("    let v{i}: Int = \"s\"\n"));
    }
    s.push_str("}\n");
    s
}

fn record_keys(v: &Value) -> Vec<String> {
    v.get("diagnostics").and_then(|d| d.as_array()).unwrap().iter().map(|d| format!("{}@{}", d.get("code").and_then(|c| c.as_str()).unwrap(), d.get("at").and_then(|a| a.get("offset")).and_then(|o| o.as_i64()).unwrap())).collect()
}

fn the_object(out: &str) -> Value {
    let v = json::parse(out.trim()).unwrap_or_else(|| panic!("not JSON ({} chars): {out}", out.len()));
    v.as_array().unwrap()[0].clone()
}

/// 9.222: with `--max-chars` the JSON stays a document for every limit, whole records only, `omitted` and `offset` say what is left,
/// following `offset` returns the rest in order and no record twice, and the first record is the first error.
#[test]
fn check_json_is_cut_at_records_and_continues() {
    let dir = common::program("t.sq", &many_errors(400));
    let full = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    assert_eq!(full.status, 1);
    let all = the_object(&full.stdout);
    let all_keys = record_keys(&all);
    let total = all_keys.len();
    assert_eq!(total, 800, "400 errors and 400 warnings");
    assert!(all.get("omitted").is_none(), "nothing is left out without a limit: the old output");
    // The order of a cut: errors first, then warnings, each as found.
    let errors_first: Vec<String> = all_keys.iter().filter(|k| k.starts_with('E')).chain(all_keys.iter().filter(|k| k.starts_with('W'))).cloned().collect();
    // A small limit gives a page a record or a few: the first pages only (each is a run of the compiler), the large ones to the end.
    for limit in [200, 350, 1000, 2500, 8000, 20000] {
        let whole = limit >= 8000;
        let mut seen: Vec<String> = vec![];
        let mut offset = 0usize;
        let mut pages = 0;
        loop {
            let o = common::siq_in(&dir, &["check", "--json", "--max-chars", &limit.to_string(), "--offset", &offset.to_string(), "t.sq"]);
            let v = the_object(&o.stdout);
            let keys = record_keys(&v);
            assert!(!keys.is_empty(), "a page has a record at least (limit {limit})");
            if keys.len() > 1 {
                assert!(o.stdout.len() <= limit + 3, "limit {limit}: {} characters for {} records", o.stdout.len(), keys.len());
            }
            seen.extend(keys.iter().cloned());
            let omitted = v.get("omitted").and_then(|x| x.as_i64()).unwrap_or(0) as usize;
            assert_eq!(seen.len() + omitted, total, "shown plus omitted is the total (limit {limit})");
            pages += 1;
            if !whole && pages == 3 {
                assert_eq!(seen[..], errors_first[..seen.len()], "the pages so far are the first records, in order (limit {limit})");
                seen = errors_first.clone();
                break;
            }
            if omitted == 0 {
                assert!(v.get("offset").is_none());
                break;
            }
            offset = v.get("offset").and_then(|x| x.as_i64()).unwrap() as usize;
            assert_eq!(offset, seen.len(), "offset is the number of the next record");
            assert!(pages < 900, "the pages do not end");
        }
        assert_eq!(seen, errors_first, "following offset returns all, in order, none twice (limit {limit})");
    }
    // The first record of the first page is the first error.
    let first = common::siq_in(&dir, &["check", "--json", "--max", "1", "t.sq"]);
    let v = the_object(&first.stdout);
    assert_eq!(record_keys(&v), vec![errors_first[0].clone()]);
    assert_eq!(v.get("omitted").and_then(|x| x.as_i64()), Some(799));
    assert_eq!(v.get("errors").and_then(|x| x.as_i64()), Some(400), "the counts are those of all of them");
}

/// 9.222: `--brief` keeps its lines and ends with `... N more (offset K)`; below the limit nothing changes.
#[test]
fn check_brief_ends_with_the_count_left_out() {
    let dir = common::program("t.sq", &many_errors(30));
    let plain = common::siq_in(&dir, &["check", "--brief", "t.sq"]);
    let lines: Vec<&str> = plain.stderr.lines().collect();
    assert_eq!(lines.len(), 60);
    let cut = common::siq_in(&dir, &["check", "--brief", "--max", "5", "t.sq"]);
    let got: Vec<&str> = cut.stderr.lines().collect();
    assert_eq!(got.len(), 6, "{}", cut.stderr);
    assert_eq!(&got[..5], &lines[..5]);
    assert_eq!(got[5], "... 55 more (offset 5)");
    let rest = common::siq_in(&dir, &["check", "--brief", "--max", "100", "--offset", "5", "t.sq"]);
    assert_eq!(rest.stderr.lines().collect::<Vec<_>>(), lines[5..].to_vec());
    // An offset at or past the end leaves no finding to show: the count line says so, and the exit status stays that of the errors.
    for past in ["60", "61", "1000"] {
        let end = common::siq_in(&dir, &["check", "--brief", "--offset", past, "t.sq"]);
        assert_eq!((end.stderr.lines().collect::<Vec<_>>(), end.status), (vec!["... 0 more (offset 60)"], 1), "--offset {past}");
        let chars = common::siq_in(&dir, &["check", "--brief", "--max-chars", "1", "--offset", past, "t.sq"]);
        assert_eq!(chars.stderr, end.stderr, "--offset {past}");
    }
    // A limit that is not reached changes nothing, byte for byte.
    let roomy = common::siq_in(&dir, &["check", "--brief", "--max", "1000", "--max-chars", "1000000", "t.sq"]);
    assert_eq!(roomy.stderr, plain.stderr);
    let json_plain = common::siq_in(&dir, &["check", "--json", "t.sq"]);
    let json_roomy = common::siq_in(&dir, &["check", "--json", "--max", "1000", "--max-chars", "1000000", "t.sq"]);
    assert_eq!(json_roomy.stdout, json_plain.stdout);
    // A wrong number is a wrong use.
    let bad = common::siq_in(&dir, &["check", "--max", "many", "t.sq"]);
    assert_eq!(bad.status, 2);
}

fn passing_package(n: usize) -> String {
    let mut s = String::new();
    for i in 0..n {
        s.push_str(&format!("test \"case {i}\" {{\n    assert {i} + 1 == {}\n}}\n", i + 1));
    }
    s
}

/// 9.223 (1): a filter that keeps no test is status 1 and a line that says so, in the text and in the JSON; `--allow-empty` says it is
/// meant; a filter that keeps a test, and a program with no filter, are as before.
#[test]
fn a_filter_that_matches_nothing_is_not_a_pass() {
    let dir = common::program("t.sq", "test \"adds\" {\n    assert 1 + 1 == 2\n}\n");
    let o = common::siq_in(&dir, &["test", "--filter", "nomatch", "t.sq"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.lines().any(|l| l == "no test matched nomatch"), "{}", o.stdout);
    let j = common::siq_in(&dir, &["test", "--json", "--filter", "nomatch", "t.sq"]);
    assert_eq!(j.status, 1);
    let v = json::parse(j.stdout.trim()).unwrap();
    assert_eq!(v.get("error").and_then(|e| e.as_str()), Some("no test matched nomatch"));
    assert_eq!(v.get("passed").and_then(|e| e.as_i64()), Some(0));
    let ok = common::siq_in(&dir, &["test", "--filter", "nomatch", "--allow-empty", "t.sq"]);
    assert_eq!(ok.status, 0, "{}{}", ok.stdout, ok.stderr);
    assert!(!ok.stdout.contains("no test matched"));
    let hit = common::siq_in(&dir, &["test", "--filter", "add", "t.sq"]);
    assert_eq!(hit.status, 0);
    assert!(hit.stdout.contains("1 passed, 0 failed") && !hit.stdout.contains("no test matched"), "{}", hit.stdout);
    let glob = common::siq_in(&dir, &["test", "--filter", "ad*", "--filter", "zzz", "t.sq"]);
    assert_eq!(glob.status, 0, "one filter that keeps a test is enough: {}", glob.stdout);
    // A broken program with a filter is the failure of the build, not "no test matched".
    let broken = common::program("b.sq", "fn main() { let x: Int = \"a\" }\ntest \"t\" { assert 1 == 1 }\n");
    let b = common::siq_in(&broken, &["test", "--filter", "zzz", "b.sq"]);
    assert_eq!(b.status, 1);
    assert!(!b.stdout.contains("no test matched"), "{}", b.stdout);
}

/// 9.223 (2): `--json` has no run times unless `--times`, so two runs are the same bytes; the findings of a program that does not
/// compile are records under `build`, in the shape of `check --json`, and the JSON is well formed with nothing before it.
#[test]
fn test_json_is_the_same_twice_and_a_compile_error_is_a_record() {
    let dir = common::program("t.sq", &(passing_package(5) + "test \"fails\" {\n    print(\"line\")\n    assert 1 == 2\n}\n"));
    let a = common::siq_in(&dir, &["test", "--json", "t.sq"]);
    let b = common::siq_in(&dir, &["test", "--json", "t.sq"]);
    assert_eq!(a.stdout, b.stdout, "two runs, one answer");
    assert!(!a.stdout.contains("micros"), "{}", a.stdout);
    assert_eq!(a.status, 1);
    let t = common::siq_in(&dir, &["test", "--json", "--times", "t.sq"]);
    assert!(t.stdout.contains("\"micros\":"), "{}", t.stdout);
    let broken = common::program("b.sq", "fn main() {\n    let x: Int = \"a\"\n}\ntest \"t\" {\n    assert 1 == 1\n}\n");
    let o = common::siq_in(&broken, &["test", "--json", "b.sq"]);
    assert_eq!(o.status, 1);
    let v = json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("not JSON: {}{}", o.stdout, o.stderr));
    assert!(o.stderr.trim().is_empty(), "nothing as text beside the JSON: {}", o.stderr);
    assert_eq!(v.get("failed").and_then(|x| x.as_i64()), Some(1));
    assert_eq!(v.get("tests").and_then(|x| x.as_array()).map(|a| a.len()), Some(0));
    let build = v.get("build").and_then(|x| x.as_array()).expect("the findings are under `build`");
    let codes: Vec<&str> = build[0].get("diagnostics").and_then(|d| d.as_array()).unwrap().iter().filter_map(|d| d.get("code").and_then(|c| c.as_str())).collect();
    assert!(codes.contains(&"E0400"), "{codes:?}");
    // A program that parses and passes has no `build`.
    let fine = common::program("f.sq", &passing_package(1));
    let f = common::siq_in(&fine, &["test", "--json", "f.sq"]);
    assert!(!f.stdout.contains("\"build\""), "{}", f.stdout);
}

/// 9.223 (3): `--quiet` turns the passing tests into the count and keeps a failing test with its message and the first and last 20 lines
/// of what it printed; for 200 passing tests the answer is at most a tenth of the full one.
#[test]
fn quiet_keeps_the_failures_and_counts_the_rest() {
    let green = common::program("t.sq", &passing_package(200));
    let full = common::siq_in(&green, &["test", "t.sq"]);
    let quiet = common::siq_in(&green, &["test", "--quiet", "t.sq"]);
    assert_eq!(full.status, 0);
    assert_eq!(quiet.status, 0);
    assert!(quiet.stdout.contains("200 passed, 0 failed"), "{}", quiet.stdout);
    assert!(quiet.stdout.len() * 10 <= full.stdout.len(), "quiet {} against full {} characters", quiet.stdout.len(), full.stdout.len());
    let full_json = common::siq_in(&green, &["test", "--json", "t.sq"]);
    let quiet_json = common::siq_in(&green, &["test", "--json", "--quiet", "t.sq"]);
    assert!(quiet_json.stdout.len() * 10 <= full_json.stdout.len(), "{} against {}", quiet_json.stdout.len(), full_json.stdout.len());
    assert_eq!(json::parse(quiet_json.stdout.trim()).unwrap().get("passed").and_then(|x| x.as_i64()), Some(200));
    // One failure among them, with 100 lines of output.
    let mut src = passing_package(20);
    src.push_str("test \"loud failure\" {\n    for i in 0..100 {\n        print(\"out {i}\")\n    }\n    assert 3 == 4\n}\n");
    let dir = common::program("t.sq", &src);
    let q = common::siq_in(&dir, &["test", "--quiet", "t.sq"]);
    assert_eq!(q.status, 1);
    assert!(!q.stdout.contains("ok    "), "{}", q.stdout);
    assert!(q.stdout.contains("FAIL  t.sq \"loud failure\": assertion failed: 3 == 4"), "{}", q.stdout);
    assert!(q.stdout.contains("left: 3") && q.stdout.contains("right: 4") && q.stdout.contains("at t.sq:"), "{}", q.stdout);
    assert!(q.stdout.contains("out 0") && q.stdout.contains("out 19") && q.stdout.contains("out 80") && q.stdout.contains("out 99"), "{}", q.stdout);
    assert!(!q.stdout.contains("out 50") && q.stdout.contains("... 60 more lines"), "{}", q.stdout);
    assert!(q.stdout.contains("20 passed, 1 failed"), "{}", q.stdout);
    // The JSON lists the failure only, with the same cut.
    let qj = common::siq_in(&dir, &["test", "--json", "--quiet", "t.sq"]);
    let v = json::parse(qj.stdout.trim()).unwrap();
    assert_eq!(v.get("tests").and_then(|x| x.as_array()).map(|a| a.len()), Some(1));
    assert_eq!(v.get("passed").and_then(|x| x.as_i64()), Some(20));
    assert!(qj.stdout.contains("out 19") && !qj.stdout.contains("out 50"));
    // `--show-output` still shows what a passing test printed.
    let shown = common::siq_in(&dir, &["test", "--quiet", "--show-output", "t.sq"]);
    assert!(shown.stdout.contains("ok    "), "{}", shown.stdout);
}

/// The directory of a run in text: what the bytes may differ by (9.225).
fn without_dir(text: &str, dir: &Path) -> String {
    let d = dir.to_string_lossy().replace('\\', "/");
    text.replace('\\', "/").replace(&d, "<dir>")
}

const PURE: &str = "/// Twice.\npub fn twice(x: Int) -> Int {\n    x * 2\n}\n\npub fn main() {\n    let unused: Int = 1\n    print(twice(21))\n}\n\ntest \"twice\" {\n    assert twice(2) == 4\n}\n";

/// 9.225: each agent-facing command, run in two copies of a package in different directories with a different `TEMP`, a different
/// `PATH` order and an extra variable, prints the same bytes; the one normalisation is the name of the directory.
#[test]
fn the_agent_commands_print_the_same_bytes_in_another_directory_and_environment() {
    let mk = |tag: &str| {
        let dir = common::scratch(tag);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("siq.toml"), "[package]\nname = \"pure\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
        std::fs::write(dir.join("src").join("main.sq"), PURE).unwrap();
        std::fs::write(dir.join("src").join("broken.sq"), "pub fn f() -> Int {\n    let x: Int = 5\n    \"a\"\n}\n").unwrap();
        dir
    };
    let a = mk("det-a");
    let b = mk("det-b-longer-name");
    let cmds: Vec<Vec<&str>> = vec![
        vec!["check", "src/main.sq"],
        vec!["check", "--json", "src/broken.sq"],
        vec!["check", "--brief", "src/broken.sq"],
        vec!["check", "--json", "--max", "1", "src/broken.sq"],
        vec!["fix", "--dry-run", "src/main.sq"],
        vec!["fmt", "--check", "src/main.sq"],
        vec!["ctx", "src/main.sq", "twice"],
        vec!["api", "src/main.sq"],
        vec!["api", "std.math"],
        vec!["query", "callers", "src/main.sq", "twice"],
        vec!["explain", "E0400"],
        vec!["topic", "errors"],
        vec!["test", "--json", "src/main.sq"],
        vec!["test", "--quiet", "--json", "src/main.sq"],
        vec!["run", "src/main.sq"],
    ];
    let run = |dir: &Path, args: &[&str], other: bool| {
        let mut cmd = std::process::Command::new(common::siq());
        cmd.current_dir(dir).args(args);
        if other {
            let t = common::scratch("det-temp");
            cmd.env("TEMP", &t).env("TMP", &t).env("TMPDIR", &t).env("SIQ_DETERMINISM_PROBE", "1");
            // The same entries, in the other order.
            let path = std::env::var_os("PATH").unwrap_or_default();
            let mut parts: Vec<_> = std::env::split_paths(&path).collect();
            parts.reverse();
            cmd.env("PATH", std::env::join_paths(parts).unwrap());
        }
        let o = common::output_within(&mut cmd).unwrap();
        (o.status.code().unwrap_or(-1), without_dir(&common::text(&o.stdout), dir), without_dir(&common::text(&o.stderr), dir))
    };
    let mut differing = vec![];
    for args in &cmds {
        let one = run(&a, args, false);
        let two = run(&b, args, true);
        let again = run(&a, args, false);
        if one != again {
            differing.push(format!("{args:?}: two runs in the same directory differ:\n{one:?}\n{again:?}"));
        }
        if one != two {
            differing.push(format!("{args:?}: another directory and environment:\n{one:?}\n{two:?}"));
        }
    }
    assert!(differing.is_empty(), "{}", differing.join("\n"));
}

/// A trap other than `assert` in a test (an `unwrap` of an error or of `none`, an `expect`, an index) names the place and the value it carries, as an
/// assertion does: the tester of the first programs had a failure line with neither.
#[test]
fn a_trap_in_a_test_names_its_place() {
    let src = "fn parse(s: Str) -> Res[Int, Str] {\n    if s == \"x\" { return err(\"bad input\") }\n    ok(1)\n}\n\
               fn first(v: List[Int]) -> Opt[Int] {\n    if v.len() == 0 { return none }\n    some(v[0])\n}\n\
               fn deep() -> Int {\n    parse(\"x\").unwrap()\n}\n\
               test \"unwrap err\" {\n    let a = parse(\"x\").unwrap()\n    assert a == 1\n}\n\
               test \"unwrap none\" {\n    let b = first([]).unwrap()\n    assert b == 1\n}\n\
               test \"expect\" {\n    let b = parse(\"x\").expect(\"parse failed\")\n    assert b == 1\n}\n\
               test \"in a helper\" {\n    assert deep() == 1\n}\n\
               test \"index\" {\n    let v: List[Int] = []\n    assert v[3] == 1\n}\n";
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(o.status, 1);
    for (name, msg, at) in [
        ("unwrap err", "called `unwrap` on an error: bad input", "t.sq:13:"),
        ("unwrap none", "called `unwrap` on `none`", "t.sq:17:"),
        ("expect", "parse failed", "t.sq:21:"),
        ("in a helper", "called `unwrap` on an error: bad input", "t.sq:10:"),
        ("index", "index 3 out of bounds for length 0", "t.sq:29:"),
    ] {
        let head = format!("FAIL  t.sq \"{name}\": {msg}\n  at {at}");
        assert!(o.stdout.contains(&head), "{name}: {}", o.stdout);
    }
}
