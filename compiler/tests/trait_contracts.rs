//! 9.906: a written contract is never silently ignored. The `requires` and `ensures` of a method of a trait hold for every
//! implementation and every call (direct, generic, `dyn`), those of a foreign function are tested at each call, and an
//! `ensures` that can say nothing is reported instead of being called proved.

mod common;

use std::process::Command;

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
    let dir = common::scratch("trait-contracts-wasm");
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

fn check(src: &str, args: &[&str]) -> common::Out {
    let dir = common::program("t.sq", src);
    let mut all = vec!["check"];
    all.extend_from_slice(args);
    all.push("t.sq");
    let o = common::siq_in(&dir, &all);
    let _ = std::fs::remove_dir_all(&dir);
    o
}

/// The codes of the diagnostics of `siq check`, errors and warnings.
fn codes(src: &str) -> Vec<String> {
    let o = check(src, &["--json"]);
    let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("no JSON:\n{}{}", o.stdout, o.stderr));
    let file = &v.as_array().unwrap()[0];
    file.get("diagnostics")
        .and_then(|d| d.as_array())
        .unwrap_or(&[])
        .iter()
        .map(|d| d.get("code").and_then(|c| c.as_str()).unwrap_or("").to_string())
        .collect()
}

/// A trait whose method has contracts and no body, one implementation, and the three ways of calling it.
const TRAIT: &str = "trait Gauge {
    fn level(self, k: Int) -> Int
        requires k > 0
        ensures |r| r > 0
}
struct Tank {
    base: Int
}
impl Gauge for Tank {
    fn level(self, n: Int) -> Int {
        self.base + n
    }
}
fn through[G: Gauge](g: G, k: Int) -> Int {
    g.level(k)
}
fn hide(x: Int) -> Int {
    x
}
";

#[test]
fn a_contract_of_a_trait_method_holds_for_direct_generic_and_dyn_calls() {
    for call in ["t.level(hide(K))", "through(t, hide(K))", "t.to[dyn Gauge]().level(hide(K))"] {
        let run = |base: i64, k: i64| format!("{TRAIT}fn main() {{\n    let t = Tank {{ base: {base} }}\n    print(1)\n    print({})\n}}\n", call.replace('K', &k.to_string()));
        expect(&run(10, 5), "1\n15\n", None);
        expect(&run(10, -1), "1\n", Some("requires #1 of `Gauge.level` failed"));
        expect(&run(-50, 5), "1\n", Some("ensures #1 of `Gauge.level` failed"));
    }
}

#[test]
fn an_implementation_adds_its_own_ensures_to_the_one_of_the_trait() {
    let own = TRAIT.replace("fn level(self, n: Int) -> Int {", "fn level(self, n: Int) -> Int\n        ensures |r| r < 100\n    {");
    let run = |base: i64| format!("{own}fn main() {{\n    let t = Tank {{ base: {base} }}\n    print(through(t, hide(5)))\n}}\n");
    expect(&run(10), "15\n", None);
    expect(&run(200), "", Some("ensures #1 of `level` failed"));
    expect(&run(-200), "", Some("ensures #1 of `Gauge.level` failed"));
}

#[test]
fn a_default_method_and_the_one_that_overrides_it_keep_the_contract() {
    let head = "trait Step {
    fn size(self) -> Int
    fn next(self, k: Int) -> Int
        requires k >= 0
        ensures |r| r > k
    {
        k + self.size()
    }
}
struct A {
    s: Int
}
struct B {
    s: Int
}
impl Step for A {
    fn size(self) -> Int {
        self.s
    }
}
impl Step for B {
    fn size(self) -> Int {
        self.s
    }
    fn next(self, k: Int) -> Int {
        k * self.s
    }
}
";
    let run = |ty: &str, s: i64, k: i64| format!("{head}fn main() {{\n    let x = {ty} {{ s: {s} }}\n    print(x.to[dyn Step]().next({k}))\n}}\n");
    expect(&run("A", 2, 3), "5\n", None);
    expect(&run("B", 2, 3), "6\n", None);
    expect(&run("A", 0, 3), "", Some("ensures #1 of"));
    expect(&run("B", 1, 3), "", Some("ensures #1 of `Step.next` failed"));
    expect(&run("B", 2, -3), "", Some("requires #1 of `Step.next` failed"));
}

