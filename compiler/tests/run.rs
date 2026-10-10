//! End-to-end semantics: Siqod programs run on the SIR interpreter.

use siqod::driver;
use siqod::interp::{self, Interp};
use siqod::lower::Options;
use siqod::source::SourceFile;

/// Run `main` and return what it printed, or the trap message.
fn run(src: &'static str) -> Result<String, String> {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            panic!("{}", siqod::diag::render_human(&diags, &file));
        };
        assert!(prog.verify().is_empty(), "{:?}", prog.verify());
        let mut it = Interp::new(&prog, &cx);
        let r = it.call(prog.main.expect("main"), vec![]);
        let out = it.out.borrow().clone();
        r.map(|_| out).map_err(|t| t.msg)
    })
}

fn out(src: &'static str) -> String {
    run(src).unwrap_or_else(|e| panic!("trapped: {e}"))
}

#[test]
fn hello() {
    assert_eq!(out("use std.io\npub fn main() !io {\n    io.print(\"Hello, world!\")\n}\n"), "Hello, world!\n");
}

#[test]
fn recursion_and_loops() {
    let src = "use std.io\nfn fib(n: Int) -> Int {\n    if n < 2 { n } else { fib(n - 1) + fib(n - 2) }\n}\npub fn main() !io {\n    var s = 0\n    for i in 0..=10 {\n        s += i\n    }\n    var k = 0\n    while k < 3 {\n        k += 1\n    }\n    io.print(\"{fib(20)} {s} {k}\")\n}\n";
    assert_eq!(out(src), "6765 55 3\n");
}

#[test]
fn structs_enums_match() {
    let src = "use std.io\nenum Shape {\n    Circle(Float)\n    Rect { w: Float, h: Float }\n}\nfn area(s: Shape) -> Float {\n    match s {\n        Circle(r) => 3.0 * r * r\n        Rect { w, h } => w * h\n    }\n}\nstruct P { x: Int, y: Int }\npub fn main() !io {\n    var p = P { x: 1, y: 2 }\n    p.x = 10\n    io.print(\"{area(Shape.Circle(2.0))} {area(Shape.Rect { w: 2.0, h: 3.5 })} {p.x + p.y}\")\n}\n";
    assert_eq!(out(src), "12.0 7.0 12\n");
}

#[test]
fn value_semantics() {
    // Copies are independent; `mut` parameters write back.
    let src = "use std.io\nstruct B { v: Int }\nfn bump(mut b: B) {\n    b.v += 1\n}\npub fn main() !io {\n    var a = B { v: 1 }\n    var c = a\n    bump(mut c)\n    bump(mut c)\n    io.print(\"{a.v} {c.v}\")\n}\n";
    assert_eq!(out(src), "1 3\n");
}

#[test]
fn methods_traits_generics_closures() {
    let src = "use std.io\n@derive(Eq, Show)\nstruct V { x: Int }\nimpl V {\n    fn new(x: Int) -> V {\n        V { x }\n    }\n    fn grow(mut self, by: Int) {\n        self.x += by\n    }\n}\nimpl Add for V {\n    fn add(self, other: V) -> V {\n        V { x: self.x + other.x }\n    }\n}\ntrait Twice {\n    fn one(self) -> Int\n    fn two(self) -> Int {\n        self.one() * 2\n    }\n}\nimpl Twice for V {\n    fn one(self) -> Int {\n        self.x\n    }\n}\nfn max[T: Ord](a: T, b: T) -> T {\n    if a > b { a } else { b }\n}\nfn apply(g: |Int| -> Int, v: Int) -> Int {\n    g(v)\n}\npub fn main() !io {\n    var v = V.new(2)\n    v.grow(3)\n    let w = v + V.new(1)\n    let k = 100\n    io.print(\"{w} {w.two()} {max(3, 9)} {max(\"a\", \"b\")} {apply(|n| n + k, 1)} {v == V.new(5)}\")\n}\n";
    assert_eq!(out(src), "V { x: 6 } 12 9 b 101 true\n");
}

