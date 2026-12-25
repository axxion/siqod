//! A method name that two places give a type. An `impl` of the root package is not seen by the code of a dependency, so it does
//! not change what that code calls; where the code at a use sees both, the call is `E0429` and `Trait.name(x)` or `Type.name(x)`
//! says which one. Neither the order of the `use` lines nor that of the declarations picks.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(dir: &Path, name: &str, caps: &str, deps: &str, files: &[(&str, &str)]) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(
        dir.join("siq.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{caps}\n[deps]\n{deps}"),
    )
    .unwrap();
    for (file, source) in files {
        std::fs::write(dir.join("src").join(file), source).unwrap();
    }
}

struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(name: &str, dep: &str, app: &[(&str, &str)]) -> Case {
        let dir = common::tmp_base().join(format!("siqod-same-name-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        package(&dir.join("app"), "app", "\n[caps]\nallow = [\"io\"]\n", "dep = { path = \"../dep\" }\n", app);
        package(&dir.join("dep"), "dep", "", "", &[("lib.sq", dep)]);
        Case { dir }
    }

    fn siq(&self, args: &[&str]) -> (bool, String) {
        let o = Command::new(common::siq()).current_dir(self.dir.join("app")).args(args).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
        (o.status.success(), text.replace("\r\n", "\n"))
    }

    fn prints(&self, want: &str) {
        let (ok, text) = self.siq(&["run"]);
        assert!(ok && text == want, "expected {want:?}:\n{text}");
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

/// `S` has `name` from the trait `A`; the package calls it directly, through a bound and through a `dyn`.
const BY_TRAIT: &str = "pub struct S {
    pub n: Int
}

pub trait A {
    fn name(self) -> Str
}

impl A for S {
    fn name(self) -> Str {
        \"dep\"
    }
}

fn through[T: A](x: T) -> Str {
    x.name()
}

pub fn inside() -> Str {
    let s = S{n: 1}
    \"{s.name()} {through(s)} {s.to[dyn A]().name()}\"
}
";

/// The same with a method of the type's own.
const BY_OWN: &str = "pub struct S {
    pub n: Int
}

impl S {
    pub fn name(self) -> Str {
        \"own\"
    }
}

pub fn inside() -> Str {
    S{n: 1}.name()
}
";

/// The root's own trait, with the name, for the type of the dependency.
const ROOT_TRAIT: &str = "use dep

trait B {
    fn name(self) -> Str
}

impl B for dep.S {
    fn name(self) -> Str {
        \"root\"
    }
}
";

fn root(body: &str) -> String {
    format!("{ROOT_TRAIT}\nfn main() {{\n{body}\n}}\n")
}

#[test]
fn a_root_impl_does_not_change_what_the_dependency_calls() {
    let main = root("    print(\"{dep.inside()} {B.name(dep.S{n: 1})} {dep.A.name(dep.S{n: 1})}\")");
    let c = Case::new("trait", BY_TRAIT, &[("main.sq", &main)]);
    c.prints("dep dep dep root dep\n");
    let main = root("    print(\"{dep.inside()} {B.name(dep.S{n: 1})} {dep.S.name(dep.S{n: 1})}\")");
    let c = Case::new("own", BY_OWN, &[("main.sq", &main)]);
    c.prints("own root own\n");
}

#[test]
fn a_root_call_that_sees_both_is_refused() {
    let main = root("    print(dep.S{n: 1}.name())");
    for (tag, dep) in [("both-trait", BY_TRAIT), ("both-own", BY_OWN)] {
        let c = Case::new(tag, dep, &[("main.sq", &main)]);
        let (ok, text) = c.siq(&["check"]);
        assert!(!ok && text.contains("E0429") && text.contains("`B.name(value)`"), "{tag}:\n{text}");
    }
}

/// A trait of the root that redeclares `name` under a supertrait of the dependency leaves the dependency's calls alone.
#[test]
fn a_root_subtrait_does_not_redirect_the_dependency() {
    let dep = "pub struct S {
    pub n: Int
}

pub trait A {
    fn name(self) -> Str {
        \"default\"
    }
}

impl A for S {
}

fn through[T: A](x: T) -> Str {
    x.name()
}

pub fn inside() -> Str {
    let s = S{n: 1}
    \"{s.name()} {through(s)} {s.to[dyn A]().name()}\"
}
";
    let main = "use dep

trait R: dep.A {
    fn name(self) -> Str
}

impl R for dep.S {
    fn name(self) -> Str {
        \"root\"
    }
}

fn main() {
    print(dep.inside())
}
";
    let c = Case::new("sub", dep, &[("main.sq", main)]);
    c.prints("default default default\n");
}

