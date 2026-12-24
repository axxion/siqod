//! Dropping a value of any depth takes a bounded stack (`rc.cyclic`): long chains through `Shared`, recursive enums, lists
//! of lists and closures of closures, on the main task, a started task and threads of their own, checked with
//! `--check-leaks`. The interpreter runs the same program on short chains.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]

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
