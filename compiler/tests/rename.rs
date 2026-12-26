//! `siq query refs` and `siq rename` (9.1073): every reference of one declaration and nothing else, by what the compiler
//! resolves. A rename leaves `check` and the program's output as they were, or writes nothing.

mod common;

use std::path::{Path, PathBuf};

const TOML: &str = "[package]\nname = \"shop\"\nversion = \"0.1.0\"\nedition = \"2027\"\n";

fn package(tag: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = common::scratch(tag);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), TOML).unwrap();
    for (name, text) in files {
        std::fs::write(dir.join(name), text).unwrap();
    }
    dir
}

fn read(dir: &Path, name: &str) -> String {
    std::fs::read_to_string(dir.join(name)).unwrap()
}

/// What the program says: `check`, `run` and `test`.
fn behaviour(dir: &Path) -> (i32, String, String) {
    let check = common::siq_in(dir, &["check"]);
    let run = common::siq_in(dir, &["run"]);
    let test = common::siq_in(dir, &["test"]);
    (check.status, run.stdout, format!("{}", test.status))
}

fn rename_ok(dir: &Path, old: &str, new: &str) {
    let before = behaviour(dir);
    assert_eq!(before.0, 0, "{old}: the program does not check");
    let o = common::siq_in(dir, &["rename", old, new]);
    assert_eq!(o.status, 0, "{old} -> {new}: {}{}", o.stdout, o.stderr);
    assert_eq!(behaviour(dir), before, "{old} -> {new}: the program does something else: {}", o.stdout);
}

fn rename_refused(dir: &Path, files: &[&str], old: &str, new: &str, why: &str) {
    let before: Vec<String> = files.iter().map(|f| read(dir, f)).collect();
    let o = common::siq_in(dir, &["rename", old, new]);
    assert_eq!(o.status, 1, "{old} -> {new}: {}{}", o.stdout, o.stderr);
    assert!(o.stderr.contains(why), "{old} -> {new}: {}", o.stderr);
    let after: Vec<String> = files.iter().map(|f| read(dir, f)).collect();
    assert_eq!(after, before, "{old} -> {new}: a refused rename wrote");
}

/// `file:line` of each reference.
fn refs(dir: &Path, name: &str) -> Vec<String> {
    let o = common::siq_in(dir, &["query", "refs", name]);
    assert_eq!(o.status, 0, "{name}: {}{}", o.stdout, o.stderr);
    o.stdout.lines().skip(1).map(|l| l.split(':').take(2).collect::<Vec<_>>().join(":")).collect()
}

const MAIN: &str = r#"use pkg.shapes
use pkg.shapes as sh
use pkg.other

struct Cart {
    total: Int,
    count: Int
}

fn width() -> Int {
    3
}

fn main() {
    let total = 2
    let c = Cart{total: total, count: 1}
    let Cart{total, count} = c
    print("total={total} width={width()} {c.total}") // total width Sq.side
    print(shapes.width() + sh.width() + other.width() + count)
    let q = shapes.Sq.new(4)
    print(shapes.Shape.size(q) + q.size() + q.side)
    let color = shapes.Color.Red
    match color {
        shapes.Color.Red => print(shapes.describe(shapes.Sq{side: 2}))
        shapes.Color.Green => print(0)
    }
    print(shapes.pick(color))
    let grow = |side| side + 1
    print(grow(total))
}

test "width in a test" {
    assert width() == 3
    assert shapes.Sq{side: 1}.size() == 1
}
"#;

const SHAPES: &str = r#"pub fn width() -> Int {
    5
}

pub enum Color {
    Red
    Green
}

pub trait Shape {
    fn size(self) -> Int
    fn twice(self) -> Int {
        self.size() * 2
    }
}

pub struct Sq {
    pub side: Int
    invariant side > 0
}

impl Sq {
    pub fn new(side: Int) -> Self {
        Sq{side: side}
    }
}

impl Shape for Sq {
    fn size(self) -> Int {
        self.side
    }
}

pub fn describe[T: Shape](x: T) -> Int {
    let v = x.size()
    v + x.twice() + width()
}

