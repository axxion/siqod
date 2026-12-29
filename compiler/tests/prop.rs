//! Property tests: generated inputs, shrinking, reports, through `siq test --json` of the compiler under test.

mod common;

use common::TestResult;

fn run(src: &'static str) -> Vec<TestResult> {
    common::tests(src)
}

fn error(t: &TestResult) -> &str {
    t.error.as_deref().unwrap()
}

/// The cases a property runs (`prop.rs`, `props.sq`).
const CASES: u64 = 100;

const PASSING: &str = "@derive(Eq)\nstruct P {\n    x: Int\n    tag: Str\n}\nenum Shape {\n    Dot\n    Circle(Float)\n    Rect(Int, Int)\n}\nfn area(s: Shape) -> Float {\n    match s {\n        Shape.Dot => 0.0\n        Shape.Circle(r) => r * r\n        Shape.Rect(_, _) => 1.0\n    }\n}\nprop \"sort is idempotent\" (xs: List[Int]) {\n    var a = xs\n    a.sort()\n    var b = a\n    b.sort()\n    assert a == b\n}\nprop \"structs compare to themselves\" (p: P, q: (Bool, Char)) {\n    assert p == p\n    assert q == q\n}\nprop \"areas are not negative\" (s: Shape) {\n    match s {\n        Shape.Rect(w, h) => {\n            assert w - w == h - h\n        }\n        _ => {\n            assert area(s) >= 0.0\n        }\n    }\n}\nprop \"maps keep what is inserted\" (m: Map[Str, Int], k: Str, v: Int) {\n    var n = m\n    let _old = n.insert(k, v)\n    assert n.get(k) == some(v)\n    assert n.len() >= m.len()\n}\nprop \"narrow integers stay in range\" (b: U8, i: I8) {\n    assert b >= 0 and b <= 255\n    assert i >= -128 and i <= 127\n}\n";

#[test]
fn passing_properties_run_every_case() {
    let out = run(PASSING);
    assert_eq!(out.len(), 5);
    for t in &out {
        assert!(t.ok, "{}: {:?}", t.name, t.error);
        assert_eq!(t.cases, Some(CASES));
    }
}