/// A method the root adds does not take the place of a closure in a field where the dependency calls it.
#[test]
fn a_root_method_does_not_hide_a_field_of_the_dependency() {
    let dep = "pub struct S {
    pub name: || -> Str
}

pub fn inside() -> Str {
    let s = S{name: || \"field\"}
    s.name()
}
";
    let main = root("    print(dep.inside())");
    let c = Case::new("field", dep, &[("main.sq", &main)]);
    c.prints("field\n");
}

/// Two files of the program implement two traits with one name: the call is refused whichever `use` comes first.
#[test]
fn the_order_of_use_lines_does_not_pick() {
    let x = "pub struct X {\n    pub n: Int\n}\n";
    let a = "use pkg.x\n\npub trait Ta {\n    fn name(self) -> Str\n}\n\nimpl Ta for x.X {\n    fn name(self) -> Str {\n        \"a\"\n    }\n}\n";
    let b = "use pkg.x\n\npub trait Tb {\n    fn name(self) -> Str\n}\n\nimpl Tb for x.X {\n    fn name(self) -> Str {\n        \"b\"\n    }\n}\n";
    for (tag, uses) in [("ab", "use pkg.a\nuse pkg.b\n"), ("ba", "use pkg.b\nuse pkg.a\n")] {
        let main = format!("{uses}use pkg.x\n\nfn main() {{\n    print(x.X{{n: 1}}.name())\n}}\n");
        let c = Case::new(tag, BY_OWN, &[("main.sq", &main), ("x.sq", x), ("a.sq", a), ("b.sq", b)]);
        let (ok, text) = c.siq(&["check"]);
        assert!(!ok && text.contains("E0429") && text.contains("Ta") && text.contains("Tb"), "{tag}:\n{text}");
        let main = format!("{uses}use pkg.x\n\nfn main() {{\n    let v = x.X{{n: 1}}\n    print(\"{{a.Ta.name(v)}} {{b.Tb.name(v)}}\")\n}}\n");
        let c = Case::new(&format!("{tag}-q"), BY_OWN, &[("main.sq", &main), ("x.sq", x), ("a.sq", a), ("b.sq", b)]);
        c.prints("a b\n");
    }
}

const TWICE: &str = "trait A {
    fn name(self) -> Str
}

struct X {
    n: Int
}

impl X {
    fn name(self) -> Str {
        \"own\"
    }
}

impl A for X {
    fn name(self) -> Str {
        \"a\"
    }
}
";

#[test]
fn own_method_and_trait_in_either_order() {
    let (head, impls) = TWICE.split_once("impl X {").unwrap();
    let (own, of_trait) = impls.split_once("impl A for X {").unwrap();
    let swapped = format!("{head}impl A for X {{{of_trait}\nimpl X {{{own}");
    for src in [TWICE, swapped.as_str()] {
        let codes = common::codes(&format!("{src}\nfn main() {{\n    print(X{{n: 1}}.name())\n}}\n"));
        assert_eq!(codes, ["E0429"], "{src}");
    }
    let main = "fn g[T: A](t: T) -> Str {
    t.name()
}

fn main() {
    let x = X{n: 1}
    print(\"{X.name(x)} {A.name(x)} {g(x)} {x.to[dyn A]().name()}\")
}
";
    assert_eq!(common::interp(&format!("{swapped}\n{main}")).unwrap(), "own a a a\n");
}

const DIAMOND: &str = "trait A {
    fn m(self) -> Int {
        1
    }
}

trait B {
    fn m(self) -> Int {
        2
    }
}

struct X {
    n: Int
}

impl A for X {
}

impl B for X {
}
";

#[test]
fn supertraits_in_either_order() {
    for supers in ["A + B", "B + A"] {
        let src = format!("{DIAMOND}\ntrait C: {supers} {{\n}}\n\nimpl C for X {{\n}}\n");
        for body in ["fn c[T: C](x: T) -> Int {\n    x.m()\n}", "fn c(x: dyn C) -> Int {\n    x.m()\n}", "fn c[T: A + B](x: T) -> Int {\n    x.m()\n}", "fn c(x: X) -> Int {\n    x.m()\n}"] {
            let codes = common::codes(&format!("{src}\n{body}\n\nfn main() {{\n}}\n"));
            assert_eq!(codes, ["E0429"], "{supers}: {body}");
        }
        let main = "fn c[T: C](x: T) -> Str {\n    \"{A.m(x)} {B.m(x)}\"\n}\n\nfn main() {\n    let x = X{n: 1}\n    print(\"{c(x)} {c(x.to[dyn C]())}\")\n}\n";
        assert_eq!(common::interp(&format!("{src}\n{main}")).unwrap(), "1 2 1 2\n");
    }
}

