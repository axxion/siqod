//! A `task.Scope`, a `task.FailScope` and the handles of their tasks stay in their `task.scope` (`E0540`): every route that the check
//! sees is refused, what is legitimate is accepted, and what the check cannot see traps with a message that says so, on the interpreter and
//! natively. The job limit of 64 is the same on the interpreter and natively.

mod common;

use std::process::Command;

const HEAD: &str = "use std.task\n";

fn refused(name: &str, body: &str) {
    let src = format!("{HEAD}{body}");
    let found = common::codes(&src);
    assert!(found.iter().any(|c| c == "E0540"), "{name}: {found:?}\n{src}");
}

fn accepted(name: &str, body: &str, out: &str) {
    let src = format!("{HEAD}{body}");
    assert_eq!(common::interp(&src).map_err(|e| format!("{name}: {e}")), Ok(out.to_string()), "{name}");
}

/// Each way out of the scope.
#[test]
fn what_belongs_to_a_scope_cannot_leave_it() {
    let get = "fn main() {\n    let s = task.scope(|s| s)\n    print(s.spawn(|| 42).join())\n}\n";
    refused("the scope is the result", get);
    refused("returned by a function", "fn get() -> task.Scope {\n    task.scope(|s| s)\n}\nfn main() {\n    print(get().spawn(|| 42).join())\n}\n");
    refused("a handle is the result", "fn main() {\n    let h = task.scope(|s| s.spawn(|| 42))\n    print(h.join())\n}\n");
    refused("return in the body", "fn main() {\n    let h = task.scope(|s| {\n        return s.spawn(|| 42)\n    })\n    print(h.join())\n}\n");
    refused("supervised", "fn main() {\n    let h = task.supervise(|s| s.spawn(|| 42))\n    print(h.join())\n}\n");
    refused("fail-fast handle", "fn main() {\n    let r: Res[task.FailHandle[Int], Str] = task.scope_fail_fast(|s| s.spawn(|| -> Res[Int, Str] { ok(1) }))\n    print(r.is_ok())\n}\n");
    refused("fail-fast scope", "fn main() {\n    let r: Res[task.FailScope[Str], Str] = task.scope_fail_fast(|s| s)\n    print(r.is_ok())\n}\n");
    refused("in a struct", "struct Keep {\n    s: task.Scope\n}\nfn main() {\n    let k = task.scope(|s| Keep { s: s })\n    print(k.s.spawn(|| 1).join())\n}\n");
    refused("in a list", "fn main() {\n    let l = task.scope(|s| [s])\n    print(l.len())\n}\n");
    refused("in a tuple in an option", "fn main() {\n    let l = task.scope(|s| some((1, s)))\n    print(l.is_some())\n}\n");
    refused("through a generic function", "fn id[T](x: T) -> T {\n    x\n}\nfn main() {\n    let s = task.scope(|s| id(s))\n    print(s.spawn(|| 1).join())\n}\n");
    refused("assigned outside", "fn main() {\n    var k: Opt[task.Scope] = none\n    task.scope(|s| {\n        k = some(s)\n    })\n    print(k.is_some())\n}\n");
    refused("a handle assigned outside", "fn main() {\n    var k: Opt[task.Handle[Int]] = none\n    task.scope(|s| {\n        k = some(s.spawn(|| 1))\n    })\n    print(k.unwrap().join())\n}\n");
    refused("pushed outside", "fn main() {\n    var hs: List[task.Handle[Int]] = []\n    task.scope(|s| {\n        hs.push(s.spawn(|| 1))\n    })\n    for h in hs {\n        print(h.join())\n    }\n}\n");
    refused("sent on an outer channel", "fn main() {\n    let ch: task.Channel[task.Scope] = task.channel()\n    task.scope(|s| {\n        ch.send(s)\n    })\n}\n");
    refused("kept in an outer Shared", "fn main() {\n    let cell: Shared[List[task.Handle[Int]]] = Shared.new([])\n    task.scope(|s| {\n        let h = s.spawn(|| 1)\n        cell.lock(|mut v| v.push(h))\n    })\n}\n");
    refused("a closure as the result", "fn main() {\n    let f = task.scope(|s| {\n        || s.spawn(|| 1).join()\n    })\n    print(f())\n}\n");
    refused("a closure bound first", "fn main() {\n    let f = task.scope(|s| {\n        let g = || s.spawn(|| 1).join()\n        g\n    })\n    print(f())\n}\n");
    refused("a closure stored outside", "fn main() {\n    var f: || -> () = || {}\n    task.scope(|s| {\n        f = || {\n            let _h = s.spawn(|| 1)\n        }\n    })\n    f()\n}\n");
    refused("task.start", "fn main() {\n    task.scope(|s| {\n        let _h = task.start(|| s.spawn(|| 1).join())\n    })\n}\n");
    refused("a task of an outer scope", "fn main() {\n    task.scope(|o| {\n        task.scope(|i| {\n            let _h = o.spawn(|| i.spawn(|| 1).join())\n        })\n    })\n}\n");
}