#[test]
fn failures_shrink_to_a_minimal_input() {
    let out = run("prop \"small\" (x: Int) {\n    assert x < 100\n}\nprop \"short lists\" (xs: List[Int]) {\n    assert xs.len() < 3\n}\nprop \"no z\" (s: Str) {\n    assert not s.contains(\"z\")\n}\n");
    assert!(error(&out[0]).starts_with("falsified by x = 100 "), "{}", error(&out[0]));
    assert!(error(&out[1]).starts_with("falsified by xs = [0, 0, 0] "), "{}", error(&out[1]));
    assert!(error(&out[2]).starts_with("falsified by s = \"z\" "), "{}", error(&out[2]));
    assert!(error(&out[0]).contains("assertion failed: x < 100
  left: 100
  right: 100
  at "), "{}", error(&out[0]));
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

/// A library type whose private fields must agree with each other is made only in states its own calls make (an `OrdMap` had keys and
/// values of different lengths), and one for which no such state is known is refused.
#[test]
fn library_values_are_made_whole() {
    let src = "use std.deque\nuse std.heap\nuse std.bigint\nprop \"ordered maps\" (m: OrdMap[Int, Int]) {\n    assert m.is_valid()\n    for k in m.keys() {\n        assert m.get(k).is_some()\n    }\n}\nprop \"deques\" (d: deque.Deque[Int], v: Int) {\n    var e = d\n    e.push_back(v)\n    e.push_front(v)\n    assert e.len() == d.len() + 2\n    assert e.pop_front() == some(v)\n    assert e.pop_back() == some(v)\n    assert e.to_list() == d.to_list()\n}\nprop \"heaps\" (h: heap.Heap[Int]) {\n    var g = h\n    var out: List[Int] = []\n    loop {\n        match g.pop() {\n            some(x) => out.push(x)\n            none => break\n        }\n    }\n    var want = out\n    want.sort()\n    var down = want\n    down.reverse()\n    assert out == want or out == down\n}\nprop \"big numbers\" (a: bigint.Big) {\n    assert a - a == bigint.of(0)\n    assert bigint.parse(a.to_str()).unwrap() == a\n}\n";
    let out = run(src);
    assert_eq!(out.len(), 4);
    for t in &out {
        assert!(t.ok, "{}: {:?}", t.name, t.error);
    }
    let refused = run("use std.slotmap\nprop \"p\" (s: slotmap.SlotMap[Int]) {\n    assert s.len() >= 0\n}\n");
    assert!(error(&refused[0]).starts_with("cannot generate values of type `slotmap.SlotMap[Int]`"), "{}", error(&refused[0]));
}

/// The same for the numbers of a given width and for `Dec`, and a saved input of such a type is taken only when it is a state the
/// calls make.
#[test]
fn library_numbers_are_made_whole() {
    let src = "use std.fixint\nuse std.decimal\nprop \"unsigned\" (x: fixint.U4) {\n    assert x == fixint.U4.wrap(x.to_int())\n}\nprop \"signed\" (x: fixint.I4) {\n    assert x.to_int() >= -8 and x.to_int() <= 7\n}\nprop \"a word\" (x: fixint.U63) {\n    assert x == x\n}\nprop \"decimals\" (d: decimal.Dec) {\n    assert decimal.parse(d.to_str()).unwrap() == d\n}\nprop \"shrunk\" (d: decimal.Dec, x: fixint.U4) {\n    assert d != d or x != x\n}\n";
    let out = run(src);
    assert_eq!(out.len(), 5);
    for t in &out[..4] {
        assert!(t.ok, "{}: {:?}", t.name, t.error);
    }
    assert!(error(&out[4]).starts_with("falsified by "), "{}", error(&out[4]));
}

#[test]
fn a_saved_input_that_is_no_state_of_its_type_is_not_run() {
    let dir = common::program("t.sq", "prop \"lookup\" (m: OrdMap[Int, Int]) {\n    for k in m.keys() {\n        assert m.get(k).is_some()\n    }\n}\n");
    // A key with no value beside it: what the generator made before and no call of `OrdMap` does.
    let saved = dir.join("testdata/prop/lookup");
    std::fs::create_dir_all(&saved).unwrap();
    std::fs::write(saved.join("fail-0000000000000000"), "a 3 l 1 i -1 l 0 a 3 l 1 i -1 l 1 i 0 l 0\n").unwrap();
    let o = common::siq_in(&dir, &["test", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    let text = format!("{}{}", o.stdout, o.stderr);
    assert_eq!(o.status, 1, "{text}");
    assert!(text.contains("a saved input does not fit"), "{text}");
}

/// A `Bytes` parameter is generated, every byte value, and shrunk; the failing input is saved and run again.
#[test]
fn bytes_are_generated_and_shrunk() {
    let out = run("prop \"short\" (b: Bytes) {\n    assert b.len() < 3\n}\nprop \"low\" (b: Bytes) {\n    for x in b {\n        assert x < 200\n    }\n}\nprop \"round trip\" (b: Bytes, c: List[Bytes]) {\n    assert b[0..b.len()] == b and c.len() >= 0\n}\n");
    assert!(error(&out[0]).starts_with("falsified by b = [0, 0, 0] "), "{}", error(&out[0]));
    assert!(error(&out[1]).starts_with("falsified by b = [200] "), "{}", error(&out[1]));
    assert!(out[2].ok, "{:?}", out[2].error);
    let dir = common::program("t.sq", "prop \"short\" (b: Bytes) {\n    assert b.len() < 3\n}\n");
    assert_eq!(common::siq_in(&dir, &["test", "t.sq"]).status, 1);
    let again = common::siq_in(&dir, &["test", "t.sq"]);
    assert!(again.stdout.contains("(saved input)"), "{}{}", again.stdout, again.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a type of a value is made of is told from the type, after the syntax tree is gone. An item number used then stopped the compiler, and with `@export` items, the only ones
/// that were kept, it could name one of those: the same properties in a program without and with them.
#[test]
fn library_values_are_made_whole_beside_exports() {
    let props = "struct Mine {\n    a: Int\n    m: OrdMap[Int, Str]\n}\nprop \"ordered maps\" (m: OrdMap[Int, Int]) {\n    assert m.is_valid()\n    for k in m.keys() {\n        assert m.get(k).is_some()\n    }\n}\nprop \"deques\" (d: deque.Deque[Int], v: Int) {\n    var e = d\n    e.push_back(v)\n    assert e.len() == d.len() + 1\n    assert e.pop_back() == some(v)\n}\nprop \"inside a struct of the program\" (x: Mine) {\n    assert x.m.is_valid()\n    assert x.a == x.a\n}\nprop \"shrunk\" (m: OrdMap[Int, Int]) {\n    assert m.len() < 2\n}\n";
    // Many, so that the exports are more than the items before a library type as well.
    let exports: String = (0..400).map(|i| format!("@export(c)\npub fn give{i}(n: Int) -> Int {{\n    n + {i}\n}}\n")).collect();
    let plain = format!("use std.deque\n{props}");
    let before = format!("use std.deque\n{exports}{props}");
    let after = format!("use std.deque\n{props}{exports}");
    let mut first: Vec<String> = vec![];
    for src in [plain, before, after] {
        let out = common::tests(&src);
        assert_eq!(out.len(), 4);
        for t in &out[..3] {
            assert!(t.ok, "{}: {:?}", t.name, t.error);
        }
        assert!(error(&out[3]).starts_with("falsified by m = "), "{}", error(&out[3]));
        let r = common::tests(&format!("use std.slotmap\n{src}prop \"p\" (s: slotmap.SlotMap[Int]) {{\n    assert s.len() >= 0\n}}\n"));
        assert!(error(r.last().unwrap()).starts_with("cannot generate values of type `slotmap.SlotMap[Int]`"), "{}", error(r.last().unwrap()));
        first.push(error(&out[3]).lines().next().unwrap().split(" (").next().unwrap().to_string());
    }
    assert!(first.iter().all(|e| *e == first[0]), "{first:?}");
}

/// The items of the syntax tree end with the lowering (`Cx.end_items`), so nothing that runs after it may look one up by its number: what it needs of an item is in the
/// definition of the type (`AdtDef.origin`) or among the exports (`Cx.exported`). That a type has an item (`item.is_some()`) may be asked.
#[test]
fn no_stage_after_the_lowering_reads_an_item() {
    let early = [
        // The parser, the checker and the tools that read the checked program.
        "tyctx", "typeck", "resolver", "lower", "effects", "bounds", "contracts", "ownership", "summaries", "closeduse", "dbgwarn", "lostwrite", "notest", "polyrec", "reflneeds", "releases",
        "sleepwarn", "refs", "tools", "shader", "shaderir", "core_cap", "core_lower", "stdlink", "parser", "topicsrc", "stdsrc",
    ];
    let mut bad = vec![];
    let mut read = 0;
    for e in std::fs::read_dir(common::root().join("selfhost/src")).unwrap() {
        let p = e.unwrap().path();
        let name = p.file_stem().unwrap().to_string_lossy().to_string();
        if p.extension().is_none_or(|x| x != "sq") || early.contains(&name.as_str()) {
            continue;
        }
        read += 1;
        for (i, l) in std::fs::read_to_string(&p).unwrap().lines().enumerate() {
            let code = l.split("//").next().unwrap();
            let asked = code.replace(".item.is_some()", "").replace(".item.is_none()", "").replace(".items", "");
            if code.contains("cx.items") || ["def.item", "im.item", "].item", "adt.item"].iter().any(|w| asked.contains(w)) {
                bad.push(format!("{name}.sq:{}: {l}", i + 1));
            }
        }
    }
    assert!(read > 50, "only {read} files read");
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
