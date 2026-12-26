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
