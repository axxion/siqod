//! A closure that captured a value that is not `Send` does not go to another task (`E0466`), also when a function returned it,
//! a function takes it, a field or a list keeps it, or a branch chose it.

mod common;

const HEAD: &str = "use std.task\nfn mk() -> || -> Int {\n    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }\n    unsafe { p.write(7) }\n    || unsafe { p.read() }\n}\nfn clean() -> || -> Int {\n    || 1\n}\n";

fn spawned(setup: &str, spawn: &str) -> String {
    format!("{HEAD}fn main() {{\n{setup}    task.scope(|s| {{\n        print({spawn}.join())\n    }})\n}}\n")
}

fn refused(name: &str, src: &str) {
    let found = common::codes(src);
    assert!(found.iter().any(|c| c == "E0466"), "{name}: {found:?}\n{src}");
}

#[test]
fn a_closure_that_is_not_send_is_followed_through_values_and_functions() {
    refused("returned", &spawned("    let f = mk()\n", "s.spawn(f)"));
    refused("returned, as it is", &spawned("", "s.spawn(mk())"));
    refused("returned, then captured", &spawned("    let f = mk()\n", "s.spawn(|| f())"));
    refused("in a field", &format!("struct K {{\n    f: || -> Int\n}}\n{}", spawned("    let k = K { f: mk() }\n", "s.spawn(|| (k.f)())")));
    refused("assigned to a field", &format!("struct K {{\n    f: || -> Int\n}}\n{}", spawned("    var k = K { f: clean() }\n    k.f = mk()\n", "s.spawn(k.f)")));
    refused("pushed into a list", &spawned("    var fs: List[|| -> Int] = []\n    fs.push(mk())\n", "s.spawn(fs[0])"));
    refused("chosen by if", &spawned("    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }\n    let f = if true {\n        || unsafe { p.read() }\n    } else {\n        || 1\n    }\n", "s.spawn(f)"));
    refused("from a block", &spawned("    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }\n    let f = {\n        || unsafe { p.read() }\n    }\n", "s.spawn(f)"));
    refused("dirty in one branch, clean in a later one", &spawned("    var f = clean()\n    let a = true\n    if a {\n        f = mk()\n    }\n    if a {\n        f = clean()\n    }\n", "s.spawn(f)"));
    refused("passed to a function that spawns it", &format!("{HEAD}fn go(f: || -> Int) {{\n    task.scope(|s| {{\n        print(s.spawn(f).join())\n    }})\n}}\nfn main() {{\n    go(mk())\n}}\n"));
    refused("passed to a function that captures it in a task", &format!("fn go(s: task.Scope, f: || -> Int) -> Int {{\n    s.spawn(|| f() + 1).join()\n}}\n{}", spawned("    let d = mk()\n", "s.spawn(|| go(s, d))")));
    let go = "fn go(f: || -> Int) {\n    task.scope(|s| {\n        print(s.spawn(f).join())\n    })\n}\n";
    refused("written at a call of a function that spawns it", &format!("{HEAD}{go}fn main() {{\n    let p: Ptr[Int] = unsafe {{ Ptr.alloc(1) }}\n    go(|| unsafe {{ p.read() }})\n}}\n"));
    let k = "struct K {\n    n: Int\n}\nimpl K {\n    fn go(self, s: task.Scope, f: || -> Int) -> Int {\n        s.spawn(|| f() + self.n).join()\n    }\n}\n";
    refused("written at a call of a method that captures it in a task", &format!("{HEAD}{k}{}", spawned("    let p: Ptr[Int] = unsafe { Ptr.alloc(1) }\n    let k = K { n: 1 }\n", "s.spawn(|| k.go(s, || unsafe { p.read() }))")));
}

/// What stays on its task, and what is made clean again, is accepted.
#[test]
fn a_closure_that_is_not_send_is_used_on_its_own_task() {
    let src = format!("{HEAD}fn go(f: || -> Int) -> Int {{\n    task.scope(|s| s.spawn(f).join())\n}}\nfn here(f: || -> Int) -> Int {{\n    f()\n}}\nfn main() {{\n    var f = mk()\n    print(here(f))\n    f = clean()\n    print(go(f))\n    let d = mk()\n    let n = here(d)\n    let l = [n, 2]\n    task.scope(|s| {{\n        print(s.spawn(|| n + l.len()).join())\n        print(s.spawn(clean()).join())\n    }})\n    var h = mk()\n    print(h())\n    if true {{\n        h = clean()\n        print(go(h))\n    }}\n}}\n");
    assert_eq!(common::interp(&src), Ok("7\n1\n9\n1\n7\n1\n".to_string()));
}

/// What a branch that never comes back put into a local is not seen after it.
#[test]
fn a_branch_that_does_not_come_back_leaves_nothing_behind() {
    let src = format!("{HEAD}fn go(f: || -> Int) -> Int {{\n    task.scope(|s| s.spawn(f).join())\n}}\nfn main() {{\n    var f = clean()\n    for i in 0..2 {{\n        if i == 0 {{\n            f = mk()\n            print(f())\n            f = clean()\n            continue\n        }}\n        print(go(f))\n    }}\n    var g = clean()\n    if false {{\n        g = mk()\n        panic(\"stop\")\n    }}\n    print(go(g))\n}}\n");
    assert_eq!(common::interp(&src), Ok("7\n1\n1\n".to_string()));
    refused("kept by a break", &format!("{HEAD}fn main() {{\n    var f = clean()\n    loop {{\n        if true {{\n            f = mk()\n            break\n        }}\n    }}\n    task.scope(|s| {{\n        print(s.spawn(f).join())\n    }})\n}}\n"));
}

/// A closure that captures `self` alone.
#[test]
fn a_closure_that_captures_self_is_followed() {
    refused("a method returns a closure over self", "use std.task\nstruct K {\n    p: Ptr[Int]\n}\nimpl K {\n    fn reader(self) -> || -> Int {\n        || unsafe { self.p.read() }\n    }\n}\nfn main() {\n    let f = K { p: unsafe { Ptr.alloc(1) } }.reader()\n    task.scope(|s| {\n        print(s.spawn(f).join())\n    })\n}\n");
}

/// What a closure over a pointer gives back is judged by its own type: an `Opt[Int]` holds no closure, and an `Opt` or a struct with one in it does.
#[test]
fn a_generic_type_holds_a_closure_when_its_argument_does() {
    let ask = "fn ask[T](f: || -> T) -> T {\n    f()\n}\nstruct Cell[T] {\n    v: T\n}\n";
    let src = format!("{HEAD}{ask}fn main() {{\n    let p: Ptr[Int] = unsafe {{ Ptr.alloc(1) }}\n    unsafe {{ p.write(7) }}\n    let a = ask(|| some(unsafe {{ p.read() }}))\n    let b = ask(|| Cell {{ v: unsafe {{ p.read() }} }})\n    task.scope(|s| {{\n        print(s.spawn(|| a.unwrap_or(0) + b.v).join())\n    }})\n}}\n");
    assert_eq!(common::interp(&src), Ok("14\n".to_string()));
    refused("in an option", &spawned("    let f = some(mk())\n", "s.spawn(|| (f.unwrap_or(clean()))())"));
    refused("in a generic struct", &spawned("    let c = Cell { v: mk() }\n", "s.spawn(|| (c.v)())").replacen(HEAD, &format!("{HEAD}{ask}"), 1));
    refused("in an option in a generic struct", &spawned("    let c = Cell { v: some(mk()) }\n", "s.spawn(|| (c.v.unwrap_or(clean()))())").replacen(HEAD, &format!("{HEAD}{ask}"), 1));
}
