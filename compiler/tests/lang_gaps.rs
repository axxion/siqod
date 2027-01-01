//! Language gaps found by the UI spike (5.6b3): each program runs in the interpreter and natively with the same output.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

/// The program under the interpreter and as a native executable: the same output, no leaks; the output.
fn same(name: &str, src: &'static str) -> String {
    let interp = common::interp(src).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
    let path = common::build_exe(name, src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{name}: {e}"));
    let out = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    let (code, stdout, stderr) = (out.status.code().unwrap_or(-1), String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), String::from_utf8_lossy(&out.stderr).into_owned());
    assert_eq!((code, stderr.as_str()), (0, ""), "{name}: native run failed");
    assert_eq!(stdout, interp, "{name}: native differs from the interpreter");
    interp
}

/// 5.6b3d: an enum variant with a payload, `some`, `ok` and `err` are functions wherever a function value may stand.
#[test]
fn variant_constructors_are_function_values() {
    let out = same("variant-values", include_str!("standalone/variant_values.sq"));
    assert_eq!(out, include_str!("standalone/variant_values.out").replace("\r\n", "\n"));
}

#[test]
fn variant_with_named_fields_is_not_a_value() {
    let src = "enum Shape { Circle(Float), Rect { w: Float, h: Float } }\nfn main() {\n    let f = Shape.Rect\n    print(\"{f}\")\n}\n";
    assert!(common::codes(src).contains(&"E0418".to_string()));
}

