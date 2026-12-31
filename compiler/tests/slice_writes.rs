//! A slice of a list, a buffer or an array is a copy: an assignment through one, or a changing method on one, has nowhere
//! to be stored and is refused (E0451). So is a changing method on what a user `Index` returns. Reading a slice, changing
//! a copy of it and using a range as a key stay accepted.

mod common;

/// `check` of `src`: the status and everything it wrote.
fn check(name: &str, src: &str) -> (i32, String) {
    let dir = common::scratch(name);
    std::fs::write(dir.join("a.sq"), src).unwrap();
    let o = common::siq_in(&dir, &["check", "a.sq"]);
    (o.status, format!("{}{}", o.stdout, o.stderr))
}

const HEAD: &str = "struct P {
    n: Int
}
struct H {
    a: List[P]
    b: Buf[Int]
}
fn put(mut x: Int) {
    x += 1
}
fn all(mut x: List[Int]) {
    x.push(1)
}
impl P {
    fn bump(mut self) {
        self.n += 1
    }
}
struct Grid {
    cells: List[P]
}
impl Index[Int, P] for Grid {
    fn index(self, at: Int) -> P {
        self.cells[at]
    }
}
fn main() {
    var xs = [1, 2, 3, 4]
    var ps = [P { n: 1 }, P { n: 2 }]
    var b: Buf[Int] = Buf.new(8)
    var a: Array[Int, 4] = Array.zeroed()
    var h = H { a: ps, b: Buf.new(4) }
    var t = (xs, 1)
    var g = Grid { cells: ps }
    var n = 0
";

#[test]
fn a_change_through_a_slice_or_a_user_index_is_refused() {
    let cases = [
        "xs[0..2] = [7, 8]",
        "xs[0..2][1] = 5",
        "xs[0..2][1] += 5",
        "xs[..2] = [1]",
        "xs[2..] = [1]",
        "xs[0..=2][0] = 1",
        "xs[0..3][0..2][0] = 1",
        "xs[0..2] += [1]",
        "(xs[0..2], n) = ([1], 2)",
        "ps[0..2][1].n = 5",
        "ps[0..2][1].n += 5",
        "h.a[0..2][0].n = 1",
        "h.b[0..2] = Buf.new(2)",
        "t.0[0..2][0] = 1",
        "a[0..2][1] = 5",
        "b[2..4] = Buf.new(2)",
        "b[2..5][1] = 8",
        "b[2..5][1] += 8",
        "b[2..5].fill(3)",
        "b[2..5].set(0, 7)",
        "b[2..5].put(0, 7)",
        "h.b[0..2].fill(1)",
        "xs[0..2].push(1)",
        "xs[0..2].sort()",
        "ps[0..2][0].bump()",
        "put(mut xs[0..2][1])",
        "put(mut b[0..2][1])",
        "all(mut xs[0..2])",
        "g[0].bump()",
        "g[0].n = 3",
    ];
    for (k, case) in cases.iter().enumerate() {
        let (status, all) = check(&format!("slice-no-{k}"), &format!("{HEAD}    {case}\n}}\n"));
        let code = if *case == "g[0].n = 3" { "E0408" } else { "E0451" };
        assert!(status == 1 && all.contains(code), "{case}: {status} {all}");
    }
}

#[test]
fn a_change_through_a_slice_is_refused_in_every_kind_of_body() {
    let cases = [
        "fn f[T](mut xs: List[T], v: T) {\n    xs[0..2][0] = v\n}",
        "struct H {\n    a: List[Int]\n}\nimpl H {\n    fn f(mut self) {\n        self.a[0..2] = [1]\n    }\n}",
        "fn f() {\n    let g = || {\n        var xs = [1, 2]\n        xs[0..1][0] = 2\n    }\n    g()\n}",
        "test \"t\" {\n    var b: Buf[Int] = Buf.new(4)\n    b[0..2].fill(1)\n}",
    ];
    for (k, case) in cases.iter().enumerate() {
        let (status, all) = check(&format!("slice-body-{k}"), &format!("{case}\nfn main() {{}}\n"));
        assert!(status == 1 && all.contains("E0451"), "{case}: {status} {all}");
    }
}

#[test]
fn reading_a_slice_and_changing_a_copy_are_accepted() {
    let cases = [
        "let y = xs[0..2][1]\n    print(\"{y} {xs[0..2].len()} {b[0..2][1]}\")",
        "var ys = xs[0..2]\n    ys[0] = 5\n    ys.push(1)\n    print(\"{ys}\")",
        "var bs = b[0..2]\n    bs.fill(9)\n    print(\"{bs[1]}\")",
        "xs[xs[0..2].len()] = 1",
        "var m: Map[List[Int], Int] = Map.new()\n    m[0..2] = 5\n    m[0..2] += 1\n    print(\"{m[0..2]}\")",
        "var c = g[0]\n    c.bump()\n    print(\"{c.n}\")",
    ];
    for (k, case) in cases.iter().enumerate() {
        let (status, all) = check(&format!("slice-yes-{k}"), &format!("{HEAD}    {case}\n}}\n"));
        assert_eq!(status, 0, "{case}: {all}");
    }
}

#[test]
fn an_impl_of_index_with_one_type_argument_is_reported() {
    let src = "struct M {
    a: List[Int]
}
impl Index[Int] for M {
    fn index(self, i: Int) -> Int {
        self.a[i]
    }
}
fn main() {
    print(\"{M { a: [1] }[0]}\")
}
";
    let (status, all) = check("index-arity", src);
    assert!(status == 1 && all.contains("E0300"), "{status} {all}");
}