#[test]
fn a_trait_with_parameters_and_a_mut_self_method() {
    let head = "trait Sink[T] {
    fn count(self) -> Int
    fn put(mut self, x: T, mut tries: Int)
        requires self.count() < 2
        ensures self.count() > 0 and tries > 0
}
struct Bag[T] {
    items: List[T]
    keep: Bool
}
impl[T] Sink[T] for Bag[T] {
    fn count(self) -> Int {
        self.items.len()
    }
    fn put(mut self, y: T, mut left: Int) {
        if self.keep {
            self.items.push(y)
        }
        left += 1
    }
}
";
    let run = |keep: &str, n: i64, tries: i64| format!("{head}fn main() {{\n    var b: Bag[Str] = Bag {{ items: [], keep: {keep} }}\n    var t = {tries}\n    for _i in 0..{n} {{\n        b.put(\"a\", mut t)\n        print(b.count())\n    }}\n}}\n");
    expect(&run("true", 2, 0), "1\n2\n", None);
    expect(&run("true", 3, 0), "1\n2\n", Some("requires #1 of `Sink.put` failed"));
    expect(&run("false", 1, 0), "", Some("ensures #1 of `Sink.put` failed"));
    // `tries` is read as the method leaves it: -1 + 1 is not above 0.
    expect(&run("true", 1, -1), "", Some("ensures #1 of `Sink.put` failed"));
}

#[test]
fn an_implementation_has_no_requires_of_its_own() {
    let src = format!("{}fn main() {{\n    print(Tank {{ base: 1 }}.level(1))\n}}\n", TRAIT.replace("fn level(self, n: Int) -> Int {", "fn level(self, n: Int) -> Int\n        requires n > 5\n    {"));
    assert!(codes(&src).contains(&"E0541".to_string()), "{:?}", codes(&src));
    // Of an inherent method it is as it was.
    let own = "struct S {\n    a: Int\n}\nimpl S {\n    fn f(self, n: Int) -> Int\n        requires n > 5\n    {\n        n + self.a\n    }\n}\nfn main() {\n    print(S { a: 1 }.f(6))\n}\n";
    assert!(codes(own).is_empty(), "{:?}", codes(own));
}