/// A field of a nested tuple is written `t.0.0` (read and store); a float stays a float, and `siq fmt` keeps the text.
#[test]
fn a_nested_tuple_field_needs_no_parentheses() {
    let src = "struct P { t: (Int, (Int, Int)) }\n\npub fn main() !stdio {\n    var t = ((1, 2), 3)\n    print(t.0.0)\n    t.0.1 = 9\n    t.0.0 += 4\n    print(\"{t.0.0} {t.0.1} {t.1}\")\n    let deep = (((5, 6), 7), 8)\n    print(deep.0.0.1)\n    let xs = [((1.5, 2), 3)]\n    print(xs[0].0.0)\n    let p = P { t: (1, (2, 3)) }\n    print(p.t.1.0)\n    for i in 0..2 {\n        print(i.to[Float]() + 0.25)\n    }\n}\n";
    let out = same("nested-tuple-field", src);
    assert_eq!(out, "1\n5 9 3\n6\n1.5\n2\n0.25\n1.25\n");
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["fmt", "t.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let formatted = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(formatted.contains("deep.0.0.1") && formatted.contains("t.0.1=9"), "{formatted}");
}

/// 5.6b3e: a closure held in a field is called as `(a.view)(m)` and as `a.view(m)`, in generic structs and nested fields too.
#[test]
fn a_function_field_can_be_called_in_place() {
    let out = same("field-calls", include_str!("standalone/field_calls.sq"));
    assert_eq!(out, include_str!("standalone/field_calls.out").replace("\r\n", "\n"));
}

/// 5.6b3f: `print` performs the whole `!io` group, so a public function that declares only part of it (`!fs !env`) is
/// told to declare `!io`, once, and not each missing member (`!net !proc !rand !time`).
#[test]
fn print_needs_io_once() {
    let src = "use std.fs
use std.env
pub fn start() !fs !env {
    print(\"x\")
}
pub fn ok_one() !io {
    print(\"x\")
}
";
    let found: Vec<_> = common::findings(src).into_iter().filter(|f| f.0 == "E0440").collect();
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].1.contains("`!stdio`"), "{found:?}");
}

/// 5.6b3b: `@performs(ui)` on a library function that stands for an effect: declaring `!ui` on it is not `W0006`, a
/// caller without `!ui` gets `E0440`, a function that is marked but does not declare the effect gets it too, and a name
/// that is not an effect is `E0478`.
#[test]
fn performs_marks_a_function_that_stands_for_an_effect() {
    let src = "@performs(ui)\npub fn button(label: Str) -> Bool !ui {\n    label != \"\"\n}\npub fn caller(label: Str) -> Bool !ui {\n    button(label)\n}\npub fn forgetful(label: Str) -> Bool {\n    button(label)\n}\n@performs(ui)\npub fn undeclared() {\n}\n@performs(bogus)\npub fn bad() {\n}\npub fn declared_only() !ui {\n}\n";
    let mut found = common::findings(src);
    found.sort();
    let msgs: Vec<String> = found.iter().map(|f| format!("{} {}", f.0, f.1)).collect();
    let count = |code: &str| found.iter().filter(|f| f.0 == code).count();
    assert_eq!((count("E0440"), count("E0478"), count("W0006")), (2, 1, 1), "{msgs:#?}");
    assert!(msgs.iter().any(|m| m.contains("`forgetful` performs `!ui`")), "{msgs:#?}");
    assert!(msgs.iter().any(|m| m.contains("`undeclared` performs `!ui`")), "{msgs:#?}");
    assert!(msgs.iter().any(|m| m.contains("`declared_only` declares `!ui`")), "{msgs:#?}");
}

/// 5.6b3a: a constant is evaluated at each use, so one that holds a `Shared` (or `Atomic`, `Ref`, ..., also inside a
/// struct, tuple or list) is refused: it used to check and then be a new cell at every use.
#[test]
fn a_constant_cannot_hold_a_shared_cell() {
    let src = "struct Holder {\n    c: Shared[Int]\n    n: Int\n}\nconst COUNTER = Shared.new(0)\nconst HOLD = Holder { c: Shared.new(1), n: 2 }\nconst PAIR = (1, Atomic.new(2))\nconst PLAIN = 5\nconst NAMES = [\"a\", \"b\"]\npub fn get() -> Int {\n    PLAIN + HOLD.n + COUNTER.read(|n| n)\n}\n";
    let found = common::findings(src);
    let e = found.iter().filter(|f| f.0 == "E0479").count();
    assert_eq!(e, 3, "{found:?}");
    assert!(found.iter().all(|f| !f.1.contains("PLAIN") && !f.1.contains("NAMES")), "{found:?}");
}

/// 5.6b3c: `mut xs[i].f`, `mut xs[i]` and `mut t.items[i - 1]` are `mut` arguments: the same output in the interpreter
/// and natively.
#[test]
fn mut_arguments_go_through_indexes() {
    let out = same("index-mut", include_str!("standalone/index_mut.sq"));
    assert_eq!(out, include_str!("standalone/index_mut.out").replace("\r\n", "\n"));
}

/// The exclusivity of those places (design 4.5): two elements may be the same one, a computed index may not be
/// read twice, an element of a binding that is not `var` is not mutable.
#[test]
fn indexed_mut_places_keep_exclusivity() {
    let head = "struct Item { n: Int }\nfn bump(mut it: Item) {\n    it.n += 1\n}\nfn pair(mut a: Item, b: Item) {\n    a.n += b.n\n}\nfn two(mut a: Item, mut b: Item) {\n    a.n += b.n\n}\nfn setk(mut a: Int, mut b: Int) {\n    a = b\n}\nfn pick() -> Int {\n    0\n}\nfn main() {\n    var xs = [Item { n: 1 }, Item { n: 2 }]\n    var i = 0\n    var j = 1\n";
    let code = |body: &str| common::codes(&format!("{head}    {body}\n    print(\"{{i}}{{j}}{{xs.len()}}\")\n}}\n"));
    for (body, want) in [
        ("pair(mut xs[i], xs[j])", "E0452"),
        ("two(mut xs[i], mut xs[j])", "E0452"),
        ("two(mut xs[0], mut xs[0])", "E0452"),
        ("setk(mut i, mut xs[i].n)", "E0452"),
        ("bump(mut xs[pick()])", "E0451"),
    ] {
        assert!(code(body).contains(&want.to_string()), "{body}: {:?}", code(body));
    }
    for body in ["two(mut xs[0], mut xs[1])", "bump(mut xs[i])", "xs.set(i, xs[j])"] {
        let got = code(body);
        assert!(!got.iter().any(|c| c.starts_with("E04")), "{body}: {got:?}");
    }
    let src = "struct Item { n: Int }\nfn bump(mut it: Item) {\n    it.n += 1\n}\nfn main() {\n    let ro = [Item { n: 1 }]\n    print(ro.len())\n}\n\nfn run(ro: List[Item]) {\n    bump(mut ro[0])\n}\n";
    assert!(common::codes(src).contains(&"E0451".to_string()));
}

/// External evaluation run 1: a capital name in `let`, `for` and a destructuring closure parameter is a variable (W0009, the
/// lower case name as the guess), unless the file declares it (a variant, a constant, a type); a `match` arm keeps the old rule. The
/// meaning of a program that compiled before is the same.
#[test]
fn a_capital_name_binds_in_let_and_for_not_in_an_arm() {
    let src = "fn main() {
    let W = 5
    var L = 3
    for N in 0..2 {
        L += N * W
    }
    let (A, b) = (L, W)
    let f = |(P, q)| P + q
    print(\"{L} {A} {b} {f((1, 2))}\")
}
";
    let c = common::codes(src);
    assert_eq!(c, vec!["W0009"; 5].iter().map(|s| s.to_string()).collect::<Vec<_>>(), "{c:?}");
    assert_eq!(common::interp(src).unwrap().trim(), "8 8 5 3");
    // A variant, a constant and a type the file declares keep their meaning.
    let kept = "enum Phase {
    Done
}
const LIMIT = 3
struct Point {
    x: Int
}
fn main() {
    let Done = Phase.Done
    print(LIMIT)
}
";
    assert!(common::codes(kept).is_empty(), "{:?}", common::codes(kept));
    assert_eq!(common::interp(kept).unwrap().trim(), "3");
    // The names of the language are not variables: `let None = x` and `let Int = 1` stay errors.
    for bad in ["fn main() {
    let None = 1
    print(1)
}
", "fn main() {
    let Int = 1
    print(1)
}
"] {
        assert!(!common::check(bad).0, "{bad}");
    }
    // A typo of a variant in an arm is E0409, never a catch-all.
    let typo = "enum Shape {
    Circle
    Square
}
fn main() {
    let s = Shape.Circle
    match s {
        Cirle => print(1)
        Square => print(2)
    }
}
";
    let (ok, msg) = common::check(typo);
    assert!(!ok && msg.contains("E0409"), "{msg}");
}

