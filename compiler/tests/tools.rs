//! `siq fix`, `siq ctx`, `siq api`, `siq query`, through the command line of the compiler under test.

mod common;

use std::path::PathBuf;

/// `src` as `t.sq` in a new directory.
fn project(src: &str) -> PathBuf {
    common::program("t.sq", src)
}

/// `siq fix [--all] --dry-run t.sq` of `src`: the fixed text and the number of fixes applied, and the errors left.
fn fix(src: &str, all: bool) -> (String, usize, usize) {
    let dir = project(src);
    let mut args = vec!["fix", "--dry-run", "t.sq"];
    if all {
        args.insert(1, "--all");
    }
    let o = common::siq_in(&dir, &args);
    let _ = std::fs::remove_dir_all(&dir);
    // `t.sq: 2 fixes applied, 0 errors left`
    let summary = o.stderr.lines().last().unwrap_or_else(|| panic!("no summary:\n{}", o.stderr)).to_string();
    let words: Vec<&str> = summary.split(' ').collect();
    let n = |i: usize| words[i].parse::<usize>().unwrap_or_else(|_| panic!("{summary}"));
    let mut text = o.stdout;
    if !src.is_empty() && !text.is_empty() && !text.ends_with('\n') {
        text.push('\n');
    }
    (text, n(1), n(4))
}

const BROKEN: &str = "enum Shape {\n    Circle(Float)\n    Square(Float)\n}\nfn area(s: Shape) -> Float {\n    match s {\n        Shape.Circle(r) => r * r\n    }\n}\nfn twice(x: Int) -> Int {\n    let unused = 3\n    x * 2\n}\npub fn main() {\n    let _a = twcie(2)\n}\n";

#[test]
fn fix_applies_safe_patches_and_guesses_only_on_request() {
    let (safe, applied, _) = fix(BROKEN, false);
    assert!(safe.contains("let _unused=3"));
    assert!(safe.contains("twcie(2)"), "spelling guesses wait for --all");
    assert!(!safe.contains("todo()"), "placeholders wait for --all");
    assert_eq!(applied, 1);
    let (all, _, errors) = fix(BROKEN, true);
    assert!(all.contains("twice(2)"));
    assert!(all.contains("Square(_)=>todo()\n"), "{all}");
    assert_eq!(errors, 0);
    // Nothing is left to do.
    let (again, applied, _) = fix(&all, true);
    assert_eq!((applied, again.trim_end()), (0, all.trim_end()));
}

#[test]
fn json_diagnostics_say_whether_a_fix_is_safe() {
    let json: Vec<String> = common::check_json(BROKEN).iter().map(|d| d.to_json()).collect();
    let json = json.join(",");
    assert!(json.contains("\"safe\":true") && json.contains("\"safe\":false"), "{json}");
}