#[test]
fn errors_and_question_mark() {
    let src = "use std.io\nenum AppErr {\n    Parse(Str)\n}\nfn parse(s: Str) -> Res[Int, Str] {\n    if s == \"1\" { ok(1) } else { err(\"bad {s}\") }\n}\nfn twice(s: Str) -> Res[Int, AppErr] {\n    let v = parse(s)?\n    ok(v * 2)\n}\nfn show(r: Res[Int, AppErr]) -> Str {\n    match r {\n        ok(v) => \"ok {v}\"\n        err(Parse(m)) => \"err {m}\"\n    }\n}\npub fn main() !io {\n    io.print(\"{show(twice(\"1\"))} | {show(twice(\"x\"))}\")\n}\n";
    assert_eq!(out(src), "ok 2 | err bad x\n");
}

#[test]
fn lists() {
    let src = "use std.io\npub fn main() !io {\n    var xs = [3, 1, 2]\n    xs.push(5)\n    xs.sort()\n    var total = 0\n    for x in xs {\n        total += x\n    }\n    let doubled = xs.map(|x| x * 2)\n    io.print(\"{xs} {total} {doubled} {xs[1]}\")\n}\n";
    assert_eq!(out(src), "[1, 2, 3, 5] 11 [2, 4, 6, 10] 2\n");
}

#[test]
fn loop_break_value_and_defer() {
    let src = "use std.io\nfn find() -> Int {\n    var i = 0\n    loop {\n        i += 1\n        if i * i > 50 {\n            break i\n        }\n    }\n}\npub fn main() !io {\n    defer io.print(\"last\")\n    io.print(\"{find()}\")\n}\n";
    assert_eq!(out(src), "8\nlast\n");
}

#[test]
fn traps() {
    assert!(run("pub fn main() {\n    let x: U8 = 200\n    let y: U8 = 100\n    let _z = x + y\n}\n").unwrap_err().contains("overflow"));
    assert!(run("fn div(a: Int, b: Int) -> Int {\n    a / b\n}\npub fn main() {\n    let _z = div(1, 0)\n}\n").unwrap_err().contains("division by zero"));
    assert!(run("fn f(n: Int) -> Int\n    requires n > 0\n{\n    n\n}\npub fn main() {\n    var k = 0\n    let _z = f(k)\n}\n").unwrap_err().contains("requires #1 of `f`"));
    assert!(run("pub fn main() {\n    let xs = [1]\n    let _z = xs[5]\n}\n").unwrap_err().contains("out of bounds"));
    assert!(run("fn r(n: Int) -> Int {\n    r(n + 1)\n}\npub fn main() {\n    let _z = r(0)\n}\n").unwrap_err().contains("stack overflow"));
}

#[test]
fn test_blocks() {
    let src = "fn sq(x: Int) -> Int {\n    x * x\n}\ntest \"squares\" {\n    assert sq(3) == 9\n}\ntest \"fails\" {\n    assert sq(2) == 5, \"two squared\"\n}\n";
    let results = driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
        interp::run_tests(&prog, &cx).into_iter().map(|t| (t.name, t.result.map_err(|e| e.msg))).collect::<Vec<_>>()
    });
    assert_eq!(results, vec![("squares".to_string(), Ok(())), ("fails".to_string(), Err("two squared".to_string()))]);
}

#[test]
fn example_tests_pass() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/shapes.sq");
    let src: &'static str = Box::leak(std::fs::read_to_string(dir).unwrap().into_boxed_str());
    let results = driver::with_big_stack(move || {
        let file = SourceFile::new("shapes.sq", src);
        let mut diags = vec![];
        let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
        interp::run_tests(&prog, &cx).into_iter().map(|t| t.result.map_err(|e| e.msg)).collect::<Vec<_>>()
    });
    assert!(!results.is_empty() && results.iter().all(|r| r.is_ok()), "{results:?}");
}