/// A reserved word where a name is wanted is said so (no patch: which later words mean the variable is a guess).
#[test]
fn a_reserved_word_as_a_name_is_explained() {
    for w in ["loop", "and", "type", "const"] {
        let (ok, msg) = common::check(&format!("fn main() {{
    let {w} = 3
    print(1)
}}
"));
        assert!(!ok && msg.contains("is a reserved word"), "{w}: {msg}");
    }
    // The words that are only keywords at the start of an item stay usable as names.
    for w in ["test", "prop", "bench", "fuzz", "where", "move", "ref", "mod", "static", "super", "asm", "await", "yield", "async"] {
        let src = format!("fn main() {{
    let {w} = 3
    print({w})
}}
");
        assert!(common::codes(&src).is_empty(), "{w}: {:?}", common::codes(&src));
    }
}

/// `load`, `store` and `add` of an `Atomic` neither trap nor allocate (`add` wraps), so a function that promises both
/// may use them.
#[test]
fn atomic_load_store_and_add_are_nopanic_and_noalloc() {
    let src = "fn bump(a: Atomic[Int], done: Atomic[Bool]) -> Int !noalloc !nopanic {\n    done.store(false)\n    let before = a.add(1)\n    if done.load() {\n        a.store(before)\n    }\n    a.load()\n}\n\npub fn main() !io {\n    let a = Atomic.new(9223372036854775807)\n    print(\"{bump(a, Atomic.new(true))}\")\n}\n";
    assert_eq!(same("atomic_bounds.sq", src), "-9223372036854775808\n");
}

/// 9.1049: the methods of the operator traits and of `Eq`, `Ord`, `Hash` and `Default` on what the language provides, called through a bound and
/// directly: what `check` accepts runs and builds, with the same values. (`a.mul(b)` on an `Int` passed `check`, then failed in both.)
#[test]
fn the_methods_of_built_in_trait_impls_run_and_build() {
    let src = r#"struct V {
    x: Int,
}

impl Mul for V {
    fn mul(self, other: V) -> V {
        V { x: self.x * other.x }
    }
}

impl Mul[Int, Str] for V {
    fn mul(self, other: Int) -> Str {
        "{self.x}*{other}"
    }
}

impl Mul[V, Str] for Int {
    fn mul(self, other: V) -> Str {
        "{self} times {other.x}"
    }
}

