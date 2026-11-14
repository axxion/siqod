//! Reference counting: programs run with shadow counts must finish without
//! use-after-free or double free, and with every object released.

use siqod::driver;
use siqod::interp::{self, Val};
use siqod::lower::Options;
use siqod::sir::FuncId;
use siqod::source::SourceFile;

/// Run `main` with shadow counts; returns printed output.
fn check(src: &'static str) -> String {
    driver::with_big_stack(move || {
        let file = SourceFile::new("t.sq", src);
        let mut diags = vec![];
        let Some((prog, cx)) = driver::build(&file, &mut diags, Options::default()) else {
            panic!("{}", siqod::diag::render_human(&diags, &file));
        };
        let main = prog.main.expect("main");
        let mut it = interp::Interp::new(&prog, &cx);
        it.rc = Some(Default::default());
        let r = it.call(main, vec![]);
        let out = it.out.borrow().clone();
        let sh = it.rc.take().unwrap();
        if let Err(t) = &r {
            panic!("trapped: {}\n{}", t.msg, prog.print(&cx));
        }
        assert!(sh.errors.is_empty(), "{:#?}\n{}", sh.errors, prog.print(&cx));
        assert_eq!(sh.live(), 0, "leaked objects\n{}", prog.print(&cx));
        out
    })
}

#[test]
fn structs_and_copy_on_write() {
    let out = check("use std.io\nstruct P { x: Int, name: Str }\nstruct Pair { a: P, b: P }\nfn rename(own p: P, n: Str) -> P {\n    var q = p\n    q.name = n\n    q\n}\npub fn main() !io {\n    let p = P { x: 1, name: \"a\" }\n    var q = p\n    q.x = 2\n    let r = rename(own q, \"r\")\n    let pair = Pair { a: p, b: r }\n    var pair2 = pair\n    pair2.a.x = 99\n    io.print(\"{p.x} {r.name} {pair.a.x} {pair2.a.x} {pair2.b.name}\")\n}\n");
    assert_eq!(out, "1 r 1 99 r\n");
}

#[test]
fn enums_options_and_results() {
    let out = check("use std.io\nenum Shape {\n    Circle(Float)\n    Named { name: Str, sides: Int }\n}\nfn describe(s: Shape) -> Str {\n    match s {\n        Circle(r) => \"circle {r}\"\n        Named { name, sides } => \"{name}/{sides}\"\n    }\n}\nfn find(xs: List[Shape], k: Int) -> Opt[Shape] {\n    if k < xs.len() { some(xs[k]) } else { none }\n}\nfn parse(s: Str) -> Res[Int, Str] {\n    if s == \"1\" { ok(1) } else { err(\"bad {s}\") }\n}\nfn twice(s: Str) -> Res[Int, Str] {\n    let v = parse(s)?\n    ok(v * 2)\n}\npub fn main() !io {\n    let shapes = [Shape.Circle(1.5), Shape.Named { name: \"tri\", sides: 3 }]\n    let a = match find(shapes, 1) {\n        some(s) => describe(s)\n        none => \"none\"\n    }\n    let b = match find(shapes, 5) {\n        some(s) => describe(s)\n        none => \"none\"\n    }\n    let c = match twice(\"x\") {\n        ok(v) => \"ok {v}\"\n        err(e) => e\n    }\n    io.print(\"{a} {b} {c}\")\n}\n");
    assert_eq!(out, "tri/3 none bad x\n");
}

#[test]
fn closures_capture_by_value() {
    let out = check("use std.io\nstruct Box { v: Str }\nfn apply(f: |Int| -> Str, n: Int) -> Str {\n    f(n)\n}\npub fn main() !io {\n    let b = Box { v: \"k\" }\n    let tag = \"t\"\n    let f = |n| \"{b.v}{tag}{n}\"\n    let g = f\n    io.print(\"{apply(f, 1)} {apply(g, 2)}\")\n}\n");
    assert_eq!(out, "kt1 kt2\n");
}

#[test]
fn lists_loops_and_mutation() {
    let out = check("use std.io\nstruct Item { name: Str }\nfn total(xs: List[Int]) -> Int {\n    var s = 0\n    for x in xs {\n        s += x\n    }\n    s\n}\npub fn main() !io {\n    var xs = [3, 1, 2]\n    var items = [Item { name: \"a\" }]\n    var i = 0\n    while i < 3 {\n        xs.push(i * 10)\n        items.push(Item { name: \"n{i}\" })\n        i += 1\n    }\n    xs.sort()\n    let copy = xs\n    xs.push(100)\n    io.print(\"{total(xs)} {total(copy)} {items.len()} {items[3].name}\")\n}\n");
    assert_eq!(out, "136 36 4 n2\n");
}

#[test]
fn early_returns_branches_and_borrowed_params() {
    let out = check("use std.io\nstruct S { v: Str }\nfn pick(a: S, b: S, first: Bool) -> S {\n    if first {\n        return a\n    }\n    b\n}\nfn keep_first(own a: S, own b: S) -> S {\n    a\n}\nfn depth(n: Int, acc: List[Str]) -> Int {\n    if n == 0 {\n        return acc.len()\n    }\n    var next = acc\n    next.push(\"x\")\n    depth(n - 1, next)\n}\npub fn main() !io {\n    let a = S { v: \"a\" }\n    let b = S { v: \"b\" }\n    let c = pick(a, b, false)\n    let d = keep_first(own a, own b)\n    io.print(\"{c.v} {d.v} {depth(50, [])}\")\n}\n");
    assert_eq!(out, "b a 50\n");
}

