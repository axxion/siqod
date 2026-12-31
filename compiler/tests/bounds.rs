//! 7.9: negative effect bounds, `!noalloc` and `!nopanic` (`siq topic bounds`, `selfhost/src/bounds.sq`). The programs of
//! `tests/bounds` are accepted and print the same lines on the interpreter (with and without the optimizer) and natively; the
//! refusals (a way to allocate or to panic each, and the calls the check cannot see into) are in `tests/bounds/refuse_*.sq`
//! (recorded in the files beside them) and, one cause at a time, below; the library's own words are audited (`siq bounds-audit`) and the
//! list of what the checker cannot prove again is recorded in `tests/expect/bounds_audit.txt`.

mod common;

/// The codes of `src` without W0021: these programs leave functions uncalled on purpose, to have only their bounds checked.
fn codes(src: &str) -> Vec<String> {
    common::codes(src).into_iter().filter(|c| c != "W0021").collect()
}

fn ok_program() -> (String, String) {
    let dir = common::root().join("compiler/tests/bounds");
    let src = std::fs::read_to_string(dir.join("ok_callbacks.sq")).unwrap().replace("\r\n", "\n");
    let want = std::fs::read_to_string(dir.join("ok_callbacks.expected")).unwrap().replace("\r\n", "\n");
    (src, want)
}

#[test]
fn accepted_programs_print_the_same_lines_everywhere() {
    let (src, want) = ok_program();
    assert_eq!(codes(&src), Vec::<String>::new(), "the program must check clean");
    assert_eq!(common::interp(&src).unwrap(), want, "interpreter");
    assert_eq!(common::interp_named("t.sq", &src, &[], &["--no-opt"]).unwrap(), want, "interpreter, optimizer off");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("bounds_ok", &src, &[]).unwrap();
        let out = common::run_exe(&exe, &[]);
        assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want, "native");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

fn has(src: &str, code: &str) -> bool {
    codes(src).iter().any(|c| c == code)
}

/// Every way to allocate under `!noalloc`.
#[test]
fn each_way_to_allocate_is_refused() {
    let cases: [(&str, &str, &str); 12] = [
        ("a list literal", "pub fn f() -> Int !noalloc {\n    let xs = [1, 2]\n    xs.len()\n}\nfn main() {}\n", "E0511"),
        ("text with a value in it", "pub fn f(n: Int) -> Int !noalloc {\n    let s = \"n={n}\"\n    s.byte_len()\n}\nfn main() {}\n", "E0511"),
        ("`+` on text", "pub fn f(a: Str, b: Str) -> Int !noalloc {\n    let s = a + b\n    s.byte_len()\n}\nfn main() {}\n", "E0511"),
        ("a push", "pub fn f(mut xs: List[Int]) !noalloc {\n    xs.push(1)\n}\nfn main() {}\n", "E0513"),
        ("a new buffer", "pub fn f() -> Int !noalloc {\n    let b: Buf[Int] = Buf.new(4)\n    b.len()\n}\nfn main() {}\n", "E0513"),
        ("a closure that captures", "pub fn f(n: Int) -> Int !noalloc {\n    let g = |x: Int| x + n\n    0\n}\nfn main() {}\n", "E0511"),
        ("a slice", "pub fn f(b: Buf[Int]) !noalloc {\n    let c = b[1..2]\n}\nfn main() {}\n", "E0511"),
        ("a `mut` parameter with a `Float` result", "pub fn f(mut b: Buf[Int]) -> Float !noalloc {\n    0.0\n}\nfn main() {}\n", "E0511"),
        ("a result and two `mut` parameters (7.9b3)", "pub fn f(mut a: Buf[Int], mut b: Buf[Int]) -> Int !noalloc {\n    0\n}\nfn main() {}\n", "E0511"),
        ("a call of an unbounded function", "pub fn g(x: Int) -> Int {\n    x\n}\npub fn f(x: Int) -> Int !noalloc {\n    g(x)\n}\nfn main() {}\n", "E0513"),        ("`?` that turns the error into text", "pub fn f(r: Res[Int, Int]) -> Res[Int, Str] !noalloc {\n    let v = r?\n    ok(v)\n}\nfn main() {}\n", "E0511"),
        ("a closure that captures, given to a library function (7.9d2: one that captures nothing is called directly and is free)", "pub fn f(o: Opt[Int], k: Int) -> Int !noalloc {\n    o.map_or(0, |x| x.wrap_mul(k))\n}\nfn main() {}\n", "E0511"),
    ];
    for (what, src, code) in cases {
        assert!(has(src, code), "{what}: {code} expected, got {:?}", codes(src));
    }
}

