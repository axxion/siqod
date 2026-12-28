// Programs of `effect_values.rs`: a value whose type lists `!fs` goes into a place whose type lists nothing, or not that effect.

const MAKER: &str = "fn call0(f: || -> ()) {\n    f()\n}\npub fn mk() -> || -> () !fs {\n    || touch()\n}\n";

/// (place, what follows `HEAD` and `MAKER`): `go` declares no `fs`, so it is refused (E0440); with `!fs` it is accepted.
const FORGOTTEN: &[(&str, &str)] = &[
    ("let", "pub fn go() {\n    let g: || -> () = mk()\n    g()\n}\nfn main() {\n    go()\n}"),
    ("assignment", "pub fn go() {\n    var g: || -> () = || {}\n    g = mk()\n    g()\n}\nfn main() {\n    go()\n}"),
    ("argument", "pub fn go() {\n    call0(mk())\n}\nfn main() {\n    go()\n}"),
    ("parameter_handed_on", "pub fn go(cb: || -> () !fs) {\n    call0(cb)\n}\nfn main() {\n    go(|| touch())\n}"),
    ("struct_field", "struct B {\n    cb: || -> ()\n}\npub fn go() {\n    let b = B { cb: mk() }\n    b.cb()\n}\nfn main() {\n    go()\n}"),
    ("field_shorthand", "struct B {\n    cb: || -> ()\n}\npub fn go() {\n    let cb = mk()\n    let b = B { cb }\n    b.cb()\n}\nfn main() {\n    go()\n}"),
    ("list_element", "pub fn go() {\n    let xs: List[|| -> ()] = [mk()]\n    xs[0]()\n}\nfn main() {\n    go()\n}"),
    ("map_value", "pub fn go() {\n    var m: Map[Str, || -> ()] = Map.new()\n    m.insert(\"a\", mk())\n    for f in m.values() {\n        f()\n    }\n}\nfn main() {\n    go()\n}"),
    ("tuple_part", "pub fn go() {\n    let t: (|| -> (), Int) = (mk(), 1)\n    t.0()\n}\nfn main() {\n    go()\n}"),
    ("part_of_a_returned_tuple", "fn pr() -> (|| -> () !fs, Int) {\n    (mk(), 1)\n}\npub fn go() {\n    let t: (|| -> (), Int) = pr()\n    t.0()\n}\nfn main() {\n    go()\n}"),
    ("opt", "pub fn go() {\n    let g: Opt[|| -> ()] = some(mk())\n    match g {\n        some(f) => f()\n        none => {}\n    }\n}\nfn main() {\n    go()\n}"),
    ("return", "fn w() -> || -> () {\n    mk()\n}\npub fn go() {\n    w()()\n}\nfn main() {\n    go()\n}"),
    ("closure_result", "pub fn go() {\n    let h: || -> (|| -> ()) = || mk()\n    h()()\n}\nfn main() {\n    go()\n}"),
    ("result_of_a_closure_value", "pub fn go() {\n    let h: || -> (|| -> ()) = || -> (|| -> () !fs) { mk() }\n    h()()\n}\nfn main() {\n    go()\n}"),
    ("result_of_a_function_value", "pub fn go() {\n    let h: || -> (|| -> ()) = mk\n    h()()\n}\nfn main() {\n    go()\n}"),
    ("parameter_of_a_closure_value", "pub fn go() {\n    let h: |(|| -> () !fs)| -> () = |f: || -> ()| f()\n    h(mk())\n}\nfn main() {\n    go()\n}"),
    ("function_as_a_parameter", "fn tk(g: || -> ()) {\n    g()\n}\nfn ap(h: |(|| -> () !fs)| -> ()) {\n    h(mk())\n}\npub fn go() {\n    ap(tk)\n}\nfn main() {\n    go()\n}"),
    ("receiver", "struct B[T] {\n    v: T\n}\nimpl B[|| -> ()] {\n    fn go(self) {\n        let f = self.v\n        f()\n    }\n}\npub fn go() {\n    let b = B { v: mk() }\n    b.go()\n}\nfn main() {\n    go()\n}"),
    ("library_parameter", "pub fn go() {\n    var s = des.new(1)\n    s.schedule(1, mk2())\n    s.run()\n}\nfn main() {\n    go()\n}\npub fn mk2() -> |mut des.Sim| -> () !fs {\n    |mut _s| touch()\n}"),
    ("library_combinator", "pub fn go() {\n    var m: Map[Str, Int] = Map.new()\n    m.update(\"a\", 0, mk3())\n}\nfn main() {\n    go()\n}\npub fn mk3() -> |Int| -> Int !fs {\n    |x| {\n        touch()\n        x\n    }\n}"),
    ("fold", "pub fn go() {\n    let f = [1].fold(|| {}, |_a, _x| mk())\n    f()\n}\nfn main() {\n    go()\n}"),
    ("inferred_list", "pub fn go() {\n    let xs = [|| {}, mk()]\n    xs[1]()\n}\nfn main() {\n    go()\n}"),
    ("push_into_an_inferred_list", "pub fn go() {\n    var xs = [|| {}]\n    xs.push(mk())\n    xs[1]()\n}\nfn main() {\n    go()\n}"),
    ("second_branch", "pub fn go() {\n    let f = if 1 > 2 { || {} } else { mk() }\n    f()\n}\nfn main() {\n    go()\n}"),
    ("second_arm", "pub fn go() {\n    let f = match 1 {\n        2 => || {}\n        _ => mk()\n    }\n    f()\n}\nfn main() {\n    go()\n}"),
    ("default_of_an_opt", "pub fn go() {\n    let o: Opt[|| -> ()] = none\n    o.unwrap_or(mk())()\n}\nfn main() {\n    go()\n}"),
    ("effect_variable_not_declared", "fn callv[e](f: || -> () !e) {\n    f()\n}\npub fn go() {\n    callv(mk())\n}\nfn main() {\n    go()\n}"),
    ("effect_variable_stored", "struct H {\n    f: || -> ()\n}\nfn keep[e](g: || -> () !e) -> H {\n    H { f: g }\n}\npub fn go() {\n    let h = keep(mk())\n    h.f()\n}\nfn main() {\n    go()\n}"),
    ("taken_under_a_replacement", "pub fn go() {\n    let c = mk()\n    var f: || -> () = || {}\n    with fs = fs.memory() {\n        f = c\n    }\n    f()\n}\nfn main() {\n    go()\n}"),
    ("returned_with_an_effect_variable", "fn wrap[e](g: || -> () !e) -> (|| -> () !e) {\n    g\n}\npub fn go() {\n    let h: || -> () = wrap(mk())\n    h()\n}\nfn main() {\n    go()\n}"),
    ("list_with_an_effect_variable", "pub fn all[e](xs: List[|| -> () !e]) !e {\n    for x in xs {\n        x()\n    }\n}\npub fn go() {\n    all([mk()])\n}\nfn main() {\n    go()\n}"),
    ("bound_of_a_function", "struct B[T] {\n    v: T\n}\ntrait Go {\n    fn go(self)\n}\nimpl Go for B[|| -> ()] {\n    fn go(self) {\n        let f = self.v\n        f()\n    }\n}\nfn use_it[T: Go](x: T) {\n    x.go()\n}\npub fn go() {\n    use_it(B { v: mk() })\n}\nfn main() {\n    go()\n}"),
    ("bound_of_an_impl", "struct B[T] {\n    v: T\n}\ntrait Go {\n    fn go(self)\n}\nimpl Go for B[|| -> ()] {\n    fn go(self) {\n        let f = self.v\n        f()\n    }\n}\nimpl[T: Go] Go for List[T] {\n    fn go(self) {\n        for x in self {\n            x.go()\n        }\n    }\n}\npub fn go() {\n    [B { v: mk() }].go()\n}\nfn main() {\n    go()\n}"),
    ("method_by_its_trait", "struct B[T] {\n    v: T\n}\ntrait Go {\n    fn go(self)\n}\nimpl Go for B[|| -> ()] {\n    fn go(self) {\n        let f = self.v\n        f()\n    }\n}\npub fn go() {\n    Go.go(B { v: mk() })\n}\nfn main() {\n    go()\n}"),
    ("dyn", "struct B[T] {\n    v: T\n}\ntrait Go {\n    fn go(self)\n}\nimpl Go for B[|| -> ()] {\n    fn go(self) {\n        let f = self.v\n        f()\n    }\n}\npub fn go() {\n    let d = B { v: mk() }.to[dyn Go]()\n    d.go()\n}\nfn main() {\n    go()\n}"),
    ("operator", "struct B[T] {\n    v: T\n}\nimpl Mul[Int, Int] for B[|| -> ()] {\n    fn mul(self, o: Int) -> Int {\n        let f = self.v\n        f()\n        o\n    }\n}\npub fn go() {\n    let b = B { v: mk() }\n    let _c = b * 3\n}\nfn main() {\n    go()\n}"),
    ("unary_operator", "struct B[T] {\n    v: T\n}\nimpl Neg for B[|| -> ()] {\n    fn neg(self) -> B[|| -> ()] {\n        let f = self.v\n        f()\n        self\n    }\n}\npub fn go() {\n    let b = B { v: mk() }\n    let _c = -b\n}\nfn main() {\n    go()\n}"),
    ("comparison", "struct B[T] {\n    v: T\n}\nimpl Eq for B[|| -> ()] {\n    fn eq(self, o: B[|| -> ()]) -> Bool {\n        let f = self.v\n        f()\n        true\n    }\n}\npub fn go() {\n    let b = B { v: mk() }\n    let _c = b == b\n}\nfn main() {\n    go()\n}"),
    ("text", "struct B[T] {\n    v: T\n}\nimpl Show for B[|| -> ()] {\n    fn show(self) -> Str {\n        let f = self.v\n        f()\n        \"b\"\n    }\n}\npub fn go() {\n    let b = B { v: mk() }\n    let _c = \"{b}\"\n}\nfn main() {\n    go()\n}"),
    ("loop", "struct B[T] {\n    v: T\n}\nimpl Iter[Int] for B[|| -> ()] {\n    fn next(mut self) -> Opt[Int] {\n        let f = self.v\n        f()\n        none\n    }\n}\npub fn go() {\n    let b = B { v: mk() }\n    for x in b {\n        let _y = x\n    }\n}\nfn main() {\n    go()\n}"),
];

