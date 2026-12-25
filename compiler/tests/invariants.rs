//! 6.5: a struct invariant holds after every change made through a field (`docs/design.md`, "Invariants and mutation"), on the
//! interpreter, natively and as a wasm module, optimized and not.

mod common;

use std::process::Command;

const R: &str = "struct R {\n    lo: Int\n    hi: Int\n    invariant lo <= hi\n}\n";

/// What a program printed, and the message of its trap.
type Seen = (String, Option<String>);

fn seen(o: common::Out) -> Seen {
    let trap = (o.status != 0).then(|| common::trap_message(&o.stderr));
    (o.stdout, trap)
}

fn native(src: &str, flags: &[&str]) -> Seen {
    let exe = common::build_exe("t", src, flags).unwrap_or_else(|e| panic!("{src}\n{e}"));
    seen(common::out_of(common::run_exe(&exe, &[])))
}

fn wasm(src: &str) -> Option<Seen> {
    if !Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        return None;
    }
    let bytes = common::build_target("t.sq", src, "wasm", false).unwrap_or_else(|| panic!("does not check:\n{src}")).unwrap_or_else(|e| panic!("{src}\n{e:?}"));
    let dir = common::scratch("invariants-wasm");
    std::fs::write(dir.join("t.wasm"), bytes).unwrap();
    let mut c = Command::new("node");
    c.current_dir(&dir).arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg("t.wasm");
    let o = seen(common::run_limited(c, 180));
    let _ = std::fs::remove_dir_all(&dir);
    Some(o)
}

/// Every backend prints `out` and ends normally (`trap` `None`) or traps with a message that holds `trap`.
fn expect(src: &str, out: &str, trap: Option<&str>) {
    let mut rows = vec![];
    for flags in [&[][..], &["--no-opt"][..]] {
        let (o, t) = common::interp_full(src, flags).unwrap_or_else(|| panic!("does not check:\n{src}"));
        rows.push((format!("interpreter {flags:?}"), (o, t)));
        rows.push((format!("native {flags:?}"), native(src, flags)));
    }
    if let Some(s) = wasm(src) {
        rows.push(("wasm".to_string(), s));
    }
    for (who, (o, t)) in rows {
        assert_eq!(o, out, "{who} {t:?}\n{src}");
        match trap {
            None => assert!(t.is_none(), "{who}: {t:?}\n{src}"),
            Some(m) => assert!(t.as_deref().is_some_and(|t| t.contains(m)), "{who}: {t:?}, wanted {m}\n{src}"),
        }
    }
}

#[test]
fn assigning_a_field_tests_the_invariant() {
    let bad = Some("invariant #1 of `R` failed");
    expect(&format!("{R}fn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    print(p.lo)\n    p.hi = -1\n    print(p.hi)\n}}\n"), "0\n", bad);
    expect(&format!("{R}fn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    p.lo += 3\n    print(p.lo)\n    p.lo += 3\n    print(p.lo)\n}}\n"), "3\n", bad);
}

#[test]
fn one_statement_is_one_change() {
    expect(&format!("{R}fn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    (p.lo, p.hi) = (10, 20)\n    print(p.lo + p.hi)\n    p.lo = 30\n}}\n"), "30\n", Some("of `R`"));
}

#[test]
fn every_struct_on_the_path_is_tested() {
    let w = "struct W {\n    r: R\n    cap: Int\n    invariant r.hi <= cap\n}\n";
    let main = "fn main() {\n    var w = W { r: R { lo: 0, hi: 5 }, cap: 10 }\n    w.r.hi = 8\n    print(w.r.hi)\n";
    expect(&format!("{R}{w}{main}    w.r.lo = 100\n}}\n"), "8\n", Some("of `R`"));
    expect(&format!("{R}{w}{main}    w.r.hi = 99\n}}\n"), "8\n", Some("of `W`"));
}

#[test]
fn elements_of_collections() {
    let b = "struct B {\n    v: Int\n    invariant v > 0\n}\n";
    let bad = Some("of `B`");
    expect(&format!("{b}fn main() {{\n    var xs = [B {{ v: 1 }}, B {{ v: 2 }}]\n    xs[1].v = 7\n    print(xs[1].v)\n    var i = 0\n    xs[i].v -= 1\n}}\n"), "7\n", bad);
    expect(&format!("{b}fn main() {{\n    var m: Map[Str, B] = Map.new()\n    let _p = m.insert(\"k\", B {{ v: 1 }})\n    print(1)\n    m[\"k\"].v = -1\n}}\n"), "1\n", bad);
}

