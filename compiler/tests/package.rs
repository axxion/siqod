//! Packages: `siq new`, the manifest, and commands that work from a package directory.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn siq(dir: &Path, args: &[&str]) -> Output {
    Command::new(common::siq()).current_dir(dir).args(args).output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

/// A fresh scratch directory.
fn scratch(name: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("siqod-pkg-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_new_package_checks_runs_tests_and_builds() {
    let dir = scratch("new");
    let out = siq(&dir, &["new", "demo"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let pkg = dir.join("demo");
    for file in ["siq.toml", "src/main.sq", ".gitignore"] {
        assert!(pkg.join(file).is_file(), "{file}");
    }
    // Commands take the package from the directory, or from any directory inside it.
    for at in [pkg.clone(), pkg.join("src")] {
        let out = siq(&at, &["run"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        assert_eq!(text(&out.stdout), "Hello, world!\n");
        assert!(siq(&at, &["check"]).status.success());
        assert!(siq(&at, &["fmt", "--check"]).status.success());
    }
    let out = siq(&pkg, &["test"]);
    assert!(text(&out.stdout).contains("0 passed, 0 failed"));
    // The executable lands in `target`, named after the package.
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "demo.exe" } else { "demo" });
    assert!(exe.is_file());
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(text(&out.stdout), "Hello, world!\n");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn new_refuses_bad_names_and_existing_directories() {
    let dir = scratch("refuse");
    let out = siq(&dir, &["new", "Bad-Name"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("package name `Bad-Name`"));
    assert!(!dir.join("Bad-Name").exists(), "nothing is created for a rejected name");
    let out = siq(&dir, &["new", "fs"]);
    assert!(text(&out.stderr).contains("standard library"));
    assert!(siq(&dir, &["new", "ok"]).status.success());
    let out = siq(&dir, &["new", "ok"]);
    assert!(text(&out.stderr).contains("already exists"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn outside_a_package_a_file_is_needed() {
    let dir = scratch("none");
    let out = siq(&dir, &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("no `siq.toml`"));
    // A broken manifest is reported with its path and line.
    std::fs::write(dir.join("siq.toml"), "[package\n").unwrap();
    let out = siq(&dir, &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("siq.toml") && text(&out.stderr).contains("line 1"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fmt_and_fix_cover_every_source_file() {
    let dir = scratch("sources");
    assert!(siq(&dir, &["new", "p"]).status.success());
    let pkg = dir.join("p");
    std::fs::create_dir_all(pkg.join("src/net")).unwrap();
    std::fs::write(pkg.join("src/net/http.sq"), "fn  f( ) ->Int{\n 1\n}\n").unwrap();
    let out = siq(&pkg, &["fmt", "--check"]);
    assert!(!out.status.success());
    assert!(text(&out.stdout).contains("http.sq"));
    assert!(siq(&pkg, &["fmt"]).status.success());
    assert_eq!(std::fs::read_to_string(pkg.join("src/net/http.sq")).unwrap().replace("\r\n", "\n"), "fn f()->Int{\n1\n}\n");
    assert!(siq(&pkg, &["fmt", "--check"]).status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

/// Write `files` (path -> text) into a new package `name` and return its directory.
fn package(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = scratch(name);
    assert!(siq(&dir, &["new", "app"]).status.success());
    let pkg = dir.join("app");
    for (path, body) in files {
        let at = pkg.join(path);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, body).unwrap();
    }
    pkg
}

const SHAPES: &str = "use std.io\n\n/// A shape.\npub enum Shape {\n    Circle(Float)\n    Rect { w: Float, h: Float }\n}\n\npub const SIDES: Int = 4\n\npub struct Counter {\n    pub count: Int\n}\n\nimpl Counter {\n    pub fn new() -> Counter {\n        Counter { count: 0 }\n    }\n\n    pub fn bump(mut self) {\n        self.count += step()\n    }\n}\n\npub trait Area {\n    fn area(self) -> Float\n}\n\nimpl Area for Shape {\n    fn area(self) -> Float {\n        match self {\n            Circle(r) => 3.0 * r * r\n            Rect { w, h } => w * h\n        }\n    }\n}\n\nfn step() -> Int {\n    2\n}\n\npub fn double(n: Int) -> Int {\n    n * 2\n}\n\npub fn show(s: Shape) !io {\n    io.print(\"area {s.area()}\")\n}\n\ntest \"double\" {\n    assert double(4) == 8\n}\n";

const APP: &str = "use std.io\nuse pkg.geometry.shapes as g\nuse pkg.util\n\npub fn main() !io {\n    var c = g.Counter.new()\n    c.bump()\n    c.bump()\n    let s = g.Shape.Rect { w: 2.0, h: 3.5 }\n    g.show(s)\n    g.show(g.Shape.Circle(1.0))\n    let n = match s {\n        g.Shape.Circle(_) => 0\n        g.Shape.Rect { w, h } => util.twice(w.to[Int]() + h.to[Int]())\n    }\n    io.print(\"{c.count} {g.SIDES} {g.double(21)} {n}\")\n}\n";

const UTIL: &str = "use std.io\nuse pkg.geometry.shapes as g\n\npub fn twice(n: Int) -> Int {\n    g.double(n)\n}\n\ntest \"twice\" {\n    assert twice(3) == 6\n}\n";

#[test]
fn modules_share_types_functions_and_traits() {
    let pkg = package("modules", &[("src/main.sq", APP), ("src/geometry/shapes.sq", SHAPES), ("src/util.sq", UTIL)]);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "area 7.0\narea 3.0\n4 4 42 10\n");
    // The same program, natively.
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(text(&out.stdout), "area 7.0\narea 3.0\n4 4 42 10\n");
    // Tests of every module run.
    let out = siq(&pkg, &["test"]);
    let shown = text(&out.stdout);
    assert!(shown.contains("\"double\"") && shown.contains("\"twice\"") && shown.contains("2 passed, 0 failed"), "{shown}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn module_mistakes_are_reported_in_the_right_file() {
    let bad_util = "pub fn twice(n: Int) -> Int {\n    n + \"x\"\n}\n\nfn hidden() -> Int {\n    1\n}\n";
    let app = "use pkg.util\nuse pkg.nothing\n\npub fn main() {\n    let _a = util.twice(1)\n    let _b = util.hidden()\n}\n";
    let pkg = package("mistakes", &[("src/main.sq", app), ("src/util.sq", bad_util)]);
    let out = siq(&pkg, &["check", "--json"]);
    let json = text(&out.stdout);
    assert!(!out.status.success());
    let reported: Vec<(String, String, String)> = {
        let v = common::json::parse(&json).unwrap();
        v.as_array().unwrap()[0]
            .get("diagnostics")
            .unwrap()
            .as_array()
            .unwrap()
            .iter()
            .map(|d| {
                let at = d.get("at").unwrap();
                (
                    d.get("code").and_then(common::json::Value::as_str).unwrap().to_string(),
                    at.get("file").and_then(common::json::Value::as_str).unwrap().to_string(),
                    at.get("line").unwrap().to_json(),
                )
            })
            .collect()
    };
    let has = |code: &str, file: &str, line: &str| reported.iter().any(|(c, f, l)| c == code && f.ends_with(file) && l == line);
    assert!(has("E0400", "src/util.sq", "2"), "{reported:?}");
    assert!(has("E0212", "src/main.sq", "2"), "{reported:?}");
    assert!(has("E0211", "src/main.sq", "6"), "{reported:?}");
    // The human report names the file and line of each.
    let out = siq(&pkg, &["check"]);
    assert!(text(&out.stderr).contains("src/util.sq:2:"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// C35: a type path that names no type is reported in every file of a package, also in a module nothing imports, and the
/// commands that compile or run stop on it as `check` does: a name of another module that is a function or a constant, a
/// path of three names, a type path through a module that has no such type, and an unknown module.
#[test]
fn type_paths_that_name_no_type_are_errors_in_every_command() {
    let main = "use pkg.cells\n\nfn a(_c: cells.Cell) -> Int {\n    1\n}\n\nfn b(_c: cells.make) -> Int {\n    1\n}\n\nfn c(_c: cells.Nope) -> Int {\n    1\n}\n\nfn d(_c: cells.Cell.Inner) -> Int {\n    1\n}\n\nfn e(_c: nomod.Cell) -> Int {\n    1\n}\n\nfn f(_c: cells.LIMIT) -> Int {\n    1\n}\n\nfn g(_c: cells.Area) -> Int {\n    1\n}\n\nfn h(_c: List[cells.LIMIT]) -> Int {\n    1\n}\n\npub fn main() {}\n";
    let cells = "pub struct Cell {\n    pub x: Int\n}\n\npub trait Area {\n    fn area(self) -> Int\n}\n\npub const LIMIT: Int = 3\n\npub fn make() -> Cell {\n    Cell { x: 1 }\n}\n";
    let orphan = "use pkg.cells\n\npub fn q(_c: cells.Missing, _d: cells.make) -> Int {\n    1\n}\n";
    let pkg = package("typepaths", &[("src/main.sq", main), ("src/cells.sq", cells), ("src/orphan.sq", orphan)]);
    let out = siq(&pkg, &["check", "--brief"]);
    let said = text(&out.stderr);
    for (at, code, msg) in [
        ("main.sq:7:10", "E0202", "`cells.make` is a function, not a type"),
        ("main.sq:11:16", "E0209", "has no item `Nope`"),
        ("main.sq:15:10", "E0202", "`cells.Cell.Inner` is not a type path"),
        ("main.sq:19:10", "E0200", "unknown name `nomod`"),
        ("main.sq:23:10", "E0202", "`cells.LIMIT` is a constant, not a type"),
        ("main.sq:27:10", "E0301", "trait `cells.Area` used as a type | fix cells.Area=>dyn cells.Area"),
        ("main.sq:31:15", "E0202", "`cells.LIMIT` is a constant, not a type"),
        ("orphan.sq:3:20", "E0209", "has no item `Missing`"),
        ("orphan.sq:3:33", "E0202", "`cells.make` is a function, not a type"),
    ] {
        assert!(said.lines().any(|l| l.contains(at) && l.contains(code) && l.contains(msg)), "{at} {code}: {said}");
    }
    assert!(!said.contains("main.sq:3:"), "a type of the module is fine: {said}");
    for cmd in [vec!["build"], vec!["run"], vec!["test"]] {
        let out = siq(&pkg, &cmd);
        assert!(!out.status.success(), "{cmd:?} accepted it: {}", text(&out.stdout));
        assert!(text(&out.stderr).contains("E0202"), "{cmd:?}: {}", text(&out.stderr));
    }
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// A field marked `priv` is private to the module of its struct (E0216): reading, setting and
/// building from another module are refused, the module itself and the other fields are fine.
#[test]
fn private_fields_stay_in_their_module() {
    let shape = "pub struct Pt {\n    x: Int\n    priv secret: Int\n}\n\npub fn origin() -> Pt {\n    Pt { x: 0, secret: 7 }\n}\n\npub fn peek(p: Pt) -> Int {\n    p.secret\n}\n";
    let app = "use pkg.shape\n\npub fn main() {\n    var p = shape.origin()\n    p.x = 2\n    let _a = p.secret\n    let _b = shape.Pt { x: 1, secret: 2 }\n    let _c = shape.peek(p) + p.x\n}\n";
    let pkg = package("fields", &[("src/main.sq", app), ("src/shape.sq", shape)]);
    let out = siq(&pkg, &["check", "--brief"]);
    let report = text(&out.stdout) + &text(&out.stderr);
    assert!(!out.status.success());
    let lines: Vec<&str> = report.lines().filter(|l| l.contains("E0216")).collect();
    assert_eq!(lines.len(), 2, "{report}");
    assert!(lines[0].contains("main.sq:6:") && lines[1].contains("main.sq:7:"), "{report}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// E0216 carries one patch per struct: `priv` removed from every private field of it, in the file of the struct (the
/// patches name that file); applying them makes the program check, and the other uses of the struct carry no patch.
#[test]
fn the_fix_of_a_private_field_marks_the_struct_in_its_own_file() {
    let shape = "pub struct Pt {
    x: Int
    priv secret: Int
    priv other: Int
}

pub fn origin() -> Pt {
    Pt { x: 0, secret: 7, other: 1 }
}
";
    let app = "use pkg.shape

pub fn main() {
    let p = shape.origin()
    let _c = p.secret + p.other
}
";
    let pkg = package("fieldfix", &[("src/main.sq", app), ("src/shape.sq", shape)]);
    let out = siq(&pkg, &["check", "--json"]);
    assert!(!out.status.success());
    let json = text(&out.stdout);
    let v = common::json::parse(&json).unwrap();
    let diags = v.as_array().unwrap()[0].get("diagnostics").unwrap().as_array().unwrap().to_vec();
    let private: Vec<_> = diags.iter().filter(|d| d.get("code").and_then(common::json::Value::as_str) == Some("E0216")).collect();
    assert_eq!(private.len(), 2, "{json}");
    let fixes = |d: &common::json::Value| d.get("fix").unwrap().as_array().unwrap().to_vec();
    assert_eq!(fixes(private[0]).len(), 2, "{json}");
    assert!(fixes(private[1]).is_empty(), "{json}");
    // A guess: it changes what the module shows.
    assert_eq!(private[0].get("safe").map(|b| b.to_json()), Some("false".to_string()), "{json}");
    // Apply the patches (latest first) to the struct's file.
    let mut edited = shape.to_string();
    let mut edits: Vec<(usize, String)> = Vec::new();
    for f in fixes(private[0]) {
        assert!(f.get("file").and_then(common::json::Value::as_str).unwrap().ends_with("shape.sq"), "{json}");
        assert_eq!(f.get("len").and_then(common::json::Value::as_i64), Some(5), "{json}");
        edits.push((f.get("offset").and_then(common::json::Value::as_i64).unwrap() as usize, f.get("with").and_then(common::json::Value::as_str).unwrap().to_string()));
    }
    edits.sort();
    for (at, with) in edits.into_iter().rev() {
        edited.replace_range(at..at + 5, &with);
    }
    assert_eq!(edited, shape.replace("priv ", ""));
    std::fs::write(pkg.join("src/shape.sq"), &edited).unwrap();
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn import_cycles_are_rejected() {
    let pkg = package("cycle", &[("src/main.sq", "use pkg.a\n\npub fn main() {\n    a.f()\n}\n"), ("src/a.sq", "use pkg.b\n\npub fn f() {\n    b.g()\n}\n"), ("src/b.sq", "use pkg.a\n\npub fn g() {\n    a.f()\n}\n")]);
    let out = siq(&pkg, &["check"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("modules import each other: app.a -> app.b -> app.a"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn names_and_aliases_inside_modules_follow_the_rules() {
    // Naming is enforced in modules, a local may have an item's name (it means the local inside the function) and be bound
    // twice (6.1o), and one alias cannot mean two modules.
    let m = "pub fn BadName() -> Int {\n    1\n}\n\npub fn count() -> Int {\n    2\n}\n\npub fn f() -> Int {\n    let count = 3\n    count\n}\n\npub fn g() -> Int {\n    let n = 1\n    let n = 2\n    n + count()\n}\n\npub fn h(count: Int) -> Int {\n    count + 1\n}\n";
    let app = "use std.io\nuse std.fs as x\nuse pkg.m as x\n\npub fn main() !io {\n    io.print(\"hi\")\n}\n";
    let pkg = package("rules", &[("src/main.sq", app), ("src/m.sq", m)]);
    let out = siq(&pkg, &["check"]);
    let err = text(&out.stderr);
    assert!(err.contains("E0210") && err.contains("`bad_name`") || err.contains("must be snake_case"), "{err}");
    assert!(!err.contains("E0205"), "{err}");
    assert!(err.contains("E0201"), "{err}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// Several files of one package on the command line: an error of a module that the files share is printed once.
#[test]
fn checking_several_files_of_a_package_prints_each_error_once() {
    let pkg = package("check_once", &[("src/main.sq", "use pkg.a\n\npub fn main() {\n    print(a.f())\n}\n"), ("src/a.sq", "pub fn f() -> Int {\n    let x: Int = \"s\"\n    x\n}\n")]);
    let out = siq(&pkg, &["check", "src/a.sq", "src/main.sq"]);
    let err = text(&out.stderr);
    assert!(!out.status.success());
    assert_eq!(err.matches("E0400").count(), 1, "{err}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// A local (a parameter, a `let`) may have the name of a module-level function; it means the local in its function.
#[test]
fn a_local_may_reuse_the_name_of_a_function() {
    let m = "pub fn total(xs: List[Int]) -> Int {\n    xs.sum()\n}\n\npub fn show(total: Int) -> Str {\n    let count = total + 1\n    \"t={total} c={count}\"\n}\n\npub fn count() -> Int {\n    9\n}\n";
    let app = "use pkg.m\n\npub fn main() !io {\n    let total = m.total([1, 2, 3])\n    print(m.show(total))\n    print(m.count())\n}\n";
    let pkg = package("local_names", &[("src/main.sq", app), ("src/m.sq", m)]);
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout).replace("\r\n", "\n"), "t=6 c=7\n9\n", "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// An app with a dependency `greet` next door (`libs/greet`); `deps` is the app's `[deps]` line.
fn with_dep(name: &str, deps: &str, app: &str, lib: &str, extra: &str) -> PathBuf {
    let dir = scratch(name);
    assert!(siq(&dir, &["new", "app"]).status.success());
    let pkg = dir.join("app");
    let mut manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap();
    // `io` of `siq new` does not hold these.
    manifest = manifest.replace("allow = [\"io\"]", "allow = [\"io\", \"async\", \"ffi\", \"unsafe\"]");
    manifest.push_str(&format!("\n[deps]\n{deps}\n"));
    std::fs::write(pkg.join("siq.toml"), manifest).unwrap();
    std::fs::write(pkg.join("src/main.sq"), app).unwrap();
    let lib_dir = dir.join("libs/greet");
    std::fs::create_dir_all(lib_dir.join("src")).unwrap();
    std::fs::write(lib_dir.join("siq.toml"), "[package]\nname = \"greet\"\nversion = \"1.4.2\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(lib_dir.join("src/lib.sq"), lib).unwrap();
    std::fs::write(lib_dir.join("src/extra.sq"), extra).unwrap();
    pkg
}

const GREET_LIB: &str = "use pkg.extra\n\npub struct Greeting {\n    pub text: Str\n}\n\npub fn hello(name: Str) -> Greeting {\n    Greeting { text: \"Hello, {name}{extra.mark()}\" }\n}\n";
const GREET_EXTRA: &str = "pub fn mark() -> Str {\n    \"!\"\n}\n";
const GREET_APP: &str = "use std.io\nuse greet\nuse greet.extra as e\n\npub fn main() !io {\n    let g = greet.hello(\"Ada\")\n    io.print(\"{g.text} {e.mark()}\")\n}\n";

#[test]
fn a_path_dependency_provides_modules() {
    let pkg = with_dep("dep-ok", "greet = { path = \"../libs/greet\", version = \"1.4\" }", GREET_APP, GREET_LIB, GREET_EXTRA);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Hello, Ada! !\n");
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    assert_eq!(text(&Command::new(&exe).output().unwrap().stdout), "Hello, Ada! !\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn a_dependency_gets_only_the_capabilities_it_is_granted() {
    let lib = "use std.io\n\npub fn hello() !io {\n    io.print(\"hi\")\n}\n";
    let app = "use std.io\nuse greet\n\npub fn main() !io {\n    greet.hello()\n}\n";
    let pkg = with_dep("dep-caps", "greet = { path = \"../libs/greet\" }", app, lib, "");
    let out = siq(&pkg, &["check"]);
    assert!(!out.status.success());
    let err = text(&out.stderr);
    assert!(err.contains("E0214") && err.contains("package `greet` is not granted the capability `io`"), "{err}");
    // The report points into the dependency's file.
    assert!(err.contains("greet/src/lib.sq:3:"), "{err}");
    // Granting it makes the same program build and run.
    let manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap().replace("{ path = \"../libs/greet\" }", "{ path = \"../libs/greet\", caps = [\"io\"] }");
    std::fs::write(pkg.join("siq.toml"), manifest).unwrap();
    // The ceiling grew since the lock was written (by the check that failed): taking it is a word of its own.
    let out = siq(&pkg, &["run"]);
    assert!(!out.status.success() && text(&out.stderr).contains("--accept-caps"), "{}", text(&out.stderr));
    assert!(siq(&pkg, &["lock", "--accept-caps"]).status.success());
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "hi\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// `io` is the group of `fs net env proc time rand stdio` on both sides of a capability check (6.1j): a grant of `io`
/// covers `!fs`, a grant of `fs` does not cover `!io`, and the console (`stdio`) is a capability of its own that a
/// dependency does not get by default.
#[test]
fn capabilities_expand_io_in_both_directions() {
    // (what the library declares, what it is granted, whether the check passes)
    let cases: [(&str, &str, bool); 7] = [
        ("!fs", "[\"io\"]", true),
        ("!stdio", "[\"io\"]", true),
        ("!io", "[\"fs\"]", false),
        ("!fs", "[\"stdio\"]", false),
        ("!stdio", "[\"fs\"]", false),
        ("!stdio", "[\"stdio\"]", true),
        ("!stdio", "[]", false),
    ];
    for (k, (effect, grant, passes)) in cases.iter().enumerate() {
        let body = match *effect {
            "!fs" => "let _ = fs.exists(\"x\")",
            "!stdio" => "print(\"hi\")",
            _ => "print(\"hi\")
    let _ = fs.exists(\"x\")",
        };
        let lib = format!("pub fn hello() {effect} {{
    {body}
}}
");
        let app = "use greet

fn main() {
    greet.hello()
}
";
        let pkg = with_dep(&format!("dep-expand-{k}"), &format!("greet = {{ path = \"../libs/greet\", caps = {grant} }}"), app, &lib, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        if *passes {
            assert!(out.status.success(), "{effect} granted {grant}: {err}");
        } else {
            assert!(err.contains("E0214"), "{effect} granted {grant}: {err}");
        }
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
}

/// A package with `main.sq` at its root and no `src/main.sq` starts there.
#[test]
fn main_sq_at_the_root_of_a_package_is_the_start() {
    let dir = scratch("root-main");
    assert!(siq(&dir, &["new", "demo"]).status.success());
    let pkg = dir.join("demo");
    std::fs::remove_file(pkg.join("src/main.sq")).unwrap();
    std::fs::write(pkg.join("main.sq"), "fn main() {
    print(json.parse(\"1\").is_ok())
}
").unwrap();
    for cmd in [vec!["check"], vec!["run"]] {
        let out = siq(&pkg, &cmd);
        assert!(out.status.success(), "{cmd:?}: {}", text(&out.stderr));
    }
    assert_eq!(text(&siq(&pkg, &["run"]).stdout), "true
");
    // `src/main.sq` wins when both exist.
    std::fs::write(pkg.join("src/main.sq"), "fn main() {
    print(\"src\")
}
").unwrap();
    assert_eq!(text(&siq(&pkg, &["run"]).stdout), "src
");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn foreign_functions_need_the_ffi_capability() {
    let lib = "extern \"c\" {\n    fn getpid() -> Int\n}\n\npub fn pid() -> Int !ffi !unsafe {\n    getpid()\n}\n";
    let app = "use greet\n\npub fn main() {\n}\n";
    let pkg = with_dep("dep-ffi", "greet = { path = \"../libs/greet\" }", app, lib, "");
    let out = siq(&pkg, &["check"]);
    let err = text(&out.stderr);
    assert!(err.contains("`ffi`") && err.contains("`unsafe`"), "{err}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// 9.373: an `extern` block of a dependency is held to `ffi` and to `unsafe` by itself, with no function of the package that calls it (a mutant of the grant walk
/// that asked for `ffi` only survived the test above, where the function that uses the block asks for both).
#[test]
fn an_extern_block_needs_both_grants_by_itself() {
    let lib = "extern \"c\" {
    fn getpid() -> Int
}

pub fn one() -> Int {
    1
}
";
    let app = "use greet

pub fn main() {
}
";
    let only_ffi = with_dep("dep-extern-ffi", "greet = { path = \"../libs/greet\", caps = [\"ffi\"] }", app, lib, "");
    let out = siq(&only_ffi, &["check"]);
    let err = text(&out.stderr);
    assert!(!out.status.success() && err.contains("`unsafe`") && !err.contains("`ffi`"), "{err}");
    let _ = std::fs::remove_dir_all(only_ffi.parent().unwrap());
    let both = with_dep("dep-extern-both", "greet = { path = \"../libs/greet\", caps = [\"ffi\", \"unsafe\"] }", app, lib, "");
    let out = siq(&both, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(both.parent().unwrap());
}

/// 9.373: the effects a dependency writes on the methods of an `impl` and of a `trait` are held to its grant by what is declared, not only by what the code does
/// (two mutants of the grant walk that skipped them survived: the methods here perform nothing).
#[test]
fn declared_effects_of_methods_are_held_to_the_grant() {
    let app = "use greet

pub fn main() {
}
";
    for (name, lib) in [
        ("impl", "pub struct S {
    n: Int
}

impl S {
    pub fn f(self) -> Int !fs {
        1
    }
}
"),
        ("trait", "pub trait T {
    fn go(self) !fs
}
"),
    ] {
        let pkg = with_dep(&format!("dep-declared-{name}"), "greet = { path = \"../libs/greet\" }", app, lib, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains("E0214") && err.contains("`fs`"), "{name}: {err}");
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
        let ok = with_dep(&format!("dep-declared-{name}-granted"), "greet = { path = \"../libs/greet\", caps = [\"fs\"] }", app, lib, "");
        let out = siq(&ok, &["check"]);
        assert!(out.status.success(), "{name}: {}", text(&out.stderr));
        let _ = std::fs::remove_dir_all(ok.parent().unwrap());
    }
}

#[test]
fn dependency_declarations_are_checked() {
    // A dependency without a path, a name that is not the package's, a version it does
    // not meet, and a missing directory are each reported before compiling.
    for (deps, message) in [
        ("greet = \"1.4\"", "has no `path`"),
        ("other = { path = \"../libs/greet\" }", "the name must match"),
        ("greet = { path = \"../libs/greet\", version = \"2\" }", "requires version 2"),
        ("greet = { path = \"../libs/nowhere\" }", "no `siq.toml`"),
    ] {
        let pkg = with_dep("dep-bad", deps, GREET_APP, GREET_LIB, GREET_EXTRA);
        let out = siq(&pkg, &["check"]);
        assert_eq!(out.status.code(), Some(2), "{deps}");
        assert!(text(&out.stderr).contains(message), "{deps}: {}", text(&out.stderr));
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
}

#[test]
fn a_dependency_cannot_grant_what_it_does_not_hold() {
    let pkg = with_dep("dep-chain", "greet = { path = \"../libs/greet\", caps = [\"fs\"] }", GREET_APP, GREET_LIB, GREET_EXTRA);
    // greet depends on `deep`, asking for `net` that the app never gave greet.
    let greet = pkg.parent().unwrap().join("libs/greet");
    let mut manifest = std::fs::read_to_string(greet.join("siq.toml")).unwrap();
    manifest.push_str("\n[deps]\ndeep = { path = \"../deep\", caps = [\"net\"] }\n");
    std::fs::write(greet.join("siq.toml"), manifest).unwrap();
    let deep = pkg.parent().unwrap().join("libs/deep");
    std::fs::create_dir_all(deep.join("src")).unwrap();
    std::fs::write(deep.join("siq.toml"), "[package]\nname = \"deep\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(deep.join("src/lib.sq"), "pub fn f() -> Int {\n    1\n}\n").unwrap();
    let out = siq(&pkg, &["check"]);
    assert_eq!(out.status.code(), Some(2));
    assert!(text(&out.stderr).contains("`greet` grants `deep` the capability `net`"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn brief_diagnostics_are_one_line_each() {
    let dir = scratch("brief");
    let file = dir.join("a.sq");
    std::fs::write(&file, "use std.io\n\npub fn main() !io {\n    let x: Strin = \"a\"\n    io.print(x)\n    io.prnt(\"b\")\n}\n").unwrap();
    let out = siq(&dir, &["check", "--brief", "a.sq"]);
    assert!(!out.status.success());
    let lines: Vec<String> = text(&out.stderr).lines().map(str::to_string).collect();
    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].ends_with("a.sq:4:12 E0202 unknown type `Strin`"), "{}", lines[0]);
    // A guessed fix is marked with `?`; the edit reads `old=>new`.
    assert!(lines[1].ends_with("a.sq:6:8 E0209 module `std.io` has no item `prnt` | fix? prnt=>print"), "{}", lines[1]);
    // Without findings, nothing changes.
    std::fs::write(&file, "pub fn main() {\n}\n").unwrap();
    assert!(siq(&dir, &["check", "--brief", "a.sq"]).status.success());
    let _ = std::fs::remove_dir_all(&dir);
}

/// `comptime embed` in a module of a dependency (5.6c3): the path is relative to that module's file, and the
/// embedded file is part of what the lock pins.
#[test]
fn embedded_files_belong_to_their_package() {
    let lib = "pub fn logo() -> Bytes {\n    comptime embed(\"assets/logo.bin\")\n}\n\npub fn hello(name: Str) -> Str {\n    \"Hello, {name}\"\n}\n";
    let app = "use std.io\nuse greet\n\npub fn main() !io {\n    let note = comptime embed(\"note.txt\")\n    io.print(\"{greet.hello(\"Ada\")} {greet.logo()} {note.len()}\")\n}\n";
    let pkg = with_dep("embed-dep", "greet = { path = \"../libs/greet\" }", app, lib, GREET_EXTRA);
    let asset = pkg.parent().unwrap().join("libs/greet/src/assets/logo.bin");
    std::fs::create_dir_all(asset.parent().unwrap()).unwrap();
    std::fs::write(&asset, [1u8, 2, 255, 0, 13, 10]).unwrap();
    std::fs::write(pkg.join("src/note.txt"), "four").unwrap();
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Hello, Ada [1, 2, 255, 0, 13, 10] 4\n");
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    assert_eq!(text(&Command::new(&exe).output().unwrap().stdout), "Hello, Ada [1, 2, 255, 0, 13, 10] 4\n");
    // Another logo is another dependency: the lock follows it by itself (a path dependency is local).
    let locked = std::fs::read_to_string(pkg.join("siq.lock")).unwrap();
    std::fs::write(&asset, [9u8, 9]).unwrap();
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Hello, Ada [9, 9] 4\n", "{}", text(&out.stderr));
    assert_ne!(std::fs::read_to_string(pkg.join("siq.lock")).unwrap(), locked);
    // A file that is not there is reported at the `embed` that names it.
    std::fs::remove_file(pkg.join("src/note.txt")).unwrap();
    let out = siq(&pkg, &["check"]);
    assert!(text(&out.stderr).contains("error[E0473]: cannot read the file `note.txt` to embed") || text(&out.stdout).contains("error[E0473]: cannot read the file `note.txt` to embed"), "{}{}", text(&out.stdout), text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// `comptime embed` reads the files of its own package alone (7.3, E0467): a dependency with `caps = []` cannot put a file
/// of the machine that builds it into the program, by `..`, by an absolute path or by a drive, and what it may embed from
/// inside its package (`../assets/..` from `src/`) is part of what the lock pins.
#[test]
fn embed_stays_inside_its_package() {
    let app = "use std.io\nuse greet\n\npub fn main() !io {\n    io.print(\"{greet.leak()}\")\n}\n";
    let lib = |path: &str| format!("pub fn leak() -> Int {{\n    let b = comptime embed(\"{path}\")\n    b.len()\n}}\n");
    let pkg = with_dep("embed-out", "greet = { path = \"../libs/greet\" }", app, &lib("../../secret/key.txt"), GREET_EXTRA);
    let libs = pkg.parent().unwrap().join("libs");
    std::fs::create_dir_all(libs.join("secret")).unwrap();
    std::fs::write(libs.join("secret/key.txt"), "0123456789").unwrap();
    let both = |out: &Output| format!("{}{}", text(&out.stdout), text(&out.stderr));
    // The probe: the file beside the dependency is outside it. It is refused, before and after `siq lock`.
    assert!(siq(&pkg, &["lock"]).status.success());
    let out = siq(&pkg, &["run"]);
    assert!(!out.status.success(), "{}", both(&out));
    assert!(both(&out).contains("error[E0467]"), "{}", both(&out));
    assert!(both(&out).contains("`../../secret/key.txt` leaves the package directory"), "{}", both(&out));
    assert!(!text(&out.stdout).contains("10"), "the file was read: {}", both(&out));
    for (path, why) in [
        ("/etc/hosts", "is an absolute path"),
        ("\\\\\\\\host\\\\share\\\\x", "is an absolute path"),
        ("C:/Windows/win.ini", "is an absolute path (a drive)"),
        ("c:key.txt", "is an absolute path (a drive)"),
        ("../k.txt:stream", "a `:`"),
        ("...", "which Windows reads as another name"),
        ("NUL", "the name of a Windows device"),
        ("../assets/con.txt", "the name of a Windows device"),
        ("com1", "the name of a Windows device"),
        ("src/Lpt9 .log", "the name of a Windows device"),
        ("src/../../../x", "leaves the package directory"),
    ] {
        std::fs::write(libs.join("greet/src/lib.sq"), lib(path)).unwrap();
        assert!(siq(&pkg, &["lock"]).status.success());
        let out = siq(&pkg, &["run"]);
        assert!(!out.status.success(), "{path}: {}", both(&out));
        assert!(both(&out).contains("error[E0467]") && both(&out).contains(why), "{path}: {}", both(&out));
    }
    // A file of the package outside `src` is fine, `..` and all, and the lock pins its bytes.
    std::fs::write(libs.join("greet/src/lib.sq"), lib("../assets/a.bin")).unwrap();
    std::fs::create_dir_all(libs.join("greet/assets")).unwrap();
    std::fs::write(libs.join("greet/assets/a.bin"), [1u8, 2, 3]).unwrap();
    assert!(siq(&pkg, &["lock"]).status.success());
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout), "3\n", "{}", both(&out));
    let locked = std::fs::read_to_string(pkg.join("siq.lock")).unwrap();
    std::fs::write(libs.join("greet/assets/a.bin"), [1u8, 2, 3, 4]).unwrap();
    assert_eq!(text(&siq(&pkg, &["run"]).stdout), "4\n");
    assert_ne!(std::fs::read_to_string(pkg.join("siq.lock")).unwrap(), locked, "the lock pins the bytes of the embedded file");
    // The root package is held to the same: its own directory, not the one above.
    std::fs::write(pkg.join("note.txt"), "12345").unwrap();
    std::fs::write(pkg.parent().unwrap().join("outside.txt"), "1").unwrap();
    let root = |path: &str| format!("use std.io\n\npub fn main() !io {{\n    let b = comptime embed(\"{path}\")\n    io.print(\"{{b.len()}}\")\n}}\n");
    std::fs::write(pkg.join("src/main.sq"), root("../note.txt")).unwrap();
    assert_eq!(text(&siq(&pkg, &["run"]).stdout), "5\n");
    std::fs::write(pkg.join("src/main.sq"), root("../../outside.txt")).unwrap();
    let out = siq(&pkg, &["run"]);
    assert!(!out.status.success() && both(&out).contains("error[E0467]"), "{}", both(&out));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn the_lock_pins_dependencies_by_content() {
    let pkg = with_dep("lock", "greet = { path = \"../libs/greet\" }", GREET_APP, GREET_LIB, GREET_EXTRA);
    // The first build writes the lock.
    assert!(siq(&pkg, &["run"]).status.success());
    let lock = std::fs::read_to_string(pkg.join("siq.lock")).unwrap();
    let line = lock.lines().find(|l| l.starts_with("dep ")).unwrap();
    let parts: Vec<&str> = line.split(' ').collect();
    assert_eq!(&parts[..3], ["dep", "greet", "1.4.2"]);
    assert_eq!(parts[3].len(), 64);
    assert!(siq(&pkg, &["run"]).status.success(), "an unchanged dependency passes");
    // Changing the dependency's code rewrites its line in the lock, with no message (the dependency is a local path).
    let extra = pkg.parent().unwrap().join("libs/greet/src/extra.sq");
    std::fs::write(&extra, "pub fn mark() -> Str {\n    \"?\"\n}\n").unwrap();
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success() && !text(&out.stderr).contains("siq.lock"), "{}", text(&out.stderr));
    assert_ne!(std::fs::read_to_string(pkg.join("siq.lock")).unwrap(), lock);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "Hello, Ada? ?\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn builds_are_reproducible() {
    let pkg = with_dep("repro", "greet = { path = \"../libs/greet\" }", GREET_APP, GREET_LIB, GREET_EXTRA);
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    assert!(siq(&pkg, &["build"]).status.success());
    let first = std::fs::read(&exe).unwrap();
    std::fs::remove_dir_all(pkg.join("target")).unwrap();
    assert!(siq(&pkg, &["build"]).status.success());
    assert!(first == std::fs::read(&exe).unwrap(), "two builds of the same sources differ");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn semver_compares_the_public_api_with_the_release() {
    let v1 = "pub fn area(w: Int, h: Int) -> Int {\n    w * h\n}\n\npub struct Pt {\n    pub x: Int\n}\n\nfn hidden() -> Int {\n    1\n}\n";
    let pkg = package("semver", &[("src/main.sq", "print(1)\n"), ("src/shapes.sq", v1)]);
    // No baseline yet.
    assert_eq!(siq(&pkg, &["semver"]).status.code(), Some(1));
    assert!(siq(&pkg, &["lock", "--release"]).status.success());
    let ok = siq(&pkg, &["semver"]);
    assert!(ok.status.success(), "{}", text(&ok.stderr));
    let set_version = |v: &str| {
        let m = std::fs::read_to_string(pkg.join("siq.toml")).unwrap();
        let m: String = m.lines().map(|l| if l.starts_with("version") { format!("version = \"{v}\"") } else { l.to_string() }).collect::<Vec<_>>().join("\n");
        std::fs::write(pkg.join("siq.toml"), m + "\n").unwrap();
    };
    // A private change needs nothing; a new public item needs a minor version.
    std::fs::write(pkg.join("src/shapes.sq"), format!("{v1}\npub fn perimeter(w: Int, h: Int) -> Int {{\n    2 * (w + h)\n}}\n")).unwrap();
    let out = siq(&pkg, &["semver"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("needs a minor bump") && text(&out.stderr).contains("added: shapes: pub fn perimeter"), "{}", text(&out.stderr));
    set_version("0.1.1");
    assert!(siq(&pkg, &["semver"]).status.success(), "before 1.0 a patch step may add items");
    // Changing a signature is breaking: before 1.0 that needs a minor step.
    std::fs::write(pkg.join("src/shapes.sq"), v1.replace("w: Int, h: Int", "w: Int, h: Int, d: Int")).unwrap();
    let out = siq(&pkg, &["semver"]);
    assert!(text(&out.stderr).contains("needs a major bump") && text(&out.stderr).contains("changed: shapes: pub fn area"), "{}", text(&out.stderr));
    set_version("0.2.0");
    assert!(siq(&pkg, &["semver"]).status.success());
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn import_aliases_belong_to_the_file_that_writes_them() {
    // `m` is `std.math` in one module and `std.time` in another, and a third uses the name
    // `math` for a local while the first imports `std.math` under that name.
    let a = "use std.math as m\n\npub fn big(n: Int) -> Int {\n    m.max(n, 10)\n}\n";
    let b = "use std.time as m\n\npub fn stamp() -> Bool !time {\n    m.unix_millis() > 0\n}\n";
    let c = "use std.math\n\npub fn small(n: Int) -> Int {\n    math.min(n, 3)\n}\n";
    let d = "pub fn local(n: Int) -> Int {\n    let math = n + 1\n    math\n}\n";
    let app = "use pkg.a\nuse pkg.b\nuse pkg.c\nuse pkg.d\nuse std.math as m\n\nprint(\"{a.big(2)} {b.stamp()} {c.small(9)} {d.local(4)} {m.max(1, 2)}\")\n";
    let pkg = package("aliases", &[("src/main.sq", app), ("src/a.sq", a), ("src/b.sq", b), ("src/c.sq", c), ("src/d.sq", d)]);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "10 true 3 5 2\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

#[test]
fn a_module_cannot_define_a_built_in_name() {
    let m = "pub fn none() -> Int {\n    0\n}\n";
    let app = "use pkg.m\n\nprint(m.none())\n";
    let pkg = package("builtin", &[("src/main.sq", app), ("src/m.sq", m)]);
    let out = siq(&pkg, &["check"]);
    assert!(!out.status.success());
    assert!(text(&out.stderr).contains("E0201") && text(&out.stderr).contains("`none` is a built-in name") && text(&out.stderr).contains("src/m.sq:1:"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// 6.1r: a package's own modules are `use pkg.x`, and `use app.x` (the package's own name, which a model writes: ten of the Haiku runs of the large
/// set) is the same import. It checked and then built as a call of a function nothing defines (E0481 natively, "not available" on the
/// interpreter); now it is the module. A path that names no package (`use zzz.x`) is E0212 where it is written.
#[test]
fn the_package_name_imports_its_own_modules() {
    let parse = "pub struct Cmd {\n    pub op: Str\n    pub a: Str\n    pub n: Int\n}\n\npub fn parse_line(line: Str) -> Res[Cmd, Str] {\n    let ws = line.split(\"\")\n    if ws.len() == 0 {\n        return err(\"empty\")\n    }\n    if ws[0] != \"open\" and ws[0] != \"close\" {\n        return err(\"unknown command\")\n    }\n    if ws.len() < 2 {\n        return err(\"bad syntax\")\n    }\n    let n = if ws.len() > 2 { ws[2].parse_int().unwrap_or(0) } else { 0 }\n    ok(Cmd { op: ws[0], a: ws[1], n: n })\n}\n\npub fn size(s: Str) -> Int {\n    s.len()\n}\n";
    let ledger = "use app.parse\n\npub fn apply(mut accts: Map[Str, Int], c: parse.Cmd) -> Res[Unit, Str] {\n    if c.op == \"open\" {\n        if accts.contains(c.a) {\n            return err(\"account exists\")\n        }\n        accts.insert(c.a, c.n)\n        return ok(())\n    }\n    if not accts.contains(c.a) {\n        return err(\"no such account\")\n    }\n    accts.remove(c.a)\n    ok(())\n}\n";
    let rules = "use app.parse\nuse app.ledger as l\n\npub fn fact(n: Int) -> Int {\n    if n <= 1 {\n        return parse.size(\"a\")\n    }\n    n * fact(n - 1)\n}\n\npub fn open(name: Str) -> Bool {\n    var accts: Map[Str, Int] = Map.new()\n    match parse.parse_line(\"open {name} 3\") {\n        ok(c) => l.apply(mut accts, c).is_ok()\n        err(_) => false\n    }\n}\n";
    let main = "use app.parse\nuse app.ledger\nuse app.deep.rules as r\n\nfn run(text: Str) {\n    var accts: Map[Str, Int] = Map.new()\n    for line in text.lines() {\n        match parse.parse_line(line.trim()) {\n            ok(c) => match ledger.apply(mut accts, c) {\n                ok(_) => {}\n                err(m) => print(\"rejected: {m}\")\n            }\n            err(m) => print(\"bad: {m}\")\n        }\n    }\n    for n in accts.keys().sorted() {\n        print(\"{n} {accts[n]}\")\n    }\n    let sizes = [\"a\", \"bb\", \"ccc\"].map(parse.size)\n    print(\"{sizes} {r.fact(5)} {r.open(\"z\")}\")\n}\n\nfn main() {\n    run(\"open a 5\\nopen b 7\\nopen a 1\\nbogus\\nclose a\")\n}\n";
    let want = "rejected: account exists\nbad: unknown command\nb 7\n[1, 2, 3] 120 true\n";
    let pkg = package("own_name", &[("src/main.sq", main), ("src/parse.sq", parse), ("src/ledger.sq", ledger), ("src/deep/rules.sq", rules)]);
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success() && !text(&out.stderr).contains("warning"), "{}", text(&out.stderr));
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), want);
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let out = siq(&pkg, &["build", "--check-leaks"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
        let out = Command::new(&exe).output().unwrap();
        assert_eq!(text(&out.stdout), want);
    }
    // The same package written with `pkg` gives the same program.
    for f in ["src/main.sq", "src/ledger.sq", "src/deep/rules.sq"] {
        let body = std::fs::read_to_string(pkg.join(f)).unwrap().replace("use app.", "use pkg.");
        std::fs::write(pkg.join(f), body).unwrap();
    }
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());

    // And for wasm (no `split`: it is not there).
    let parse = "pub fn size(s: Str) -> Int {\n    s.len()\n}\n\npub fn twice(n: Int) -> Int {\n    n * 2\n}\n";
    let main = "use app.parse\n\nfn main() {\n    print(parse.twice(parse.size(\"abc\")))\n}\n";
    let pkg = package("own_name_wasm", &[("src/main.sq", main), ("src/parse.sq", parse)]);
    let out = siq(&pkg, &["build", "--target", "wasm"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert!(pkg.join("target").join("app.wasm").is_file(), "{}", text(&out.stdout));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());

    // A path that names no package: not `pkg`, not the package's own name, not a dependency, not `std`.
    let app = "use zzz.other\nuse pkg.parse\nuse app\n\nfn main() {\n    print(parse.size(\"ab\"))\n}\n";
    let pkg = package("no_package", &[("src/main.sq", app), ("src/parse.sq", parse)]);
    let out = siq(&pkg, &["check", "--json"]);
    let v = common::json::parse(&text(&out.stdout)).unwrap();
    let found: Vec<(String, String)> = v.as_array().unwrap()[0]
        .get("diagnostics")
        .unwrap()
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d.get("code").and_then(common::json::Value::as_str).unwrap().to_string(), d.get("msg").and_then(common::json::Value::as_str).unwrap().to_string()))
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found.iter().all(|(c, _)| c == "E0212"), "{found:?}");
    assert!(found[0].1.contains("`zzz` is neither `pkg`, `std` nor a dependency"), "{found:?}");
    assert!(found[1].1.contains("`use app` names no module"), "{found:?}");
    let out = siq(&pkg, &["build"]);
    assert!(!out.status.success() && !text(&out.stderr).contains("E0481"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// 6.1r: a function of a module used as a value (`xs.map(parse.size)`, passed, stored, generic, through an alias) is the function: the
/// interpreter said "not available yet" and the native backend refused it (E0481), after a clean check. Interpreter, native and wasm agree.
#[test]
fn module_functions_are_values() {
    let parse = r#"pub fn size(s: Str) -> Int {
    s.len()
}

pub fn twice(n: Int) -> Int {
    n * 2
}

pub fn ident[T](x: T) -> T {
    x
}

pub struct Op {
    pub name: Str
    pub run: |Int| -> Int
}

pub fn ops() -> List[Op] {
    [Op { name: "twice", run: twice }, Op { name: "inc", run: |n| n + 1 }]
}

pub fn fold_with(xs: List[Int], f: |Int, Int| -> Int) -> Int {
    var t = 0
    for x in xs {
        t = f(t, x)
    }
    t
}

fn plus(a: Int, b: Int) -> Int {
    a + b
}

pub fn sum(xs: List[Int]) -> Int {
    fold_with(xs, plus)
}

pub fn product(a: Int, b: Int) -> Int {
    a * b
}
"#;
    let main = r#"use pkg.parse
use app.parse as p2

fn apply(f: |Int| -> Int, n: Int) -> Int {
    f(n)
}

fn parse_value(s: Str) -> Int {
    s.int_or(0)
}

fn main() {
    let sizes = ["a", "bb", "ccc"].map(parse.size)
    print("{sizes}")
    print("{[1, 2, 3].map(p2.twice)}")
    print("{apply(parse.twice, 21)}")
    let f = parse.twice
    print("{f(4)}")
    let g: |Str| -> Str = parse.ident
    print("{g("x")} {[1, 2].map(parse.ident)}")
    for op in parse.ops() {
        print("{op.name} {(op.run)(10)}")
    }
    print("{parse.fold_with([1, 2, 3, 4], parse.product)} {parse.sum([1, 2, 3, 4])}")
    print("{["1", "2"].map(parse_value)}")
}
"#;
    let want = "[1, 2, 3]\n[2, 4, 6]\n42\n8\nx [1, 2]\ntwice 20\ninc 11\n0 10\n[1, 2]\n";
    let pkg = package("module_values", &[("src/main.sq", main), ("src/parse.sq", parse)]);
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success() && !text(&out.stderr).contains("warning"), "{}", text(&out.stderr));
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let out = siq(&pkg, &["build", "--check-leaks"]);
        assert!(out.status.success(), "{}", text(&out.stderr));
        let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
        let out = Command::new(&exe).output().unwrap();
        assert_eq!(text(&out.stdout), want);
    }
    let out = siq(&pkg, &["build", "--target", "wasm"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// Makes a link at `at` to `target` (a directory when `dir`): a symbolic link, a junction on Windows for a directory (no privilege
/// needed); `false` when the system refuses (a symbolic link to a file on Windows needs one).
fn make_link(target: &Path, at: &Path, dir: bool) -> bool {
    #[cfg(unix)]
    {
        let _ = dir;
        std::os::unix::fs::symlink(target, at).is_ok()
    }
    #[cfg(windows)]
    {
        if dir {
            let back = |p: &Path| p.to_string_lossy().replace('/', "\\");
            Command::new("cmd").args(["/C", "mklink", "/J", &back(at), &back(target)]).output().unwrap().status.success()
        } else {
            std::os::windows::fs::symlink_file(target, at).is_ok()
        }
    }
}

/// 7.3a: no name below the package directory on the way to an embedded file may be a link (a link that points outside is the
/// hole; one that points inside is refused too, so that a build reads the same files where git makes no links), and the file read is
/// the one the folded path names (`jn/../x` is the package's `x`, not the link target's parent's).
#[test]
fn embed_refuses_a_link_in_the_package() {
    let dir = scratch("embed-link");
    assert!(siq(&dir, &["new", "demo"]).status.success());
    let pkg = dir.join("demo");
    let secret = dir.join("secret");
    std::fs::create_dir_all(&secret).unwrap();
    std::fs::write(secret.join("key.txt"), "0123456789").unwrap();
    std::fs::create_dir_all(pkg.join("assets")).unwrap();
    std::fs::write(pkg.join("assets/a.bin"), [1u8, 2, 3]).unwrap();
    // (The links stand outside `src/`: one inside it refuses the package as a whole, `package_paths.rs`.)
    // `dir/assets/a.bin` is what `jn/../assets/a.bin` is where the system resolves `..` after a link.
    std::fs::create_dir_all(dir.join("assets")).unwrap();
    std::fs::write(dir.join("assets/a.bin"), [1u8, 2, 3, 4, 5, 6, 7]).unwrap();
    let mut links: Vec<PathBuf> = vec![];
    let mut cases: Vec<&str> = vec![];
    let jn = pkg.join("jn");
    assert!(make_link(&secret, &jn, true), "a link to a directory");
    links.push(jn);
    cases.push("../jn/key.txt");
    let inner = pkg.join("inner");
    assert!(make_link(&pkg.join("assets"), &inner, true), "a link to a directory");
    links.push(inner);
    cases.push("../inner/a.bin");
    let fl = pkg.join("fl.txt");
    if make_link(&secret.join("key.txt"), &fl, false) {
        links.push(fl);
        cases.push("../fl.txt");
    } else {
        eprintln!("skipped: a symbolic link to a file needs a privilege on Windows");
    }
    let root = |path: &str| format!("use std.io\n\npub fn main() !io {{\n    let b = comptime embed(\"{path}\")\n    io.print(\"{{b.len()}}\")\n}}\n");
    let both = |out: &Output| format!("{}{}", text(&out.stdout), text(&out.stderr));
    for path in &cases {
        std::fs::write(pkg.join("src/main.sq"), root(path)).unwrap();
        let out = siq(&pkg, &["run"]);
        assert!(!out.status.success(), "{path}: {}", both(&out));
        assert!(both(&out).contains("error[E0467]") && both(&out).contains("goes through the link"), "{path}: {}", both(&out));
    }
    std::fs::write(pkg.join("src/main.sq"), root("../jn/../assets/a.bin")).unwrap();
    let out = siq(&pkg, &["run"]);
    assert!(!out.status.success() || text(&out.stdout) == "3\n", "{}", both(&out));
    // Without a link on the way a file is read as before.
    std::fs::write(pkg.join("src/main.sq"), root("../assets/a.bin")).unwrap();
    assert_eq!(text(&siq(&pkg, &["run"]).stdout), "3\n");
    for l in &links {
        if std::fs::remove_file(l).is_err() {
            let _ = std::fs::remove_dir(l);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ---- 7.4: `proc = [..]` grants name the programs a dependency may start

/// A program `siqhelper` (built here, so no test depends on a tool the machine may not have): it prints each argument on a line
/// and ends with status 5. Returns the directory that holds it, for a `PATH`.
fn helper_dir(name: &str) -> PathBuf {
    let dir = scratch(name);
    std::fs::write(dir.join("siqhelper.sq"), "fn main() {\n    for a in args() {\n        print(\"arg:{a}\")\n    }\n    proc.exit(5)\n}\n").unwrap();
    let exe = dir.join(if cfg!(windows) { "siqhelper.exe" } else { "siqhelper" });
    let out = siq(&dir, &["build", "siqhelper.sq", "-o", exe.to_str().unwrap()]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    dir
}

/// Runs `exe` with the directory `dir` first on `PATH`.
fn run_with_path(exe: &Path, dir: &Path) -> Output {
    let mut paths = vec![dir.to_path_buf()];
    paths.extend(std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()));
    Command::new(exe).env("PATH", std::env::join_paths(paths).unwrap()).output().unwrap()
}

const PROC_APP: &str = "use greet\n\nfn main() -> Int {\n    match greet.go() {\n        ok(n) => {\n            print(\"status {n}\")\n            0\n        }\n        err(e) => {\n            print(\"failed: {e}\")\n            1\n        }\n    }\n}\n";

#[test]
fn a_proc_grant_lets_a_dependency_start_the_named_program_only() {
    let helper = helper_dir("proc-helper");
    let lib = "use std.proc\n\npub fn go() -> Res[Int, Str] !proc {\n    proc.run(\"siqhelper\", [\"a b\", \"c\\\"d\", \"\", \"e\\\\\", \"-c\"])\n}\n";
    let pkg = with_dep("proc-ok", "greet = { path = \"../libs/greet\", caps = [{ proc = [\"siqhelper\"] }] }", PROC_APP, lib, "");
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    let out = run_with_path(&exe, &helper);
    assert_eq!(text(&out.stdout), "arg:a b\narg:c\"d\narg:\narg:e\\\narg:-c\nstatus 5\n", "{}", text(&out.stderr));
    // The program is looked up in PATH and nowhere else: without it the start fails, and the program says why.
    let out = Command::new(&exe).env("PATH", "").output().unwrap();
    assert!(text(&out.stdout).starts_with("failed: cannot start `siqhelper`"), "{}", text(&out.stdout));
    let _ = std::fs::remove_dir_all(&helper);
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// 8.5: a grant covers `proc.command("name")` and `proc.output("name", args)` too: the output of the program is read, and the
/// methods of the command are not checked (the program is the literal).
#[test]
fn a_proc_grant_covers_command_and_output() {
    let helper = helper_dir("proc-helper-cmd");
    let lib = "use std.proc\n\npub fn go() -> Res[Int, Str] !proc {\n    match proc.command(\"siqhelper\").args([\"a b\", \"c\"]).env(\"K\", \"V\").timeout(20000).output() {\n        ok(o) => {\n            let again = proc.output(\"siqhelper\", [\"x\"])\n            ok(o.status * 1000 + o.stdout.text().unwrap_or(\"\").lines().len() * 10 + again.unwrap().stdout.text().unwrap_or(\"\").lines().len())\n        }\n        err(e) => err(e.message())\n    }\n}\n";
    let pkg = with_dep("proc-cmd", "greet = { path = \"../libs/greet\", caps = [{ proc = [\"siqhelper\"] }] }", PROC_APP, lib, "");
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    let out = run_with_path(&exe, &helper);
    // Status 5, two lines from the first run and one from the second.
    let want = "status 5021\n";
    assert_eq!(text(&out.stdout), want, "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&helper);
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// 8.5: `std.proc` has types of its own now (`proc.Output`, `proc.Err`), and a program with a module named `proc` (the compiler
/// itself has one) still builds: the library names its own module first.
#[test]
fn a_module_named_proc_does_not_hide_the_library() {
    let dir = scratch("proc-named");
    assert!(siq(&dir, &["new", "app"]).status.success());
    let pkg = dir.join("app");
    std::fs::write(pkg.join("src/proc.sq"), "pub fn hello() -> Int {\n    7\n}\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.proc\n\nfn main() -> Int {\n    print(\"{proc.hello()}\")\n    0\n}\n").unwrap();
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(text(&out.stdout), "7\n", "{}", text(&out.stderr));
    // The same through the interpreter.
    assert_eq!(text(&siq(&pkg, &["run"]).stdout), "7\n");
}

#[test]
fn a_dependency_cannot_start_another_program_or_a_shell() {
    let granted = "[{ proc = [\"siqhelper\"] }]";
    // (what the dependency does, the code it gets, the grant)
    let cases: [(&str, &str, &str); 24] = [
        ("var c = proc.command(\"siqhelper\")\n    c.program = \"sh\"\n    ok(0)", "E0216", granted),
        ("let c = proc.Command { program: \"sh\", args: [], vars: [], clear: false, dir: \"\", input: none, millis: 0, limit: 1, merge: false }\n    ok(0)", "E0216", granted),
        ("match proc.command(\"other\").output() {\n        ok(o) => ok(o.status)\n        err(e) => err(e.message())\n    }", "E0219", granted),
        ("match proc.output(\"sh\", [\"-c\", \"siqhelper\"]) {\n        ok(o) => ok(o.status)\n        err(e) => err(e.message())\n    }", "E0219", granted),
        ("let first = proc.command(\"siqhelper\").status()\n    let other = proc.command(\"zzz\").status()\n    ok(0)", "E0219", granted),
        ("let name = \"siqhelper\"\n    match proc.command(name).status() {\n        ok(n) => ok(n)\n        err(e) => err(e.message())\n    }", "E0220", granted),
        ("let f = proc.command\n    ok(f(\"siqhelper\").args([]).timeout(5).output().is_ok().to[Int]())", "E0220", granted),
        ("match proc.spawn(\"sh\", [\"-c\", \"siqhelper\"]) {\n        ok(c) => ok(c.id())\n        err(e) => err(e.message())\n    }", "E0219", granted),
        ("let name = \"siqhelper\"\n    ok(proc.spawn(name, []).is_ok().to[Int]())", "E0220", granted),
        ("ok(proc.command(\"other\").open_stdin(0).spawn().is_ok().to[Int]())", "E0219", granted),
        ("proc.run(\"other\", [])", "E0219", granted),
        ("proc.run(\"sh\", [\"-c\", \"siqhelper\"])", "E0219", granted),
        ("proc.run(\"cmd\", [\"/c\", \"siqhelper\"])", "E0219", granted),
        ("proc.run(\"env\", [\"siqhelper\"])", "E0219", granted),
        ("proc.run(\"/usr/bin/siqhelper\", [])", "E0219", granted),
        ("proc.run(\"./siqhelper\", [])", "E0219", granted),
        ("proc.run(\"siqhelper.exe\", [])", "E0219", granted),
        ("proc.run(\"SIQHELPER\", [])", "E0219", granted),
        ("proc.run(\"siqhelper\", [])", "E0219", "[\"proc\"]"),
        ("proc.run(\"siqhelper\", [])", "E0219", "[\"io\"]"),
        ("let name = \"siqhelper\"\n    proc.run(name, [])", "E0220", granted),
        ("proc.run(\"siq\" + \"helper\", [])", "E0220", granted),
        ("let f = proc.run\n    f(\"siqhelper\", [])", "E0220", granted),
        ("let first = proc.run(\"siqhelper\", [])\n    let other = proc.run(\"zzz\", [])\n    other", "E0219", granted),
    ];
    for (k, (body, code, grant)) in cases.iter().enumerate() {
        let lib = format!("use std.proc\n\npub fn go() -> Res[Int, Str] !proc {{\n    {body}\n}}\n");
        let pkg = with_dep(&format!("proc-no-{k}"), &format!("greet = {{ path = \"../libs/greet\", caps = {grant} }}"), PROC_APP, &lib, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains(code), "{body} granted {grant}: {err}");
        // The report points into the dependency.
        assert!(err.contains("greet/src/lib.sq:"), "{err}");
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
    // A module that names `std.proc` another way, a private helper, and `proc` reached without `use`.
    let others: [(&str, &str); 3] = [
        ("use std.proc as p\n\npub fn go() -> Res[Int, Str] !proc {\n    p.run(\"sh\", [])\n}\n", "E0219"),
        ("use std.proc\n\nfn helper(n: Str) -> Res[Int, Str] !proc {\n    proc.run(n, [])\n}\n\npub fn go() -> Res[Int, Str] !proc {\n    helper(\"siqhelper\")\n}\n", "E0220"),
        ("pub fn go() -> Res[Int, Str] !proc {\n    proc.run(\"sh\", [])\n}\n", "E0219"),
    ];
    for (k, (lib, code)) in others.iter().enumerate() {
        let pkg = with_dep(&format!("proc-other-{k}"), &format!("greet = {{ path = \"../libs/greet\", caps = {granted} }}"), PROC_APP, lib, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains(code), "{lib}: {err}");
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
    // In the second module of the package.
    let lib = "use pkg.extra\n\npub fn go() -> Res[Int, Str] !proc {\n    extra.go()\n}\n";
    let extra = "use std.proc\n\npub fn go() -> Res[Int, Str] !proc {\n    proc.run(\"sh\", [])\n}\n";
    let pkg = with_dep("proc-no-extra", &format!("greet = {{ path = \"../libs/greet\", caps = {granted} }}"), PROC_APP, lib, extra);
    let err = text(&siq(&pkg, &["check"]).stderr);
    assert!(err.contains("E0219") && err.contains("greet/src/extra.sq:"), "{err}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    // `proc.exit` is only the effect `proc`: a plain grant of it lets a dependency end the program, and starts nothing.
    let lib = "use std.proc\n\npub fn go() -> Res[Int, Str] !proc {\n    proc.exit(3)\n    ok(0)\n}\n";
    let pkg = with_dep("proc-exit", "greet = { path = \"../libs/greet\", caps = [\"proc\"] }", PROC_APP, lib, "");
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    // The granted program may be started with its input open, and written to.
    let lib = "use std.proc\n\npub fn go() -> Res[Int, Str] !proc !async {\n    let c = proc.command(\"siqhelper\").open_stdin(0).spawn().map_err(|e| e.message())?\n    c.write_line(\"x\").map_err(|e| e.message())?\n    c.close_stdin()\n    ok(0)\n}\n";
    let pkg = with_dep("proc-talk", "greet = { path = \"../libs/greet\", caps = [{ proc = [\"siqhelper\"] }, \"async\"] }", PROC_APP, lib, "");
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    // `siq explain` knows both codes.
    for code in ["E0219", "E0220"] {
        let out = Command::new(common::siq()).args(["explain", code]).output().unwrap();
        assert!(out.status.success() && text(&out.stdout).contains("proc"), "{code}");
    }
}

#[test]
fn a_proc_grant_is_checked_where_the_manifest_is_read() {
    let lib = "use std.proc\n\npub fn go() -> Res[Int, Str] !proc {\n    proc.run(\"siqhelper\", [])\n}\n";
    let bad = [
        ("[{ proc = [\"/bin/sh\"] }]", "not a program name"),
        ("[{ proc = [\"a\\\\b\"] }]", "not a program name"),
        ("[{ proc = [\"C:x\"] }]", "not a program name"),
        ("[{ proc = [\"..\"] }]", "not a program name"),
        ("[{ proc = [\"run.bat\"] }]", "not a program name"),
        ("[{ proc = [\"run.CMD\"] }]", "not a program name"),
        ("[{ proc = [\"\"] }]", "not a program name"),
        ("[{ proc = [] }]", "names no program"),
        ("[{ fs = [\"x\"] }]", "takes no list"),
        ("[{ proc = \"sh\" }]", "must be an array"),
        ("[3]", "must hold strings"),
    ];
    for (k, (grant, message)) in bad.iter().enumerate() {
        let pkg = with_dep(&format!("proc-bad-{k}"), &format!("greet = {{ path = \"../libs/greet\", caps = {grant} }}"), PROC_APP, lib, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains(message), "{grant}: {err}");
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
    // Several programs, and the same one twice, are fine; the grant implies the effect `proc`.
    let pkg = with_dep("proc-many", "greet = { path = \"../libs/greet\", caps = [{ proc = [\"siqhelper\", \"tool2\", \"siqhelper\"] }, \"stdio\"] }", PROC_APP, lib, "");
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// The root holds what its `[caps] allow` lists, and grants no more: `check` says so as `audit` does, and nothing is locked.
#[test]
fn the_root_grants_only_what_its_caps_list() {
    let dir = scratch("root-grant");
    let write = |rel: &str, body: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    };
    let manifest = |allow: &str| format!("[package]\nname = \"app\"\nversion = \"1.0.0\"\nedition = \"2027\"\n{allow}\n[deps]\nutil = {{ path = \"../util\", caps = [\"env\"] }}\n");
    write("app/src/main.sq", "use util\n\nfn main() {\n    print(util.one())\n}\n");
    write("util/siq.toml", "[package]\nname = \"util\"\nversion = \"1.0.0\"\nedition = \"2027\"\n");
    write("util/src/lib.sq", "pub fn one() -> Int {\n    1\n}\n");
    let app = dir.join("app");
    for allow in ["", "\n[caps]\nallow = []\n", "\n[caps]\nallow = [\"fs\"]\n"] {
        write("app/siq.toml", &manifest(allow));
        let out = siq(&app, &["check"]);
        let err = text(&out.stderr);
        assert!(!out.status.success(), "{allow:?}: {err}");
        assert!(err.contains("`app` grants `util` the capability `env`, which `app` does not hold itself"), "{allow:?}: {err}");
        assert!(!app.join("siq.lock").exists(), "{allow:?}");
    }
    write("app/siq.toml", &manifest("\n[caps]\nallow = [\"env\"]\n"));
    let out = siq(&app, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq fix` counts the errors it leaves in a dependency, and says where they are.
#[test]
fn fix_counts_the_errors_of_a_dependency() {
    let dir = scratch("fix-dep");
    let write = |rel: &str, body: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    };
    write("app/siq.toml", "[package]\nname = \"app\"\nversion = \"1.0.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"env\"]\n\n[deps]\nutil = { path = \"../util\" }\n");
    write("app/src/main.sq", "use util\n\nfn main() !env {\n    print(util.home())\n}\n");
    write("util/siq.toml", "[package]\nname = \"util\"\nversion = \"1.0.0\"\nedition = \"2027\"\n");
    write("util/src/lib.sq", "use std.env\n\npub fn home() -> Str !env {\n    env.get(\"HOME\").unwrap_or(\"\")\n}\n");
    let app = dir.join("app");
    let out = siq(&app, &["fix"]);
    let all = format!("{}{}", text(&out.stdout), text(&out.stderr));
    assert_eq!(out.status.code(), Some(1), "{all}");
    assert!(all.contains("package: 0 fixes applied, ") && all.contains("left (in ") && all.contains("lib.sq, not rewritten by `siq fix`"), "{all}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A package cannot hand a program it was not granted to its own dependency (`proc` and `io` do not hold programs), and the
/// programs a middle package grants are part of what `siq lock` pins.
#[test]
fn a_package_grants_only_the_programs_it_holds() {
    let dir = scratch("proc-chain");
    let write = |rel: &str, body: &str| {
        let p = dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, body).unwrap();
    };
    let manifest = |name: &str, deps: &str| format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2027\"\n\n[deps]\n{deps}\n");
    write("app/siq.toml", &manifest("app", "mid = { path = \"../mid\", caps = [{ proc = [\"siqhelper\"] }] }\n[caps]\nallow = [\"proc\", \"io\"]"));
    write("app/src/main.sq", "use mid\n\nfn main() -> Int {\n    match mid.go() {\n        ok(n) => n\n        err(e) => {\n            print(e)\n            1\n        }\n    }\n}\n");
    write("mid/siq.toml", &manifest("mid", "leaf = { path = \"../leaf\", caps = [{ proc = [\"siqhelper\"] }] }"));
    write("mid/src/lib.sq", "use leaf\n\npub fn go() -> Res[Int, Str] !proc {\n    leaf.go()\n}\n");
    write("leaf/siq.toml", &manifest("leaf", ""));
    write("leaf/src/lib.sq", "use std.proc\n\npub fn go() -> Res[Int, Str] !proc {\n    proc.run(\"siqhelper\", [])\n}\n");
    let pkg = dir.join("app");
    let out = siq(&pkg, &["lock"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    // A middle package that grants one more program than it holds: refused.
    write("mid/siq.toml", &manifest("mid", "leaf = { path = \"../leaf\", caps = [{ proc = [\"siqhelper\", \"other\"] }] }"));
    let err = text(&siq(&pkg, &["check"]).stderr);
    assert!(err.contains("`mid` grants `leaf` the capability `proc:other`, which `mid` does not hold itself"), "{err}");
    // A middle package that holds `proc` and `io` but names no program grants none.
    write("app/siq.toml", &manifest("app", "mid = { path = \"../mid\", caps = [\"proc\", \"io\"] }\n[caps]\nallow = [\"proc\", \"io\"]"));
    write("mid/siq.toml", &manifest("mid", "leaf = { path = \"../leaf\", caps = [{ proc = [\"siqhelper\"] }] }"));
    let err = text(&siq(&pkg, &["check"]).stderr);
    assert!(err.contains("`mid` grants `leaf` the capability `proc:siqhelper`"), "{err}");
    // What the middle package grants is part of the lock, which follows a changed grant by itself.
    write("app/siq.toml", &manifest("app", "mid = { path = \"../mid\", caps = [{ proc = [\"siqhelper\"] }] }\n[caps]\nallow = [\"proc\", \"io\"]"));
    write("mid/siq.toml", &manifest("mid", "leaf = { path = \"../leaf\", caps = [{ proc = [\"siqhelper\"] }, \"proc\"] }"));
    let out = siq(&pkg, &["check"]);
    let err = text(&out.stderr);
    assert!(out.status.success() && !err.contains("siq.lock"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_root_package_starts_any_program_and_the_interpreter_says_it_cannot() {
    let helper = helper_dir("proc-root-helper");
    let dir = scratch("proc-root");
    assert!(siq(&dir, &["new", "app"]).status.success());
    let pkg = dir.join("app");
    let main = "use std.proc\n\nfn main() -> Int {\n    let name = \"siqhelper\"\n    match proc.run(name, [\"x\"]) {\n        ok(n) => {\n            print(\"status {n}\")\n            0\n        }\n        err(e) => {\n            print(\"failed: {e}\")\n            1\n        }\n    }\n}\n";
    std::fs::write(pkg.join("src/main.sq"), main).unwrap();
    // No grant is needed in the package that is built, and a computed name is fine there.
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    let out = run_with_path(&exe, &helper);
    assert_eq!(text(&out.stdout), "arg:x\nstatus 5\n", "{}", text(&out.stderr));
    // A program that is not there, and one that a shell would run, answer `err`.
    let out = Command::new(&exe).env("PATH", "").output().unwrap();
    assert!(text(&out.stdout).starts_with("failed: cannot start `siqhelper`"), "{}", text(&out.stdout));
    let batch = main.replace("let name = \"siqhelper\"", "let name = \"run.bat\"");
    std::fs::write(pkg.join("src/main.sq"), &batch).unwrap();
    assert!(siq(&pkg, &["build"]).status.success());
    let out = run_with_path(&exe, &helper);
    assert!(text(&out.stdout).starts_with("failed: `run.bat` is a batch or command file"), "{}", text(&out.stdout));
    // `siq run` builds a program that starts a process natively (9.541) and runs it: with the helper off the path it
    // answers `err` as the built program does, and with the helper on the path it starts it.
    std::fs::write(pkg.join("src/main.sq"), &main).unwrap();
    let out = siq(&pkg, &["run"]);
    assert!(text(&out.stdout).starts_with("failed: cannot start `siqhelper`"), "{}{}", text(&out.stdout), text(&out.stderr));
    // The interpreter itself still starts nothing, and says so.
    let out = Command::new(common::siq()).current_dir(&pkg).env("SIQ_RUN_INTERPRETER", "1").arg("run").output().unwrap();
    assert!(text(&out.stdout).starts_with("failed: starting a program needs a native build"), "{}{}", text(&out.stdout), text(&out.stderr));
    let _ = std::fs::remove_dir_all(&helper);
    let _ = std::fs::remove_dir_all(&dir);
}

/// 7.35g: a library whose root file is `src/lib.sq` is one module however it is imported (`use pkg.lib` and `use app.lib`, by
/// several modules): its tests run once and its types are the same type on both paths.
#[test]
fn the_root_library_file_is_one_module_however_it_is_imported() {
    let lib = "pub struct P {\n    pub x: Int\n}\n\npub fn mk(x: Int) -> P {\n    P { x: x }\n}\n\ntest \"lib once\" {\n    assert mk(1).x == 1\n}\n";
    let a = "use pkg.lib\n\npub fn twice(p: lib.P) -> lib.P {\n    lib.mk(p.x * 2)\n}\n\ntest \"a once\" {\n    assert twice(lib.mk(2)).x == 4\n}\n";
    // `a.twice` takes the type that `use pkg.lib` names: the same type as `l.P` of `use app.lib`.
    let b = "use app.lib as l\nuse pkg.a\n\npub fn thrice(p: l.P) -> l.P {\n    let q = a.twice(p)\n    l.mk(q.x + p.x)\n}\n\ntest \"b once\" {\n    assert thrice(l.mk(2)).x == 6\n}\n";
    let pkg = package("rootlib", &[("src/lib.sq", lib), ("src/a.sq", a), ("src/b.sq", b)]);
    std::fs::remove_file(pkg.join("src/main.sq")).unwrap();
    let out = siq(&pkg, &["test"]);
    let shown = text(&out.stdout);
    assert!(out.status.success(), "{shown}{}", text(&out.stderr));
    for name in ["lib once", "a once", "b once"] {
        assert_eq!(shown.matches(&format!("\"{name}\"")).count(), 1, "{shown}");
    }
    assert!(shown.contains("3 passed, 0 failed"), "{shown}");
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// 9.3: `use pkg.hashes` makes `hashes` the module; calling it is E0416 with the patch `hashes.hashes` (a guess), and a function of the file with
/// the module's name is one E0201 that says what to do.
#[test]
fn a_module_with_the_name_of_a_function_says_so() {
    let hashes = "pub fn hashes() -> List[Int] {\n    [1, 2]\n}\n";
    let app = "use pkg.hashes\n\nfn main() {\n    let v = hashes()\n    print(\"{v.len()}\")\n}\n";
    let pkg = package("modfn", &[("src/main.sq", app), ("src/hashes.sq", hashes)]);
    let out = siq(&pkg, &["check"]);
    let err = text(&out.stderr);
    assert!(!out.status.success());
    assert_eq!(err.matches("error[").count(), 1, "{err}");
    assert!(err.contains("error[E0416]: `hashes` is the module here, not a function") && err.contains("fix (guess): replace `hashes` at 4:13 with `hashes.hashes`"), "{err}");
    // A guess: only `--all` applies it, and then the program runs.
    siq(&pkg, &["fix"]);
    assert!(!std::fs::read_to_string(pkg.join("src/main.sq")).unwrap().contains("hashes.hashes"));
    siq(&pkg, &["fix", "--all"]);
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout), "2\n", "{}", text(&out.stderr));
    // The collision at the definition: one error, and the call of the function is not a second one.
    let app = "use pkg.hashes\n\nfn hashes() -> Int {\n    3\n}\n\nfn main() {\n    print(\"{hashes()}\")\n}\n";
    std::fs::write(pkg.join("src/main.sq"), app).unwrap();
    let out = siq(&pkg, &["check"]);
    let err = text(&out.stderr);
    assert_eq!(err.matches("error[").count(), 1, "{err}");
    assert!(err.contains("error[E0201]: `hashes` is already defined by an import") && err.contains("rename the function"), "{err}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// The law of `fix` (it never makes a program worse and converges) for the patches that only the whole package sees (9.3): `fix` and
/// `fix --all` in a package leave no more errors than there were, no new error code from the safe patches, and are a fixpoint after one run.
#[test]
fn fix_in_a_package_never_makes_it_worse_and_converges() {
    let hashes = "pub fn hashes() -> List[Int] {
    [1, 2]
}
";
    let nofn = "pub fn other() -> Int {
    1
}
";
    let cases = [
        ("a module called", "use pkg.hashes

fn main() {
    let v = hashes()
    print(\"{v.len()}\")
}
", hashes),
        ("a module without that function", "use pkg.hashes

fn main() {
    let v = hashes()
    print(\"{v}\")
}
", nofn),
        ("a function with the module's name", "use pkg.hashes

fn hashes() -> Int {
    3
}

fn main() {
    print(\"{hashes()}\")
}
", hashes),
    ];
    let codes = |pkg: &Path| -> Vec<String> {
        let err = text(&siq(pkg, &["check"]).stderr);
        err.lines().filter_map(|l| l.strip_prefix("error[").and_then(|r| r.split(']').next()).map(|c| c.to_string())).collect()
    };
    for (name, app, module) in cases {
        for all in [false, true] {
            let pkg = package("fixlaw", &[("src/main.sq", app), ("src/hashes.sq", module)]);
            let before = codes(&pkg);
            let args: Vec<&str> = if all { vec!["fix", "--all"] } else { vec!["fix"] };
            siq(&pkg, &args);
            let after = codes(&pkg);
            if !all {
                assert!(after.len() <= before.len(), "{name}: {before:?} became {after:?}");
                assert!(after.iter().all(|c| before.contains(c)), "{name}: new error in {after:?} (was {before:?})");
            }
            let once = std::fs::read_to_string(pkg.join("src/main.sq")).unwrap();
            siq(&pkg, &args);
            assert_eq!(once, std::fs::read_to_string(pkg.join("src/main.sq")).unwrap(), "{name}: fix is not a fixpoint after one run");
            let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
        }
    }
}

/// 9.6: `siq ctx std.MODULE [SYMBOL]` (also `std.MODULE.SYMBOL`) is the API of a library module or what one of its symbols needs.
#[test]
fn ctx_takes_a_library_module_and_a_symbol_of_it() {
    let dir = scratch("ctx_std");
    let whole = siq(&dir, &["ctx", "std.http"]);
    assert!(whole.status.success(), "{}", text(&whole.stderr));
    assert!(text(&whole.stdout).contains("pub struct Server"), "{}", text(&whole.stdout));
    for args in [["ctx", "std.http", "Server"], ["ctx", "std.http", "http.Server"], ["ctx", "std.http.Server", ""]] {
        let a: Vec<&str> = args.iter().copied().filter(|a| !a.is_empty()).collect();
        let out = siq(&dir, &a);
        let shown = text(&out.stdout);
        assert!(out.status.success(), "{a:?}: {}", text(&out.stderr));
        assert!(shown.contains("pub struct Server") && shown.contains("impl http.Server"), "{a:?}: {shown}");
        assert!(shown.len() < text(&whole.stdout).len(), "{a:?}: the type's context is smaller than the module's api");
    }
    let out = siq(&dir, &["ctx", "std.http", "listen"]);
    assert!(text(&out.stdout).contains("pub fn listen("), "{}", text(&out.stdout));
    let out = siq(&dir, &["ctx", "std.nothere", "X"]);
    assert!(!out.status.success() && text(&out.stderr).contains("no module `std.nothere`"), "{}", text(&out.stderr));
    let out = siq(&dir, &["ctx", "std.http", "Nothing"]);
    assert!(!out.status.success() && text(&out.stderr).contains("no item named `Nothing`"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

// `pub(pkg)` reaches the modules of its own package and no other package (9.608): every kind of item, a method, a trait and its
// implementations, an alias that re-exports, and a package that reaches another through a dependency of its own.
const PKG_LIB: &str = "use pkg.extra\n\npub struct S {\n    pub n: Int\n}\n\npub(pkg) struct PS {\n    pub n: Int\n}\n\npub(pkg) enum PE {\n    A\n    B\n}\n\npub(pkg) const K: Int = 5\n\npub(pkg) type PA = Int\n\npub(pkg) trait PT {\n    fn go(self) -> Int\n}\n\nimpl PT for S {\n    fn go(self) -> Int {\n        7\n    }\n}\n\npub(pkg) fn internal() -> Int {\n    10\n}\n\nimpl S {\n    pub fn new() -> S {\n        S { n: 1 }\n    }\n\n    pub(pkg) fn pk(self) -> Int {\n        2\n    }\n\n    pub(pkg) fn make() -> S {\n        S { n: 9 }\n    }\n\n    fn hid(self) -> Int {\n        3\n    }\n\n    pub fn open(self) -> Int {\n        self.n\n    }\n}\n\npub type Open = PS\n\npub fn mk() -> Open {\n    PS { n: 3 }\n}\n\npub fn total() -> Int {\n    let s = S.new()\n    let a: PA = K\n    let e = match PE.B {\n        A => 0\n        B => 1\n    }\n    s.pk() + s.go() + s.hid() + S.make().n - 9 + internal() + a + e + extra.helper() + extra.Pack { v: 1 }.get()\n}\n";
const PKG_EXTRA: &str = "pub(pkg) fn helper() -> Int {\n    4\n}\n\npub(pkg) struct Pack {\n    pub v: Int\n}\n\nimpl Pack {\n    pub(pkg) fn get(self) -> Int {\n        self.v\n    }\n}\n";

#[test]
fn pub_pkg_reaches_its_own_package_only() {
    let deps = "greet = { path = \"../libs/greet\", version = \"1.4\" }";
    // What a package may do with its own `pub(pkg)` items, and with the `pub` ones of another package that carry them (an alias, a function).
    let app = "use greet\nfn main() {\n    let s = greet.S.new()\n    let o: greet.Open = greet.mk()\n    print(\"{greet.total()} {s.open()} {o.n}\")\n}\n";
    let pkg = with_dep("pkgvis-ok", deps, app, PKG_LIB, PKG_EXTRA);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "33 1 3\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    // Each of these names a `pub(pkg)` item of the dependency: a function, a struct, an enum, a constant, an alias, a method, a method of
    // a trait that is `pub(pkg)`, and the items of its other module.
    let bad = [
        ("let _a = greet.internal()", "`internal`"),
        ("let _a = greet.PS { n: 1 }", "`PS`"),
        ("let _a = greet.PE.A", "`PE`"),
        ("let _a = greet.K", "`K`"),
        ("let _a: greet.PA = 1", "`PA`"),
        ("let _a = greet.S.new().pk()", "`pk`"),
        ("let _a = greet.S.make()", "`make`"),
        ("let _a = greet.S.new().hid()", "`hid`"),
        ("let _a = greet.S.new().go()", "`go`, a method of the trait"),
        ("let _a = e.helper()", "`helper`"),
        ("let _a = e.Pack { v: 1 }", "`Pack`"),
        ("let _a = e.Pack { v: 1 }.get()", "`get`"),
    ];
    for (line, what) in bad {
        let app = format!("use greet\nuse greet.extra as e\nfn main() {{\n    {line}\n}}\n");
        let pkg = with_dep("pkgvis-bad", deps, &app, PKG_LIB, PKG_EXTRA);
        for args in [&["check", "--brief"][..], &["run"][..]] {
            let cmd = args[0];
            let out = siq(&pkg, args);
            let err = text(&out.stderr);
            assert!(!out.status.success(), "{line}: {cmd} was accepted");
            assert!(err.contains("E0211") && err.contains(what) && (err.contains("pub(pkg)") || err.contains("private to its module")), "{line} ({cmd}): {err}");
        }
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
    // The stamp that names a package is not something a source file can write.
    let pkg = with_dep("pkgvis-forge", deps, "@pkg:greet\nfn forged() -> Int {\n    1\n}\nfn main() {\n}\n", PKG_LIB, PKG_EXTRA);
    let out = siq(&pkg, &["check", "--brief"]);
    assert!(!out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    // A package that is itself a dependency holds the same line: `mid` may not use the `pub(pkg)` items of `leaf`, and the app, which
    // reaches `leaf` through `mid` only, uses what `mid` makes `pub`.
    let dir = scratch("pkgvis-chain");
    assert!(siq(&dir, &["new", "app"]).status.success());
    let write = |rel: &str, body: &str| {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    let manifest = |name: &str, deps: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[deps]\n{deps}\n");
    write("leaf/siq.toml", &manifest("leaf", ""));
    write("leaf/src/lib.sq", "pub(pkg) fn secret() -> Int {\n    5\n}\n\npub fn open() -> Int {\n    secret()\n}\n");
    write("mid/siq.toml", &manifest("mid", "leaf = { path = \"../leaf\" }"));
    write("mid/src/lib.sq", "use leaf\n\npub fn via() -> Int {\n    leaf.open() + 1\n}\n");
    write("app/siq.toml", &manifest("app", "mid = { path = \"../mid\" }"));
    write("app/src/main.sq", "use mid\nfn main() {\n    print(mid.via())\n}\n");
    let app = dir.join("app");
    let out = siq(&app, &["run"]);
    assert_eq!(text(&out.stdout), "6\n", "{}", text(&out.stderr));
    write("mid/src/lib.sq", "use leaf\n\npub fn via() -> Int {\n    leaf.secret()\n}\n");
    let out = siq(&app, &["check", "--brief"]);
    assert!(!out.status.success() && text(&out.stderr).contains("E0211"), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("`secret` is `pub(pkg)`"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

// 9.634 (F-004 of round 2 of an independent review): a method written `pub(pkg)` in a `pub` trait is private to its package, whatever
// the way it is called: on a value, a default method, through a generic bound, through a `dyn`, or as `greet.Open.go(x)`.
const PKG_TRAIT_LIB: &str = "pub trait Open {\n    pub(pkg) fn go(self) -> Int\n\n    pub(pkg) fn dflt(self) -> Int {\n        1\n    }\n\n    fn plain(self) -> Int\n}\n\npub struct S {\n    pub n: Int\n}\n\nimpl Open for S {\n    fn go(self) -> Int {\n        7\n    }\n\n    fn plain(self) -> Int {\n        2\n    }\n}\n\npub fn mk() -> S {\n    S { n: 1 }\n}\n\npub fn total() -> Int {\n    let s = mk()\n    s.go() + s.dflt() + s.plain()\n}\n";

#[test]
fn a_pub_pkg_method_of_a_pub_trait_is_private_to_its_package() {
    let deps = "greet = { path = \"../libs/greet\", version = \"1.4\" }";
    let ok = "use greet\nfn main() {\n    print(\"{greet.total()} {greet.mk().plain()}\")\n}\n";
    let pkg = with_dep("pkgtrait-ok", deps, ok, PKG_TRAIT_LIB, "");
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "10 2\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    let bad = [
        ("fn main() {\n    print(greet.mk().go())\n}\n", "E0211"),
        ("fn main() {\n    print(greet.mk().dflt())\n}\n", "E0211"),
        ("fn g[T: greet.Open](x: T) -> Int {\n    x.go()\n}\nfn main() {\n    print(g(greet.mk()))\n}\n", "E0211"),
        ("fn main() {\n    let d: dyn greet.Open = greet.mk().to[dyn greet.Open]()\n    print(d.go())\n}\n", "E0211"),
        ("fn main() {\n    print(greet.Open.go(greet.mk()))\n}\n", "E0211"),
    ];
    for (body, code) in bad {
        let app = format!("use greet\n{body}");
        let pkg = with_dep("pkgtrait-bad", deps, &app, PKG_TRAIT_LIB, "");
        for args in [&["check", "--brief"][..], &["run"][..]] {
            let out = siq(&pkg, args);
            let err = text(&out.stderr);
            assert!(!out.status.success() && err.contains(code), "{body} ({}): {err}", args[0]);
            assert!(text(&out.stdout).is_empty(), "{body} ran: {}", text(&out.stdout));
        }
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
}

/// 9.725 (F-007 of an outside fuzz campaign): a `pub` function (or a public field, a variant, a trait method, a method of a `pub` type) whose
/// signature names a type the other packages cannot name (`pub(pkg)`; private to its module in a dependency) is E0537 at the definition.
#[test]
fn a_public_signature_may_not_name_a_type_that_stays_in_its_package() {
    let deps = "greet = { path = \"../libs/greet\", version = \"1.4\" }";
    let app = "use greet\nfn main() {\n}\n";
    let hidden = "pub(pkg) struct P {\n    pub n: Int\n}\n\npub struct S {\n    pub k: Int\n}\n";
    // (the rest of the library, what it must say)
    let bad = [
        "pub fn mk() -> P {\n    P { n: 1 }\n}\n",
        "pub fn take(p: P) -> Int {\n    p.n\n}\n",
        "pub fn opt() -> Opt[P] {\n    none\n}\n",
        "pub fn all() -> List[P] {\n    []\n}\n",
        "pub fn pair() -> (Int, P) {\n    (1, P { n: 1 })\n}\n",
        "pub fn res() -> Res[Int, P] {\n    ok(1)\n}\n",
        "pub fn fnv() -> |Int| -> P {\n    |x| P { n: x }\n}\n",
        "pub fn arg(f: |P| -> Int) -> Int {\n    f(P { n: 1 })\n}\n",
        "pub struct H {\n    pub p: P\n}\n",
        "pub enum E {\n    A(P)\n    B(Int)\n}\n",
        "pub enum E2 {\n    A { p: P }\n}\n",
        "pub trait T {\n    fn m(self) -> P\n}\n",
        "impl S {\n    pub fn m(self) -> P {\n        P { n: self.k }\n    }\n}\n",
        "type A = P\n\npub fn viaalias() -> A {\n    P { n: 1 }\n}\n",
        "type B = Opt[P]\n\npub fn viaalias2() -> B {\n    none\n}\n",
    ];
    for lib in bad {
        let lib_text = format!("{hidden}\n{lib}");
        let pkg = with_dep("pubpkg-leak", deps, app, &lib_text, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains("E0537") && err.contains("`pub(pkg)`"), "{lib}: {err}");
        assert!(err.contains("greet/src/lib.sq:"), "{lib}: {err}");
        // The package itself says so, before anyone depends on it.
        let own = siq(&pkg.parent().unwrap().join("libs/greet"), &["check"]);
        assert!(!own.status.success() && text(&own.stderr).contains("E0537"), "{lib}: {}", text(&own.stderr));
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
    // What a package may do: show the type on purpose under a name, keep it behind `pub(pkg)`, or keep the field private.
    let good = [
        "pub type Shown = P\n\npub fn mk() -> Shown {\n    P { n: 1 }\n}\n",
        "pub type ShownList = List[P]\n\npub fn all() -> ShownList {\n    []\n}\n",
        "pub(pkg) fn mk() -> P {\n    P { n: 1 }\n}\n",
        "fn mk() -> P {\n    P { n: 1 }\n}\n",
        "pub struct H {\n    priv p: P\n}\n\npub fn h() -> Int {\n    let x = H { p: P { n: 1 } }\n    x.p.n\n}\n",
        "impl P {\n    pub fn again(self) -> P {\n        self\n    }\n}\n",
        "pub trait T {\n    pub(pkg) fn m(self) -> P\n}\n",
        "pub fn size(p: Int) -> Int {\n    let q = P { n: p }\n    q.n\n}\n",
    ];
    for lib in good {
        let lib_text = format!("{hidden}\n{lib}");
        let pkg = with_dep("pubpkg-ok", deps, app, &lib_text, "");
        let out = siq(&pkg, &["check"]);
        assert!(out.status.success(), "{lib}: {}", text(&out.stderr));
        let own = siq(&pkg.parent().unwrap().join("libs/greet"), &["check"]);
        assert!(own.status.success(), "{lib}: {}", text(&own.stderr));
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
    // A type private to its module is the same hole across packages: refused when the package is a dependency (nothing depends on a root
    // program, whose `pub` functions and private types are its own business).
    let private = "struct P {\n    pub n: Int\n}\n\npub fn mk() -> P {\n    P { n: 1 }\n}\n";
    let pkg = with_dep("private-leak", deps, app, private, "");
    let out = siq(&pkg, &["check"]);
    assert!(!out.status.success() && text(&out.stderr).contains("E0537") && text(&out.stderr).contains("private to its module"), "{}", text(&out.stderr));
    let own = siq(&pkg.parent().unwrap().join("libs/greet"), &["check"]);
    assert!(own.status.success(), "{}", text(&own.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    // The fuzz fixture: the application reads a field of a value whose type it cannot name.
    let leak = "use greet\nfn main() {\n    let s = greet.make()\n    print(\"{s.x}\")\n}\n";
    let lib = "pub(pkg) struct S {\n    pub x: Int\n}\n\npub fn make() -> S {\n    S { x: 7 }\n}\n";
    let pkg = with_dep("pubpkg-fixture", deps, leak, lib, "");
    for args in [&["check"][..], &["run"][..]] {
        let out = siq(&pkg, args);
        assert!(!out.status.success() && text(&out.stderr).contains("E0537") && text(&out.stdout).is_empty(), "{}", text(&out.stderr));
    }
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

// 9.619: a method of an `impl` that is not `pub` belongs to its module, like a function: another module of the same package gets E0211 too (it was callable).
#[test]
fn a_method_without_pub_is_private_to_its_module() {
    let shape = "pub struct P {\n    pub x: Int\n}\n\nimpl P {\n    pub fn new() -> P {\n        P { x: 1 }\n    }\n\n    fn secret(self) -> Int {\n        self.x + 41\n    }\n\n    fn make() -> P {\n        P { x: 5 }\n    }\n\n    pub(pkg) fn shared(self) -> Int {\n        self.x + 100\n    }\n\n    pub fn shown(self) -> Int {\n        self.secret() + P.make().x\n    }\n}\n\npub trait Name {\n    fn name(self) -> Str\n}\n\nimpl Name for P {\n    fn name(self) -> Str {\n        \"p\"\n    }\n}\n";
    // What stays allowed: the module's own use, `pub`, `pub(pkg)` inside the package, and the methods of a trait impl (the trait's).
    let ok = "use pkg.shape\nuse pkg.shape as s\n\nfn main() {\n    let p = shape.P.new()\n    print(\"{p.shown()} {p.shared()} {p.name()}\")\n}\n";
    let pkg = package("methodpriv-ok", &[("src/main.sq", ok), ("src/shape.sq", shape)]);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    assert_eq!(text(&out.stdout), "47 101 p\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    for (line, what) in [("print(\"{p.secret()}\")", "`secret`"), ("print(\"{shape.P.make().x}\")", "`make`")] {
        let app = format!("use pkg.shape\n\nfn main() {{\n    let p = shape.P.new()\n    {line}\n}}\n");
        let pkg = package("methodpriv-bad", &[("src/main.sq", &app), ("src/shape.sq", shape)]);
        for args in [&["check", "--brief"][..], &["run"][..]] {
            let out = siq(&pkg, args);
            let err = text(&out.stderr);
            assert!(!out.status.success() && err.contains("E0211") && err.contains(what) && err.contains("private to its module"), "{line} ({}): {err}", args[0]);
            assert!(text(&out.stdout).is_empty(), "{line} ran: {}", text(&out.stdout));
        }
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
}

// 9.620: `siq build` does not lower the `test` blocks: a test that uses `task.supervise` no longer makes it ask for `--contain-traps` (E0526), and the program still runs; `siq test` runs the test.
#[test]
fn a_build_leaves_the_test_blocks_out() {
    let main = "use std.task\n\nfn main() !async {\n    print(\"built\")\n}\n\ntest \"supervised\" {\n    let n = task.supervise(|s| {\n        let h = s.spawn(|| 3)\n        h.join()\n    })\n    assert n == 3\n}\n";
    let pkg = package("buildtests", &[("src/main.sq", main)]);
    let out = siq(&pkg, &["build"]);
    assert!(out.status.success() && !text(&out.stderr).contains("E0526"), "{}", text(&out.stderr));
    let exe = pkg.join("target").join(if cfg!(windows) { "app.exe" } else { "app" });
    let out = Command::new(&exe).output().unwrap();
    assert_eq!(text(&out.stdout), "built\n");
    let out = siq(&pkg, &["test"]);
    assert!(text(&out.stdout).contains("1 passed, 0 failed"), "{}{}", text(&out.stdout), text(&out.stderr));
    // The program itself that supervises is still refused.
    let main = "use std.task\n\nfn main() !async {\n    let n = task.supervise(|s| {\n        let h = s.spawn(|| 3)\n        h.join()\n    })\n    print(\"{n}\")\n}\n";
    std::fs::write(pkg.join("src/main.sq"), main).unwrap();
    let out = siq(&pkg, &["build"]);
    assert!(!out.status.success() && text(&out.stderr).contains("E0526"), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

// 9.621: a `use` belongs to its file: `pub use dep` and `mid.dep.f()` are E0223 in `siq check`, and `siq run` stops at the same place (it said `value:mid.dep is not available yet`).
#[test]
fn a_use_is_not_a_re_export() {
    let dir = scratch("pubuse");
    assert!(siq(&dir, &["new", "app"]).status.success());
    let write = |rel: &str, body: &str| {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, body).unwrap();
    };
    let manifest = |name: &str, deps: &str| format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n[deps]\n{deps}\n");
    write("dep/siq.toml", &manifest("dep", ""));
    write("dep/src/lib.sq", "pub fn f() -> Int {\n    7\n}\n");
    write("mid/siq.toml", &manifest("mid", "dep = { path = \"../dep\" }"));
    write("app/siq.toml", &manifest("app", "mid = { path = \"../mid\" }"));
    write("app/src/main.sq", "use mid\n\nfn main() {\n    print(\"{mid.dep.f()}\")\n}\n");
    let app = dir.join("app");
    // `use dep` private to its file, and `mid.dep` named by the user: E0223 where it is written.
    write("mid/src/lib.sq", "use dep\n\npub fn mine() -> Int {\n    dep.f()\n}\n");
    for args in [&["check", "--brief"][..], &["run"][..]] {
        let out = siq(&app, args);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains("E0223") && err.contains("main.sq:4"), "{} private use: {err}", args[0]);
        assert!(text(&out.stdout).is_empty(), "ran: {}", text(&out.stdout));
    }
    // `pub use dep`: refused where it is written, with the patch that removes `pub`.
    write("mid/src/lib.sq", "pub use dep\n\npub fn mine() -> Int {\n    dep.f()\n}\n");
    for args in [&["check", "--brief"][..], &["run"][..]] {
        let out = siq(&app, args);
        let err = text(&out.stderr);
        assert!(!out.status.success() && err.contains("E0223") && err.contains("lib.sq:1"), "{} pub use: {err}", args[0]);
    }
    write("app/src/main.sq", "use mid\n\nfn main() {\n    print(\"{mid.mine()}\")\n}\n");
    let out = siq(&dir.join("mid"), &["fix"]);
    assert!(out.status.success() || !text(&out.stderr).contains("panic"), "{}", text(&out.stderr));
    let fixed = std::fs::read_to_string(dir.join("mid/src/lib.sq")).unwrap();
    assert!(fixed.starts_with("use dep") && !fixed.contains("pub use"), "{fixed}");
    let out = siq(&app, &["run"]);
    assert_eq!(text(&out.stdout), "7\n", "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}

// 9.628: a module of the package called like a library module does not take its place in the library: `use app.fs` next to `use std.fs as real` made `env.sq` of the library not compile (E0217).
#[test]
fn a_module_called_like_a_library_module_is_the_programs_own() {
    // The library modules a program names without a `use` are the ones that matter most; the names of a sample that the library itself imports.
    let names = ["fs", "env", "io", "net", "task", "time", "rand", "json", "http", "proc"];
    let mut files: Vec<(String, String)> = vec![];
    let mut uses = String::new();
    let mut calls = String::new();
    for (i, n) in names.iter().enumerate() {
        files.push((format!("src/{n}.sq"), format!("pub fn mine() -> Int {{\n    {i}\n}}\n")));
        uses.push_str(&format!("use pkg.{n}\nuse std.{n} as real_{n}\n"));
        calls.push_str(&format!("    total += {n}.mine()\n"));
    }
    let main = format!("{uses}\nfn main() {{\n    var total = 0\n{calls}    print(\"{{total}}\")\n}}\n");
    let mut all: Vec<(&str, &str)> = vec![("src/main.sq", main.as_str())];
    for (p, b) in &files {
        all.push((p.as_str(), b.as_str()));
    }
    let pkg = package("libnames", &all);
    for args in [&["check", "--brief"][..], &["run"][..]] {
        let out = siq(&pkg, args);
        assert!(out.status.success(), "{}: {}", args[0], text(&out.stderr));
    }
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout), "45\n");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// What a dependency starts is a command it made itself: one that reaches it as a value names a program its grant was not read for (E0220), whatever way it comes.
#[test]
fn a_dependency_starts_only_commands_it_made() {
    let head = "use std.proc\n\npub struct Job {\n    pub what: proc.Command\n}\n\npub enum Step {\n    Run(proc.Command)\n    Stop\n}\n\nfn same(c: proc.Command) -> proc.Command {\n    c\n}\n\nfn made() -> proc.Command {\n    proc.command(\"siqhelper\").arg(\"x\")\n}\n\nfn picked(n: Int) -> proc.Command {\n    if n > 0 {\n        return made()\n    }\n    proc.command(\"siqhelper\")\n}\n\nfn either(n: Int, c: proc.Command) -> proc.Command {\n    if n > 0 {\n        return c\n    }\n    made()\n}\n\nfn swap(mut c: proc.Command, d: proc.Command) {\n    c = d\n}\n\ntrait Put {\n    fn put(mut self, d: proc.Command)\n}\n\nimpl Put for proc.Command {\n    fn put(mut self, d: proc.Command) {\n        self = d\n    }\n}\n\n";
    let app = "use greet\nuse std.proc\n\nfn main() {\n    let c = proc.command(\"other\")\n    print(greet.go(c, greet.Job { what: c }, greet.Step.Run(c), || c, 1))\n}\n";
    let head = &format!("{head}fn maybe(n: Int) -> Opt[proc.Command] {{\n    if n > 0 {{ some(made()) }} else {{ none }}\n}}\n\nfn tried(n: Int) -> Res[proc.Command, Str] {{\n    if n > 0 {{\n        return ok(made())\n    }}\n    err(\"no\")\n}}\n\nfn list() -> List[proc.Command] {{\n    [made(), made()]\n}}\n\nfn pair(c: proc.Command) -> (proc.Command, Int) {{\n    (c, 0)\n}}\n\nfn fill(mut xs: List[proc.Command], c: proc.Command) {{\n    xs[0] = c\n}}\n\n");
    let sig = "pub fn go(c: proc.Command, j: Job, s: Step, f: || -> proc.Command, n: Int) -> Bool !proc {\n    ";
    let refused = [
        "c.output().is_ok()",
        "c.status().is_ok()",
        "c.spawn().is_ok()",
        "c.arg(\"x\").timeout(5).output().is_ok()",
        "let d = c\n    d.output().is_ok()",
        "var d = made()\n    d = c\n    d.output().is_ok()",
        "var d = made()\n    swap(mut d, c)\n    d.output().is_ok()",
        "j.what.output().is_ok()",
        "var d = c\n    late(mut d, n)\n}\n\nfn late(mut c: proc.Command, n: Int) -> Bool !proc {\n    if n > 9 {\n        c = made()\n    }\n    c.output().is_ok()",
        "var d = made()\n    d.put(c)\n    d.output().is_ok()",
        "match s {\n        Run(d) => d.output().is_ok()\n        Stop => false\n    }",
        "f().output().is_ok()",
        "same(c).output().is_ok()",
        "either(n, c).output().is_ok()",
        "(if n > 0 { c } else { made() }).output().is_ok()",
        "let all = [made(), c]\n    all[1].output().is_ok()",
        "let run = c.output\n    run().is_ok()",
        "let go = |d: proc.Command| d.output().is_ok()\n    go(c)",
        "for d in [c] {\n        let _o = d.output()\n    }\n    true",
        // One in a container holds the rest too: what it is given anywhere is what may come out of it.
        "match some(c) {\n        some(d) => d.output().is_ok()\n        none => false\n    }",
        "maybe(n).unwrap_or(c).output().is_ok()",
        "var all = [made()]\n    all.push(c)\n    all[0].output().is_ok()",
        "var all = [made()]\n    all[0] = c\n    all[0].output().is_ok()",
        "var all = [made()]\n    fill(mut all, c)\n    all[0].output().is_ok()",
        "let (d, _) = (c, 1)\n    d.output().is_ok()",
        "var all = [made()]\n    var k = 0\n    (all[0], k) = (c, 1)\n    all[k].output().is_ok()",
        "var all = [made()]\n    var k = 0\n    (all[0], k) = pair(c)\n    all[k].output().is_ok()",
        "var all = [made()]\n    let add = |mut l: List[proc.Command]| l.push(c)\n    add(mut all)\n    all[0].output().is_ok()",
        "let all = [made()].map(|_d| c)\n    all[0].output().is_ok()",
        "let all = Shared.new([made()])\n    all.set([c])\n    all.get()[0].output().is_ok()",
        "[j].map(|x| x.what)[0].output().is_ok()",
        "([made()] + [c])[1].output().is_ok()",
        "let more = [[made()], [c]]\n    for l in more {\n        for d in l {\n            let _o = d.output()\n        }\n    }\n    true",
    ];
    let accepted = [
        "proc.command(\"siqhelper\").arg(\"x\").timeout(5).output().is_ok()",
        "let d = proc.command(\"siqhelper\")\n    d.arg(\"x\").output().is_ok()",
        "var d = made()\n    d = d.arg(\"y\")\n    d.output().is_ok()",
        "picked(n).status().is_ok()",
        "(if n > 0 { made() } else { picked(n) }).output().is_ok()",
        "let run = || made().output().is_ok()\n    run()",
        "match maybe(n) {\n        some(d) => d.output().is_ok()\n        none => false\n    }",
        "match tried(n) {\n        ok(d) => d.output().is_ok()\n        err(_) => false\n    }",
        "maybe(n).unwrap().output().is_ok()",
        "maybe(n).unwrap_or(made()).output().is_ok()",
        "for d in list() {\n        let _o = d.output()\n    }\n    true",
        "let all = list()\n    all[0].output().is_ok()",
        "var all = [made()]\n    all.push(made())\n    all[0] = made()\n    all[1].output().is_ok()",
        "let (d, _) = (made(), 1)\n    d.output().is_ok()",
    ];
    let grants = ["[{ proc = [\"siqhelper\"] }]", "[\"proc\"]"];
    for (k, body) in refused.iter().chain(&accepted).enumerate() {
        let good = k >= refused.len();
        for (g, grant) in grants.iter().enumerate() {
            // (a plain grant of `proc` starts nothing: the literal of the helpers is refused with it)
            if good && g == 1 {
                continue;
            }
            let lib = format!("{head}{sig}{body}\n}}\n");
            let pkg = with_dep(&format!("proc-made-{k}-{g}"), &format!("greet = {{ path = \"../libs/greet\", caps = {grant} }}"), app, &lib, "");
            let out = siq(&pkg, &["check"]);
            let err = text(&out.stderr);
            assert_eq!(out.status.success(), good, "{body} granted {grant}: {err}");
            assert!(good || (err.contains("E0220") || g == 1) && err.contains("greet/src/lib.sq:"), "{body} granted {grant}: {err}");
            let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
        }
    }
    // A test of the dependency is held too, and a grant of `proc` alone starts nothing that is handed over.
    let lib = "use std.proc\n\npub fn go(c: proc.Command) -> Bool !proc {\n    c.output().is_ok()\n}\n";
    let root = "use greet\nuse std.proc\n\nfn main() {\n    print(greet.go(proc.command(\"other\")))\n}\n";
    let pkg = with_dep("proc-made-plain", "greet = { path = \"../libs/greet\", caps = [\"proc\"] }", root, lib, "");
    let err = text(&siq(&pkg, &["check"]).stderr);
    assert!(err.contains("E0220"), "{err}");
    // The root starts what it is handed, and what a closure of the root does in a dependency is the root's.
    let lib = "use std.proc\n\npub fn ready() -> proc.Command {\n    proc.command(\"siqhelper\")\n}\n\npub fn twice(run: || -> Bool !proc) -> Bool !proc {\n    run() and run()\n}\n";
    let root = "use greet\nuse std.proc\n\nfn start(c: proc.Command) -> Bool {\n    c.output().is_ok()\n}\n\nfn main() {\n    print(start(greet.ready()))\n    print(greet.twice(|| proc.command(\"other\").output().is_ok()))\n}\n";
    std::fs::write(pkg.join("../libs/greet/src/lib.sq"), lib).unwrap();
    std::fs::write(pkg.join("src/main.sq"), root).unwrap();
    std::fs::write(pkg.join("siq.toml"), std::fs::read_to_string(pkg.join("siq.toml")).unwrap().replace("caps = [\"proc\"]", "caps = [{ proc = [\"siqhelper\"] }]")).unwrap();
    let _ = std::fs::remove_file(pkg.join("siq.lock"));
    let out = siq(&pkg, &["check"]);
    assert!(out.status.success(), "{}", text(&out.stderr));
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// The ceiling of `siq test --deps` holds the blocks of a dependency that the command runs: its tests, and not its benches, which `check --effects` lists as what they are. A
/// `with fs = fs.memory()` in one asks for no half of `fs`, and both kinds stay inside the grant.
#[test]
fn a_ceiling_holds_the_blocks_of_a_dependency_that_run() {
    let app = "use greet\n\nfn main() {\n    print(greet.n())\n}\n";
    for kind in ["test", "bench"] {
        let lib = format!("use std.fs\n\npub fn n() -> Int {{\n    1\n}}\n\n{kind} \"t\" {{\n    let _w = fs.exists(\"x\")\n}}\n");
        let pkg = with_dep(&format!("dep-{kind}-ceiling"), "greet = { path = \"../libs/greet\", caps = [\"fs\"] }", app, &lib, "");
        let out = siq(&pkg, &["test", "--deps", "--ceiling", "none"]);
        assert_eq!(out.status.code(), Some(if kind == "test" { 2 } else { 0 }), "{kind}: {}{}", text(&out.stdout), text(&out.stderr));
        assert_eq!(text(&out.stderr).starts_with("refused (effects)"), kind == "test", "{kind}: {}", text(&out.stderr));
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
        // The half is asked only by what reaches the system.
        for (body, good) in [("with fs = fs.memory() {\n        let _w = fs.write_text(\"a\", \"b\")\n    }", true), ("let _w = fs.write_text(\"a\", \"b\")", false), ("with time = time.fixed(1) {\n        let _w = fs.write_text(\"a\", \"b\")\n    }", false)] {
            let lib = format!("use std.fs\nuse std.time\n\npub fn n() -> Int {{\n    1\n}}\n\n{kind} \"t\" {{\n    {body}\n}}\n");
            let pkg = with_dep(&format!("dep-{kind}-half"), "greet = { path = \"../libs/greet\", caps = [\"fs:read\"] }", app, &lib, "");
            let out = siq(&pkg, &["check"]);
            assert_eq!(out.status.success(), good, "{kind} {body}: {}", text(&out.stderr));
            assert!(good || text(&out.stderr).contains("E0214"), "{}", text(&out.stderr));
            let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
        }
    }
}

/// A private function that runs only while a file system in memory is in place asks for no half of `fs`; one that a call reaches without it does.
#[test]
fn a_helper_of_a_replacement_asks_for_no_half() {
    let app = "use greet\n\nfn main() {\n    print(greet.n())\n}\n";
    let help = "fn h() {\n    let _w = fs.write_text(\"a\", \"b\")\n}\n";
    let deep = "fn g() {\n    h()\n}\n";
    let under = |b: &str| format!("with fs = fs.memory() {{\n        {b}\n    }}");
    for (k, (more, body, good)) in [
        ("", under("h()"), true),
        (deep, under("g()"), true),
        // (what nothing calls is asked as it is written)
        (deep, under("h()"), false),
        ("", format!("{}\n    h()", under("h()")), false),
        (deep, format!("{}\n    g()", under("h()")), false),
        ("", format!("{}\n    let f = h\n    f()", under("h()")), false),
        ("", "let _x = 1".to_string(), false),
        ("", "var f: || -> () = || {}\n    with fs = fs.memory() {\n        f = h\n    }\n    f()".to_string(), false),
        ("", under("[1].for_each(|_x| h())"), true),
        ("pub fn mk() -> || -> () !fs {\n    || h()\n}\n", under("h()"), false),
        ("pub fn open() !fs {\n    h()\n}\n", under("h()"), false),
        ("struct S {\n    n: Int\n}\n\nimpl S {\n    pub fn go(self) !fs {\n        h()\n    }\n}\n", under("h()"), false),
        // What a helper gives back or keeps runs when the replacement is gone.
        ("fn late() -> || -> () {\n    || {\n        let _w = fs.write_text(\"a\", \"b\")\n    }\n}\n", format!("let f = {}\n    f()", under("late()")), false),
        ("fn late() -> || -> () {\n    h\n}\n", format!("let f = {}\n    f()", under("late()")), false),
        ("fn late(s: Shared[|| -> ()]) {\n    s.set(|| {\n        let _w = fs.write_text(\"a\", \"b\")\n    })\n}\n", format!("let s: Shared[|| -> ()] = Shared.new(|| {{}})\n    {}\n    s.get()()", under("late(s)")), false),
    ]
    .iter()
    .enumerate()
    {
        let lib = format!("use std.fs\n\npub fn n() -> Int {{\n    1\n}}\n\n{help}\n{more}\ntest \"t\" {{\n    {body}\n}}\n");
        let pkg = with_dep(&format!("dep-helper-half-{k}"), "greet = { path = \"../libs/greet\", caps = [\"fs:read\"] }", app, &lib, "");
        let out = siq(&pkg, &["check"]);
        let err = text(&out.stderr);
        assert_eq!(out.status.success(), *good, "{more}{body}: {err}");
        assert!(*good || err.contains("E0214") && err.contains("fs:write"), "{more}{body}: {err}");
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
}

/// A dependency with no grant may use a replacement in its tests, and is asked for the effect of what a call in the block leaves to run after it.
#[test]
fn what_a_replacement_does_not_answer_needs_the_grant_in_a_dependency() {
    let app = "use greet\n\nfn main() {\n    print(greet.n())\n}\n";
    let help = "fn h() {\n    let _w = fs.write_text(\"a\", \"b\")\n}\nfn mk() -> || -> () {\n    || h()\n}\nfn put(mut f: || -> ()) {\n    f = || h()\n}\n";
    let under = |b: &str| format!("with fs = fs.memory() {{\n        {b}\n    }}");
    for (k, (body, good)) in [
        (under("h()"), true),
        (format!("let f = {}\n    f()", under("mk()")), false),
        (format!("var f: || -> () = || {{}}\n    {}\n    f()", under("put(mut f)")), false),
    ]
    .iter()
    .enumerate()
    {
        let lib = format!("use std.fs\n\npub fn n() -> Int {{\n    1\n}}\n\n{help}\ntest \"t\" {{\n    {body}\n}}\n");
        let pkg = with_dep(&format!("dep-left-{k}"), "greet = { path = \"../libs/greet\" }", app, &lib, "");
        let out = siq(&pkg, &["test", "--deps"]);
        let err = text(&out.stdout) + &text(&out.stderr);
        assert_eq!(out.status.success(), *good, "{body}: {err}");
        assert!(*good || err.contains("E0214"), "{body}: {err}");
        let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
    }
}

/// The methods of a trait that is not `pub` belong to its module (E0211), whatever type has them; its own module calls them, and a function that is `pub` hands them on.
#[test]
fn the_methods_of_a_private_trait_are_private_to_its_module() {
    let lib = |vis: &str| {
        format!("pub struct P {{\n    pub n: Int\n}}\n\n{vis}trait Poke {{\n    fn poke(self) -> Int\n\n    fn dflt(self) -> Int {{\n        7\n    }}\n\n    fn make() -> Int\n}}\n\nimpl Poke for P {{\n    fn poke(self) -> Int {{\n        self.n\n    }}\n\n    fn make() -> Int {{\n        3\n    }}\n}}\n\nimpl Poke for Int {{\n    fn poke(self) -> Int {{\n        self\n    }}\n\n    fn make() -> Int {{\n        4\n    }}\n}}\n\nfn twice[T: Poke](x: T) -> Int {{\n    x.poke() + x.dflt()\n}}\n\npub fn mk() -> P {{\n    P {{ n: 1 }}\n}}\n\npub fn total() -> Int {{\n    twice(mk()) + 5.poke() + P.make()\n}}\n")
    };
    let deps = "greet = { path = \"../libs/greet\", version = \"1.4\" }";
    for call in ["greet.mk().poke()", "5.poke()", "greet.mk().dflt()", "greet.P.make()", "greet.mk().poke"] {
        for vis in ["", "pub "] {
            let app = format!("use greet\nfn main() {{\n    print({call})\n}}\n");
            let pkg = with_dep("private-trait", deps, &app, &lib(vis), "");
            let out = siq(&pkg, &["check"]);
            let err = text(&out.stderr);
            assert_eq!(out.status.success(), vis == "pub ", "{vis}{call}: {err}");
            assert!(vis == "pub " || err.contains("E0211") && err.contains("a method of the trait"), "{call}: {err}");
            let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
        }
    }
    let app = "use greet\nfn main() {\n    print(greet.total())\n}\n";
    let pkg = with_dep("private-trait-own", deps, app, &lib(""), "");
    let out = siq(&pkg, &["run"]);
    assert_eq!(text(&out.stdout), "16\n", "{}", text(&out.stderr));
    // Another module of the same package is another module too, as it is for a method of an `impl` without a trait.
    std::fs::write(pkg.join("src/m.sq"), lib("")).unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.m\nfn main() {\n    print(m.mk().poke())\n}\n").unwrap();
    let err = text(&siq(&pkg, &["check"]).stderr);
    assert!(err.contains("E0211"), "{err}");
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// A source that is embedded too (`comptime embed("lib.sq")`) is one file of the archive. One file under two spellings stays refused: on a system that tells them apart the
/// unpacked package would miss one of them.
#[test]
fn a_source_that_is_embedded_too_is_packed_once() {
    let dir = scratch("embed-source");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"embed_source\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(dir.join("src/data.bin"), b"hello").unwrap();
    std::fs::write(dir.join("src/lib.sq"), "pub const A: Bytes = comptime embed(\"data.bin\")\npub const C: Bytes = comptime embed(\"lib.sq\")\n").unwrap();
    let chk = siq(&dir, &["check"]);
    assert!(chk.status.success(), "check: {}{}", text(&chk.stdout), text(&chk.stderr));
    let pack = siq(&dir, &["pkg", "pack", ".", "-o", "out.siqpkg"]);
    assert!(pack.status.success(), "pack: {}{}", text(&pack.stdout), text(&pack.stderr));
    if cfg!(any(windows, target_os = "macos")) {
        std::fs::write(dir.join("src/lib.sq"), "pub const A: Bytes = comptime embed(\"data.bin\")\npub const B: Bytes = comptime embed(\"DATA.BIN\")\n").unwrap();
        let pack = siq(&dir, &["pkg", "pack", ".", "-o", "two.siqpkg"]);
        assert!(!pack.status.success(), "one file under two spellings was packed");
        assert!(text(&pack.stderr).contains("differ only by case"), "{}", text(&pack.stderr));
    }
    let _ = std::fs::remove_dir_all(&dir);
}
