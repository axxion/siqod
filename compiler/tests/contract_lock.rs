//! `siq semver --contracts OLD NEW`: what two versions of a package promise. A guarantee that got weaker, a new `requires` and
//! new `unsafe` or `extern` end with status 1; a version that cannot be read with status 2.

mod common;

use std::path::PathBuf;

fn package(dir: &std::path::Path, name: &str, source: &str) -> PathBuf {
    let root = dir.join(name);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("siq.toml"), "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(root.join("src/main.sq"), source).unwrap();
    root
}

const BASE: &str = "/// r\npub struct R {\n    lo: Int\n    hi: Int\n    invariant lo <= hi\n}\n/// a\npub fn a(x: Int, y: Int) -> Int\n    requires x > 0 and y > 0\n    ensures |r| r >= x\n{\n    x + y\n}\nfn helper(n: Int) -> Int\n    requires n > 0\n{\n    n\n}\nfn main() {}\n";

/// The status and the text of the comparison of `BASE` with `BASE` edited by `from` -> `to`.
fn changed(dir: &std::path::Path, name: &str, from: &str, to: &str) -> (i32, String) {
    assert!(BASE.contains(from), "{from}");
    let old = package(dir, "old", BASE);
    let new = package(dir, name, &BASE.replacen(from, to, 1));
    let o = common::siq_in(dir, &["semver", "--contracts", old.to_str().unwrap(), new.to_str().unwrap()]);
    (o.status, o.stdout + &o.stderr)
}

#[test]
fn every_change_of_a_guarantee_is_reported_with_its_status() {
    let dir = common::scratch("contract-lock");
    let cases = [
        ("same", "x + y", "x + y", 0, "0 weakened or breaking, 0 other"),
        ("renamed", "pub fn a(x: Int, y: Int) -> Int\n    requires x > 0 and y > 0\n    ensures |r| r >= x\n{\n    x + y", "pub fn a(p: Int, q: Int) -> Int\n    requires p > 0 // one\n    requires q > 0\n    ensures |s| s >= p\n{\n    p + q", 0, "0 weakened or breaking, 0 other"),
        ("ensures-gone", "    ensures |r| r >= x\n", "", 1, "fn a: `ensures |r| r >= x` removed"),
        ("ensures-new", "    ensures |r| r >= x\n", "    ensures |r| r >= x\n    ensures |r| r >= y\n", 0, "note: main: fn a: `ensures |r| r >= y` added"),
        ("requires-gone", "x > 0 and y > 0", "x > 0", 1, "`requires y > 0` removed: the protection it gave is gone"),
        ("requires-new", "x > 0 and y > 0", "x > 0 and y > 0 and x < 9", 1, "`requires x < 9` added: callers"),
        ("changed", "invariant lo <= hi", "invariant lo < hi", 1, "`invariant` changed from `lo <= hi` to `lo < hi`"),
        ("unsafe", "    x + y\n", "    unsafe {\n    }\n    x + y\n", 1, "fn a: new `unsafe` block"),
        ("extern", "fn main() {}\n", "fn main() {}\nextern \"c\" {\n    fn abs(x: Int) -> Int !ffi\n}\n", 1, "extern abs: new `extern`"),
        ("public-gone", "pub fn a(", "pub fn b(", 1, "fn a: public and gone"),
        ("private-gone", "fn helper(", "fn other(", 0, "fn helper: private and gone"),
        ("new-function", "fn main() {}\n", "fn main() {}\nfn z(n: Int) -> Int\n    requires n > 0\n{\n    n\n}\n", 0, "fn z: `requires n > 0` added"),
        ("or-clauses", "requires x > 0 and y > 0", "requires x > 0\n    requires y > 0", 0, "0 weakened or breaking, 0 other"),
        ("broken", "fn main() {}", "fn main( {}", 2, "does not parse"),
    ];
    for (name, from, to, status, text) in cases {
        let (got, out) = changed(&dir, name, from, to);
        assert!(got == status && out.contains(text), "{name}: status {got}, wanted {status} and `{text}`:\n{out}");
    }
    let o = common::siq_in(&dir, &["semver", "--contracts", "nowhere"]);
    assert!(o.status == 2 && o.stderr.contains("no `siq.toml`"), "{}{}", o.stdout, o.stderr);
}

