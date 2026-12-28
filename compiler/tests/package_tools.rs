//! Package tooling that answered wrongly without saying so (DK11, DK12): `fix` on the files of a package.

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
    std::fs::read_to_string(dir.join(name)).unwrap().replace("\r\n", "\n")
}

/// A trait of one module implemented for a struct of another whose field has a name close to the method's: a file alone
/// does not know the method and takes it for the field.
const RATES: &str = "pub trait Source {\n    fn rate(self, code: Str) -> Opt[Int]\n}\n\npub fn twice(n: Int) -> Int {\n    n * 2\n}\n";
const MAIN: &str = "use pkg.rates\n\nstruct Table {\n    rates: List[Int]\n}\n\nimpl rates.Source for Table {\n    fn rate(self, code: Str) -> Opt[Int] {\n        if code == \"USD\" {\n            return some(self.rates[0])\n        }\n        none\n    }\n}\n\nfn main() {\n    let table = Table{rates: [21]}\n    print(rates.twice(table.rate(\"USD\").unwrap_or(0)))\n}\n";

#[test]
fn fix_leaves_a_correct_package_as_it_is() {
    let dir = package("fix-correct", &[("src/main.sq", MAIN), ("src/rates.sq", RATES)]);
    for cmd in [&["fix", "--all", "src/main.sq"][..], &["fix", "--all"], &["fix", "src/main.sq"], &["fix", "--all"]] {
        let o = common::siq_in(&dir, cmd);
        assert_eq!(o.status, 0, "{cmd:?}: {}", o.stderr);
        assert!(o.stderr.contains("src/main.sq: 0 fixes applied, 0 errors left"), "{cmd:?}: {}", o.stderr);
        assert_eq!(read(&dir, "src/main.sq"), MAIN, "{cmd:?}");
        assert_eq!(read(&dir, "src/rates.sq"), RATES, "{cmd:?}");
    }
    // A dry run prints each file once.
    let o = common::siq_in(&dir, &["fix", "--all", "--dry-run"]);
    assert_eq!(o.stdout.matches("impl rates.Source for Table").count(), 1, "{}", o.stdout);
}

#[test]
fn fix_of_a_package_with_an_error_elsewhere_leaves_the_correct_file() {
    let wrong = "pub fn bad() -> Int {\n    \"x\"\n}\n";
    for other in [wrong, "pub fn bad( -> Int {\n    1\n}\n"] {
        let dir = package("fix-elsewhere", &[("src/main.sq", MAIN), ("src/rates.sq", RATES), ("src/other.sq", other)]);
        let o = common::siq_in(&dir, &["fix", "--all", "src/main.sq"]);
        assert_eq!(o.status, 1, "{}", o.stderr);
        assert!(o.stderr.contains("left (in src/other.sq"), "{}", o.stderr);
        assert_eq!(read(&dir, "src/main.sq"), MAIN);
    }
}