/// A constant that is not data of the program is computed at each read, so a read of it allocates when its initialiser does: directly, through another
/// constant, a private function, a closure, a block or a function the read is an argument of, and for a freestanding target too.
#[test]
fn a_read_of_a_constant_that_is_built_is_refused() {
    let head = "fn squares(n: Int) -> List[Int] {\n    var out: List[Int] = []\n    for i in 0..n {\n        out.push(i * i)\n    }\n    out\n}\nfn total(n: Int) -> Int {\n    var s = 0\n    for i in 0..n {\n        s += i\n    }\n    s\n}\nstruct P {\n    x: Int\n}\n";
    let refused = [
        ("texts", "const W: List[Str] = [\"ab\", \"cde\"]", "W[k & 1].byte_len()"),
        ("the length of texts", "const W: List[Str] = [\"ab\", \"cde\"]", "W.len()"),
        ("structs", "const W: List[P] = [P { x: 1 }, P { x: 3 }]", "W[k & 1].x"),
        ("lists", "const W: List[List[Int]] = [[1, 2], [3]]", "W[k & 1][0]"),
        ("tuples", "const W: List[(Int, Int)] = [(1, 2), (3, 4)]", "W[k & 1].0"),
        ("optionals", "const W: List[Opt[Int]] = [some(1), none]", "W[k & 1].unwrap_or(0)"),
        ("a long computed list", "const W: List[Int] = squares(30000)", "W[k & 7]"),
        ("a list that takes too long to compute", "fn slow() -> List[Int] {\n    var x = [1, 2]\n    for i in 0..3000000 {\n        x.set(i & 1, (x[0] * 3 + i) % 1000)\n    }\n    x\n}\nconst W: List[Int] = slow()", "W[k & 1]"),
        ("a computed text", "const W: Str = \"ab\".repeat(20)", "W.byte_at(k & 1)"),
        ("a text with a value in it", "const N: Int = 4\nconst W: Str = \"a{N}\"", "W.byte_at(k & 1)"),
        ("a number that a list gives", "const W: Int = squares(10).len()", "W + k"),
        ("a constant that reads another", "const V: List[Str] = [\"a\"]\nconst W: Int = V.len()", "W + k"),
        ("a buffer", "const W: Buf[Int] = Buf.new(4)", "W[k & 3]"),
        ("through a private function", "const W: List[Str] = [\"a\"]\nfn g(k: Int) -> Int {\n    W.len() + k\n}", "g(k)"),
        ("in a block", "const W: List[Str] = [\"a\"]\nfn g(k: Int) -> Int {\n    noalloc {\n        W.len() + k\n    }\n}", "k"),
        ("in a closure", "const W: List[Str] = [\"a\"]\nfn t(f: |Int| -> Int !noalloc) -> Int {\n    f(1)\n}\nfn g() -> Int {\n    t(|x| W.len() + x)\n}", "k"),
    ];
    let program = |decl: &str, read: &str| format!("{head}{decl}\nfn at(k: Int) -> Int !noalloc {{\n    {read}\n}}\nfn main() {{\n    print(at(1))\n}}\n");
    for (what, decl, read) in refused {
        let src = program(decl, read);
        let got = codes(&src);
        assert!(got.iter().any(|c| c == "E0511" || c == "E0513") && got.iter().all(|c| c == "E0511" || c == "E0513" || c.starts_with('W')), "{what}: {got:?}");
    }
    // A target with no allocator of its own goes by the same rule.
    let dir = common::program("t.sq", &program(refused[0].1, refused[0].2));
    for target in ["freestanding", "freestanding-riscv64", "uefi-x86_64", "wasm"] {
        let o = common::siq_in(&dir, &["build", "t.sq", "--target", target, "-o", "t.out"]);
        assert!(o.status != 0 && o.stderr.contains("error[E0511]") && o.stderr.contains("the constant `W` is built each time it is read"), "{target}: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
    let free = [
        ("a written list", "const W: List[Int] = [3, 1, 4, 1]", "W[k & 3]"),
        ("a computed list", "const W: List[Int] = squares(5000)", "W[k & 7]"),
        ("a list with nothing in it", "const W: List[Int] = []", "W.len()"),
        ("a written text", "const W: Str = \"abc\"", "W.byte_at(k & 1)"),
        ("a text of `comptime`", "const W: Str = comptime \"ab\".repeat(20)", "W.byte_at(k & 1)"),
        ("a computed number", "const W: Int = total(10)", "W + k"),
        ("a number of `comptime`", "const W: Int = comptime squares(10).len()", "W + k"),
        ("a struct the optimizer removes", "const W: P = P { x: 1 }", "W.x + k"),
    ];
    for (what, decl, read) in free {
        let src = program(decl, read);
        let got = codes(&src);
        assert!(!got.iter().any(|c| c.starts_with('E')), "{what}: {got:?}");
        let dir = common::program("t.sq", &src);
        let o = common::siq_in(&dir, &["sir", "t.sq"]);
        let _ = std::fs::remove_dir_all(&dir);
        let at = o.stdout.split("fn at -> Int {").nth(1).and_then(|t| t.split("\n}\n").next()).unwrap_or_else(|| panic!("{what}: {}{}", o.stdout, o.stderr));
        // (`list()` is the one empty list of the program)
        let at = at.replace("builtin list()", "");
        assert!(!at.contains("builtin list") && !at.contains("tuple(") && !at.contains("call "), "{what}: {at}");
    }
}

/// A constant that is a function, or holds functions: a call of it needs the bound in its type and reads the constant, and what is written there is held to
/// the bounds of the type, in a list too.
#[test]
fn a_constant_that_is_a_function_is_held_to_its_type() {
    let f = "pub fn f(x: Int) -> Int {\n    \"a{x}\".byte_len()\n}\nfn g(x: Int) -> Int !noalloc !nopanic {\n    x\n}\n";
    let at = |call: &str| format!("fn at(k: Int) -> Int !noalloc {{\n    {call}\n}}\nfn main() {{\n    print(at(1))\n}}\n");
    let refused = [
        ("no bound in the type", format!("const F: |Int| -> Int = |x| \"a{{x}}\".byte_len()\n{}", at("F(k)")), "E0513"),
        ("no bound in the type of a list", format!("const F: List[|Int| -> Int] = [|x| \"a{{x}}\".byte_len()]\n{}", at("F[0](k)")), "E0513"),
        ("a list of functions", format!("const F: List[|Int| -> Int !noalloc] = [g]\n{}", at("F[0](k)")), "E0511"),
        ("built by its initialiser", format!("const F: |Int| -> Int !noalloc = {{\n    let s = \"ab\".repeat(20)\n    if s.byte_len() > 3 {{ g }} else {{ g }}\n}}\n{}", at("F(k)")), "E0511"),
        ("a closure that allocates", format!("const F: |Int| -> Int !noalloc = |x| \"a{{x}}\".byte_len()\n{}", at("F(k)")), "E0511"),
        ("a function that allocates", format!("const F: |Int| -> Int !noalloc = f\n{}", at("F(k)")), "E0513"),
        ("a list with a function that allocates", format!("const F: List[|Int| -> Int !noalloc] = [f]\nfn main() {{\n    print(F[0](1))\n}}\n"), "E0513"),
        ("a variable with such a list", "fn main() {\n    let xs: List[|Int| -> Int !noalloc] = [f]\n    print(xs[0](1))\n}\n".to_string(), "E0513"),
    ];
    for (what, src, code) in refused {
        let got = codes(&format!("{f}{src}"));
        assert!(got.iter().any(|c| c == code), "{what}: {code} expected, got {got:?}");
    }
    let free = [
        ("a function", format!("const F: |Int| -> Int !noalloc !nopanic = g\n{}", at("F(k)"))),
        ("a list outside", "const F: List[|Int| -> Int !noalloc !nopanic] = [g, |x| x]\nfn main() {\n    print(F[0](1))\n}\n".to_string()),
    ];
    for (what, src) in free {
        let got = codes(&format!("{f}{src}"));
        assert!(!got.iter().any(|c| c.starts_with('E')), "{what}: {got:?}");
    }
}

/// Each constant list has a budget of its own: what others cost to compute does not turn one that `!noalloc` reads into a call.
#[test]
fn many_computed_lists_are_all_data() {
    let mut src = String::from("fn total(n: Int) -> Int {\n    var s = 0\n    for i in 0..n {\n        s += i\n    }\n    s\n}\nfn sums(n: Int) -> List[Int] {\n    var out: List[Int] = []\n    for i in 0..n {\n        out.push(total(40) + i)\n    }\n    out\n}\n");
    for k in 0..40 {
        src.push_str(&format!("const L{k}: List[Int] = sums({})\n", 1000 + k));
    }
    let sum = (0..40).map(|k| format!("L{k}[k & 7]")).collect::<Vec<_>>().join(" + ");
    src.push_str(&format!("fn at(k: Int) -> Int !noalloc {{\n    {sum}\n}}\nfn main() {{\n    print(at(3))\n}}\n"));
    let dir = common::program("t.sq", &src);
    let o = common::siq_in(&dir, &["sir", "t.sq"]);
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(!o.stdout.contains("call const "), "a list is built where it is read");
    assert_eq!(run.stdout.trim(), "31320", "{}", run.stderr);
}

/// Every way to panic under `!nopanic`.
#[test]
fn each_way_to_panic_is_refused() {
    let cases: [(&str, &str, &str); 12] = [
        ("an index", "pub fn f(xs: Buf[Int], i: Int) -> Int !nopanic {\n    xs[i]\n}\nfn main() {}\n", "E0512"),
        ("a division", "pub fn f(a: Int, b: Int) -> Int !nopanic {\n    a / b\n}\nfn main() {}\n", "E0512"),
        ("a remainder", "pub fn f(a: Int, b: Int) -> Int !nopanic {\n    a % b\n}\nfn main() {}\n", "E0512"),
        ("an addition", "pub fn f(a: Int, b: Int) -> Int !nopanic {\n    a + b\n}\nfn main() {}\n", "E0512"),
        ("a negation", "pub fn f(a: Int) -> Int !nopanic {\n    -a\n}\nfn main() {}\n", "E0512"),
        ("a shift", "pub fn f(a: Int, k: Int) -> Int !nopanic {\n    a << k\n}\nfn main() {}\n", "E0512"),
        ("an assert", "pub fn f(a: Int) !nopanic {\n    assert a > 0\n}\nfn main() {}\n", "E0512"),
        ("a panic", "pub fn f() !nopanic {\n    panic(\"no\")\n}\nfn main() {}\n", "E0512"),
        ("an unwrap", "pub fn f(o: Opt[Int]) -> Int !nopanic {\n    o.unwrap()\n}\nfn main() {}\n", "E0513"),
        ("a contract", "pub fn f(a: Int) -> Int !nopanic\n    requires a > 0\n{\n    a\n}\nfn main() {}\n", "E0512"),
        (
            "an index after a reassignment",
            "pub fn f(mut b: Buf[Int], c: Buf[Int]) -> Int !nopanic {\n    var t = 0\n    for i in 0..b.len() {\n        t = t.wrap_add(b[i])\n    }\n    b = c\n    t\n}\nfn main() {}\n",
            "E0512",
        ),
        (
            "`?` that shows an error with a `Show` of the program",
            "struct Code {\n    n: Int\n}\nimpl Show for Code {\n    fn show(self) -> Str {\n        \"code {self.n}\"\n    }\n}\npub fn f(r: Res[Int, Code]) -> Res[Int, Str] !nopanic {\n    let v = r?\n    ok(v)\n}\nfn main() {}\n",
            "E0513",
        ),
    ];
    for (what, src, code) in cases {
        assert!(has(src, code), "{what}: {code} expected, got {:?}", codes(src));
    }
}

/// Compound assignments under a bound: on integer lanes, through an operator of the program, and `+=`, `*=` on a `List` (regression tests
/// of what an outside review found in an older compiler).
#[test]
fn a_compound_assignment_is_checked_as_the_operation_it_is() {
    let vector = |op: &str| format!("pub fn f(a: U8x16, b: U8x16) -> U8x16 !nopanic {{\n    var x = a\n    x {op} b\n    x\n}}\nfn main() {{}}\n");
    for op in ["+=", "-=", "*="] {
        assert!(has(&vector(op), "E0512"), "{op}: {:?}", codes(&vector(op)));
    }
    let user = "struct V {\n    x: Int\n}\nimpl Add[V, V] for V {\n    fn add(self, o: V) -> V {\n        V { x: self.x + o.x }\n    }\n}\npub fn f(mut v: V, o: V) !nopanic {\n    v += o\n}\nfn main() {}\n";
    assert!(has(user, "E0513"), "{:?}", codes(user));
    for op in ["xs += ys", "xs *= 2"] {
        let list = format!("pub fn f(mut xs: List[Int], ys: List[Int]) !noalloc {{\n    {op}\n}}\nfn main() {{}}\n");
        assert!(has(&list, "E0511"), "{op}: {:?}", codes(&list));
    }
}

/// What runs without being written as a call: an operator with a number on the left, the repetition `3 * xs`, `==`, `<` and `"{x}"`
/// of values that hold a value with its own impl (or of a type parameter), the test of an invariant and the condition of a contract.
/// The programs were accepted.
#[test]
fn what_runs_without_a_call_is_checked() {
    let of = "struct V {\n    x: Int\n}\nimpl Mul[V, V] for Float {\n    fn mul(self, o: V) -> V {\n        let s = [o.x]\n        V { x: s[0] }\n    }\n}\nimpl Mul[V, V] for Int {\n    fn mul(self, o: V) -> V {\n        let s = [o.x]\n        V { x: s[0] }\n    }\n}\nimpl Eq for V {\n    fn eq(self, o: V) -> Bool {\n        let s = [o.x]\n        s[0] == self.x\n    }\n}\nimpl Show for V {\n    fn show(self) -> Str {\n        let s = [self.x]\n        \"{s[0]}\"\n    }\n}\n@derive(Eq)\nstruct W {\n    v: V\n}\nstruct A {\n    s: Str\n    invariant s.len() == s.upper().len()\n}\n";
    let cases: [(&str, &str, &str); 13] = [
        ("text of a `dyn Show`", "pub fn f(d: dyn Show) !nopanic {\n    let _s = \"{d}\"\n}", "E0513"),
        ("a `Float` times a value", "pub fn f(a: Float, v: V) -> Int !nopanic {\n    let w = a * v\n    w.x\n}", "E0513"),
        ("an `Int` times a value", "pub fn f(a: Int, v: V) -> Int !noalloc {\n    let w = a * v\n    w.x\n}", "E0513"),
        ("a number times a `Str`", "pub fn f(s: Str) -> Int !noalloc {\n    let t = 3 * s\n    t.len()\n}", "E0511"),
        ("a number times a `List`", "pub fn f(s: List[Int]) -> Int !noalloc {\n    let t = 3 * s\n    t.len()\n}", "E0511"),
        ("`==` of lists", "pub fn f(a: List[V], b: List[V]) -> Bool !nopanic {\n    a == b\n}", "E0513"),
        ("`!=` of an `Opt`", "pub fn f(a: Opt[V], b: Opt[V]) -> Bool !noalloc {\n    a != b\n}", "E0513"),
        ("a derived `==`", "pub fn f(a: W, b: W) -> Bool !noalloc {\n    a == b\n}", "E0513"),
        ("`==` of a type parameter", "pub fn f[T: Eq](a: T, b: T) -> Bool !nopanic {\n    a == b\n}", "E0513"),
        ("text of a list", "pub fn f(a: List[V]) !nopanic {\n    let _s = \"{a}\"\n}", "E0513"),
        ("a literal with an invariant", "pub fn f() !noalloc {\n    let _a = A { s: \"x\" }\n}", "E0513"),
        ("a write with an invariant", "pub fn f(mut a: A) !noalloc {\n    a.s = \"abc\"\n}", "E0513"),
        ("a contract", "pub fn f(s: Str) -> Int !noalloc\n    requires s.upper().len() >= 0\n{\n    1\n}", "E0513"),
    ];
    for (what, f, code) in cases {
        let src = format!("{of}{f}\nfn main() {{}}\n");
        assert!(has(&src, code), "{what}: {code} expected, got {:?}", codes(&src));
    }
}

/// The other side: an impl and an invariant that say the bounds, or allocate nothing, are accepted in the same places.
#[test]
fn what_runs_without_a_call_and_keeps_the_bounds_is_accepted() {
    let src = "struct V {\n    x: Int\n}\nimpl Eq for V {\n    fn eq(self, o: V) -> Bool !noalloc !nopanic {\n        self.x == o.x\n    }\n}\nimpl Mul[V, Int] for Int {\n    fn mul(self, o: V) -> Int !noalloc !nopanic {\n        self.wrap_mul(o.x)\n    }\n}\nstruct A {\n    n: Int\n    invariant n < 100\n}\npub fn f[T: Eq](a: T, b: T) -> Bool !noalloc !nopanic {\n    a == b\n}\npub fn g(a: List[V], b: List[V], v: V) -> Int !noalloc {\n    if a == b {\n        2 * v\n    } else {\n        0\n    }\n}\npub fn h(mut a: A, k: Int) !noalloc {\n    a.n = k\n}\nfn main() {}\n";
    assert_eq!(codes(src), Vec::<String>::new());
}

/// A literal past the range of `Int` (`18446744073709551615` is a `U64`) is no bound: the check read it as 0 (`.int()` of its text), so a
/// `clamp` to it proved a conversion to `U8` safe and the function that is `!nopanic` panicked ("-1 does not fit in U8"). The same clamp
/// with a bound that is a number is still accepted.
#[test]
fn a_literal_past_the_range_of_int_is_no_bound() {
    let src = |hi: &str| format!("pub fn g(x: Int) -> U8 !nopanic {{\n    x.clamp(0, {hi}).to[U8]()\n}}\nfn main() {{}}\n");
    assert!(has(&src("18446744073709551615"), "E0513"), "{:?}", codes(&src("18446744073709551615")));
    assert_eq!(codes(&src("255")), Vec::<String>::new());
}

/// Only the `clamp` of the integers, with its bounds the right way round, proves a conversion: `x.clamp(300, 0)` is 300, and a method
/// of the program named `clamp` gives what it likes. Both were accepted as `!nopanic` and stopped the program.
#[test]
fn a_clamp_that_does_not_keep_the_range_proves_nothing() {
    let reversed = "pub fn f(x: Int) -> U8 !nopanic {\n    x.clamp(300, 0).to[U8]()\n}\nfn main() {\n    print(f(3))\n}\n";
    let own = "struct S {\n    n: Int\n}\nimpl S {\n    fn clamp(self, lo: Int, hi: Int) -> Int {\n        300\n    }\n}\npub fn f(s: S) -> U8 !nopanic {\n    s.clamp(0, 255).to[U8]()\n}\nfn main() {\n    print(f(S { n: 1 }))\n}\n";
    for src in [reversed, own] {
        assert!(has(src, "E0513"), "{src}{:?}", codes(src));
    }
}

/// What the check accepts: the ways that need no proof, and the proofs it knows.
#[test]
fn what_needs_no_proof_is_accepted() {
    let cases: [(&str, &str); 8] = [
        ("a literal divisor", "pub fn f(a: Int) -> Int !nopanic !noalloc {\n    a / 2\n}\nfn main() {}\n"),
        ("wrapping arithmetic", "pub fn f(a: Int, b: Int) -> Int !nopanic !noalloc {\n    a.wrap_add(b).wrap_mul(3)\n}\nfn main() {}\n"),
        ("floats", "pub fn f(a: Float, b: Float) -> Float !nopanic !noalloc {\n    a / b + a * b - a\n}\nfn main() {}\n"),
        ("a loop over the length", "pub fn f(mut b: Buf[Int]) !nopanic !noalloc {\n    for i in 0..b.len() {\n        b[i] = i\n    }\n}\nfn main() {}\n"),
        ("a loop over an array", "pub fn f(mut b: Array[Int, 4]) !nopanic !noalloc {\n    for i in 0..4 {\n        b[i] = i\n    }\n}\nfn main() {}\n"),
        ("a test of the index", "pub fn f(b: Buf[Int], i: Int) -> Int !nopanic !noalloc {\n    if i >= 0 and i < b.len() {\n        b[i]\n    } else {\n        0\n    }\n}\nfn main() {}\n"),
        ("a private callee, inferred", "fn g(x: Int) -> Int {\n    x.wrap_add(1)\n}\npub fn f(x: Int) -> Int !nopanic !noalloc {\n    g(g(x))\n}\nfn main() {}\n"),
        ("a bounded function value", "pub fn f(g: |Int| -> Int !noalloc, x: Int) -> Int !noalloc {\n    g(x)\n}\npub fn h(x: Int) -> Int {\n    f(|v| v.wrap_add(1), x)\n}\nfn main() {}\n"),
    ];
    for (what, src) in cases {
        assert_eq!(codes(src), Vec::<String>::new(), "{what}");
    }
}

/// The bounds are promises, not effects: a bounded function is called from anywhere, needs no capability, and its callers declare nothing.
#[test]
fn bounds_are_not_effects() {
    let src = "pub fn f(x: Int) -> Int !noalloc !nopanic {\n    x.wrap_add(1)\n}\npub fn g(x: Int) -> Int {\n    f(x)\n}\nfn main() !stdio {\n    print(g(1))\n}\n";
    assert_eq!(codes(src), Vec::<String>::new());
    assert_eq!(common::interp(src).unwrap().trim(), "2");
    // The library's methods say the bounds, and a method with no parameters and no effects is still called without `()` (6.1l: `s.len`).
    assert_eq!(common::interp("fn main() !stdio {
    let s = \"abc\"
    print(s.len + 1)
}
").unwrap().trim(), "4");
    // A signature cannot ask for what it also allows.
    assert!(has("pub fn f() !panic !nopanic {\n}\nfn main() {}\n", "E0515"));
    assert!(has("pub fn f() !alloc !noalloc {\n}\nfn main() {}\n", "E0515"));
    // A closure that prints, given where a bound is wanted, is a bounded closure that is not bounded (E0513), not an effect error.
    let closure = "pub fn t(f: |Int| -> Int !noalloc, x: Int) -> Int !noalloc {\n    f(x)\n}\npub fn u(x: Int) -> Int !stdio {\n    t(|v| {\n        print(v)\n        v\n    }, x)\n}\nfn main() {}\n";
    let codes = codes(closure);
    assert!(codes.contains(&"E0513".to_string()) && !codes.contains(&"E0488".to_string()), "{codes:?}");
}

/// The library's own `!noalloc` and `!nopanic`: what the checker cannot prove again from the bodies is what the library vouches for.
#[test]
fn the_trusted_base_is_what_was_recorded() {
    let dir = common::scratch("bounds-audit");
    let o = common::siq_in(&dir, &["bounds-audit"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let got = o.stdout.replace("\r\n", "\n");
    let path = common::root().join("compiler/tests/expect/bounds_audit.txt");
    if std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty()) {
        std::fs::write(&path, &got).unwrap();
        return;
    }
    let want = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
    assert_eq!(got.trim_end(), want.trim_end(), "the library says a bound the checker cannot prove: review it, then bless with SIQ_BLESS=1");
}

/// The refusals of `tests/bounds/refuse_*.sq`, one line each (`siq check --brief`), as recorded in `refuse_*.expected`
/// (`SIQ_BLESS=1` writes them; read the difference before committing it).
#[test]
fn refusals_are_what_was_recorded() {
    let dir = common::root().join("compiler/tests/bounds");
    let bless = std::env::var_os("SIQ_BLESS").is_some_and(|v| !v.is_empty());
    for name in ["refuse_basic", "refuse_calls", "refuse_values", "refuse_blocks", "refuse_poly"] {
        let src = std::fs::read_to_string(dir.join(format!("{name}.sq"))).unwrap().replace("\r\n", "\n");
        let work = common::program("t.sq", &src);
        let o = common::siq_in(&work, &["check", "--brief", "t.sq"]);
        let _ = std::fs::remove_dir_all(&work);
        let got = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
        let path = dir.join(format!("{name}.expected"));
        if bless {
            std::fs::write(&path, &got).unwrap();
            continue;
        }
        let want = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert_eq!(got.trim_end(), want.trim_end(), "{name}");
    }
}

// ---------------------------------------------------------------- 7.9a: blocks

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

/// The command that runs a wasm module (the module's path follows it), if there is one.
fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| std::process::Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

/// `noalloc { .. }` and `nopanic { .. }` in functions that are not bounded, and bounds through effect parameters (7.9d): the program is accepted and prints the same lines on the
/// interpreter (optimized or not), natively on 1, 2 and 8 threads (leak check, SIR verifier) and on wasm.
#[test]
fn blocks_print_the_same_lines_everywhere() {
    for name in ["ok_blocks", "ok_poly", "ok_grow", "ok_grow_dxil"] {
        same_lines_everywhere(name);
    }
}

fn same_lines_everywhere(name: &str) {
    let dir = common::root().join("compiler/tests/bounds");
    let src = lf(&std::fs::read_to_string(dir.join(format!("{name}.sq"))).unwrap());
    let want = lf(&std::fs::read_to_string(dir.join(format!("{name}.expected"))).unwrap());
    assert_eq!(codes(&src), Vec::<String>::new(), "the program must check clean");
    assert_eq!(lf(&common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap()), want, "interpreter");
    assert_eq!(lf(&common::interp_named(&format!("{name}.sq"), &src, &[], &["--no-opt"]).unwrap()), want, "interpreter, optimizer off");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        for threads in ["1", "2", "8"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
            assert_eq!(out.status.code(), Some(0), "{flags:?} threads={threads}: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "native {flags:?} threads={threads}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target(&format!("{name}.sq"), &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("wasm: {e:?}"));
        let scratch = common::scratch(&format!("bounds-{name}-wasm"));
        let path = scratch.join(&format!("{name}.wasm"));
        std::fs::write(&path, &bytes).unwrap();
        let out = std::process::Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&scratch);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}

/// 9.859: `try_with_capacity`, `try_push`, `try_extend`, `try_to`, `to_int` and `try_text` are `!nopanic` (the programs `ok_grow` and `ok_grow_dxil` carry the mark end to end), and the words
/// they replace are still refused under it.
#[test]
fn panic_free_growth_is_accepted_and_the_old_words_stay_refused() {
    let refused = [
        ("a push", "pub fn f(mut xs: List[Int]) !nopanic {\n    xs.push(1)\n}\nfn main() {}\n"),
        ("with_capacity", "pub fn f(n: Int) -> Int !nopanic {\n    let xs: List[Int] = List.with_capacity(n)\n    xs.len()\n}\nfn main() {}\n"),
        ("a narrowing `to`", "pub fn f(n: Int) -> U8 !nopanic {\n    n.to[U8]()\n}\nfn main() {}\n"),
        ("`Bytes.text`", "pub fn f(b: Bytes) -> Opt[Str] !nopanic {\n    b.text()\n}\nfn main() {}\n"),
    ];
    for (what, src) in refused {
        assert!(has(src, "E0513"), "{what}: E0513 expected, got {:?}", codes(src));
    }
    let accepted = [
        ("try_push", "pub fn f(mut xs: List[Int], own v: Int) -> Res[(), AllocErr] !nopanic {\n    xs.try_push(own v)\n}\nfn main() {}\n"),
        ("try_to", "pub fn f(n: Int) -> Opt[U8] !nopanic {\n    n.try_to[U8]()\n}\nfn main() {}\n"),
        ("a widening", "pub fn f(b: U8) -> Int !noalloc !nopanic {\n    b.to[Int]()\n}\nfn main() {}\n"),
        ("try_text", "pub fn f(b: Bytes) -> Res[Str, Utf8Err] !nopanic {\n    b.try_text()\n}\nfn main() {}\n"),
    ];
    for (what, src) in accepted {
        assert_eq!(codes(src), Vec::<String>::new(), "{what} must check clean");
    }
    // Limits: a count that cannot be an allocation is an error value, never a trap.
    let probe = "fn main() {\n    let a: Res[List[Int], AllocErr] = List.try_with_capacity(-1)\n    let b: Res[List[Int], AllocErr] = List.try_with_capacity(1099511627776)\n    print(\"{a.is_err()} {b.is_err()} {(300).try_to[U8]().is_none()} {(255).try_to[U8]().is_some()}\")\n}\n";
    assert_eq!(lf(&common::interp(probe).unwrap()), "true true true true\n");
}

/// A block bounds the code inside it and nothing else: the function around it is bounded only when it says so, or, if private, when all
/// of its body is; the words are names everywhere else.
#[test]
fn a_block_bounds_the_region_and_the_words_stay_names() {
    // A function with a block is not bounded by it: a bounded caller needs the rest of the body to be bounded too.
    let calls = "fn helper(n: Int) -> Int {\n    noalloc {\n        n.wrap_add(1)\n    }\n    let s = \"n={n}\"\n    s.byte_len()\n}\npub fn f(n: Int) -> Int !noalloc {\n    helper(n)\n}\nfn main() {}\n";
    assert!(has(calls, "E0513"), "{:?}", codes(calls));
    let clean = "fn helper(n: Int) -> Int {\n    noalloc nopanic {\n        n.wrap_add(1)\n    }\n}\npub fn f(n: Int) -> Int !noalloc !nopanic {\n    helper(n)\n}\nfn main() {}\n";
    assert_eq!(codes(clean), Vec::<String>::new());
    // The code outside is free, whatever it does.
    let outside = "fn f(xs: List[Int], i: Int) -> Int {\n    let ys = [i]\n    let a = xs[i] + ys[0]\n    noalloc nopanic {\n        a.wrap_add(1)\n    }\n}\nfn main() {}\n";
    assert_eq!(codes(outside), Vec::<String>::new());
    // `noalloc` and `nopanic` are names where no `{` follows them, and in a condition.
    let names = "struct S {\n    noalloc: Int\n    nopanic: Bool\n}\nfn main() {\n    let noalloc = true\n    let nopanic = S { noalloc: 1, nopanic: false }\n    let r = if noalloc {\n        nopanic.noalloc\n    } else {\n        2\n    }\n    match noalloc {\n        true => print(\"{r}\")\n        false => print(\"no\")\n    }\n}\n";
    assert_eq!(codes(names), Vec::<String>::new());
    assert_eq!(common::interp(names).unwrap().trim(), "1");
    // The same bound twice is not a block.
    assert!(!codes("fn main() {\n    noalloc noalloc {\n        1\n    }\n}\n").is_empty());
    // A bounded function that has a block is still checked as a whole, once.
    let whole = "pub fn f(n: Int) -> Int !noalloc {\n    nopanic {\n        n.wrap_add(1)\n    }\n    let s = \"n={n}\"\n    s.byte_len()\n}\nfn main() {}\n";
    assert!(has(whole, "E0511"));
    // A block in a closure is checked whatever the closure is for.
    let closure = "fn main() {\n    let f = |x: Int| {\n        noalloc {\n            let ys = [x]\n            ys.len()\n        }\n    }\n    print(\"{f(1)}\")\n}\n";
    assert!(has(closure, "E0511"));
}

/// The `!noalloc` functions of the library that give back an `Opt` cost nothing where the value is matched: they are inlined there
/// (`Int.try_to` was refused with `E0511`, and so were the `checked_` methods and `List.last`). A function that returns the `Opt`
/// itself builds it, as every function does.
#[test]
fn library_options_matched_in_place_allocate_nothing() {
    let calls = ["n.try_to[U8]()", "n.try_to[U16]()", "n.try_to[U32]()", "n.try_to[I8]()", "n.try_to[I16]()", "n.try_to[I32]()"];
    let ints = ["n.checked_div(2)", "n.checked_rem(2)", "n.checked_abs()", "n.checked_mul(3)", "n.checked_pow(3)", "n.checked_gcd(3)", "xs.first()", "xs.last()", "xs.get(0)"];
    let mut src = String::new();
    let mut sum = Vec::new();
    for (k, (call, value)) in calls.iter().map(|c| (c, "v.to[Int]()")).chain(ints.iter().map(|c| (c, "v"))).enumerate() {
        src.push_str(&format!("pub fn f{k}(n: Int, xs: List[Int]) -> Int !noalloc !nopanic {{\n    match {call} {{\n        some(v) => {value},\n        none => -1,\n    }}\n}}\n"));
        sum.push(format!("{{f{k}(200, [4, 5])}}"));
    }
    src.push_str(&format!("fn main() {{\n    print(\"{}\")\n}}\n", sum.join(" ")));
    assert_eq!(codes(&src), Vec::<String>::new());
    assert_eq!(lf(&common::interp(&src).unwrap()), "200 200 200 -1 200 200 100 0 200 600 8000000 1 4 5 4\n");
    let returned = "pub fn f(n: Int) -> Opt[U8] !noalloc {\n    n.try_to[U8]()\n}\nfn main() {}\n";
    assert!(has(returned, "E0511"));
}

const INT_TYPES: [(&str, u32); 8] = [("I8", 8), ("I16", 16), ("I32", 32), ("Int", 64), ("U8", 8), ("U16", 16), ("U32", 32), ("U64", 64)];

fn one_fn(ty: &str, params: &str, body: &str) -> String {
    format!("pub fn f({params}) -> {ty} !nopanic {{\n    {body}\n}}\nfn main() {{}}\n")
}

/// A shift traps from the width of the number it shifts on, not from 64 on: `x << 9` on a `U8` was accepted as `!nopanic` and stopped
/// the program when it ran.
#[test]
fn a_shift_traps_from_the_width_of_its_type_on() {
    for (ty, bits) in INT_TYPES {
        for op in ["<<", ">>"] {
            let p = format!("x: {ty}");
            let fine = one_fn(ty, &p, &format!("x {op} {}", bits - 1));
            assert_eq!(codes(&fine), Vec::<String>::new(), "{ty} {op} {}", bits - 1);
            for count in [bits.to_string(), "63".into(), "64".into(), "-1".into()] {
                if count == "63" && bits == 64 {
                    continue;
                }
                let src = one_fn(ty, &p, &format!("x {op} {count}"));
                assert!(has(&src, "E0512"), "{ty} {op} {count}: {:?}", codes(&src));
            }
            let computed = one_fn(ty, &format!("x: {ty}, n: Int"), &format!("x {op} n"));
            assert!(has(&computed, "E0512"), "{ty} {op} n: {:?}", codes(&computed));
        }
    }
    let literal = one_fn("U8", "", "let z: U8 = 1 << 9\n    z");
    assert!(has(&literal, "E0512"), "{:?}", codes(&literal));
    // The refused shift is one that stops the program.
    let run = "fn f(x: U8) -> U8 {\n    x << 9\n}\nfn main() {\n    print(f(3))\n}\n";
    let trap = common::interp(run).unwrap_err();
    assert!(trap.contains("shift by 9 is out of range for a 8-bit integer"), "{trap}");
}

/// Two literals are computed when the program runs, in the type they have there: a result outside it stops the program.
#[test]
fn literal_arithmetic_that_overflows_is_not_nopanic() {
    let refused = [
        ("U8", "200 + 100"),
        ("U8", "0 - 1"),
        ("U8", "16 * 16"),
        ("I8", "100 + 100"),
        ("I16", "200 * 200"),
        ("U16", "65535 + 1"),
        ("U32", "65536 * 65536"),
        ("I32", "2147483647 + 1"),
        ("Int", "9223372036854775807 + 1"),
        ("Int", "4294967296 * 4294967296"),
    ];
    for (ty, body) in refused {
        let src = one_fn(ty, "", &format!("let z: {ty} = {body}\n    z"));
        assert!(has(&src, "E0512"), "{ty}: {body}: {:?}", codes(&src));
        let run = format!("fn main() {{\n    let z: {ty} = {body}\n    print(z)\n}}\n");
        assert!(common::interp(&run).unwrap_err().contains("overflow"), "{ty}: {body} must stop the program");
    }
    let fine = [("U8", "100 + 155"), ("U8", "255 - 255"), ("I8", "64 + 63"), ("Int", "9223372036854775806 + 1"), ("Int", "3 * 4")];
    for (ty, body) in fine {
        let src = one_fn(ty, "", &format!("let z: {ty} = {body}\n    z"));
        assert_eq!(codes(&src), Vec::<String>::new(), "{ty}: {body}");
    }
}

/// `a += b` panics as `a = a + b` does: on integer lanes, and through an operator the program wrote.
#[test]
fn compound_assignment_is_checked_like_the_operator() {
    for ty in ["U8x16", "I32x4", "I64x2"] {
        for op in ["+=", "-=", "*="] {
            let src = format!("pub fn f(a: {ty}, w: {ty}) -> {ty} !nopanic {{\n    var v = a\n    v {op} w\n    v\n}}\nfn main() {{}}\n");
            assert!(has(&src, "E0512"), "{ty} {op}: {:?}", codes(&src));
        }
    }
    let float = "pub fn f(a: F32x4, w: F32x4) -> F32x4 !nopanic {\n    var v = a\n    v += w\n    v /= w\n    v\n}\nfn main() {}\n";
    assert_eq!(codes(float), Vec::<String>::new());
    // A method of a trait says its bounds: without `!nopanic` on it `p += q` is refused, as `p + q` is.
    let own = |bound: &str, body: &str| {
        format!("struct P {{\n    n: U8\n}}\nimpl Add for P {{\n    fn add(self, o: P) -> P{bound} {{\n        P {{ n: {body} }}\n    }}\n}}\npub fn f(mut p: P, q: P) !nopanic {{\n    p += q\n}}\nfn main() {{}}\n")
    };
    for (bound, body, code) in [("", "self.n + o.n", "E0513"), ("", "self.n.wrap_add(o.n)", "E0513"), (" !nopanic", "self.n + o.n", "E0512")] {
        let src = own(bound, body);
        assert!(has(&src, code), "{bound} {body}: {:?}", codes(&src));
    }
    assert_eq!(codes(&own(" !nopanic", "self.n.wrap_add(o.n)")), Vec::<String>::new());
}

/// Joining and repeating a text or a list builds a new one, however it is written.
#[test]
fn joining_and_repeating_is_not_noalloc() {
    let cases = [
        "pub fn f(mut s: Str, n: Int) !noalloc {\n    s *= n\n}\n",
        "pub fn f(s: Str, n: Int) -> Int !noalloc {\n    (s * n).byte_len()\n}\n",
        "pub fn f(mut xs: List[Int], ys: List[Int]) !noalloc {\n    xs += ys\n}\n",
        "pub fn f(mut xs: List[Int], n: Int) !noalloc {\n    xs *= n\n}\n",
    ];
    for f in cases {
        let src = format!("{f}fn main() {{}}\n");
        assert!(has(&src, "E0511"), "{src}{:?}", codes(&src));
    }
}

// ---------------------------------------------------------------- generic functions (9.900)

/// A type whose `eq`, `cmp` and `show` allocate and panic.
const BAD: &str = "use std.math\nuse std.deque\nuse std.heap\nstruct V {\n    x: Int\n}\nimpl Eq for V {\n    fn eq(self, o: V) -> Bool {\n        let s = [o.x]\n        s[0] == self.x\n    }\n}\nimpl Ord for V {\n    fn cmp(self, o: V) -> Order {\n        let s = [o.x]\n        if self.x < s[0] { Order.Less } else { Order.Greater }\n    }\n}\nimpl Show for V {\n    fn show(self) -> Str {\n        let s = [self.x]\n        \"{s[0]}\"\n    }\n}\nimpl Index[Int, Int] for V {\n    fn index(self, k: Int) -> Int {\n        let s = [self.x]\n        s[k]\n    }\n}\n";

/// The library's generics, and those of the program that forward to them, run the impls of the type arguments: they were judged
/// without them, so a bounded function allocated and panicked in the program's own `eq`.
#[test]
fn a_generic_function_is_judged_by_the_impls_of_its_type_arguments() {
    // What the program declares, the parameters and the result of the bounded function, its body, and the bounds that must be refused.
    let both = ["noalloc", "nopanic"];
    let alloc = ["noalloc"];
    let cases: [(&str, &str, &str, &str, &[&str]); 24] = [
        ("`contains`", "", "(xs: List[V], v: V) -> Bool", "xs.contains(v)", &both),
        ("`index_of`", "", "(xs: List[V], v: V) -> Opt[Int]", "xs.index_of(v)", &both),
        ("`math.min`", "", "(a: V, b: V) -> Int", "math.min(a, b).x", &both),
        ("`math.max`", "", "(a: V, b: V) -> Int", "math.max(a, b).x", &both),
        ("`math.clamp`", "", "(a: V, b: V) -> Int", "math.clamp(a, a, b).x", &alloc),
        ("`Deque.contains`", "", "(d: deque.Deque[V], v: V) -> Bool", "d.contains(v)", &alloc),
        ("a private generic of the program", "fn has[T: Eq](xs: List[T], v: T) -> Bool {\n    xs.contains(v)\n}\n", "(xs: List[V], v: V) -> Bool", "has(xs, v)", &both),
        ("two private generics", "fn has[T: Eq](xs: List[T], v: T) -> Bool {\n    xs.contains(v)\n}\nfn has2[U: Eq](xs: List[U], v: U) -> Bool {\n    has(xs, v)\n}\n", "(xs: List[V], v: V) -> Bool", "has2(xs, v)", &both),
        ("a generic with a type argument written", "fn has[T: Eq](xs: List[T], v: T) -> Bool {\n    xs.contains(v)\n}\n", "(xs: List[V], v: V) -> Bool", "has[V](xs, v)", &both),
        ("a function that calls itself with a larger type", "fn deep[T: Eq](xs: List[T], n: Int) -> Bool {\n    if n > 0 {\n        deep([xs], n - 1)\n    } else {\n        xs == xs\n    }\n}\n", "(xs: List[V]) -> Bool", "deep(xs, 3)", &both),
        ("a method of a generic struct", "struct Box[T] {\n    items: List[T]\n}\nimpl[T: Eq] Box[T] {\n    fn has(self, v: T) -> Bool {\n        self.items.contains(v)\n    }\n}\n", "(b: Box[V], v: V) -> Bool", "b.has(v)", &both),
        ("a generic `impl Eq` over a library type", "struct Box[T] {\n    item: T\n}\nimpl[T: Eq] Eq for Box[T] {\n    fn eq(self, o: Box[T]) -> Bool !noalloc {\n        self.item == o.item\n    }\n}\nimpl Eq for W {\n    fn eq(self, o: W) -> Bool !noalloc {\n        true\n    }\n}\nstruct W {\n    n: Int\n}\n", "(a: Box[List[V]], b: Box[List[V]]) -> Bool", "a == b", &alloc),
        ("a tuple in a list", "", "(xs: List[(Int, V)], v: (Int, V)) -> Bool", "xs.contains(v)", &both),
        ("a derived `Eq` of a generic struct", "@derive(Eq)\nstruct P[T] {\n    a: T\n}\n", "(xs: List[P[V]], v: P[V]) -> Bool", "xs.contains(v)", &both),
        ("a list of lists", "", "(xs: List[List[V]], v: List[V]) -> Bool", "xs.contains(v)", &both),
        ("a block", "", "(xs: List[V], v: V) -> Bool", "noalloc nopanic {\n        xs.contains(v)\n    }", &both),
        ("a closure", "fn run(f: |V| -> Bool !noalloc !nopanic, v: V) -> Bool !noalloc !nopanic {\n    f(v)\n}\n", "(xs: List[V], v: V) -> Bool", "run(|x| xs.contains(x), v)", &both),
        ("a function given as a value", "fn has[T: Eq](xs: List[T], v: T) -> Bool {\n    xs.contains(v)\n}\n", "(xs: List[V], v: V) -> Bool", "let f: |List[V], V| -> Bool !noalloc !nopanic = has\n    f(xs, v)", &both),
        ("a function passed as a value", "fn has[T: Eq](xs: List[T], v: T) -> Bool {\n    xs.contains(v)\n}\nfn run(f: |List[V], V| -> Bool !noalloc !nopanic, xs: List[V], v: V) -> Bool !noalloc !nopanic {\n    f(xs, v)\n}\n", "(xs: List[V], v: V) -> Bool", "run(has, xs, v)", &both),
        ("`==` in a generic, of a library type", "fn same[T: Eq](a: T, b: T) -> Bool {\n    a == b\n}\n", "(a: Map[Int, Int], b: Map[Int, Int]) -> Bool", "same(a, b)", &both),
        ("an index of a type parameter", "fn first[T: Index[Int, Int]](a: T) -> Int {\n    a[0]\n}\n", "(v: V) -> Int", "first(v)", &both),
        ("`Str.of_item`", "", "(v: V) -> Int", "Str.of_item(v).byte_len()", &both),
        ("a bounded generic with `contains`", "pub fn has[T: Eq](xs: List[T], v: T) -> Bool !noalloc !nopanic {\n    xs.contains(v)\n}\n", "(x: Int) -> Int", "x", &both),
        ("a bounded generic with a closure", "fn run(f: |Int| -> Bool !noalloc !nopanic) -> Bool !noalloc !nopanic {\n    f(0)\n}\nfn has[T: Eq](xs: List[T], v: T) -> Bool {\n    run(|_i| xs.contains(v))\n}\n", "(x: Int) -> Int", "x", &both),
    ];
    for (what, decls, sig, body, bounds) in cases {
        for bound in bounds {
            let src = format!("{BAD}{decls}pub fn f{sig} !{bound} {{\n    {body}\n}}\nfn main() {{}}\n");
            let codes = codes(&src);
            assert!(codes.iter().any(|c| c == "E0513"), "{what} !{bound}: E0513 expected, got {codes:?}");
        }
    }
}

/// A function that says a bound keeps it for every type it is used with, so a use with a type that does not is refused, also where
/// the function that uses it has no bound.
#[test]
fn a_bound_of_a_generic_is_kept_for_every_type_it_is_used_with() {
    let same = "pub fn same[T: Eq](a: T, b: T) -> Bool !noalloc {\n    a == b\n}\n";
    let direct = format!("{same}pub fn f(a: Map[Int, Int], b: Map[Int, Int]) -> Bool {{\n    same(a, b)\n}}\nfn main() {{}}\n");
    assert!(has(&direct, "E0513"), "{:?}", codes(&direct));
    let forwarded = format!("{same}fn g[U: Eq](a: U, b: U) -> Bool {{\n    same(a, b)\n}}\nfn h(a: Map[Int, Int]) -> Bool {{\n    g(a, a)\n}}\nfn main() {{}}\n");
    assert!(has(&forwarded, "E0513"), "{:?}", codes(&forwarded));
    let block = "fn g[T: Eq](a: T, b: T) -> Bool {\n    noalloc {\n        a == b\n    }\n}\nfn h(a: Map[Int, Int]) -> Bool {\n    g(a, a)\n}\nfn main() {}\n";
    assert!(has(block, "E0513"), "{:?}", codes(block));
    let fine = format!("{same}fn h(a: List[Int], b: Str) -> Bool {{\n    same(a, a) and same(b, b)\n}}\nfn main() {{}}\n");
    assert_eq!(codes(&fine), Vec::<String>::new());
}

/// The report is at the program's own call and says what runs and through what.
#[test]
fn a_report_through_a_generic_names_the_chain() {
    let src = format!("{BAD}fn has[T: Eq](xs: List[T], v: T) -> Bool {{\n    xs.contains(v)\n}}\npub fn f(xs: List[V], v: V) -> Bool !noalloc {{\n    has(xs, v)\n}}\nfn main() {{}}\n");
    let found = common::findings(&src);
    let want = "`has` is called here and runs `eq` of `V` through `contains`, which is not `!noalloc`, in `f`";
    assert_eq!(found, vec![("E0513".to_string(), want.to_string())]);
    let line = src[..src.find("    has(xs, v)").unwrap()].matches('\n').count() + 1;
    let at = common::check_json(&src)[0].get("at").and_then(|a| a.get("line")).and_then(|l| l.as_i64());
    assert_eq!(at, Some(line as i64));
}

/// The other side: what runs is what counts, for the types it runs on.
#[test]
fn a_generic_over_types_whose_impls_keep_the_bounds_is_accepted() {
    let has = "fn has[T: Eq](xs: List[T], v: T) -> Bool {\n    xs.contains(v)\n}\nfn same[T: Eq](a: T, b: T) -> Bool {\n    a == b\n}\n";
    let good = "struct G {\n    n: Int\n}\nimpl Eq for G {\n    fn eq(self, o: G) -> Bool !noalloc !nopanic {\n        self.n == o.n\n    }\n}\nimpl Ord for G {\n    fn cmp(self, o: G) -> Order !noalloc !nopanic {\n        if self.n < o.n { Order.Less } else if self.n > o.n { Order.Greater } else { Order.Equal }\n    }\n}\n@derive(Eq)\nstruct P[T] {\n    a: T\n}\n";
    let cases: [(&str, &str, &str); 9] = [
        ("`Int` while another type has bad impls", "(xs: List[Int], v: Int) -> Bool", "has(xs, v)"),
        ("`==` in a private generic, of `Int`", "(a: Int, b: Int) -> Bool", "same(a, b)"),
        ("`contains` with an `eq` that says the bounds", "(xs: List[G], v: G) -> Bool", "xs.contains(v)"),
        ("forwarding to it", "(xs: List[G], v: G) -> Bool", "has(xs, v) and same(v, v)"),
        ("`math.min` with a `cmp` that says the bounds", "(a: G, b: G) -> Int", "math.min(a, b).n"),
        ("lists of it", "(xs: List[List[G]], v: List[G]) -> Bool", "has(xs, v)"),
        ("a derived `Eq` of a generic struct over `Int`", "(xs: List[P[Int]], v: P[Int]) -> Bool", "has(xs, v) and same(v, v)"),
        ("`len` of a map with such keys", "(m: Map[V, Int]) -> Int", "m.len()"),
        ("floats and text", "(a: Float, s: Str) -> Bool", "same(a, a) and same(s, s)"),
    ];
    for (what, sig, body) in cases {
        let src = format!("{BAD}{good}{has}pub fn f{sig} !noalloc !nopanic {{\n    {body}\n}}\nfn main() {{}}\n");
        assert_eq!(codes(&src), Vec::<String>::new(), "{what}");
    }
    // `peek` compares nothing (under `!noalloc` the `Opt` it gives back is refused for another reason).
    let peek = format!("{BAD}pub fn f(h: heap.Heap[V]) -> Bool !nopanic {{\n    h.peek().is_some()\n}}\nfn main() {{}}\n");
    assert_eq!(codes(&peek), Vec::<String>::new());
}

/// A method a trait gives a body is judged by the bounds the trait declares for it: callers take them as said.
#[test]
fn a_method_a_trait_gives_a_body_keeps_the_bounds_the_trait_declares() {
    let cases: [(&str, &str, &str, &str); 3] = [
        ("a list literal", "!noalloc", "let s = [1]\n        s.len()", "E0511"),
        ("an index", "!nopanic", "let s = [1]\n        s[5]", "E0512"),
        ("`contains` of `Self`", "!nopanic", "let xs = [self]\n        if xs.contains(self) { 1 } else { 0 }", "E0513"),
    ];
    for (what, bound, body, code) in cases {
        let src = format!("{BAD}trait Twice: Eq {{\n    fn twice(self) -> Int {bound} {{\n        {body}\n    }}\n}}\nimpl Twice for V {{\n}}\nfn main() {{}}\n");
        let codes = codes(&src);
        assert_eq!(codes, vec![code.to_string()], "{what}");
    }
    // An `impl` that writes none takes the trait's method and its word, also through a generic.
    let kept = "trait Twice {\n    fn one(self) -> Int !noalloc !nopanic\n    fn twice(self) -> Int !noalloc !nopanic {\n        self.one()\n    }\n}\nstruct S {\n    n: Int\n}\nimpl Twice for S {\n    fn one(self) -> Int !noalloc !nopanic {\n        self.n\n    }\n}\nfn g[T: Twice](x: T) -> Int {\n    x.twice()\n}\nfn f(s: S, d: dyn Twice) -> Int !noalloc !nopanic {\n    if s.n > 0 { g(s) } else { d.twice() }\n}\nfn main() {\n    let d = S { n: 3 }.to[dyn Twice]()\n    print(f(S { n: 2 }, d))\n}\n";
    assert_eq!(codes(kept), Vec::<String>::new());
    // The same of a trait of the library, whose word is trusted.
    let library = "use std.fp\nfn code[T: Fmt](x: T) -> Int {\n    x.to_bits()\n}\nfn f(x: fp.Fp16) -> Int !noalloc {\n    code(x)\n}\nfn main() {}\n";
    assert_eq!(codes(library), Vec::<String>::new());
}

/// A generic used with a trait object runs the object's methods: what the trait says is all that is known of them.
#[test]
fn a_generic_used_with_a_trait_object_takes_the_word_of_the_trait() {
    let head = "trait Sh {\n    fn area(self) -> Int !nopanic\n}\nstruct S {\n    n: Int\n}\nimpl Sh for S {\n    fn area(self) -> Int !nopanic {\n        self.n\n    }\n}\nfn area[T: Sh](x: T) -> Int {\n    x.area()\n}\nfn text[T: Show](x: T) -> Str {\n    \"{x}\"\n}\n";
    let kept = format!("{head}fn f(s: dyn Sh) -> Int !nopanic {{\n    area(s)\n}}\nfn main() {{}}\n");
    assert_eq!(codes(&kept), Vec::<String>::new());
    // `Show` says no bounds, so no bounded function writes a `dyn Show`.
    let refused = format!("{head}fn f(s: dyn Show) -> Str !nopanic {{\n    text(s)\n}}\nfn main() {{}}\n");
    assert_eq!(codes(&refused), vec!["E0513".to_string()]);
}

/// A function value inside a tuple, an optional, a result, a list, a struct or a variant is held to the bounds its type states there, as
/// one that is on its own is; also through the arms of an `if` or a `match`.
#[test]
fn a_function_value_in_a_compound_type_is_held_to_its_bounds() {
    let head = "type G = |Int| -> Int !noalloc\nfn f(x: Int) -> Int {\n    [x].len()\n}\nfn good(x: Int) -> Int !noalloc {\n    x\n}\nstruct S {\n    g: (G, Int)\n}\nstruct W[T] {\n    v: T\n}\nenum E {\n    One(G)\n    Two { h: G }\n}\nfn use_it(_t: (G, Int)) {\n}\n";
    let cases: [(&str, &str); 24] = [
        ("a tuple", "fn t(_c: Bool) {\n    let _a: (G, Int) = (f, 1)\n}"),
        ("an optional", "fn t(_c: Bool) {\n    let _a: Opt[G] = some(f)\n}"),
        ("an ok", "fn t(_c: Bool) {\n    let _a: Res[G, Str] = ok(f)\n}"),
        ("an err", "fn t(_c: Bool) {\n    let _a: Res[Str, G] = err(f)\n}"),
        ("a list of tuples", "fn t(_c: Bool) {\n    let _a: List[(G, Int)] = [(f, 1)]\n}"),
        ("a tuple in a struct", "fn t(_c: Bool) {\n    let _a = S { g: (f, 2) }\n}"),
        ("a variant", "fn t(_c: Bool) {\n    let _a = E.One(f)\n}"),
        ("a struct variant", "fn t(_c: Bool) {\n    let _a = E.Two { h: f }\n}"),
        ("a generic struct", "fn t(_c: Bool) {\n    let _a: W[G] = W { v: f }\n}"),
        ("a push", "fn t(_c: Bool) {\n    var a: List[G] = []\n    a.push(f)\n}"),
        ("a variable that holds a tuple", "fn t(_c: Bool) {\n    let v = (f, 1)\n    let _a: (G, Int) = v\n}"),
        ("a variable that holds an optional", "fn t(_c: Bool) {\n    let v = some(f)\n    let _a: Opt[G] = v\n}"),
        ("an argument", "fn t(_c: Bool) {\n    use_it((f, 1))\n}"),
        ("a `return`", "fn t(_c: Bool) -> Opt[G] {\n    return some(f)\n}"),
        ("a last value", "fn t(_c: Bool) -> Opt[G] {\n    some(f)\n}"),
        ("the arms of an `if`", "fn t(c: Bool) {\n    let _a: (G, Int) = if c { (good, 1) } else { (f, 2) }\n}"),
        ("the arms of a `match`", "fn t(c: Bool) {\n    let _a: Opt[G] = match c {\n        true => some(f)\n        _ => none\n    }\n}"),
        ("a block", "fn t(_c: Bool) {\n    let _a: (G, Int) = {\n        (f, 1)\n    }\n}"),
        ("a closure in a tuple", "fn t(_c: Bool) {\n    let _a: (G, Int) = (|x| [x].len(), 1)\n}"),
        ("an assignment", "fn t(_c: Bool) {\n    var a: (G, Int) = (good, 1)\n    a = (f, 1)\n}"),
        ("a method's last value", "struct M {}\nimpl M {\n    fn t(self) -> Opt[G] {\n        some(f)\n    }\n}"),
        ("a call of a function value", "fn t(_c: Bool) {\n    let h: |(G, Int)| -> () = use_it\n    h((f, 1))\n}"),
        ("a map", "fn t(_c: Bool) {\n    var m: Map[Int, G] = Map.new()\n    let _o = m.insert(1, f)\n}"),
        ("a field written short", "struct N {\n    h: Opt[G]\n}\nfn t(_c: Bool) {\n    let h = some(f)\n    let _a = N { h }\n}"),
    ];
    for (what, body) in cases {
        let got = codes(&format!("{head}{body}\nfn main() {{}}\n"));
        assert!(!got.is_empty() && got.iter().all(|c| ["E0511", "E0513", "E0514"].contains(&c.as_str())), "{what}: a refusal expected, got {got:?}");
        // The same place takes a function that keeps the bound.
        let kept = format!("{head}{}\nfn main() {{}}\n", body.replace("(f,", "(good,").replace("(f)", "(good)").replace("h: f }", "h: good }").replace("v: f }", "v: good }").replace("(1, f)", "(1, good)").replace("|x| [x].len()", "|x| x"));
        assert_eq!(codes(&kept), Vec::<String>::new(), "{what}, kept");
    }
}

/// An element of a list of functions is called: its index is proved as any other is, a constant list, a variable and a field alike.
#[test]
fn a_function_taken_from_a_list_is_called_with_a_proved_index() {
    let head = "fn one() -> Int !noalloc !nopanic {\n    1\n}\nconst F: List[|| -> Int !nopanic] = [one]\nstruct B {\n    fs: List[|| -> Int !nopanic]\n}\n";
    let proved = [
        ("a constant list", "fn f(k: Int) -> Int !nopanic {\n    if k >= 0 and k < F.len() {\n        F[k]()\n    } else {\n        0\n    }\n}"),
        ("a constant list after a test that leaves", "fn f(k: Int) -> Int !nopanic {\n    if k < 0 or k >= F.len() {\n        return 0\n    }\n    F[k]()\n}"),
        ("a variable", "fn f(fs: List[|| -> Int !nopanic], k: Int) -> Int !nopanic {\n    if k >= 0 and k < fs.len() {\n        fs[k]()\n    } else {\n        0\n    }\n}"),
    ];
    for (what, body) in proved {
        assert_eq!(codes(&format!("{head}{body}\nfn main() {{}}\n")), Vec::<String>::new(), "{what}");
    }
    // (a list in a field is never proved, called or read: the index is counted as such, not as a call that cannot be seen into)
    let unproved = [
        ("a constant list", "fn f(k: Int) -> Int !nopanic {\n    F[k]()\n}"),
        ("a variable", "fn f(fs: List[|| -> Int !nopanic], k: Int) -> Int !nopanic {\n    fs[k]()\n}"),
        ("a field", "fn f(b: B, k: Int) -> Int !nopanic {\n    b.fs[k]()\n}"),
    ];
    for (what, body) in unproved {
        assert_eq!(codes(&format!("{head}{body}\nfn main() {{}}\n")), vec!["E0512".to_string()], "{what}");
    }
}

/// Bounds in function-type parameters are contravariant and checked everywhere (including when the outer type is unbounded,
/// in generic structs, in `List.set`/`Shared.set`, and inside unbounded closures).
#[test]
fn fn_param_bounds_and_generic_containers_are_checked() {
    let head = r#"fn h(f: |Int| -> Int !noalloc !nopanic, x: Int) -> Int !noalloc !nopanic {
    f(x)
}
fn g(x: Int) -> Int {
    var xs: List[Int] = []
    for i in 0..x { xs.push(i) }
    xs.len()
}
fn good(x: Int) -> Int !noalloc !nopanic {
    x
}
struct Box[T] { val: T }
"#;
    let refused = [
        ("fn param bound weakened (outer bounded)", "pub fn k(x: Int) -> Int !noalloc !nopanic {\n    let v: |(|Int| -> Int), Int| -> Int !noalloc !nopanic = h\n    v(g, x)\n}"),
        ("fn param bound weakened (outer unbounded)", "pub fn k(x: Int) -> Int {\n    let v: |(|Int| -> Int), Int| -> Int = h\n    v(g, x)\n}"),
        ("fn param bound in tuple", "pub fn k() {\n    let _p: (|(|Int| -> Int), Int| -> Int, Int) = (h, 0)\n}"),
        ("closure param bound weakened", "pub fn k() {\n    let _v: |(|Int| -> Int), Int| -> Int = |f: |Int| -> Int !noalloc, x: Int| f(x)\n}"),
        ("generic struct literal", "pub fn k() {\n    let _b: Box[|Int| -> Int !noalloc] = Box { val: g }\n}"),
        ("list set", "pub fn k() {\n    var xs: List[|Int| -> Int !noalloc] = [good]\n    xs.set(0, g)\n}"),
        ("shared set", "pub fn k() {\n    let sh: Shared[|Int| -> Int !noalloc] = Shared.new(good)\n    sh.set(g)\n}"),
        ("inside unbounded closure", "pub fn k() {\n    let c = || {\n        let f: |Int| -> Int !noalloc = g\n        f(1)\n    }\n    let _ = c()\n}"),
    ];
    for (what, body) in refused {
        let got = codes(&format!("{head}{body}\nfn main() {{}}\n"));
        assert!(!got.is_empty() && got.iter().all(|c| ["E0511", "E0513", "E0514"].contains(&c.as_str())), "{what}: refusal expected, got {got:?}");
    }
    // Strengthening a parameter bound is valid (contravariance): an unbounded-param fn fits where a bounded-param fn is expected.
    let ok_contra = r#"fn takes_any(f: |Int| -> Int, x: Int) -> Int { f(x) }
fn main() {
    let _v: |(|Int| -> Int !noalloc), Int| -> Int = takes_any
}
"#;
    assert_eq!(codes(ok_contra), Vec::<String>::new(), "contravariant strengthening must be allowed");
}

/// A `mut self` method call, a `mut` argument, or a closure mutating the receiver/owner invalidates loop index proofs on its fields.
#[test]
fn mut_self_and_owner_mutations_invalidate_field_index_proofs() {
    let cases = [
        ("mut self method on self", r#"struct H { b: Buf[Int] }
impl H {
    fn shrink(mut self, z: Buf[Int]) !nopanic { self.b = z }
    fn poke(mut self, z: Buf[Int]) !nopanic {
        for i in 0..self.b.len() {
            self.shrink(z)
            self.b[i] = 1
        }
    }
}
fn main() {}
"#),
        ("mut self method on local", r#"struct H { b: Buf[Int] }
impl H {
    fn shrink(mut self, z: Buf[Int]) !nopanic { self.b = z }
}
fn poke(mut h: H, z: Buf[Int]) !nopanic {
    for i in 0..h.b.len() {
        h.shrink(z)
        h.b[i] = 1
    }
}
fn main() {}
"#),
        ("mut arg to free fn on self", r#"struct H { b: Buf[Int] }
fn shrink_free(mut h: H, z: Buf[Int]) !nopanic { h.b = z }
impl H {
    fn poke(mut self, z: Buf[Int]) !nopanic {
        for i in 0..self.b.len() {
            shrink_free(mut self, z)
            self.b[i] = 1
        }
    }
}
fn main() {}
"#),
        ("mut self method on nested field", r#"struct Inner { b: Buf[Int] }
impl Inner {
    fn shrink(mut self, z: Buf[Int]) !nopanic { self.b = z }
}
struct Outer { inner: Inner }
impl Outer {
    fn poke(mut self, z: Buf[Int]) !nopanic {
        for i in 0..self.inner.b.len() {
            self.inner.shrink(z)
            self.inner.b[i] = 1
        }
    }
}
fn main() {}
"#),
        ("closure byref mutates buffer", r#"fn run(f: || -> () !nopanic) !nopanic { f() }
fn poke(mut b: Buf[Int], z: Buf[Int]) !nopanic {
    for i in 0..b.len() {
        run(|| { b = z })
        b[i] = 1
    }
}
fn main() {}
"#),
    ];
    for (what, src) in cases {
        let got = codes(src);
        assert!(got.contains(&"E0512".to_string()), "{what}: E0512 expected, got {got:?}");
    }
    // Unrelated field mutation must NOT invalidate the proof on `self.b`.
    let ok_other = r#"struct H { b: Buf[Int], n: Int }
impl H {
    fn poke(mut self) !nopanic {
        for i in 0..self.b.len() {
            self.n = i
            self.b[i] = 1
        }
    }
}
fn main() {}
"#;
    assert_eq!(codes(ok_other), Vec::<String>::new(), "unrelated field write must keep proof");
}

/// Destructuring `let` type annotations (tuples, wildcards, structs, slices, nested patterns) and `test` blocks enforce bounds.
#[test]
fn destructuring_let_and_test_annotations_check_bounds() {
    let head = r#"fn g(x: Int) -> Int {
    var xs: List[Int] = []
    for i in 0..x { xs.push(i) }
    xs.len()
}
fn good(x: Int) -> Int !noalloc !nopanic { x }
struct S { f: |Int| -> Int !noalloc !nopanic }
"#;
    let refused = [
        ("tuple let", "pub fn k(x: Int) -> Int !noalloc !nopanic {\n    let (a, b): (|Int| -> Int !noalloc !nopanic, Int) = (g, 0)\n    a(x).wrap_add(b)\n}"),
        ("wildcard tuple let", "pub fn k() {\n    let (_, _): (Int, |Int| -> Int !noalloc) = (0, g)\n}"),
        ("wildcard let", "pub fn k() {\n    let _: |Int| -> Int !noalloc = g\n}"),
        ("nested tuple let", "pub fn k() {\n    let (x, (f, _)): (Int, (|Int| -> Int !noalloc, Int)) = (1, (g, 2))\n    let _ = f(x)\n}"),
        ("struct pattern let", "pub fn k() {\n    let S { f }: S = S { f: g }\n    let _ = f(1)\n}"),
        ("inside test block", "test \"bounds in test\" {\n    let (a, _): (|Int| -> Int !noalloc, Int) = (g, 0)\n    assert(a(1) >= 0)\n}"),
    ];
    for (what, body) in refused {
        let got = codes(&format!("{head}{body}\nfn main() {{}}\n"));
        assert!(!got.is_empty() && got.iter().all(|c| ["E0511", "E0513", "E0514"].contains(&c.as_str())), "{what}: refusal expected, got {got:?}");
    }
    let ok = format!("{head}pub fn k(x: Int) -> Int !noalloc !nopanic {{\n    let (a, b): (|Int| -> Int !noalloc !nopanic, Int) = (good, 0)\n    a(x).wrap_add(b)\n}}\nfn main() {{}}\n");
    assert_eq!(codes(&ok), Vec::<String>::new(), "bounded tuple let must pass");
}

/// Functions that reach a bounded place through a `return` of a closure, a `break`, an arm of an `if` or a `match`, or inside a
/// value given where the type lists an effect parameter (7.9d).
#[test]
fn functions_inside_values_and_exits_are_held_to_the_bound() {
    let dir = common::root().join("compiler/tests/bounds");
    let src = std::fs::read_to_string(dir.join("ok_nested.sq")).unwrap().replace("\r\n", "\n");
    let want = std::fs::read_to_string(dir.join("ok_nested.expected")).unwrap().replace("\r\n", "\n");
    // (W0006: a function that only hands its values on does not perform `!e` itself)
    let got: Vec<String> = codes(&src).into_iter().filter(|c| c != "W0006").collect();
    assert_eq!(got, Vec::<String>::new(), "the program must check clean");
    assert_eq!(common::interp(&src).unwrap(), want, "interpreter");

    let head = "fn bad(x: Int) -> Int { x / (x - x) }\nfn fine(x: Int) -> Int !nopanic { 0 }\n\
                enum One[F] { Held(F), Empty }\nstruct Pair[F] { f: F, n: Int }\n\
                fn in_tuple[e](p: (|Int| -> Int !e, Int)) -> Int !e {\n    let (f, x) = p\n    f(x)\n}\n\
                fn in_opt[e](o: Opt[|Int| -> Int !e]) -> Int !e {\n    match o {\n        some(f) => f(1)\n        none => 0\n    }\n}\n\
                fn in_list[e](fs: List[|Int| -> Int !e]) -> Int !e {\n    var t = 0\n    for f in fs { t = t.wrap_add(f(1)) }\n    t\n}\n\
                fn in_variant[e](v: One[|Int| -> Int !e]) -> Int !e {\n    match v {\n        Held(f) => f(1)\n        Empty => 0\n    }\n}\n\
                fn in_struct[e](p: Pair[|Int| -> Int !e]) -> Int !e {\n    let f = p.f\n    f(p.n)\n}\n\
                fn in_result[e](make: || -> (|Int| -> Int !e) !nopanic) -> Int !e !nopanic {\n    let f = make()\n    f(1)\n}\n";
    let refused = [
        ("return of a closure", "pub fn h() -> Int !nopanic {\n    let make: || -> (|Int| -> Int !nopanic) !nopanic = || {\n        return |x| bad(x)\n    }\n    make()(1)\n}"),
        ("early return of a closure", "pub fn h(c: Bool) -> Int !nopanic {\n    let make: || -> (|Int| -> Int !nopanic) !nopanic = || {\n        if c { return bad }\n        fine\n    }\n    make()(1)\n}"),
        ("tail of a closure called where it is written", "pub fn h() -> Int !nopanic {\n    (|| -> (|Int| -> Int !nopanic) { |x| bad(x) })()(1)\n}"),
        ("break", "pub fn h(c: Bool) -> Int !nopanic {\n    let g = loop {\n        if c { break fine }\n        break bad\n    }\n    g(1)\n}"),
        ("if arm", "pub fn h(c: Bool) -> Int !nopanic {\n    (if c { fine } else { bad })(1)\n}"),
        ("match arm", "pub fn h(c: Bool) -> Int !nopanic {\n    (match c {\n        true => fine\n        false => bad\n    })(1)\n}"),
        ("field of a struct chosen by if", "pub fn h(c: Bool) -> Int !nopanic { (if c { Pair { f: fine, n: 1 } } else { Pair { f: bad, n: 1 } }).f(1) }"),
        ("match on a value chosen by if", "pub fn h(c: Bool) -> Int !nopanic {\n    match (if c { fine } else { bad }) {\n        f => f(1)\n    }\n}"),
        ("tuple taken apart where it is built", "pub fn h() -> Int !nopanic { (if true { fine } else { bad }, 1).0(1) }"),
        ("tuple", "pub fn h() -> Int !nopanic { in_tuple((|x| bad(x), 1)) }"),
        ("tuple in a variable", "pub fn h() -> Int !nopanic {\n    let held = (bad, 1)\n    in_tuple(held)\n}"),
        ("tuple chosen by if", "pub fn h(c: Bool) -> Int !nopanic { in_tuple(if c { (fine, 1) } else { (bad, 1) }) }"),
        ("Opt", "pub fn h() -> Int !nopanic { in_opt(some(bad)) }"),
        ("list", "pub fn h() -> Int !nopanic { in_list([fine, |x| bad(x)]) }"),
        ("variant", "pub fn h() -> Int !nopanic { in_variant(Held(bad)) }"),
        ("struct", "pub fn h() -> Int !nopanic { in_struct(Pair { f: bad, n: 1 }) }"),
        ("struct field by name", "pub fn h() -> Int !nopanic {\n    let f = bad\n    in_struct(Pair { f, n: 1 })\n}"),
        ("result of a function", "pub fn h() -> Int !nopanic {\n    in_result(|| {\n        return |x| bad(x)\n    })\n}"),
        ("a value of the callee's own effect parameter", "fn held[e](f: |Int| -> Int !e) -> Int !e {\n    var g = f\n    g = bad\n    g(1)\n}\npub fn h() -> Int !nopanic { held(fine) }"),
        ("a closure of the callee's own effect parameter", "fn held[e](f: |Int| -> Int !e) -> Int !e {\n    let p: (|Int| -> Int !e, Int) = (|x| x / (x - x), 1)\n    let (g, n) = p\n    f(g(n))\n}\npub fn h() -> Int !nopanic { held(fine) }"),
    ];
    // Where nothing asks for a bound, a value chosen between functions with and without one goes anywhere.
    let free = "fn call(f: |Int| -> Int) -> Int { f(1) }\nfn main() {\n    let c = true\n    print(call(if c { fine } else { bad }))\n    print((if c { fine } else { bad })(1))\n    print(call(match c {\n        true => fine\n        false => bad\n    }))\n}\n";
    assert_eq!(codes(&format!("{head}{free}")).into_iter().filter(|c| c != "W0006").collect::<Vec<_>>(), Vec::<String>::new(), "unbounded uses must check clean");
    let noalloc = "fn grow(x: Int) -> Str { \"{x}\" }\nfn apply[e](p: (|Int| -> Str !e, Int)) -> Str !e {\n    let (f, x) = p\n    f(x)\n}\n";
    let allocating = [
        ("return of a closure", "pub fn h() -> Str !noalloc {\n    let make: || -> (|Int| -> Str !noalloc) !noalloc = || {\n        return |x| grow(x)\n    }\n    make()(1)\n}"),
        ("tuple", "pub fn h() -> Str !noalloc { apply((|x| grow(x), 1)) }"),
    ];
    for (what, body) in allocating {
        let got = codes(&format!("{noalloc}{body}\nfn main() {{}}\n"));
        assert!(got.iter().any(|c| ["E0511", "E0513", "E0514"].contains(&c.as_str())), "{what}: refusal expected, got {got:?}");
    }
    for (what, body) in refused {
        let got = codes(&format!("{head}{body}\nfn main() {{}}\n"));
        assert!(got.iter().any(|c| ["E0512", "E0513", "E0514"].contains(&c.as_str())), "{what}: refusal expected, got {got:?}");
    }
}

/// Two paths of fields are two places: an index proved below the length of one is not proved for the other. (`an` and `c0` had
/// the same number when a path was known by a hash of its text.)
#[test]
fn a_field_of_one_name_proves_nothing_of_another() {
    for (a, b) in [("an", "c0"), ("an", "zz")] {
        let read = format!("struct S {{ {a}: Buf[Int], {b}: Buf[Int] }}\nfn h(s: S) -> Int !nopanic {{\n    var t = 0\n    for i in 0..s.{a}.len() {{ t = t.wrap_add(s.{b}[i]) }}\n    t\n}}\nfn main() {{}}\n");
        assert!(codes(&read).iter().any(|c| c == "E0512"), "read of `{b}` under the length of `{a}`: {:?}", codes(&read));
        let write = format!("struct S {{ {a}: Buf[Int], {b}: Buf[Int] }}\nfn h(s: mut S, v: Int) !nopanic {{\n    for i in 0..s.{a}.len() {{ s.{b}[i] = v }}\n}}\nfn main() {{}}\n");
        assert!(codes(&write).iter().any(|c| c == "E0512"), "write of `{b}` under the length of `{a}`: {:?}", codes(&write));
    }
}

/// A function written into a `let` is charged, where the variable is passed on, with what was proved where it was written.
#[test]
fn a_proved_closure_kept_in_a_variable_is_accepted() {
    let head = "fn tup[e](p: (|Int| -> Int !e, Int)) -> Int !e {\n    let (f, x) = p\n    f(x)\n}\n";
    let index = "fn h(b: Buf[Int], i: Int) -> Int !nopanic {\n    if i >= 0 and i < b.len() {\n        let p = (|_x: Int| b[i], 1)\n        return tup(p)\n    }\n    0\n}\nfn main() {}\n";
    let divide = "fn h(d: Int) -> Int !nopanic {\n    if d != 0 and d != -1 {\n        let p = (|x: Int| x / d, 1)\n        return tup(p)\n    }\n    0\n}\nfn main() {}\n";
    let unproved = "fn h(d: Int) -> Int !nopanic {\n    let p = (|x: Int| x / d, 1)\n    tup(p)\n}\nfn main() {}\n";
    assert_eq!(codes(&format!("{head}{index}")), Vec::<String>::new(), "index proved where the closure is written");
    assert_eq!(codes(&format!("{head}{divide}")), Vec::<String>::new(), "divisor proved where the closure is written");
    assert!(codes(&format!("{head}{unproved}")).iter().any(|c| c == "E0512"), "nothing proves the divisor");
    // The divisor changes before or after the closure is written, or the test comes after it: nothing is proved.
    for body in [
        "var d = z\n    if d != 0 and d != -1 {\n        d = 0\n        let p = (|x: Int| x / d, 1)\n        return tup(p)\n    }",
        "var d = z\n    if d != 0 and d != -1 {\n        let p = (|x: Int| x / d, 1)\n        d = 0\n        return tup(p)\n    }",
        "let d = z\n    let p = (|x: Int| x / d, 1)\n    if d != 0 and d != -1 {\n        return tup(p)\n    }",
    ] {
        let src = format!("{head}fn h(z: Int) -> Int !nopanic {{\n    {body}\n    0\n}}\nfn main() {{}}\n");
        assert!(codes(&src).iter().any(|c| c == "E0512"), "{body}: {:?}", codes(&src));
    }
}

/// A function type takes the words after its result, so `-> |Int| -> Int !noalloc` bounds the closure that is given back and not the
/// function. The function is bounded by `-> (|Int| -> Int) !noalloc`, and then the closure it builds is counted wherever it goes.
#[test]
fn the_closure_a_bounded_function_gives_back_is_counted() {
    let refused = [
        ("the body's value", "pub fn f(x: Int, y: Int) -> (|Int| -> Int) !noalloc { |z| z + x + y }"),
        ("`return` in an `if`", "pub fn f(x: Int, c: Bool) -> (|Int| -> Int) !noalloc {\n    if c {\n        return |z| z + x\n    }\n    |z| z\n}"),
        ("a `match` arm", "pub fn f(o: Opt[Int]) -> (|Int| -> Int) !noalloc {\n    match o {\n        some(y) => |z| z + y\n        none => |z| z\n    }\n}"),
        ("a block", "pub fn f(x: Int) -> (|Int| -> Int) !noalloc {\n    let g = {\n        let k = x\n        |z| z + k\n    }\n    g\n}"),
        ("`some(..)`", "pub fn f(x: Int) -> Opt[|Int| -> Int] !noalloc { some(|z| z + x) }"),
        ("`ok(..)`", "pub fn f(x: Int) -> Res[|Int| -> Int, Str] !noalloc { ok(|z| z + x) }"),
        ("a variant", "enum K {\n    A(|Int| -> Int)\n    B\n}\npub fn f(x: Int) -> K !noalloc { K.A(|z| z + x) }"),
        ("a tuple", "pub fn f(x: Int) -> (|Int| -> Int, Int) !noalloc { (|z| z + x, 1) }"),
        ("a field assigned through a `mut` parameter", "struct H {\n    cb: |Int| -> Int\n}\npub fn f(mut h: H, x: Int) !noalloc {\n    h.cb = |z| z + x\n}"),
        ("a `mut` parameter of a function type", "pub fn f(mut g: |Int| -> Int, x: Int) !noalloc {\n    g = |z| z + x\n}"),
        ("a list push", "pub fn f(mut xs: List[|Int| -> Int], x: Int) !noalloc {\n    xs.push(|z| z + x)\n}"),
        ("a method of a trait", "trait T {\n    fn mk(self) -> (|Int| -> Int) !noalloc\n}\nstruct S {\n    x: Int\n}\nimpl T for S {\n    fn mk(self) -> (|Int| -> Int) !noalloc {\n        let k = self.x\n        |z| z + k\n    }\n}"),
        ("`self`", "struct S {\n    x: Int\n}\nimpl S {\n    pub fn mk(self) -> (|Int| -> Int) !noalloc { |z| z + self.x }\n}"),
        ("a `noalloc` block", "pub fn f(x: Int) -> (|Int| -> Int) {\n    noalloc { |z| z + x }\n}"),
        ("a text", "pub fn f(x: Str) -> (|| -> Str) !noalloc !nopanic { || x }"),
        ("`_` in a call", "fn add(a: Int, b: Int) -> Int { a + b }\npub fn f(x: Int) -> (|Int| -> Int) !noalloc { add(x, _) }"),
        // No capture: the optimizer leaves `closure f.closure1()`, which is an object of its own.
        ("no capture", "pub fn f() -> (|Int| -> Int) !noalloc { |z| z + 1 }"),
        ("a function by name", "fn inc(z: Int) -> Int { z + 1 }\npub fn f() -> (|Int| -> Int) !noalloc { inc }"),
        ("no capture, given to a function that is not inlined", "pub fn ap(g: |Int| -> Int !noalloc, x: Int) -> Int !noalloc {\n    if x <= 0 { g(x) } else { ap(g, x.wrap_sub(1)) }\n}\npub fn f(x: Int) -> Int !noalloc { ap(|z| z.wrap_add(1), x) }"),
    ];
    for (what, src) in refused {
        let got = codes(&format!("{src}\nfn main() {{}}\n"));
        assert!(got.iter().any(|c| c == "E0511"), "{what}: E0511 expected, got {got:?}");
    }
    let accepted = [
        ("the bound of the returned type says nothing of the function", "pub fn f(x: Int, y: Int) -> |Int| -> Int !noalloc { |z| z + x + y }"),
        ("no capture, removed by the optimizer", "pub fn f(x: Int) -> Int !noalloc {\n    let g: |Int| -> Int !noalloc = |z| z.wrap_add(1)\n    g(x)\n}"),
        ("no capture, given to a function that is inlined", "pub fn ap(g: |Int| -> Int !noalloc, x: Int) -> Int !noalloc { g(x) }\npub fn f(x: Int) -> Int !noalloc { ap(|z| z.wrap_add(1), x) }"),
    ];
    for (what, src) in accepted {
        assert_eq!(codes(&format!("{src}\nfn main() {{}}\n")), Vec::<String>::new(), "{what}");
    }
    let caller = "pub fn f(x: Int) -> |Int| -> Int !noalloc { |z| z + x }\npub fn g() -> Int !noalloc { f(1)(3) }\nfn main() {}\n";
    assert!(has(caller, "E0513"), "a bounded function cannot call one that only bounds what it gives back: {:?}", codes(caller));
}

/// `P{x}` in a closure captures `x`. A generic nobody instantiates has no code for the second check, so the first one must see it.
#[test]
fn a_field_written_as_a_variable_is_a_capture() {
    let src = "struct P {\n    x: Int\n}\npub fn f[T](t: T, x: Int) -> (|| -> P) !noalloc { || P { x } }\nfn main() {}\n";
    assert!(has(src, "E0511"), "{:?}", codes(src));
}

/// The fix of `E0513` for a function whose result is a function type puts the result in parentheses: a bound written after it would be the type's.
#[test]
fn the_fix_bounds_the_function_and_not_the_type_it_gives_back() {
    let src = "pub fn mk() -> |Int| -> Int { |z| z }\npub fn f() -> Int !noalloc {\n    let g = mk()\n    0\n}\nfn main() {}\n";
    let (ok, out) = common::check(src);
    assert!(!ok && out.contains("insert `(` at 1:16") && out.contains("insert `) !noalloc` at 1:28"), "{out}");
}