/// What stays inside is not touched.
#[test]
fn what_stays_in_the_scope_is_accepted() {
    accepted(
        "handles in a list, a function that takes the scope, siblings, nested scopes",
        "fn start_all(s: task.Scope, n: Int) -> List[task.Handle[Int]] {\n    var hs: List[task.Handle[Int]] = []\n    for i in 0..n {\n        hs.push(s.spawn(|| i))\n    }\n    hs\n}\nfn main() {\n    var total = 0\n    let out = task.scope(|s| {\n        for h in start_all(s, 4) {\n            total += h.join()\n        }\n        let parent = s.spawn(|| s.spawn(|| 10).join())\n        let outer = s.spawn(|| 100)\n        var more: List[task.Handle[Int]] = []\n        task.scope(|i| {\n            more.push(s.spawn(|| 1000))\n            more.push(outer)\n            total += i.spawn(|| 5).join()\n        })\n        for h in more {\n            total += h.join()\n        }\n        parent.join()\n    })\n    print(total + out)\n}\n",
        "1121\n",
    );
    accepted(
        "a scope whose value nothing reads may end with a spawn, nested too",
        "fn work() {\n    task.scope(|s| {\n        s.spawn(|| print(3))\n    })\n}\nfn main() {\n    task.scope(|o| {\n        task.scope(|i| {\n            i.spawn(|| print(1))\n        })\n        o.spawn(|| print(2))\n    })\n    if true {\n        task.scope(|s| s.spawn(|| print(4)))\n    }\n    work()\n}\n",
        "1\n2\n4\n3\n",
    );
    accepted(
        "task.start keeps its handle anywhere",
        "struct App {\n    job: task.Handle[Int]\n}\nfn main() {\n    let app = App { job: task.start(|| 7) }\n    let kept = task.scope(|_s| 3)\n    print(kept)\n    app.job.cancel()\n}\n",
        "3\n",
    );
}