#[test]
fn fix_still_repairs_a_real_typo_across_modules() {
    let typo = MAIN.replace("rates.twice(", "rates.twise(");
    let dir = package("fix-typo", &[("src/main.sq", &typo), ("src/rates.sq", RATES)]);
    let o = common::siq_in(&dir, &["fix", "--all", "src/main.sq"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(o.stderr.contains("src/main.sq: 1 fix applied, 0 errors left"), "{}", o.stderr);
    assert!(read(&dir, "src/main.sq").contains("rates.twice("), "{}", read(&dir, "src/main.sq"));
    // And it has nothing left to do the next time.
    let o = common::siq_in(&dir, &["fix", "--all"]);
    assert!(o.stderr.contains("src/main.sq: 0 fixes applied") && !o.stderr.contains("1 fix "), "{}", o.stderr);
}

/// An effect that a module's function has through another module is not "never performed": a file alone took it away and the
/// package put it back, on every run.
#[test]
fn fix_says_nothing_was_applied_once_the_package_is_fixed() {
    let disk = "pub fn has(path: Str) -> Bool !fs {\n    fs.exists(path)\n}\n";
    let main = "use pkg.disk\n\nfn main() !fs {\n    print(disk.has(\"nothing\"))\n}\n";
    let user = "use pkg.disk\n\npub fn both(a: Str) -> Bool !fs {\n    disk.has(a)\n}\n";
    let dir = package("fix-twice", &[("src/main.sq", main), ("src/disk.sq", disk), ("src/user.sq", user)]);
    for _ in 0..2 {
        let o = common::siq_in(&dir, &["fix", "--all"]);
        assert_eq!(o.status, 0, "{}", o.stderr);
        assert!(o.stderr.matches("0 fixes applied, 0 errors left").count() == 3, "{}", o.stderr);
    }
    assert_eq!(read(&dir, "src/user.sq"), user);
}

#[test]
fn fix_checks_a_lib_beside_main_as_a_program_of_its_own() {
    let lib = "pub fn five() -> Int {\n    let n = 5\n    m + n\n}\n";
    let dir = package("fix-lib", &[("src/main.sq", "fn main() {\n    print(1)\n}\n"), ("src/lib.sq", lib)]);
    let o = common::siq_in(&dir, &["fix"]);
    assert_eq!(o.status, 1, "{}", o.stderr);
    assert!(o.stderr.contains("src/lib.sq: 0 fixes applied, 1 error left"), "{}", o.stderr);
}

#[test]
fn callers_answers_for_the_whole_package() {
    let rates = "pub fn convert(n: Int) -> Int {\n    n * 2\n}\n\npub fn unused() -> Int {\n    1\n}\n\npub struct Box {\n    pub n: Int\n}\n\nimpl Box {\n    pub fn get(self) -> Int {\n        self.n\n    }\n}\n";
    let basket = "use pkg.rates\n\npub fn total(n: Int) -> Int {\n    rates.convert(n) + rates.Box{n: 1}.get()\n}\n";
    let main = "use pkg.basket\nuse pkg.rates as r\n\nfn main() {\n    print(basket.total(1) + r.convert(2))\n}\n";
    let lib = "use pkg.rates\n\npub fn api() -> Int {\n    rates.convert(9)\n}\n";
    let dir = package("callers", &[("src/main.sq", main), ("src/rates.sq", rates), ("src/basket.sq", basket), ("src/lib.sq", lib)]);
    for args in [["src/rates.sq", "convert"], ["src/basket.sq", "rates.convert"], ["src/main.sq", "r.convert"], ["src/lib.sq", "convert"]] {
        let o = common::siq_in(&dir, &["query", "callers", args[0], args[1]]);
        assert_eq!(o.status, 0, "{args:?}: {}", o.stderr);
        assert_eq!(o.stdout.lines().count(), 3, "{args:?}: {}{}", o.stdout, o.stderr);
        for file in ["src/main.sq:5:", "src/basket.sq:4:", "src/lib.sq:4:"] {
            assert!(o.stdout.contains(file), "{args:?}: {file}: {}", o.stdout);
        }
    }
    let o = common::siq_in(&dir, &["query", "callers", "src/rates.sq", "Box.get"]);
    assert!(o.stdout.contains("src/basket.sq:4:"), "{}{}", o.stdout, o.stderr);
    let o = common::siq_in(&dir, &["query", "callers", "src/rates.sq", "unused"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, ""), "{}", o.stderr);
    assert!(o.stderr.contains("no uses of `unused`"), "{}", o.stderr);
    for name in ["convrt", "Box.gte", "rates.nothing"] {
        let o = common::siq_in(&dir, &["query", "callers", "src/rates.sq", name]);
        assert_eq!(o.status, 1, "{name}: {}{}", o.stdout, o.stderr);
        assert!(!o.stderr.contains("no uses"), "{name}: {}", o.stderr);
    }
}

/// `siq semver` of `new` at version 1.1.0 against a release 1.0.0 of `old` (`src/lib.sq`).
fn semver(dir: &Path, old: &str, new: &str) -> common::Out {
    let toml = |v: &str| format!("[package]\nname = \"shop\"\nversion = \"{v}\"\nedition = \"2027\"\n\n[caps]\nallow = [\"fs\"]\n");
    let _ = std::fs::remove_file(dir.join("siq.lock"));
    std::fs::write(dir.join("siq.toml"), toml("1.0.0")).unwrap();
    std::fs::write(dir.join("src/lib.sq"), old).unwrap();
    for (src, at) in [(old, "1.0.0"), (new, "1.1.0")] {
        std::fs::write(dir.join("src/lib.sq"), src).unwrap();
        std::fs::write(dir.join("siq.toml"), toml(at)).unwrap();
        let o = common::siq_in(dir, &["check"]);
        assert_eq!(o.status, 0, "{src}: {}", o.stderr);
        if at == "1.0.0" {
            let o = common::siq_in(dir, &["lock", "--release"]);
            assert_eq!(o.status, 0, "{}", o.stderr);
        }
    }
    common::siq_in(dir, &["semver"])
}

const EQ_A: &str = "@derive(Eq)\npub struct A {\n    pub a: Int\n}\n";
const EQ_B: &str = "@derive(Eq)\npub struct B {\n    pub a: Int\n}\n";
const SHOWN: &str = "pub struct T {\n    pub a: Int\n}\n\nimpl Show for T {\n    fn show(self) -> Str {\n        \"t\"\n    }\n}\n";

#[test]
fn semver_sees_each_derived_impl_and_a_removed_impl() {
    let dir = package("semver-impls", &[]);
    let grown = "@derive(Eq)\npub struct A {\n    pub a: Int\n    pub b: Int\n}\n";
    for (old, new, line) in [
        (format!("{EQ_A}\n{EQ_B}"), format!("{grown}\n{EQ_B}"), "changed: lib: pub struct A"),
        (format!("{EQ_A}\n{EQ_B}"), EQ_B.to_string(), "removed: lib: impl Eq for A, lib: pub struct A"),
        (EQ_A.to_string(), "pub struct A {\n    pub a: Int\n}\n".to_string(), "removed: lib: impl Eq for A"),
        (SHOWN.to_string(), "pub struct T {\n    pub a: Int\n}\n".to_string(), "removed: lib: impl Show for T"),
        ("pub trait Size {\n    fn size(self) -> Int\n}\n\nimpl Size for Int {\n    fn size(self) -> Int {\n        8\n    }\n}\n".to_string(), "pub trait Size {\n    fn size(self) -> Int\n}\n".to_string(), "removed: lib: impl Size for Int"),
    ] {
        let o = semver(&dir, &old, &new);
        assert_eq!(o.status, 1, "{new}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("needs a major bump") && o.stderr.contains(line), "{new}: {}", o.stderr);
    }
    // The derive written out by hand is the same promise.
    let by_hand = "pub struct A {\n    pub a: Int\n}\n\nimpl Eq for A {\n    fn eq(self, other: A) -> Bool {\n        self.a == other.a\n    }\n}\n";
    let o = semver(&dir, EQ_A, by_hand);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

fn one(sig: &str, body: &str) -> String {
    format!("pub fn f({sig} {{\n    {body}\n}}\n")
}

/// Each row that breaks nobody stands next to the change that does.
#[test]
fn semver_asks_for_a_major_version_only_where_a_caller_or_implementor_may_fail() {
    let dir = package("semver-rules", &[]);
    let private = |ty: &str, v: &str| format!("pub struct R {{\n    pub a: Int\n    priv h: {ty}\n}}\n\npub fn mk() -> R {{\n    R{{a: 1, h: {v}}}\n}}\n");
    let open = "pub struct R {\n    pub a: Int\n}\n".to_string();
    let effect = "pub fn f() -> Bool !fs {\n    fs.exists(\"a\")\n}\n".to_string();
    let pure = "pub fn f() -> Bool {\n    true\n}\n".to_string();
    let tr = |m: &str| format!("pub trait A {{\n    fn a(self) -> Int\n{m}}}\n");
    let c = |clause: &str| one(&format!("c: Int) -> Int {clause}"), "c");
    // (old, new, what `semver` says about version 1.1.0: nothing to bump, a minor step, a major one)
    let rows: Vec<(String, String, &str)> = vec![
        (private("Int", "2"), private("Str", "\"x\""), "none"),
        (open.clone(), "pub struct R {\n    pub a: Int\n    priv h: Int\n}\n".to_string(), "major"),
        (one("c: Int) -> Int", "c"), one("cents: Int) -> Int", "cents"), "none"),
        (one("a: Int, b: Int) -> Int", "a - b"), one("b: Int, a: Int) -> Int", "b - a"), "major"),
        (c("requires c > 0"), c("requires c >= 0"), "minor"),
        (c("requires c >= 0"), c("requires 0 <= c"), "none"),
        (c("requires c > 0 and c < 10"), c("requires c > 0"), "minor"),
        (c("requires c >= 0"), c("requires c > 0"), "major"),
        (c(""), c("requires c > 0"), "major"),
        (c(""), c("!nopanic"), "minor"),
        (c("!nopanic"), c(""), "major"),
        (c(""), c("ensures |r| r == c"), "minor"),
        (c("ensures |r| r == c"), c(""), "major"),
        (effect.clone(), pure.clone(), "minor"),
        (pure, effect, "major"),
        (tr(""), tr("    fn b(self) -> Int {\n        1\n    }\n"), "minor"),
        (tr(""), tr("    fn b(self) -> Int\n"), "major"),
        (tr("    fn b(self) -> Int {\n        1\n    }\n"), tr("    fn b(self) -> Int\n"), "major"),
    ];
    for (old, new, want) in rows {
        let o = semver(&dir, &old, &new);
        let got = if o.stderr.contains("needs a major bump") { "major" } else if o.stdout.contains("0 item(s) removed or changed, 0 added\n") { "none" } else { "minor" };
        assert_eq!(got, want, "{old}---\n{new}---\n{}{}", o.stdout, o.stderr);
    }
}

#[test]
fn publish_refuses_a_package_that_does_not_check() {
    let dir = common::scratch("publish-check");
    let pkg = dir.join("lib");
    let reg = dir.join("reg");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"shoplib\"\nversion = \"1.0.0\"\nedition = \"2027\"\n").unwrap();
    let publish = || common::siq_in(&pkg, &["pkg", "publish", "--registry", reg.to_str().unwrap()]);
    let good = "pub fn f(a: Int) -> Int {\n    a\n}\n";
    let bad = "pub fn f(a: Str) -> Int {\n    a.nope()\n}\n";
    // With and without a `main.sq` beside the library.
    for main in [false, true] {
        if main {
            std::fs::write(pkg.join("src/main.sq"), "fn main() {\n    print(1)\n}\n").unwrap();
        }
        std::fs::write(pkg.join("src/lib.sq"), bad).unwrap();
        let o = publish();
        assert_ne!(o.status, 0, "{}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("nothing was published"), "{}", o.stderr);
        assert!(!reg.join("index").exists(), "the registry was written");
    }
    std::fs::write(pkg.join("src/lib.sq"), good).unwrap();
    let o = publish();
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

#[test]
fn a_struct_of_another_module_is_taken_apart() {
    let shapes = "pub struct Line {\n    pub name: Str\n    pub cents: Int\n}\n";
    let main = "use pkg.shapes as b\n\nfn main() {\n    let l = b.Line{name: \"tea\", cents: 2}\n    let b.Line{name, cents} = l\n    match l {\n        b.Line{cents: c, ..} => print(\"{name} {cents + c}\")\n    }\n}\n";
    let dir = package("struct-pattern", &[("src/main.sq", main), ("src/shapes.sq", shapes)]);
    let o = common::siq_in(&dir, &["run"]);
    assert_eq!((o.status, o.stdout.as_str()), (0, "tea 4\n"), "{}", o.stderr);
    // A field added is still an error of the pattern that does not name it.
    std::fs::write(dir.join("src/shapes.sq"), shapes.replace("cents: Int\n", "cents: Int\n    pub code: Int\n")).unwrap();
    let o = common::siq_in(&dir, &["check"]);
    assert!(o.stderr.contains("E0402"), "{}", o.stderr);
}

/// What callers can reach is recorded, whatever name the module that adds it uses for it, and what they cannot is not.
#[test]
fn semver_sees_what_a_private_name_does_not_hide() {
    let dir = package("semver-shown", &[("src/other.sq", "pub struct Ty {\n    pub x: Int\n}\n\npub struct Tz {\n    pub x: Int\n}\n\npub trait Tr {\n    fn t(self) -> Int\n}\n\npub(pkg) struct PS {\n    pub x: Int\n}\n")]);
    let method = |head: &str, name: &str| format!("impl {head} {{\n    pub fn {name}(self) -> Int {{\n        1\n    }}\n}}\n\n");
    let same = "use pkg.other\n\nstruct Ty {\n    y: Int\n}\n\ntrait Tr {\n    fn z(self) -> Int\n}\n\n";
    let alias = "use pkg.other\n\ntype A = other.Ty\n\n";
    let shown = |fields: &str, value: &str| format!("struct P {{\n{fields}}}\n\npub type Q = P\n\npub fn mk() -> Q {{\n    P {{ {value} }}\n}}\n\n");
    let p = shown("    pub x: Int\n", "x: 1");
    let deep = "struct In {\n    pub v: Int\n}\n\nstruct P {\n    pub p: In\n}\n\npub type Q = P\n\npub fn mk() -> Q {\n    P { p: In { v: 1 } }\n}\n\n";
    let uses = |of: &str| format!("type A = {of}\n\npub fn f(a: A) {{\n}}\n");
    let hidden = "struct H {\n    x: Int\n}\n\npub enum Kind {\n    H\n    I\n}\n\n";
    let impl_tr = "impl other.Tr for other.Ty {\n    fn t(self) -> Int {\n        self.x\n    }\n}\n";
    // A signature with the type of another module, beside a private type of the same name.
    let beside = |head: &str, sig: &str, field: &str, name: &str| format!("{head}struct {name} {{\n    y: {field}\n}}\n\npub fn f({sig}) -> Int {{\n    1\n}}\n");
    let rows: Vec<(String, String, &str)> = vec![
        (beside("use pkg.other\n\n", "t: other.Ty", "Int", "Ty"), beside("use pkg.other\n\n", "t: other.Ty", "Str", "Ty"), ""),
        (beside("use std.fs\n\n", "t: fs.Err", "Int", "Err"), beside("use std.fs\n\n", "t: fs.Err", "Str", "Err"), ""),
        // A type that the package keeps to itself, shown by another module of it, by the name that module has for the first one.
        ("use pkg.other as o\n\npub type Open = o.PS\n\nimpl o.PS {\n    pub fn extra(self) -> Int {\n        1\n    }\n}\n".to_string(), "use pkg.other as o\n\npub type Open = o.PS\n".to_string(), "removed: lib: impl o::PS.extra"),
        // The type and the trait of another module, under names this module has for its own.
        (format!("{same}{}", method("other.Ty", "extra")), same.to_string(), "removed: lib: impl other::Ty.extra"),
        (format!("{same}{impl_tr}"), same.to_string(), "removed: lib: impl other::Tr for other::Ty"),
        // Through a private alias, and the alias turned to another type.
        (format!("{alias}{}", method("A", "extra")), alias.to_string(), "removed: lib: impl A.extra"),
        (format!("{alias}{}", method("A", "extra")), format!("{}{}", alias.replace("other.Ty", "other.Tz"), method("A", "extra")), "changed: lib: type A"),
        (uses("Int"), uses("Str"), "changed: lib: type A"),
        // A private type shown on purpose, with its methods, its fields and what these show in turn.
        (format!("{p}{}", method("P", "extra")), p.clone(), "removed: lib: impl P.extra"),
        (p.clone(), shown("    pub y: Int\n", "y: 1"), "changed: lib: struct P"),
        (format!("{deep}{}", method("In", "extra")), deep.to_string(), "removed: lib: impl In.extra"),
        // Nobody outside writes its literal, so a field more breaks nobody; and it may become public.
        (p.clone(), shown("    pub x: Int\n    pub y: Int\n", "x: 1, y: 2"), ""),
        (p.clone(), p.replace("struct P", "pub struct P"), ""),
        (p.replace("struct P", "pub struct P"), p.clone(), "removed: lib: pub struct P"),
        // What nothing public shows stays out, a variant of the same name too.
        (format!("{hidden}{}", method("H", "extra")), hidden.to_string(), ""),
    ];
    for (old, new, line) in rows {
        let o = semver(&dir, &old, &new);
        if line.is_empty() {
            assert_eq!(o.status, 0, "{old}---\n{new}---\n{}{}", o.stdout, o.stderr);
        } else {
            assert!(o.status == 1 && o.stderr.contains("needs a major bump") && o.stderr.contains(line), "{line}: {old}---\n{new}---\n{}{}", o.stdout, o.stderr);
        }
    }
    // The fields of such a type are recorded in its own module.
    std::fs::write(dir.join("src/lib.sq"), "use pkg.other as o\n\npub type Open = o.PS\n").unwrap();
    assert_eq!(common::siq_in(&dir, &["lock", "--release"]).status, 0);
    let lock = std::fs::read_to_string(dir.join("siq.lock")).unwrap();
    assert!(lock.contains("other: struct PS\t") && lock.contains("F x: Int"), "{lock}");
}
