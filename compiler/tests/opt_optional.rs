//! The optional passes (`--opt=all,iv`, `tail`, `gvn`, `vecx`) change how fast a program is and nothing that can be seen of it: every line it
//! prints, how often and in which order, the trap it stops at with the whole trace, and its status are those of `--opt=all` and of no optimizer.
//!
//! Two sets of programs: the test programs of the repository, and small programs made here that put an effect (a print, a store, a call, a trap)
//! into every place of the shapes that the passes rewrite: a loop whose step is chosen by a remainder, a function that calls itself last or adds to
//! what it gets back, a value that two branches compute, a loop over the elements of a list.

mod common;

use std::ffi::OsStr;
use std::path::PathBuf;

/// What the interpreter runs. `flat` (the rows of `--flat-lists`) is for compiled programs, here and in `tests/flatlist.rs`.
const PASSES: [&str; 5] = ["iv", "tail", "gvn", "vecx", "iv,tail,gvn,vecx"];

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// What an interpreted run of `t.sq` in `dir` shows: status, output, and what the program itself says on standard error (warnings left out).
fn seen(dir: &std::path::Path, opt: &str) -> (i32, String, String) {
    let o = common::siq_in_env(dir, &["run", opt, "t.sq"], "SIQ_RUN_INTERPRETER", OsStr::new("1"));
    let err = lf(&o.stderr);
    // `error: ` of a trap or `error[E0...]` of the compiler.
    let trap = err.find("error").map(|at| err[at..].to_string()).unwrap_or_default();
    (o.status, lf(&o.stdout), trap)
}

