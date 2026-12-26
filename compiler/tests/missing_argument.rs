//! A parameter added to a function (9.1074): the calls that lack it are one E0404 with one patch, not one error each.

mod common;

use std::path::PathBuf;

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

fn count(text: &str, what: &str) -> usize {
    text.matches(what).count()
}

const LIB: &str = "pub fn price(n: Int, unit: Str, tax: Int) -> Int {\n    n + unit.len() + tax\n}\n\npub struct Box {\n    pub n: Int\n}\n\nimpl Box {\n    pub fn grow(self, by: Int, name: Str) -> Int {\n        self.n + by + name.len()\n    }\n}\n";

#[test]
fn the_calls_of_one_function_are_one_error_with_one_patch() {
    // `price` got `unit` in the middle, `grow` got `by` in front: the arguments that stand tell where.
    let main = "use pkg.m\n\nfn main() {\n    let rate = 3\n    print(m.price(1, rate))\n    print(m.price(2, 4))\n    let b = m.Box{n: 1}\n    print(b.grow(\"x\") + b.grow(\"y\"))\n}\n";
    let other = "use pkg.m\n\npub fn other() -> Int {\n    m.price(5, 6)\n}\n";
    let dir = package("one-error", &[("src/m.sq", LIB), ("src/main.sq", main), ("src/n.sq", other)]);
    let out = common::siq_in(&dir, &["check"]);
    assert_eq!(out.status, 1);
    assert_eq!(count(&out.stderr, "error[E0404]"), 2, "{}", out.stderr);
    assert!(out.stderr.contains("3 calls lack it") && out.stderr.contains("src/n.sq:4:5"), "{}", out.stderr);
    assert!(out.stderr.contains("2 calls lack it"), "{}", out.stderr);
    // The arguments that stand are not reported as of the wrong type.
    assert_eq!(count(&out.stderr, "E0400"), 0, "{}", out.stderr);
    let o = common::siq_in(&dir, &["fix", "--all"]);
    let main = std::fs::read_to_string(dir.join("src/main.sq")).unwrap();
    let other = std::fs::read_to_string(dir.join("src/n.sq")).unwrap();
    assert!(main.contains("m.price(1,todo(),rate)") && main.contains("m.price(2,todo(),4)"), "{main}{}", o.stderr);
    assert!(main.contains("b.grow(todo(),\"x\")+b.grow(todo(),\"y\")"), "{main}");
    assert!(other.contains("m.price(5,todo(),6)"), "{other}");
}

#[test]
fn calls_of_two_functions_of_one_name_and_calls_short_by_more_are_apart() {
    let a = "pub fn area(w: Int, h: Int) -> Int {\n    w * h\n}\n";
    let b = "pub fn area(w: Int, h: Int) -> Int {\n    w + h\n}\n";
    let main = "use pkg.a\nuse pkg.b\n\nfn f(x: Int, y: Int, z: Int) -> Int {\n    x + y + z\n}\n\nfn main() {\n    print(a.area(1) + b.area(2))\n    print(f(1) + f(1, 2))\n}\n";
    let dir = package("apart", &[("src/a.sq", a), ("src/b.sq", b), ("src/main.sq", main)]);
    let out = common::siq_in(&dir, &["check"]);
    assert_eq!(out.status, 1);
    assert_eq!(count(&out.stderr, "error[E0404]"), 4, "{}", out.stderr);
    assert!(!out.stderr.contains("calls lack it"), "{}", out.stderr);
}

#[test]
fn one_place_is_chosen_for_all_the_calls_of_a_function() {
    // `unit` was added in the middle. Only the literal calls tell; the calls with a field, a call or a method call
    // follow them, in the same patch.
    let main = "struct B {\n    n: Int\n}\n\nfn price(n: Int, unit: Str, tax: Int) -> Int {\n    n + unit.len() + tax\n}\n\nfn five() -> Int {\n    5\n}\n\nfn main() {\n    let b = B{n: 1}\n    print(price(b.n, five()))\n    print(price(1, 2))\n    print(price(price(b.n, b.n), \"a\".len()))\n}\n";
    let dir = common::program("main.sq", main);
    let out = common::siq_in(&dir, &["check", "--brief", "main.sq"]);
    assert_eq!(out.status, 1);
    let all = format!("{}{}", out.stdout, out.stderr);
    assert_eq!(count(&all, "E0404"), 1, "{all}");
    assert_eq!(count(&all, "E0400"), 0, "{all}");
    assert_eq!(count(&all, "todo(), "), 0, "{all}");
    common::siq_in(&dir, &["fix", "--all", "main.sq"]);
    let text = std::fs::read_to_string(dir.join("main.sq")).unwrap();
    for call in ["price(b.n,todo(),five())", "price(1,todo(),2)", "price(price(b.n,todo(),b.n),todo(),\"a\".len())"] {
        assert!(text.contains(call), "{call}: {text}");
    }
}

#[test]
fn a_parameter_that_cannot_be_the_last_is_not_put_last() {
    // Two places fit `join(1, "x")`, and the last is not one of them.
    let main = "fn join(a: Int, b: Int, s: Str) -> Int {\n    a + b + s.len()\n}\n\nfn one(a: Int, b: Int) -> Int {\n    a + b\n}\n\nfn main() {\n    print(join(1, \"x\"))\n    print(one(one(1)))\n}\n";
    let dir = common::program("main.sq", main);
    common::siq_in(&dir, &["fix", "--all", "main.sq"]);
    let text = std::fs::read_to_string(dir.join("main.sq")).unwrap();
    assert!(text.contains("join(1,todo(),\"x\")"), "{text}");
    assert!(text.contains("one(one(1,todo()),todo())"), "{text}");
}

#[test]
fn wrong_calls_of_a_library_function_stay_apart() {
    let main = "use std.math\n\nfn main() {\n    print(math.gcd(1))\n    print(math.gcd(2))\n}\n";
    let dir = common::program("main.sq", main);
    let out = common::siq_in(&dir, &["check", "main.sq"]);
    assert_eq!(count(&out.stderr, "error[E0404]"), 2, "{}", out.stderr);
}