#[test]
fn the_contracts_of_a_trait_method_are_checked_like_any_other() {
    // types, and purity
    let wrong = "trait T {\n    fn f(self, k: Int) -> Int\n        requires k + 1\n}\nfn main() {\n}\n";
    assert!(codes(wrong).contains(&"E0400".to_string()), "{:?}", codes(wrong));
    let unit = "trait T {\n    fn f(self)\n        ensures |r| r > 0\n}\nfn main() {\n}\n";
    assert!(codes(unit).contains(&"E0434".to_string()), "{:?}", codes(unit));
    // listed as run-time checks, never as proved
    let o = check(&format!("{TRAIT}fn main() {{\n    print(through(Tank {{ base: 1 }}, 2))\n}}\n"), &["--contracts"]);
    assert!(o.stdout.contains("runtime `requires` 1 of `Gauge.level`") && o.stdout.contains("runtime `ensures` 1 of `Gauge.level`"), "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_promise_of_the_trait_is_part_of_what_the_prover_knows_of_an_implementation() {
    let head = "trait Up {\n    fn up(self, k: Int) -> Int\n        requires k > 0 and k < 100\n}\nstruct S {\n    a: Bool\n}\nimpl Up for S {\n    fn up(self, k: Int) -> Int\n";
    // Without the fact `k > 0` the prover would name `k = 0` as a counterexample and refuse the program.
    let src = format!("{head}        ensures |r| r > 0\n    {{\n        k\n    }}\n}}\nfn main() {{\n    print(S {{ a: true }}.up(1))\n}}\n");
    assert!(codes(&src).is_empty(), "{:?}", codes(&src));
    let o = check(&src, &["--contracts"]);
    assert!(o.stdout.contains("proved `ensures` 1 of `up`"), "{}{}", o.stdout, o.stderr);
    // The clause of the trait is tested even where the method's own facts would prove it.
    expect(&src.replace("up(1)", "up(1 - 1)"), "", Some("requires #1 of `Up.up` failed"));
}

#[test]
fn a_bound_counts_what_a_trait_contract_can_do() {
    let src = "trait T {\n    fn f(self, k: Int) -> Int\n        requires k > 0\n}\nstruct S {\n    a: Int\n}\nimpl T for S {\n    fn f(self, k: Int) -> Int !nopanic {\n        self.a\n    }\n}\nfn main() {\n    print(S { a: 1 }.f(1))\n}\n";
    assert!(codes(src).contains(&"E0512".to_string()), "{:?}", codes(src));
}

#[test]
fn a_contract_of_a_foreign_function_is_typed_and_listed() {
    let src = "extern \"c\" {\n    fn abs(x: I32) -> I32\n        requires x > -100\n        ensures |r| r >= 0.to[I32]()\n}\nfn main() !io !ffi {\n    unsafe {\n        print(abs(-3.to[I32]()))\n    }\n}\n";
    assert!(codes(src).is_empty(), "{:?}", codes(src));
    let o = check(src, &["--contracts"]);
    assert!(o.stdout.contains("runtime `requires` 1 of `abs`") && o.stdout.contains("runtime `ensures` 1 of `abs`"), "{}{}", o.stdout, o.stderr);
    let wrong = src.replace("requires x > -100", "requires x");
    assert!(codes(&wrong).contains(&"E0400".to_string()), "{:?}", codes(&wrong));
}

#[test]
fn a_contract_of_a_foreign_function_is_tested_at_the_boundary() {
    let decl = if cfg!(windows) { "@link(\"msvcrt\")\nextern \"c\" {" } else { "extern \"c\" {" };
    let head = format!("{decl}\n    fn abs(x: I32) -> I32\n        requires x > -100\n        ensures |r| r < 10.to[I32]()\n}}\nfn hide(x: Int) -> I32 {{\n    x.to[I32]()\n}}\n");
    let run = |k: i64| format!("{head}fn main() !io !ffi {{\n    unsafe {{\n        print(1)\n        print(abs(hide({k})))\n    }}\n}}\n");
    for flags in [&[][..], &["--no-opt"][..]] {
        assert_eq!(native(&run(-3), flags), ("1\n3\n".to_string(), None));
        let (o, t) = native(&run(-500), flags);
        assert!(o == "1\n" && t.as_deref().is_some_and(|t| t.contains("requires #1 of `abs` failed: the caller did not keep it")), "{o} {t:?}");
        let (o, t) = native(&run(-50), flags);
        assert!(o == "1\n" && t.as_deref().is_some_and(|t| t.contains("ensures #1 of `abs` failed: the foreign function did not keep it")), "{o} {t:?}");
    }
}

#[test]
fn a_variadic_foreign_function_takes_no_contract() {
    let src = "extern \"c\" {\n    fn printf(f: Ptr[U8], ...) -> I32\n        ensures |r| r >= 0.to[I32]()\n}\nfn main() {\n}\n";
    assert!(codes(src).contains(&"E0542".to_string()), "{:?}", codes(src));
}

#[test]
fn an_ensures_of_a_function_that_never_returns_is_not_proved() {
    for body in [
        "fn f(n: Int) -> Int\n    ensures |r| r == 12345\n{\n    f(n + 1)\n}\n",
        "fn f(n: Int) -> Int\n    ensures |r| r == 12345\n{\n    if n > 0 {\n        g(n)\n    } else {\n        f(n + 1)\n    }\n}\nfn g(n: Int) -> Int {\n    f(n)\n}\n",
        "fn f(n: Int) -> Int\n    ensures |r| r == 12345\n{\n    var k = n\n    while true {\n        k = 1\n    }\n    k\n}\n",
        "fn f(n: Int) -> Int\n    ensures |r| r == 12345\n{\n    panic(\"no\")\n}\n",
        "struct S {\n    a: Int\n}\nimpl S {\n    fn f(self, n: Int) -> Int\n        ensures |r| r == 12345\n    {\n        self.f(n + 1)\n    }\n}\n",
    ] {
        let src = format!("{body}fn main() {{\n}}\n");
        // `f` is not called from `main`, which is W0021 and not the point here.
        assert_eq!(codes(&src).into_iter().filter(|c| c != "W0021").collect::<Vec<_>>(), ["W0017"], "{src}");
        let o = check(&src, &["--contracts"]);
        assert!(o.stdout.contains("runtime `ensures` 1 of `f`") && !o.stdout.contains("proved `ensures`"), "{src}{}{}", o.stdout, o.stderr);
    }
    // A way out is a way out: a base case, a `return` from an endless loop, `?`.
    for body in [
        "fn f(n: Int) -> Int\n    ensures |r| r == 0\n{\n    if n <= 0 {\n        return 0\n    }\n    f(n - 1)\n}\n",
        "fn f(n: Int) -> Int\n    ensures |r| r == 0 or r == 1\n{\n    var k = n\n    while true {\n        if k > 0 {\n            return 1\n        }\n        k += 1\n    }\n    0\n}\n",
        "fn f(n: Int) -> Int\n    ensures |r| r == n or r == 0\n{\n    var k = 0\n    loop {\n        if k == n {\n            break\n        }\n        k += 1\n    }\n    k\n}\n",
        "fn f(n: Int) -> Opt[Int]\n    ensures |r| r.is_none()\n{\n    let _k = g(n)?\n    f(n)\n}\nfn g(n: Int) -> Opt[Int] {\n    if n > 0 {\n        some(n)\n    } else {\n        none\n    }\n}\n",
    ] {
        let src = format!("{body}fn main() {{\n}}\n");
        assert!(!codes(&src).contains(&"W0017".to_string()), "{:?}\n{src}", codes(&src));
    }
}

#[test]
fn an_ensures_that_the_types_alone_decide_is_warned_of() {
    for clause in ["ensures x == x", "ensures |r| r == r", "ensures |r| r >= 0 or r < 1", "ensures true"] {
        let src = format!("fn f(x: Int) -> Int\n    {clause}\n{{\n    x\n}}\nfn main() {{\n    print(f(1))\n}}\n");
        assert_eq!(codes(&src), ["W0005"], "{src}");
    }
    let in_trait = "trait T {\n    fn f(self, x: Int) -> Int\n        ensures x == x\n}\nfn main() {\n}\n";
    assert_eq!(codes(in_trait), ["W0005"]);
    for clause in ["ensures |r| r == x", "ensures |r| r + 1 > r", "ensures x > 0", "ensures |r| r >= 0"] {
        let src = format!("fn f(x: Int) -> Int\n    requires x > 0 and x < 10\n    {clause}\n{{\n    x\n}}\nfn main() {{\n    print(f(1))\n}}\n");
        assert!(!codes(&src).contains(&"W0005".to_string()), "{:?}\n{src}", codes(&src));
    }
}

#[test]
fn a_test_and_a_simulated_run_see_the_contract_too() {
    let src = format!("{TRAIT}test \"a level of an empty tank\" {{\n    let t = Tank {{ base: -50 }}\n    assert t.level(1) < 0\n}}\n");
    for args in [&["test", "t.sq"][..], &["test", "--sim", "t.sq"][..]] {
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, args);
        let _ = std::fs::remove_dir_all(&dir);
        let all = format!("{}{}", o.stdout, o.stderr);
        assert!(o.status != 0 && all.contains("ensures #1 of `Gauge.level` failed"), "{args:?}: {all}");
    }
}

