//! SP.10: `lower` hands a value on without block parameters where a variable is written once, is an immutable `let`,
//! or is untouched across an `if`/`match`. A wrong short cut gives wrong SSA, so each program below runs on the
//! interpreter, natively and as a wasm module, optimized and not, and every backend must print the same as written here.

mod common;

use std::process::Command;

fn native(src: &str, flags: &[&str]) -> String {
    let exe = common::build_exe("t", src, flags).unwrap_or_else(|e| panic!("{src}\n{e}"));
    let o = common::out_of(common::run_exe(&exe, &[]));
    assert_eq!(o.status, 0, "{flags:?}: {}\n{src}", o.stderr);
    o.stdout
}

fn wasm(src: &str, flags: &[&str]) -> Option<String> {
    if !Command::new("node").arg("--version").output().is_ok_and(|o| o.status.success()) {
        return None;
    }
    let mut args = vec![];
    args.extend_from_slice(flags);
    let bytes = common::build_target_with("t.sq", src, "wasm", &args).unwrap_or_else(|| panic!("does not check:\n{src}")).unwrap_or_else(|e| panic!("{src}\n{e:?}"));
    let dir = common::scratch("lower-ssa-wasm");
    std::fs::write(dir.join("t.wasm"), bytes).unwrap();
    let mut c = Command::new("node");
    c.current_dir(&dir).arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg("t.wasm");
    let o = common::run_limited(c, 180);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "wasm {flags:?}: {}\n{src}", o.stderr);
    Some(o.stdout)
}

fn same_everywhere(src: &str, out: &str) {
    for flags in [&[][..], &["--no-opt"][..]] {
        let (o, t) = common::interp_full(src, flags).unwrap_or_else(|| panic!("does not check:\n{src}"));
        assert!(t.is_none(), "interpreter {flags:?}: {t:?}\n{src}");
        assert_eq!(o, out, "interpreter {flags:?}\n{src}");
        assert_eq!(native(src, flags), out, "native {flags:?}\n{src}");
        if let Some(w) = wasm(src, flags) {
            assert_eq!(w, out, "wasm {flags:?}\n{src}");
        }
    }
}

/// Every way a `let` is promoted (assignment, compound, element, field, `mut self`, `mut` argument, closure, tuple).
#[test]
fn a_let_that_is_changed_in_a_loop_is_a_var() {
    same_everywhere(
        r#"struct P {
    x: Int
    y: Int
}

struct Box {
    v: Int
}

impl Box {
    fn bump(mut self) {
        self.v += 1
    }
}

fn inc(mut n: Int) {
    n += 1
}

fn go(f: |Int| -> ()) {
    f(1)
}

fn main() {
    let a = 0
    let b = 100
    let xs = [0, 0, 0]
    let p = P { x: 0, y: 0 }
    let bx = Box { v: 0 }
    let m = 0
    let c = 0
    let d = 1
    let e = 2
    var i = 0
    while i < 6 {
        print("{a} {b} {xs} {p.x} {p.y} {bx.v} {m} {c} {d} {e}")
        if i % 2 == 0 {
            a = a + 1
            b -= 3
            xs[i % 3] += 1
            p.x += 2
            bx.bump()
            inc(mut m)
        } else {
            p.y = p.y + a
            go(|k| c += k + i)
            (d, e) = (e, d + e)
        }
        print("{a} {b} {xs} {p.x} {p.y} {bx.v} {m} {c} {d} {e}")
        i += 1
    }
    print("{a} {b} {xs} {p.x} {p.y} {bx.v} {m} {c} {d} {e}")
}
"#,
        "0 100 [0, 0, 0] 0 0 0 0 0 1 2\n1 97 [1, 0, 0] 2 0 1 1 0 1 2\n1 97 [1, 0, 0] 2 0 1 1 0 1 2\n1 97 [1, 0, 0] 2 1 1 1 2 2 3\n1 97 [1, 0, 0] 2 1 1 1 2 2 3\n2 94 [1, 0, 1] 4 1 2 2 2 2 3\n2 94 [1, 0, 1] 4 1 2 2 2 2 3\n2 94 [1, 0, 1] 4 3 2 2 6 3 5\n2 94 [1, 0, 1] 4 3 2 2 6 3 5\n3 91 [1, 1, 1] 6 3 3 3 6 3 5\n3 91 [1, 1, 1] 6 3 3 3 6 3 5\n3 91 [1, 1, 1] 6 6 3 3 12 5 8\n3 91 [1, 1, 1] 6 6 3 3 12 5 8\n",
    );
}

