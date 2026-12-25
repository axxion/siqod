//! An operator bound that writes its types (`T: Mul[Int, T]`): the body, the method call, the call of the generic function and both ways of running it
//! use the `impl` with those types, also beside a second `impl` of the same operator.

mod common;

const PROGRAM: &str = r#"struct V2 {
    x: Int
}
impl Mul[Int, V2] for V2 {
    fn mul(self, k: Int) -> V2 {
        V2 { x: self.x * k }
    }
}
impl Mul for V2 {
    fn mul(self, o: V2) -> V2 {
        V2 { x: self.x * o.x + 1000 }
    }
}
fn scale[T: Mul[Int, T]](x: T, k: Int) -> T {
    x * k
}
fn call[T: Mul[Int, T]](x: T) -> T {
    x.mul(10)
}
fn pass_on[U: Mul[Int, U]](x: U) -> U {
    scale(x, 4)
}
fn dot[T: Mul[T, Int]](a: T, b: T) -> Int {
    a * b
}
struct W {
    n: Int
}
impl Mul[W, Int] for W {
    fn mul(self, o: W) -> Int {
        self.n * o.n
    }
}
struct H[T] {
    v: T
}
impl[T: Mul[Int, T]] H[T] {
    fn twice(self) -> T {
        self.v * 2
    }
}
fn main() {
    print(scale(V2 { x: 3 }, 2).x)
    print(scale(5, 2))
    print(call(V2 { x: 3 }).x)
    print(pass_on(V2 { x: 1 }).x)
    print(dot(W { n: 3 }, W { n: 4 }))
    print(dot(6, 7))
    print(H { v: V2 { x: 8 } }.twice().x)
    let v = V2 { x: 2 }
    print((v * v).x)
}
"#;

/// The bound on a trait `impl`: the type with the right operand holds it (and the numbers do), the one with another does not.
const IMPL_HOLDS: &str = r#"trait Twice {
    fn twice(self) -> Int
}
struct V {
    x: Int
}
impl Mul[Int, V] for V {
    fn mul(self, k: Int) -> V {
        V { x: self.x * k }
    }
}
struct H[T] {
    v: T
}
impl[T: Mul[Int, T]] Twice for H[T] {
    fn twice(self) -> Int {
        let _d = self.v * 2
        7
    }
}
fn run[X: Twice](x: X) -> Int {
    x.twice()
}
fn main() {
    print(run(H { v: V { x: 3 } }))
    print(run(H { v: 5 }))
}
"#;

const IMPL_REFUSED: &str = r#"trait Twice {
    fn twice(self) -> Int
}
struct V {
    x: Int
}
impl Mul for V {
    fn mul(self, k: V) -> V {
        V { x: self.x * k.x }
    }
}
struct H[T] {
    v: T
}
impl[T: Mul[Int, T]] Twice for H[T] {
    fn twice(self) -> Int {
        let _d = self.v * 2
        7
    }
}
fn run[X: Twice](x: X) -> Int {
    x.twice()
}
fn main() {
    print(run(H { v: V { x: 3 } }))
    print(run(H { v: 5 }))
}
"#;

#[test]
fn the_bound_of_a_trait_impl_is_read_with_its_types() {
    let dir = common::scratch("operator-bounds-impl");
    std::fs::write(dir.join("good.sq"), IMPL_HOLDS).unwrap();
    std::fs::write(dir.join("bad.sq"), IMPL_REFUSED).unwrap();
    let run = common::siq_in(&dir, &["run", "good.sq"]);
    assert_eq!((run.status, run.stdout.as_str()), (0, "7\n7\n"), "{}", run.stderr);
    let refused = common::siq_in(&dir, &["check", "bad.sq"]);
    assert!(refused.status == 1 && refused.stderr.contains("E0428"), "{}", refused.stderr);
}

#[test]
fn an_operator_bound_with_types_picks_its_impl() {
    let dir = common::scratch("operator-bounds");
    std::fs::write(dir.join("ok.sq"), PROGRAM).unwrap();
    let said = "6\n10\n30\n4\n12\n42\n16\n1004\n";
    let run = common::siq_in(&dir, &["run", "ok.sq"]);
    assert_eq!((run.status, run.stdout.as_str()), (0, said), "{}", run.stderr);
    let exe = if cfg!(windows) { "ok.exe" } else { "ok" };
    let built = common::siq_in(&dir, &["build", "ok.sq", "-o", exe]);
    assert_eq!(built.status, 0, "{}", built.stderr);
    let native = std::process::Command::new(dir.join(exe)).output().unwrap();
    assert_eq!(common::text(&native.stdout), said);
}
