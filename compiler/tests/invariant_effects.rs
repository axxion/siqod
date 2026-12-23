//! 9.899: a struct invariant runs wherever a value of the struct is built or changed, with no call written there, so it is a contract
//! and must be pure: no effect of it may be missing from what a program, a ceiling or a dependency's grant sees.

mod common;

use std::process::{Command, Output};

fn siq(args: &[&str], source: &str, name: &str) -> (Output, String) {
    let dir = common::tmp_base().join(format!("siqod-inv-{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("p.sq"), source).unwrap();
    let out = Command::new(common::siq()).current_dir(&dir).args(args).arg("p.sq").output().unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
    (out, text)
}

#[test]
fn an_invariant_with_an_effect_is_refused() {
    let helper = "fn helper() -> Bool {\n    fs.exists(\"m\")\n}\n";
    let noisy = "trait Noisy {\n    fn noisy(self) -> Bool !stdio\n}\nimpl Noisy for Int {\n    fn noisy(self) -> Bool !stdio {\n        print(\"x\")\n        true\n    }\n}\n";
    let cases = [
        ("direct", "", "fs.exists(\"m\") or x < 0"),
        ("closure", "", "(|| fs.exists(\"m\"))() or x < 0"),
        ("private", helper, "helper() or x < 0"),
        ("method", noisy, "x.noisy() or x < 0"),
    ];
    for (name, decls, cond) in cases {
        let source = format!("use std.fs\n{decls}struct S {{\n    x: Int\n    invariant {cond}\n}}\nfn main() {{\n    var s = S {{ x: 1 }}\n    s.x = 2\n}}\n");
        for args in [&["check"][..], &["run", "--ceiling", "none"][..]] {
            let (out, text) = siq(args, &source, name);
            assert!(!out.status.success() && text.contains("E0442"), "{name} {args:?}:\n{text}");
        }
    }
}

#[test]
fn a_pure_invariant_that_calls_a_helper_runs() {
    let source = "struct S {\n    x: Int\n    invariant positive(x) and [x].all(|v| v > 0)\n}\nfn positive(v: Int) -> Bool {\n    v > 0\n}\nfn main() {\n    var s = S { x: 1 }\n    s.x = 2\n    print(s.x)\n}\n";
    let (out, text) = siq(&["run"], source, "pure");
    assert!(out.status.success(), "{text}");
}

#[test]
fn contracts_of_a_function_without_a_body_must_be_pure_too() {
    let cases = [
        (
            "required",
            "use std.fs\ntrait T {\n    fn go(self) -> Int\n        requires fs.exists(\"m\")\n}\nimpl T for Int {\n    fn go(self) -> Int {\n        self\n    }\n}\nfn main() {\n    print(1.go())\n}\n",
        ),
        (
            "foreign",
            "use std.fs\nextern \"c\" {\n    fn abs(x: I32) -> I32\n        requires fs.exists(\"m\")\n}\nfn main() {\n    let v = unsafe { abs(-1) }\n    print(v)\n}\n",
        ),
    ];
    for (name, source) in cases {
        let (out, text) = siq(&["check"], source, name);
        assert!(!out.status.success() && text.contains("E0442"), "{name}:\n{text}");
    }
}

/// A dependency with no grant: no command runs or builds what its invariant does.
#[test]
fn a_dependency_cannot_act_from_an_invariant() {
    let dir = common::tmp_base().join(format!("siqod-inv-pkg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let package = |name: &str, deps: &str, file: &str, source: &str| {
        std::fs::create_dir_all(dir.join(name).join("src")).unwrap();
        let manifest = format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{deps}");
        std::fs::write(dir.join(name).join("siq.toml"), manifest).unwrap();
        std::fs::write(dir.join(name).join("src").join(file), source).unwrap();
    };
    package("app", "\n[deps]\ndep = { path = \"../dep\", caps = [] }\n", "main.sq", "use dep\n\nfn main() {\n    let b = dep.mk()\n    print(b.v)\n}\n");
    package(
        "dep",
        "",
        "lib.sq",
        "use std.fs\n\npub struct Held {\n    pub v: Int\n    invariant fs.write_text(\"written.txt\", \"x\").is_ok() or v > -1\n}\n\npub fn mk() -> Held {\n    Held { v: 1 }\n}\n",
    );
    let app = dir.join("app");
    for args in [&["check"][..], &["check", "--effects"], &["run"], &["run", "--ceiling", "stdio"], &["build", "-o", "out.exe"]] {
        let out = Command::new(common::siq()).current_dir(&app).args(args).output().unwrap();
        let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
        assert!(!out.status.success() && text.contains("E0442"), "{args:?}:\n{text}");
        assert!(!app.join("written.txt").exists(), "{args:?} wrote the file");
        assert!(!app.join("out.exe").exists(), "{args:?} left a program");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// A condition may call a private function, which is judged by the effects it is inferred to have.
#[test]
fn a_private_helper_in_a_condition_is_judged_by_its_effects() {
    let program = |helpers: &str| {
        format!("{helpers}struct S {{\n    t: Str\n    invariant g(t)\n}}\nfn h(t: Str) -> Int\n    requires g(t)\n    ensures g(t)\n{{\n    t.len()\n}}\nfn main() {{\n    let s = S {{ t: \"ab\" }}\n    print(h(s.t))\n}}\n")
    };
    let pure = [
        ("plain", "fn g(t: Str) -> Bool {\n    t.len() > 0\n}\n"),
        ("recursive", "fn g(t: Str) -> Bool {\n    down(t.len())\n}\nfn down(n: Int) -> Bool {\n    n == 0 or down(n - 1)\n}\n"),
        ("mutual", "fn g(t: Str) -> Bool {\n    even(t.len())\n}\nfn even(n: Int) -> Bool {\n    n == 0 or odd(n - 1)\n}\nfn odd(n: Int) -> Bool {\n    n != 0 and even(n - 1)\n}\n"),
    ];
    for (name, helpers) in pure {
        let (out, text) = siq(&["run"], &program(helpers), name);
        assert!(out.status.success(), "{name}:\n{text}");
    }
    let effectful = [
        ("own", "fn g(t: Str) -> Bool {\n    print(t)\n    true\n}\n"),
        ("callee", "fn g(t: Str) -> Bool {\n    k(t)\n}\nfn k(t: Str) -> Bool {\n    print(t)\n    true\n}\n"),
        ("recursion", "fn g(t: Str) -> Bool {\n    down(t.len())\n}\nfn down(n: Int) -> Bool {\n    n == 0 and say() or down(n - 1)\n}\nfn say() -> Bool {\n    print(\"x\")\n    true\n}\n"),
    ];
    for (name, helpers) in effectful {
        let (out, text) = siq(&["check"], &program(helpers), name);
        assert!(!out.status.success(), "{name}:\n{text}");
        for message in ["contracts must be pure, but this performs `!stdio`", "the invariants of `S` must be pure, but this performs `!stdio`"] {
            assert!(text.contains(message), "{name}:\n{text}");
        }
    }
}
