//! A function type that lists its effects holds every value that goes into it to the list (E0488), written there as a closure or not:
//! one program per place a value meets a declared function type, and per way it can come from somewhere else.

mod common;

const HEAD: &str = "use std.fs\nuse std.task\nuse std.time\nfn touch() {\n    let _ = fs.write_text(\"LEAK.txt\", \"x\")\n}\nfn run(cb: || -> () !stdio) !stdio {\n    cb()\n}\n";

/// The error codes of `HEAD` and `body`, each once.
fn codes(name: &str, body: &str) -> Vec<String> {
    let file = format!("{name}.sq");
    let dir = common::program(&file, &format!("{HEAD}{body}\n"));
    let o = common::siq_in(&dir, &["check", &file]);
    let text = o.stdout + &o.stderr;
    let mut out: Vec<String> = text.lines().filter_map(|l| l.strip_prefix("error[")).map(|l| l[..5].to_string()).collect();
    out.sort();
    out.dedup();
    out
}

/// (name, what follows `HEAD`): each was accepted and writes a file under `!stdio`.
const REFUSED: &[(&str, &str)] = &[
    ("argument", "fn main() {\n    run(touch)\n}"),
    ("let_of_function", "fn main() {\n    let f = touch\n    run(f)\n}"),
    ("let_of_closure", "fn main() {\n    let f = || {\n        touch()\n    }\n    run(f)\n}"),
    ("reassigned", "fn main() {\n    var f = || {}\n    f = touch\n    run(f)\n}"),
    ("annotated_let", "fn main() {\n    let f: || -> () !stdio = touch\n    f()\n}"),
    ("annotated_assign", "fn main() {\n    var f: || -> () !stdio = || {}\n    f = touch\n    run(f)\n}"),
    ("struct_field", "struct S {\n    cb: || -> () !stdio\n}\nfn main() {\n    let f = touch\n    let s = S { cb: f }\n    s.cb()\n}"),
    ("field_shorthand", "struct S {\n    cb: || -> () !stdio\n}\nfn main() {\n    let cb = touch\n    let s = S { cb }\n    s.cb()\n}"),
    ("field_assign", "struct S {\n    cb: || -> () !stdio\n}\nfn main() {\n    var s = S { cb: || {} }\n    s.cb = touch\n    s.cb()\n}"),
    ("enum_field", "enum E {\n    V(|| -> () !stdio)\n}\nfn main() {\n    let f = touch\n    match E.V(f) {\n        V(g) => run(g)\n    }\n}"),
    ("list_element", "fn main() {\n    let f = touch\n    let xs: List[|| -> () !stdio] = [f]\n    xs[0]()\n}"),
    ("list_push", "fn main() {\n    let f = touch\n    var xs: List[|| -> () !stdio] = []\n    xs.push(f)\n    xs[0]()\n}"),
    ("index_assign", "fn main() {\n    var xs: List[|| -> () !stdio] = [|| {}]\n    xs[0] = touch\n    xs[0]()\n}"),
    ("tail_value", "fn mk() -> || -> () !stdio {\n    let f = touch\n    f\n}\nfn main() {\n    run(mk())\n}"),
    ("return_statement", "fn mk() -> || -> () !stdio {\n    return touch\n}\nfn main() {\n    run(mk())\n}"),
    ("tuple", "fn main() {\n    let f = touch\n    let t: (|| -> () !stdio, Int) = (f, 1)\n    run(t.0)\n}"),
    ("generic_struct", "struct B[T] {\n    v: T\n}\nfn main() {\n    let f = touch\n    let b: B[|| -> () !stdio] = B { v: f }\n    run(b.v)\n}"),
    ("generic_function", "fn id[T](x: T) -> T {\n    x\n}\nfn main() {\n    run(id(touch))\n}"),
    ("trait_method", "trait R {\n    fn go(self, cb: || -> () !stdio) !stdio\n}\nstruct A {}\nimpl R for A {\n    fn go(self, cb: || -> () !stdio) !stdio {\n        cb()\n    }\n}\nfn main() {\n    let f = touch\n    A {}.go(f)\n}"),
    ("unlisted_parameter", "fn relay(g: || -> ()) !stdio {\n    run(g)\n}\nfn main() {\n    relay(touch)\n}"),
    ("unlisted_return", "fn mk(g: || -> ()) -> || -> () !stdio {\n    g\n}\nfn main() {\n    run(mk(touch))\n}"),
    ("branch", "fn main() {\n    let c = true\n    run(if c { || {} } else { touch })\n}"),
    ("match_value", "fn main() {\n    let c = 1\n    let f = match c {\n        1 => touch\n        _ => touch\n    }\n    run(f)\n}"),
    ("loop_value", "fn main() {\n    let f = loop {\n        break touch\n    }\n    run(f)\n}"),
    ("option", "fn main() {\n    let f = touch\n    let o: Opt[|| -> () !stdio] = some(f)\n    o.unwrap()()\n}"),
    ("alias", "type Cb = || -> () !stdio\nfn go(cb: Cb) !stdio {\n    cb()\n}\nfn main() {\n    let f = touch\n    go(f)\n}"),
    ("local_list", "fn all(xs: List[|| -> () !stdio]) !stdio {\n    for x in xs {\n        x()\n    }\n}\nfn main() {\n    let xs = [touch]\n    all(xs)\n}"),
    ("widened_list", "fn all(xs: List[|| -> () !stdio]) !stdio {\n    for x in xs {\n        x()\n    }\n}\nfn main() {\n    let a: List[|| -> ()] = [touch]\n    all(a)\n}"),
    ("grown_list", "fn all(xs: List[|| -> () !stdio]) !stdio {\n    for x in xs {\n        x()\n    }\n}\nfn main() {\n    var xs = []\n    xs.push(touch)\n    all(xs)\n}"),
    ("lent_list", "fn put(mut xs: List[|| -> ()]) {\n    xs.push(touch)\n}\nfn main() {\n    var xs: List[|| -> () !stdio] = []\n    put(mut xs)\n    run(xs[0])\n}"),
    ("lent_local", "fn put(mut f: || -> ()) {\n    f = touch\n}\nfn main() {\n    var f = || {}\n    put(mut f)\n    run(f)\n}"),
    ("called_in_closure", "fn main() {\n    let f = touch\n    run(|| f())\n}"),
    ("parameter_in_closure", "fn relay(g: || -> ()) !stdio {\n    run(|| g())\n}\nfn main() {\n    relay(touch)\n}"),
    ("handed_on_in_closure", "fn help(g: || -> ()) !stdio {\n    g()\n}\nfn main() {\n    let f = touch\n    run(|| help(f))\n}"),
    ("under_with_in_closure", "fn main() {\n    run(|| {\n        with time = time.fixed(0) {\n            touch()\n        }\n    })\n}"),
    ("private_written_list", "fn w() !stdio {\n    let _ = fs.write_text(\"LEAK.txt\", \"x\")\n}\nfn main() {\n    run(w)\n}"),
    ("returned_closure", "fn mk() -> || -> () !stdio {\n    let f = touch\n    || { f() }\n}\nfn main() {\n    run(mk())\n}"),
    ("effect_variable", "fn wrap[e](g: || -> () !e) -> (|| -> () !e) {\n    g\n}\nfn main() {\n    run(wrap(touch))\n}"),
    ("effect_variable_into_list", "fn launder[e](g: || -> () !e) -> (|| -> () !stdio) {\n    g\n}\nfn main() {\n    run(launder(touch))\n}"),
    ("effect_variable_in_closure", "fn relay[e](g: || -> () !e) !stdio !e {\n    run(|| g())\n}\nfn main() {\n    relay(touch)\n}"),
    ("method_value", "struct A {\n    n: Int\n}\nimpl A {\n    fn w(self) {\n        touch()\n    }\n}\nfn main() {\n    let a = A { n: 1 }\n    run(a.w)\n}"),
    ("method_value_handed_on", "struct A {\n    n: Int\n}\nimpl A {\n    fn w(self) {\n        touch()\n    }\n}\nfn help(g: || -> ()) !stdio {\n    g()\n}\nfn main() {\n    let a = A { n: 1 }\n    run(|| help(a.w))\n}"),
    ("kept_past_a_with_block", "fn main() {\n    var f: || -> () !stdio = || {}\n    with fs = fs.memory() {\n        f = touch\n    }\n    run(f)\n}"),
    ("dyn_trait", "trait R {\n    fn go(self, cb: || -> () !stdio) !stdio\n}\nstruct A {}\nimpl R for A {\n    fn go(self, cb: || -> () !stdio) !stdio {\n        cb()\n    }\n}\nfn use_it(r: dyn R) !stdio {\n    r.go(touch)\n}\nfn main() {\n    use_it(A {}.to[dyn R]())\n}"),
    ("dyn_trait_from_an_inferred_function", "trait R {\n    fn go(self, cb: || -> () !stdio) !stdio\n}\nstruct A {}\nimpl R for A {\n    fn go(self, cb: || -> () !stdio) !stdio {\n        cb()\n    }\n}\nfn use_it(r: dyn R) {\n    r.go(touch)\n}\nfn main() {\n    use_it(A {}.to[dyn R]())\n}"),
    ("joined_lists", "fn hello() !stdio {\n    print(\"h\")\n}\nfn all(xs: List[|| -> () !stdio]) !stdio {\n    for x in xs {\n        x()\n    }\n}\nfn main() {\n    let c = true\n    var xs = if c { [hello] } else { [touch] }\n    all(xs)\n}"),
    ("changed_let", "fn all(xs: List[|| -> () !stdio]) !stdio {\n    for x in xs {\n        x()\n    }\n}\nfn main() {\n    let xs = [|| {}]\n    xs.push(touch)\n    all(xs)\n}"),
    ("returned_type_of_a_function", "fn mk(n: Int) -> (|| -> ()) {\n    touch\n}\nfn ap(g: |Int| -> (|| -> () !stdio)) !stdio {\n    run(g(1))\n}\nfn main() {\n    ap(mk)\n}"),
    ("private_list_in_a_tuple", "fn w() !stdio {\n    touch()\n}\nfn main() {\n    let (a, _) = (w, 1)\n    run(a)\n}"),
    ("local_on_a_thread", "fn waits() {\n    task.sleep(1)\n}\nfn main() {\n    let f = waits\n    let j = task.spawn_thread(f)\n    j.join()\n}"),
];


