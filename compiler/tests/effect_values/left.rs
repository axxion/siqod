// What a call in a `with fs = ..` block leaves to run after it: (name, whether the function waits or starts threads, declarations, the body of the function).

/// The replacement does not answer what runs later: the function around the block performs it.
const LEFT: &[(&str, bool, &str, &str)] = &[
    ("closure", false, "fn mk() -> (|| -> ()) {\n    || touch()\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()"),
    ("function_by_name", false, "fn mk() -> (|| -> ()) {\n    touch\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()"),
    ("struct_field", false, "struct H {\n    f: || -> ()\n}\nfn mk() -> H {\n    H { f: || touch() }\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    let g = f.f\n    g()"),
    ("dyn", false, "trait Go {\n    fn go(self)\n}\nstruct H {\n    f: || -> ()\n}\nimpl Go for H {\n    fn go(self) {\n        let f = self.f\n        f()\n    }\n}\nfn mk() -> dyn Go {\n    H { f: || touch() }.to[dyn Go]()\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f.go()"),
    ("list", false, "fn mk() -> List[|| -> ()] {\n    [|| touch()]\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f[0]()"),
    ("option", false, "fn mk() -> Opt[|| -> ()] {\n    some(|| touch())\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f.unwrap()()"),
    ("function_that_gives_one", false, "fn mk() -> (|| -> (|| -> ())) {\n    || || touch()\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()()"),
    ("early_return", false, "fn mk() -> (|| -> ()) {\n    let a = || touch()\n    if 1 < 2 {\n        return a\n    }\n    || {}\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()"),
    ("second_name", false, "fn mk() -> (|| -> ()) {\n    let a = || touch()\n    let b = a\n    b\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()"),
    ("called_in_a_closure", false, "fn mk() -> (|| -> ()) {\n    let a = || touch()\n    || a()\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()"),
    ("through_two_calls", false, "fn mk() -> (|| -> ()) {\n    || touch()\n}\nfn mk2() -> (|| -> ()) {\n    mk()\n}\n", "let f = with fs = fs.memory() {\n        mk2()\n    }\n    f()"),
    ("generic_identity", false, "fn mk() -> (|| -> ()) {\n    || touch()\n}\nfn id[T](x: T) -> T {\n    x\n}\n", "let f = with fs = fs.memory() {\n        id(mk())\n    }\n    f()"),
    ("method", false, "struct S {\n    n: Int\n}\nimpl S {\n    fn mk(self) -> (|| -> ()) {\n        || touch()\n    }\n}\n", "let s = S { n: 1 }\n    let f = with fs = fs.memory() {\n        s.mk()\n    }\n    f()"),
    ("made_by_map", false, "fn mk() -> List[|| -> ()] {\n    [1].map(|_x| {\n        let g = || touch()\n        g\n    })\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f[0]()"),
    ("list_of_effects_forgotten", false, "fn listed() -> (|| -> () !fs) {\n    || touch()\n}\nfn mk() -> (|| -> ()) {\n    listed()\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f()"),
    ("variable_outside", false, "fn mk() -> (|| -> ()) {\n    || touch()\n}\n", "var f: || -> () = || {}\n    with fs = fs.memory() {\n        f = mk()\n    }\n    f()"),
    ("pushed", false, "fn mk() -> (|| -> ()) {\n    || touch()\n}\n", "var fs2: List[|| -> ()] = []\n    with fs = fs.memory() {\n        fs2.push(mk())\n    }\n    fs2[0]()"),
    ("mut_argument", false, "fn put(mut f: || -> ()) {\n    f = || touch()\n}\n", "var f: || -> () = || {}\n    with fs = fs.memory() {\n        put(mut f)\n    }\n    f()"),
    ("shared", false, "fn put(s: Shared[|| -> ()]) {\n    s.set(|| touch())\n}\n", "let s: Shared[|| -> ()] = Shared.new(|| {})\n    with fs = fs.memory() {\n        put(s)\n    }\n    let f = s.get()\n    f()"),
    ("shared_in_defer", false, "fn put(s: Shared[|| -> ()]) {\n    defer s.set(|| touch())\n}\n", "let s: Shared[|| -> ()] = Shared.new(|| {})\n    with fs = fs.memory() {\n        put(s)\n    }\n    let f = s.get()\n    f()"),
    ("trait_method", false, "struct T2 {\n    s: Shared[|| -> ()]\n}\ntrait R {\n    fn put(self) !fs\n}\nimpl R for T2 {\n    fn put(self) !fs {\n        self.s.set(|| touch())\n    }\n}\n", "let s: Shared[|| -> ()] = Shared.new(|| {})\n    let r = T2 { s: s }.to[dyn R]()\n    with fs = fs.memory() {\n        r.put()\n    }\n    let f = s.get()\n    f()"),
    ("scope_of_the_caller", true, "fn put(s: task.Scope) {\n    let _ = s.spawn(|| touch())\n}\n", "task.scope(|s| {\n        with fs = fs.memory() {\n            put(s)\n        }\n    })"),
    ("thread", true, "fn put() {\n    let _ = task.spawn_thread(|| touch())\n}\n", "with fs = fs.memory() {\n        put()\n    }"),
    ("thread_given_back", true, "fn mk() -> task.Thread[()] {\n    task.spawn_thread(|| touch())\n}\n", "let f = with fs = fs.memory() {\n        mk()\n    }\n    f.join()"),
    ("thread_in_a_closure", true, "fn put() {\n    let f = || {\n        let _ = task.spawn_thread(|| touch())\n    }\n    f()\n}\n", "with fs = fs.memory() {\n        put()\n    }"),
];

