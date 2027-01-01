//! The call trace of a trap that a runtime helper makes (an element store into a shared or too short list, `insert`, `remove`, a slice):
//! the native build names the same functions at the same lines as the interpreter, with the optimizer on and off. A helper keeps words on
//! the stack, so a helper call without a record of its own printed no trace, or the frame of an earlier call that was still lying there.

mod common;

/// The trace lines of a run as `NAME at FILE:LINE` (the interpreter adds a column, a native build does not).
fn frames(stderr: &str) -> Vec<String> {
    stderr
        .lines()
        .filter_map(|l| l.strip_prefix("  in "))
        .map(|l| match l.rsplit_once(':') {
            Some((head, col)) if head.contains(':') && col.chars().all(|c| c.is_ascii_digit()) => head.to_string(),
            _ => l.to_string(),
        })
        .collect()
}

fn message(stderr: &str) -> String {
    stderr.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string()
}

fn same_trace(name: &str, src: &str, args: &[&str], builds: &[&[&str]]) {
    let dir = common::program(&format!("{name}.sq"), src);
    let file = format!("{name}.sq");
    let mut run = vec!["run", file.as_str(), "--"];
    run.extend_from_slice(args);
    let want = common::siq_in(&dir, &run);
    assert_eq!(want.status, 101, "{name}: the interpreter\n{}", want.stderr);
    assert!(!frames(&want.stderr).is_empty(), "{name}: the interpreter prints no trace\n{}", want.stderr);
    let mut bad = String::new();
    for (i, flags) in builds.iter().enumerate() {
        let exe = common::build_exe(&format!("{name}_{i}"), src, flags).unwrap_or_else(|e| panic!("{name} does not build:\n{e}"));
        let o = common::run_exe(&exe, args);
        let err = common::text(&o.stderr);
        // The file of the second build has another name.
        let got: Vec<String> = frames(&err).iter().map(|f| f.replace(&format!("{name}_{i}.sq"), &file)).collect();
        if o.status.code() != Some(101) || message(&err) != message(&want.stderr) || got != frames(&want.stderr) {
            bad.push_str(&format!("{name} {flags:?}: status {:?}\n{err}\nthe interpreter:\n{}\n", o.status.code(), want.stderr));
        }
    }
    assert!(bad.is_empty(), "{bad}");
}

const BOTH: &[&[&str]] = &[&[], &["--no-opt"]];

/// An element store in a `for` loop over a list of floats.
#[test]
fn a_store_in_a_loop_over_floats() {
    let src = "fn f(xs: List[Float], mut ys: List[Float]) {\n    for x in xs {\n        ys[0] = x\n    }\n}\nfn main() {\n    var ys: List[Float] = []\n    f([1.0, 2.0], mut ys)\n    print(ys.len())\n}\n";
    same_trace("loop_floats", src, &[], BOTH);
}

/// The kernel `zip_scale` of the corpus of the two-wide float loops, whose stored list is too short: an earlier call of another function
/// lies on the stack below the helper.
#[test]
fn a_store_after_deeper_calls_names_its_own_function() {
    same_trace("zip_short", include_str!("lib/vec_loops.sq"), &["trap", "zip_y", "9", "2"], BOTH);
}

/// `insert`, `remove`, the two slices and the slice of a text, each two calls deep.
#[test]
fn the_other_helpers_that_trap() {
    let src = "fn put(mut xs: List[Int], i: Int) {\n    xs.insert(i, 1)\n}\nfn take(mut xs: List[Int], i: Int) {\n    let _x = xs.remove(i)\n}\nfn part(xs: List[Int], i: Int) -> List[Int] {\n    xs[0..i]\n}\nfn word(s: Str, i: Int) -> Str {\n    s[0..i]\n}\nfn raw(s: Str, i: Int) -> Str {\n    s.byte_slice(0, i)\n}\nfn set(mut xs: List[Str], i: Int) {\n    xs[i] = \"b\"\n}\nfn main() {\n    let which = arg(0)\n    var xs = [1, 2, 3]\n    var ws = [\"a\"]\n    if which == \"insert\" {\n        put(mut xs, 9)\n    } else if which == \"remove\" {\n        take(mut xs, 9)\n    } else if which == \"slice\" {\n        print(part(xs, 9).len())\n    } else if which == \"str\" {\n        print(word(\"abc\", 9))\n    } else if which == \"byte\" {\n        print(raw(\"abc\", 9))\n    } else {\n        set(mut ws, 9)\n    }\n    print(xs.len() + ws.len())\n}\n";
    for which in ["insert", "remove", "slice", "str", "byte", "set"] {
        same_trace(&format!("helper_{which}"), src, &[which], BOTH);
    }
}

