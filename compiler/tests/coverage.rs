//! `siq test --coverage` (7.20): the lines and branches of the program's own files that the tests ran, as text and as JSON, a
//! minimum that sets the status, and what is left out (test blocks, the library, sides that only trap).

mod common;

use common::{Out, scratch, siq_in};
use std::path::{Path, PathBuf};

const SRC: &str = "fn classify(n: Int) -> Str {
    if n < 0 {
        return \"neg\"
    }
    if n == 0 {
        return \"zero\"
    }
    \"pos\"
}

fn unused(n: Int) -> Int {
    n + 1
}

enum Color {
    Red
    Green
    Blue
}

fn name(c: Color) -> Str {
    match c {
        Red => \"r\"
        Green => \"g\"
        Blue => \"b\"
    }
}

fn main() {
    print(classify(1))
}

test \"some of it\" {
    assert classify(-1) == \"neg\"
    assert classify(5) == \"pos\"
    assert name(Color.Red) == \"r\"
    assert name(Color.Green) == \"g\"
}
";

fn project(src: &str) -> PathBuf {
    let dir = scratch("coverage");
    std::fs::write(dir.join("t.sq"), src).unwrap();
    dir
}

fn cov(dir: &Path, args: &[&str]) -> Out {
    let mut a = vec!["test", "t.sq"];
    a.extend_from_slice(args);
    siq_in(dir, &a)
}

/// The report without the lines of the tests (they carry timings).
fn report(o: &Out) -> String {
    let at = o.stdout.find("coverage:").unwrap_or_else(|| panic!("no report:\n{}\n{}", o.stdout, o.stderr));
    o.stdout[at..].to_string()
}