#[test]
fn a_change_inside_a_field() {
    let s = "struct S {\n    xs: List[Int]\n    m: Map[Str, Int]\n    name: Str\n    invariant xs.len() > 0\n    invariant m.len() < 2\n    invariant name.len() < 5\n}\nfn make() -> S {\n    var m: Map[Str, Int] = Map.new()\n    let _p = m.insert(\"a\", 1)\n    S { xs: [1], m: m, name: \"ab\" }\n}\n";
    let main = |last: &str| format!("{s}fn main() {{\n    var p = make()\n    p.xs[0] = 4\n    p.xs.push(5)\n    p.m[\"a\"] += 1\n    p.name += \"c\"\n    print(\"{{p.xs[0]}} {{p.m[\"a\"]}} {{p.name}}\")\n    {last}\n}}\n");
    expect(&main("p.xs.clear()"), "4 2 abc\n", Some("invariant #1 of `S`"));
    expect(&main("p.m[\"b\"] = 2"), "4 2 abc\n", Some("invariant #2 of `S`"));
    expect(&main("p.name += \"defg\""), "4 2 abc\n", Some("invariant #3 of `S`"));
    expect(&main("let _x = p.xs.pop()\n    let _y = p.xs.pop()"), "4 2 abc\n", Some("invariant #1 of `S`"));
}

#[test]
fn a_mut_argument_is_a_change_once_the_call_returns() {
    let f = "fn set(mut x: Int, v: Int) {\n    x = v\n}\nfn both(mut a: Int, mut b: Int) {\n    a += 10\n    b += 10\n}\n";
    expect(&format!("{R}{f}fn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    both(mut p.lo, mut p.hi)\n    print(\"{{p.lo}} {{p.hi}}\")\n    set(mut p.hi, -5)\n    print(0)\n}}\n"), "10 15\n", Some("of `R`"));
    let b = "struct B {\n    v: Int\n    invariant v > 0\n}\n";
    expect(&format!("{b}{f}fn main() {{\n    var xs = [B {{ v: 1 }}, B {{ v: 2 }}]\n    set(mut xs[1].v, 9)\n    print(xs[1].v)\n    set(mut xs[0].v, 0)\n}}\n"), "9\n", Some("of `B`"));
}

#[test]
fn a_method_with_mut_self_may_break_the_invariant_until_it_returns() {
    let s = "struct S {\n    keys: List[Int]\n    vals: List[Int]\n    invariant keys.len() == vals.len()\n}\nimpl S {\n    fn add(mut self, k: Int, v: Int) {\n        self.keys.push(k)\n        self.vals.push(v)\n    }\n    fn half(mut self, k: Int) {\n        self.keys.push(k)\n    }\n    fn shift(mut self) {\n        self.keys.push(0)\n        defer self.vals.push(0)\n        print(self.keys.len())\n    }\n}\nfn both(mut s: S) {\n    s.keys.push(2)\n    s.vals.push(3)\n}\n";
    expect(&format!("{s}fn main() {{\n    var p = S {{ keys: [], vals: [] }}\n    p.add(1, 2)\n    both(mut p)\n    p.shift()\n    print(p.vals.len())\n    p.half(1)\n    print(0)\n}}\n"), "3\n3\n", Some("of `S`"));
    let m = "impl R {\n    fn up(mut self) {\n        self.lo += 10\n        self.hi += 10\n    }\n}\n";
    expect(&format!("{R}{m}fn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    p.up()\n    print(p.hi)\n}}\n"), "15\n", None);
}

