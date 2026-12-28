//! 9.152: Perceus match-cell reuse, reuse specialization, and drop specialization.
//! Every program is checked natively with `--check-leaks`, on the interpreter, and on `--always-copy`.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

fn check_all(src: &str) -> String {
    let exe = common::build_exe("t", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
    assert_eq!(o.status.code(), Some(0), "native failed:\n{out}{err}");
    assert_eq!(common::interp(src).as_deref(), Ok(out.as_str()), "interpreter disagrees with native");
    let dir = common::program("t.sq", src);
    let ac = common::siq_in(&dir, &["run", "--always-copy", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(ac.status, 0, "--always-copy failed: {}", ac.stderr);
    assert_eq!(ac.stdout, out, "--always-copy disagrees with native");
    out
}

fn sir(src: &str) -> String {
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["sir", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}", o.stderr);
    o.stdout
}

fn fn_sir<'a>(text: &'a str, name: &str) -> &'a str {
    let needle = format!("fn {name} ");
    text.split("\nfn ")
        .find(|f| f.starts_with(&format!("{name} ")) || f.starts_with(&needle))
        .unwrap_or_else(|| panic!("function `{name}` not found in SIR"))
}

#[test]
fn tree_map_reuses_cells_and_handles_shared() {
    let src = r#"
enum Tree {
    Leaf(Int)
    Node(Tree, Int, Tree)
}
fn build(d: Int, s: Int) -> Tree {
    if d <= 0 { Tree.Leaf(s) } else { Tree.Node(build(d - 1, s * 2 + 1), s, build(d - 1, s * 2 + 2)) }
}
fn map_tree(own t: Tree, delta: Int) -> Tree {
    match t {
        Leaf(x) => Tree.Leaf(x + delta)
        Node(l, v, r) => Tree.Node(map_tree(own l, delta), v, map_tree(own r, delta))
    }
}
fn sum_tree(t: Tree) -> Int {
    match t {
        Leaf(x) => x
        Node(l, v, r) => sum_tree(l) + v + sum_tree(r)
    }
}
pub fn main() !io {
    let t0 = build(5, 1)
    let keep = t0
    let t1 = map_tree(own t0, 10)
    let t2 = map_tree(own t1, 5)
    print("{sum_tree(keep)} {sum_tree(t2)}")
}
"#;
    let text = sir(src);
    let mt = fn_sir(&text, "map_tree");
    assert!(mt.contains("take_variant_field") && mt.contains("reuse v"), "expected reuse in map_tree:\n{mt}");
    assert!(!mt.contains("= variant Tree."), "expected no fresh Tree variant in map_tree:\n{mt}");
    let out = check_all(src);
    assert_eq!(out, "3318 3798\n");
}

#[test]
fn state_machine_reuses_same_size_and_drops_mismatched() {
    let src = r#"
enum State {
    Idle(Int, Int)
    Running(Int, Int)
    Paused(Int, Int)
    Done(Int)
}
fn step(own s: State, input: Int) -> State {
    match s {
        Idle(a, b) => {
            if input > 0 { State.Running(a + input, b) } else { State.Idle(a, b + 1) }
        }
        Running(a, b) => {
            if input == 0 { State.Paused(a, b) }
            else if input < 0 { State.Done(a + b) }
            else { State.Running(a + input, b + 1) }
        }
        Paused(a, b) => {
            if input > 0 { State.Running(a, b + input) } else { State.Idle(a + b, 0) }
        }
        Done(x) => State.Idle(x, 1)
    }
}
fn val(s: State) -> Int {
    match s {
        Idle(a, b) => a + b
        Running(a, b) => a * 2 + b
        Paused(a, b) => a - b
        Done(x) => x
    }
}
pub fn main() !io {
    var s = State.Idle(0, 0)
    var saved = s
    for i in 0..500 {
        if i == 100 { saved = s }
        s = step(own s, (i % 5) - 1)
    }
    print("{val(s)} {val(saved)}")
}
"#;
    let text = sir(src);
    let st = fn_sir(&text, "step");
    assert!(st.contains("reuse v"), "expected reuse in step:\n{st}");
    assert!(st.contains("drop_cell v"), "expected drop_cell for mismatched size branch in step:\n{st}");
    let out = check_all(src);
    assert_eq!(out, "1799 359\n");
}

#[test]
fn expr_simplifier_reuses_and_frees_unused_tokens() {
    let src = r#"
enum Expr {
    Lit(Int)
    Var(Str)
    Add(Expr, Expr)
    Mul(Expr, Expr)
}
fn build(d: Int, s: Int) -> Expr {
    if d <= 0 {
        if s % 3 == 0 { Expr.Lit(0) }
        else if s % 3 == 1 { Expr.Lit(1) }
        else { Expr.Var("x{s}") }
    } else if d % 2 == 0 {
        Expr.Add(build(d - 1, s * 2 + 1), build(d - 1, s * 2 + 2))
    } else {
        Expr.Mul(build(d - 1, s * 2 + 1), build(d - 1, s * 2 + 2))
    }
}
fn simplify(own e: Expr) -> Expr {
    match e {
        Lit(n) => Expr.Lit(n)
        Var(x) => Expr.Var(x)
        Add(a, b) => {
            let sa = simplify(own a)
            let sb = simplify(own b)
            match sa {
                Lit(0) => sb
                _ => match sb {
                    Lit(0) => sa
                    _ => Expr.Add(sa, sb)
                }
            }
        }
        Mul(a, b) => {
            let sa = simplify(own a)
            let sb = simplify(own b)
            match sa {
                Lit(0) => Expr.Lit(0)
                Lit(1) => sb
                _ => match sb {
                    Lit(0) => Expr.Lit(0)
                    Lit(1) => sa
                    _ => Expr.Mul(sa, sb)
                }
            }
        }
    }
}
fn eval(e: Expr) -> Int {
    match e {
        Lit(n) => n
        Var(s) => s.len()
        Add(a, b) => (eval(a) + eval(b)) % 1000003
        Mul(a, b) => (eval(a) * eval(b)) % 1000003
    }
}
pub fn main() !io {
    let e = build(7, 3)
    let orig = e
    let s1 = simplify(own e)
    let s2 = simplify(own build(7, 4))
    print("{eval(orig)} {eval(s1)} {eval(s2)}")
}
"#;
    let text = sir(src);
    let sm = fn_sir(&text, "simplify");
    assert!(sm.contains("reuse v"), "expected reuse in simplify:\n{sm}");
    assert!(sm.contains("drop_cell v"), "expected drop_cell on non-reusing branches in simplify:\n{sm}");
    let out = check_all(src);
    assert!(!out.is_empty());
}

#[test]
fn rb_tree_unique_and_persistent() {
    let src = r#"
enum Color { Red, Black }
enum RbTree {
    Leaf
    Node(Color, RbTree, Int, Int, RbTree)
}
fn is_red(t: RbTree) -> Bool {
    match t {
        Node(Red, _, _, _, _) => true
        Leaf | Node(Black, _, _, _, _) => false
    }
}
fn balance_left(own l: RbTree, k: Int, v: Int, own r: RbTree) -> RbTree {
    match l {
        Node(_, Node(Red, lx, kx, vx, rx), ky, vy, ry) => {
            RbTree.Node(Color.Red, RbTree.Node(Color.Black, lx, kx, vx, rx), ky, vy, RbTree.Node(Color.Black, ry, k, v, r))
        }
        Node(_, ly, ky, vy, Node(Red, lx, kx, vx, rx)) => {
            RbTree.Node(Color.Red, RbTree.Node(Color.Black, ly, ky, vy, lx), kx, vx, RbTree.Node(Color.Black, rx, k, v, r))
        }
        Node(_, lx, kx, vx, rx) => {
            RbTree.Node(Color.Black, RbTree.Node(Color.Red, lx, kx, vx, rx), k, v, r)
        }
        Leaf => RbTree.Node(Color.Black, RbTree.Leaf, k, v, r)
    }
}
fn balance_right(own l: RbTree, k: Int, v: Int, own r: RbTree) -> RbTree {
    match r {
        Node(_, Node(Red, lx, kx, vx, rx), ky, vy, ry) => {
            RbTree.Node(Color.Red, RbTree.Node(Color.Black, l, k, v, lx), kx, vx, RbTree.Node(Color.Black, rx, ky, vy, ry))
        }
        Node(_, lx, kx, vx, Node(Red, ly, ky, vy, ry)) => {
            RbTree.Node(Color.Red, RbTree.Node(Color.Black, l, k, v, lx), kx, vx, RbTree.Node(Color.Black, ly, ky, vy, ry))
        }
        Node(_, lx, kx, vx, rx) => {
            RbTree.Node(Color.Black, l, k, v, RbTree.Node(Color.Red, lx, kx, vx, rx))
        }
        Leaf => RbTree.Node(Color.Black, l, k, v, RbTree.Leaf)
    }
}
fn ins(own t: RbTree, k: Int, v: Int) -> RbTree {
    match t {
        Leaf => RbTree.Node(Color.Red, RbTree.Leaf, k, v, RbTree.Leaf)
        Node(Red, l, kx, vx, r) => {
            if k < kx { RbTree.Node(Color.Red, ins(own l, k, v), kx, vx, r) }
            else if k > kx { RbTree.Node(Color.Red, l, kx, vx, ins(own r, k, v)) }
            else { RbTree.Node(Color.Red, l, k, v, r) }
        }
        Node(Black, l, kx, vx, r) => {
            if k < kx {
                if is_red(l) { balance_left(own ins(own l, k, v), kx, vx, own r) }
                else { RbTree.Node(Color.Black, ins(own l, k, v), kx, vx, r) }
            } else if k > kx {
                if is_red(r) { balance_right(own l, kx, vx, own ins(own r, k, v)) }
                else { RbTree.Node(Color.Black, l, kx, vx, ins(own r, k, v)) }
            } else {
                RbTree.Node(Color.Black, l, k, v, r)
            }
        }
    }
}
fn set_black(own t: RbTree) -> RbTree {
    match t {
        Node(_, l, k, v, r) => RbTree.Node(Color.Black, l, k, v, r)
        Leaf => RbTree.Leaf
    }
}
fn insert(own t: RbTree, k: Int, v: Int) -> RbTree {
    if is_red(t) { set_black(own ins(own t, k, v)) } else { ins(own t, k, v) }
}
fn fold_sum(t: RbTree) -> Int {
    match t {
        Leaf => 0
        Node(_, l, _, v, r) => fold_sum(l) + v + fold_sum(r)
    }
}
pub fn main() !io {
    var t = RbTree.Leaf
    var snaps: List[RbTree] = []
    for i in 0..400 {
        t = insert(own t, (i * 37) % 400, i)
        if i == 99 or i == 199 {
            snaps.push(t)
        }
    }
    print("{fold_sum(snaps[0])} {fold_sum(snaps[1])} {fold_sum(t)}")
}
"#;
    let text = sir(src);
    let bl = fn_sir(&text, "balance_left");
    let br = fn_sir(&text, "balance_right");
    let sb = fn_sir(&text, "set_black");
    let inf = fn_sir(&text, "ins");
    assert!(bl.contains("reuse v"), "expected reuse in balance_left:\n{bl}");
    assert!(br.contains("reuse v"), "expected reuse in balance_right:\n{br}");
    assert!(sb.contains("reuse v"), "expected reuse in set_black:\n{sb}");
    assert!(inf.contains("reuse v"), "expected reuse in ins:\n{inf}");
    let out = check_all(src);
    assert_eq!(out, "4950 19900 79800\n");
}

#[test]
fn drop_specialization_and_wildcard_heap_fields() {
    let src = r#"
enum Pair {
    Two(Str, Str)
    Lists(List[Int], List[Int])
}
fn first_str(own p: Pair) -> Str {
    match p {
        Two(a, _) => a
        Lists(_, _) => "none"
    }
}
fn replace_second(own p: Pair, s: Str) -> Pair {
    match p {
        Two(a, _) => Pair.Two(a, s)
        Lists(xs, ys) => Pair.Lists(xs, ys)
    }
}
pub fn main() !io {
    let p1 = Pair.Two("hello" + "!", "discard" + "_me")
    let a = first_str(own p1)
    let p2 = Pair.Two("shared" + "1", "shared" + "2")
    let p2_copy = p2
    let b = first_str(own p2)
    let p3 = Pair.Two("keep" + "1", "drop" + "2")
    let p4 = replace_second(own p3, "fresh" + "3")
    let p5 = Pair.Two("skeep" + "1", "sdrop" + "2")
    let p5_copy = p5
    let p6 = replace_second(own p5, "sfresh" + "3")
    print("{a} {b} {first_str(own p2_copy)} {first_str(own p4)} {first_str(own p5_copy)} {first_str(own p6)}")
}
"#;
    let text = sir(src);
    let fs = fn_sir(&text, "first_str");
    let rs = fn_sir(&text, "replace_second");
    assert!(fs.contains("take_variant_field") && fs.contains("drop_cell v"), "expected drop specialization in first_str:\n{fs}");
    assert!(rs.contains("take_variant_field") && rs.contains("reuse v"), "expected reuse in replace_second:\n{rs}");
    let out = check_all(src);
    assert_eq!(out, "hello! shared1 shared1 keep1 skeep1 skeep1\n");
}

#[test]
fn opt_res_and_loop_safety() {
    let src = r#"
fn map_opt(own o: Opt[Str]) -> Opt[Str] {
    match o {
        some(s) => some("{s}!")
        none => none
    }
}
fn map_res(own r: Res[Str, Str]) -> Res[Str, Str] {
    match r {
        ok(s) => ok("{s}+")
        err(e) => err("{e}-")
    }
}
enum Box { One(Str) }
fn loop_in_arm(own b: Box, n: Int) -> List[Box] {
    match b {
        One(s) => {
            var out: List[Box] = []
            for i in 0..n {
                out.push(Box.One("{s}{i}"))
            }
            out
        }
    }
}
pub fn main() !io {
    let o = map_opt(own some("hi" + ""))
    let r = map_res(own ok("ok" + ""))
    let bs = loop_in_arm(own Box.One("b" + ""), 5)
    let last = match bs[4] { One(s) => s }
    print("{o.unwrap_or(\"\")} {r.unwrap_or(\"\")} {bs.len()} {last}")
}
"#;
    let text = sir(src);
    let mo = fn_sir(&text, "map_opt");
    let mr = fn_sir(&text, "map_res");
    assert!(mo.contains("reuse v"), "expected reuse in map_opt:\n{mo}");
    assert!(mr.contains("reuse v"), "expected reuse in map_res:\n{mr}");
    let out = check_all(src);
    assert_eq!(out, "hi! ok+ 5 b4\n");
}

#[test]
fn thread_shared_enum_reuse_is_safe() {
    let src = r#"
use std.task
enum Tree {
    Leaf(Str)
    Node(Tree, Tree)
}
fn rewrite(own t: Tree, suf: Str) -> Tree {
    match t {
        Leaf(s) => Tree.Leaf("{s}{suf}")
        Node(l, r) => Tree.Node(rewrite(own l, suf), rewrite(own r, suf))
    }
}
fn count_chars(t: Tree) -> Int {
    match t {
        Leaf(s) => s.len()
        Node(l, r) => count_chars(l) + count_chars(r)
    }
}
pub fn main() !io !async {
    let base = Tree.Node(Tree.Leaf("aa"), Tree.Node(Tree.Leaf("bbb"), Tree.Leaf("cccc")))
    let tot = task.scope(|s| {
        let a = s.spawn(|| {
            let t = base
            count_chars(rewrite(own t, "1"))
        })
        let b = s.spawn(|| {
            let t = base
            count_chars(rewrite(own t, "22"))
        })
        a.join() + b.join()
    })
    print("{tot} {count_chars(base)}")
}
"#;
    let out = check_all(src);
    assert_eq!(out, "27 9\n");
}

#[test]
fn noalloc_still_rejects_unproved_reuse() {
    let src = r#"
enum Box { One(Int) }
fn bump(own b: Box) -> Box !noalloc {
    match b {
        One(x) => Box.One(x + 1)
    }
}
pub fn main() !io {
    let b = bump(own Box.One(41))
    match b { One(x) => print("{x}") }
}
"#;
    let dir = common::program("t.sq", src);
    let o = common::siq_in(&dir, &["check", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_ne!(o.status, 0, "expected !noalloc error on unproved IReuse, got:\n{}{}", o.stdout, o.stderr);
}

#[test]
fn sir_verifier_and_reuse_leak_mutant_caught() {
    let src = r#"
enum State {
    Two(Int, Int)
    One(Int)
}
fn step(own s: State, k: Int) -> State {
    match s {
        Two(a, b) => {
            if k > 0 { State.Two(a + k, b) } else { State.One(a + b) }
        }
        One(x) => State.Two(x, 1)
    }
}
pub fn main() !io {
    let s = step(own State.Two(1, 2), 0)
    match s {
        Two(a, b) => print("{a} {b}")
        One(x) => print("{x}")
    }
}
"#;
    let dir = common::program("t.sq", src);
    let v = common::siq_in(&dir, &["sir", "t.sq", "--verify"]);
    assert_eq!((v.status, v.stdout.trim()), (0, "ok"), "{}", v.stderr);
    let m = common::siq_in(&dir, &["sir", "t.sq", "--verify-mutants"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(m.status, 0, "{}{}", m.stdout, m.stderr);
    assert!(!m.stdout.contains("MISSED"), "verifier missed a mutant:\n{}", m.stdout);
    assert!(m.stdout.contains("caught rc-reuse-leak"), "expected rc-reuse-leak mutant to be caught:\n{}", m.stdout);
}
