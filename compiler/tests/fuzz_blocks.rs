//! `fuzz` blocks and `siq fuzz` (7.5): coverage-guided inputs, a planted bug found with the coverage and not without it, a
//! corpus kept beside the file, crashes minimized and saved, `siq test` replaying them, and runs that are the same for the same
//! seed. (`fuzz.rs` is the older harness that fuzzes the compiler and the library from Rust, 6.3c.)

mod common;

use common::{Out, scratch, siq_in};
use std::path::{Path, PathBuf};

/// A planted bug: a reader that traps on a three byte magic, as a parser of a file format would on a header it did not expect.
const MAGIC: &str = "fn parse(data: Bytes) {
    if data.len() >= 3 {
        if data.byte_at(0) == 70 {
            if data.byte_at(1) == 85 {
                if data.byte_at(2) == 90 {
                    panic(\"magic reached\")
                }
            }
        }
    }
}

fuzz \"magic\" (data: Bytes) {
    parse(data)
}
";

fn project(src: &str) -> PathBuf {
    let dir = scratch("fuzzblocks");
    std::fs::write(dir.join("t.sq"), src).unwrap();
    dir
}

fn fuzz(dir: &Path, args: &[&str]) -> Out {
    let mut a = vec!["fuzz", "t.sq"];
    a.extend_from_slice(args);
    siq_in(dir, &a)
}

/// The report line with the timing cut off (the rest is the same on every run).
fn stable(o: &Out) -> String {
    o.stdout.lines().map(|l| l.split(" (").next().unwrap_or(l).to_string()).collect::<Vec<_>>().join("\n")
}

/// The input number a crash was found at (`CRASH at exec N of M`).
fn found_at(o: &Out) -> Option<u64> {
    let line = o.stdout.lines().find(|l| l.contains("CRASH at exec "))?;
    line.split("CRASH at exec ").nth(1)?.split(' ').next()?.parse().ok()
}

fn crash_files(dir: &Path, block: &str) -> Vec<PathBuf> {
    let d = dir.join("testdata").join("fuzz").join(block);
    let Ok(rd) = std::fs::read_dir(&d) else { return vec![] };
    let mut v: Vec<PathBuf> = rd.map(|e| e.unwrap().path()).filter(|p| p.file_name().unwrap().to_string_lossy().starts_with("crash-")).collect();
    v.sort();
    v
}

#[test]
fn the_planted_bug_is_found_with_coverage_and_not_without() {
    let dir = project(MAGIC);
    let mut with = vec![];
    for seed in 1..=6 {
        let o = fuzz(&dir, &["--no-save", "--runs", "20000", "--seed", &seed.to_string()]);
        assert_eq!(o.status, 1, "seed {seed}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("magic reached"), "{}", o.stdout);
        assert!(o.stdout.contains("input: 46 55 5a  \"FUZ\" (3 bytes"), "{}", o.stdout);
        with.push(found_at(&o).unwrap());
    }
    // The guess is a 1 in 16.7 million chance: without the coverage (`--blind`) and the constants of the comparisons
    // (`--no-dict`) the same mutations find nothing in the same number of inputs.
    for seed in 1..=6 {
        let o = fuzz(&dir, &["--no-save", "--blind", "--no-dict", "--runs", "20000", "--seed", &seed.to_string()]);
        assert_eq!(o.status, 0, "seed {seed}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("no crash"), "{}", o.stdout);
    }
    // With the coverage alone (no constants) it is found, in a few thousand inputs.
    for seed in 1..=3 {
        let o = fuzz(&dir, &["--no-save", "--no-dict", "--runs", "40000", "--seed", &seed.to_string()]);
        assert_eq!(o.status, 1, "seed {seed}: {}{}", o.stdout, o.stderr);
    }
    assert!(with.iter().all(|&n| n < 20000), "{with:?}");
}

#[test]
fn runs_are_the_same_for_the_same_seed() {
    let dir = project("fn check(data: Bytes) {\n    if data.len() > 2 and data.byte_at(0) == 7 {\n        assert data.byte_at(1) != 9\n    }\n}\n\nfuzz \"two\" (data: Bytes) {\n    check(data)\n}\n");
    let a = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "42"]);
    let b = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "42"]);
    assert_eq!(stable(&a), stable(&b));
    assert!(a.stdout.contains("CRASH at exec "), "{}", a.stdout);
    let c = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "43"]);
    assert_ne!(stable(&a), stable(&c), "another seed, the same run");
    // The same with two workers: each has its own seed, the report adds them up.
    let d = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "42", "--jobs", "2"]);
    let e = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "42", "--jobs", "2"]);
    assert_eq!(stable(&d), stable(&e));
}