#[test]
fn lines_and_branches_are_counted_per_file() {
    let dir = project(SRC);
    let o = cov(&dir, &["--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("1 passed, 0 failed"), "{}", o.stdout);
    // Not run: `return "zero"` (6), `n + 1` of a function nothing calls (12), the `Blue` arm (25) and `main`'s body (30). The
    // branch at 5 never found n == 0, the match at 22 never found Blue, so those are the branches not taken; the test's own
    // lines are not counted at all.
    assert_eq!(
        report(&o),
        "coverage:\n  t.sq: lines 7/11 (63.6%), branches 6/8 (75.0%)\n    lines not run: 6, 12, 25, 30\n    branches not taken at lines: 5, 22\n  total: lines 7/11 (63.6%), branches 6/8 (75.0%)\n"
    );
}

#[test]
fn json_has_the_same_numbers() {
    let dir = project(SRC);
    let o = cov(&dir, &["--coverage", "--json"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let at = o.stdout.find("\"coverage\":").expect("a coverage object");
    assert_eq!(
        &o.stdout[at..],
        "\"coverage\":{\"files\":[{\"file\":\"t.sq\",\"lines\":{\"total\":11,\"covered\":7,\"percent\":63.6,\"missed\":[6,12,25,30]},\"branches\":{\"total\":8,\"covered\":6,\"percent\":75.0,\"missed\":[5,22]}}],\"total\":{\"lines\":{\"total\":11,\"covered\":7,\"percent\":63.6},\"branches\":{\"total\":8,\"covered\":6,\"percent\":75.0}}}}\n"
    );
    // without the flag the object is not there, and the text report is not either
    let plain = cov(&dir, &["--json"]);
    assert!(!plain.stdout.contains("coverage"), "{}", plain.stdout);
    assert!(!cov(&dir, &[]).stdout.contains("coverage:"));
}

#[test]
fn a_minimum_sets_the_status() {
    let dir = project(SRC);
    assert_eq!(cov(&dir, &["--coverage-min", "63"]).status, 0);
    let o = cov(&dir, &["--coverage-min=64"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("line coverage is below 64%"), "{}", o.stderr);
    assert!(o.stdout.contains("coverage:"), "a minimum asks for the report too:\n{}", o.stdout);
    let o = cov(&dir, &["--coverage-min", "101"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("percentage from 0 to 100"), "{}", o.stderr);
}

#[test]
fn a_failing_test_still_gets_its_report_and_the_status() {
    let dir = project(&SRC.replace("assert classify(5) == \"pos\"", "assert classify(5) == \"nope\""));
    let o = cov(&dir, &["--coverage"]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains("FAIL") && o.stdout.contains("coverage:"), "{}", o.stdout);
}

#[test]
fn changed_and_coverage_do_not_go_together() {
    let dir = project(SRC);
    let o = cov(&dir, &["--coverage", "--changed"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--coverage cannot be used with --changed"), "{}", o.stderr);
}

#[test]
fn the_library_and_the_tests_are_not_covered_code() {
    // `std.json` and the formatting machinery run, and have thousands of lines and branches: none is in the report, and the
    // closure inside the test is not either.
    let src = "use std.json

fn encode(n: Int) -> Str {
    json.encode(n)
}

test \"json\" {
    let xs = [1, 2].map(|x| x + 1)
    assert encode(xs[0]) == \"2\"
}
";
    let dir = project(src);
    let o = cov(&dir, &["--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(report(&o), "coverage:\n  t.sq: lines 1/1 (100.0%), branches 0/0 (100.0%)\n  total: lines 1/1 (100.0%), branches 0/0 (100.0%)\n");
}

#[test]
fn a_package_reports_each_of_its_files() {
    let dir = scratch("coverage-pkg");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"cp\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), "use pkg.util\n\nfn main() {\n    print(util.twice(2))\n}\n\ntest \"twice\" {\n    assert util.twice(2) == 4\n}\n").unwrap();
    std::fs::write(dir.join("src/util.sq"), "pub fn twice(n: Int) -> Int {\n    n * 2\n}\n\npub fn never(n: Int) -> Int {\n    n * 3\n}\n").unwrap();
    let o = siq_in(&dir, &["test", "--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(
        report(&o),
        "coverage:\n  src/main.sq: lines 0/1 (0.0%), branches 0/0 (100.0%)\n    lines not run: 4\n  src/util.sq: lines 1/2 (50.0%), branches 0/0 (100.0%)\n    lines not run: 6\n  total: lines 1/3 (33.3%), branches 0/0 (100.0%)\n"
    );
}

#[test]
fn methods_nothing_calls_are_lines_not_run() {
    // A method of a plain `impl` counts whether or not anything calls it; a generic function is only there once something
    // instantiates it.
    let src = "struct Counter {
    n: Int
}

impl Counter {
    fn bump(mut self) {
        self.n += 1
    }

    fn reset(mut self) {
        self.n = 0
    }
}

fn first[T](xs: List[T]) -> Opt[T] {
    xs.get(0)
}

test \"bump\" {
    var c = Counter { n: 0 }
    c.bump()
    assert c.n == 1
}
";
    let dir = project(src);
    let o = cov(&dir, &["--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(report(&o), "coverage:\n  t.sq: lines 1/2 (50.0%), branches 0/0 (100.0%)\n    lines not run: 11\n  total: lines 1/2 (50.0%), branches 0/0 (100.0%)\n");
}

#[test]
fn branches_of_and_or_and_of_each_instance_of_a_generic() {
    let src = "fn both(a: Bool, b: Bool) -> Bool {
    a and b
}

fn flag(x: Bool) -> Int {
    let ok = x
    if ok {
        return 1
    }
    2
}

fn pick[T](a: T, b: T, first: Bool) -> T {
    if first {
        a
    } else {
        b
    }
}

fn never(a: Bool) -> Bool {
    not a
}

test \"t\" {
    assert both(true, true)
    assert flag(true) == 1
    assert pick(1, 2, true) == 1
    assert pick(\"a\", \"b\", false) == \"b\"
}
";
    let dir = project(src);
    let o = cov(&dir, &["--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // `a and b` is a branch on line 2 (a was never false); the `if ok` on line 7 has its own line though `ok` was made on line 6;
    // `pick` ran twice, once for each side, so each of its two instances took one of two sides.
    assert_eq!(
        report(&o),
        "coverage:\n  t.sq: lines 4/6 (66.6%), branches 4/8 (50.0%)\n    lines not run: 10, 22\n    branches not taken at lines: 2, 7, 14\n  total: lines 4/6 (66.6%), branches 4/8 (50.0%)\n"
    );
}

#[test]
fn a_dependency_is_not_part_of_the_report() {
    let dir = scratch("coverage-dep");
    std::fs::create_dir_all(dir.join("dep/src")).unwrap();
    std::fs::create_dir_all(dir.join("app/src")).unwrap();
    std::fs::write(dir.join("dep/siq.toml"), "[package]\nname = \"dep\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("dep/src/lib.sq"), "pub fn twice(n: Int) -> Int {\n    n * 2\n}\n\npub fn never(n: Int) -> Int {\n    n * 3\n}\n").unwrap();
    std::fs::write(dir.join("app/siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[deps]\ndep = { path = \"../dep\" }\n").unwrap();
    std::fs::write(dir.join("app/src/main.sq"), "use dep\n\nfn main() {\n    print(dep.twice(2))\n}\n\ntest \"twice\" {\n    assert dep.twice(2) == 4\n}\n").unwrap();
    let o = siq_in(&dir.join("app"), &["test", "--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let want = "coverage:\n  src/main.sq: lines 0/1 (0.0%), branches 0/0 (100.0%)\n    lines not run: 4\n  total: lines 0/1 (0.0%), branches 0/0 (100.0%)\n";
    assert_eq!(report(&o), want);
    // the same with the dependency inside the package's directory
    let inner = dir.join("app2");
    std::fs::create_dir_all(inner.join("src")).unwrap();
    std::fs::create_dir_all(inner.join("dep/src")).unwrap();
    std::fs::copy(dir.join("dep/siq.toml"), inner.join("dep/siq.toml")).unwrap();
    std::fs::copy(dir.join("dep/src/lib.sq"), inner.join("dep/src/lib.sq")).unwrap();
    std::fs::copy(dir.join("app/src/main.sq"), inner.join("src/main.sq")).unwrap();
    std::fs::write(inner.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[deps]\ndep = { path = \"dep\" }\n").unwrap();
    let o = siq_in(&inner, &["test", "--coverage"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert_eq!(report(&o), want);
}

// ---------------------------------------------------------------------------------------------- native, lcov, jobs, merging

/// A program with most of what a branch can be: an `if` chain, a `match` on an enum, on integers and on text, a loop, a `for`, `and`/`or`,
/// a generic function, a method, a recursion, a closure and a function nothing calls; two plain tests and a property.
const RICH: &str = "enum Kind {
    A
    B
    C
    D
}

fn label(k: Kind) -> Str {
    match k {
        A => \"a\"
        B => \"b\"
        C => \"c\"
        D => \"d\"
    }
}

fn word(n: Int) -> Str {
    match n {
        1 => \"one\"
        2 => \"two\"
        _ => \"many\"
    }
}

fn fib(n: Int) -> Int {
    if n < 2 {
        return n
    }
    fib(n - 1) + fib(n - 2)
}

fn sum_to(n: Int) -> Int {
    var t = 0
    var i = 0
    while i < n {
        t += i
        i += 1
    }
    t
}

fn count(s: Str) -> Int {
    var c = 0
    for w in s.split(\" \") {
        if w != \"\" and w != \"-\" {
            c += 1
        }
    }
    c
}

fn pick[T](a: T, b: T, first: Bool) -> T {
    if first {
        a
    } else {
        b
    }
}

struct Acc {
    n: Int
}

impl Acc {
    fn add(mut self, k: Int) {
        if k > 0 or self.n == 0 {
            self.n += k
        }
    }

    fn reset(mut self) {
        self.n = 0
    }
}

fn never(x: Int) -> Int {
    x * 7
}

test \"values\" {
    assert label(Kind.A) == \"a\"
    assert label(Kind.C) == \"c\"
    assert word(1) == \"one\"
    assert word(9) == \"many\"
    assert fib(10) == 55
    assert sum_to(5) == 10
    assert count(\"a  b - c\") == 3
    assert pick(1, 2, true) == 1
    assert pick(\"x\", \"y\", false) == \"y\"
}

test \"acc\" {
    var a = Acc { n: 0 }
    a.add(3)
    a.add(-1)
    assert a.n == 3
    let xs = [1, 2, 3].map(|x| x * 2)
    assert xs[2] == 6
}

prop \"fib of two\" (n: Int) {
    assert fib(2) == 1 and n == n
}
";

const ANDOR: &str = "fn both(a: Bool, b: Bool) -> Bool {
    a and b
}

fn flag(x: Bool) -> Int {
    let ok = x
    if ok {
        return 1
    }
    2
}

fn pick[T](a: T, b: T, first: Bool) -> T {
    if first {
        a
    } else {
        b
    }
}

fn never(a: Bool) -> Bool {
    not a
}

test \"t\" {
    assert both(true, true)
    assert flag(true) == 1
    assert pick(1, 2, true) == 1
    assert pick(\"a\", \"b\", false) == \"b\"
}
";


/// Tasks, a test that waits, a replaced file system, a branch inside a closure and a `main` that returns a `Res`.
const TASKS: &str = "use std.task
use std.fs

fn worker(n: Int) -> Int {
    if n > 2 {
        return n * 2
    }
    n
}

fn load(path: Str) -> Int {
    match fs.read_text(path) {
        ok(t) => t.len()
        err(_) => 0 - 1
    }
}

fn scale(xs: List[Int], k: Int) -> List[Int] {
    xs.map(|x| if x > 1 { x * k } else { x })
}

fn main() -> Res[(), Str] {
    print(worker(1))
    ok(())
}

test \"tasks\" {
    task.pool(2)
    let total = task.scope(|s| {
        let a = s.spawn(|| worker(5))
        let b = s.spawn(|| worker(1))
        a.join() + b.join()
    })
    assert total == 11
}

test \"sleeps\" {
    task.sleep(1)
    assert worker(3) == 6
}

test \"memory fs\" {
    with fs = fs.memory() {
        let _w = fs.write_text(\"a.txt\", \"hello\")
        assert load(\"a.txt\") == 5
        assert load(\"missing\") == -1
    }
}

test \"closure branch\" {
    assert scale([1, 2, 3], 2) == [1, 4, 6]
}
";

/// What waits in the program, and tests that wait.
const WAITS: &str = "use std.task

fn work(n: Int) -> Int {
    if n > 2 {
        task.sleep(1)
    }
    n + 1
}

fn both(a: Int, b: Int) -> Int {
    task.scope(|s| {
        let x = s.spawn(|| work(a))
        let y = s.spawn(|| work(b))
        x.join() + y.join()
    })
}

test \"joins\" {
    task.pool(4)
    assert both(1, 5) == 8
    let t = task.scope(|s| {
        let h = s.spawn(|| both(3, 1))
        h.join()
    })
    assert t == 6
}
";

/// The lines of a test that waits are left out as those of another one are, and whether a task was done when it was joined is neither a branch nor a
/// run of the line: the report does not depend on the threads.
#[test]
fn a_wait_is_no_branch_and_a_test_that_waits_is_left_out() {
    let dir = project(WAITS);
    for native in [false, true] {
        for _ in 0..4 {
            let mut args = vec!["--lcov", "w.info"];
            if native {
                args.push("--native");
            }
            let o = cov(&dir, &args);
            assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
            let info = std::fs::read_to_string(dir.join("w.info")).unwrap().replace("\r\n", "\n");
            let rows: Vec<&str> = info.lines().filter(|l| l.starts_with("DA:") || l.starts_with("BRDA:")).collect();
            assert_eq!(rows, ["DA:4,4", "DA:5,2", "DA:7,4", "DA:11,2", "DA:12,2", "DA:13,2", "DA:14,2", "BRDA:4,0,0,2", "BRDA:4,0,1,2"], "native {native}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_native_run_counts_what_the_interpreter_counts() {
    for (name, src) in [("some", SRC), ("rich", RICH), ("andor", ANDOR), ("tasks", TASKS)] {
        let dir = project(src);
        let a = cov(&dir, &["--coverage"]);
        let b = cov(&dir, &["--coverage", "--native"]);
        assert_eq!(a.status, 0, "{name}: {}{}", a.stdout, a.stderr);
        assert_eq!(b.status, 0, "{name}: {}{}", b.stdout, b.stderr);
        assert_eq!(report(&a), report(&b), "{name}: native and interpreter disagree");
        // the same in JSON, and in the tracefile line for line (the counts too: both count each time a block runs)
        let ja = cov(&dir, &["--coverage", "--json"]);
        let jb = cov(&dir, &["--coverage", "--json", "--native"]);
        let at = |o: &Out| o.stdout[o.stdout.find("\"coverage\":").unwrap()..].to_string();
        assert_eq!(at(&ja), at(&jb), "{name}");
        cov(&dir, &["--lcov", "a.info"]);
        cov(&dir, &["--lcov", "b.info", "--native"]);
        let la = std::fs::read_to_string(dir.join("a.info")).unwrap();
        let lb = std::fs::read_to_string(dir.join("b.info")).unwrap();
        assert_eq!(la, lb, "{name}: the tracefiles differ");
        // the native program leaves nothing behind
        assert!(!dir.join("target/cover").exists(), "{name}: target/cover is still there");
    }
}

#[test]
fn a_test_that_fails_natively_is_run_again_for_its_message() {
    let src = SRC.replace("assert classify(5) == \"pos\"", "assert classify(5) == \"nope\"");
    let dir = project(&src);
    let a = cov(&dir, &["--coverage"]);
    let b = cov(&dir, &["--coverage", "--native"]);
    assert_eq!(b.status, 1, "{}{}", b.stdout, b.stderr);
    assert!(b.stdout.contains("FAIL") && b.stdout.contains("assertion failed"), "{}", b.stdout);
    assert_eq!(report(&a), report(&b));
}

#[test]
fn native_with_coverage_refuses_sim_and_changed() {
    let dir = project(SRC);
    // (`--native` alone runs the tests natively without counters: `native_test.rs`)
    let o = cov(&dir, &["--native"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(!o.stdout.contains("coverage:"), "{}", o.stdout);
    let o = cov(&dir, &["--coverage", "--native", "--sim"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    let o = cov(&dir, &["--lcov"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains("--lcov needs a file name"), "{}", o.stderr);
}

/// The structure of a tracefile, and its totals: (lines found, lines hit, branches found, branches hit) over all files.
fn check_lcov(text: &str) -> (usize, usize, usize, usize) {
    assert!(text.ends_with("end_of_record\n"), "{text}");
    let mut total = (0, 0, 0, 0);
    let mut lines = text.lines().peekable();
    while lines.peek().is_some() {
        assert_eq!(lines.next().unwrap(), "TN:");
        let sf = lines.next().unwrap();
        assert!(sf.starts_with("SF:") && sf.len() > 3, "{sf}");
        let (mut da, mut hit, mut last) = (0, 0, 0);
        while lines.peek().unwrap().starts_with("DA:") {
            let (l, c) = lines.next().unwrap()[3..].split_once(',').expect("DA:line,count");
            let (l, c): (usize, usize) = (l.parse().unwrap(), c.parse().unwrap());
            assert!(l > last, "DA lines ascend and are unique: {l} after {last}");
            last = l;
            da += 1;
            hit += (c > 0) as usize;
        }
        assert_eq!(lines.next().unwrap(), format!("LF:{da}"));
        assert_eq!(lines.next().unwrap(), format!("LH:{hit}"));
        let (mut br, mut taken) = (0, 0);
        let mut seen = std::collections::HashSet::new();
        while lines.peek().unwrap().starts_with("BRDA:") {
            let f: Vec<usize> = lines.next().unwrap()[5..].split(',').map(|x| x.parse().unwrap()).collect();
            assert_eq!(f.len(), 4);
            assert!(seen.insert((f[0], f[1], f[2])), "a branch given twice");
            br += 1;
            taken += (f[3] > 0) as usize;
        }
        assert_eq!(lines.next().unwrap(), format!("BRF:{br}"));
        assert_eq!(lines.next().unwrap(), format!("BRH:{taken}"));
        assert_eq!(lines.next().unwrap(), "end_of_record");
        total = (total.0 + da, total.1 + hit, total.2 + br, total.3 + taken);
    }
    total
}

#[test]
fn lcov_writes_a_tracefile() {
    let dir = project(SRC);
    let o = cov(&dir, &["--lcov", "out.info"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    // `--lcov` asks for the report too
    assert!(o.stdout.contains("coverage:"), "{}", o.stdout);
    let text = std::fs::read_to_string(dir.join("out.info")).unwrap();
    // the same numbers as the report: lines 7/11, branches 6/8
    assert_eq!(check_lcov(&text), (11, 7, 8, 6), "{text}");
    assert!(text.starts_with("TN:\nSF:t.sq\nDA:2,"), "{text}");
    // a line not run, and a side of the `if` at line 5 that was never taken
    assert!(text.contains("\nDA:6,0\n"), "{text}");
    assert!(text.contains("\nBRDA:5,0,0,1\nBRDA:5,0,1,0\n"), "{text}");
    assert!(text.ends_with("BRF:8\nBRH:6\nend_of_record\n"), "{text}");
    // a package: one record for each file, the paths as the report has them
    let dir = scratch("coverage-lcov-pkg");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"cp\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), "use pkg.util\n\nfn main() {\n    print(util.twice(2))\n}\n\ntest \"twice\" {\n    assert util.twice(2) == 4\n}\n").unwrap();
    std::fs::write(dir.join("src/util.sq"), "pub fn twice(n: Int) -> Int {\n    n * 2\n}\n\npub fn never(n: Int) -> Int {\n    n * 3\n}\n").unwrap();
    let o = siq_in(&dir, &["test", "--lcov=cov.info"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = std::fs::read_to_string(dir.join("cov.info")).unwrap();
    assert_eq!(check_lcov(&text), (3, 1, 0, 0), "{text}");
    assert!(text.contains("SF:src/main.sq\n") && text.contains("SF:src/util.sq\n"), "{text}");
    // `lcov` itself, where it is installed, reads it
    if let Ok(o) = std::process::Command::new("lcov").arg("--summary").arg(dir.join("cov.info")).output() {
        let said = String::from_utf8_lossy(&o.stdout).to_string() + &String::from_utf8_lossy(&o.stderr);
        assert!(o.status.success() && said.contains("lines"), "{said}");
    }
}

#[test]
fn jobs_add_up_the_counts() {
    let dir = project(RICH);
    let one = cov(&dir, &["--coverage"]);
    assert_eq!(one.status, 0, "{}{}", one.stdout, one.stderr);
    for extra in [vec!["--jobs", "3"], vec!["--native", "--jobs", "3"], vec!["--native", "--jobs", "1"]] {
        let mut args = vec!["--coverage"];
        args.extend(extra.iter().copied());
        let o = cov(&dir, &args);
        assert_eq!(o.status, 0, "{extra:?}: {}{}", o.stdout, o.stderr);
        assert_eq!(report(&o), report(&one), "{extra:?}");
    }
    // the tests' own lines keep the order of the program
    let o = cov(&dir, &["--coverage", "--native", "--jobs", "2"]);
    let names: Vec<&str> = o.stdout.lines().filter(|l| l.starts_with("ok")).collect();
    assert!(names[0].contains("\"values\"") && names[1].contains("\"acc\"") && names[2].contains("fib of two"), "{}", o.stdout);
}

#[test]
fn test_files_that_use_one_module_are_merged_by_what_each_outcome_did() {
    let dir = scratch("coverage-merge");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"m1\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/lib.sq"), "pub fn sign(n: Int) -> Int {\n    if n > 0 {\n        return 1\n    }\n    if n < 0 {\n        return 0 - 1\n    }\n    0\n}\n").unwrap();
    std::fs::write(dir.join("src/a.sq"), "use pkg.lib\n\ntest \"pos\" {\n    assert lib.sign(5) == 1\n}\n").unwrap();
    std::fs::write(dir.join("src/b.sq"), "use pkg.lib\n\ntest \"neg\" {\n    assert lib.sign(-5) == -1\n}\n").unwrap();
    // each file alone takes some of the four sides; together they take three (`n > 0` both ways, `n < 0` true), not the larger of the two
    for args in [vec!["--coverage"], vec!["--coverage", "--native"]] {
        let mut a = vec!["test", "src/a.sq"];
        a.extend(args.iter().copied());
        let alone = siq_in(&dir, &a);
        assert!(alone.stdout.contains("lib.sq: lines 2/5 (40.0%), branches 1/4 (25.0%)"), "{}{}", alone.stdout, alone.stderr);
        let mut both = vec!["test", "src/a.sq", "src/b.sq"];
        both.extend(args.iter().copied());
        let o = siq_in(&dir, &both);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.contains("src/lib.sq: lines 4/5 (80.0%), branches 3/4 (75.0%)"), "{}", o.stdout);
        assert!(o.stdout.contains("branches not taken at lines: 5"), "{}", o.stdout);
    }
    // the tracefile sums the counts of the lines
    let o = siq_in(&dir, &["test", "src/a.sq", "src/b.sq", "--lcov", "m.info"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let text = std::fs::read_to_string(dir.join("m.info")).unwrap();
    assert_eq!(check_lcov(&text), (5, 4, 4, 3), "{text}");
    assert!(text.contains("\nDA:2,2\n"), "line 2 ran once in each file:\n{text}");
}

#[test]
fn coverage_costs_nothing_when_it_is_not_asked_for() {
    // The counters are a pass that only `--coverage --native` turns on: a program built before and after a native coverage run is the
    // same bytes, and a plain test run has no report.
    let dir = project(SRC);
    let build = |out: &str| {
        let o = siq_in(&dir, &["build", "t.sq", "-o", out]);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
        std::fs::read(dir.join(out)).unwrap()
    };
    let before = build("one.bin");
    assert_eq!(cov(&dir, &["--coverage", "--native"]).status, 0);
    let after = build("two.bin");
    assert!(before == after, "a build changed after a native coverage run");
    // and a plain build has neither the driver nor the counters: nothing of `std.covrt` is in it
    assert!(!before.windows(12).any(|w| w == b"cover driver"), "the driver of --native is in a plain build");
    assert!(!cov(&dir, &[]).stdout.contains("coverage"));
}
