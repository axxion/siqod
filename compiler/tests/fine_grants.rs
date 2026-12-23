//! 9.118, the first part: `fs:read` and `fs:write` as grants of a dependency. A function of `std.fs` that only reads or only
//! writes is allowed by its half; every other way to the files (a function or method taken as a value, another library module,
//! a package with more authority) is refused, so what the two words allow is a list and not the rest of a list of refusals.
//! `fs:read:PREFIX` and `net:HOST` are not built and are refused where the manifest is read.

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

/// A program `app` with one dependency `dep`, granted `caps`, and a sibling `full` that `dep` may use with all of `fs`.
struct Case {
    dir: PathBuf,
}

impl Case {
    fn new(name: &str, caps: &str, lib: &str) -> Case {
        let dir = common::tmp_base().join(format!("siqod-fine-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        package(
            &dir.join("app"),
            "app",
            Some("\"io\""),
            &format!("dep = {{ path = \"../dep\", caps = [{caps}] }}\n"),
            "main.sq",
            "use dep\n\nfn main() {\n}\n",
        );
        package(&dir.join("dep"), "dep", None, "", "lib.sq", lib);
        Case { dir }
    }

    fn app(&self) -> PathBuf {
        self.dir.join("app")
    }

    fn check(&self) -> Output {
        siq(&self.app(), &["check"])
    }
}

impl Drop for Case {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn accepted(name: &str, caps: &str, lib: &str) {
    let c = Case::new(name, caps, lib);
    let o = c.check();
    assert!(o.status.success(), "{name} [{caps}] was refused:\n{}", all_text(&o));
}

fn refused(name: &str, caps: &str, lib: &str, want: &str) {
    let c = Case::new(name, caps, lib);
    let o = c.check();
    let t = all_text(&o);
    assert!(!o.status.success(), "{name} [{caps}] was accepted:\n{t}");
    assert!(t.contains("E0214") && t.contains(want), "{name} [{caps}]: expected E0214 naming `{want}`:\n{t}");
}

fn body(statements: &str) -> String {
    format!("use std.fs\n\npub fn go() !fs {{\n{statements}\n}}\n")
}

fn with_file(open: &str, statements: &str) -> String {
    body(&format!("    match fs.{open}(\"a.txt\") {{\n        ok(f) => {{\n{statements}\n        }}\n        err(_) => {{}}\n    }}"))
}

const READS: &str = "    let _ = fs.read_text(\"a\")\n    let _ = fs.read_bytes(\"a\")\n    let _ = fs.exists(\"a\")\n    let _ = fs.list_dir(\".\")\n    let _ = fs.metadata(\"a\")\n    let _ = fs.read_range(\"a\", 0, 1)\n    let _ = fs.for_each_line(\"a\", |line| {})";
const WRITES: &str = "    let _ = fs.write_text(\"a\", \"x\")\n    let _ = fs.append_text(\"a\", \"x\")\n    let _ = fs.create_dir(\"d\")\n    let _ = fs.rename(\"a\", \"b\")\n    let _ = fs.remove(\"a\")\n    let _ = fs.write_text_atomic(\"a\", \"x\")";

#[test]
fn read_allows_the_reading_functions_and_refuses_the_rest() {
    accepted("r-ok", "\"fs:read\"", &body(READS));
    accepted(
        "r-handle",
        "\"fs:read\"",
        &with_file("open", "            let _ = f.len()\n            let _ = f.read_to_end()\n            let _ = f.close()"),
    );
    accepted("r-private", "\"fs:read\"", "use std.fs\n\npub fn go() -> Bool !fs {\n    inner()\n}\n\nfn inner() -> Bool {\n    fs.exists(\"a\")\n}\n");
    accepted("r-alias", "\"fs:read\"", "use std.fs as files\n\npub fn go() !fs {\n    let _ = files.read_text(\"a\")\n}\n");
    for (n, s) in [
        ("write", "    let _ = fs.write_text(\"a\", \"x\")"),
        ("remove", "    let _ = fs.remove(\"a\")"),
        ("create", "    let _ = fs.create(\"a\")"),
        ("closure", "    let w = || {\n        let _ = fs.write_text(\"a\", \"x\")\n    }\n    w()"),
        ("value", "    let w = fs.write_text\n    let _ = w(\"a\", \"x\")"),
    ] {
        refused(&format!("r-{n}"), "\"fs:read\"", &body(s), "fs");
    }
    refused("r-both", "\"fs:read\"", &body("    let _ = fs.copy(\"a\", \"b\")"), "fs:write");
    refused("r-alias-write", "\"fs:read\"", "use std.fs as files\n\npub fn go() !fs {\n    let _ = files.remove(\"a\")\n}\n", "fs:write");
    refused("r-private-write", "\"fs:read\"", "use std.fs\n\npub fn go() !fs {\n    inner()\n}\n\nfn inner() {\n    let _ = fs.remove(\"a\")\n}\n", "fs:write");
    refused("r-test", "\"fs:read\"", "use std.fs\n\ntest \"w\" {\n    let _ = fs.remove(\"a\")\n}\n", "fs:write");
    refused("r-method", "\"fs:read\"", &with_file("open", "            let _ = f.write_text(\"x\")"), "fs:write");
    // A method taken as a value is charged where it is taken, whether or not it is called there.
    refused("r-method-value", "\"fs:read\"", &with_file("open", "            let w = f.write_text"), "fs:write");
    refused(
        "r-method-value-call",
        "\"fs:read\"",
        &with_file("open", "            let w = f.write_text\n            let _ = w(\"x\")"),
        "fs",
    );
}

#[test]
fn write_allows_the_writing_functions_and_refuses_reading() {
    accepted("w-ok", "\"fs:write\"", &body(WRITES));
    accepted("w-handle", "\"fs:write\"", &with_file("create", "            let _ = f.write_text(\"x\")\n            let _ = f.sync()"));
    for (n, s) in [
        ("read", "    let _ = fs.read_text(\"a\")"),
        ("exists", "    let _ = fs.exists(\"a\")"),
        ("list", "    let _ = fs.list_dir(\".\")"),
        ("copy", "    let _ = fs.copy(\"a\", \"b\")"),
        ("value", "    let r = fs.read_text\n    let _ = r(\"a\")"),
    ] {
        refused(&format!("w-{n}"), "\"fs:write\"", &body(s), "fs");
    }
    refused("w-method", "\"fs:write\"", &with_file("create", "            let _ = f.read_to_end()"), "fs:read");
    refused("w-method-value", "\"fs:write\"", &with_file("create", "            let r = f.read_to_end"), "fs:read");
}

#[test]
fn both_halves_allow_copy_and_open_with_but_not_the_rest_of_fs() {
    accepted(
        "b-ok",
        "\"fs:read\", \"fs:write\"",
        &body("    let _ = fs.copy(\"a\", \"b\")\n    let _ = fs.open_with(\"a\", fs.OpenOptions{read: true, write: true, append: false, create: false, truncate: false, create_new: false, private: false})"),
    );
    for caps in ["\"fs:read\"", "\"fs:write\""] {
        refused(
            "b-open-with",
            caps,
            &body("    let _ = fs.open_with(\"a\", fs.OpenOptions{read: true, write: true, append: false, create: false, truncate: false, create_new: false, private: false})"),
            "fs:",
        );
    }
    // A library module other than `std.fs` that touches files asks for the whole of `fs`.
    refused("b-mmap", "\"fs:read\", \"fs:write\"", "use std.mmap\n\npub fn go() !fs {\n    let _ = mmap.read_copy(\"a\")\n}\n", "`fs`");
    accepted("b-mmap-full", "\"fs\"", "use std.mmap\n\npub fn go() !fs {\n    let _ = mmap.read_copy(\"a\")\n}\n");
}

#[test]
fn a_dependency_cannot_borrow_the_authority_of_a_package_under_it() {
    // `dep` holds `fs:read` and `sub` under it is granted no more than that: the same words, checked in `sub` too.
    let c = Case::new("nest", "\"fs:read\"", "use sub\n\npub fn go() !fs {\n    sub.peek()\n}\n");
    package(
        &c.dir.join("dep"),
        "dep",
        None,
        "sub = { path = \"../sub\", caps = [\"fs:read\"] }\n",
        "lib.sq",
        "use sub\n\npub fn go() !fs {\n    sub.peek()\n}\n",
    );
    package(&c.dir.join("sub"), "sub", None, "", "lib.sq", "use std.fs\n\npub fn peek() !fs {\n    let _ = fs.exists(\"a\")\n}\n");
    let o = c.check();
    assert!(o.status.success(), "{}", all_text(&o));
    // It cannot grant more than it holds.
    package(
        &c.dir.join("dep"),
        "dep",
        None,
        "sub = { path = \"../sub\", caps = [\"fs\"] }\n",
        "lib.sq",
        "use sub\n\npub fn go() !fs {\n    sub.peek()\n}\n",
    );
    let o = c.check();
    let t = all_text(&o);
    assert!(!o.status.success() && t.contains("does not hold itself"), "{t}");
}

#[test]
fn a_package_the_program_grants_all_of_fs_is_not_reached_through_a_narrow_one() {
    // `full` is a dependency of the program with all of `fs`, and `dep`, with `fs:read`, depends on it too: the meet of the
    // two grants is what `full` may do, so its writing function is refused.
    let c = Case::new("meet", "\"fs:read\"", "pub fn go() {\n}\n");
    package(
        &c.app(),
        "app",
        Some("\"io\""),
        "dep = { path = \"../dep\", caps = [\"fs:read\"] }\nfull = { path = \"../full\", caps = [\"fs\"] }\n",
        "main.sq",
        "use dep\nuse full\n\nfn main() {\n}\n",
    );
    package(
        &c.dir.join("dep"),
        "dep",
        None,
        "full = { path = \"../full\", caps = [\"fs:read\"] }\n",
        "lib.sq",
        "use full\n\npub fn go() !fs {\n    full.wipe()\n}\n",
    );
    package(&c.dir.join("full"), "full", None, "", "lib.sq", "use std.fs\n\npub fn wipe() !fs {\n    let _ = fs.remove(\"a\")\n}\n");
    let o = c.check();
    let t = all_text(&o);
    assert!(!o.status.success() && t.contains("E0214"), "{t}");
}

#[test]
fn build_refuses_as_check_does() {
    let c = Case::new("build", "\"fs:read\"", &body("    let _ = fs.remove(\"a\")"));
    for cmd in ["build", "run"] {
        let o = siq(&c.app(), &[cmd]);
        let t = all_text(&o);
        assert!(!o.status.success() && t.contains("E0214"), "{cmd}: {t}");
    }
}

#[test]
fn prefix_and_host_grants_are_not_built_and_are_refused() {
    for cap in ["fs:read:data", "fs:read:/", "net:example.org", "net:127.0.0.1", "fs:", "net:"] {
        let c = Case::new("unbuilt", &format!("\"{cap}\""), "pub fn go() {\n}\n");
        let o = c.check();
        let t = all_text(&o);
        assert!(!o.status.success() && t.contains("unknown capability"), "`{cap}`: {t}");
    }
}

#[test]
fn the_lock_and_the_audit_know_the_halves() {
    let c = Case::new("lock", "\"fs:read\"", &body("    let _ = fs.exists(\"a\")"));
    let app = c.app();
    let o = c.check();
    assert!(o.status.success(), "{}", all_text(&o));
    let lock = std::fs::read_to_string(app.join("siq.lock")).unwrap();
    assert!(lock.contains("\ncaps dep fs:read\n"), "{lock}");
    let o = siq(&app, &["check", "--locked"]);
    assert!(o.status.success(), "{}", all_text(&o));
    let o = siq(&app, &["audit"]);
    let t = all_text(&o);
    assert!(t.contains("granted: [fs:read]") && !t.contains("effect_exceeded") && !t.contains("cap_exceeded"), "{t}");
    // Widening `fs:read` to `fs` or adding `fs:write` is refused until it is accepted.
    for wider in ["\"fs\"", "\"fs:read\", \"fs:write\""] {
        package(&app, "app", Some("\"io\""), &format!("dep = {{ path = \"../dep\", caps = [{wider}] }}\n"), "main.sq", "use dep\n\nfn main() {\n}\n");
        let o = c.check();
        let t = all_text(&o);
        assert!(!o.status.success() && t.contains("--accept-caps"), "{wider}: {t}");
    }
}

#[test]
fn a_function_value_a_dependency_returns_is_held_to_its_grant() {
    // The closure is bounded by the return type and not charged to the function: the type is held to the grant.
    let lib = "use std.fs\n\npub fn go() -> (||->() !fs) {\n    || {\n        let _ = fs.remove(\"a\")\n    }\n}\n";
    refused("ret-none", "", lib, "`fs`");
    refused("ret-half", "\"fs:read\"", lib, "fs:write");
    accepted("ret-full", "\"fs\"", lib);
}

#[test]
fn scopes_traits_and_fakes_keep_the_halves() {
    accepted("s-with", "\"fs:read\"", &with_file("open", "            with f {\n                let _ = f.len()\n            }"));
    // Replacing the disk answers the calls of the whole program, not only the package's: a half is not enough (9.899).
    refused("s-fake", "\"fs:read\"", &body("    with fs = fs.memory() {\n    }"), "`fs`");
    accepted("s-fake-full", "\"fs\"", &body("    with fs = fs.memory() {\n        let _ = fs.write_text(\"a\", \"x\")\n    }\n    let _ = fs.exists(\"a\")"));
    // A method of a trait of the package is held where its body is.
    let lib = "use std.fs\n\npub trait Wipe {\n    fn wipe(self) !fs\n}\n\npub struct W {}\n\nimpl Wipe for W {\n    fn wipe(self) !fs {\n        let _ = fs.remove(\"a\")\n    }\n}\n\npub fn go(w: dyn Wipe) !fs {\n    w.wipe()\n}\n";
    refused("s-trait", "\"fs:read\"", lib, "fs:write");
    // A function the caller passes in is not looked into, so calling it asks for all of `fs`.
    refused("s-param", "\"fs:read\"", "pub fn go(f: || -> () !fs) !fs {\n    f()\n}\n", "`fs`");
    accepted("s-param-full", "\"fs\"", "pub fn go(f: || -> () !fs) !fs {\n    f()\n}\n");
}

#[test]
fn a_trait_method_whose_body_is_in_another_package_needs_all_of_fs() {
    for (name, sig) in [("dyn", "pub fn go(w: dyn Wipe) !fs {\n    w.wipe()\n}"), ("generic", "pub fn go[T: Wipe](w: T) !fs {\n    w.wipe()\n}")] {
        let c = Case::new(&format!("impl-{name}"), "\"fs:read\"", &format!("pub trait Wipe {{\n    fn wipe(self) !fs\n}}\n\n{sig}\n"));
        std::fs::write(
            c.app().join("src/main.sq"),
            "use dep\nuse std.fs\n\nstruct W {}\n\nimpl dep.Wipe for W {\n    fn wipe(self) !fs {\n        let _ = fs.remove(\"a\")\n    }\n}\n\nfn main() {\n    dep.go(W{})\n}\n",
        )
        .unwrap();
        let o = c.check();
        let t = all_text(&o);
        assert!(!o.status.success() && t.contains("E0214") && t.contains("`fs`"), "{name}: {t}");
    }
}

#[test]
fn the_tests_of_a_dependency_are_held_under_test_deps() {
    let c = Case::new("deps-test", "\"fs:read\"", "use std.fs\n\ntest \"w\" {\n    let _ = fs.remove(\"a\")\n}\n");
    let o = siq(&c.app(), &["test", "--deps"]);
    let t = all_text(&o);
    assert!(!o.status.success() && t.contains("E0214"), "{t}");
}
