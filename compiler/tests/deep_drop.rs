//! Dropping a value of any depth takes a bounded stack (`rc.cyclic`): long chains through `Shared`, recursive enums, lists
//! of lists and closures of closures, on the main task, a started task and threads of their own, checked with
//! `--check-leaks`. The interpreter runs the same program on short chains.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

/// `{N}` is the length of the chains. Every chain is read after it is built, so that none is optimized away.
const PROGRAM: &str = r#"
use std.task

struct Node { next: Opt[Shared[Node]] }
struct Named { next: Opt[Shared[Named]], name: Str }
enum E {
    Nil
    More(Shared[E])
}
enum L {
    End
    Cons(Int, L)
}
enum Tree {
    Leaf
    Fork(Tree, Str, Tree)
}
struct N { kids: List[N] }

fn wrap(f: || -> Int) -> (|| -> Int) {
    || f() + 1
}

fn chains(n: Int) -> Int {
    var seen = 0
    var a: Opt[Shared[Node]] = none
    var b: Opt[Shared[Named]] = none
    for i in 0..n {
        a = some(Shared.new(Node { next: a }))
        b = some(Shared.new(Named { next: b, name: "n{i}" }))
    }
    if a.is_some() and b.is_some() {
        seen += 1
    }
    a = none
    b = none
    var e = E.Nil
    var l = L.End
    var left = Tree.Leaf
    var right = Tree.Leaf
    var deep = N { kids: [] }
    var fs: List[|| -> Int] = [|| 0]
    for i in 0..n {
        e = E.More(Shared.new(e))
        l = L.Cons(i, l)
        left = Tree.Fork(left, "a{i}", Tree.Leaf)
        right = Tree.Fork(Tree.Leaf, "b{i}", right)
        deep = N { kids: [deep] }
        fs[0] = wrap(fs[0])
    }
    match e {
        E.More(_) => seen += 1
        E.Nil => {}
    }
    match l {
        L.Cons(i, _) => seen += if i == n - 1 { 1 } else { 0 }
        L.End => {}
    }
    match left {
        Tree.Fork(_, _, _) => seen += 1
        Tree.Leaf => {}
    }
    match right {
        Tree.Fork(_, _, _) => seen += 1
        Tree.Leaf => {}
    }
    seen + deep.kids.len() + fs.len()
}

/// The half of a chain that another name still holds survives the drop of its head.
fn shared_tail(n: Int) -> Int {
    var head: Opt[Shared[Named]] = none
    var keep: Opt[Shared[Named]] = none
    for i in 0..n {
        head = some(Shared.new(Named { next: head, name: "n{i}" }))
        if i == n / 2 {
            keep = head
        }
    }
    head = none
    var count = 0
    var cur = keep
    while cur.is_some() {
        cur = cur.unwrap().read(|x| x.next)
        count += 1
    }
    count + if head.is_some() { 1 } else { 0 }
}

fn main() !io !async {
    let n = {N}
    print("main {chains(n)} {shared_tail(n)}")
    task.scope(|s| {
        let t = s.spawn(|| chains(n))
        print("task {t.join()}")
    })
    let a = task.spawn_thread(|| chains(n))
    let b = task.spawn_thread(|| chains(n))
    let c = task.spawn_thread(|| chains(n))
    let d = task.spawn_thread(|| chains(n))
    print("threads {a.join()} {b.join()} {c.join()} {d.join()}")
}
"#;

fn expected(n: usize) -> String {
    format!("main 7 {}\ntask 7\nthreads 7 7 7 7\n", n / 2 + 1)
}