/// The same for a list of structs kept inline (`--flat-lists`, where the store, `insert` and `remove` have helpers of their own).
#[test]
fn the_helpers_of_flat_lists() {
    let src = "struct P { x: Int, y: Int }\nfn set(mut ps: List[P], i: Int) {\n    ps[i] = P { x: 3, y: 4 }\n}\nfn put(mut ps: List[P], i: Int) {\n    ps.insert(i, P { x: 3, y: 4 })\n}\nfn take(mut ps: List[P], i: Int) {\n    let p = ps.remove(i)\n    print(p.x)\n}\nfn field(mut ps: List[P], i: Int) {\n    ps[i].y = 9\n}\nfn main() {\n    let which = arg(0)\n    var ps = [P { x: 1, y: 2 }]\n    if which == \"set\" {\n        set(mut ps, 9)\n    } else if which == \"insert\" {\n        put(mut ps, 9)\n    } else if which == \"remove\" {\n        take(mut ps, 9)\n    } else {\n        field(mut ps, 9)\n    }\n    print(ps.len())\n}\n";
    for which in ["set", "insert", "remove", "field"] {
        same_trace(&format!("flat_{which}"), src, &[which], &[&["--flat-lists"], &["--flat-lists", "--no-opt"]]);
    }
    // The same with a text in the row (9.1096: `fs_set`, `fs_insert`, `fs_remove`).
    let texts = src.replace("y: Int }", "y: Int, s: Str }").replace("y: 4 }", "y: 4, s: \"a{i}\" }").replace("y: 2 }", "y: 2, s: \"b{which}\" }");
    for which in ["set", "insert", "remove", "field"] {
        same_trace(&format!("flat_text_{which}"), &texts, &[which], &[&["--flat-lists"], &["--flat-lists", "--no-opt"]]);
    }
}

/// `out of memory` from a list of too great a capacity, after deeper calls that have left their return addresses on the stack: the trace
/// names `f`, as the interpreter does.
#[test]
fn an_allocation_that_is_refused_names_its_function() {
    let src = "fn deep(n: Int) -> Int {\n    if n == 0 { 0 } else { deep(n - 1) + 1 }\n}\nfn f(n: Int) -> Int {\n    let xs: List[Int] = List.with_capacity(n)\n    xs.len()\n}\nfn main() {\n    print(deep(9))\n    print(f(1 << 45))\n}\n";
    same_trace("oom_capacity", src, &[], BOTH);
}

/// A failing task names the call of `spawn` below its own frames, as the interpreter does: a task, a task of a task, a trap in a runtime
/// helper inside a task, and a trap in `main` after a task has finished (no spawn is left behind).
#[test]
fn a_task_names_where_it_was_spawned() {
    let src = "use std.io\nuse std.task\nfn boom(xs: List[Int]) -> Int {\n    xs[7]\n}\nfn one() !async !stdio {\n    task.scope(|s| {\n        let h = s.spawn(|| boom([1]))\n        print(h.join())\n    })\n}\nfn nested() !async !stdio {\n    task.scope(|s| {\n        let h = s.spawn(|| {\n            let a = task.scope(|t| {\n                let g = t.spawn(|| 1)\n                g.join()\n            })\n            boom([a])\n        })\n        print(h.join())\n    })\n}\nfn helper() !async !stdio {\n    task.scope(|s| {\n        let h = s.spawn(|| {\n            var ys = [1]\n            ys.remove(9)\n        })\n        print(h.join())\n    })\n}\nfn after() !async !stdio {\n    let a = task.scope(|s| {\n        let h = s.spawn(|| 1)\n        h.join()\n    })\n    print(boom([a]))\n}\npub fn main() !io !async {\n    let which = arg(0)\n    if which == \"one\" {\n        one()\n    } else if which == \"nested\" {\n        nested()\n    } else if which == \"helper\" {\n        helper()\n    } else {\n        after()\n    }\n}\n";
    for which in ["one", "nested", "helper", "after"] {
        same_trace(&format!("spawn_{which}"), src, &[which], BOTH);
    }
}