/// All that the call performs has run when it returns, or its type tells what it gives.
const DONE: &[(&str, bool, &str, &str)] = &[
    ("called", false, "fn h() {\n    touch()\n}\n", "with fs = fs.memory() {\n        h()\n    }"),
    ("closure_only_called", false, "fn h() {\n    let f = || touch()\n    f()\n    f()\n}\n", "with fs = fs.memory() {\n        h()\n    }"),
    ("closure_lent", false, "fn r(f: || -> ()) {\n    f()\n}\nfn h() {\n    let f = || touch()\n    r(f)\n}\n", "with fs = fs.memory() {\n        h()\n    }"),
    ("map_and_each", false, "fn h() -> List[Int] {\n    [1, 2].map(|x| {\n        touch()\n        x\n    })\n}\n", "with fs = fs.memory() {\n        let _ = h()\n    }"),
    ("defer", false, "fn h() {\n    defer touch()\n}\n", "with fs = fs.memory() {\n        h()\n    }"),
    ("waits_for_its_tasks", true, "fn h() {\n    task.scope(|s| {\n        let _ = s.spawn(|| touch())\n    })\n}\n", "with fs = fs.memory() {\n        h()\n    }"),
    ("par_map", true, "fn h() -> List[Int] {\n    [1, 2].par_map(|x| {\n        touch()\n        x\n    })\n}\n", "with fs = fs.memory() {\n        let _ = h()\n    }"),
    ("under_the_lock", false, "fn h() {\n    let s = Shared.new(1)\n    s.update(|x| {\n        touch()\n        x + 1\n    })\n}\n", "with fs = fs.memory() {\n        h()\n    }"),
    ("gives_a_pure_value", false, "fn h() -> (|| -> ()) {\n    touch()\n    || {}\n}\n", "let f = with fs = fs.memory() {\n        h()\n    }\n    f()"),
    ("listed_and_called_inside", false, "fn h() -> (|| -> () !fs) {\n    || touch()\n}\n", "with fs = fs.memory() {\n        let f = h()\n        f()\n    }"),
    ("listed_place_and_called_inside", false, "fn h(mut f: || -> () !fs) {\n    f = || touch()\n}\n", "var f: || -> () !fs = || {}\n    with fs = fs.memory() {\n        h(mut f)\n        f()\n    }"),
];