/// What the check does not see (a wrapper taken as a value and called under another name) traps, and the message names the reason.
#[test]
fn a_closed_scope_traps_with_a_message_of_its_own() {
    let through_a_wrapper = "fn keep[T](body: |task.Scope| -> T) -> T {\n    task.scope(body)\n}\n";
    let cases = [
        ("spawn", format!("{through_a_wrapper}fn main() {{\n    let k = keep\n    let s = k(|s| s)\n    print(s.spawn(|| 42).join())\n}}\n"), "a task was spawned on a scope that has ended"),
        ("cancel", format!("{through_a_wrapper}fn main() {{\n    let k = keep\n    let s = k(|s| s)\n    s.cancel()\n    print(1)\n}}\n"), "a scope that has ended was used"),
        ("a closure", format!("{through_a_wrapper}fn main() {{\n    let k = keep\n    let f = k(|s| || s)\n    f().cancel()\n    print(1)\n}}\n"), "a scope that has ended was used"),
        ("join", format!("{through_a_wrapper}fn main() {{\n    let k = keep\n    let h = k(|s| s.spawn(|| 42))\n    print(h.join())\n}}\n"), "a task was joined after its scope ended"),
    ];
    for (name, body, want) in cases {
        let src = format!("{HEAD}{body}");
        let got = common::interp(&src).unwrap_err();
        assert!(got.contains(want), "{name} on the interpreter: {got}");
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        {
            let exe = common::build_exe(name, &src, &[]).unwrap();
            for threads in ["1", "4"] {
                let mut c = Command::new(&exe);
                c.env("SIQ_THREADS", threads);
                let o = common::run_limited(c, 60);
                assert_eq!(o.status, 101, "{name}: {}{}", o.stdout, o.stderr);
                assert!(o.stderr.contains(want), "{name} natively, {threads} threads: {}", o.stderr);
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

fn jobs(n: usize, join_first: bool) -> String {
    let free = if join_first { "    print(jobs[0].join())\n    let extra = task.spawn_thread(|| 1000)\n    print(extra.join())\n" } else { "" };
    let from = if join_first { 1 } else { 0 };
    format!("{HEAD}fn main() {{\n    var jobs: List[task.Thread[Int]] = []\n    for k in 0..{n} {{\n        jobs.push(task.spawn_thread(|| k))\n    }}\n{free}    var sum = 0\n    for j in {from}..jobs.len() {{\n        sum += jobs[j].join()\n    }}\n    print(sum)\n}}\n")
}

/// 64 jobs with untaken results are accepted and the 65th traps, with one message, on the interpreter and natively; taking a result frees its
/// place.
#[test]
fn the_interpreter_has_the_job_limit_of_a_native_program() {
    let cases = [("sixty_four", jobs(64, false), 0, "2016\n"), ("sixty_five", jobs(65, false), 101, ""), ("freed", jobs(64, true), 0, "0\n1000\n2016\n")];
    for (name, src, status, out) in cases {
        let dir = common::program("jobs.sq", &src);
        let o = common::siq_in(&dir, &["run", "jobs.sq"]);
        assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (status, out), "{name}: {}", o.stderr);
        if status != 0 {
            assert!(o.stderr.contains("too many threads: at most 64 run at once"), "{name}: {}", o.stderr);
        }
        let _ = std::fs::remove_dir_all(&dir);
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        {
            let exe = common::build_exe(name, &src, &[]).unwrap();
            let o = common::run_limited(Command::new(&exe), 60);
            assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str()), (status, out), "{name} natively: {}", o.stderr);
            if status != 0 {
                assert!(o.stderr.contains("too many threads: at most 64 run at once"), "{name} natively: {}", o.stderr);
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
    }
}

/// A closure that captured the scope leaves it through whatever holds it: a function of the library that collects
/// closures, a container, a pattern, a wrapper of the program.
#[test]
fn a_closure_over_the_scope_does_not_leave_in_a_value() {
    let fail = "s.failures()";
    refused("par_map of closures over the scope", "fn main() {\n    let fs = task.scope(|s| task.par_map([1], |_x| || s))\n    print(fs[0]().failures())\n}\n");
    refused("par_map of closures that use the scope", &format!("fn main() {{\n    let fs = task.scope(|s| task.par_map([1], |_x| || {fail}))\n    print(fs[0]())\n}}\n"));
    refused("a list map", &format!("fn main() {{\n    let fs = task.scope(|s| [1].map(|_x| || {fail}))\n    print(fs[0]())\n}}\n"));
    refused("bound then returned", &format!("fn main() {{\n    let f = task.scope(|s| {{\n        let fs = task.par_map([1], |_x| || {fail})\n        fs[0]\n    }})\n    print(f())\n}}\n"));
    refused("a closure captured by a closure", &format!("fn main() {{\n    let f = task.scope(|s| {{\n        let g = || {fail}\n        || g()\n    }})\n    print(f())\n}}\n"));
    refused("in a struct", &format!("struct K {{\n    f: || -> Int\n}}\nfn main() {{\n    let k = task.scope(|s| K {{ f: || {fail} }})\n    print((k.f)())\n}}\n"));
    refused("a local closure that is called", &format!("fn main() {{\n    let f = task.scope(|s| {{\n        let g = || {fail}\n        || g() + 1\n    }})\n    print(f())\n}}\n"));
    refused("a generic function of the program", &format!("fn id[T](x: T) -> T {{\n    x\n}}\nfn main() {{\n    let f = task.scope(|s| id(|| {fail}))\n    print(f())\n}}\n"));
    refused("a function that wraps the scope", "fn wrap(s: task.Scope) -> || -> Int {\n    || s.failures()\n}\nfn main() {\n    let f = task.scope(|s| wrap(s))\n    print(f())\n}\n");
    refused("a pattern", &format!("fn main() {{\n    let f = task.scope(|s| {{\n        match some(|| {fail}) {{\n            some(g) => g,\n            none => || 0,\n        }}\n    }})\n    print(f())\n}}\n"));
    refused("pushed into a list inside", &format!("fn main() {{\n    let fs = task.scope(|s| {{\n        var l: List[|| -> Int] = []\n        l.push(|| {fail})\n        l\n    }})\n    print(fs[0]())\n}}\n"));
    refused("pushed outside", &format!("fn main() {{\n    var l: List[|| -> Int] = []\n    task.scope(|s| {{\n        l.push(|| {fail})\n    }})\n    print(l[0]())\n}}\n"));
    refused("the value of a loop", &format!("fn main() {{\n    let f = task.scope(|s| {{\n        loop {{\n            break || {fail}\n        }}\n    }})\n    print(f())\n}}\n"));
    refused("kept in a Shared inside", &format!("fn main() {{\n    let c = task.scope(|s| {{\n        let cell: Shared[List[|| -> Int]] = Shared.new([])\n        cell.lock(|mut v| v.push(|| {fail}))\n        cell\n    }})\n    print(c.get().len())\n}}\n"));
}

/// The result has a type that could hold a handle, and the value holds none.
#[test]
fn a_result_that_holds_nothing_of_the_scope_is_accepted() {
    accepted("a handle of task.start", "fn main() {\n    let h = task.scope(|_s| task.start(|| 7))\n    print(h.join())\n}\n", "7\n");
    accepted("a typed none", "fn main() {\n    let o: Opt[task.Handle[Int]] = task.scope(|_s| none)\n    print(o.is_none())\n}\n", "true\n");
    accepted("an empty list", "fn main() {\n    let l: List[task.Handle[Int]] = task.scope(|_s| [])\n    print(l.len())\n}\n", "0\n");
    accepted(
        "free values in a tuple, a branch, a binding, a return",
        "fn pick(a: Bool) -> Opt[task.Handle[Int]] {\n    task.scope(|_s| {\n        if a {\n            return none\n        }\n        let h = task.start(|| 5)\n        some(h)\n    })\n}\nfn main() {\n    print(pick(true).is_none())\n    print(pick(false).unwrap().join())\n    let t: (List[task.Handle[Int]], Int) = task.scope(|_s| ([], 3))\n    print(t.1)\n}\n",
        "true\n5\n3\n",
    );
    accepted("a handle that was there before", "fn main() {\n    let h = task.start(|| 9)\n    let k = task.scope(|_s| h)\n    print(k.join())\n}\n", "9\n");
    accepted("results of closures over the scope", "fn main() {\n    let l = task.scope(|s| task.par_map([1, 2], |x| x + s.failures()))\n    print(l.len())\n}\n", "2\n");
}

/// The same holds for what goes into a variable outside, and for closures that make a handle of their own.
#[test]
fn what_is_free_of_the_scope_may_go_outside_it() {
    accepted(
        "assigned and pushed outside",
        "fn main() {\n    var k: Opt[task.Handle[Int]] = some(task.start(|| 0))\n    var hs: List[task.Handle[Int]] = []\n    task.scope(|_s| {\n        k = none\n        hs = []\n        k = some(task.start(|| 1))\n        hs.push(task.start(|| 2))\n    })\n    print(k.unwrap().join() + hs[0].join())\n}\n",
        "3\n",
    );
    accepted("a closure that starts a free task", "fn main() {\n    let f = task.scope(|_s| || task.start(|| 4))\n    print(f().join())\n}\n", "4\n");
}

/// The exemption lets nothing of the scope through.
#[test]
fn a_value_made_of_free_and_tied_parts_is_refused() {
    refused("a list with one spawned handle", "fn main() {\n    let l = task.scope(|s| [task.start(|| 1), s.spawn(|| 2)])\n    print(l.len())\n}\n");
    refused("one branch spawns", "fn main() {\n    let h = task.scope(|s| {\n        if true {\n            none\n        } else {\n            some(s.spawn(|| 1))\n        }\n    })\n    print(h.is_none())\n}\n");
    refused("a return before a free tail", "fn main() {\n    let h = task.scope(|s| {\n        if true {\n            return some(s.spawn(|| 1))\n        }\n        none\n    })\n    print(h.is_none())\n}\n");
    refused("`?` with a handle in the error", "fn run() -> Res[Int, task.Handle[Int]] {\n    task.scope(|s| {\n        let r: Res[Int, task.Handle[Int]] = err(s.spawn(|| 1))\n        let v = r?\n        ok(v)\n    })\n}\nfn main() {\n    print(run().is_ok())\n}\n");
    refused("a body that is not written there", "fn keep(body: |task.Scope| -> Opt[task.Handle[Int]]) -> Opt[task.Handle[Int]] {\n    task.scope(body)\n}\nfn main() {\n    print(keep(|_s| none).is_none())\n}\n");
    refused("a nested scope gives an outer handle away", "fn main() {\n    let h = task.scope(|o| {\n        let a = o.spawn(|| 1)\n        task.scope(|_i| a)\n    })\n    print(h.join())\n}\n");
    refused("a handle of task.start over a closure over the scope", "fn main() {\n    let h = task.scope(|s| {\n        let fs = [|| s.failures()]\n        task.start(|| fs[0]())\n    })\n    print(h.join())\n}\n");
}

/// A function that only borrows what is outside can still store into it: a `Shared`, a struct that holds one, a closure it
/// gives back.
#[test]
fn what_a_helper_can_keep_cannot_leave_it_either() {
    refused("stored by a helper", "fn store(c: Shared[Opt[task.Handle[Int]]], h: task.Handle[Int]) {\n    c.set(some(h))\n}\nfn main() {\n    let cell: Shared[Opt[task.Handle[Int]]] = Shared.new(none)\n    task.scope(|s| {\n        let h = s.spawn(|| 1)\n        store(cell, h)\n    })\n    print(cell.get().unwrap().join())\n}\n");
    refused("stored by a method", "struct Keep {\n    slot: Shared[Opt[task.Handle[Int]]]\n}\nimpl Keep {\n    fn put(self, h: task.Handle[Int]) {\n        self.slot.set(some(h))\n    }\n}\nfn main() {\n    let b = Keep { slot: Shared.new(none) }\n    task.scope(|s| {\n        let h = s.spawn(|| 1)\n        b.put(h)\n    })\n    print(b.slot.get().unwrap().join())\n}\n");
    refused("wrapped in a closure by a helper", "fn wrap(h: task.Handle[Int]) -> (|| -> Int) {\n    || h.join()\n}\nfn main() {\n    let f = task.scope(|s| {\n        let h = s.spawn(|| 1)\n        wrap(h)\n    })\n    print(f())\n}\n");
    refused("in a tuple assignment", "fn main() {\n    var k: Opt[task.Handle[Int]] = none\n    var n = 0\n    task.scope(|s| {\n        (k, n) = (some(s.spawn(|| 1)), 1)\n    })\n    print(n)\n    print(k.is_some())\n}\n");
    refused("a handle of the inner scope out of it", "fn main() {\n    task.scope(|o| {\n        let h = o.spawn(|| 5)\n        let out = task.scope(|i| {\n            let g = i.spawn(|| 6)\n            g\n        })\n        print(out.join() + h.join())\n    })\n}\n");
}

#[test]
fn a_handle_of_the_outer_scope_passes_through_an_inner_one() {
    accepted(
        "the inner scope returns the outer handle",
        "fn main() {\n    let r = task.scope(|o| {\n        let h = o.spawn(|| 5)\n        let out = task.scope(|_i| {\n            h\n        })\n        out.join()\n    })\n    print(r)\n}\n",
        "5\n",
    );
    accepted(
        "a helper that is given a handle and something it cannot keep it in",
        "fn add(h: task.Handle[Int], c: Shared[Int]) {\n    c.set(h.join())\n}\nfn main() {\n    let c = Shared.new(0)\n    task.scope(|s| {\n        let h = s.spawn(|| 4)\n        add(h, c)\n    })\n    print(c.get())\n}\n",
        "4\n",
    );
}

#[test]
fn a_closure_from_outside_does_not_store_what_it_is_given() {
    let cell = "    let cell: Shared[Opt[task.Handle[Int]]] = Shared.new(none)\n    let put = |h: task.Handle[Int]| cell.set(some(h))\n";
    refused("called inside", &format!("fn main() {{\n{cell}    task.scope(|s| {{\n        put(s.spawn(|| 1))\n    }})\n    print(cell.get().is_some())\n}}\n"));
    refused("handed to a helper", &format!("fn give(f: |task.Handle[Int]| -> (), h: task.Handle[Int]) {{\n    f(h)\n}}\nfn main() {{\n{cell}    task.scope(|s| {{\n        give(put, s.spawn(|| 1))\n    }})\n    print(cell.get().is_some())\n}}\n"));
    accepted(
        "a helper given two handles, a struct with a counter and a callback",
        "fn both(a: task.Handle[Int], b: task.Handle[Int]) -> Int {\n    a.join() + b.join()\n}\nstruct App {\n    n: Shared[Int]\n    cb: || -> Int\n}\nimpl App {\n    fn run(self, s: task.Scope) -> Int {\n        s.spawn(|| 2).join()\n    }\n}\nfn main() {\n    let app = App { n: Shared.new(0), cb: || 1 }\n    task.scope(|o| {\n        let h = o.spawn(|| 3)\n        task.scope(|i| {\n            print(both(h, i.spawn(|| 4)))\n            print(app.run(i))\n        })\n    })\n}\n",
        "7\n2\n",
    );
}

/// What can be stored into is followed through names, values and closures, and every scope around a call counts, not only the innermost.
#[test]
fn a_handle_cannot_leave_through_another_name_or_a_kept_closure() {
    let cell = "    let cell: Shared[List[task.Handle[Int]]] = Shared.new([])\n";
    let keep = "|h: task.Handle[Int]| cell.lock(|mut v| v.push(h))";
    let k = "struct K {\n    f: |task.Handle[Int]| -> ()\n}\n";
    let in_scope = |body: &str| format!("    task.scope(|s| {{\n{body}    }})\n}}\n");
    refused("a closure in a field", &format!("{k}fn main() {{\n{cell}    let k = K {{ f: {keep} }}\n{}", in_scope("        (k.f)(s.spawn(|| 1))\n")));
    refused("a closure in a list", &format!("fn main() {{\n{cell}    let fs = [{keep}]\n{}", in_scope("        fs[0](s.spawn(|| 1))\n")));
    refused(
        "a closure made by a function, taken from a list",
        &format!("fn mk(c: Shared[List[task.Handle[Int]]]) -> |task.Handle[Int]| -> () {{\n    |h| c.lock(|mut v| v.push(h))\n}}\nfn main() {{\n{cell}    let ks = [mk(cell)]\n{}", in_scope("        for f in ks {\n            f(s.spawn(|| 1))\n        }\n")),
    );
    refused("another name for an outer Shared", &format!("fn main() {{\n{cell}{}", in_scope("        let c2 = cell\n        let h = s.spawn(|| 1)\n        c2.lock(|mut v| v.push(h))\n")));
    let two = |body: &str| format!("struct W {{\n    s: task.Scope\n}}\nfn main() {{\n    task.scope(|s| {{\n        task.scope(|t| {{\n            let h = t.spawn(|| 1)\n{body}        }})\n    }})\n}}\n");
    refused("another name for an outer scope", &two("            let s2 = s\n            s2.spawn(|| h.join())\n"));
    refused("an outer scope in a struct", &two("            let w = W { s: s }\n            w.s.spawn(|| h.join())\n"));
    refused("an outer scope bound by a match", &two("            match some(s) {\n                some(x) => {\n                    let _a = x.spawn(|| h.join())\n                }\n                none => {}\n            }\n"));
    refused("an outer scope given to a closure", &two("            let go = |x: task.Scope| {\n                let _a = x.spawn(|| h.join())\n            }\n            go(s)\n"));
    refused("an outer scope given by a closure", &two("            let g = || s\n            let _a = g().spawn(|| h.join())\n"));
    refused(
        "a task of the outermost scope given a handle of the middle one",
        "fn main() {\n    task.scope(|o| {\n        task.scope(|m| {\n            let h = m.spawn(|| 1)\n            task.scope(|_i| {\n                let _a = o.spawn(|| h.join())\n            })\n        })\n    })\n}\n",
    );
    accepted(
        "another name for a scope or a Shared of the same scope, a copy of an outer list",
        "fn main() {\n    let hits: Shared[Int] = Shared.new(0)\n    var outer: List[Int] = [1]\n    task.scope(|s| {\n        let cell: Shared[List[task.Handle[Int]]] = Shared.new([])\n        let s2 = s\n        let c2 = cell\n        let h = s2.spawn(|| 2)\n        c2.lock(|mut v| v.push(h))\n        let keep = |x: task.Handle[Int]| cell.lock(|mut v| v.push(x))\n        keep(s.spawn(|| 3))\n        var copy = outer\n        copy.push(h.join())\n        let total = hits\n        task.scope(|t| {\n            let a = t.spawn(|| 4)\n            total.set(a.join())\n        })\n        print(copy)\n    })\n    print(hits.get() + outer.len())\n}\n",
        "[1, 2]\n5\n",
    );
}

/// `task.start` and the scope functions are seen where they are called, so they are not values; a container made empty, or a function
/// given nothing of the scope, is not something of it until a handle is put in.
#[test]
fn a_function_value_hides_nothing_and_an_empty_value_is_free() {
    refused("task.start through a local", "fn main() {\n    let start = task.start\n    task.scope(|s| {\n        let _h = start(|| s.spawn(|| 1).join())\n    })\n}\n");
    refused("task.spawn_thread through a local", "fn main() {\n    let start = task.spawn_thread\n    task.scope(|s| {\n        let _h = start(|| s.failures())\n    })\n}\n");
    refused("task.scope through a local", "fn main() {\n    let open = task.scope\n    let s = open(|s| s)\n    print(s.spawn(|| 1).join())\n}\n");
    refused("an empty list filled and returned", "fn main() {\n    let l = task.scope(|s| {\n        var hs: List[task.Handle[Int]] = []\n        hs.push(s.spawn(|| 1))\n        hs\n    })\n    print(l.len())\n}\n");
    refused("an empty map filled and returned", "fn main() {\n    let m = task.scope(|s| {\n        var m: Map[Int, task.Handle[Int]] = Map.new()\n        let _p = m.insert(1, s.spawn(|| 1))\n        m\n    })\n    print(m.len())\n}\n");
    accepted(
        "empty constructors as the result",
        "fn empty() -> List[task.Handle[Int]] {\n    []\n}\nfn main() {\n    let m: Map[Str, task.Handle[Int]] = task.scope(|_s| Map.new())\n    let l: List[task.Handle[Int]] = task.scope(|_s| List.with_capacity(4))\n    let e = task.scope(|_s| empty())\n    print(m.len() + l.len() + e.len())\n}\n",
        "0\n",
    );
}

/// A function that takes a function can be given one that holds a handle, and a name with type arguments is the same function.
#[test]
fn a_taken_function_may_hold_a_handle_and_type_arguments_change_nothing() {
    let fs = "    let fs: Shared[List[|| -> Int]] = Shared.new([])\n";
    let keep = "|f: || -> Int| fs.lock(|mut v| v.push(f))";
    let run = |call: &str| format!("    task.scope(|s| {{\n        let h = s.spawn(|| 1)\n        {call}(|| h.join())\n    }})\n}}\n");
    refused("a closure kept by a closure", &format!("fn main() {{\n{fs}    let keep = {keep}\n{}", run("keep")));
    refused("the same in a field", &format!("struct K {{\n    f: |(|| -> Int)| -> ()\n}}\nfn main() {{\n{fs}    let k = K {{ f: {keep} }}\n{}", run("(k.f)")));
    refused("task.start with type arguments", "fn main() {\n    task.scope(|s| {\n        let _h = task.start[Int](|| s.spawn(|| 1).join())\n    })\n}\n");
    accepted("task.scope with type arguments", "fn main() {\n    let x = task.scope[Int](|s| {\n        s.spawn(|| 1).join()\n    })\n    print(x)\n}\n", "1\n");
}

const LOST: &str = "a task returned `err` and nobody joined it";

/// `body` run natively with one thread and four: (status, stdout, stderr) of each.
fn natively(name: &str, src: &str) -> Vec<(i32, String, String)> {
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe(&name.replace(|c: char| !c.is_ascii_alphanumeric(), "_"), src, &[]).unwrap();
        let out = ["1", "4"]
            .iter()
            .map(|threads| {
                let mut c = Command::new(&exe);
                c.env("SIQ_THREADS", threads);
                let o = common::run_limited(c, 60);
                (o.status, o.stdout.replace("\r\n", "\n"), o.stderr)
            })
            .collect();
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        out
    }
    #[cfg(not(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux")))))]
    {
        let _ = (name, src);
        Vec::new()
    }
}

/// An `err` nobody joined traps at the end of the scope by every route the static warning (`W0023`) does not see, and a joined or cancelled one,
/// or one of a scope whose body answers `err`, does not, on the interpreter and natively with one thread and four.
#[test]
fn an_err_nobody_joined_does_not_vanish_at_the_end_of_the_scope() {
    let head = "use std.task\nfn bad(n: Int) -> Res[Int, Str] {\n    if n > 0 {\n        err(\"boom\")\n    } else {\n        ok(n)\n    }\n}\nfn skip(h: task.Handle[Res[Int, Str]], take: Bool)!async {\n    if take {\n        let _r = h.join()\n    }\n}\nfn gen[T: Send](s: task.Scope, f: || -> T) {\n    let h = s.spawn(f)\n    let _k = h\n}\nstruct Keep {\n    h: task.Handle[Res[Int, Str]]\n}\n";
    let run = |body: &str| format!("{head}fn work() -> Res[Int, Str]!async!stdio {{\n    task.scope(|s| {{\n{body}\n        ok(1)\n    }})\n}}\nfn main() {{\n    print(work().is_ok())\n}}\n");
    let lost = [
        ("joined on one path only", "let h = s.spawn(|| bad(1))\nif false {\n    print(h.join().is_ok())\n}"),
        ("left early with ok", "let h = s.spawn(|| bad(1))\nif true {\n    return ok(0)\n}\nprint(h.join().is_ok())"),
        ("through a helper", "skip(s.spawn(|| bad(1)), false)"),
        ("in a struct field", "let _k = Keep { h: s.spawn(|| bad(1)) }"),
        ("a generic result type", "gen(s, || bad(1))"),
    ];
    let fine = [
        ("joined", "print(s.spawn(|| bad(1)).join().is_err())", "true\ntrue\n"),
        ("the body answers err after an early ?", "let a = s.spawn(|| bad(1))\nlet b = s.spawn(|| bad(2))\na.join()?\nb.join()?", "false\n"),
        ("the body answers err of its own", "gen(s, || bad(1))\nbad(1)?", "false\n"),
        ("ok nobody joined", "gen(s, || bad(0))\ngen(s, || 3)", "true\n"),
        ("cancelled while it waits", "let h = s.spawn(|| {\n    task.sleep(50)\n    bad(1)\n})\ntask.yield_now()\nh.cancel()", "true\n"),
    ];
    for (name, body) in lost {
        let src = run(body);
        let e = common::interp(&src).expect_err(name);
        assert!(e.contains(LOST), "{name}: {e}");
        for (status, _, stderr) in natively(name, &src) {
            assert_eq!(status, 101, "{name} natively: {stderr}");
            assert!(stderr.contains(LOST), "{name} natively: {stderr}");
        }
    }
    for (name, body, out) in fine {
        let src = run(body);
        assert_eq!(common::interp(&src).map_err(|e| format!("{name}: {e}")), Ok(out.to_string()), "{name}");
        for (status, stdout, stderr) in natively(name, &src) {
            assert_eq!((status, stdout.as_str()), (0, out), "{name} natively: {stderr}");
        }
    }
}

/// Under `task.supervise` such a task is counted when it ends, as a trap is, and dropped at the end of the scope.
#[test]
fn a_supervised_err_is_counted_and_dropped() {
    let src = "use std.task\nfn bad() -> Res[Int, Str] {\n    err(\"boom\")\n}\nfn main() {\n    task.supervise(|s| {\n        let _a = s.spawn(|| bad())\n        task.yield_now()\n        print(s.failures())\n        let n = s.spawn(|| {\n            task.scope(|i| {\n                let _x = i.spawn(|| bad())\n            })\n            1\n        })\n        print(n.try_join().is_err())\n        print(s.failures())\n    })\n    print(\"end\")\n}\n";
    assert_eq!(common::interp(src), Ok("1\ntrue\n2\nend\n".to_string()));
}

/// A named function that runs the body of a scope, or gives what it is passed to `task.start`, counts as what it does.
#[test]
fn a_function_that_wraps_a_scope_or_a_task_is_seen_through() {
    let keep = "fn keep[T](body: |task.Scope| -> T) -> T {\n    task.scope(body)\n}\n";
    refused("the scope through a wrapper", &format!("{keep}fn main() {{\n    let s = keep(|s| s)\n    print(s.spawn(|| 42).join())\n}}\n"));
    refused("a handle through a wrapper with its own closure", "fn keep[T](n: Int, body: |task.Scope| -> T) -> T {\n    task.scope(|s| body(s))\n}\nfn main() {\n    let h = keep(1, |s| s.spawn(|| 42))\n    print(h.join())\n}\n");
    refused("assigned outside in a wrapped body", "fn go(f: |task.Scope| -> ()) {\n    task.scope(f)\n}\nfn main() {\n    var k: Opt[task.Scope] = none\n    go(|s| {\n        k = some(s)\n    })\n    print(k.is_some())\n}\n");
    refused("task.start of a parameter", "fn w(body: || -> ()) {\n    let _h = task.start(body)\n}\nfn main() {\n    task.scope(|s| {\n        w(|| {\n            let _a = s.spawn(|| 1)\n        })\n    })\n}\n");
    refused("task.start of a scope passed", "fn bg(s: task.Scope) {\n    let _h = task.start(|| s.spawn(|| 1).join())\n}\nfn main() {\n    task.scope(|s| bg(s))\n}\n");
    refused("through two helpers and recursion", "fn a(f: || -> Int, n: Int) {\n    if n > 0 {\n        a(f, n - 1)\n    } else {\n        b(f)\n    }\n}\nfn b(f: || -> Int) {\n    let g = f\n    let _h = task.start(g)\n}\nfn main() {\n    task.scope(|s| {\n        a(|| s.failures(), 3)\n    })\n}\n");
    refused("a method", "struct K {\n    n: Int\n}\nimpl K {\n    fn w(self, f: || -> Int) {\n        let _h = task.start(f)\n    }\n}\nfn main() {\n    let k = K { n: 1 }\n    task.scope(|s| {\n        k.w(|| s.failures())\n    })\n}\n");
    accepted(
        "wrappers used as they should be",
        "fn keep[T](body: |task.Scope| -> T) -> T {\n    task.scope(body)\n}\nfn each(f: || -> Int) -> Int {\n    task.scope(|s| s.spawn(f).join())\n}\nfn free(f: || -> Int) {\n    let _h = task.start(f)\n}\nfn both(n: Int, f: |task.Scope| -> Int) -> Int {\n    task.scope(|s| f(s) + n)\n}\nfn main() {\n    print(keep(|s| s.spawn(|| 1).join()))\n    keep(|s| s.spawn(|| print(2)))\n    free(|| 3)\n    task.scope(|o| {\n        print(each(|| o.failures()))\n        print(both(o.failures(), |s| s.spawn(|| 5).join()))\n    })\n}\n",
        "1\n2\n0\n5\n",
    );
}

/// A handle from a scheduler that shut down (`task.run_hosted`) must not match or free a live task slot in the next scheduler.
#[test]
fn stale_handle_across_scheduler_shutdown_does_not_corrupt_live_task() {
    let src = r#"use std.task
fn main() {
    let box: Shared[Opt[task.Handle[Int]]] = Shared.new(none)
    task.run_hosted(|| {
        let h = task.start(|| 2)
        h.cancel()
        box.set(some(h))
    })
    let oldh = box.get().unwrap()
    let job = task.start(|| {
        task.supervise(|s| {
            let vh = s.spawn(|| {
                task.sleep(20)
                print("v woke")
                5
            })
            let _ph = s.spawn(|| {
                let _r = oldh.poll()
                false
            })
            task.yield_now()
            task.sleep(1)
            let w1 = s.spawn(|| 11)
            let w2 = s.spawn(|| 22)
            let _ = w1.join()
            let _ = w2.join()
            let _ = vh
        })
        0
    })
    loop {
        let d = task.sys_drive()
        match job.poll() {
            some(v) => {
                print("job {v}")
                break
            }
            none => {}
        }
        if not d.ready {
            task.sys_host_wait(d)
        }
    }
    print("end")
}
"#;
    let want = "v woke\njob 0\nend\n";
    assert_eq!(common::interp(src).unwrap(), want, "interpreter");
    // `task.supervise` in a native program needs `--contain-traps`, which is for x86-64 Windows and Linux only (E0526).
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    {
        let exe = common::build_exe("stale_handle_shutdown", src, &["--contain-traps"]).expect("build failed");
        for threads in ["1", "4"] {
            let mut c = Command::new(&exe);
            c.env("SIQ_THREADS", threads);
            let o = common::run_limited(c, 60);
            assert_eq!((o.status, o.stdout.replace("\r\n", "\n").as_str(), o.stderr.as_str()), (0, want, ""), "native threads={threads}");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
