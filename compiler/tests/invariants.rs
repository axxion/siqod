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
