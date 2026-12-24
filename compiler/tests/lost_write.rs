//! W0024: a field or an element of a local is assigned and the local is not used after it, so the change is lost.
//! What must warn, and above all what must not.

mod common;

const PRE: &str = "struct O {\n    n: Int\n    m: Int\n    xs: List[Int]\n}\n\nfn make() -> O {\n    O { n: 0, m: 0, xs: [1, 2] }\n}\n\nfn take(o: O) {\n    print(o.n)\n}\n\nfn bump(mut o: O) {\n    o.n += 1\n}\n\n";

fn w0024(body: &str) -> usize {
    let src = format!("{PRE}fn main() {{\n{body}\n}}\n");
    let codes = common::codes(&src);
    assert!(!codes.iter().any(|c| c.starts_with('E')), "{codes:?}\n{src}");
    codes.iter().filter(|c| *c == "W0024").count()
}

#[test]
fn a_change_to_a_local_that_is_not_used_again_warns() {
    for body in [
        "    var o = make()\n    o.n = 5",
        "    let o = make()\n    o.n = 5",
        "    var o = make()\n    o.n += 5",
        "    var p: (Opt[Int], Int) = (none, 0)\n    p.0 = some(5)",
        "    var os = [some(make())]\n    os[0] = none",
        "    var o = make()\n    o.xs[0] = 5",
        "    var o = make()\n    o.xs[o.xs.len() - 1] = o.n + 1",
        "    var o = make()\n    print(o.n)\n    o.n = 5",
        // One warning a local, however many parts are written.
        "    var o = make()\n    o.n = 5\n    o.m = 6",
        "    var os = [make()]\n    os[0].n = 5",
        "    var os = [make()]\n    os[0].xs[1] = 5",
        "    var t = (1, make())\n    t.1.n = 5",
        "    var m: Map[Str, Int] = Map.new()\n    m[\"a\"] = 1",
        "    var o = make()\n    if o.n == 0 {\n        o.n = 5\n    }",
        "    for i in 0..3 {\n        var o = make()\n        o.n = i\n    }",
        "    let f = || {\n        var o = make()\n        o.n = 1\n    }\n    f()",
    ] {
        assert_eq!(w0024(body), 1, "{body}");
    }
}

#[test]
fn a_value_that_is_used_after_the_change_is_quiet() {
    for body in [
        "    var o = make()\n    o.n = 5\n    print(o.n)",
        "    var o = make()\n    o.n = 5\n    print(\"{o.n}\")",
        "    var o = make()\n    o.n = 5\n    o.m = 6\n    o.xs[0] = 1\n    take(o)",
        "    var o = make()\n    o.n = 5\n    bump(mut o)",
        "    var o = make()\n    o.n = 5\n    let w = [o]\n    print(w.len())",
        "    var o = make()\n    o.n = 5\n    o.xs.push(1)",
        "    struct_of(make())",
        // Read at the top of the next turn.
        "    var o = make()\n    for i in 0..3 {\n        print(o.n)\n        o.n = i\n    }",
        "    var o = make()\n    var i = 0\n    while o.n < 3 {\n        o.n = i\n        i += 1\n    }",
        // A closure or a `defer` may run later than where it is written.
        "    var o = make()\n    let show = || print(o.n)\n    o.n = 5\n    show()",
        "    var o = make()\n    defer print(o.n)\n    o.n = 5",
        // Meant to be unused.
        "    var _o = make()\n    _o.n = 5",
        // A shared value: the change is seen by the other handles.
        "    let s = Shared.new(make())\n    let t = s\n    t.lock(|mut o| {\n        o.n = 5\n    })\n    print(s.lock(|mut o| o.n))",
    ] {
        let body = body.replace("struct_of(make())", "var o = make()\n    o.n = 1\n    let p = O { n: 1, m: 1, xs: o.xs }\n    take(p)");
        assert_eq!(w0024(&body), 0, "{body}");
    }
}

#[test]
fn a_parameter_and_a_shorthand_field_are_quiet() {
    let src = "struct O {\n    n: Int\n}\n\nstruct W {\n    o: O\n}\n\nfn set(mut o: O) {\n    o.n = 1\n}\n\nfn wrap() -> W {\n    var o = O { n: 0 }\n    o.n = 2\n    W { o }\n}\n\nfn main() {\n    var a = O { n: 0 }\n    set(mut a)\n    print(a.n + wrap().o.n)\n}\n";
    assert!(!common::codes(src).contains(&"W0024".to_string()), "{:?}", common::codes(src));
}