/// What a clause says can change with its text unchanged, and a promise can go without a clause of its own going. Each of
/// these ends with status 1.
#[test]
fn a_weakening_that_leaves_the_clauses_as_written_is_reported() {
    let dir = common::scratch("contract-lock-meaning");
    let ext = |decl: &str| format!("extern \"c\" {{\n    {decl}\n}}\nfn main() {{}}\n");
    let trait_ = "pub trait T {\n    fn f(self) -> Int\n        ensures |r| r > 0\n}\npub struct S {}\n";
    let cases = [
        ("extern-effect", ext("pub fn abs(x: I32) -> I32"), ext("pub fn abs(x: I32) -> I32 !unsafe"), "new `!unsafe`"),
        ("extern-gone", ext("fn abs(x: I32) -> I32\n        ensures |r| r >= 0.to[I32]()"), "fn main() {}\n".to_string(), "`extern` gone"),
        ("impl-gone", format!("{trait_}impl T for S {{\n    fn f(self) -> Int {{\n        1\n    }}\n}}\nfn main() {{}}\n"), format!("{trait_}fn main() {{}}\n"), "the implementation is gone"),
        ("helper", "fn ok(x: Int) -> Bool {\n    x > 0\n}\npub fn f(x: Int) -> Int\n    requires ok(x)\n{\n    x\n}\nfn main() {}\n".to_string(), "fn ok(x: Int) -> Bool {\n    true\n}\npub fn f(x: Int) -> Int\n    requires ok(x)\n{\n    x\n}\nfn main() {}\n".to_string(), "reads `ok`"),
        ("constant", "const LIMIT: Int = 10\npub fn f(x: Int) -> Int\n    requires x < LIMIT\n{\n    x\n}\nfn main() {}\n".to_string(), "const LIMIT: Int = 100\npub fn f(x: Int) -> Int\n    requires x < LIMIT\n{\n    x\n}\nfn main() {}\n".to_string(), "reads `LIMIT`"),
        ("type", "pub fn f(x: Int) -> Int\n    requires x >= 0\n{\n    x\n}\nfn main() {}\n".to_string(), "pub fn f(x: U8) -> Int\n    requires x >= 0\n{\n    x.to[Int]()\n}\nfn main() {}\n".to_string(), "types its contracts are about changed"),
    ];
    for (name, before, after, said) in cases {
        let old = package(&dir, &format!("{name}-old"), &before);
        let new = package(&dir, &format!("{name}-new"), &after);
        let o = common::siq_in(&dir, &["semver", "--contracts", old.to_str().unwrap(), new.to_str().unwrap()]);
        let text = o.stdout + &o.stderr;
        assert!(o.status == 1 && text.contains(said), "{name}: {} {text}", o.status);
        let o = common::siq_in(&dir, &["semver", "--contracts", old.to_str().unwrap(), old.to_str().unwrap()]);
        assert_eq!(o.status, 0, "{name} against itself: {}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Callers lose what is removed or made private, with a clause on it or without.
#[test]
fn a_removed_or_hidden_public_item_is_reported_without_a_clause() {
    let dir = common::scratch("contract-lock-gone");
    let trait_ = "pub trait T {\n    fn f(self) -> Int\n}\npub struct S {}\n";
    let imp = "impl T for S {\n    fn f(self) -> Int {\n        1\n    }\n}\n";
    let main = "fn main() {}\n";
    let fun = |vis: &str| format!("{vis}fn f(x: Int) -> Int {{\n    x\n}}\n{main}");
    let method = |vis: &str| format!("pub struct S {{}}\nimpl S {{\n    {vis}fn m(self) -> Int {{\n        1\n    }}\n}}\n{main}");
    let ext = |vis: &str| format!("extern \"c\" {{\n    {vis}fn abs(x: I32) -> I32 !ffi\n}}\n{main}");
    let clause = |vis: &str| format!("{vis}fn f(x: Int) -> Int\n    requires x > 0\n{{\n    x\n}}\n{main}");
    let cases = [
        ("function", fun("pub "), main.to_string(), 1, "fn f: public and gone"),
        ("function-private", fun("pub "), fun(""), 1, "fn f: no longer public"),
        ("clause-private", clause("pub "), clause(""), 1, "fn f: no longer public"),
        ("private-gone", fun(""), main.to_string(), 0, "0 weakened or breaking, 0 other"),
        ("method", method("pub "), format!("pub struct S {{}}\n{main}"), 1, "impl S.m: public and gone"),
        ("method-private", method("pub "), method(""), 1, "impl S.m: no longer public"),
        ("impl", format!("{trait_}{imp}{main}"), format!("{trait_}{main}"), 1, "1 weakened or breaking, 0 other"),
        ("extern", ext("pub "), main.to_string(), 1, "extern abs: public and gone"),
        ("extern-own", ext(""), main.to_string(), 1, "weaker: main: extern abs: `extern` gone"),
        ("struct", format!("pub struct S {{}}\n{main}"), main.to_string(), 1, "struct S: public and gone"),
        ("struct-private", format!("pub struct S {{\n    a: Int\n}}\n{main}"), format!("struct S {{\n    a: Int\n}}\n{main}"), 1, "struct S: no longer public"),
        ("enum", format!("pub enum E {{\n    A\n}}\n{main}"), main.to_string(), 1, "enum E: public and gone"),
        ("const", format!("pub const N: Int = 1\n{main}"), format!("const N: Int = 1\n{main}"), 1, "const N: no longer public"),
        ("alias", format!("pub type N = Int\n{main}"), main.to_string(), 1, "type N: public and gone"),
        ("trait", format!("pub trait M {{}}\n{main}"), main.to_string(), 1, "trait M: public and gone"),
        ("types-private", format!("struct S {{}}\nenum E {{\n    A\n}}\nconst N: Int = 1\ntype M = Int\n{main}"), main.to_string(), 0, "0 weakened or breaking, 0 other"),
    ];
    for (name, before, after, status, said) in cases {
        let old = package(&dir, &format!("{name}-old"), &before);
        let new = package(&dir, &format!("{name}-new"), &after);
        let (got, out) = contracts(&old, &new);
        assert!(got == status && out.contains(said), "{name}: status {got}, wanted {status} and `{said}`:\n{out}");
        assert_eq!(contracts(&old, &old).0, 0, "{name} against itself");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A doc comment is not part of what a clause reads.
#[test]
fn a_new_doc_comment_on_what_a_clause_reads_changes_nothing() {
    let dir = common::scratch("contract-lock-doc");
    let source = |doc: &str| format!("{doc}fn ok(x: Int) -> Bool {{\n    x > 0\n}}\npub struct S {{\n{doc}    lo: Int\n    invariant ok(lo)\n}}\n{doc}pub fn f(s: S) -> Int\n    requires ok(s.lo)\n{{\n    s.lo\n}}\nfn main() {{}}\n");
    let old = package(&dir, "old", &source("/// one\n"));
    let new = package(&dir, "new", &source("/// two, longer\n"));
    let o = common::siq_in(&dir, &["semver", "--contracts", old.to_str().unwrap(), new.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A package with a `[deps]` table, at `dir/name`.
fn with_deps(dir: &std::path::Path, name: &str, pkg: &str, deps: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = dir.join(name);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("siq.toml"), format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[deps]\n{deps}")).unwrap();
    for (file, source) in files {
        std::fs::write(root.join("src").join(file), source).unwrap();
    }
    root
}

const USER: &str = "use help.checks as c\npub fn f(x: Int) -> Int\n    requires c.ok(x)\n{\n    x\n}\nfn main() {}\n";
const HELP: &str = "use deep.inner\n/// ok\npub fn ok(x: Int) -> Bool {\n    inner.positive(x)\n}\n/// unrelated\npub fn other(x: Int) -> Int {\n    x\n}\n";
const LOOSE: &str = "/// ok\npub fn ok(x: Int) -> Bool {\n    x > -9\n}\n";
const DEEP: &str = "/// p\npub fn positive(x: Int) -> Bool {\n    x > 0\n}\n";

/// `dir/name/{app,help,deep}`: a package, its dependency and that one's dependency.
fn tree(dir: &std::path::Path, name: &str, app: &str, help: &str, deep: &str) -> PathBuf {
    let at = dir.join(name);
    with_deps(&at, "deep", "deep", "", &[("inner.sq", deep)]);
    with_deps(&at, "help", "help", "deep = { path = \"../deep\" }\n", &[("checks.sq", help), ("loose.sq", LOOSE)]);
    with_deps(&at, "app", "app", "help = { path = \"../help\" }\n", &[("main.sq", app)])
}

fn contracts(old: &std::path::Path, new: &std::path::Path) -> (i32, String) {
    let o = common::siq_in(new, &["semver", "--contracts", old.to_str().unwrap(), new.to_str().unwrap()]);
    (o.status, o.stdout + &o.stderr)
}

fn lock(root: &std::path::Path) {
    let o = common::siq_in(root, &["lock"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

/// What a clause reads in a dependency is compared too, and one that cannot be compared is not passed.
#[test]
fn what_a_clause_reads_in_a_dependency_is_compared() {
    let dir = common::scratch("contract-lock-deps");
    let old = tree(&dir, "old", USER, HELP, DEEP);
    lock(&old);
    let recorded = std::fs::read_to_string(old.join("siq.lock")).unwrap();
    let case = |name: &str, app: &str, help: &str, deep: &str, status: i32, said: &str| {
        let new = tree(&dir, name, app, help, deep);
        let (got, out) = contracts(&old, &new);
        assert!(got == status && out.contains(said), "{name}: status {got}, wanted {status} and `{said}`:\n{out}");
        assert!(!new.join("siq.lock").exists(), "{name}: the comparison wrote a lock");
    };
    case("same", USER, HELP, DEEP, 0, "0 weakened or breaking, 0 other");
    case("direct", USER, &HELP.replace("inner.positive(x)", "true"), DEEP, 1, "reads `ok`");
    case("transitive", USER, HELP, &DEEP.replace("x > 0", "x > -9"), 1, "reads `positive`");
    case("alias", &USER.replace("help.checks as c", "help.loose as c"), HELP, DEEP, 1, "reads `c`");
    case("unrelated", USER, &HELP.replace("    x\n}", "    x + 1\n}"), DEEP, 0, "0 weakened or breaking, 0 other");
    let gone = tree(&dir, "gone", USER, HELP, DEEP);
    std::fs::remove_dir_all(dir.join("gone/deep")).unwrap();
    let (got, out) = contracts(&old, &gone);
    assert!(got == 1 && out.contains("is not compared") && out.contains("`deep`"), "gone: {got} {out}");
    assert!(out.contains("note: the library is not compared"), "{out}");
    assert_eq!(std::fs::read_to_string(old.join("siq.lock")).unwrap(), recorded);
    // A module below a directory of the package is the package's own: what it reads of a missing dependency is not passed.
    let nested = tree(&dir, "nested", "fn main() {}\n", HELP, DEEP);
    std::fs::create_dir_all(dir.join("nested/app/src/sub")).unwrap();
    std::fs::write(dir.join("nested/app/src/sub/m.sq"), USER.replace("fn main() {}\n", "")).unwrap();
    std::fs::remove_dir_all(dir.join("nested/help")).unwrap();
    let (got, out) = contracts(&nested, &nested);
    assert!(got == 1 && out.contains("sub/m: fn f: what its contracts read") && out.contains("is not compared"), "nested: {got} {out}");
    // A version against itself, and one that reads nothing of a dependency it cannot find.
    assert_eq!(contracts(&old, &old).0, 0);
    let plain = tree(&dir, "plain", "pub fn f(x: Int) -> Int\n    requires x > 0\n{\n    x\n}\nfn main() {}\n", HELP, DEEP);
    std::fs::remove_dir_all(dir.join("plain/help")).unwrap();
    let (got, out) = contracts(&plain, &plain);
    assert_eq!(got, 0, "{out}");
    // The dependency beside the old directory changed after the old version locked it.
    std::fs::write(dir.join("old/deep/src/inner.sq"), DEEP.replace("x > 0", "x > -9")).unwrap();
    let new = tree(&dir, "later", USER, HELP, DEEP);
    let (got, out) = contracts(&old, &new);
    assert!(got == 1 && out.contains("on disk is not what"), "stale: {got} {out}");
    // Without a record, a directory outside the old one says nothing about what the old version read.
    std::fs::remove_file(old.join("siq.lock")).unwrap();
    let (got, out) = contracts(&old, &new);
    assert!(got == 1 && out.contains("has no record of"), "unpinned: {got} {out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A name a clause reads is looked up in the module it names: an unrelated definition of the same name elsewhere changes
/// nothing. A method has no type to tell its module by, so it is compared wherever it is defined.
#[test]
fn a_name_of_the_same_spelling_elsewhere_changes_nothing() {
    let dir = common::scratch("contract-lock-names");
    let app = "use help.checks\nuse pkg.near\nfn small(x: Int) -> Bool {\n    x < 9\n}\npub fn f(x: Int) -> Int\n    requires checks.fine(x) and small(x)\n{\n    x\n}\npub fn g(x: Int) -> Bool\n    requires near.make(x).good()\n{\n    true\n}\nfn main() {}\n";
    let near = "use help.boxes\n/// m\npub fn make(x: Int) -> boxes.B {\n    boxes.B { n: x }\n}\n";
    let checks = "/// f\npub fn fine(x: Int) -> Bool {\n    x > 0\n}\n";
    let other = "/// s\npub fn small(x: Int) -> Int {\n    x\n}\n/// f\npub fn fine(x: Int) -> Int {\n    x\n}\n";
    let boxes = "/// b\npub struct B {\n    n: Int\n}\nimpl B {\n    /// g\n    pub fn good(self) -> Bool {\n        self.n > 0\n    }\n}\n";
    let tree = |name: &str, other: &str, boxes: &str| {
        let at = dir.join(name);
        with_deps(&at, "help", "help", "", &[("checks.sq", checks), ("other.sq", other), ("boxes.sq", boxes)]);
        with_deps(&at, "app", "app", "help = { path = \"../help\" }\n", &[("main.sq", app), ("near.sq", near)])
    };
    let old = tree("old", other, boxes);
    lock(&old);
    let (got, out) = contracts(&old, &tree("elsewhere", &other.replace("    x\n}", "    x + 1\n}"), boxes));
    assert!(got == 0, "elsewhere: {got} {out}");
    let (got, out) = contracts(&old, &tree("method", other, &boxes.replace("self.n > 0", "true")));
    assert!(got == 1 && out.contains("reads `good`"), "method: {got} {out}");
    // A variable that hides a module: `c.same()` is the method, not the module's function.
    let hidden = |answer: &str| format!("use help.checks as c\nuse help.boxes\nfn h(c: boxes.B) -> Bool {{\n    c.good()\n}}\npub fn f(x: Int) -> Int\n    requires h(boxes.B {{ n: x }})\n{{\n    x\n}}\nfn main() {{}}\n// {answer}\n");
    let shadow = |name: &str, boxes: &str| {
        let root = tree(name, other, boxes);
        std::fs::write(root.join("src/main.sq"), hidden(name)).unwrap();
        root
    };
    let old = shadow("hidden-old", boxes);
    lock(&old);
    let (got, out) = contracts(&old, &shadow("hidden-new", &boxes.replace("self.n > 0", "true")));
    assert!(got == 1 && out.contains("reads `good`"), "hidden: {got} {out}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The types in the message are the parameters and the result; type parameters are named only when there are some.
#[test]
fn the_types_message_has_no_count_of_no_type_parameters() {
    let dir = common::scratch("contract-lock-types");
    let source = |ty: &str| format!("pub fn f(x: {ty}) -> Int\n    requires x >= 0\n{{\n    0\n}}\nfn main() {{}}\n");
    let old = package(&dir, "old", &source("Int"));
    let new = package(&dir, "new", &source("U8"));
    let (got, out) = contracts(&old, &new);
    assert!(got == 1 && out.contains("changed from `(Int) -> Int` to `(U8) -> Int`"), "{got} {out}");
    let _ = std::fs::remove_dir_all(&dir);
}