#[test]
fn a_broken_value_never_leaves_a_method() {
    let head = "fn no() -> Res[Int, Str] {\n    err(\"x\")\n}\nfn take(r: R) -> Int {\n    r.lo\n}\n";
    let bad = Some("of `R`");
    for body in [
        // an early return
        "fn f(mut self) -> Int {\n        self.lo = 10\n        if self.hi < 10 {\n            return 1\n        }\n        self.hi = 20\n        0\n    }",
        // `?`
        "fn f(mut self) -> Res[Int, Str] {\n        self.lo = 10\n        let v = no()?\n        self.hi = 20\n        ok(v)\n    }",
        // a copy
        "fn f(mut self) {\n        self.lo = 10\n        let q = self\n        print(q.lo)\n        self.hi = 20\n    }",
        // passed on
        "fn f(mut self) {\n        self.lo = 10\n        print(take(self))\n        self.hi = 20\n    }",
        // another method
        "fn g(self) -> Int {\n        self.lo\n    }\n    fn f(mut self) {\n        self.lo = 10\n        print(self.g())\n        self.hi = 20\n    }",
        // a closure
        "fn f(mut self) {\n        self.lo = 10\n        let g = || self.lo\n        print(g())\n        self.hi = 20\n    }",
    ] {
        let src = format!("{R}{head}impl R {{\n    {body}\n}}\nfn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    print(1)\n    let _r = p.f()\n    print(2)\n}}\n");
        expect(&src, "1\n", bad);
    }
    // reading fields while it is broken is fine
    expect(&format!("{R}impl R {{\n    fn f(mut self) {{\n        self.lo = 10\n        print(self.lo + self.hi)\n        self.hi = 20\n    }}\n}}\nfn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    p.f()\n    print(p.hi)\n}}\n"), "15\n20\n", None);
}

#[test]
fn a_generic_struct() {
    let s = "struct G[T] {\n    xs: List[T]\n    n: Int\n    invariant xs.len() == n\n}\n";
    expect(&format!("{s}fn main() {{\n    var g: G[Str] = G {{ xs: [], n: 0 }}\n    (g.xs, g.n) = ([\"a\"], 1)\n    print(g.n)\n    g.n = 2\n}}\n"), "1\n", Some("of `G`"));
}

fn codes(src: &str) -> Vec<String> {
    common::codes(src)
}