/// Or-patterns, guards and variables written in only some arms of a nested `match`.
#[test]
fn variables_written_in_or_patterns_and_guards() {
    same_everywhere(
        r#"enum S {
    A(Int, Int)
    B(Int, Int)
    C(Int)
    D
}

fn f(s: S) -> Int {
    var acc = 0
    var seen = 7
    let out = match s {
        S.A(x, y) | S.B(y, x) if x > y => {
            acc += x - y
            x
        }
        S.A(x, y) | S.B(x, y) => {
            seen += 1
            x + y
        }
        S.C(n) => {
            var k = 0
            while k < n {
                match (k % 2, k) {
                    (0, v) | (v, 0) => acc += v + seen
                    (_, v) => seen += v
                }
                k += 1
            }
            k
        }
        S.D => 0
    }
    out * 10000 + acc * 100 + seen
}

fn main() {
    var t = 0
    for i in 0..4 {
        for s in [S.A(i, 2), S.B(i, 2), S.C(i + 2), S.D] {
            let r = f(s)
            t += r
            print("{r}")
        }
    }
    print("{t}")
}
"#,
        "20008\n20207\n20708\n7\n30008\n20107\n31708\n7\n40008\n40008\n41711\n7\n30107\n50008\n53211\n7\n397827\n",
    );
}

/// The same `defer` lowered at the end of a block, at `continue`, `break` and `return`.
#[test]
fn defers_lowered_at_several_exits() {
    same_everywhere(
        r#"fn f(n: Int, mut log: List[Int]) -> Int {
    var x = 1
    var y = 10
    let z = 5
    var i = 0
    while i < n {
        i += 1
        defer {
            let q = x * z
            x = x + 1
            log.push(q + y)
        }
        if i == 2 {
            y += 100
            continue
        }
        if i == 4 {
            y += 1000
            break
        }
        if i == 6 {
            return x + y
        }
        defer {
            let w = y + z
            log.push(w)
        }
        if x > 100 {
            return -1
        }
        y += 1
    }
    x * 1000 + y
}

fn g(n: Int) -> Int {
    var r = 0
    {
        defer {
            r += 100
        }
        if n > 0 {
            r += 1
        } else {
            r += 2
        }
    }
    r
}

fn main() {
    for n in 0..8 {
        var log: List[Int] = []
        let v = f(n, mut log)
        print("{n} {v} {log}")
        print("{g(n - 3)}")
    }
}
"#,
        "0 1010 []\n102\n1 2011 [16, 16]\n102\n2 3111 [16, 16, 121]\n102\n3 4112 [16, 16, 121, 117, 127]\n102\n4 6112 [16, 16, 121, 117, 127, 1132]\n101\n5 6112 [16, 16, 121, 117, 127, 1132]\n101\n6 6112 [16, 16, 121, 117, 127, 1132]\n101\n7 6112 [16, 16, 121, 117, 127, 1132]\n101\n",
    );
}

/// `break` with a value and `continue` out of `if` arms (the language has no loop labels), closures and `mut` arguments.
#[test]
fn nested_loops_with_break_values_closures_and_mut_arguments() {
    same_everywhere(
        r#"struct Acc {
    total: Int
    hits: Int
}

fn apply(mut a: Int, f: |mut Int| -> ()) {
    f(mut a)
}

fn main() {
    let base = 3
    var kept = 11
    var once = 4
    var a = Acc { total: 0, hits: 0 }
    var i = 0
    let r = loop {
        i += 1
        var j = 0
        let inner = loop {
            j += 1
            if j == 2 {
                continue
            }
            if j > i {
                break j * base
            }
            if j % 2 == 0 {
                kept += 1
            } else if j % 3 == 0 {
                break kept
            }
        }
        if i == 3 {
            continue
        }
        let step = if inner > 10 {
            inner - 10
        } else {
            inner + once
        }
        a.total += step
        match i % 4 {
            0 => a.hits += 1
            1 => once += base
            _ => {}
        }
        apply(mut a.total, |mut t| t += base)
        let g = |k| k + once + kept
        a.total += g(i)
        if i > 9 {
            break a.total
        }
    }
    print("{r} {a.total} {a.hits} {kept} {once} {base}")
}
"#,
        "301 301 2 11 13 3\n",
    );
}

/// `comptime for` lowers its body once per field, with the same variables, inside a `while`.
#[test]
fn a_comptime_for_reuses_its_variables_inside_a_loop() {
    same_everywhere(
        r#"struct R {
    a: Int
    b: Int
    c: Int
    d: Int
}

fn sum(x: R, k: Int) -> Int {
    let base = k
    var s = 0
    var n = 0
    var twice = 0
    while n < 2 {
        comptime for f in type_info[R].fields {
            let v = "{f.get(x)}".int()
            var w = base
            if v > k {
                s += v
                w += 1
            } else {
                n += 0
            }
            if v % 2 == 0 {
                twice += w
            }
            let h = v * 2 + base
            s += h
        }
        n += 1
        print("{s} {twice} {base}")
    }
    s * 1000 + twice
}

fn main() {
    print("{sum(R { a: 1, b: 2, c: 3, d: 4 }, 2)}")
    print("{sum(R { a: 10, b: -2, c: 0, d: 7 }, 1)}")
}
"#,
        "35 5 2\n70 10 2\n70010\n51 4 1\n102 8 1\n102008\n",
    );
}

