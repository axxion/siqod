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