/// How many tests of the first invariant of `name` are left in the code.
fn tests_left(src: &str, name: &str) -> usize {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["sir", "t.sq", "--opt=none"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{src}\n{}{}", o.stdout, o.stderr);
    o.stdout.matches(&format!("invariant #1 of `{name}`")).count()
}

const A: &str = "struct A {\n    a: Int\n    invariant a > 0\n}\n";

#[test]
fn a_proved_change_has_no_test() {
    // the literal is proved too, so no test is left at all
    for body in [
        "fn main() {\n    var p = A { a: 1 }\n    p.a = 5\n    print(p.a)\n}\n",
        "fn f(n: Int) -> Int !nopanic\n    requires n > 0\n{\n    var p = A { a: 1 }\n    p.a = n\n    p.a\n}\nfn main() {\n    print(f(3))\n}\n",
        "impl A {\n    fn reset(mut self) !nopanic {\n        self.a = 1\n    }\n}\nfn main() {\n    var p = A { a: 2 }\n    p.reset()\n    print(p.a)\n}\n",
    ] {
        let src = format!("{A}{body}");
        assert_eq!(tests_left(&src, "A"), 0, "{src}");
        assert!(codes(&src).is_empty(), "{src}{:?}", codes(&src));
    }
    let src = format!("{R}fn main() {{\n    var p = R {{ lo: 0, hi: 5 }}\n    (p.lo, p.hi) = (7, 9)\n    print(p.lo)\n}}\n");
    assert_eq!(tests_left(&src, "R"), 0, "{src}");
    expect(&src, "7\n", None);
}

#[test]
fn nopanic_refuses_a_change_that_is_not_proved() {
    for (head, body) in [
        (A, "fn f(mut p: A, n: Int) !nopanic {\n    p.a = n\n}"),
        (A, "fn f() !nopanic {\n    var p = A { a: 1 }\n    p.a -= 1\n}"),
        (A, "fn f() !nopanic {\n    var p = A { a: 1 }\n    p.a = -1\n}"),
        (A, "fn set(mut x: Int) !nopanic {\n    x = 3\n}\nfn f() !nopanic {\n    var p = A { a: 1 }\n    set(mut p.a)\n}"),
        // the other field is not written, so nothing is known of it
        (R, "fn f() !nopanic {\n    var p = R { lo: 0, hi: 5 }\n    p.hi = 9\n}"),
    ] {
        let src = format!("{head}{body}\nfn main() {{\n}}\n");
        assert!(codes(&src).contains(&"E0512".to_string()), "{src}{:?}", codes(&src));
    }
}

#[test]
fn explicit_type_arguments_still_name_a_changing_method() {
    let s = "struct C {\n    n: Int\n}\nimpl C {\n    fn add[T](mut self, x: T) {\n        self.n += 1\n    }\n}\nstruct W {\n    r: C\n    invariant r.n < 2\n}\n";
    expect(&format!("{s}fn main() {{\n    var w = W {{ r: C {{ n: 0 }} }}\n    w.r.add[Int](1)\n    print(1)\n    w.r.add[Int](1)\n    print(2)\n}}\n"), "1\n", Some("of `W`"));
}

#[test]
fn an_index_with_a_call_runs_once() {
    let s = "struct P {\n    a: Int\n    xs: List[Int]\n    invariant a < 100 and xs.len() < 5\n}\nfn next(mut n: Int) -> Int {\n    n += 1\n    0\n}\n";
    expect(&format!("{s}fn main() {{\n    var ps = [P {{ a: 0, xs: [] }}]\n    var n = 0\n    ps[next(mut n)].a = 1\n    ps[next(mut n)].a += 1\n    ps[next(mut n)].xs.push(1)\n    print(n)\n}}\n"), "3\n", None);
}

/// The index changes a local that the value reads, so what was known of the local is not known of the value.
#[test]
fn a_call_in_the_place_leaves_nothing_proved() {
    let s = format!("{A}fn bump(mut n: Int) -> Int {{\n    n = -5\n    0\n}}\n");
    for change in ["xs[bump(mut n)].a = n", "(xs[bump(mut n)].a, k) = (n, 0)"] {
        let f = |bound: &str| format!("{s}fn f() -> Int{bound} {{\n    var xs = [A {{ a: 1 }}]\n    var n = 1\n    var k = 0\n    {change}\n    xs[0].a + k\n}}\nfn main() {{\n    print(1)\n    print(f())\n}}\n");
        expect(&f(""), "1\n", Some("of `A`"));
        assert!(codes(&f(" !nopanic")).contains(&"E0512".to_string()), "{change} {:?}", codes(&f(" !nopanic")));
    }
}

// ------------------------------------------------------------ 6.5c: every other way a struct comes to exist

const P: &str = "struct A {\n    a: Int\n    invariant a > 0\n}\n";

#[test]
fn a_decoder_returns_an_error_for_a_value_that_breaks_an_invariant() {
    // The one-pass reader, the reader over a parsed value (the spaces and the float send it there), a list, a field of another
    // struct, TOML, and an invariant of the outer struct over the inner one.
    let s = "use std.toml\nstruct J {\n    a: Int\n    invariant a > 0\n}\nstruct O {\n    j: J\n    max: Int\n    invariant j.a <= max\n}\n";
    let main = "fn show[T: Json](r: Res[T, json.Err]) {\n    match r {\n        ok(v) => print(\"ok {v.to_json()}\")\n        err(e) => print(\"err {e}\")\n    }\n}\nfn main() {\n    match json.decode[J](\"\\{\\\"a\\\":0}\") {\n        ok(v) => print(v.a)\n        err(e) => print(\"{e}\".contains(\"invariant #1 of `J`\"))\n    }\n    match json.decode[J](\"\\{ \\\"a\\\" : -1.0 }\") {\n        ok(v) => print(v.a)\n        err(e) => print(\"{e}\".contains(\"invariant #1 of `J`\"))\n    }\n    match json.decode[List[J]](\"[\\{\\\"a\\\":1},\\{\\\"a\\\":0}]\") {\n        ok(v) => print(v.len())\n        err(e) => print(\"{e}\".contains(\"invariant #1 of `J`\"))\n    }\n    match json.decode[O](\"\\{\\\"j\\\":\\{\\\"a\\\":5},\\\"max\\\":4}\") {\n        ok(v) => print(v.max)\n        err(e) => print(\"{e}\".contains(\"invariant #1 of `O`\"))\n    }\n    match toml.decode[J](\"a = 0\") {\n        ok(v) => print(v.a)\n        err(_) => print(\"toml err\")\n    }\n    match json.decode[O](\"\\{\\\"j\\\":\\{\\\"a\\\":3},\\\"max\\\":4}\") {\n        ok(v) => print(v.j.a + v.max)\n        err(e) => print(\"{e}\")\n    }\n}\n";
    let main = &main[main.find("fn main").unwrap()..];
    expect(&format!("{s}{main}"), "true\ntrue\ntrue\ntrue\ntoml err\n7\n", None);
}

#[test]
fn a_default_value_is_tested_like_a_literal() {
    // (A call is not evaluated at check time, so this default is judged only when it runs.)
    let d = "@derive(Default)\nstruct A {\n    a: Int\n    invariant a.abs() > 0\n}\n";
    let bad = Some("invariant #1 of `A` failed");
    expect(&format!("{d}fn main() {{\n    print(1)\n    let x: A = A.default()\n    print(x.a)\n}}\n"), "1\n", bad);
    expect(&format!("{d}fn main() {{\n    print(1)\n    let x: Array[A, 2] = Array.zeroed()\n    print(x[0].a)\n}}\n"), "1\n", bad);
    expect(&format!("{d}fn main() {{\n    print(1)\n    let o: Opt[A] = none\n    print(o.unwrap_or_default().a)\n}}\n"), "1\n", bad);
    expect(&format!("{d}@derive(Default)\nstruct W {{\n    in_: A\n}}\nfn main() {{\n    print(1)\n    print(W.default().in_.a)\n}}\n"), "1\n", bad);
    // A default that holds is made, and `!nopanic` refuses the call (it is tested when it runs).
    let fine = "@derive(Default)\nstruct B {\n    a: Int\n    invariant a >= 0\n}\n";
    expect(&format!("{fine}fn main() {{\n    print(B.default().a)\n}}\n"), "0\n", None);
    let f = |b: &str| format!("{fine}fn f(){b} {{\n    let _x: B = B.default()\n}}\nfn main() {{\n    f()\n}}\n");
    assert!(codes(&f(" !nopanic")).contains(&"E0512".to_string()), "{:?}", codes(&f(" !nopanic")));
}

/// A derived `default()` that no invariant allows is found by `siq check`, as a literal of the same values is.
#[test]
fn a_derived_default_that_breaks_an_invariant_is_a_check_error() {
    let case = |fields: &str, inv: &str| format!("@derive(Default)\nstruct A {{\n{fields}    invariant {inv}\n}}\nfn main() {{}}\n");
    for (fields, inv) in [
        ("    n: Int\n", "n >= 1 and n <= 1000"),
        ("    n: U8\n", "n != 0"),
        ("    f: Float\n", "f > 0.5"),
        ("    b: Bool\n", "b"),
        ("    s: Str\n", "s != \"\""),
        ("    lo: Int\n    hi: Int\n    xs: List[Int]\n", "lo < hi"),
    ] {
        assert_eq!(codes(&case(fields, inv)), ["E0435"], "{inv}");
    }
    // Held by the default, or not decided: a call, a field that is no constant (also one named like a constant of the module).
    for (fields, inv) in [("    n: Int\n", "n >= 0"), ("    s: Str\n", "s.len() > 0"), ("    n: Opt[Int]\n", "n.is_some()")] {
        assert_eq!(codes(&case(fields, inv)), Vec::<String>::new(), "{inv}");
    }
    let shadow = format!("const n = 5\n{}", case("    n: List[Int]\n    m: Int\n", "n.len() == m"));
    assert!(!codes(&shadow).contains(&"E0435".to_string()), "{:?}", codes(&shadow));
    // Without the derive nothing makes the value.
    assert_eq!(codes("struct A {\n    n: Int\n    invariant n > 0\n}\nfn main() {}\n"), Vec::<String>::new());
    // A wrapper of such a struct is reported once, at the struct that is wrong.
    let wrapped = "@derive(Default)\nstruct A {\n    n: Int\n    invariant n > 0\n}\n@derive(Default)\nstruct W {\n    a: A\n}\nfn main() {}\n";
    assert_eq!(codes(wrapped), ["E0435"]);
}

#[test]
fn a_layout_c_struct_has_no_invariant() {
    let s = "@layout(c)\nstruct A {\n    a: Int\n    invariant a > 0\n}\nfn main() {}\n";
    assert_eq!(codes(s), ["E0539"]);
}

/// `siq test --json` in a directory that stays, so that saved inputs are met again.
fn run_tests(dir: &std::path::Path, src: &str) -> String {
    std::fs::write(dir.join("t.sq"), src).unwrap();
    let o = common::siq_in(dir, &["test", "t.sq"]);
    o.stdout + &o.stderr
}

#[test]
fn generated_and_shrunk_inputs_keep_the_invariants() {
    // Every input of the property keeps them, nested ones too; and a failing input shrinks to the smallest valid value.
    let s = "struct A {\n    a: Int\n    invariant a > 0\n}\nstruct R {\n    lo: Int\n    hi: Int\n    invariant lo < hi\n}\nstruct W {\n    xs: List[A]\n    o: Opt[R]\n    m: Map[Int, A]\n    invariant xs.len() < 4\n}\nstruct Big {\n    n: Int\n    invariant n > 100000\n}\nprop \"all\" (w: W, p: (A, R), g: List[Big]) {\n    for x in w.xs {\n        assert x.a > 0\n    }\n    assert w.xs.len() < 4\n    for x in w.m.values() {\n        assert x.a > 0\n    }\n    match w.o {\n        some(r) => assert r.lo < r.hi\n        none => {}\n    }\n    assert p.0.a > 0 and p.1.lo < p.1.hi\n    for b in g {\n        assert b.n > 100000\n    }\n}\nfn main() {}\n";
    let r = common::tests(s);
    assert!(r[0].ok, "{:?}", r[0].error);
    assert_eq!(r[0].cases, Some(100));
    let fail = "struct A {\n    a: Int\n    invariant a > 5\n}\nprop \"small\" (x: A, xs: List[A]) {\n    assert x.a < 0\n}\nfn main() {}\n";
    let r = common::tests(fail);
    let e = r[0].error.clone().unwrap_or_default();
    assert!(e.contains("x = A { a: 6 }, xs = []"), "{e}");
}

#[test]
fn an_invariant_no_value_can_keep_is_said() {
    let s = "struct A {\n    a: Int\n    invariant a != a\n}\nprop \"never\" (x: A) {\n    assert false\n}\nfn main() {}\n";
    let r = common::tests(s);
    let e = r[0].error.clone().unwrap_or_default();
    assert!(!r[0].ok && e.contains("cannot generate values of type `A`") && e.contains("invariant"), "{e}");
}

#[test]
fn a_saved_input_that_breaks_an_invariant_is_refused() {
    let dir = common::scratch("invariants-saved");
    let prop = |bound: i64| format!("struct A {{\n    a: Int\n    invariant a > {bound}\n}}\nprop \"p\" (x: A) {{\n    assert x.a < 3\n}}\nfn main() {{}}\n");
    let first = run_tests(&dir, &prop(0));
    assert!(first.contains("saved: "), "{first}");
    let again = run_tests(&dir, &prop(0));
    assert!(again.contains("(saved input)"), "{again}");
    // The invariant changes: the saved input is refused and the body does not run on it.
    let stale = run_tests(&dir, &prop(1000));
    assert!(stale.contains("a saved input breaks an `invariant`") && !stale.contains("x.a < 3"), "{stale}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fuzz_inputs_keep_the_invariants() {
    let dir = common::scratch("invariants-fuzz");
    let s = "struct A {\n    a: Int\n    invariant a > 1000\n}\nfuzz \"f\" (x: A, n: Int, y: A) {\n    assert x.a > 1000 and y.a > 1000\n}\nfn main() {}\n";
    std::fs::write(dir.join("t.sq"), s).unwrap();
    let o = common::siq_in(&dir, &["fuzz", "t.sq", "--runs", "300"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let t = common::siq_in(&dir, &["test", "t.sq"]);
    assert_eq!(t.status, 0, "{}{}", t.stdout, t.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------ invariants as facts

const F: &str = "struct F {\n    lo: Int\n    hi: Int\n    invariant lo >= 0 and lo <= hi and hi <= 1000\n}\n";

fn verdicts(src: &str) -> Vec<String> {
    let found = common::check_json(src);
    let mut out = vec![];
    for f in &found {
        for c in f.get("contracts").and_then(|c| c.as_array()).into_iter().flatten() {
            let s = |k: &str| c.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
            out.push(format!("{} {}", s("fn"), s("status")));
        }
    }
    out
}

#[test]
fn an_invariant_is_a_fact_about_the_fields_of_a_borrowed_parameter() {
    let f = "fn width(r: F) -> Int\n    ensures |w| w >= 0 and w <= 1000\n{\n    r.hi - r.lo\n}\n";
    let need = "fn need(x: Int)\n    requires x >= 0\n{\n}\nfn pass(r: F) !nopanic {\n    need(r.lo)\n}\n";
    let main = "fn main() {\n    let r = F { lo: 2, hi: 9 }\n    print(width(r))\n    pass(r)\n}\n";
    let src = format!("{F}{f}{need}{main}");
    expect(&src, "7\n", None);
    let dir = common::program("t.sq", &src);
    let o = common::siq_in(&dir, &["check", "--contracts", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.status == 0 && !o.stdout.contains("runtime"), "{}{}", o.stdout, o.stderr);
    assert!(!codes(&src).contains(&"E0512".to_string()), "{:?}", codes(&src));
}

#[test]
fn no_more_than_the_invariant_is_assumed() {
    // A `mut` parameter, a claim the invariant does not give and a recursive call with its arguments exchanged stay tests (and a
    // claim that fails is not named as disproved), and each stops the program that breaks it.
    let cases = [
        ("fn f(mut r: F) -> Int\n    ensures |w| w >= 0\n{\n    r.lo = 0 - 1\n    let x = r.lo\n    r.lo = 0\n    x\n}\nfn main() {\n    var r = F { lo: 0, hi: 1 }\n    print(f(mut r))\n}\n", "ensures"),
        ("fn f(r: F) -> Int\n    ensures |w| w > 0\n{\n    r.hi - r.lo\n}\nfn main() {\n    print(f(F { lo: 3, hi: 3 }))\n}\n", "ensures"),
        ("fn f(p: F, q: F, d: Int)\n    requires p.lo > 0\n{\n    if d > 0 {\n        f(q, p, d - 1)\n    }\n}\nfn main() {\n    f(F { lo: 5, hi: 9 }, F { lo: 0, hi: 9 }, 1)\n}\n", "requires"),
    ];
    for (body, kind) in cases {
        let src = format!("{F}{body}");
        expect(&src, "", Some(kind));
    }
}

#[test]
fn a_missing_key_and_a_reflected_struct_are_tested() {
    let add = "@derive(Default)\nstruct A {\n    a: Int\n    invariant a.abs() > 0\n}\nimpl Add for A {\n    fn add(self, o: A) -> A {\n        A { a: self.a + o.a }\n    }\n}\n";
    let bad = Some("invariant #1 of `A` failed");
    expect(&format!("{add}fn main() {{\n    var m: Map[Str, A] = Map.new()\n    let _p = m.insert(\"k\", A {{ a: 1 }})\n    m[\"k\"] += A {{ a: 2 }}\n    print(m[\"k\"].a)\n    m[\"z\"] += A {{ a: 2 }}\n    print(9)\n}}\n"), "3\n", bad);
    let built = "struct A {\n    a: Int\n    b: Int\n    invariant a > b\n}\nfn one[F: Json]() -> F {\n    json.decode[F](\"0\").unwrap()\n}\nfn zero[T: Json]() -> T {\n    comptime for f in type_info[T].fields {\n        one()\n    }\n}\nfn main() {\n    print(1)\n    let x: A = zero[A]()\n    print(x.a)\n}\n";
    expect(built, "1\n", bad);
}

#[test]
fn checked_answers_with_a_res_instead_of_a_trap() {
    let src = "struct R {\n    lo: Int\n    hi: Int\n    invariant lo <= hi\n    invariant hi - lo < 10\n}\nstruct G[T] {\n    v: List[T]\n    invariant v.len() < 3\n}\nfn show(r: Res[R, Str]) {\n    match r {\n        ok(r) => print(\"ok {r.lo} {r.hi}\")\n        err(e) => print(e.contains(\"invariant #1 of\"))\n    }\n}\nfn main() {\n    show(R.checked{lo: 1, hi: 5})\n    show(R.checked{lo: 5, hi: 1})\n    let hi = 100\n    show(R.checked{lo: 0, hi})\n    print(G[Int].checked{v: [1, 2, 3]}.is_err())\n    print(G.checked{v: [\"a\"]}.is_ok())\n}\n";
    expect(src, "ok 1 5\ntrue\nfalse\ntrue\ntrue\n", None);
    // Without an invariant there is nothing to check.
    let found = common::codes("struct P {\n    x: Int\n}\nfn main() {\n    print(P.checked{x: 1}.is_ok())\n}\n");
    assert_eq!(found, ["E0546"]);
    // The prover learns nothing from a literal that may answer `err`.
    let found = common::codes("struct R {\n    lo: Int\n    invariant lo > 0\n}\nfn f(x: Int) -> Int !nopanic {\n    let _r = R.checked{lo: x}\n    10 / x\n}\nfn main() {\n    print(f(1))\n}\n");
    assert!(found.iter().any(|c| c == "E0512"), "{found:?}");
}
