//! `siq fuzz --native` (7.5a): the `fuzz` blocks run in a native program with the interpreter's edge counters, a round of inputs to
//! a child process, and leaks (`--check-leaks`) as crashes. The two ways to run a block count the same edges and keep the same
//! corpus, so the same seed and the same round size give the same report (`fuzz_blocks.rs` has the interpreter's tests).

mod common;

use common::{Out, scratch, siq_in};
use std::path::{Path, PathBuf};

fn project(src: &str) -> PathBuf {
    let dir = scratch("fuzznative");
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

const SCORE: &str = "fn score(data: Bytes) -> Int {
    var n = 0
    var i = 0
    while i < data.len() {
        let b = data.byte_at(i)
        if b == 65 {
            n += 3
        } else if b > 200 {
            n += 1
        } else if b % 7 == 0 {
            n += 2
        }
        i += 1
    }
    n
}

fn two(pattern: Str, data: Bytes) -> Int {
    if pattern.byte_len() > 2 and data.len() > 2 and pattern.byte_at(0) == data.byte_at(0) {
        return 1
    }
    0
}

fuzz \"score\" (data: Bytes) {
    let s = score(data)
    if s > 100000 {
        panic(\"never\")
    }
}

fuzz \"two\" (pattern: Str, data: Bytes) {
    let _x = two(pattern, data)
}
";

#[test]
fn the_native_program_counts_the_edges_the_interpreter_counts() {
    // The same seed and the same round size: the same inputs, the same edges, the same corpus, whichever way a block is run.
    let dir = project(SCORE);
    for seed in ["7", "8"] {
        let i = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", seed, "--batch", "4096"]);
        let n = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", seed, "--native"]);
        assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
        assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
        assert_eq!(stable(&i), stable(&n), "seed {seed}");
        assert!(n.stdout.contains("3000 execs"), "{}", n.stdout);
    }
    // The library's readers, whose code is larger (loops, calls through the library, text and bytes): every block of the example.
    let parsers = std::fs::read_to_string(common::root().join("examples/fuzz/parsers.sq")).unwrap();
    let dir = project(&parsers);
    let i = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "3", "--batch", "4096"]);
    let n = fuzz(&dir, &["--no-save", "--runs", "3000", "--seed", "3", "--native"]);
    assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
    assert_eq!(stable(&i), stable(&n));
    assert!(n.stdout.lines().count() >= 9, "{}", n.stdout);
}

/// A program that hashes: the CPU's SHA-256 instructions (SHA-NI, x86-64) take the place of the compression's loops natively, and the
/// interpreter has none, so the native program that counted edges ran other blocks than the interpreter did on a CPU that has them (the
/// edges of `password_roundtrip` of `examples/fuzz/parsers.sq` differed by three on such a machine). The counting program runs the
/// portable code, and the two report the same.
#[test]
fn the_cpus_sha_instructions_do_not_change_the_edges_counted() {
    let dir = project("use std.crypto

fuzz \"sum\" (data: Bytes) {
    let text = \"{data.len()} and some more text to make blocks \".repeat(8)
    let h = crypto.sha256(text.to_bytes())
    assert h.len() == 32
}
");
    let i = fuzz(&dir, &["--no-save", "--runs", "300", "--seed", "4", "--batch", "4096"]);
    let n = fuzz(&dir, &["--no-save", "--runs", "300", "--seed", "4", "--native"]);
    assert_eq!(i.status, 0, "{}{}", i.stdout, i.stderr);
    assert_eq!(n.status, 0, "{}{}", n.stdout, n.stderr);
    assert_eq!(stable(&i), stable(&n));
    assert!(i.stdout.contains("300 execs"), "{}", i.stdout);
}

#[test]
fn a_native_run_is_the_same_for_the_same_seed() {
    let dir = project(SCORE);
    let a = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native"]);
    let b = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native"]);
    let c = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native", "--jobs", "2"]);
    let d = fuzz(&dir, &["--no-save", "--runs", "2000", "--seed", "5", "--native", "--jobs", "2"]);
    assert_eq!(stable(&a), stable(&b));
    assert_eq!(stable(&c), stable(&d));
    assert_eq!(a.status, 0, "{}{}", a.stdout, a.stderr);
    assert_eq!(c.status, 0, "{}{}", c.stdout, c.stderr);
}