#[test]
fn a_crash_is_minimized_saved_and_replayed_by_test() {
    let dir = project("fn check(data: Bytes) {\n    if data.len() >= 6 and data.byte_at(5) == 200 {\n        panic(\"six\")\n    }\n}\n\nfuzz \"six\" (data: Bytes) {\n    check(data)\n}\n");
    let o = fuzz(&dir, &["--seed", "5"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("(6 bytes, from "), "{}", o.stdout);
    assert!(o.stdout.contains("testdata/fuzz/six/crash-"), "{}", o.stdout);
    let files = crash_files(&dir, "six");
    assert_eq!(files.len(), 1);
    let bytes = std::fs::read(&files[0]).unwrap();
    assert_eq!(bytes, vec![0, 0, 0, 0, 0, 200], "the crash is cut to the six bytes it needs, the others zeroed");
    // `siq test` replays it, and fails, naming the input and the trap.
    let t = siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(t.status, 1, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains("FAIL") && t.stdout.contains("six") && t.stdout.contains("crash-"), "{}", t.stdout);
    // The bug is fixed: the saved input stays, and the test passes with it (and runs it: 1 + the files).
    std::fs::write(dir.join("t.sq"), "fn check(data: Bytes) {\n    if data.len() >= 6 and data.byte_at(5) == 200 {\n        print(\"fixed\")\n    }\n}\n\nfuzz \"six\" (data: Bytes) {\n    check(data)\n}\n").unwrap();
    let n = std::fs::read_dir(dir.join("testdata/fuzz/six")).unwrap().count();
    let t = siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(t.status, 0, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains(&format!("({} cases", n + 1)), "{} files: {}", n, t.stdout);
    // `--list` and `--json` know the kind.
    let l = siq_in(&dir, &["test", "--list", "t.sq"]);
    assert!(l.stdout.contains("fuzz \"six\""), "{}", l.stdout);
}

#[test]
fn the_corpus_is_kept_and_started_from() {
    let dir = project("fn check(data: Bytes) {\n    var n = 0\n    for b in data {\n        if b == 65 {\n            n += 1\n        }\n    }\n    if n > 40 {\n        panic(\"many\")\n    }\n}\n\nfuzz \"count\" (data: Bytes) {\n    check(data)\n}\n");
    let a = fuzz(&dir, &["--runs", "400", "--seed", "1"]);
    assert_eq!(a.status, 0, "{}{}", a.stdout, a.stderr);
    let saved = std::fs::read_dir(dir.join("testdata/fuzz/count")).unwrap().count();
    assert!(saved >= 2, "{} files: {}", saved, a.stdout);
    assert!(a.stdout.contains(&format!("(+{saved} saved)")), "{}", a.stdout);
    // The second run starts from them: it begins with the corpus on disk, so its first inputs are what the first reached.
    let b = fuzz(&dir, &["--runs", "400", "--seed", "2", "--no-save"]);
    let edges = |o: &Out| -> u64 { o.stdout.split(" edges").next().unwrap().rsplit(' ').next().unwrap().parse().unwrap() };
    assert!(edges(&b) >= edges(&a), "{} then {}", a.stdout, b.stdout);
    // `siq test` replays all of them.
    let t = siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(t.status, 0, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains(&format!("({} cases", saved + 1)), "{}", t.stdout);
}

#[test]
fn inputs_of_other_types_and_text_constants() {
    // Parameters of other types are made from the bytes as a `prop` makes them; the text a comparison names is in the dictionary.
    let dir = project("fuzz \"typed\" (a: Int, b: Int, flag: Bool) {\n    if a == 7 and b == -3 and flag {\n        panic(\"typed\")\n    }\n}\n\nfn open(s: Str) {\n    if s == \"SECRET!\" {\n        panic(\"secret\")\n    }\n}\n\nfuzz \"secret\" (s: Str) {\n    open(s)\n}\n");
    let o = fuzz(&dir, &["--no-save", "--runs", "200000", "--seed", "3", "secret"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"SECRET!\""), "{}", o.stdout);
    let o = fuzz(&dir, &["--no-save", "--runs", "200000", "--seed", "2", "typed"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("CRASH at exec 8766 of 8766"), "{}", o.stdout);
}

#[test]
fn the_budget_of_an_input_does_not_reach_the_other_tests() {
    // A fuzz block runs each input on 4,000,000 instructions; the test after it, on the same interpreter, has all it needs.
    let dir = project("fuzz \"quick\" (data: Bytes) {\n    assert data.len() < 1000\n}\n\ntest \"long\" {\n    var n = 0\n    for i in 0..1500000 {\n        n += i\n    }\n    assert n > 0\n}\n");
    let o = siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("2 passed"), "{}", o.stdout);
}

#[test]
fn a_hang_is_a_crash() {
    let dir = project("fn spin(data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 1 {\n        while true {\n        }\n    }\n}\n\nfuzz \"spin\" (data: Bytes) {\n    spin(data)\n}\n");
    let o = fuzz(&dir, &["--no-save", "--runs", "20000", "--fuel", "100000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("evaluation budget exhausted"), "{}", o.stdout);
}

#[test]
fn fuzz_is_a_keyword_only_where_a_block_starts() {
    let dir = project("fn main() {\n    let fuzz = 3\n    print(\"{fuzz + 1}\")\n}\n\ntest \"fuzz is a name\" {\n    let fuzz = 1\n    assert fuzz == 1\n}\n");
    let o = siq_in(&dir, &["run", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.trim(), "4");
    let o = fuzz(&dir, &[]);
    assert_eq!(o.status, 2);
    assert!(o.stderr.contains("no `fuzz` block"), "{}", o.stderr);
}

#[test]
fn the_standard_library_readers_replay_their_saved_inputs() {
    // `examples/fuzz/parsers.sq` fuzzes the readers of the library; `testdata/fuzz/tz/crash-*` is the input that made `tz.parse`
    // trap on text with a two-byte letter (found by `siq fuzz`, fixed), kept so that it stays fixed.
    let dir = common::root().join("examples").join("fuzz");
    let o = siq_in(&dir, &["test", "parsers.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("\"tz\" (2 cases"), "{}", o.stdout);
    assert!(o.stdout.contains("\"png\" (5 cases"), "{}", o.stdout);
    assert!(o.stdout.contains("\"jpeg\" (6 cases"), "{}", o.stdout);
    assert!(o.stdout.contains("\"cheader\" (8 cases"), "{}", o.stdout);
    assert!(o.stdout.contains("\"gltf\" (5 cases"), "{}", o.stdout);
    assert!(o.stdout.contains("\"texc\" (5 cases"), "{}", o.stdout);
}

/// A number parameter takes every value of its type, and the constants the code compares with are among its inputs (also negative and
/// large ones); the empty input is zero, and a saved input means the same after the program changed.
#[test]
fn numbers_take_the_constants_of_the_program() {
    let dir = project("fuzz \"mod\" (n: Int) {\n    if n % 100 == 77 {\n        panic(\"mod\")\n    }\n}\nfuzz \"eq\" (n: Int) {\n    if n == 3600 {\n        panic(\"eq\")\n    }\n}\nfuzz \"negative\" (n: Int) {\n    if n == -987654 {\n        panic(\"negative\")\n    }\n}\nfuzz \"wide\" (a: Int, n: Int) {\n    if n == 81985529216486895 {\n        panic(\"wide\")\n    }\n}\nfuzz \"float\" (x: Float) {\n    if x != x {\n        panic(\"nan\")\n    }\n}\nfuzz \"zero\" (n: Int, x: Float) {\n    assert n == 0 and x == 0.0\n}\n");
    for name in ["mod", "eq", "negative", "wide", "float"] {
        let o = fuzz(&dir, &["--seed", "1", name]);
        assert_eq!(o.status, 1, "{name}: {}{}", o.stdout, o.stderr);
    }
    let zero = fuzz(&dir, &["--runs", "1", "--no-save", "zero"]);
    assert_eq!(zero.status, 0, "{}{}", zero.stdout, zero.stderr);
    // The constant is gone from the program, the saved input still gives it.
    std::fs::write(dir.join("t.sq"), "fuzz \"eq\" (n: Int) {\n    assert n < 1000\n}\n").unwrap();
    let t = siq_in(&dir, &["test", "t.sq"]);
    assert!(t.status == 1 && t.stdout.contains("crash-"), "{}{}", t.stdout, t.stderr);
}