/// The qualified form with a changing method, a consuming one, more arguments and a default.
#[test]
fn the_qualified_form() {
    let src = "trait Count {
    fn bump(mut self, by: Int)
    fn take(own self) -> Int
    fn twice(self) -> Int {
        2
    }
}

struct C {
    n: Int
}

impl Count for C {
    fn bump(mut self, by: Int) {
        self.n += by
    }

    fn take(own self) -> Int {
        self.n
    }
}

fn main() {
    var c = C{n: 1}
    Count.bump(c, 4)
    print(\"{c.n} {Count.twice(c)} {Count.take(c)}\")
}
";
    assert_eq!(common::interp(src).unwrap(), "5 2 5\n");
}

/// The type of a closure's parameter is known only after the whole package is checked: the call is still judged where it is
/// written.
#[test]
fn a_call_typed_late_is_judged_where_it_is_written() {
    let dep = "pub struct S {
    pub n: Int
}

pub trait A {
    fn name(self) -> Str
}

impl A for S {
    fn name(self) -> Str {
        \"dep\"
    }
}

pub fn inside() -> Str {
    let f = |s| s.name()
    f(S{n: 1})
}
";
    let app = "use dep

trait Mine {
    fn mine(self) -> Str
}

impl Mine for dep.S {
    fn mine(self) -> Str {
        \"root {self.n}\"
    }
}

fn main() {
    let f = |s| s.mine()
    print(\"{dep.inside()} {f(dep.S{n: 1})}\")
}
";
    Case::new("late", dep, &[("main.sq", app)]).prints("dep root 1\n");
}

/// A qualified call that nothing answers is reported under the names the program wrote.
#[test]
fn a_qualified_call_that_finds_nothing() {
    let dep = "pub struct S {
    pub n: Int
}
";
    let app = "use dep

trait A {
    fn name(self) -> Str
}

fn main() {
    print(A.name(dep.S{n: 1}))
}
";
    let (ok, text) = Case::new("miss", dep, &[("main.sq", app)]).siq(&["check"]);
    assert!(!ok && text.contains("E0425") && text.contains("`name` of `A`") && !text.contains("::"), "{text}");
}

/// A trait of the program that gives a library type a method the type has (O3): the plain call used to be the library's and the generic call the trait's.
/// Now the plain call is `E0429`, both forms it names work, and generic code still calls the trait's. A type without the impl is not touched.
#[test]
fn a_trait_method_named_like_one_of_a_library_type_is_told_at_the_call() {
    let head = "use std.deque

trait A {
    fn len(self) -> Int
}

impl A for List[Int] {
    fn len(self) -> Int {
        -List.len(self)
    }
}

impl A for Str {
    fn len(self) -> Int {
        -Str.len(self)
    }
}

impl A for deque.Deque[Int] {
    fn len(self) -> Int {
        -deque.Deque.len(self)
    }
}

trait N {
    fn abs(self) -> Int
}

impl N for Int {
    fn abs(self) -> Int {
        Int.abs(self) + 100
    }
}

fn g[T: A](x: T) -> Int {
    x.len()
}

";
    let mut d = String::from("fn main() {\n    var d: deque.Deque[Int] = deque.Deque.new()\n    d.push_back(4)\n");
    d.push_str("    print([List.len([1, 2]), A.len([1, 2]), g([1, 2]), Str.len(\"abc\"), A.len(\"abc\"), g(\"abc\")])\n");
    d.push_str("    print([deque.Deque.len(d), A.len(d), g(d), Int.abs(-4), N.abs(-4), [1.5].len(), Map.new[Str, Int]().len()])\n}\n");
    let src = format!("{head}{d}").replace("Map.new[Str, Int]().len()", "{\n        let m: Map[Str, Int] = Map.new()\n        m.len()\n    }");
    assert_eq!(common::interp(&src).unwrap(), "[2, -2, -2, 3, -3, -3]\n[1, -1, -1, 4, 104, 1, 0]\n");
    for (call, form) in [("[1].len()", "List.len(value)"), ("\"abc\".len()", "Str.len(value)"), ("(-4).abs()", "Int.abs(value)")] {
        let (ok, text) = common::check(&format!("{head}fn main() {{\n    print({call})\n}}\n"));
        assert!(!ok && text.contains("E0429") && text.contains(form), "{call}: {text}");
    }
}