#[test]
fn a_crash_found_natively_is_the_interpreters_crash() {
    let dir = project("fn parse(data: Bytes) {\n    if data.len() >= 3 and data.byte_at(0) == 70 and data.byte_at(1) == 85 and data.byte_at(2) == 90 {\n        panic(\"magic reached\")\n    }\n}\n\nfuzz \"magic\" (data: Bytes) {\n    parse(data)\n}\n");
    let o = fuzz(&dir, &["--native", "--seed", "2"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("magic reached"), "{}", o.stdout);
    assert!(o.stdout.contains("input: 46 55 5a  \"FUZ\" (3 bytes"), "{}", o.stdout);
    // It is saved where `siq test` replays it, and the replay fails on the interpreter with the same message.
    assert!(o.stdout.contains("testdata/fuzz/magic/crash-"), "{}", o.stdout);
    let t = siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(t.status, 1, "{}{}", t.stdout, t.stderr);
    assert!(t.stdout.contains("magic reached"), "{}", t.stdout);
}

#[test]
fn an_input_that_runs_too_long_is_a_crash_natively_too() {
    let dir = project("fn spin(data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 1 {\n        while true {\n        }\n    }\n}\n\nfuzz \"spin\" (data: Bytes) {\n    spin(data)\n}\n");
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "20000", "--fuel", "100000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("evaluation budget exhausted"), "{}", o.stdout);
    assert!(o.stdout.contains("(2 bytes"), "{}", o.stdout);
}

#[test]
fn a_leak_is_a_crash() {
    let leaky = "fn grab(n: Int)!unsafe {\n    unsafe {\n        let p: Ptr[U8] = Ptr.alloc(n)\n        p.write(1)\n    }\n}\n\nfuzz \"leaky\" (data: Bytes) {\n    if data.len() > 2 and data.byte_at(0) == 42 and data.byte_at(1) == 7 {\n        grab(16)\n    }\n}\n";
    let dir = project(leaky);
    // Without `--check-leaks` the leak is not looked for (and the interpreter has no allocator to count).
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "20000", "--seed", "3"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let o = fuzz(&dir, &["--check-leaks", "--runs", "20000", "--seed", "3"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("memory leak"), "{}", o.stdout);
    // Minimized to the three bytes it needs, and saved; the next run starts from it and meets the leak at once.
    assert!(o.stdout.contains("input: 2a 07 00  \"*\\x07\\x00\" (3 bytes") || o.stdout.contains("input: 2a 07 00 (3 bytes"), "{}", o.stdout);
    let files: Vec<_> = std::fs::read_dir(dir.join("testdata/fuzz/leaky")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().to_string()).collect();
    assert_eq!(files.iter().filter(|f| f.starts_with("crash-")).count(), 1, "{files:?}");
    let again = fuzz(&dir, &["--check-leaks", "--runs", "100", "--seed", "9"]);
    assert_eq!(again.status, 1, "{}{}", again.stdout, again.stderr);
    assert!(again.stdout.contains("CRASH at exec") && again.stdout.contains("memory leak"), "{}", again.stdout);
    // A block that frees what it takes is never flagged.
    let clean = project("fuzz \"clean\" (data: Bytes) {\n    var parts: List[Str] = []\n    for b in data {\n        parts.push(\"{b}\")\n    }\n    let s = Str.join_all(parts)\n    assert s.byte_len() >= data.len()\n}\n");
    let o = fuzz(&clean, &["--check-leaks", "--no-save", "--runs", "3000", "--seed", "1"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("no crash"), "{}", o.stdout);
}

#[test]
fn blocks_the_native_driver_cannot_feed_run_on_the_interpreter() {
    // The driver makes `Bytes` and `Str` parameters; a block of other types is fuzzed by the interpreter in the same run.
    let dir = project("fuzz \"typed\" (a: Int, b: Int, flag: Bool) {\n    if a == 7 and b == -3 and flag {\n        panic(\"typed\")\n    }\n}\n\nfuzz \"plain\" (data: Bytes) {\n    assert data.len() < 100000\n}\n");
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "200000", "--seed", "2", "typed"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("typed"), "{}", o.stdout);
    let o = fuzz(&dir, &["--check-leaks", "--no-save", "--runs", "10", "typed"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("`--check-leaks` runs the block `typed` natively"), "{}", o.stderr);
}

#[test]
fn a_block_in_a_module_of_a_package_and_a_block_that_uses_threads() {
    // A package whose `fuzz` block is in a module `main` does not import, and a block that starts tasks (the program has threads: the
    // counters are still its own table, shared).
    let pkg = scratch("fuzznative_pkg");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"fuzzpkg\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "fn main() {\n    print(\"hi\")\n}\n").unwrap();
    std::fs::write(pkg.join("src/reader.sq"), "pub fn check(data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 77 and data.byte_at(1) == 78 {\n        panic(\"module reached\")\n    }\n}\n\nfuzz \"module\" (data: Bytes) {\n    check(data)\n}\n\nfuzz \"par\" (data: Bytes) {\n    let xs: List[Int] = [1, 2, 3]\n    let ys = xs.par_map(|x| x + data.len())\n    assert ys.len() == 3\n}\n").unwrap();
    let o = siq_in(&pkg, &["fuzz", ".", "module", "--native", "--no-save", "--runs", "20000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("module reached"), "{}", o.stdout);
    // Few inputs, on purpose: each input of a block that runs tasks starts a scheduler and its threads and joins them, which takes
    // about a tenth of a second on a machine whose processors are all busy (20,000 of them took over 1,800 s). What is checked is
    // that such a block runs natively, to the end of several rounds (64, 128 and the rest, a child process each).
    let o = siq_in(&pkg, &["fuzz", ".", "par", "--native", "--no-save", "--runs", "200", "--seed", "1"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("fuzz \"par\": 200 execs"), "{}", o.stdout);
    // The counts of a block that runs tasks are not the interpreter's (the pool's own code runs in the threads while counting is on), so
    // only that it runs is asserted.
}

#[test]
fn a_stack_overflow_is_a_crash_natively_too() {
    let dir = project("fn deep(n: Int) -> Int {\n    if n < 0 {\n        return 0\n    }\n    1 + deep(n + 1)\n}\n\nfuzz \"deep\" (data: Bytes) {\n    if data.len() > 1 and data.byte_at(0) == 3 {\n        let _x = deep(0)\n    }\n}\n");
    let o = fuzz(&dir, &["--native", "--no-save", "--runs", "20000", "--seed", "1"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("CRASH at exec") && o.stdout.contains("(2 bytes"), "{}", o.stdout);
}