/// 7.10: a patch with `todo()` placeholders names them (`holes`: what each stands for, its type, where it lies in the text of
/// the fix), is never safe, and a safe patch has no holes.
#[test]
fn json_diagnostics_name_the_holes_of_a_patch() {
    let src = "struct P {
    x: Int
    y: Int
}
enum K {
    A
    B
}
fn two(a: Int, b: Str) -> Int {
    a + b.len()
}
fn pick(k: K) -> Int {
    match k {
        K.A => 1
    }
}
fn main() {
    let p = P { x: 1 }
    let n = two(1)
    print(\"{p.x} {n} {pick(K.A)}\")
}
";
    let json: Vec<String> = common::check_json(src).iter().map(|d| d.to_json()).collect();
    let json = json.join(",");
    assert!(json.contains("\"holes\":[{\"name\":\"y\",\"ty\":\"Int\",\"fix\":0,\"at\":5,\"len\":6}]"), "{json}");
    assert!(json.contains("\"holes\":[{\"name\":\"arg2\",\"ty\":\"Str\",\"fix\":0,\"at\":2,\"len\":6}]"), "{json}");
    assert!(json.contains("\"holes\":[{\"name\":\"B\",\"ty\":\"Int\",\"fix\":0,\"at\":"), "{json}");
    assert!(!json.contains("\"safe\":true,\"holes\""), "{json}");
    // The program with the placeholders left in it compiles; the placeholders are the only thing `--all` adds.
    let (all, _, errors) = fix(src, true);
    assert_eq!(errors, 0, "{all}");
    assert_eq!(all.matches("todo()").count(), 3, "{all}");
    // The brief form ends with the names to fill.
    let dir = project(src);
    let o = common::siq_in(&dir, &["check", "--brief", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert!(o.stderr.contains("| fill y: Int"), "{}", o.stderr);
}

const LIB: &str = "/// A point.\n@derive(Eq)\npub struct P {\n    pub x: Int\n    y: Int\n}\nimpl P {\n    /// The origin.\n    pub fn origin() -> P {\n        P { x: 0, y: 0 }\n    }\n    fn secret(self) -> Int {\n        self.y\n    }\n    pub fn sum(self) -> Int {\n        self.x + self.secret()\n    }\n}\n/// Distance from the origin, squared.\npub fn dist(p: P, scale: Int) -> Int !panic\n    requires scale > 0\n{\n    p.sum() * scale\n}\nfn helper() -> Int {\n    dist(P.origin(), 1) + dist(P.origin(), 2)\n}\n";

/// `siq ARGS` in a directory holding `LIB` as `t.sq`: what it printed, or its error.
fn ask(args: &[&str]) -> Result<String, String> {
    let dir = project(LIB);
    let o = common::siq_in(&dir, args);
    let _ = std::fs::remove_dir_all(&dir);
    if o.status == 0 { Ok(o.stdout) } else { Err(o.stderr.trim_end().strip_prefix("error: ").unwrap_or(o.stderr.trim_end()).to_string()) }
}

#[test]
fn ctx_gives_signatures_docs_and_mentioned_types() {
    let out = ask(&["ctx", "t.sq", "dist"]).unwrap();
    assert!(out.starts_with("/// Distance from the origin, squared.\npub fn dist(p: P, scale: Int) -> Int !panic\n    requires scale > 0\n"), "{out}");
    assert!(out.contains("/// A point.\n@derive(Eq)\npub struct P {"));
    assert!(!out.contains("p.sum() * scale"), "no bodies");
    let ty = ask(&["ctx", "t.sq", "P"]).unwrap();
    assert!(ty.contains("    /// The origin.\n    pub fn origin() -> P\n") && ty.contains("pub fn sum(self) -> Int"));
    assert!(!ty.contains("secret"), "private methods are not part of the type's interface");
    assert_eq!(ask(&["ctx", "t.sq", "P.sum"]).unwrap(), "impl P {\n    pub fn sum(self) -> Int\n}\n");
    assert!(ask(&["ctx", "t.sq", "List.push"]).unwrap().contains("pub fn push(mut self,item:T)"));
    assert_eq!(ask(&["ctx", "t.sq", "dsit"]).unwrap_err(), "no item named `dsit`; did you mean `dist`?");
}

#[test]
fn api_lists_public_items_without_bodies() {
    let out = ask(&["api", "t.sq"]).unwrap();
    assert!(out.contains("pub fn dist(") && out.contains("pub fn origin() -> P"));
    assert!(!out.contains("helper") && !out.contains("secret") && !out.contains("self.y"));
    let fs = ask(&["api", "std.fs"]).unwrap();
    assert!(fs.contains("pub fn read_text(path:Str)->Res[Str,fs.Err]!fs\n"));
    assert!(!fs.contains("sys_read") && !fs.contains("@intrinsic") && !fs.contains("status == 0"));
    // Library structs hide private fields.
    assert!(ask(&["api", "std.core"]).unwrap().contains("pub struct Map[K,V]\n"));
}

#[test]
fn queries_find_types_and_callers() {
    let at = |line: u32, col: u32| ask(&["query", "type", &format!("t.sq:{line}:{col}")]).ok().map(|o| {
        let (ty, shown) = o.trim_end().split_once("\n  `").unwrap();
        (ty.to_string(), shown.trim_end_matches('`').to_string())
    });
    assert_eq!(at(23, 5), Some(("P".into(), "p".into())));
    assert_eq!(at(23, 15), Some(("Int".into(), "scale".into())));
    assert_eq!(at(26, 23), Some(("Int".into(), "dist(P.origin(), 1)".into())));
    assert_eq!(at(1, 1), None);
    let places = |name: &str| -> Vec<(u32, u32)> {
        ask(&["query", "callers", "t.sq", name]).unwrap().lines().map(|l| {
            let p: Vec<&str> = l.splitn(4, ':').collect();
            (p[1].parse().unwrap(), p[2].parse().unwrap())
        }).collect()
    };
    assert_eq!(places("dist"), vec![(26, 5), (26, 27)]);
    assert_eq!(places("P.sum"), vec![(23, 7)]);
}

/// `ctx` (and `query`) take a name as the named file writes it: through a module, bare, through an alias, a type's method.
#[test]
fn ctx_takes_a_name_as_the_file_writes_it() {
    let dir = common::scratch("ctx-names");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"tiny\"\nversion = \"0.1.0\"\nedition = \"2028\"\n").unwrap();
    std::fs::write(
        dir.join("src/maths.sq"),
        "/// A point.\npub struct Point {\n    pub x: Int\n}\n\nimpl Point {\n    pub fn sum(self) -> Int {\n        self.x\n    }\n}\n\n/// Twice `n`.\npub fn twice(n: Int) -> Int {\n    n * 2\n}\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/other.sq"), "/// The other one.\npub fn twice(n: Int) -> Int {\n    n + n\n}\n").unwrap();
    std::fs::write(
        dir.join("src/main.sq"),
        "use pkg.maths\nuse pkg.maths as m\nuse pkg.other\nuse std.fs\nuse std.math as mm\n\nfn main() !fs {\n    let p = maths.Point { x: m.twice(1) }\n    print(maths.twice(p.sum()) + other.twice(2))\n    print(fs.exists(\"x\"))\n    print(mm.sqrt(2.0))\n}\n",
    )
    .unwrap();
    let ctx = |file: &str, name: &str| {
        let o = common::siq_in(&dir, &["ctx", file, name]);
        if o.status == 0 { Ok(o.stdout) } else { Err(o.stderr.trim_end().to_string()) }
    };
    let twice = "/// Twice `n`.\npub fn twice(n: Int) -> Int\n";
    for name in ["maths.twice", "m.twice"] {
        assert_eq!(ctx("src/main.sq", name).unwrap(), twice, "{name}");
    }
    assert_eq!(ctx("src/maths.sq", "twice").unwrap(), twice);
    assert!(ctx("src/other.sq", "twice").unwrap().contains("The other one"));
    for name in ["maths.Point", "m.Point", "Point"] {
        assert!(ctx("src/main.sq", name).unwrap().contains("pub struct Point {"), "{name}");
    }
    for name in ["maths.Point.sum", "m.Point.sum", "Point.sum"] {
        assert_eq!(ctx("src/main.sq", name).unwrap(), "impl Point {\n    pub fn sum(self) -> Int\n}\n", "{name}");
    }
    for name in ["fs.exists", "std.fs.exists"] {
        assert!(ctx("src/main.sq", name).unwrap().contains("pub fn exists(path:Str)->Bool!fs"), "{name}");
    }
    assert!(ctx("src/main.sq", "mm.sqrt").unwrap().contains("pub fn sqrt(x:Float)->Float"));
    assert_eq!(ctx("src/main.sq", "twice").unwrap_err(), "error: `twice` is declared in several modules: maths.twice, other.twice; name the module or give its file");
    assert_eq!(ctx("src/main.sq", "maths.Pont").unwrap_err(), "error: no item named `maths.Pont`; did you mean `maths.Point`?");
    // A name the file takes from the library is the library's, whatever a module of the package declares.
    std::fs::write(dir.join("src/math.sq"), "/// Not the library's.\npub fn sqrt(n: Int) -> Int {\n    n\n}\n").unwrap();
    std::fs::write(dir.join("src/shout.sq"), "/// Not the builtin.\npub fn print(n: Int) -> Int {\n    n\n}\n\npub struct Point {\n    pub x: Int\n}\n\nimpl Point {\n    pub fn sum(self) -> Int {\n        self.x\n    }\n}\n").unwrap();
    let main = std::fs::read_to_string(dir.join("src/main.sq")).unwrap();
    let more = "\nfn more() {\n    let q = shout.Point { x: math.sqrt(1) }\n    print(q.sum() + shout.print(2))\n}\n";
    std::fs::write(dir.join("src/main.sq"), format!("use pkg.math\nuse pkg.shout\n{main}{more}")).unwrap();
    for name in ["std.math.sqrt", "mm.sqrt"] {
        assert!(ctx("src/main.sq", name).unwrap().contains("pub fn sqrt(x:Float)->Float"), "{name}");
    }
    assert!(ctx("src/main.sq", "math.sqrt").unwrap().contains("Not the library's"));
    assert!(ctx("src/main.sq", "print").unwrap().contains("to standard output"));
    assert!(ctx("src/shout.sq", "print").unwrap().contains("Not the builtin"));
    // A method asked through its module is that module's: the other `Point.sum` and a module that is not there are not.
    let sums = common::siq_in(&dir, &["query", "callers", "src/main.sq", "maths.Point.sum"]);
    assert!(sums.status == 0 && sums.stdout.contains("p.sum()") && !sums.stdout.contains("q.sum()"), "{}{}", sums.stdout, sums.stderr);
    let none = common::siq_in(&dir, &["query", "callers", "src/main.sq", "bogus.Point.sum"]);
    assert!(none.status == 1, "{}{}", none.stdout, none.stderr);
    let refs = common::siq_in(&dir, &["query", "refs", "m.twice", "src/main.sq"]);
    assert!(refs.status == 0 && refs.stdout.starts_with("function `maths.twice`"), "{}{}", refs.stdout, refs.stderr);
    let callers = common::siq_in(&dir, &["query", "callers", "src/main.sq", "m.Point.sum"]);
    assert!(callers.status == 0 && callers.stdout.contains("p.sum()"), "{}{}", callers.stdout, callers.stderr);
    let renamed = common::siq_in(&dir, &["rename", "m.twice", "double", "src/main.sq", "--dry-run"]);
    assert!(renamed.status == 0 && renamed.stdout.contains("maths.double("), "{}{}", renamed.stdout, renamed.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