/// (name, what follows `HEAD`): values that stay within the list.
const ACCEPTED: &[(&str, &str)] = &[
    ("functions_and_closures", "fn hello() !stdio {\n    print(\"h\")\n}\nfn main() {\n    let f = hello\n    run(f)\n    let g = || {\n        print(\"x\")\n    }\n    run(g)\n    var h = || {}\n    h = hello\n    run(h)\n    run(hello)\n}"),
    ("from_listed_slots", "fn fwd(cb: || -> () !stdio) !stdio {\n    run(cb)\n}\nstruct S {\n    cb: || -> () !stdio\n}\nfn main() {\n    let s = S { cb: || { print(\"s\") } }\n    run(s.cb)\n    fwd(s.cb)\n    let xs: List[|| -> () !stdio] = [|| {}]\n    for x in xs {\n        run(x)\n    }\n    let pair: (|| -> () !stdio, Int) = (|| {}, 1)\n    run(pair.0)\n    let o: Opt[|| -> () !stdio] = some(|| {})\n    match o {\n        some(g) => run(g)\n        none => {}\n    }\n}"),
    ("calls_that_are_no_values", "enum A {\n    Add(Int)\n}\nfn main() {\n    let half = 0.5\n    var xs: List[A] = []\n    run(|| {\n        print(\"{half.to[Int]()}\")\n        let a = A.Add(1)\n        match a {\n            Add(n) => print(\"{n}\")\n        }\n    })\n}"),
    ("carried_by_an_effect_variable", "fn later[e](done: || -> () !stdio !e) !stdio !e {\n    let go: || -> () !stdio !e = done\n    go()\n}\nfn main() {\n    later(|| {})\n}"),
    ("under_replacements", "fn main() {\n    with fs = fs.memory() {\n        run(|| {\n            touch()\n        })\n    }\n    with time = time.fixed(0) {\n        let now = || {\n            let _ = time.now()\n        }\n        let t: || -> () !time = now\n        t()\n    }\n    var f = || {}\n    f = || {\n        f()\n    }\n    run(f)\n}"),
    ("wider_lists", "fn all(cb: || -> () !io) !io {\n    cb()\n}\nfn apply[e](f: || -> () !e) !e {\n    f()\n}\nfn main() {\n    let f = || {\n        print(\"x\")\n    }\n    apply(f)\n    all(f)\n    run(|| { panic(\"x\") })\n    apply(touch)\n}"),
];

#[test]
fn a_value_that_goes_past_a_listed_type_is_refused() {
    let wrong: Vec<String> = REFUSED
        .iter()
        .filter_map(|(name, body)| {
            let got = codes(name, body);
            // A private function that writes a list is held to it as a `pub` one is (E0440); `dyn_trait` gets both, as `pub` does.
            let want: &[&str] = match *name {
                "private_written_list" | "private_list_in_a_tuple" => &["E0440"],
                "dyn_trait" => &["E0440", "E0488"],
                _ => &["E0488"],
            };
            (got != want).then(|| format!("{name}: {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
fn a_value_within_the_list_is_accepted() {
    let wrong: Vec<String> = ACCEPTED
        .iter()
        .filter_map(|(name, body)| {
            let got = codes(name, body);
            (!got.is_empty()).then(|| format!("{name}: {got:?}"))
        })
        .collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}
