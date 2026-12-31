//! A function type that lists an effect asks for the dependency's grant wherever a signature holds it: on its own, inside
//! a struct, a tuple, a list, an `Opt`, a `Res`, an enum, an alias or a type of another module, in a `mut` parameter or
//! in what the package calls a callback with. `siq.lock` records the same effects.

mod common;

use common::lockpkg::*;

const MAIN_ONLY_IMPORT: &str = "use greet\n\nfn main() {\n}\n";
const CHECK: &str = "||->Bool !fs";

/// `app` depends on `greet` with these files under `src/` (`lib.sq` first) and this grant.
fn dependency(name: &str, caps: &str, files: &[(&str, &str)]) -> (std::path::PathBuf, std::path::PathBuf) {
    let (dir, app) = setup(name, caps, files[0].1);
    for (file, text) in &files[1..] {
        std::fs::write(dir.join("greet/src").join(file), text).unwrap();
    }
    std::fs::write(app.join("src/main.sq"), MAIN_ONLY_IMPORT).unwrap();
    (dir, app)
}

fn refused_without_the_grant_and_recorded_with_it(label: &str, files: &[(&str, &str)]) {
    let (dir, app) = dependency(label, "", files);
    let o = siq(&app, &["check"]);
    assert!(o.status != 0 && o.err.contains("E0214") && o.err.contains("`fs`"), "{label}: {}{}", o.out, o.err);
    done(&dir);
    let (dir, app) = dependency(label, "\"fs\"", files);
    let o = siq(&app, &["check"]);
    assert_eq!(o.status, 0, "{label}: {}{}", o.out, o.err);
    assert!(lock(&app).contains("\nuses greet fs\n"), "{label}: {}", lock(&app));
    done(&dir);
}

#[test]
fn a_function_type_inside_a_result_asks_for_the_grant() {
    let generic = "pub struct Box[T] {\n    pub v: T\n}\n\n";
    let cases: Vec<(&str, String)> = vec![
        ("direct", format!("pub fn give(f: {CHECK}) -> {CHECK} {{\n    f\n}}\n")),
        ("type-argument", format!("{generic}pub fn give(f: {CHECK}) -> Box[{CHECK}] {{\n    Box {{ v: f }}\n}}\n")),
        ("field", format!("pub struct Hook {{\n    pub run: {CHECK}\n}}\n\npub fn give(f: {CHECK}) -> Hook {{\n    Hook {{ run: f }}\n}}\n")),
        ("tuple", format!("pub fn give(f: {CHECK}) -> (Int, {CHECK}) {{\n    (1, f)\n}}\n")),
        ("list", format!("pub fn give(f: {CHECK}) -> List[{CHECK}] {{\n    [f]\n}}\n")),
        ("opt", format!("pub fn give(f: {CHECK}) -> Opt[{CHECK}] {{\n    some(f)\n}}\n")),
        ("res", format!("pub fn give(f: {CHECK}) -> Res[{CHECK}, Str] {{\n    ok(f)\n}}\n")),
        ("enum", format!("pub enum Act {{\n    Run({CHECK})\n    Stop\n}}\n\npub fn give(f: {CHECK}) -> Act {{\n    Act.Run(f)\n}}\n")),
        ("alias", format!("pub type Check = {CHECK}\n\npub fn give(f: Check) -> Check {{\n    f\n}}\n")),
        ("recursive", format!("pub struct Node {{\n    pub next: List[Node]\n    pub run: List[{CHECK}]\n}}\n\npub fn give(f: {CHECK}) -> Node {{\n    Node {{ next: [], run: [f] }}\n}}\n")),
        ("method", format!("pub struct Hook {{\n    pub run: {CHECK}\n}}\n\npub struct Maker {{\n    pub n: Int\n}}\n\nimpl Maker {{\n    pub fn give(self, f: {CHECK}) -> Hook {{\n        Hook {{ run: f }}\n    }}\n}}\n")),
        ("mut-parameter", format!("pub fn give(mut into: List[{CHECK}], f: {CHECK}) {{\n    into.push(f)\n}}\n")),
        ("callback", format!("pub type Check = {CHECK}\n\npub fn give(to: |Check| -> (), f: Check) {{\n    to(f)\n}}\n")),
        // (the package calls the object's method with a list it can push into)
        ("trait-mut-parameter", format!("pub trait Filler {{\n    fn fill(self, mut into: List[{CHECK}])\n}}\n\npub fn give(to: dyn Filler) {{\n    var xs: List[{CHECK}] = []\n    to.fill(mut xs)\n}}\n")),
        ("trait-object-result", format!("pub trait Maker {{\n    fn make(self) -> {CHECK}\n}}\n\npub fn give(m: dyn Maker) -> dyn Maker {{\n    m\n}}\n")),
        // A type argument is on the side where the declaration uses the parameter: what the caller's `Sink` is given.
        ("sink", format!("pub struct Sink[T] {{\n    pub put: |T| -> ()\n}}\n\npub fn give(to: Sink[{CHECK}], f: {CHECK}) {{\n    let put = to.put\n    put(f)\n}}\n")),
        ("sink-alias", format!("pub type Sink[T] = |T| -> ()\n\npub fn give(to: Sink[{CHECK}], f: {CHECK}) {{\n    to(f)\n}}\n")),
        ("sink-in-sink", format!("pub struct Sink[T] {{\n    pub put: |T| -> ()\n}}\n\npub struct Outer[U] {{\n    pub inner: Sink[U]\n}}\n\npub fn give(to: Outer[{CHECK}], f: {CHECK}) {{\n    let put = to.inner.put\n    put(f)\n}}\n")),
        ("const", "fn yes() -> Bool {\n    true\n}\n\npub const GIVE: || -> Bool !fs = yes\n".to_string()),
    ];
    for (label, lib) in &cases {
        refused_without_the_grant_and_recorded_with_it(label, &[("lib.sq", lib)]);
    }
}