#[test]
fn a_million_links_drop_on_a_bounded_stack() {
    let src = PROGRAM.replace("{N}", "1000000");
    let exe = common::build_exe("t", &src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
    assert_eq!(o.status.code(), Some(0), "native failed:\n{out}{err}");
    assert_eq!(out, expected(1_000_000), "{err}");
}

#[test]
fn the_interpreter_agrees_on_short_chains() {
    let src = PROGRAM.replace("{N}", "1000");
    assert_eq!(common::interp(&src).as_deref(), Ok(expected(1000).as_str()));
}

/// Handing a value to a thread marks it shared with a walk of its own (`emit_share`), bounded like the drop: deep chains captured by a
/// thread, with values that have several owners and a list wide enough to make the work list grow.
const HANDED: &str = r#"
use std.task

struct Node { next: Opt[Shared[Node]] }
enum E {
    Nil
    More(Shared[E])
}
enum L {
    End
    Cons(Int, L)
}
enum Tree {
    Leaf
    Fork(Tree, Str, Tree)
}
struct N { kids: List[N] }

fn wrap(f: || -> Int) -> (|| -> Int) {
    || f() + 1
}

fn len(l: L) -> Int {
    var c = l
    var n = 0
    loop {
        match c {
            L.End => break
            L.Cons(_, t) => {
                n += 1
                c = t
            }
        }
    }
    n
}

fn handed(n: Int) -> Int {
    var a: Opt[Shared[Node]] = none
    var e = E.Nil
    var l = L.End
    var left = Tree.Leaf
    var right = Tree.Leaf
    var deep = N { kids: [] }
    var f: || -> Int = || 0
    for i in 0..n {
        a = some(Shared.new(Node { next: a }))
        e = E.More(Shared.new(e))
        l = L.Cons(i, l)
        left = Tree.Fork(left, "a{i}", Tree.Leaf)
        right = Tree.Fork(Tree.Leaf, "b{i}", right)
        deep = N { kids: [deep] }
        f = wrap(f)
    }
    let kept = l
    let twice = Tree.Fork(left, "x", left)
    var many: List[L] = []
    for i in 0..1000 {
        many.push(L.Cons(i, kept))
    }
    let job = task.spawn_thread(|| {
        let _g = f
        var seen = len(l) + deep.kids.len() + many.len()
        if a.is_some() {
            seen += 1
        }
        match e {
            E.More(_) => seen += 1
            E.Nil => {}
        }
        match twice {
            Tree.Fork(_, s, _) => seen += s.len()
            Tree.Leaf => {}
        }
        match right {
            Tree.Fork(_, _, _) => seen += 1
            Tree.Leaf => {}
        }
        seen
    })
    job.join() + len(kept)
}

fn main() !io !async {
    let n = {N}
    print(handed(n))
    let job = task.spawn_thread(|| handed(n))
    print(job.join())
}
"#;

#[test]
fn a_deep_value_is_handed_to_a_thread_on_a_bounded_stack() {
    // `len(l)` and `len(kept)`, 1000 elements of `many`, one `kids`, and 1 + 1 + 1 + 1 for the matches.
    let expected = |n: usize| format!("{0}\n{0}\n", 2 * n + 1005);
    let n = 1_000_000;
    let exe = common::build_exe("t", &HANDED.replace("{N}", &n.to_string()), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let (out, err) = (common::text(&o.stdout), common::text(&o.stderr));
    assert_eq!(o.status.code(), Some(0), "native failed:\n{out}{err}");
    assert_eq!(out, expected(n), "{err}");
}

/// The derived `eq`, `cmp`, `hash` and `show` of a chain whose link is the last field of its variant go on with it in a loop.
const COMPARED: &str = r#"
@derive(Eq, Ord, Hash, Show)
enum L {
    End
    Cons(Int, L)
}

fn build(n: Int, last: Int) -> L {
    var l = L.Cons(last, L.End)
    for i in 0..n {
        l = L.Cons(i, l)
    }
    l
}

fn main() {
    let a = build({N}, 1)
    let b = build({N}, 2)
    print("{a == b} {a == build({N}, 1)} {a.cmp(b)} {b.cmp(a)} {a.cmp(a)}")
    print("{a.hash() == build({N}, 1).hash()} {a.hash() == b.hash()} {"{a}".len() > {N}}")
    print(build(2, 7))
}
"#;

#[test]
fn a_million_links_compare_hash_and_show_on_a_bounded_stack() {
    let want = "false true Less Greater Equal\ntrue false true\nCons(1, Cons(0, Cons(7, End)))\n";
    let exe = common::build_exe("t", &COMPARED.replace("{N}", "1000000"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!((o.status.code(), common::text(&o.stdout).as_str()), (Some(0), want), "{}", common::text(&o.stderr));
    assert_eq!(common::interp(&COMPARED.replace("{N}", "1000")).as_deref(), Ok(want));
}