#[test]
fn unused_values_and_tuples_are_released() {
    check("struct S { v: Str }\nfn make() -> S {\n    S { v: \"x\" }\n}\npub fn main() {\n    make()\n    let (a, b) = (make(), make())\n    let _t = (a, 1)\n    let _ = b\n    loop {\n        let _s = make()\n        break\n    }\n}\n");
}

#[test]
fn checker_detects_a_leak() {
    // Sanity check of the checker itself: remove every `drop` and expect leaks.
    let src = "struct S { v: Str }\npub fn main() {\n    let _s = S { v: \"x\" }\n}\n";
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    // Without the optimizer: it would remove the unused value, and with it the leak.
    let (mut prog, cx) = driver::build(&file, &mut diags, Options { opt: 0, ..Options::default() }).unwrap();
    for f in &mut prog.funcs {
        for b in &mut f.blocks {
            let values = &f.values;
            b.insts.retain(|v| !matches!(values[v.0 as usize].def, siqod::sir::ValueDef::Inst(siqod::sir::Inst::Drop(_))));
        }
    }
    let main: FuncId = prog.main.unwrap();
    let (r, errors, live) = interp::run_checked(&prog, &cx, main, vec![]);
    assert!(r.is_ok() && errors.is_empty());
    assert_eq!(live, 1);
    let _ = Val::Unit;
}

/// `s.buf.emit(..)` with arguments that read `s`: the field is taken and put back (no copy of the buffer), with
/// the same result as copying, and a struct that is shared must still be copied.
#[test]
fn fields_updated_by_user_functions_are_taken_not_copied() {
    let src = "use std.io\nstruct Buf { bytes: List[Int] }\nimpl Buf {\n    fn put(mut self, b: Int) {\n        self.bytes.push(b)\n    }\n}\nstruct Gen { buf: Buf, base: Int, name: Str }\nimpl Gen {\n    fn offset(self, k: Int) -> Int {\n        self.base + k\n    }\n    fn step(mut self, k: Int) {\n        self.buf.put(self.offset(k))\n        self.buf.put(self.base)\n    }\n}\npub fn main() !io {\n    var g = Gen { buf: Buf { bytes: [] }, base: 10, name: \"g\" }\n    g.step(1)\n    let before = g\n    g.step(2)\n    io.print(\"{g.buf.bytes.len()} {before.buf.bytes.len()} {g.buf.bytes[2]} {before.name}\")\n}\n";
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    let (prog, cx) = driver::build(&file, &mut diags, Options::default()).expect("builds");
    let text = prog.print(&cx);
    let step = text.split("fn Gen.step").nth(1).unwrap().split("\nfn ").next().unwrap();
    assert!(step.matches("take_field").count() == 2 && step.matches("put_field").count() == 2, "{step}");
    let out = check(Box::leak(src.to_string().into_boxed_str()));
    assert_eq!(out, "4 2 12 g\n");
}

/// Functions that wait are state machines whose frames own what they keep across a wait: tasks,
/// channels, joins and failures release everything.
#[test]
fn tasks_as_state_machines() {
    let out = check("use std.io
use std.task
fn count(xs: List[Str], c: task.Channel[Str]) -> Int !async {
    var n = 0
    for x in xs {
        c.send(x)
        task.yield_now()
        n += x.len()
    }
    n
}
pub fn main() !io !async {
    let c: task.Channel[Str] = task.channel()
    let words = [\"ab\", \"cde\"]
    let total = task.scope(|s| {
        let h = s.spawn(|| count(words, c))
        let g = s.spawn(|| \"unjoined {words.len()}\")
        let _ignored = g
        var got: List[Str] = []
        for _i in 0..2 {
            got.push(c.recv().unwrap_or(\"\"))
        }
        io.print(got.join(\",\"))
        h.join()
    })
    let squares = task.par_map([1, 2, 3], |n| [n * n])
    io.print(\"{total} {squares.len()}\")
}
");
    assert_eq!(out, "ab,cde
5 3
");
}

/// 4.1e: a function that waits takes its state out of the frame it is given and builds every frame
/// it returns (each state and the result) in its memory; closure levels step with `Again`.
#[test]
fn frames_are_built_in_place() {
    let src = "use std.task\nfn count(xs: List[Str]) -> Int !async {\n    var n = 0\n    for x in xs {\n        task.yield_now()\n        n += x.len()\n    }\n    n\n}\nfn main() {\n    let t = task.scope(|s| s.spawn(|| count([\"ab\", \"c\"])).join())\n    print(t)\n}\n";
    let file = SourceFile::new("t.sq", src);
    let mut diags = vec![];
    let (prog, cx) = driver::build(&file, &mut diags, Options::default()).unwrap();
    let text = prog.print(&cx);
    let body = text.split("\nfn ").find(|f| f.starts_with("count ")).expect("count");
    assert!(body.contains("take_variant_field") && body.contains("reuse v"), "{body}");
    assert!(!body.contains("= variant count$frame"), "{body}");
    let step = text.split("\nfn ").find(|f| f.starts_with("main.closure1.closure2$step ")).expect("step");
    assert!(step.contains("variant task.Next.2()"), "{step}");
    assert_eq!(check(Box::leak(src.replace("print(t)", "print(\"{t}\")").into_boxed_str())), "3\n");
}
