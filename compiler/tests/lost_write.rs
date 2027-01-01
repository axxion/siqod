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

/// The element of a list or map that goes on being used: a copy of it is changed, and the change reaches nothing but a comparison.
#[test]
fn a_change_to_a_copy_of_an_element_warns() {
    for body in [
        "    var os = [make()]\n    let o = os[0]\n    o.n -= 5\n    if o.n == 0 {\n        os.reverse()\n    }",
        "    var os = [make()]\n    while os.len() > 0 {\n        var o = os[0]\n        o.n -= 1\n        if o.n < 0 {\n            break\n        }\n    }",
        // Another field of the copy may be read: it does not carry the change.
        "    var os = [make()]\n    let o = os.first().unwrap()\n    o.n = 5\n    print(o.m)\n    print(os.len())",
        "    var m: Map[Str, O] = Map.new()\n    m[\"a\"] = make()\n    let o = m.get(\"a\").unwrap()\n    o.n = 5\n    print(m.len())",
        "    var m: Map[Str, List[Int]] = Map.new()\n    m[\"a\"] = []\n    let xs = m[\"a\"]\n    xs.push(1)\n    print(m.len())",
        "    var os = [make()]\n    let xs = os[0].xs\n    xs.push(1)\n    print(os.len())",
        // No variable holds what is changed.
        "    var m: Map[Str, List[Int]] = Map.new()\n    m[\"a\"] = []\n    m.get(\"a\").unwrap().push(1)",
        "    var os = [make()]\n    os.last().unwrap().xs.push(1)",
        "    var os = [make()]\n    os.get(0).unwrap().xs.pop()\n    print(os.len())",
        "    make().xs.push(1)",
    ] {
        assert_eq!(w0024(body), 1, "{body}");
    }
}

#[test]
fn a_copy_of_an_element_that_is_meant_is_quiet() {
    for body in [
        // In its place.
        "    var os = [make()]\n    os[0].n -= 5\n    os[0].xs.push(1)\n    print(os.len())",
        "    var m: Map[Str, List[Int]] = Map.new()\n    m[\"a\"] = []\n    m[\"a\"].push(1)\n    print(m.len())",
        // Stored back, passed on, lent, returned from a closure.
        "    var os = [make()]\n    let o = os[0]\n    o.n -= 5\n    os[0] = o\n    print(os.len())",
        "    var os = [make()]\n    let o = os[0]\n    o.n -= 5\n    take(o)\n    print(os.len())",
        "    var os = [make()]\n    let o = os[0]\n    o.n -= 5\n    bump(mut o)\n    print(os.len())",
        "    var os = [make()]\n    let xs = os[0].xs\n    xs.push(1)\n    os[0].xs = xs\n    print(os.len())",
        // The changed part is read for more than a comparison.
        "    var os = [make()]\n    let o = os[0]\n    o.n -= 5\n    print(o.n)\n    print(os.len())",
        "    var os = [make()]\n    let xs = os[0].xs\n    xs.push(1)\n    print(xs.len())\n    print(os.len())",
        // The list is fixed, or not used again: the copy is a value to work on.
        "    let os = [make()]\n    let o = os[0]\n    o.n -= 5\n    print(o.n == 0)",
        "    var os = [make()]\n    os.push(make())\n    let o = os[0]\n    o.n -= 5\n    print(o.n == 0)",
        // The result of the changing method is what is wanted.
        "    var os = [make()]\n    print(os.get(0).unwrap().xs.pop().unwrap_or(0))",
        "    let last = make().xs.pop()\n    print(last.unwrap_or(0))",
        // A slice and a list made by a call are no elements.
        "    var ns = [3, 1, 2]\n    let part = ns[0..2].to_list()\n    part.push(1)\n    print(ns.len())",
    ] {
        assert_eq!(w0024(body), 0, "{body}");
    }
}