#[test]
fn a_type_of_another_module_is_followed() {
    let kinds = format!("pub struct Hook {{\n    pub run: {CHECK}\n}}\n");
    for (label, lib) in [
        ("module-alias", format!("use pkg.kinds as k\n\npub fn give(f: {CHECK}) -> k.Hook {{\n    k.Hook {{ run: f }}\n}}\n")),
        ("module-name", format!("use greet.kinds\n\npub fn give(f: {CHECK}) -> List[kinds.Hook] {{\n    [kinds.Hook {{ run: f }}]\n}}\n")),
    ] {
        refused_without_the_grant_and_recorded_with_it(label, &[("lib.sq", &lib), ("kinds.sq", &kinds)]);
    }
}

#[test]
fn what_the_caller_brings_and_an_effect_variable_ask_for_nothing() {
    for (label, lib) in [
        ("parameter", format!("pub fn keep(_f: {CHECK}) -> Int {{\n    1\n}}\n")),
        ("parameter-struct", format!("pub struct Hook {{\n    pub run: {CHECK}\n}}\n\npub fn keep(_h: Hook) -> Int {{\n    1\n}}\n")),
        ("parameter-box", format!("pub struct Box[T] {{\n    pub v: T\n}}\n\npub fn keep(_b: Box[{CHECK}]) -> Int {{\n    1\n}}\n")),
        ("parameter-list-of-recursive", format!("pub struct Tree[T] {{\n    pub v: T\n    pub next: List[Tree[T]]\n}}\n\npub fn keep(_t: Tree[{CHECK}]) -> Int {{\n    1\n}}\n")),
        ("variable", "pub struct Box[T] {\n    pub v: T\n}\n\npub fn wrap[e](f: || -> Bool !e) -> Box[|| -> Bool !e] {\n    Box { v: f }\n}\n".to_string()),
    ] {
        let (dir, app) = dependency(label, "", &[("lib.sq", &lib)]);
        let o = siq(&app, &["check"]);
        assert_eq!(o.status, 0, "{label}: {}{}", o.out, o.err);
        assert!(lock(&app).contains("\nuses greet\n"), "{label}: {}", lock(&app));
        done(&dir);
    }
}

/// The index line of a release and the archive are read by two paths: both see the function type inside a struct.
#[test]
fn a_published_release_records_the_effect_of_a_function_type_in_a_struct() {
    let dir = scratch("published");
    let lib = format!("use pkg.kinds\n\npub fn give(f: {CHECK}) -> kinds.Hook {{\n    kinds.Hook {{ run: f }}\n}}\n");
    package(&dir, "hooks", "\n[caps]\nallow = [\"fs\"]\n", &lib);
    std::fs::write(dir.join("hooks/src/kinds.sq"), format!("pub struct Hook {{\n    pub run: {CHECK}\n}}\n")).unwrap();
    let registry = dir.join("reg");
    let o = siq(&dir.join("hooks"), &["pkg", "publish", "--registry", registry.to_str().unwrap()]);
    assert_eq!(o.status, 0, "{}{}", o.out, o.err);
    let index = std::fs::read_to_string(registry.join("index/ho/hooks")).unwrap();
    assert!(index.contains(" uses=fs "), "{index}");
    done(&dir);
}