/// The tests of struct invariants read their field names and held indexes inside loops.
#[test]
fn invariants_tested_after_changes_and_calls() {
    same_everywhere(
        r#"struct R {
    lo: Int
    hi: Int
    invariant lo <= hi
}

fn widen(mut r: R, n: Int) {
    var i = 0
    while i < n {
        if i % 2 == 0 {
            r.lo = r.hi + 1
            r.hi = r.lo + 1
        } else {
            r.lo -= 1
        }
        i += 1
    }
}

fn bump(mut x: Int) {
    x += 1
}

fn main() {
    var r = R { lo: 0, hi: 1 }
    let rs = [R { lo: 0, hi: 99 }, R { lo: 1, hi: 99 }]
    for k in 0..5 {
        widen(mut r, k)
        bump(mut rs[k % 2].lo)
        if k > 2 {
            r.hi += k
        }
        print("{r.lo} {r.hi} {rs[0].lo} {rs[1].lo}")
    }
    for k in 0..20 {
        bump(mut rs[0].lo)
        print("{k} {rs[0].lo}")
    }
}
"#,
        "0 1 1 1\n2 3 1 2\n3 5 2 2\n8 12 2 3\n14 20 3 3\n0 4\n1 5\n2 6\n3 7\n4 8\n5 9\n6 10\n7 11\n8 12\n9 13\n10 14\n11 15\n12 16\n13 17\n14 18\n15 19\n16 20\n17 21\n18 22\n19 23\n",
    );
}

/// A `let` changed through a trait method (static and `dyn`), a field of a struct, and a `mut` argument of a closure value.
#[test]
fn lets_changed_through_traits_fields_and_closure_arguments() {
    same_everywhere(
        r#"trait Grow {
    fn grow(mut self)
    fn size(self) -> Int
}

struct C {
    n: Int
}

impl Grow for C {
    fn grow(mut self) {
        self.n += 3
    }
    fn size(self) -> Int {
        self.n
    }
}

struct H {
    items: List[Int]
    by: Map[Str, Int]
}

fn main() {
    let c = C { n: 0 }
    let d = C { n: 100 }.to[dyn Grow]()
    let h = H { items: [], by: Map.new() }
    let q = 0
    let w = 0
    let t = (0, 0)
    let g = |mut v: Int| v += 2
    var i = 0
    while i < 4 {
        print("{c.n} {d.size()} {h.items} {h.by} {q} {w} {t.0}")
        if i > 0 {
            c.grow()
            d.grow()
            h.items.push(i)
            h.by["k"] += i
            g(mut q)
            match i {
                2 => w += 10
                _ => {}
            }
            t.0 += i
        }
        print("{c.n} {d.size()} {h.items} {h.by} {q} {w} {t.0}")
        i += 1
    }
    print("{c.n} {d.size()} {h.items} {h.by} {q} {w} {t.0}")
}
"#,
        "0 100 [] {} 0 0 0\n0 100 [] {} 0 0 0\n0 100 [] {} 0 0 0\n3 103 [1] {\"k\": 1} 2 0 1\n3 103 [1] {\"k\": 1} 2 0 1\n6 106 [1, 2] {\"k\": 3} 4 10 3\n6 106 [1, 2] {\"k\": 3} 4 10 3\n9 109 [1, 2, 3] {\"k\": 6} 6 10 6\n9 109 [1, 2, 3] {\"k\": 6} 6 10 6\n",
    );
}

/// `own` parameters changed in a loop (of a function and of a closure), and a `mut self` method that returns from inside one.
#[test]
fn own_parameters_and_an_early_return_from_mut_self() {
    same_everywhere(
        r#"struct R {
    lo: Int
    hi: Int
    invariant lo <= hi
}

impl R {
    fn climb(mut self, n: Int) -> Int {
        var i = 0
        while i < n {
            self.lo = self.hi + 1
            self.hi = self.lo + 1
            if i == 2 {
                return self.lo
            }
            i += 1
        }
        self.hi
    }
}

fn drain(own xs: List[Int]) -> Int {
    var s = 0
    var i = 0
    while i < 3 {
        s += xs.len()
        xs.push(i)
        i += 1
    }
    s * 100 + xs.len()
}

fn main() {
    var r = R { lo: 0, hi: 1 }
    for n in 0..5 {
        print("{r.climb(n)} {r.lo} {r.hi}")
    }
    print("{drain(own [9])}")
    let ys = [[1], [2, 3]]
    let zs = ys.map_owned(|own v| {
        var k = 0
        while k < 3 {
            let n = v.len()
            v.push(n + k)
            k += 1
        }
        v
    })
    print("{zs}")
}
"#,
        "1 0 1\n3 2 3\n7 6 7\n12 12 13\n18 18 19\n604\n[[1, 1, 3, 5], [2, 3, 2, 4, 6]]\n",
    );
}
