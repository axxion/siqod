//! A value that holds authority is not made from nothing. A struct with a `priv` field has no `Json` or `Default` form
//! outside the package that declares it unless that package derives or implements one, `Array.zeroed` does not build one, and
//! the bounds of a generic function hold for written generic arguments too.

mod common;

use std::path::PathBuf;
use std::process::{Command, Output};

/// The text of every refusal below names the code and this.
const HIDDEN: &str = "has `priv` fields";

struct Case {
    dir: PathBuf,
}

impl Case {
    /// A program `app` with the dependency `dep`, which is granted nothing.
    fn new(name: &str, dep: &str, app: &str) -> Case {
        let dir = common::tmp_base().join(format!("siqod-forge-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (pkg, file, deps, source) in [("app", "main.sq", "dep = { path = \"../dep\" }\n", app), ("dep", "lib.sq", "", dep)] {
            let at = dir.join(pkg);
            std::fs::create_dir_all(at.join("src")).unwrap();
            std::fs::write(at.join("siq.toml"), format!("[package]\nname = \"{pkg}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[deps]\n{deps}")).unwrap();
            std::fs::write(at.join("src").join(file), source).unwrap();
        }
        Case { dir }
    }

    fn siq(&self, args: &[&str]) -> Output {
        Command::new(common::siq()).current_dir(self.dir.join("app")).args(args).output().unwrap()
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn all_text(o: &Output) -> String {
    format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr)).replace("\r\n", "\n")
}

/// The program writes a file inside `with fs = fs.memory()` after a call into the dependency, then looks at the disk.
const APP: &str = "use dep\n\nfn main() !io !fs {\n    with fs = fs.memory() {\n        dep.go()\n        let _ = fs.write_text(\"forge-probe.txt\", \"x\")\n    }\n    print(fs.exists(\"forge-probe.txt\"))\n}\n";

fn refused(name: &str, dep: &str, app: &str, code: &str, word: &str) {
    let c = Case::new(name, dep, app);
    let o = c.siq(&["check"]);
    let t = all_text(&o);
    assert!(!o.status.success(), "{name} was accepted:\n{t}");
    assert!(t.contains(code) && t.contains(word), "{name}: expected {code} naming {word:?}:\n{t}");
}

fn runs(name: &str, dep: &str, app: &str, want: &str) {
    let c = Case::new(name, dep, app);
    let o = c.siq(&["run"]);
    assert!(o.status.success(), "{name}:\n{}", all_text(&o));
    assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), want, "{name}");
}

#[test]
fn a_dependency_cannot_make_the_guard_that_ends_the_programs_replacement() {
    let end = "    match i {\n        ok(g) => {\n            with g {\n            }\n        }\n        err(_) => {}\n    }\n}\n";
    for (name, make) in [
        ("written", "let i = json.decode[fs.Installed](\"\\{\\\"old\\\":0}\")\n"),
        ("toml", "let i = toml.decode[fs.Installed](\"old = 0\")\n"),
        ("value", "let i = json.from_value[fs.Installed](json.Value.Null)\n"),
    ] {
        refused(name, &format!("pub fn go() {{\n    {make}{end}"), APP, "E0428", "fs.Installed");
    }
    // The type comes from the annotation, not from a written argument.
    let dep = format!("fn make() -> Res[fs.Installed, json.Err] {{\n    json.decode(\"\\{{\\\"old\\\":0}}\")\n}}\npub fn go() {{\n    let i = make()\n{end}");
    refused("inferred", &dep, APP, "E0428", "fs.Installed");
    // Through a trait that asks for `Json` and an `impl` of it written for the type.
    let dep = format!(
        "trait J: Json {{\n}}\nimpl J for fs.Installed {{\n}}\nfn make[T: J](s: Str) -> Res[T, json.Err] {{\n    json.decode[T](s)\n}}\npub fn go() {{\n    let i = make[fs.Installed](\"\\{{\\\"old\\\":0}}\")\n{end}"
    );
    refused("supertrait", &dep, APP, "E0428", "fs.Installed");
}

#[test]
fn a_dependency_cannot_get_the_guard_out_of_zeros_or_a_default() {
    let dep = "pub fn go() {\n    let a: Array[fs.Installed, 1] = Array.zeroed()\n    for i in a {\n        var x = i\n        with x {\n        }\n    }\n}\n";
    refused("zeroed", dep, APP, "E0428", "fs.Installed");
    // Inside a struct of the dependency, through a function value, and behind a type parameter.
    let dep = "struct W {\n    i: fs.Installed\n}\npub fn go() {\n    let _a: Array[W, 1] = Array.zeroed()\n}\n";
    refused("zeroed-wrapped", dep, APP, "E0428", "fs.Installed");
    let dep = "fn make[T]() -> Array[T, 1] {\n    Array.zeroed()\n}\npub fn go() {\n    let _a = make[fs.Installed]()\n}\n";
    refused("zeroed-generic", dep, APP, "E0428", "type parameter");
    let dep = "trait J: Default {\n}\nimpl J for fs.Installed {\n}\nfn need[T: J]() -> Int {\n    1\n}\npub fn go() {\n    let _n = need[fs.Installed]()\n}\n";
    refused("default-supertrait", dep, APP, "E0428", "fs.Installed");
}

