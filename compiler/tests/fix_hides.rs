//! A patch that `siq fix` applies on its own never makes a diagnostic go away while the problem it names stays: one that hides an
//! error, turns it into a panic, or changes what a program or a signature allows is a guess (`--all`), and the binding of an error
//! nobody reads has no patch at all.

mod common;

use std::path::Path;

const SAVE: &str = "fn save() -> Res[Int, Str] {\n    err(\"disk full\")\n}\n\n";

/// (applicability, has a patch) of each diagnostic `code` of the file or package in `dir`.
fn patches(dir: &Path, file: &str, code: &str) -> Vec<(String, bool)> {
    let o = common::siq_in(dir, &["check", "--json", file]);
    let v = common::json::parse(o.stdout.trim()).unwrap_or_else(|| panic!("no JSON:\n{}{}", o.stdout, o.stderr));
    let mut out = vec![];
    for f in v.as_array().unwrap() {
        for d in f.get("diagnostics").and_then(|d| d.as_array()).unwrap_or(&[]) {
            if d.get("code").and_then(|c| c.as_str()) == Some(code) {
                let level = d.get("applicability").and_then(|a| a.as_str()).unwrap_or("").to_string();
                out.push((level, d.get("fix").and_then(|f| f.as_array()).is_some_and(|f| !f.is_empty())));
            }
        }
    }
    out
}

