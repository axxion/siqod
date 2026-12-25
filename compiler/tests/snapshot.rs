//! The files `siq test` keeps beside a source file: the saved failing input of a `prop` (8.10, `testdata/prop`), replayed first,
//! and the snapshot of an `@snapshot` test (8.11, `testdata/snap`), which only `--accept` writes.

mod common;

use common::{Out, scratch, siq_in};
use std::path::{Path, PathBuf};

fn project(src: &str) -> PathBuf {
    let dir = scratch("snapshot");
    std::fs::write(dir.join("t.sq"), src).unwrap();
    dir
}

fn test(dir: &Path, args: &[&str]) -> Out {
    let mut a = vec!["test", "t.sq"];
    a.extend_from_slice(args);
    siq_in(dir, &a)
}

/// The report without the run times.
fn stable(o: &Out) -> String {
    o.stdout.lines().map(|l| if l.starts_with("ok ") { l.rsplit_once(" (").map_or(l, |p| p.0) } else { l }).collect::<Vec<_>>().join("\n")
}

/// The files below `dir`/testdata, as `/` paths, sorted.
fn kept(dir: &Path) -> Vec<String> {
    fn walk(at: &Path, under: &str, out: &mut Vec<String>) {
        let Ok(rd) = std::fs::read_dir(at) else { return };
        for e in rd {
            let e = e.unwrap();
            let name = format!("{under}{}", e.file_name().to_string_lossy());
            if e.path().is_dir() { walk(&e.path(), &format!("{name}/"), out) } else { out.push(name) }
        }
    }
    let mut out = vec![];
    walk(&dir.join("testdata"), "testdata/", &mut out);
    out.sort();
    out
}

/// Single-bit errors: the output has one bit cleared, everywhere or only under a condition.
const BITS: &str = "fn low(x: U32) -> U32 {
    x ^ (x & (1 << 16))
}
fn wide(x: U64) -> U64 {
    x ^ (x & (1 << 47))
}
fn lane(x: U32) -> U32 {
    if (x >> 8) & 255 == 0x5A {
        x ^ 1
    } else {
        x
    }
}
prop \"bit 16\" (x: U32) {
    assert low(x) == x
}
prop \"bit 47\" (x: U64) {
    assert wide(x) == x
}
prop \"one lane\" (x: U32) {
    assert lane(x) == x
}
";

#[test]
fn a_single_bit_error_is_caught_in_under_1000_cases_with_the_smallest_input() {
    let dir = project(BITS);
    let o = test(&dir, &["--cases", "999", "--no-save"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    for want in ["falsified by x = 65536 (case ", "falsified by x = 140737488355328 (case ", "falsified by x = 23040 (case "] {
        assert!(o.stdout.contains(want), "{want}\n{}", o.stdout);
    }
    assert!(o.stdout.contains("0 passed, 3 failed"), "{}", o.stdout);
    assert_eq!(kept(&dir), Vec::<String>::new(), "--no-save writes nothing");
    let _ = std::fs::remove_dir_all(dir);
}

const SMALL: &str = "fn fine(x: Int, s: Str, xs: List[(Bool, Float)]) -> Bool {
    x < 100
}
prop \"small\" (x: Int, s: Str, xs: List[(Bool, Float)]) {
    assert fine(x, s, xs)
}
";

#[test]
fn the_failing_input_is_saved_and_replayed_first() {
    let dir = project(SMALL);
    let first = test(&dir, &[]);
    assert!(first.stdout.contains("falsified by x = 100, s = \"\", xs = [] (case "), "{}", first.stdout);
    let files = kept(&dir);
    assert_eq!(files.len(), 1, "{files:?}");
    assert!(files[0].starts_with("testdata/prop/small/fail-"), "{files:?}");
    assert!(first.stdout.contains(&format!("saved: {}", files[0])), "{}", first.stdout);
    let text = std::fs::read_to_string(dir.join(&files[0])).unwrap();
    assert!(!text.contains('\r') && text.contains("# x = 100, s = \"\", xs = []\ni 100\ns x\nl 0\n"), "{text}");
    // The second run fails on the saved input, not on a generated one, and writes nothing new; twice the same bytes.
    let second = test(&dir, &[]);
    assert!(second.stdout.contains("(saved input): assertion failed"), "{}", second.stdout);
    assert!(second.stdout.contains(&format!("input file: {}", files[0])), "{}", second.stdout);
    assert_eq!(stable(&second), stable(&test(&dir, &[])));
    assert_eq!(kept(&dir), files);
    // The saved input is tried even when the generated ones would not meet it: here they stop before case 1.
    std::fs::write(dir.join(&files[0]), "i 5000\r\ns x\r\nl 1 a 2 T f 4607182418800017408\r\n").unwrap();
    let edited = test(&dir, &["--cases", "1"]);
    assert!(edited.stdout.contains("falsified by x = 5000, s = \"\", xs = [(true, 1.0)] (saved input)"), "{}", edited.stdout);
    // Fixed code: the input stays as a regression test and passes.
    std::fs::write(dir.join("t.sq"), SMALL.replace("x < 100", "x == x")).unwrap();
    let fixed = test(&dir, &[]);
    assert_eq!(fixed.status, 0, "{}{}", fixed.stdout, fixed.stderr);
    // Changed parameters: the file no longer fits, and the run says so and names it.
    std::fs::write(dir.join("t.sq"), "prop \"small\" (s: Str) {\n    assert s == s\n}\n").unwrap();
    let stale = test(&dir, &[]);
    assert!(stale.status == 1 && stale.stdout.contains("does not fit the parameters") && stale.stdout.contains(&files[0]), "{}", stale.stdout);
    let _ = std::fs::remove_dir_all(dir);
}