#[test]
fn a_shader_takes_no_contract_it_could_not_test() {
    let head = "use std.gpu\n";
    let entry = "@shader(compute)\nfn fill(c: gpu.ComputeIn, @group(0) @binding(0) mut xs: gpu.Storage[Int])";
    let clause = format!("{head}{entry}\n    requires c.global_id.0 < 1\n{{\n    xs.items[0] = 1\n}}\nfn main() {{\n}}\n");
    assert_eq!(codes(&clause), ["E0496"], "{clause}");
    let built = format!("{head}struct R {{\n    lo: Int\n    hi: Int\n    invariant lo <= hi\n}}\n{entry} {{\n    var r = R {{ lo: 0, hi: 1 }}\n    r.lo = c.global_id.0\n    xs.items[0] = r.hi\n}}\nfn main() {{\n}}\n");
    assert_eq!(codes(&built), ["E0496", "E0496"], "{built}");
    let method = format!("{head}trait Stage {{\n    fn fill(c: gpu.ComputeIn, @group(0) @binding(0) mut xs: gpu.Storage[Int])\n        requires c.global_id.0 < 1\n}}\nstruct S {{\n}}\nimpl Stage for S {{\n    @shader(compute)\n    fn fill(c: gpu.ComputeIn, @group(0) @binding(0) mut xs: gpu.Storage[Int]) {{\n        xs.items[0] = 1\n    }}\n}}\nfn main() {{\n}}\n");
    assert!(codes(&method).contains(&"E0496".to_string()), "{:?}\n{method}", codes(&method));
}

