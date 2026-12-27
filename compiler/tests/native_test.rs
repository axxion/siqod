//! `siq test --native` (9.574): the plain `test` blocks run as native programs, a child process each, without counters; what cannot
//! (`prop`, `fuzz`, a refused build) and what fails there goes back to the interpreter. The verdicts must be the interpreter's.

mod common;

use common::{Out, scratch, siq_in, siq_in_env};
use std::path::{Path, PathBuf};

const SRC: &str = "fn fib(n: Int) -> Int {
    if n < 2 {
        return n
    }
    fib(n - 1) + fib(n - 2)
}

fn main() {
    print(fib(10))
}

test \"fib\" {
    assert fib(10) == 55
}

test \"prints\" {
    print(\"hello from a test\")
    assert true
}

test \"memory fs\" {
    with fs = fs.memory() {
        let _w = fs.write_text(\"a.txt\", \"hello\")
        assert fs.read_text(\"a.txt\").unwrap_or(\"\") == \"hello\"
    }
}

@sim(once)
test \"once\" {
    assert fib(5) == 5
}

prop \"fib of a small number\" (n: Int) {
    assert fib(2) == 1 and n == n
}
";

fn project(src: &str) -> PathBuf {
    let dir = scratch("native-test");
    std::fs::write(dir.join("t.sq"), src).unwrap();
    dir
}

fn run(dir: &Path, args: &[&str]) -> Out {
    let mut a = vec!["test", "t.sq"];
    a.extend_from_slice(args);
    siq_in(dir, &a)
}

/// The verdict lines of a report without their times and marks: `ok    t.sq "name"` and `FAIL  t.sq "name"`.
fn verdicts(o: &Out) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for l in o.stdout.lines() {
        if let Some(at) = l.strip_prefix("ok    ") {
            v.push(format!("ok {}", at.split("\" (").next().unwrap()));
        } else if let Some(at) = l.strip_prefix("FAIL  ") {
            v.push(format!("FAIL {}", at.split("\": ").next().unwrap()));
        }
    }
    v
}

fn counts(o: &Out) -> String {
    o.stdout.lines().find(|l| l.contains(" passed, ")).unwrap_or("").to_string()
}

#[test]
fn the_plain_tests_run_natively_and_agree_with_the_interpreter() {
    let dir = project(SRC);
    let a = run(&dir, &[]);
    let b = run(&dir, &["--native"]);
    assert_eq!(a.status, 0, "{}{}", a.stdout, a.stderr);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    assert_eq!(verdicts(&a), verdicts(&b));
    assert_eq!(counts(&a), counts(&b));
    assert!(counts(&b).starts_with("5 passed, 0 failed"), "{}", b.stdout);
    // the four plain tests carry the mark, the property does not
    assert_eq!(b.stdout.matches(", native)").count(), 4, "{}", b.stdout);
    assert!(!b.stdout.lines().any(|l| l.contains("fib of a small") && l.contains("native")), "{}", b.stdout);
    assert!(b.stderr.contains("native: 4 of 5 tests ran natively"), "{}", b.stderr);
    assert!(!a.stdout.contains("native"), "{}", a.stdout);
    // a single file leaves nothing behind
    assert!(!dir.join("target").exists(), "target is still there");
}