pub fn pick(c: Color) -> Int {
    match c {
        Red => 1
        Green => 2
    }
}
"#;

const OTHER: &str = "pub fn width() -> Int {\n    7\n}\n";

fn shop(tag: &str) -> PathBuf {
    package(tag, &[("src/main.sq", MAIN), ("src/shapes.sq", SHAPES), ("src/other.sq", OTHER)])
}

const FILES: [&str; 3] = ["src/main.sq", "src/shapes.sq", "src/other.sq"];

#[test]
fn refs_are_those_of_one_declaration() {
    let dir = shop("refs");
    assert_eq!(refs(&dir, "shapes.width"), ["src/main.sq:19", "src/main.sq:19", "src/shapes.sq:1", "src/shapes.sq:36"]);
    assert_eq!(refs(&dir, "other.width"), ["src/main.sq:19", "src/other.sq:1"]);
    // The trait's method, its impl, the default body, a bound and the qualified call.
    assert_eq!(refs(&dir, "Shape.size").len(), 7);
    // A field is not the local or the parameter of its name, nor what a string says.
    assert_eq!(refs(&dir, "Cart.total").len(), 4);
    assert_eq!(refs(&dir, "Sq.side").len(), 7);
    // A case written alone in a pattern.
    assert_eq!(refs(&dir, "Color.Red").len(), 4);
    let o = common::siq_in(&dir, &["query", "refs", "width"]);
    assert_eq!(o.status, 1, "{}", o.stdout);
    for name in ["main.sq", "other.width", "shapes.width"] {
        assert!(o.stderr.contains(name), "{name}: {}", o.stderr);
    }
    let o = common::siq_in(&dir, &["query", "refs", "nothing"]);
    assert_eq!(o.status, 1, "{}", o.stdout);
    let o = common::siq_in(&dir, &["query", "refs", "Sq.side", "--json"]);
    let v = common::json::parse(&o.stdout).unwrap();
    assert_eq!(v.get("complete").cloned(), Some(common::json::Value::Bool(true)), "{}", o.stdout);
    assert_eq!(v.get("refs").unwrap().as_array().unwrap().len(), 7, "{}", o.stdout);
}

#[test]
fn rename_changes_that_declaration_alone() {
    let dir = shop("rename");
    rename_ok(&dir, "shapes.width", "breadth");
    assert!(read(&dir, "src/main.sq").contains("shapes.breadth() + sh.breadth() + other.width()"));
    assert!(read(&dir, "src/shapes.sq").contains("v + x.twice() + breadth()"));
    assert_eq!(read(&dir, "src/other.sq"), OTHER);
    rename_ok(&dir, "Shape.size", "extent");
    let shapes = read(&dir, "src/shapes.sq");
    assert!(shapes.contains("fn extent(self) -> Int {\n        self.side") && shapes.contains("self.extent() * 2"), "{shapes}");
    assert!(read(&dir, "src/main.sq").contains("shapes.Shape.extent(q) + q.extent() + q.side"));
    rename_ok(&dir, "Sq.side", "edge");
    assert!(read(&dir, "src/shapes.sq").contains("Sq{edge: side}"));
    rename_ok(&dir, "Color.Red", "Rose");
    assert!(read(&dir, "src/shapes.sq").contains("Rose => 1"));
    rename_ok(&dir, "shapes.Sq", "Square");
    rename_ok(&dir, "shapes.Shape", "Figure");
    rename_ok(&dir, "shapes.Color", "Tint");
    // The shorthand of a field and of a local: each is written out, and strings and comments stay.
    rename_ok(&dir, "Cart.total", "sum");
    let main = read(&dir, "src/main.sq");
    assert!(main.contains("Cart{sum: total, count: 1}") && main.contains("let Cart{sum: total, count} = c"), "{main}");
    assert!(main.contains("print(\"total={total} width={width()} {c.sum}\") // total width Sq.side"), "{main}");
}