/// A crash has no call at the faulting instruction: its line comes from the line table of the image, through inlined calls too.
#[test]
fn a_crash_names_the_line_of_the_instruction() {
    let src = "fn read(a: U64) -> Int !unsafe {\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(a)\n        p.read()\n    }\n}\nfn second(a: U64, n: Int) -> Int !unsafe {\n    var t = n + 1\n    unsafe {\n        let p: Ptr[Int] = Ptr.from_addr(a)\n        if n > 3 {\n            p.write(1)\n        }\n        t += 1\n        t += p.read()\n    }\n    t\n}\nfn main() !unsafe {\n    if arg(0) == \"read\" {\n        print(read(16))\n    } else {\n        print(second(16, arg(0).len()))\n    }\n}\n";
    for which in ["read", "x", "write_it"] {
        let dir = common::program(&format!("crash_{which}.sq"), src);
        let file = format!("crash_{which}.sq");
        let want = common::siq_in(&dir, &["run", file.as_str(), "--", which]);
        assert_eq!(want.status, 101, "{which}: {}", want.stderr);
        for (i, flags) in BOTH.iter().enumerate() {
            let exe = common::build_exe(&format!("crash_{which}_{i}"), src, flags).unwrap_or_else(|e| panic!("does not build:\n{e}"));
            let o = common::run_exe(&exe, &[which]);
            let err = common::text(&o.stderr);
            let got: Vec<String> = frames(&err).iter().map(|f| f.replace(&format!("crash_{which}_{i}.sq"), &file)).collect();
            assert_eq!(o.status.code(), Some(101), "{which} {flags:?}: {err}");
            assert_eq!(got, frames(&want.stderr), "{which} {flags:?}: {err}\nthe interpreter:\n{}", want.stderr);
        }
    }
}

/// A part of a data-parallel helper starts its tasks inside the standard library: both builds name the same frames (which part fails
/// first is not fixed, so the message is not compared).
#[test]
fn a_parallel_part_has_the_same_trace_in_both_builds() {
    let src = "use std.task\nfn boom(x: Int) -> Int {\n    let xs = [1]\n    xs[x]\n}\npub fn main() !async {\n    let r = task.parallel_map_range(0, 4, |k| boom(k + 5))\n    print(r.len())\n}\n";
    let mut seen: Vec<Vec<String>> = Vec::new();
    for (i, flags) in BOTH.iter().enumerate() {
        let exe = common::build_exe(&format!("par_part_{i}"), src, flags).unwrap_or_else(|e| panic!("does not build:\n{e}"));
        let err = common::text(&common::run_exe(&exe, &[]).stderr);
        seen.push(frames(&err).iter().map(|f| f.replace(&format!("par_part_{i}.sq"), "par_part.sq")).collect());
    }
    assert!(seen[0].iter().any(|f| f == "boom at par_part.sq:4"), "{seen:?}");
    assert_eq!(seen[0], seen[1]);
}

/// A stack overflow of a cycle of three frames, two of them on one line: the trace says that three repeat, not one.
#[test]
fn an_overflow_names_the_whole_cycle() {
    let src = "fn f(n: Int) -> Int {\n    1 + g(n, 1)\n}\nfn g(n: Int, k: Int) -> Int {\n    if n == 0 { 0 } else if k == 1 { 1 + g(n, 0) } else { 1 + f(n - 1) }\n}\npub fn main() {\n    let _x = f(100000000)\n}\n";
    for (i, flags) in BOTH.iter().enumerate() {
        let exe = common::build_exe(&format!("tri_{i}"), src, flags).unwrap_or_else(|e| panic!("does not build:\n{e}"));
        let err = common::text(&common::run_exe(&exe, &[]).stderr);
        let err = err.replace("\r\n", "\n");
        assert!(err.trim_end().ends_with(&format!("  ... (3 frames repeat)\n  in main at tri_{i}.sq:8")), "{flags:?}: {err}");
    }
}

/// 9.1077: a runaway recursion keeps the callers that started it, after the line of the repeating frames; a task's spawn
/// site is one of them.
#[test]
fn an_overflow_keeps_the_root_callers() {
    let src = "fn depth(n: Int) -> Int {\n    if n < 0 {\n        return 0\n    }\n    1 + depth(n + 1)\n}\nfn quote(g: Int) -> Int {\n    g + depth(g)\n}\npub fn main() {\n    print(quote(1))\n}\n";
    for (i, flags) in BOTH.iter().enumerate() {
        let exe = common::build_exe(&format!("root_{i}"), src, flags).unwrap_or_else(|e| panic!("does not build:\n{e}"));
        let err = common::text(&common::run_exe(&exe, &[]).stderr).replace("\r\n", "\n");
        let want = format!("error: stack overflow: recursion too deep\n  in depth at root_{i}.sq:5\n  ... (1 frame repeats)\n  in quote at root_{i}.sq:8\n  in main at root_{i}.sq:11");
        // Where in `depth` the stack ends is up to the frame sizes and the start of the stack: on macOS without the optimizer it is line 2.
        let err = err.replacen(&format!("  in depth at root_{i}.sq:2\n"), "", 1);
        assert_eq!(err.trim_end(), want, "{flags:?}");
    }
}