trait Num: Add {
    fn twice(self) -> Self {
        self.add(self)
    }
}

impl Num for Int {}

fn four[T: Add + Sub + Mul + Div + Show](a: T, b: T) -> Str {
    let sum = a.add(b)
    "{sum.show()} {a.sub(b).show()} {a.mul(b).show()} {a.div(b).show()}"
}

fn rest[T: Rem + Neg + Show](a: T, b: T) -> Str {
    "{a.rem(b).show()} {a.neg().show()}"
}

fn values[T: Eq + Ord + Hash](a: T, b: T) -> Str {
    "{a.eq(b)} {a.eq(a)} {a.cmp(b).show()} {a.hash() == a.hash()}"
}

fn text[T: Mul[Int, Str]](a: T) -> Str {
    a.mul(2)
}

fn same[T: Mul](a: T, b: T) -> T {
    a.mul(b)
}

fn main() {
    print(four(7, 2))
    let b: U8 = 9
    print(four(b, 3))
    print(four(7.5, 2.0))
    let f: F32 = 0.1
    print(four(f, 0.2))
    print(four(F64x2.splat(3.0), F64x2.splat(2.0)))
    print(rest(-7, 2))
    print(rest(7.5, 2.0))
    print(values(1, 2))
    print(values("b", "a"))
    print(values((), ()))
    print(values((1, "a"), (1, "b")))
    print(values([1, 2], [1]))
    print(3.add(4))
    print(5.twice())
    print(text(V { x: 2 }))
    print(same(V { x: 2 }, V { x: 3 }).x)
    print(same(5, 6))
}
"#;
    let out = same("operator-methods", src);
    let lines: Vec<&str> = out.lines().collect();
    assert_eq!(lines[0], "9 5 14 3");
    assert_eq!(lines[1], "12 6 27 3");
    assert_eq!(lines[2], "9.5 5.5 15.0 3.75");
    assert_eq!(&lines[5..], ["-1 7", "1.5 -7.5", "false true Less true", "false true Greater true", "true true Equal true", "false true Less true", "false true Greater true", "7", "10", "2*2", "6", "30"]);
    // The bound says the types (it used to leave them open), an overflow traps as the operator does, and two bounds of one operator need the operator.
    assert!(common::codes("fn f[T: Add](a: T) -> Str {\n    a.add(\"x\")\n}\nfn main() {\n    print(f(1))\n}\n").contains(&"E0400".to_string()));
    let e = common::interp("fn f[T: Add](a: T, b: T) -> T {\n    a.add(b)\n}\nfn main() {\n    let x: U8 = 200\n    print(f(x, 100))\n}\n").unwrap_err();
    assert!(e.contains("integer overflow"), "{e}");
    let two = "fn f[T: Mul + Mul[Int, Str]](a: T) -> Str {\n    a.mul(2)\n}\nfn main() {\n    print(1)\n}\n";
    assert!(common::codes(two).contains(&"E0429".to_string()), "{:?}", common::codes(two));
}

/// 9.1085: `check` looks at the instances of functions that go over the fields of a type (`comptime for`) without a limit on the work that it kept to itself:
/// 150 types through 150 functions stopped the walk before the one field that has no `impl`, and only `build` saw it. The limits left are those of the build, said
/// as E0114.
#[test]
fn reflection_over_many_instances_is_checked_to_the_end() {
    fn program(types: usize, steps: usize, bad: bool) -> String {
        let mut s = "trait Field {\n    fn put(self) -> Int\n}\nimpl Field for Int {\n    fn put(self) -> Int {\n        self\n    }\n}\n".to_string();
        let odd = |i: usize| bad && i + 1 == types;
        for i in 0..types {
            let y = if odd(i) { "Str" } else { "Int" };
            s += &format!("struct S{i} {{\n    x: Int\n    y: {y}\n}}\nimpl Field for S{i} {{\n    fn put(self) -> Int {{\n        1\n    }}\n}}\n");
        }
        s += "fn total[T: Field](v: T) -> Int {\n    var n = 0\n    comptime for f in type_info[T].fields {\n        n += f.get(v).put()\n    }\n    n\n}\n";
        let mut last = "total".to_string();
        for k in 0..steps {
            s += &format!("fn g{k}[T: Field](v: T) -> Int {{\n    {last}(v)\n}}\n");
            last = format!("g{k}");
        }
        s += "fn main() {\n    var n = 0\n";
        for i in 0..types {
            let y = if odd(i) { "\"a\"" } else { "1" };
            s += &format!("    n += {last}(S{i} {{ x: {i}, y: {y} }})\n");
        }
        s + "    print(n)\n}\n"
    }
    assert_eq!(common::codes(&program(150, 150, true)), ["E0428"]);
    assert_eq!(common::codes(&program(150, 150, false)), [] as [&str; 0]);
    assert_eq!(common::codes(&program(2100, 1, false)), ["E0114"]);
}