fn native(name: &str, src: &str, opt: &str) -> (Option<i32>, String, String) {
    let exe = common::build_exe(name, src, &[opt]).unwrap_or_else(|e| panic!("{name} {opt}: {e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    (o.status.code(), lf(&String::from_utf8_lossy(&o.stdout)), lf(&String::from_utf8_lossy(&o.stderr)))
}

/// The differences of `src` between no optional pass and each of them, interpreted.
fn differences(name: &str, src: &str) -> Vec<String> {
    let dir = common::program("t.sq", src);
    let base = seen(&dir, "--opt=all");
    // A program that does not compile shows the same with every pass, and nothing of the passes.
    if base.2.starts_with("error[") {
        return vec![format!("{name} does not compile: {}", base.2)];
    }
    let mut out = vec![];
    let plain = seen(&dir, "--no-opt");
    if (plain.0, &plain.1) != (base.0, &base.1) {
        out.push(format!("{name}: --no-opt {plain:?}\n  --opt=all {base:?}"));
    }
    for p in PASSES {
        let with = seen(&dir, &format!("--opt=all,{p}"));
        if with != base {
            out.push(format!("{name}: --opt=all {base:?}\n  --opt=all,{p} {with:?}\n{src}"));
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    out
}

/// What is put into the places of the shapes: each uses `n` (an `Int`) and `log` (a `mut List[Int]`).
const EFFECTS: [&str; 6] = [
    "print(\"at {n}\")",
    "log.push(n)",
    "tick(mut log, n)",
    "if n == 8 {\n        panic(\"eight\")\n    }",
    "log[0] = log[0] + 100 / (n - 5)",
    "log[0] = log[0] + log[n % 4]",
];

/// The shapes: `(name, source, places)` with `@0@`, `@1@`, ... where an effect may stand.
const SHAPES: [(&str, &str, usize); 7] = [
    (
        // The loop that `iv` threads: the step after an odd number is known to be even.
        "collatz",
        "fn f(start: Int, mut log: List[Int]) -> Int {\n    var n = start\n    var steps = 0\n    while n != 1 {\n    @0@\n    if n % 2 == 0 {\n    @1@\n    n = n / 2\n    } else {\n    @2@\n    n = 3 * n + 1\n    }\n    @3@\n    steps += 1\n    }\n    @4@\n    steps\n}",
        5,
    ),
    (
        "collatz_step_first",
        "fn f(start: Int, mut log: List[Int]) -> Int {\n    var n = start\n    var steps = 0\n    while n > 1 {\n    steps += 1\n    @0@\n    n = if n % 2 == 0 { n / 2 } else { n * 3 + 1 }\n    @1@\n    }\n    steps\n}",
        2,
    ),
    (
        // The forms that `tail` makes a loop of: a call in last place, and a sum with what the call gives back.
        "tail_call",
        "fn go(n: Int, acc: Int, mut log: List[Int]) -> Int {\n    @0@\n    if n <= 0 {\n    @1@\n    acc\n    } else {\n    @2@\n    go(n - 1, acc ^ n, mut log)\n    }\n}\nfn f(start: Int, mut log: List[Int]) -> Int { go(start, 0, mut log) }",
        3,
    ),
    (
        "sum_call",
        "fn go(n: Int, mut log: List[Int]) -> Int {\n    @0@\n    if n < 1 {\n    @1@\n    1\n    } else {\n    @2@\n    1 + go(n - 1, mut log)\n    }\n}\nfn f(start: Int, mut log: List[Int]) -> Int { go(start, mut log) }",
        3,
    ),
    (
        "two_calls",
        "fn go(n: Int, mut log: List[Int]) -> Int {\n    @0@\n    if n < 2 { n } else {\n    @1@\n    go(n - 1, mut log) + go(n - 2, mut log)\n    }\n}\nfn f(start: Int, mut log: List[Int]) -> Int { go(start, mut log) }",
        2,
    ),
    (
        "same_value_twice",
        "fn f(n: Int, mut log: List[Int]) -> Int {\n    let a = n * 7 + log.len()\n    @0@\n    let b = if n % 2 == 0 {\n    @1@\n    n * 7 + log.len()\n    } else {\n    n * 7 - log[0]\n    }\n    @2@\n    a + b + n * 7 + log[0]\n}",
        3,
    ),
    (
        "elements",
        "fn f(start: Int, mut log: List[Int]) -> Int {\n    var ys = (0..20).map(|_i| 0)\n    let xs = 0..20\n    var s = 0\n    for n in 0..start + 10 {\n    ys[n] = xs[n] * 3 + 1\n    @0@\n    s += ys[n]\n    @1@\n    }\n    s + ys[start]\n}",
        2,
    ),
];

fn made() -> Vec<(String, String)> {
    let mut out = vec![];
    for (name, shape, places) in SHAPES {
        for at in 0..places {
            for (k, effect) in EFFECTS.iter().enumerate() {
                let mut body = shape.to_string();
                for p in 0..places {
                    body = body.replace(&format!("@{p}@"), if p == at { effect } else { "" });
                }
                let src = format!(
                    "fn tick(mut log: List[Int], n: Int) {{\n    log[1] = log[1] + n\n    print(\"tick {{n}}\")\n}}\n{body}\nfn main() {{\n    for start in [1, 3, 6, 7] {{\n    var log = [1, 2, 3, 4]\n    let r = f(start, mut log)\n    print(\"{{start}} {{r}} {{log}}\")\n    }}\n}}\n"
                );
                out.push((format!("{name}_{at}_{k}"), src));
            }
        }
    }
    out
}

#[test]
fn an_effect_anywhere_in_the_shapes_of_the_optional_passes_stays_where_it_is() {
    let cases = made();
    let bad: Vec<String> = common::parallel(&cases, |(name, src)| differences(name, src)).into_iter().flatten().collect();
    assert!(bad.is_empty(), "{} differences, the first:\n{}", bad.len(), bad[0]);
    // They are programs that run: most end well, and those with a trap in the way stop at it.
    let ran = common::parallel(&cases, |(_, src)| {
        let dir = common::program("t.sq", src);
        let r = seen(&dir, "--opt=all");
        let _ = std::fs::remove_dir_all(&dir);
        r
    });
    for (c, r) in cases.iter().zip(&ran) {
        assert!(!r.2.contains("error["), "{}: does not compile:\n{}\n{}", c.0, r.2, c.1);
    }
    assert!(ran.iter().filter(|r| r.0 == 0).count() > cases.len() / 2);
    assert!(ran.iter().filter(|r| r.0 == 101).count() > 5);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_same_holds_for_the_compiled_programs() {
    // Every shape with a print, a call and a trap in each place, all optional passes at once.
    let cases: Vec<(String, String)> = made().into_iter().filter(|(n, _)| n.ends_with("_0") || n.ends_with("_2") || n.ends_with("_4")).collect();
    let bad: Vec<String> = common::parallel(&cases, |(name, src)| {
        let base = native(name, src, "--opt=all");
        let with = native(name, src, "--opt=all,iv,tail,gvn,vecx,flat");
        if base == with { None } else { Some(format!("{name}: {base:?}\n  with the optional passes {with:?}\n{src}")) }
    })
    .into_iter()
    .flatten()
    .collect();
    assert!(bad.is_empty(), "{} differences, the first:\n{}", bad.len(), bad[0]);
}

#[test]
fn the_test_programs_show_the_same_with_every_optional_pass() {
    let here = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let mut files: Vec<PathBuf> = vec![];
    for dir in ["tests/opt", "tests/opt_traps", "tests/fuzzfound", "tests/fusion", "tests/heap", "tests/flatlist", "tests/hof", "tests/places"] {
        for e in std::fs::read_dir(here.join(dir)).unwrap() {
            let p = e.unwrap().path();
            if p.extension().is_some_and(|x| x == "sq") {
                files.push(p);
            }
        }
    }
    files.sort();
    assert!(files.len() > 100, "{} programs", files.len());
    let bad: Vec<String> = common::parallel(&files, |p| differences(&p.file_name().unwrap().to_string_lossy(), &std::fs::read_to_string(p).unwrap())).into_iter().flatten().collect();
    assert!(bad.is_empty(), "{} differences, the first:\n{}", bad.len(), bad[0]);
}