#[test]
fn json_says_which_tests_ran_natively_and_why_the_others_did_not() {
    let dir = project(SRC);
    let b = run(&dir, &["--native", "--json"]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    assert_eq!(b.stdout.matches("\"native\":true").count(), 4, "{}", b.stdout);
    assert!(b.stdout.contains("\"native\":false,\"why\":\"a `prop` block draws its cases"), "{}", b.stdout);
    assert!(b.stdout.starts_with("{\"passed\":5,\"failed\":0"), "{}", b.stdout);
}

#[test]
fn a_failing_test_is_run_again_on_the_interpreter_for_its_message() {
    let src = SRC.replace("assert fib(10) == 55", "assert fib(10) == 56");
    let dir = project(&src);
    let a = run(&dir, &[]);
    let b = run(&dir, &["--native"]);
    assert_eq!(a.status, 1, "{}{}", a.stdout, a.stderr);
    assert_eq!(b.status, 1, "{}{}", b.stdout, b.stderr);
    assert_eq!(verdicts(&a), verdicts(&b));
    let fa = a.stdout.lines().find(|l| l.starts_with("FAIL")).unwrap();
    let fb = b.stdout.lines().find(|l| l.starts_with("FAIL")).unwrap();
    assert_eq!(fa, fb, "the message of the failure is the interpreter's");
    assert!(b.stderr.contains("1 failed natively and ran again"), "{}", b.stderr);
}

#[test]
fn a_trap_in_a_native_test_is_a_failure_with_the_interpreters_message() {
    let src = "fn at(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\n\ntest \"in range\" {\n    assert at([1, 2, 3], 1) == 2\n}\n\ntest \"out of range\" {\n    assert at([1, 2, 3], 7) == 0\n}\n";
    let dir = project(src);
    let a = run(&dir, &[]);
    let b = run(&dir, &["--native"]);
    assert_eq!(a.status, 1);
    assert_eq!(b.status, 1, "{}{}", b.stdout, b.stderr);
    assert_eq!(verdicts(&a), verdicts(&b));
    assert!(b.stdout.contains("FAIL  t.sq \"out of range\""), "{}", b.stdout);
    assert!(b.stdout.contains("ok    t.sq \"in range\"") && b.stdout.contains(", native)"), "{}", b.stdout);
}

#[test]
fn what_a_test_prints_is_shown_with_show_output() {
    let dir = project(SRC);
    let a = run(&dir, &["--show-output", "--filter", "prints"]);
    let b = run(&dir, &["--show-output", "--native", "--filter", "prints"]);
    assert!(a.stdout.contains("    hello from a test"), "{}", a.stdout);
    assert!(b.stdout.contains("    hello from a test"), "{}", b.stdout);
    assert_eq!(b.status, 0);
}

#[test]
fn filters_and_jobs_work_with_native() {
    let dir = project(SRC);
    let o = run(&dir, &["--native", "--filter", "fib", "--jobs", "3"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(verdicts(&o).len(), 2, "{}", o.stdout);
    let o = run(&dir, &["--native", "--filter", "nothing like it"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("no test matched"), "{}", o.stdout);
    // `--quiet`: the count only
    let o = run(&dir, &["--native", "--quiet"]);
    assert_eq!(o.status, 0);
    assert!(o.stdout.contains("5 passed, 0 failed") && !o.stdout.contains("ok    "), "{}", o.stdout);
}

#[test]
fn only_a_property_means_no_build_at_all() {
    let src = "prop \"same\" (a: Int) {\n    assert a == a\n}\n";
    let dir = project(src);
    let o = run(&dir, &["--native"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("native: 0 of 1 tests ran natively") && !o.stderr.contains("built in"), "{}", o.stderr);
}

#[test]
fn sim_and_changed_are_refused() {
    let dir = project(SRC);
    // 7.8a: `--native --sim` now runs simulated tests natively; `--trace` and `--changed` remain refused with `--native`.
    let o = run(&dir, &["--native", "--sim", "--seed", "1"]);
    assert!(o.status == 0 || o.status == 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(", native)"), "{}", o.stdout);
    let o = run(&dir, &["--native", "--sim", "--trace", "out.txt"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--trace"), "{}", o.stderr);
    let o = run(&dir, &["--native", "--changed"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--native cannot be used with --changed"), "{}", o.stderr);
}

fn package(src: &str) -> PathBuf {
    let dir = scratch("native-test-pkg");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"nt\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), src).unwrap();
    dir
}

#[test]
fn a_package_keeps_its_program_and_a_changed_file_builds_it_again() {
    let dir = package(SRC);
    let first = siq_in(&dir, &["test", "--native"]);
    assert_eq!(first.status, 0, "{}{}", first.stdout, first.stderr);
    assert!(first.stderr.contains("program built in"), "{}", first.stderr);
    // nothing is kept in the package
    assert!(!dir.join("target").exists(), "target is there");
    let second = siq_in(&dir, &["test", "--native"]);
    assert_eq!(second.status, 0, "{}{}", second.stdout, second.stderr);
    assert!(second.stderr.contains("program from the cache"), "{}", second.stderr);
    assert_eq!(verdicts(&first), verdicts(&second));
    // a source that changed (a test that fails now) is built again, and the test fails
    std::fs::write(dir.join("src/main.sq"), SRC.replace("== 55", "== 54")).unwrap();
    let third = siq_in(&dir, &["test", "--native"]);
    assert_eq!(third.status, 1, "{}{}", third.stdout, third.stderr);
    assert!(third.stderr.contains("program built in"), "{}", third.stderr);
    assert!(third.stdout.contains("FAIL  src/main.sq \"fib\""), "{}", third.stdout);
}

/// 9.665 (F-012 of the third review): the key of a kept native program holds everything that reaches the program: the prelude and every module of a library given with `--std` (not only the modules a file of the
/// package imports: `std.rational` imports `std.bigint`, and `core.sq` and `prelude.sq` are in every program), and the compiler that built it. A library copy is made, the program built, kept (a second run says so),
/// and then each change of the copy that makes a test fail must build it again and fail.
const LIB_SRC: &str = "use std.rational

fn main() {
}

test \"core\" {
    assert \"x\".is_empty() == false
}

test \"prelude\" {
    assert min(2, 3) == 2
}

test \"a module of a module\" {
    assert (rational.from_int(2) * rational.from_int(3)).num().show() == \"6\"
}
";

fn change(file: &Path, from: &str, to: &str) -> String {
    let text = std::fs::read_to_string(file).unwrap();
    assert!(text.contains(from), "{}: `{from}` is not in it", file.display());
    std::fs::write(file, text.replacen(from, to, 1)).unwrap();
    text
}

#[test]
fn a_changed_library_prelude_or_compiler_builds_the_program_again() {
    let std = scratch("native-test-std");
    copy_dir(&common::root().join("compiler/std"), &std);
    let dir = package(LIB_SRC);
    let std_arg = std.to_str().unwrap().to_string();
    let go = |dir: &Path| siq_in(dir, &["test", "--native", "--std", &std_arg]);
    let first = go(&dir);
    assert_eq!(first.status, 0, "{}{}", first.stdout, first.stderr);
    assert!(first.stderr.contains("3 of 3 tests ran natively") && first.stderr.contains("program built in"), "{}", first.stderr);
    let second = go(&dir);
    assert!(second.stderr.contains("program from the cache"), "{}", second.stderr);
    // The prelude, a module the package does not import, and the module a module of the package imports: each, changed, is built again and the test that depends on it fails.
    for (file, from, to, failing) in [
        ("core.sq", "pub fn is_empty(self)->Bool!noalloc!nopanic{\nself.byte_len()==0\n}", "pub fn is_empty(self)->Bool!noalloc!nopanic{\ntrue\n}", "core"),
        ("prelude.sq", "pub fn min[T:Ord](a:T,b:T)->T{\nif b<a{b}else{a}\n}", "pub fn min[T:Ord](a:T,b:T)->T{\nif b<a{a}else{b}\n}", "prelude"),
        ("bigint.sq", "fn mul(self,other:bigint.Big)->bigint.Big{", "fn mul(self,other:bigint.Big)->bigint.Big{\nif self.mag.len()>0{\nreturn self+other\n}", "a module of a module"),
    ] {
        let path = std.join(file);
        let before = change(&path, from, to);
        let o = go(&dir);
        assert!(o.stderr.contains("program built in"), "{file}: the changed library was not built again: {}", o.stderr);
        assert_eq!(o.status, 1, "{file}: {}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains(&format!("FAIL  src/main.sq \"{failing}\"")), "{file}: {}", o.stdout);
        std::fs::write(&path, before).unwrap();
        let back = go(&dir);
        // The kept programs are named by their key: the library as it was has its first program again (from the cache), never the changed one.
        assert!((back.stderr.contains("program built in") || back.stderr.contains("program from the cache")) && back.status == 0, "{file}: the library as it was passes: {}{}", back.stdout, back.stderr);
    }
    // The same library and package under another compiler (a copy of the file: another identity) is built again; under the same one it is not.
    let exe = common::siq();
    let copy = dir.join(format!("siq-copy{}", exe.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default()));
    std::fs::copy(&exe, &copy).unwrap();
    let mut other = std::process::Command::new(&copy);
    other.current_dir(&dir).args(["test", "--native", "--std", &std_arg]);
    let o = common::out_of(common::output_within(&mut other).unwrap());
    assert!(o.stderr.contains("program built in") && o.status == 0, "{}{}", o.stdout, o.stderr);
    let mut again = std::process::Command::new(&copy);
    again.current_dir(&dir).args(["test", "--native", "--std", &std_arg]);
    let o = common::out_of(common::output_within(&mut again).unwrap());
    assert!(o.stderr.contains("program from the cache"), "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&std);
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let (src, dst) = (e.path(), to.join(e.file_name()));
        if e.file_name() == "target" {
            continue;
        }
        if src.is_dir() {
            copy_dir(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

/// Packages that take minutes on the interpreter (118 tests of the software GPU: 349 s there, 26 s natively): the sweep of 9.574 ran them, this test does not.
const SLOW: &[&str] = &["gpu"];

fn has_tests(text: &str) -> bool {
    text.lines().any(|l| {
        let l = l.trim_start();
        ["test", "prop", "fuzz"].iter().any(|k| l.strip_prefix(k).is_some_and(|r| r.trim_start().starts_with('"')))
    })
}

/// Every plain test of the repo's own packages (`examples/*` and `compiler/tests/*` with a `siq.toml`) and of the single files of `examples`
/// has the same verdict natively and on the interpreter, and a failing test the same message.
#[test]
fn every_test_of_the_repos_packages_has_the_interpreters_verdict() {
    let root = common::root();
    let mut jobs: Vec<(String, PathBuf, Option<String>)> = Vec::new();
    for base in ["examples", "compiler/tests"] {
        let mut names: Vec<_> = std::fs::read_dir(root.join(base)).unwrap().map(|e| e.unwrap().path()).collect();
        names.sort();
        for p in names {
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() && p.join("siq.toml").is_file() && !SLOW.contains(&name.as_str()) {
                let mut found = false;
                let mut stack = vec![p.clone()];
                while let Some(d) = stack.pop() {
                    for e in std::fs::read_dir(&d).unwrap() {
                        let e = e.unwrap().path();
                        if e.is_dir() {
                            stack.push(e);
                        } else if e.extension().is_some_and(|x| x == "sq") && has_tests(&std::fs::read_to_string(&e).unwrap_or_default()) {
                            found = true;
                        }
                    }
                }
                if found {
                    jobs.push((format!("{base}/{name}"), p, None));
                }
            } else if base == "examples" && p.extension().is_some_and(|x| x == "sq") && has_tests(&std::fs::read_to_string(&p).unwrap_or_default()) {
                jobs.push((format!("{base}/{name}"), p.clone(), Some(name)));
            }
        }
    }
    let results = common::parallel(&jobs, |(label, path, file)| {
        let work = scratch("native-test-repo");
        let args: Vec<&str> = match file {
            Some(f) => {
                std::fs::copy(path, work.join(f)).unwrap();
                vec!["test", f.as_str(), "--jobs", "4"]
            }
            None => {
                copy_dir(path, &work);
                vec!["test", "--jobs", "4"]
            }
        };
        let interp = siq_in(&work, &args);
        let mut native_args = args.clone();
        native_args.push("--native");
        let native = siq_in(&work, &native_args);
        (label.clone(), interp, native)
    });
    let mut compared = 0;
    let mut native_tests = 0;
    for (label, a, b) in results {
        // a package that is a fixture of another test (it does not build alone) is not one of `siq test`'s
        if !a.stdout.contains(" passed, ") || (a.stdout.contains("0 passed, 1 failed") && a.stdout.lines().count() <= 3) {
            continue;
        }
        assert_eq!(a.status, b.status, "{label}:\n{}{}\n---\n{}{}", a.stdout, a.stderr, b.stdout, b.stderr);
        let (mut va, mut vb) = (verdicts(&a), verdicts(&b));
        va.sort();
        vb.sort();
        assert_eq!(va, vb, "{label}: the verdicts differ");
        assert_eq!(counts(&a), counts(&b), "{label}");
        native_tests += b.stdout.matches(", native)").count();
        compared += 1;
    }
    assert!(compared >= 6, "{compared} packages compared");
    assert!(native_tests >= 40, "{native_tests} tests ran natively");
}

// ---- several `siq test --native` at once (an agent or a CI runs commands side by side): the program, its key and the files of the children are one run's own.

fn tiny(i: usize) -> String {
    format!("fn f{i}(n: Int) -> Int {{\n    n + {i}\n}}\n\ntest \"t{i}\" {{\n    assert f{i}(1) == {}\n}}\n", 1 + i)
}

/// Every one of `runs` (directory, arguments, expected file and test name) is started at the same moment.
fn together(runs: &[(PathBuf, Vec<String>)]) -> Vec<Out> {
    together_keeping(runs, &common::cache_dir())
}

/// `together` with the directory the runs keep their programs in.
fn together_keeping(runs: &[(PathBuf, Vec<String>)], cache: &Path) -> Vec<Out> {
    let gate = std::sync::Barrier::new(runs.len());
    std::thread::scope(|s| {
        let hs: Vec<_> = runs
            .iter()
            .map(|(dir, args)| {
                let gate = &gate;
                s.spawn(move || {
                    gate.wait();
                    let a: Vec<&str> = args.iter().map(|x| x.as_str()).collect();
                    siq_in_env(dir, &a, "SIQ_CACHE_DIR", cache.as_os_str())
                })
            })
            .collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    })
}

fn args(a: &[&str]) -> Vec<String> {
    a.iter().map(|s| s.to_string()).collect()
}

#[test]
fn eight_runs_on_different_files_of_one_directory_do_not_disturb_each_other() {
    let dir = scratch("native-test-par");
    for i in 1..=8 {
        std::fs::write(dir.join(format!("t{i}.sq")), tiny(i)).unwrap();
    }
    for round in 0..5 {
        let runs: Vec<_> = (1..=8).map(|i| (dir.clone(), args(&["test", "--native", &format!("t{i}.sq")]))).collect();
        for (k, o) in together(&runs).iter().enumerate() {
            let i = k + 1;
            assert_eq!(o.status, 0, "round {round} file {i}: {}{}", o.stdout, o.stderr);
            assert!(o.stdout.contains(&format!("ok    t{i}.sq \"t{i}\"")) && o.stdout.contains(", native)"), "round {round} file {i}: {}{}", o.stdout, o.stderr);
            assert!(o.stderr.contains("1 of 1 tests ran natively"), "round {round} file {i}: {}", o.stderr);
        }
        // every run took its directory away again, and the one that left last took `target`
        assert!(!dir.join("target").exists(), "round {round}: target is still there");
    }
}

#[test]
fn several_runs_on_one_file_at_once_each_run_their_own_program() {
    let dir = project(SRC);
    let runs: Vec<_> = (0..6).map(|_| (dir.clone(), args(&["test", "t.sq", "--native", "--jobs", "2"]))).collect();
    for o in together(&runs) {
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(counts(&o).starts_with("5 passed, 0 failed"), "{}{}", o.stdout, o.stderr);
        assert_eq!(o.stdout.matches(", native)").count(), 4, "{}", o.stdout);
    }
    assert!(!dir.join("target").exists(), "target is still there");
}

#[test]
fn runs_on_one_package_share_a_kept_program_only_through_an_atomic_move() {
    let dir = package(SRC);
    let cache = scratch("native-test-kept");
    let go = |n: usize| -> Vec<Out> {
        let runs: Vec<_> = (0..n).map(|_| (dir.clone(), args(&["test", "--native"]))).collect();
        together_keeping(&runs, &cache)
    };
    let check = |outs: &[Out], what: &str| {
        for o in outs {
            assert_eq!(o.status, 0, "{what}: {}{}", o.stdout, o.stderr);
            assert!(counts(o).starts_with("5 passed, 0 failed"), "{what}: {}{}", o.stdout, o.stderr);
            assert_eq!(o.stdout.matches(", native)").count(), 4, "{what}: {}{}", o.stdout, o.stderr);
        }
    };
    // nothing is kept yet: all of them build, and one name of the key is left (the others find it there)
    check(&go(5), "cold");
    let kept = || -> (Vec<String>, Vec<String>) {
        let mut programs = Vec::new();
        let mut leftovers = Vec::new();
        for e in std::fs::read_dir(kept_dir(&cache)).unwrap() {
            let n = e.unwrap().file_name().to_string_lossy().to_string();
            if n.starts_with("siq-test-") {
                programs.push(n);
            } else {
                leftovers.push(n);
            }
        }
        (programs, leftovers)
    };
    let (programs, leftovers) = kept();
    assert_eq!(programs.len(), 1, "{programs:?}");
    assert!(leftovers.is_empty(), "files of a run are left: {leftovers:?}");
    // with the program kept, all of them take it
    let warm = go(5);
    check(&warm, "warm");
    assert!(warm.iter().all(|o| o.stderr.contains("program from the cache")), "{}", warm[0].stderr);
    // a run goes on while others build the changed source (and keep it under its own name): every run is whole and agrees with its source
    let mut runs = vec![(dir.clone(), args(&["test", "--native"])); 3];
    std::fs::write(dir.join("src/main.sq"), SRC.replace("== 55", "== 54")).unwrap();
    runs.extend(vec![(dir.clone(), args(&["test", "--native"])); 3]);
    for o in together_keeping(&runs, &cache) {
        assert!(o.status == 0 || o.status == 1, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains(" passed, "), "{}{}", o.stdout, o.stderr);
        assert!(!o.stderr.contains("the native program"), "{}", o.stderr);
    }
    let (programs, leftovers) = kept();
    assert!(programs.len() <= 2, "{programs:?}");
    assert!(leftovers.is_empty(), "files of a run are left: {leftovers:?}");
}

/// A native program that dies of the system before it says anything (here by the exit status of an access violation) is told apart from a failing test: the message names the status and the program stays where it can be looked at.
#[cfg(windows)]
#[test]
fn a_program_that_crashes_before_it_starts_is_reported_as_such_and_kept() {
    let dir = project("use std.proc\n\ntest \"dies\" {\n    proc.exit(-1073741819)\n}\n");
    let o = run(&dir, &["--native"]);
    assert!(
        o.stderr.contains("the test executable crashed with status 0xc0000005 before it started: this is not a failure of your tests; run again; if it repeats, report"),
        "{}{}",
        o.stdout,
        o.stderr
    );
    // started by the compiler itself, with no shell between (the status is the program's own)
    assert!(o.stderr.contains("started directly, with no shell"), "{}", o.stderr);
    let path = o.stderr.split("left at `").nth(1).and_then(|r| r.split('`').next()).unwrap_or_else(|| panic!("no path: {}", o.stderr));
    assert!(dir.join(path).is_file(), "{path} is not kept");
}

// ---- the test programs are started without a shell, and without a variable the system sets

/// A sandbox that hands on a nearly empty environment (no `OS`, no `PATH`): the target of the build is the system's own, so the program is built, started and run natively all the same.
#[test]
fn a_nearly_empty_environment_still_builds_and_runs_natively() {
    let dir = project(SRC);
    let mut c = std::process::Command::new(common::siq());
    c.current_dir(&dir).args(["test", "t.sq", "--native"]).env_clear();
    for k in ["SystemRoot", "TEMP", "TMP", "HOME", "TMPDIR"] {
        if let Some(v) = std::env::var_os(k) {
            c.env(k, v);
        }
    }
    let o = common::out_of(common::output_within(&mut c).unwrap());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(o.stdout.matches(", native)").count(), 4, "{}{}", o.stdout, o.stderr);
}

/// The one directory of kept programs in `cache` (there is one for each package or directory).
fn kept_dir(cache: &Path) -> PathBuf {
    let all: Vec<PathBuf> = std::fs::read_dir(cache.join("native-test")).unwrap().map(|e| e.unwrap().path()).collect();
    assert_eq!(all.len(), 1, "{all:?}");
    all[0].clone()
}

/// The programs `siq test --native` runs are the ones it keeps for the user, whatever `target/` already holds.
#[test]
fn programs_that_come_with_a_package_are_not_the_kept_ones() {
    // (a test that holds under the faults of the simulation too)
    let src = tiny(1);
    let kinds = [&["test", "--native"][..], &["test", "--sim", "--native"][..]];
    let theirs = package(&src);
    let cache = scratch("native-test-theirs");
    for args in kinds {
        let o = siq_in_env(&theirs, args, "SIQ_CACHE_DIR", cache.as_os_str());
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
    }
    let names: Vec<_> = std::fs::read_dir(kept_dir(&cache)).unwrap().map(|e| e.unwrap().file_name()).collect();
    assert_eq!(names.len(), 2, "{names:?}");
    // the same package elsewhere, with other files of those names below `target/`
    let dir = package(&src);
    for at in ["target/native-test", "target/siq-exe"] {
        std::fs::create_dir_all(dir.join(at)).unwrap();
        for name in &names {
            std::fs::write(dir.join(at).join(name), "not a program").unwrap();
        }
    }
    let mine = scratch("native-test-mine");
    for args in kinds {
        let o = siq_in_env(&dir, args, "SIQ_CACHE_DIR", mine.as_os_str());
        assert_eq!(o.status, 0, "{args:?}: {}{}", o.stdout, o.stderr);
        assert!(!o.stderr.contains("program from the cache") && !o.stderr.contains("the native program"), "{args:?}: {}", o.stderr);
    }
}

/// A program `siq` builds and runs itself has a new directory of its own, whatever `target/` already holds.
#[cfg(windows)]
#[test]
fn a_program_that_is_built_and_run_takes_no_library_from_the_package() {
    let dir = scratch("native-test-beside");
    std::fs::write(
        dir.join("t.sq"),
        "use std.fs\n\n@link(\"winmm\")\nextern \"c\" {\n    fn timeGetTime() -> U32\n}\n\nfn main() {\n    let _f = fs.open(\"t.sq\")\n    unsafe {\n        let _t = timeGetTime()\n    }\n    print(\"ran\")\n}\n",
    )
    .unwrap();
    for at in ["target", "target/siq-exe"] {
        std::fs::create_dir_all(dir.join(at)).unwrap();
        std::fs::write(dir.join(at).join("winmm.dll"), "not a library").unwrap();
    }
    let o = siq_in(&dir, &["run", "t.sq"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "ran\n"), "{}", o.stderr);
}

/// A killed `siq test --native` or `siq run` takes the native program it started with it (`SIQ_DIE_WITH_PARENT`): only `siq` is killed here, and the program,
/// which writes a count to a file while it lives, stops writing. The program ends by itself after 40 s, so a failure leaves nothing spinning.
#[cfg(any(windows, target_os = "linux"))]
#[test]
fn a_killed_siq_takes_the_native_program_with_it() {
    killed_in(&scratch("native-test-killed"));
}

/// The same from a directory so deep that the path of the program `siq run` builds in it is past `MAX_PATH`: it is started by `siq` itself there too, not by a shell
/// that outlives it.
#[cfg(windows)]
#[test]
fn a_killed_siq_takes_the_native_program_with_it_from_a_deep_directory() {
    let mut dir = scratch("native-test-deep");
    let long = dir.to_string_lossy().encode_utf16().count();
    // (a directory of 240 characters: the system takes one of at most 257 as the current one)
    if long < 238 {
        dir = dir.join("d".repeat(239 - long));
        std::fs::create_dir_all(&dir).unwrap();
    }
    killed_in(&dir);
}

#[cfg(any(windows, target_os = "linux"))]
fn killed_in(dir: &Path) {
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};
    let beat = |name: &str| dir.join(name).to_string_lossy().replace('\\', "/");
    let body = |file: &str| format!("    let start = time.now()\n    var n = 0\n    while time.elapsed(start).nanos() < 40000000000 {{\n        n += 1\n        let _w = fs.write_text(\"{file}\", \"{{n}}\")\n        time.sleep(time.Duration.from_millis(20))\n    }}\n");
    let test = format!("use std.fs\nuse std.time\n\ntest \"beats\" {{\n{}}}\n", body(&beat("test.beat")));
    // A handle of a file makes `siq run` build the program and run it (9.541).
    let run = format!("use std.fs\nuse std.time\n\nfn main() !fs !time {{\n    let _f = fs.create(\"{}\")\n{}}}\n", beat("handle"), body(&beat("run.beat")));
    std::fs::write(dir.join("t.sq"), test).unwrap();
    std::fs::write(dir.join("r.sq"), run).unwrap();
    for (args, file) in [(vec!["test", "t.sq", "--native"], "test.beat"), (vec!["run", "r.sq"], "run.beat")] {
        let file = dir.join(file);
        let mut siq = Command::new(common::siq()).args(&args).current_dir(dir).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        let start = Instant::now();
        while !file.exists() {
            assert!(siq.try_wait().unwrap().is_none(), "{args:?} ended before its program wrote");
            if start.elapsed() > Duration::from_secs(120) {
                let _ = siq.kill();
                panic!("{args:?}: the program never wrote");
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        siq.kill().unwrap();
        siq.wait().unwrap();
        std::thread::sleep(Duration::from_millis(1000));
        let first = std::fs::read(&file).unwrap_or_default();
        std::thread::sleep(Duration::from_millis(1500));
        let second = std::fs::read(&file).unwrap_or_default();
        assert_eq!(common::text(&first), common::text(&second), "{args:?}: the program goes on after `siq` was killed");
    }
}