#[test]
fn an_impl_does_not_stand_in_for_the_form_of_a_wrapper() {
    let decode = "pub fn go() {\n    let _i = json.decode[W](\"\\{\\\"i\\\":\\{\\\"old\\\":0}}\")\n}\n";
    for (name, head) in [
        ("wrapper-impl", "struct W {\n    i: fs.Installed\n}\nimpl Json for W {\n}\n"),
        ("wrapper-supertrait", "struct W {\n    i: fs.Installed\n}\ntrait J: Json {\n}\nimpl J for W {\n}\n"),
        ("wrapper-enum", "enum W {\n    A(fs.Installed)\n}\ntrait J: Json {\n}\nimpl J for W {\n}\n"),
    ] {
        refused(name, &format!("{head}{decode}"), APP, "E0428", "W");
    }
    let dep = "struct W[T] {\n    i: T\n}\ntrait J: Json {\n}\nimpl[T] J for W[T] {\n}\npub fn go() {\n    let _i = json.decode[W[fs.Installed]](\"0\")\n}\n";
    refused("wrapper-generic", dep, APP, "E0428", "W");
    let dep = "struct W {\n    i: fs.Installed\n}\ntrait J: Default {\n}\nimpl J for W {\n}\nfn make[T: J]() -> T {\n    T.default()\n}\npub fn go() {\n    let _w = make[W]()\n}\n";
    refused("wrapper-default", dep, APP, "E0428", "W");
}

#[test]
fn a_struct_with_private_fields_is_not_decoded_outside_its_package() {
    let dep = "pub struct T {\n    priv n: Int\n}\n";
    let app = "use dep\n\nfn main() !io {\n    let t: Res[dep.T, json.Err] = json.decode(\"\\{\\\"n\\\":1}\")\n    print(t.is_ok())\n}\n";
    refused("foreign", dep, app, "E0428", HIDDEN);
    // Nested in a list, and in a derived struct of the program.
    let app = "use dep\n\nfn main() !io {\n    print(json.decode[List[dep.T]](\"[]\").is_ok())\n}\n";
    refused("foreign-list", dep, app, "E0428", HIDDEN);
    let app = "use dep\n\n@derive(Json)\nstruct W {\n    t: dep.T\n}\n\nfn main() {\n}\n";
    refused("foreign-derive", dep, app, "E0428", "dep.lib.T");
}

#[test]
fn a_package_still_builds_its_own_and_what_a_library_derives() {
    let dep = "@derive(Json)\npub struct Open {\n    priv n: Int\n}\nstruct Q {\n    priv n: Int\n}\npub fn go() -> Str {\n    json.encode(Q { n: 2 })\n}\n";
    let app = "use dep\n\nstruct P {\n    priv n: Int\n    s: Str\n}\n\nfn main() !io {\n    let p: Res[P, json.Err] = json.decode(\"\\{\\\"n\\\":1,\\\"s\\\":\\\"a\\\"}\")\n    match p {\n        ok(v) => print(json.encode(v))\n        err(e) => print(\"{e}\")\n    }\n    let o: Res[dep.Open, json.Err] = json.decode(\"\\{\\\"n\\\":3}\")\n    print(o.is_ok())\n    let b: Res[bigint.Big, json.Err] = json.decode(\"\\\"123456789012345678901234567890\\\"\")\n    match b {\n        ok(v) => print(json.encode(v))\n        err(e) => print(\"{e}\")\n    }\n    let d: Res[decimal.Dec, json.Err] = json.decode(\"\\\"1.50\\\"\")\n    match d {\n        ok(v) => print(json.encode(v))\n        err(e) => print(\"{e}\")\n    }\n    print(dep.go())\n    let z: Array[Map[Int, Str], 2] = Array.zeroed()\n    print(z[0].len())\n}\n";
    runs("own", dep, app, "{\"n\":1,\"s\":\"a\"}\ntrue\n\"123456789012345678901234567890\"\n\"1.50\"\n{\"n\":2}\n0\n");
}

#[test]
fn the_bounds_hold_for_written_generic_arguments() {
    let app = "fn need[T: Show](n: Int) -> Int {\n    n\n}\n\nstruct F {\n    n: Int\n}\n\nfn main() !io {\n    print(need[F](1))\n}\n";
    refused("bound", "pub fn go() {\n}\n", app, "E0428", "does not implement `Show`");
}