#[test]
fn a_call_whose_value_is_dropped_and_a_method_of_a_supertrait_are_tested() {
    let head = "trait Base {\n    fn b(self, k: Int) -> Int\n        requires k > 0\n}\ntrait Derived: Base {\n    fn c(self) -> Int\n}\nstruct S {\n    a: Int\n}\nimpl Base for S {\n    fn b(self, k: Int) -> Int {\n        self.a + k\n    }\n}\nimpl Derived for S {\n    fn c(self) -> Int {\n        1\n    }\n}\nfn both[T: Derived](t: T, k: Int) -> Int {\n    t.b(k) + t.c()\n}\nfn hide(x: Int) -> Int {\n    x\n}\n";
    let bad = Some("requires #1 of `Base.b` failed");
    expect(&format!("{head}fn main() {{\n    print(1)\n    print(both(S {{ a: 1 }}, hide(-1)))\n}}\n"), "1\n", bad);
    expect(&format!("{head}fn main() {{\n    print(1)\n    let _x = S {{ a: 1 }}.b(hide(-1))\n    print(2)\n}}\n"), "1\n", bad);
}

#[test]
fn a_clause_of_a_trait_names_the_parameters_by_position() {
    // The implementation swaps the names: the trait's `a` is its `b`.
    let head = "trait T {\n    fn v(self, a: Int, b: Int) -> Int\n        requires a > 0\n}\nstruct S {\n    x: Int\n}\nimpl T for S {\n    fn v(self, b: Int, a: Int) -> Int {\n        a\n    }\n}\nfn hide(x: Int) -> Int {\n    x\n}\n";
    expect(&format!("{head}fn main() {{\n    print(S {{ x: 1 }}.v(hide(1), hide(-5)))\n    print(S {{ x: 1 }}.v(hide(-1), hide(5)))\n}}\n"), "-5\n", Some("requires #1 of `T.v` failed"));
    // What the trait says of its `a` is no fact about the implementation's `a`.
    let promised = head.replace("    fn v(self, b: Int, a: Int) -> Int {\n", "    fn v(self, b: Int, a: Int) -> Int\n        ensures |r| r > 0\n    {\n");
    assert!(codes(&format!("{promised}fn main() {{\n}}\n")).contains(&"E0518".to_string()));
}

#[test]
fn a_default_method_that_says_nopanic_cannot_have_an_unproven_contract() {
    let src = "trait T {\n    fn v(self, k: Int) -> Int !nopanic\n        requires k > 0\n    {\n        k\n    }\n}\nstruct S {\n    a: Int\n}\nimpl T for S {\n}\nfn main() {\n}\n";
    assert!(codes(src).contains(&"E0512".to_string()), "{:?}", codes(src));
}