/// (place, a wider type that can put any function into the cell, the same with a type that says what the cell holds).
const CELLS: &[(&str, &str, &str)] = &[
    ("let", "pub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    let w: Shared[|| -> () !stdio !fs] = s\n    w.set(mk())\n    s.get()()\n}\nfn main() {\n    go()\n}", "pub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    let w: Shared[|| -> () !stdio] = s\n    w.set(|| print(\"x\"))\n    s.get()()\n}\nfn main() {\n    go()\n}"),
    ("argument", "fn put(w: Shared[|| -> () !stdio !fs]) {\n    w.set(mk())\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    put(s)\n    s.get()()\n}\nfn main() {\n    go()\n}", "fn put(w: Shared[|| -> () !stdio]) {\n    w.set(|| print(\"x\"))\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    put(s)\n    s.get()()\n}\nfn main() {\n    go()\n}"),
    ("argument_without_a_list", "fn put(w: Shared[|| -> ()]) {\n    w.set(mk())\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    put(s)\n    s.get()()\n}\nfn main() {\n    go()\n}", "fn put(w: Shared[|| -> () !stdio]) {\n    w.set(|| print(\"x\"))\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    put(s)\n    s.get()()\n}\nfn main() {\n    go()\n}"),
    ("struct_of_a_cell", "struct C[T] {\n    s: Shared[T]\n}\nfn put(w: C[|| -> () !stdio !fs]) {\n    w.s.set(mk())\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    let c: C[|| -> () !stdio] = C { s }\n    put(c)\n    s.get()()\n}\nfn main() {\n    go()\n}", "struct C[T] {\n    s: Shared[T]\n}\nfn put(w: C[|| -> () !stdio]) {\n    w.s.set(|| print(\"x\"))\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    let c: C[|| -> () !stdio] = C { s }\n    put(c)\n    s.get()()\n}\nfn main() {\n    go()\n}"),
    ("list_of_cells", "fn put(w: List[Shared[|| -> () !stdio !fs]]) {\n    w[0].set(mk())\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    put([s])\n    s.get()()\n}\nfn main() {\n    go()\n}", "fn put(w: List[Shared[|| -> () !stdio]]) {\n    w[0].set(|| print(\"x\"))\n}\npub fn go() !stdio {\n    let z: || -> () !stdio = || {}\n    let s: Shared[|| -> () !stdio] = Shared.new(z)\n    put([s])\n    s.get()()\n}\nfn main() {\n    go()\n}"),
    ("cell_of_a_list", "fn put(w: Shared[List[|| -> () !stdio !fs]]) {\n    w.update(|v| [mk()])\n}\npub fn go() !stdio {\n    let s: Shared[List[|| -> () !stdio]] = Shared.new([])\n    put(s)\n    for f in s.get() {\n        f()\n    }\n}\nfn main() {\n    go()\n}", "fn put(w: Shared[List[|| -> () !stdio]]) {\n    w.update(|v| [|| print(\"x\")])\n}\npub fn go() !stdio {\n    let s: Shared[List[|| -> () !stdio]] = Shared.new([])\n    put(s)\n    for f in s.get() {\n        f()\n    }\n}\nfn main() {\n    go()\n}"),
    ("mut_parameter_of_a_function_value", "fn put(mut f: || -> () !stdio !fs) {\n    f = mk()\n}\nfn ap(p: |mut (|| -> () !stdio)| -> ()) !stdio {\n    var f: || -> () !stdio = || {}\n    p(mut f)\n    f()\n}\npub fn go() !stdio {\n    ap(put)\n}\nfn main() {\n    go()\n}", "fn put(mut f: || -> () !stdio) {\n    f = || print(\"x\")\n}\nfn ap(p: |mut (|| -> () !stdio)| -> ()) !stdio {\n    var f: || -> () !stdio = || {}\n    p(mut f)\n    f()\n}\npub fn go() !stdio {\n    ap(put)\n}\nfn main() {\n    go()\n}"),
];