#[test]
fn rename_refuses_what_would_change_the_meaning() {
    let dir = shop("refused");
    rename_refused(&dir, &FILES, "Color.Red", "Green", "would change what the program means");
    rename_refused(&dir, &FILES, "Cart.total", "count", "would change what the program means");
    rename_refused(&dir, &FILES, "shapes.Sq", "Color", "would change what the program means");
    rename_refused(&dir, &FILES, "main.width", "main", "would change what the program means");
    rename_refused(&dir, &FILES, "main", "start", "entry of the program");
    rename_refused(&dir, &FILES, "shapes.width", "match", "word of the language");
    rename_refused(&dir, &FILES, "shapes.width", "some", "built-in");
    rename_refused(&dir, &FILES, "shapes.width", "2x", "not an identifier");
    rename_refused(&dir, &FILES, "shapes.Sq", "square", "uppercase");
    rename_refused(&dir, &FILES, "width", "w", "names 3 things");
}

#[test]
fn a_local_that_would_capture_another_name_is_refused() {
    let main = "fn helper() -> Int {\n    10\n}\n\nfn scale(n: Int) -> Int {\n    let k = 2\n    n * k + helper()\n}\n\nfn main() {\n    print(scale(3))\n}\n";
    let dir = package("capture", &[("src/main.sq", main)]);
    rename_refused(&dir, &["src/main.sq"], "scale.k", "helper", "would change what the program means");
    rename_refused(&dir, &["src/main.sq"], "scale.k", "n", "would change what the program means");
    rename_ok(&dir, "scale.k", "factor");
    assert!(read(&dir, "src/main.sq").contains("n * factor + helper()"));
    // By place.
    rename_ok(&dir, "src/main.sq:5:10", "value");
    assert!(read(&dir, "src/main.sq").contains("fn scale(value: Int)"));
}

#[test]
fn methods_of_two_traits_and_of_the_type_are_apart() {
    let main = "trait Area {\n    fn area(self) -> Int\n}\n\ntrait Named {\n    fn area(self) -> Str\n}\n\nstruct Tile {\n    side: Int\n}\n\nimpl Tile {\n    fn kind(self) -> Int {\n        1\n    }\n}\n\nimpl Area for Tile {\n    fn area(self) -> Int {\n        self.side\n    }\n}\n\nimpl Named for Tile {\n    fn area(self) -> Str {\n        \"tile\"\n    }\n}\n\nimpl Show for Tile {\n    fn show(self) -> Str {\n        \"Tile({self.side})\"\n    }\n}\n\nfn total[T: Area](x: T) -> Int {\n    x.area()\n}\n\nfn main() {\n    let t = Tile{side: 2}\n    print(Area.area(t) + total(t) + t.kind())\n    print(Named.area(t))\n    print(t)\n}\n";
    let dir = package("traits", &[("src/main.sq", main)]);
    rename_refused(&dir, &["src/main.sq"], "Tile.show", "fmt", "required by a trait of the library");
    rename_refused(&dir, &["src/main.sq"], "area", "size", "names 2 things");
    rename_ok(&dir, "Named.area", "title");
    let now = read(&dir, "src/main.sq");
    assert!(now.contains("fn title(self) -> Str") && now.contains("print(Named.title(t))") && now.contains("print(Area.area(t)"), "{now}");
    rename_ok(&dir, "Area.area", "size");
    let now = read(&dir, "src/main.sq");
    assert!(now.contains("x.size()") && now.contains("fn size(self) -> Int {\n        self.side"), "{now}");
}