/// 9.1077: running out of memory while a list grows names the function that grew it (the helper of the growth records no
/// site of its own).
#[test]
fn out_of_memory_names_the_function_that_grew_the_list() {
    let src = "fn grow(z: Str) -> Int {\n    var sum = 0\n    var seen: List[Str] = []\n    while sum == 0 {\n        seen.push(\"{z}{seen.len()}\")\n    }\n    sum\n}\npub fn main() {\n    print(grow(\"TR\"))\n}\n";
    for (i, flags) in BOTH.iter().enumerate() {
        let exe = common::build_exe(&format!("oom_{i}"), src, flags).unwrap_or_else(|e| panic!("does not build:\n{e}"));
        let err = common::text(&common::run_exe(&exe, &[]).stderr).replace("\r\n", "\n");
        let want = format!("error: out of memory\n  in grow at oom_{i}.sq:5\n  in main at oom_{i}.sq:10");
        assert_eq!(err.trim_end(), want, "{flags:?}");
    }
}

/// 9.1077: a failing contract says the values of the two sides like `assert`, a `Secret` inside them never; the interpreter and
/// both builds say the same.
#[test]
fn a_failing_contract_says_both_sides() {
    let src = "use std.secret\n@derive(Show)\nstruct Key {\n    name: Str\n    value: secret.Secret[Str]\n}\nimpl Eq for Key {\n    fn eq(self, o: Key) -> Bool {\n        self.name == o.name\n    }\n}\nfn same(a: Key, b: Key) -> Int\nrequires a == b\n{\n    1\n}\npub fn main() {\n    let v = [\"a\", \"b\"]\n    print(same(Key { name: v[0], value: secret.Secret.new(\"hunter2\") }, Key { name: v[1], value: secret.Secret.new(\"hunter3\") }))\n}\n";
    for (i, flags) in BOTH.iter().enumerate() {
        let exe = common::build_exe(&format!("sides_{i}"), src, flags).unwrap_or_else(|e| panic!("does not build:\n{e}"));
        let err = common::text(&common::run_exe(&exe, &[]).stderr).replace("\r\n", "\n");
        let want = format!("error: requires #1 of `same` failed\n  left: Key {{ name: \"a\", value: <redacted> }}\n  right: Key {{ name: \"b\", value: <redacted> }}\n  in same at sides_{i}.sq:13\n  in main at sides_{i}.sq:19");
        assert_eq!(err.trim_end(), want, "{flags:?}");
    }
}

/// The interpreter with its inliner on names a call that was inlined, with its line, as the run without the inliner does
/// and as a native build does: one inlined call, two nested ones and a function of the library.
#[test]
fn the_interpreter_keeps_the_frames_of_inlined_calls() {
    let src = "fn last(xs: List[Int], i: Int) -> Int {\n    xs[i]\n}\nfn middle(xs: List[Int], i: Int) -> Int {\n    last(xs, i) + 1\n}\nfn main() {\n    let which = arg(0)\n    let o: Opt[Int] = none\n    if which == \"index\" {\n        print(middle([1], which.len()))\n    } else {\n        print(o.unwrap())\n    }\n}\n";
    for which in ["index", "unwrap"] {
        let dir = common::program("inl.sq", src);
        let plain = common::siq_in(&dir, &["run", "--no-opt", "inl.sq", "--", which]);
        let inlined = common::siq_in(&dir, &["run", "--opt=all", "inl.sq", "--", which]);
        assert_eq!((plain.status, inlined.status), (101, 101), "{}{}", plain.stderr, inlined.stderr);
        assert!(frames(&plain.stderr).len() >= 2, "{}", plain.stderr);
        assert_eq!(frames(&inlined.stderr), frames(&plain.stderr), "{which}\n{}", inlined.stderr);
        assert_eq!(message(&inlined.stderr), message(&plain.stderr), "{which}");
        same_trace(&format!("inlined_{which}"), src, &[which], BOTH);
    }
}