/// The most parts a type may have (`types.MAX_TYPE_PARTS`) are allowed, and one more is not: aliases that double make each size in a few lines.
#[test]
fn a_type_of_the_largest_size_is_allowed() {
    // A tuple of two is one part and those of its members: `t(n)` has 2^(n+1)-1, so a list of `t(13)` has 2^14 and a list of that one more. (The function type that names it has one more too.)
    let program = |lists: usize| {
        let mut s = "type T0 = Int\n".to_string();
        for i in 1..=13 {
            s += &format!("type T{i} = (T{0}, T{0})\n", i - 1);
        }
        s + &format!("type Whole = {}T13{}\nfn main() {{\n    print(1)\n}}\n", "List[".repeat(lists), "]".repeat(lists))
    };
    assert_eq!(common::codes(&program(1)), [] as [&str; 0]);
    assert!(common::codes(&program(2)).contains(&"E0114".to_string()));
}

/// A statement at the top of a file is part of `main` whatever expression it starts with; a stray token is still refused.
#[test]
fn a_top_level_statement_may_start_with_a_literal() {
    let src = "[1, 2].for_each(|x| print(x))\n1 + 2\nprint(\"a\")\n\"abc\".len()\n'a'.to[Int]()\n1.5\ntrue\nlet x = 1\n-x\nnot false\n-x.to[Float]()\n\"{x}\".len()\nprint(x)\n";
    let out = same("top-level-literals", src);
    assert_eq!(out, "1\n2\na\n1\n");
    assert_eq!(common::codes("]\n"), ["E0005"]);
    assert_eq!(common::codes("=\n"), ["E0101"]);
    assert!(common::codes("[1]\nfn main() {\n}\n").contains(&"E0102".to_string()));
}

/// An `@arena` size that no target would take is refused; it was dropped without a word.
#[test]
fn an_arena_size_that_would_be_ignored_is_refused() {
    let main = |attr: &str| format!("const N=100000\n{attr}\nfn main() {{\n    print(N)\n}}\n");
    for bad in ["@arena(-1)", "@arena(8192)", "@arena(65535)", "@arena(N)", "@arena(65536, 1)", "@arena", "@arena(9223372036854775808)", "@arena(18446744073709551615)"] {
        assert_eq!(common::codes(&main(bad)), ["E0207"], "{bad}");
    }
    for good in ["@arena(0)", "@arena(65536)", "@arena(1048576)"] {
        assert_eq!(common::codes(&main(good)), [] as [&str; 0], "{good}");
    }
}

/// `s[i]` and slices of a text with characters of one to four bytes: the same in the interpreter, which finds the byte of a character by itself, as
/// natively; past the end both trap.
#[test]
fn indexing_a_text_by_characters() {
    let src = "fn main() {\n    let s = \"a\u{e9}\u{20ac}\u{1f600}\".repeat(9)\n    var t = 0\n    for i in 0..s.len() {\n        t = t * 31 % 1000003 + s[i].to[Int]()\n    }\n    print(\"{s.len()} {t} {s[35]}\")\n    for (a, b) in [(0, 0), (1, 4), (17, 36), (36, 36)] {\n        print(s[a..b])\n    }\n    print(s[33..])\n    print(s[36..].len())\n}\n";
    let out = same("text-by-characters", src);
    assert!(out.starts_with("36 "), "{out}");
    for bad in ["s[3]", "s[-1]", "s[0..4]", "s[2..1]", "s[4..]"] {
        let src = format!("fn main() {{\n    let s = \"a\u{e9}\u{20ac}\"\n    let k = arg(0).len()\n    print(k)\n    print({bad})\n}}\n");
        assert!(common::interp(&src).is_err(), "{bad}");
    }
}