#[test]
fn types_of_one_name_in_two_modules_are_apart() {
    let a = "pub struct Shape {\n    pub n: Int\n}\n\nimpl Shape {\n    pub fn get(self) -> Int {\n        self.n\n    }\n}\n\npub enum Kind {\n    Box{max: Int}\n    Empty\n}\n\npub fn pick(k: Kind) -> Int {\n    match k {\n        Box{max} => max\n        Empty => 0\n    }\n}\n";
    let b = "pub struct Shape {\n    pub n: Int\n}\n\nimpl Shape {\n    pub fn get(self) -> Int {\n        self.n + 1\n    }\n}\n";
    let main = "use pkg.a\nuse pkg.b\n\nfn main() {\n    print(a.Shape{n: 1}.get() + b.Shape{n: 2}.get())\n    print(a.pick(a.Kind.Box{max: 2}))\n}\n";
    let lib = "use pkg.a\n\npub fn one() -> Int {\n    a.Shape{n: 1}.get()\n}\n\ntest \"one\" {\n    assert a.Shape{n: 1}.get() == 1\n}\n";
    let dir = package("modules", &[("src/a.sq", a), ("src/b.sq", b), ("src/main.sq", main), ("src/lib.sq", lib)]);
    rename_ok(&dir, "a.Shape.get", "fetch");
    rename_ok(&dir, "a.Shape.n", "value");
    rename_ok(&dir, "a.Kind.Box.max", "limit");
    assert_eq!(read(&dir, "src/b.sq"), b);
    assert!(read(&dir, "src/main.sq").contains("a.Shape{value: 1}.fetch() + b.Shape{n: 2}.get()"), "{}", read(&dir, "src/main.sq"));
    // The library beside `main` is a program of its own, with its tests.
    assert!(read(&dir, "src/lib.sq").contains("assert a.Shape{value: 1}.fetch() == 1"), "{}", read(&dir, "src/lib.sq"));
    assert!(read(&dir, "src/a.sq").contains("Box{limit: max} => max"), "{}", read(&dir, "src/a.sq"));
    let o = common::siq_in(&dir, &["test", "src/lib.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_dry_run_writes_nothing_and_shows_the_patch() {
    let dir = shop("dry");
    let o = common::siq_in(&dir, &["rename", "shapes.width", "breadth", "--dry-run"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stdout.contains("--- src/shapes.sq") && o.stdout.contains("-pub fn width() -> Int {") && o.stdout.contains("+pub fn breadth() -> Int {"), "{}", o.stdout);
    let o = common::siq_in(&dir, &["rename", "shapes.width", "breadth", "--dry-run", "--json"]);
    let v = common::json::parse(&o.stdout).unwrap();
    assert_eq!(v.get("renamed").cloned(), Some(common::json::Value::Bool(false)), "{}", o.stdout);
    assert_eq!(v.get("edits").unwrap().as_array().unwrap().len(), 4, "{}", o.stdout);
    assert_eq!((read(&dir, "src/main.sq"), read(&dir, "src/shapes.sq")), (MAIN.to_string(), SHAPES.to_string()));
}

#[test]
fn a_program_with_errors_is_renamed_only_where_every_use_is_known() {
    // An error that has nothing to do with the name: the same finding stands before and after.
    let main = "fn twice(n: Int) -> Int {\n    n * 2\n}\n\nfn bad() -> Int {\n    \"x\"\n}\n\nfn main() {\n    print(twice(bad()))\n}\n";
    let dir = package("errors", &[("src/main.sq", main)]);
    let before = common::siq_in(&dir, &["check"]).stderr;
    let o = common::siq_in(&dir, &["rename", "twice", "double"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert_eq!(common::siq_in(&dir, &["check"]).stderr.replace("double", "twice"), before);
    // A value of no known type: `.total` may be the field.
    let main = "struct Cart {\n    total: Int\n}\n\nfn main() {\n    let c = Cart{total: 1}\n    let d = missing()\n    print(c.total + d.total)\n}\n";
    let dir = package("unsure", &[("src/main.sq", main)]);
    rename_refused(&dir, &["src/main.sq"], "Cart.total", "sum", "does not say what it means");
    let o = common::siq_in(&dir, &["query", "refs", "Cart.total", "--json"]);
    assert_eq!(common::json::parse(&o.stdout).unwrap().get("complete").cloned(), Some(common::json::Value::Bool(false)), "{}", o.stdout);
    // Syntax errors: nothing is read.
    let dir = package("syntax", &[("src/main.sq", "fn f( {\n}\n\nfn main() {\n}\n")]);
    rename_refused(&dir, &["src/main.sq"], "f", "g", "E01");
}