const SNAP: &str = "@snapshot
test \"render\" {
    var m: Map[Str, Float] = Map.new()
    let _a = m.insert(\"b\", 0.1 + 0.2)
    let _b = m.insert(\"a\", 1.0 / 3.0)
    print(\"header\")
    for k in m.keys() {
        print(\"{k} = {m.get(k).unwrap_or(0.0)}\")
    }
    print(\"total: 5\")
}
";

#[test]
fn a_snapshot_is_written_only_when_accepted_and_the_message_shows_the_difference() {
    let dir = project(SNAP);
    let at = dir.join("testdata/snap/render.txt");
    let missing = test(&dir, &[]);
    assert_eq!(missing.status, 1, "{}{}", missing.stdout, missing.stderr);
    assert!(missing.stdout.contains("snapshot missing: testdata/snap/render.txt; this run printed\n    + 1: header\n"), "{}", missing.stdout);
    assert!(missing.stdout.contains("if this output is right: siq test t.sq --accept=\"render\""), "{}", missing.stdout);
    assert!(!at.exists(), "a run without --accept wrote a snapshot");
    let taken = test(&dir, &["--accept=render"]);
    assert_eq!(taken.status, 0, "{}{}", taken.stdout, taken.stderr);
    assert!(taken.stdout.contains("accepted: testdata/snap/render.txt\n    + 1: header\n"), "{}", taken.stdout);
    let saved = std::fs::read(&at).unwrap();
    assert_eq!(saved, b"header\na = 0.3333333333333333\nb = 0.30000000000000004\ntotal: 5\n");
    // Same output: passes and is not written again; a checkout that made the line ends CRLF changes nothing.
    assert_eq!(test(&dir, &[]).status, 0);
    std::fs::write(&at, String::from_utf8(saved.clone()).unwrap().replace('\n', "\r\n")).unwrap();
    let crlf = test(&dir, &["--accept"]);
    assert_eq!(crlf.status, 0, "{}", crlf.stdout);
    assert!(!crlf.stdout.contains("accepted:"), "{}", crlf.stdout);
    std::fs::write(&at, &saved).unwrap();
    // Changed output: the diff, the command, no second copy of the output, and the file as it was.
    std::fs::write(dir.join("t.sq"), SNAP.replace("total: 5", "total: 6")).unwrap();
    for args in [&[][..], &["--native"], &["--jobs", "2"]] {
        let o = test(&dir, args);
        assert_eq!(o.status, 1, "{args:?} {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("first difference at line 4 (- saved, + this run)\n      2: a = 0.3333333333333333\n      3: b = 0.30000000000000004\n    - 4: total: 5\n    + 4: total: 6\n"), "{args:?} {}", o.stdout);
        assert!(!o.stdout.contains("  output:"), "{}", o.stdout);
        assert_eq!(std::fs::read(&at).unwrap(), saved, "{args:?}");
    }
    let json = test(&dir, &["--json", "--accept"]);
    assert!(json.stdout.contains("\"accepted\":[\"testdata/snap/render.txt\"]"), "{}", json.stdout);
    assert!(std::fs::read_to_string(&at).unwrap().ends_with("total: 6\n"));
    std::fs::write(&at, &saved).unwrap();
    let shown = test(&dir, &["--accept"]);
    assert!(shown.stdout.contains("    - 4: total: 5\n    + 4: total: 6\n"), "{}", shown.stdout);
    // An output with nothing in it is refused, and nothing is written for it.
    std::fs::write(dir.join("t.sq"), "@snapshot\ntest \"quiet\" {\n    print(\"\")\n}\n").unwrap();
    for args in [&[][..], &["--accept"]] {
        let o = test(&dir, args);
        assert!(o.status == 1 && o.stdout.contains("printed nothing"), "{args:?} {}", o.stdout);
    }
    assert!(!dir.join("testdata/snap/quiet.txt").exists());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_failing_test_is_never_accepted_and_names_are_kept_apart() {
    let dir = project("@snapshot\ntest \"a b\" {\n    print(\"x\")\n}\n@snapshot\ntest \"a_b\" {\n    print(\"y\")\n    assert 1 == 2\n}\n");
    let o = test(&dir, &["--accept"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    let files = kept(&dir);
    assert!(files.len() == 1 && files[0].starts_with("testdata/snap/a_b-"), "{files:?}");
    let _ = std::fs::remove_dir_all(dir);
    let bad = project("@snapshot\nprop \"p\" (x: Int) {\n    assert x == x\n}\n");
    let o = test(&bad, &[]);
    assert!(o.status != 0 && (o.stderr.contains("E0207") || o.stdout.contains("E0207")), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(bad);
}
