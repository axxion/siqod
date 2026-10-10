//! Property tests: generated inputs, shrinking, reports.

use siqod::driver;
use siqod::interp::{self, TestOutcome};
use siqod::lower::Options;
use siqod::source::SourceFile;

fn run(src: &'static str) -> Vec<TestOutcome> {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            panic!("{}", siqod::diag::render_human(&diags, &file));
        };
        interp::run_tests(&prog, &cx)
    })
}

fn error(t: &TestOutcome) -> &str {
    &t.result.as_ref().unwrap_err().msg
}

const PASSING: &str = "@derive(Eq)\nstruct P {\n    x: Int\n    tag: Str\n}\nenum Shape {\n    Dot\n    Circle(Float)\n    Rect(Int, Int)\n}\nfn area(s: Shape) -> Float {\n    match s {\n        Shape.Dot => 0.0\n        Shape.Circle(r) => r * r\n        Shape.Rect(_, _) => 1.0\n    }\n}\nprop \"sort is idempotent\" (xs: List[Int]) {\n    var a = xs\n    a.sort()\n    var b = a\n    b.sort()\n    assert a == b\n}\nprop \"structs compare to themselves\" (p: P, q: (Bool, Char)) {\n    assert p == p\n    assert q == q\n}\nprop \"areas are not negative\" (s: Shape) {\n    match s {\n        Shape.Rect(w, h) => {\n            assert w - w == h - h\n        }\n        _ => {\n            assert area(s) >= 0.0\n        }\n    }\n}\nprop \"maps keep what is inserted\" (m: Map[Str, Int], k: Str, v: Int) {\n    var n = m\n    let _old = n.insert(k, v)\n    assert n.get(k) == some(v)\n    assert n.len() >= m.len()\n}\nprop \"narrow integers stay in range\" (b: U8, i: I8) {\n    assert b >= 0 and b <= 255\n    assert i >= -128 and i <= 127\n}\n";

#[test]
fn passing_properties_run_every_case() {
    let out = run(PASSING);
    assert_eq!(out.len(), 5);
    for t in &out {
        assert!(t.result.is_ok(), "{}: {}", t.name, error(t));
        assert_eq!(t.cases, Some(siqod::prop::CASES));
    }
}

#[test]
fn failures_shrink_to_a_minimal_input() {
    let out = run("prop \"small\" (x: Int) {\n    assert x < 100\n}\nprop \"short lists\" (xs: List[Int]) {\n    assert xs.len() < 3\n}\nprop \"no z\" (s: Str) {\n    assert not s.contains(\"z\")\n}\n");
    assert!(error(&out[0]).starts_with("falsified by x = 100 "), "{}", error(&out[0]));
    assert!(error(&out[1]).starts_with("falsified by xs = [0, 0, 0] "), "{}", error(&out[1]));
    assert!(error(&out[2]).starts_with("falsified by s = \"z\" "), "{}", error(&out[2]));
    assert!(error(&out[0]).ends_with("assertion failed"));
}

#[test]
fn runs_are_reproducible() {
    let src = "prop \"p\" (xs: List[Int], s: Str) {\n    assert xs.len() + s.len() < 6\n}\n";
    let (a, b) = (run(src), run(src));
    assert_eq!(error(&a[0]), error(&b[0]));
    // Plain tests report no cases.
    assert_eq!(run("test \"t\" {\n    assert 1 == 1\n}\n")[0].cases, None);
}

#[test]
fn ungeneratable_types_are_reported() {
    let out = run("prop \"f\" (f: |Int| -> Int) {\n    assert f(1) == f(1)\n}\n");
    assert_eq!(error(&out[0]), "cannot generate values of type `|Int| -> Int`");
}
