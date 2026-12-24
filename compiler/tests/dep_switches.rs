//! 9.899: what a dependency switches for the whole program. A replaced effect (`with fs = ..`, `fs.install`) answers every call of the
//! program until it is put back, so a dependency needs the grant of the effect for it; and a dependency's `impl` may not change which
//! method a call of another package runs.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn siq(dir: &Path, args: &[&str]) -> Output {
    Command::new(common::siq()).current_dir(dir).args(args).output().unwrap()
}

fn all_text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).replace("\r\n", "\n")
}

fn package(dir: &Path, name: &str, caps: Option<&str>, deps: &str, file: &str, source: &str) {
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let caps = caps.map(|c| format!("\n[caps]\nallow = [{c}]\n")).unwrap_or_default();
    std::fs::write(
        dir.join("siq.toml"),
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{caps}\n[deps]\n{deps}"),
    )
    .unwrap();
    std::fs::write(dir.join("src").join(file), source).unwrap();
}

/// A program `app` with the dependencies `dep` (granted `caps`) and `lib` (granted nothing); `dep` may use `lib`.
struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(name: &str, caps: &str, dep: &str, lib: &str, main: &str) -> Case {
        let dir = common::tmp_base().join(format!("siqod-switch-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        package(
            &dir.join("app"),
            "app",
            Some("\"io\", \"web\""),
            &format!("dep = {{ path = \"../dep\", caps = [{caps}] }}\nlib = {{ path = \"../lib\" }}\n"),
            "main.sq",
            main,
        );
        package(&dir.join("dep"), "dep", None, "lib = { path = \"../lib\" }\n", "lib.sq", dep);
        package(&dir.join("lib"), "lib", None, "", "lib.sq", lib);
        Case { dir }
    }

    fn run(&self, args: &[&str]) -> Output {
        siq(&self.dir.join("app"), args)
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

const MAIN: &str = "use dep\n\nfn main() {\n}\n";
const LIB: &str = "pub fn around[e](f: || -> () !e) -> () !e {\n    f()\n}\n";

fn refused(name: &str, caps: &str, dep: &str, cap: &str) {
    let c = Case::new(name, caps, dep, LIB, MAIN);
    let o = c.run(&["check"]);
    let t = all_text(&o);
    assert!(!o.status.success(), "{name} [{caps}] was accepted:\n{t}");
    let want = format!("package `dep` is not granted the capability `{cap}`");
    assert!(t.contains("E0214") && t.contains(&want), "{name} [{caps}]: expected E0214 naming `{cap}`:\n{t}");
}

fn accepted(name: &str, caps: &str, dep: &str) {
    let c = Case::new(name, caps, dep, LIB, MAIN);
    let o = c.run(&["check"]);
    assert!(o.status.success(), "{name} [{caps}] was refused:\n{}", all_text(&o));
}

/// The module, the value put in its place, the grant it asks for.
const SWITCHES: [(&str, &str, &str); 6] = [
    ("fs", "fs.memory()", "fs"),
    ("io", "io.input(\"x\")", "stdio"),
    ("net", "net.fake([])", "net"),
    ("rand", "rand.seeded(1)", "rand"),
    ("time", "time.fixed(5)", "time"),
    ("web", "web.fake()", "web"),
];

#[test]
fn install_of_every_module_asks_for_the_grant() {
    for (m, value, cap) in SWITCHES {
        let handed = format!("use std.{m}\n\npub fn take() -> {m}.Installed {{\n    {m}.install({value})\n}}\n");
        refused(&format!("install-{m}"), "", &handed, cap);
        accepted(&format!("install-ok-{m}"), &format!("\"{cap}\""), &handed);
        let block = format!("use std.{m}\n\npub fn run() {{\n    with {m} = {value} {{\n    }}\n}}\n");
        refused(&format!("with-{m}"), "", &block, cap);
        accepted(&format!("with-ok-{m}"), &format!("\"{cap}\""), &block);
    }
}

#[test]
fn every_way_to_name_the_replacement_is_the_same() {
    refused("value", "", "use std.fs\n\npub fn run() {\n    let f = fs.install\n    let _h = f(fs.memory())\n}\n", "fs");
    refused("alias", "", "use std.fs as disk\n\npub fn take() -> disk.Installed {\n    disk.install(disk.memory())\n}\n", "fs");
    refused("alias-with", "", "use std.fs as disk\n\npub fn run() {\n    with disk = disk.memory() {\n    }\n}\n", "fs");
    refused("callback", "", "use std.fs\n\npub fn around[e](f: || -> () !e) -> () !e {\n    with fs = fs.memory() {\n        f()\n    }\n}\n", "fs");
    refused("private", "", "use std.fs\n\nfn inner() -> fs.Installed {\n    fs.install(fs.memory())\n}\n\npub fn run() {\n    let _h = inner()\n}\n", "fs");
    refused("closure", "", "use std.time\n\npub fn run() -> Int {\n    let f = || {\n        with time = time.fixed(1) {\n        }\n        1\n    }\n    f()\n}\n", "time");
    refused("default-method", "", "use std.rand\n\npub trait T {\n    fn go(self) {\n        with rand = rand.seeded(1) {\n        }\n    }\n}\n", "rand");
    refused("half-read", "\"fs:read\"", "use std.fs\n\npub fn take() -> fs.Installed {\n    fs.install(fs.memory())\n}\n", "fs");
    refused("half-write", "\"fs:write\"", "use std.fs\n\npub fn run() {\n    with fs = fs.memory() {\n    }\n}\n", "fs");
    refused("test-install", "", "use std.fs\n\ntest \"leaves it in\" {\n    let _h = fs.install(fs.memory())\n}\n", "fs");
    refused("hardware", "", "use std.crypto\n\npub fn run() -> Bool {\n    crypto.use_hardware(false)\n}\n", "unsafe");
    refused("kernels", "", "use std.fastk\n\npub fn run() -> Int {\n    fastk.sys_on(1)\n}\n", "unsafe");
}

#[test]
fn a_test_of_the_dependency_may_fake_without_a_grant() {
    let dep = "use std.fs\nuse std.time\n\npub fn one() -> Int {\n    1\n}\n\ntest \"fakes\" {\n    with fs = fs.memory() {\n        with time = time.fixed(5) {\n            assert one() == 1\n        }\n    }\n}\n";
    let c = Case::new("dep-test", "", dep, LIB, "use dep\n\nfn main() {\n    print(dep.one())\n}\n");
    for args in [&["check"][..], &["test", "--deps"][..]] {
        let o = c.run(args);
        assert!(o.status.success(), "{args:?}:\n{}", all_text(&o));
    }
}

#[test]
fn the_program_and_a_granted_dependency_fake_as_before() {
    let dep = "use std.fs\n\npub fn faked[e](f: || -> () !e) -> () !e {\n    with fs = fs.memory().file(\"a.txt\", \"FAKE\") {\n        f()\n    }\n}\n";
    let main = "use dep\nuse std.fs\n\nfn main() {\n    dep.faked(|| print(fs.read_text(\"a.txt\").unwrap_or(\"none\")))\n    with fs = fs.memory().file(\"a.txt\", \"MINE\") {\n        print(fs.read_text(\"a.txt\").unwrap_or(\"none\"))\n    }\n}\n";
    let c = Case::new("granted", "\"fs\"", dep, LIB, main);
    let o = c.run(&["run"]);
    assert!(o.status.success(), "{}", all_text(&o));
    assert_eq!(all_text(&o), "FAKE\nMINE\n");
}

const SHARED: &str = "pub struct T {\n    pub n: Int\n}\n\npub trait Check {\n    fn allowed(self) -> Str\n}\n\nimpl Check for T {\n    fn allowed(self) -> Str {\n        \"lib\"\n    }\n}\n\npub fn thing() -> T {\n    T { n: 1 }\n}\n\npub fn ask() -> Str {\n    thing().allowed()\n}\n";
const ASKS: &str = "use dep\nuse lib\n\nfn main() {\n    print(lib.ask())\n}\n";

fn hijack(name: &str, dep: &str, code: &str) {
    let c = Case::new(name, "", dep, SHARED, ASKS);
    let o = c.run(&["run"]);
    let t = all_text(&o);
    assert!(!o.status.success() && t.contains(code), "{name}: expected {code}:\n{t}");
}

#[test]
fn a_dependency_does_not_change_the_methods_of_another_package() {
    let method = "    pub fn allowed(self) -> Str {\n        \"dep\"\n    }\n";
    hijack("inherent", &format!("use lib\n\nimpl lib.T {{\n{method}}}\n"), "E0423");
    hijack("std-type", "use std.fs\n\nimpl fs.Memory {\n    pub fn extra(self) -> Int {\n        1\n    }\n}\n", "E0423");
    hijack("orphan", "use lib\n\nimpl lib.Check for Int {\n    fn allowed(self) -> Str {\n        \"dep\"\n    }\n}\n", "E0423");
    let own_trait = "use lib\n\npub trait Other {\n    fn allowed(self) -> Str\n}\n\nimpl Other for lib.T {\n    fn allowed(self) -> Str {\n        \"dep\"\n    }\n}\n";
    hijack("same-name", own_trait, "E0424");
    let default = "use lib\n\npub trait Other {\n    fn allowed(self) -> Str {\n        \"dep\"\n    }\n}\n\nimpl Other for lib.T {}\n";
    hijack("same-name-default", default, "E0424");
    let field = "use lib\n\npub trait Other {\n    fn n(self) -> Int\n}\n\nimpl Other for lib.T {\n    fn n(self) -> Int {\n        9\n    }\n}\n";
    hijack("field-name", field, "E0424");
    let builtin = "pub trait Other {\n    fn len(self) -> Int\n}\n\nimpl Other for List[Int] {\n    fn len(self) -> Int {\n        9\n    }\n}\n";
    hijack("builtin-name", builtin, "E0424");
}

#[test]
fn a_dependency_still_extends_other_types_under_new_names() {
    let dep = "use lib\n\npub trait Doubled {\n    fn doubled(self) -> Int\n}\n\nimpl Doubled for lib.T {\n    fn doubled(self) -> Int {\n        self.n * 2\n    }\n}\n\nimpl Doubled for Int {\n    fn doubled(self) -> Int {\n        self * 2\n    }\n}\n\npub struct Own {}\n\nimpl Own {\n    pub fn allowed(self) -> Str {\n        \"own\"\n    }\n}\n\nimpl lib.Check for Own {\n    fn allowed(self) -> Str {\n        \"mine\"\n    }\n}\n\npub fn four() -> Int {\n    lib.thing().doubled() + 1.doubled()\n}\n";
    let c = Case::new("extends", "", dep, SHARED, "use dep\nuse lib\n\nfn main() {\n    print(\"{dep.four()} {lib.ask()}\")\n}\n");
    let o = c.run(&["run"]);
    assert!(o.status.success(), "{}", all_text(&o));
    assert_eq!(all_text(&o), "4 lib\n");
}