/// The patch of `code` is a guess, and `siq fix` leaves it reported.
fn offered_not_applied(code: &str, src: &str) {
    let dir = common::program("t.sq", src);
    let before = patches(&dir, "t.sq", code);
    assert!(before.iter().any(|p| p.0 == "guess" && p.1), "{code} has no guess: {before:?}\n{src}");
    assert!(before.iter().all(|p| p.0 != "machine"), "{code}: {before:?}\n{src}");
    common::siq_in(&dir, &["fix", "t.sq"]);
    let after = patches(&dir, "t.sq", code);
    assert_eq!(after.len(), before.len(), "{code} went away:\n{}", std::fs::read_to_string(dir.join("t.sq")).unwrap());
    // `--all` still applies it.
    let kept = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    common::siq_in(&dir, &["fix", "--all", "t.sq"]);
    assert_ne!(std::fs::read_to_string(dir.join("t.sq")).unwrap(), kept, "{code}: `--all` applied nothing");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_patch_that_changes_the_meaning_is_a_guess() {
    let cases = [
        ("E0482", "fn main() {\n    let o: Opt[Int] = none\n    print(\"{o}\")\n}\n"),
        ("E0425", "fn main() {\n    let o: Opt[Str] = none\n    print(o.len())\n}\n"),
        ("E0441", "extern \"c\" {\n    fn getpid() -> I32\n}\n\nfn main() {\n    print(getpid())\n}\n"),
        ("E0440", "pub fn hello() !fs {\n    print(\"hi\")\n}\n\nfn main() {\n    hello()\n}\n"),
        ("E0402", "struct P {\n    x: Int\n    y: Int\n}\n\nfn main() {\n    let p = P { x: 1, y: 2 }\n    match p {\n        P { x } => print(x)\n    }\n}\n"),
        ("E0403", "struct P {\n    x: Int\n}\n\nfn main() {\n    let p = P { x: 1, x: 2 }\n    print(p.x)\n}\n"),
        ("W0002", "fn main() {\n    let n = 1\n    match n {\n        _ => print(\"any\")\n        1 => print(\"one\")\n    }\n}\n"),
        ("E0450", "fn take(own xs: List[Int]) {\n    print(xs.len())\n}\n\nfn main() {\n    var a = [1]\n    take(own a)\n    a.push(2)\n    print(a.len())\n}\n"),
        ("E0453", "fn take(own xs: List[Int]) {\n    print(xs.len())\n}\n\nfn give(a: List[Int]) {\n    take(own a)\n}\n\nfn main() {\n    give([1])\n}\n"),
    ];
    for (code, src) in cases {
        offered_not_applied(code, src);
    }
}

/// `.clone()` alone does not compile for a type without `Clone`: the patch derives it, on every type of the program it needs, and
/// where no derive helps the note says how to copy instead of offering a patch that fails.
#[test]
fn the_copy_of_a_moved_value_compiles() {
    let head = "struct Q {\n    w: List[Int]\n}\n\nstruct P {\n    v: Q\n}\n\nfn eat(own p: P) -> Int {\n    p.v.w.len()\n}\n\n";
    let bodies = [
        ("E0450", "fn main() {\n    let p = P { v: Q { w: [1] } }\n    let a = eat(own p)\n    print(a + p.v.w.len())\n}\n"),
        ("E0453", "fn lend(p: P) -> Int {\n    eat(own p)\n}\n\nfn main() {\n    let p = P { v: Q { w: [1] } }\n    print(lend(p) + p.v.w.len())\n}\n"),
        ("E0454", "fn main() {\n    let p = P { v: Q { w: [1] } }\n    let f = || eat(own p)\n    print(f() + p.v.w.len())\n}\n"),
        ("E0450", "fn all(own ps: List[P]) -> Int {\n    ps.len()\n}\n\nfn main() {\n    let ps = [P { v: Q { w: [1] } }]\n    let a = all(own ps)\n    print(a + ps.len() + eat(own ps[0]) - 1)\n}\n"),
    ];
    for (code, body) in bodies {
        let dir = common::program("t.sq", &format!("{head}{body}"));
        assert!(!patches(&dir, "t.sq", code).is_empty(), "{code}: {body}");
        common::siq_in(&dir, &["fix", "--all", "t.sq"]);
        let ran = common::siq_in(&dir, &["run", "t.sq"]);
        assert_eq!((ran.status, ran.stdout.trim()), (0, "2"), "{}\n{}", ran.stderr, std::fs::read_to_string(dir.join("t.sq")).unwrap());
        let _ = std::fs::remove_dir_all(&dir);
    }
    let file = "use std.fs\n\nstruct F {\n    f: fs.File\n}\n\nfn eat(own f: F) -> Int {\n    1\n}\n\npub fn use_it(own a: F) -> Bool {\n    let n = eat(own a)\n    n == 1 and a.f.is_open()\n}\n\nfn main() {\n}\n";
    let found = common::check_json(file);
    let moved = found.iter().find(|d| d.get("code").and_then(|c| c.as_str()) == Some("E0450")).expect("E0450");
    assert!(moved.get("fix").and_then(|f| f.as_array()).is_none_or(|f| f.is_empty()), "{}", moved.to_json());
    assert!(moved.to_json().contains("let other = a"), "{}", moved.to_json());
    let copied = file.replace("let n = eat(own a)", "let other = a\n    let n = eat(own other)");
    assert!(common::codes(&copied).iter().all(|c| !c.starts_with('E')), "{:?}", common::codes(&copied));
}

#[test]
fn a_private_function_still_gets_its_effect() {
    let dir = common::program("t.sq", "fn hello() !fs {\n    print(\"hi\")\n}\n\nfn main() {\n    hello()\n}\n");
    common::siq_in(&dir, &["fix", "t.sq"]);
    let after = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(patches(&dir, "t.sq", "E0440").is_empty(), "{after}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_binding_that_holds_a_res_has_no_patch() {
    let decls = format!("{SAVE}struct Report {{\n    last: Res[Int, Str]\n}}\n\n");
    let bodies = [
        "    let r = save()\n",
        "    let r = [save()]\n",
        "    let r = (1, save())\n",
        "    let r = some(save())\n",
        "    let r = Report { last: save() }\n",
        "    let (n, r) = (2, save())\n    print(n)\n",
        "    match some(save()) {\n        some(r) => print(1)\n        none => print(2)\n    }\n",
        "    let Report { last } = Report { last: save() }\n",
    ];
    for body in bodies {
        let src = format!("{decls}fn main() {{\n{body}}}\n");
        let dir = common::program("t.sq", &src);
        for args in [&["fix", "t.sq"][..], &["fix", "--all", "t.sq"]] {
            common::siq_in(&dir, args);
            let found = patches(&dir, "t.sq", "W0001");
            assert_eq!(found, [(String::new(), false)], "{args:?}:\n{body}{}", std::fs::read_to_string(dir.join("t.sq")).unwrap());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    // The result of a task nobody joins is lost the same way.
    let src = format!("use std.task\n\n{SAVE}fn main() !async {{\n    task.scope(|s| {{\n        let h = s.spawn(|| save())\n    }})\n}}\n");
    let dir = common::program("t.sq", &src);
    common::siq_in(&dir, &["fix", "t.sq"]);
    assert_eq!(patches(&dir, "t.sq", "W0001"), [(String::new(), false)]);
    let _ = std::fs::remove_dir_all(&dir);
    // What holds no `Res` is renamed as before.
    let dir = common::program("t.sq", "fn main() {\n    let n = 5\n}\n");
    common::siq_in(&dir, &["fix", "t.sq"]);
    let after = std::fs::read_to_string(dir.join("t.sq")).unwrap();
    assert!(after.contains("_n"), "{after}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A call that was not found may give a `Res` once its name is right, also as a part of the value.
#[test]
fn a_binding_of_unknown_type_is_only_a_guess() {
    for value in ["fs.raed_text(\"x\")", "[fs.raed_text(\"x\")]", "(1, fs.raed_text(\"x\"))", "some([fs.raed_text(\"x\")])"] {
        let src = format!("use std.fs\n\nfn main() !fs {{\n    let a = {value}\n}}\n");
        let dir = common::program("t.sq", &src);
        assert_eq!(patches(&dir, "t.sq", "W0001"), [("guess".to_string(), true)], "{value}");
        common::siq_in(&dir, &["fix", "t.sq"]);
        assert_eq!(std::fs::read_to_string(dir.join("t.sq")).unwrap(), src);
        let _ = std::fs::remove_dir_all(&dir);
    }
    // Numbers that nothing else decides, and what is empty, are known well enough.
    let src = "fn main() {\n    let a = [1, 2]\n    let b = (1, 2.0)\n    let c = []\n}\n";
    let dir = common::program("t.sq", src);
    let found = patches(&dir, "t.sq", "W0001");
    assert!(found.len() == 3 && found.iter().all(|p| p.0 == "machine"), "{found:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The patches of a package go another way (9.3): private fields stay private, a lost error stays reported.
#[test]
fn a_package_keeps_them_too() {
    let dir = common::scratch("fix-hides-pkg");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"hides\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    let store = "pub struct Box {\n    priv n: Int\n}\n\npub fn new_box() -> Box {\n    Box { n: 1 }\n}\n";
    let main = "use pkg.store\n\nfn save() -> Res[Int, Str] {\n    err(\"disk full\")\n}\n\nfn main() {\n    let r = save()\n    print(store.new_box().n)\n}\n";
    std::fs::write(dir.join("src/store.sq"), store).unwrap();
    std::fs::write(dir.join("src/main.sq"), main).unwrap();
    assert_eq!(patches(&dir, "src/main.sq", "E0216"), [("guess".to_string(), true)]);
    common::siq_in(&dir, &["fix"]);
    assert_eq!(std::fs::read_to_string(dir.join("src/store.sq")).unwrap(), store);
    assert_eq!(std::fs::read_to_string(dir.join("src/main.sq")).unwrap(), main);
    assert_eq!(patches(&dir, "src/main.sq", "W0001"), [(String::new(), false)]);
    let _ = std::fs::remove_dir_all(&dir);
}
