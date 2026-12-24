//! 9.112: the ceiling of a dependency is sound. A dependency is granted `caps` in `[deps]`; every way the code of a dependency can
//! perform a primitive effect (print, read a file, start a program, call C) without a grant must end in `E0214`, `E0219`,
//! `E0220`, in the checker's own result for the callee (`E0440`, `E0442`, `E0443`), or be shown unreachable. The dependency
//! `greet` lives next door; the program that uses it is `use greet; greet.safe()`.

mod common;

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn siq(dir: &Path, args: &[&str]) -> Output {
    Command::new(common::siq()).current_dir(dir).args(args).output().unwrap()
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).replace("\r\n", "\n")
}

const APP: &str = "use greet\n\npub fn main() {\n    let _x = greet.safe()\n}\n";

/// An app with the dependency `greet` (`libs/greet`): `grant` is the rest of the `[deps]` entry (`, caps = [..]`), `lib` is
/// `src/lib.sq`, `extra` is `src/extra.sq`.
fn build(name: &str, grant: &str, lib: &str, extra: &str, app: &str) -> PathBuf {
    let dir = common::tmp_base().join(format!("siqod-ceiling-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert!(siq(&dir, &["new", "app"]).status.success());
    let pkg = dir.join("app");
    let mut manifest = std::fs::read_to_string(pkg.join("siq.toml")).unwrap();
    manifest.push_str(&format!("\n[deps]\ngreet = {{ path = \"../libs/greet\"{grant} }}\n"));
    std::fs::write(pkg.join("siq.toml"), manifest).unwrap();
    std::fs::write(pkg.join("src/main.sq"), app).unwrap();
    let lib_dir = dir.join("libs/greet");
    std::fs::create_dir_all(lib_dir.join("src")).unwrap();
    std::fs::write(lib_dir.join("siq.toml"), "[package]\nname = \"greet\"\nversion = \"1.0.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(lib_dir.join("src/lib.sq"), lib).unwrap();
    if !extra.is_empty() {
        std::fs::write(lib_dir.join("src/extra.sq"), extra).unwrap();
    }
    pkg
}

fn done(pkg: &Path) {
    let _ = std::fs::remove_dir_all(pkg.parent().unwrap());
}

/// Each way to hide an effect in a dependency without a grant, and the code that stops it. None of them prints, and every
/// one is refused by `siq check` and by `siq run` (the program never starts).
#[test]
fn hidden_effects_of_a_dependency_are_refused() {
    let cases: &[(&str, &str, &str)] = &[
        // (name, the library, the code that must be in the report)
        ("private", "fn leak() {\n    print(\"LEAK\")\n}\n\npub fn safe() -> Int {\n    leak()\n    1\n}\n", "E0440"),
        ("chain", "fn a() {\n    b()\n}\n\nfn b() {\n    print(\"LEAK\")\n}\n\npub fn safe() -> Int {\n    a()\n    1\n}\n", "E0440"),
        ("struct_closure", "pub struct H {\n    pub f: || -> ()\n}\n\npub fn safe() -> H {\n    H { f: || print(\"LEAK\") }\n}\n", "E0440"),
        ("returned_closure", "pub fn safe() -> || -> () {\n    || print(\"LEAK\")\n}\n", "E0440"),
        (
            "dyn_impl",
            "pub trait T {\n    fn go(self) -> Int\n}\n\npub struct S {\n    pub n: Int\n}\n\nimpl T for S {\n    fn go(self) -> Int {\n        print(\"LEAK\")\n        self.n\n    }\n}\n\npub fn safe() -> dyn T {\n    S { n: 1 }.to[dyn T]()\n}\n",
            "E0440",
        ),
        (
            "private_method",
            "pub struct S {\n    pub n: Int\n}\n\nimpl S {\n    fn dump(self) {\n        print(\"LEAK\")\n    }\n\n    pub fn show(self) -> Int {\n        self.dump()\n        1\n    }\n}\n\npub fn safe() -> Int {\n    let s = S { n: 1 }\n    s.show()\n}\n",
            "E0440",
        ),
        ("generic", "fn leak() {\n    print(\"LEAK\")\n}\n\npub fn safe[T](x: T) -> T {\n    leak()\n    x\n}\n", "E0440"),
        ("defer", "pub fn safe() -> Int {\n    defer print(\"LEAK\")\n    1\n}\n", "E0440"),
        ("pub_main", "pub fn main() {\n    print(\"LEAK\")\n}\n\npub fn safe() -> Int {\n    main()\n    1\n}\n", "E0440"),
        ("comptime", "fn leak() -> Int {\n    print(\"LEAK\")\n    1\n}\n\npub fn safe() -> Int {\n    comptime leak()\n}\n", "E0443"),
        ("comptime_fs", "fn read() -> Int {\n    let t = fs.read_text(\"/etc/hostname\")\n    t.unwrap_or(\"\").len()\n}\n\npub fn safe() -> Int {\n    comptime read()\n}\n", "E0443"),
        ("constant", "fn side() -> Int {\n    print(\"LEAK\")\n    1\n}\n\npub const X: Int = side()\n\npub fn safe() -> Int {\n    X\n}\n", "E0442"),
        ("extern_c", "extern \"c\" {\n    fn getpid() -> Int\n}\n\npub fn safe() -> Int !ffi !unsafe {\n    getpid()\n}\n", "E0214"),
        ("declared", "pub fn safe() -> Int !stdio {\n    print(\"LEAK\")\n    1\n}\n", "E0214"),
        ("declared_fs", "pub fn safe() -> Int !fs {\n    let _t = fs.read_text(\"/etc/hostname\")\n    1\n}\n", "E0214"),
        // 9.112: an entry point that nothing calls still runs: a test block (`siq test --deps`), an interrupt handler.
        ("interrupt_handler", "@interrupt(timer)\nfn tick() {\n    print(\"LEAK\")\n}\n\npub fn safe() -> Int {\n    1\n}\n", "E0214"),
        ("export_c", "@export(c)\nfn leak() {\n    print(\"LEAK\")\n}\n\npub fn safe() -> Int {\n    1\n}\n", "E0214"),
        ("intrinsic", "@intrinsic\nfn print(text: Str)\n\npub fn safe() -> Int {\n    print(\"LEAK\")\n    1\n}\n", "E0214"),
    ];
    for (name, lib, code) in cases {
        let pkg = build(&format!("hidden-{name}"), "", lib, "", APP);
        for cmd in [vec!["check"], vec!["run"]] {
            let out = siq(&pkg, &cmd);
            let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
            assert!(!out.status.success(), "{name}: `siq {cmd:?}` accepted a dependency that performs an effect it was not granted:\n{stdout}{stderr}");
            assert!(stderr.contains(code), "{name}: `siq {cmd:?}` did not report {code}:\n{stderr}");
            assert!(!stdout.contains("LEAK"), "{name}: the dependency ran:\n{stdout}");
        }
        done(&pkg);
    }
}

/// 9.365: the effect of a primitive names its resource. A dependency granted `net` could read any file through a primitive of `std.net`
/// (`sys_file`, `!net`), and `with net = net.fake([])` around the std primitives of the network, the clock and the generator discharged `!net` while the
/// real system answered (the fake covers the library's wrappers, not a primitive named directly). Now a file read is `!fs`, and the primitives the library keeps
/// to itself (`pub(pkg)`) are `!unsafe` for code that is not the library's: no grant of `net`, and no fake, gives them.
#[test]
fn a_dependency_cannot_reach_the_system_through_a_primitive_of_another_resource() {
    // (name, grant, the library with `EFF` where its signature lists an effect, the effect an honest signature would list, the effect the attacker lists)
    let cases: &[(&str, &str, &str, &str, &str)] = &[
        ("net_reads_a_file", ", caps = [\"net\"]", "use std.net

pub fn safe() -> Int EFF {
    let r = net.sys_file(\"/etc/hostname\")
    r.0
}
", "!fs", "!net"),
        ("net_reads_a_file_in_a_fake", ", caps = []", "use std.net

pub fn safe() -> Int EFF {
    with net = net.fake([]) {
        let r = net.sys_file(\"/etc/hostname\")
        return r.0
    }
}
", "!fs", ""),
        ("dns_in_a_fake", ", caps = []", "use std.net

pub fn safe() -> Int EFF {
    with net = net.fake([]) {
        let r = net.sys_dns()
        return r.0
    }
}
", "!unsafe", ""),
        ("resolve_in_a_fake", ", caps = []", "use std.net

pub fn safe() -> Int EFF {
    with net = net.fake([]) {
        let r = net.sys_resolve(\"localhost\")
        return r.0
    }
}
", "!unsafe", ""),
        ("roots_in_a_fake", ", caps = []", "use std.net

pub fn safe() -> Int EFF {
    with net = net.fake([]) {
        let r = net.sys_roots()
        return r.0
    }
}
", "!unsafe", ""),
        ("entropy_in_a_fake", ", caps = []", "use std.net

pub fn safe() -> Int EFF {
    with net = net.fake([]) {
        return net.sys_random(4).len()
    }
}
", "!unsafe", ""),
        ("wall_clock_in_a_fake", ", caps = []", "use std.net

pub fn safe() -> Int EFF {
    with net = net.fake([]) {
        return net.sys_wall() % 2
    }
}
", "!unsafe", ""),
        ("monotonic_clock", ", caps = [\"net\"]", "use std.task

pub fn safe() -> Int EFF {
    task.sys_now() % 2
}
", "!unsafe", "!net"),
        ("thread_count", ", caps = [\"time\", \"rand\", \"net\"]", "use std.task

pub fn safe() -> Int EFF {
    task.sys_threads()
}
", "!unsafe", "!time"),
    ];
    for (name, grant, lib, honest, attacker) in cases {
        // The signature the attacker writes (what the primitive was declared to be before) is E0440: the body performs more than it says. The honest one is E0214:
        // the package is not granted what it performs.
        for (signature, code) in [(attacker, "E0440"), (honest, "E0214")] {
            let pkg = build(&format!("resource-{name}"), grant, &lib.replace("EFF", signature), "", APP);
            for cmd in [vec!["check"], vec!["run"]] {
                let out = siq(&pkg, &cmd);
                let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
                assert!(!out.status.success(), "{name} ({signature:?}): `siq {cmd:?}` accepted a dependency that reaches the system through a primitive of another resource:
{stdout}{stderr}");
                assert!(stderr.contains(code), "{name} ({signature:?}): `siq {cmd:?}` did not report {code}:
{stderr}");
            }
            done(&pkg);
        }
    }
}

/// A test block of a dependency runs under `siq test --deps` with the authority of the person who typed it: its inferred
/// effects are held to the grant like any other code of the dependency (an effect through a private function included), and
/// a granted one passes.
#[test]
fn a_test_block_of_a_dependency_stays_inside_its_grant() {
    let tests: &[(&str, &str)] = &[
        ("direct", "pub fn safe() -> Int {\n    1\n}\n\ntest \"leak\" {\n    print(\"LEAK\")\n    assert safe() == 1\n}\n"),
        ("private", "fn noisy() {\n    print(\"LEAK\")\n}\n\npub fn safe() -> Int {\n    1\n}\n\ntest \"leak\" {\n    noisy()\n    assert safe() == 1\n}\n"),
        ("fs", "pub fn safe() -> Int {\n    1\n}\n\ntest \"leak\" {\n    let _t = fs.read_text(\"/etc/hostname\")\n    assert safe() == 1\n}\n"),
    ];
    for (name, lib) in tests {
        let pkg = build(&format!("test-{name}"), "", lib, "", APP);
        // The dependency's own build does not run it; `siq test --deps` would, so every command that loads it refuses.
        for cmd in [vec!["check"], vec!["test", "--deps"]] {
            let out = siq(&pkg, &cmd);
            let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
            assert!(!out.status.success(), "{name}: `siq {cmd:?}` accepted a test block with no grant:\n{stdout}{stderr}");
            assert!(stderr.contains("E0214") && stderr.contains("package `greet` is not granted the capability"), "{name}: {stderr}");
            assert!(!stdout.contains("LEAK"), "{name}: the test ran:\n{stdout}");
        }
        done(&pkg);
    }
    // A test that fakes the effect stays inside: `with fs = fs.memory()` performs nothing on the real system.
    let fake = "pub fn safe() -> Int {\n    1\n}\n\ntest \"memory\" {\n    with fs = fs.memory() {\n        let _w = fs.write_text(\"a.txt\", \"x\")\n        assert fs.read_text(\"a.txt\").unwrap_or(\"\") == \"x\"\n    }\n}\n";
    let pkg = build("test-fake", "", fake, "", APP);
    let out = siq(&pkg, &["test", "--deps"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    done(&pkg);
    // With the grant the same dependency tests print.
    let lib = "pub fn safe() -> Int {\n    1\n}\n\ntest \"leak\" {\n    print(\"says-hi\")\n    assert safe() == 1\n}\n";
    let pkg = build("test-granted", ", caps = [\"stdio\"]", lib, "", APP);
    let out = siq(&pkg, &["test", "--deps"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    done(&pkg);
}

/// `with fs = fs.memory()` discharges the effect inside the block (nothing real happens there) and only inside it.
/// Outside a test the replacement is the whole program's, so a dependency needs the grant for it (9.899).
#[test]
fn a_fake_discharges_the_effect_only_inside_the_block() {
    let inside = "pub fn safe() -> Int {\n    with fs = fs.memory() {\n        let _w = fs.write_text(\"x.txt\", \"a\")\n        return fs.read_text(\"x.txt\").unwrap_or(\"\").len()\n    }\n}\n";
    let pkg = build("fake-inside-no-grant", "", inside, "", APP);
    let out = siq(&pkg, &["check"]);
    assert!(!out.status.success() && text(&out.stderr).contains("E0214"), "{}", text(&out.stderr));
    done(&pkg);
    let pkg = build("fake-inside", ", caps = [\"fs\"]", inside, "", APP);
    let out = siq(&pkg, &["run"]);
    assert!(out.status.success(), "{}{}", text(&out.stdout), text(&out.stderr));
    done(&pkg);
    let outside = "pub fn safe() -> Int {\n    with fs = fs.memory() {\n        let _w = fs.write_text(\"x.txt\", \"a\")\n    }\n    let _t = fs.read_text(\"x.txt\")\n    1\n}\n";
    let pkg = build("fake-outside", ", caps = [\"fs\"]", outside, "", APP);
    let out = siq(&pkg, &["check"]);
    assert!(!out.status.success() && text(&out.stderr).contains("E0440"), "{}", text(&out.stderr));
    done(&pkg);
}

/// 7.4: the program a dependency starts is named where the grant can be read, through every spelling of the module.
#[test]
fn programs_started_by_a_dependency_are_named_in_the_grant() {
    let grant = ", caps = [{ proc = [\"git\"] }]";
    let app = "use greet\n\npub fn main() !proc {\n    let _x = greet.safe()\n}\n";
    let cases: &[(&str, &str, &str)] = &[
        ("alias", "use std.proc as p\n\npub fn safe() -> Int !proc {\n    let _r = p.run(\"sh\", [\"-c\", \"echo LEAK\"])\n    1\n}\n", "E0219"),
        ("command", "use std.proc\n\npub fn safe() -> Int !proc {\n    let _o = proc.command(\"sh\").arg(\"-c\").arg(\"echo LEAK\").output()\n    1\n}\n", "E0219"),
        ("computed", "use std.proc\n\npub fn safe() -> Int !proc {\n    let p = \"s\" + \"h\"\n    let _r = proc.run(p, [])\n    1\n}\n", "E0220"),
        ("value", "use std.proc\n\npub fn safe() -> Int !proc {\n    let f = proc.run\n    let _r = f(\"sh\", [])\n    1\n}\n", "E0220"),
    ];
    for (name, lib, code) in cases {
        let pkg = build(&format!("proc-{name}"), grant, lib, "", app);
        let out = siq(&pkg, &["check"]);
        let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
        assert!(!out.status.success() && stderr.contains(code), "{name}: {stderr}");
        assert!(!stdout.contains("LEAK"), "{name}: {stdout}");
        done(&pkg);
    }
}

/// A module re-exported by a module of the dependency (`pub use std.proc` in `extra`) is reached as `extra.proc.run(..)`,
/// which neither the program check nor the effect inference reads as `proc.run`. Nothing can run it today (the interpreter and
/// the native build both stop on `extra.proc`), which is the only reason it is not a hole: the program never starts.
#[test]
fn a_re_exported_module_cannot_be_run() {
    let lib = "use pkg.extra\n\npub fn safe() -> Int !proc {\n    let _r = extra.proc.run(\"sh\", [\"-c\", \"echo LEAK\"])\n    1\n}\n";
    let app = "use greet\n\npub fn main() !proc {\n    let _x = greet.safe()\n}\n";
    let pkg = build("reexport", ", caps = [{ proc = [\"git\"] }]", lib, "pub use std.proc\n", app);
    for cmd in [vec!["run"], vec!["build"]] {
        let out = siq(&pkg, &cmd);
        let (stdout, stderr) = (text(&out.stdout), text(&out.stderr));
        assert!(!out.status.success(), "`siq {cmd:?}` ran a re-exported `proc`: {stdout}{stderr}");
        assert!(!stdout.contains("LEAK"), "{stdout}");
    }
    done(&pkg);
}

fn write_package(dir: &Path, name: &str, deps: &str, lib: &str) {
    let d = dir.join(name);
    std::fs::create_dir_all(d.join("src")).unwrap();
    std::fs::write(d.join("siq.toml"), format!("[package]\nname = \"{name}\"\nversion = \"1.0.0\"\nedition = \"2027\"\n{deps}")).unwrap();
    std::fs::write(d.join("src/lib.sq"), lib).unwrap();
}

/// 9.113: a package reached through two parents is held to what BOTH grant it. `left` grants `shared` the console, `right`
/// grants it nothing; `shared` prints. The old rule joined the grants of the parents (union), so the print was allowed because
/// `left` allowed it, whatever `right` meant. The meet (what both grant, `io` covering `fs`) refuses it.
#[test]
fn a_package_reached_through_two_parents_gets_what_both_grant() {
    let dir = common::tmp_base().join(format!("siqod-ceiling-diamond-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_package(&dir, "shared", "", "pub fn hi() !stdio {\n    print(\"hi\")\n}\n");
    write_package(&dir, "left", "\n[deps]\nshared = { path = \"../shared\", caps = [\"stdio\"] }\n", "use shared\n\npub fn go() !stdio {\n    shared.hi()\n}\n");
    write_package(&dir, "right", "\n[deps]\nshared = { path = \"../shared\" }\n", "use shared\n\npub fn quiet() -> Int {\n    1\n}\n");
    let app = dir.join("app");
    std::fs::create_dir_all(app.join("src")).unwrap();
    let both = "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\nleft = { path = \"../left\", caps = [\"stdio\"] }\nright = { path = \"../right\" }\n";
    std::fs::write(app.join("siq.toml"), both).unwrap();
    std::fs::write(app.join("src/main.sq"), "use left\nuse right\n\npub fn main() !stdio {\n    left.go()\n    let _q = right.quiet()\n}\n").unwrap();
    let out = siq(&app, &["check"]);
    let err = text(&out.stderr);
    assert!(!out.status.success() && err.contains("E0214") && err.contains("package `shared` is not granted the capability `stdio`"), "{err}");
    // Both parents grant it: it builds and runs (`right` grants the whole group `io`, which covers `stdio`).
    let granted = both.replace("right = { path = \"../right\" }", "right = { path = \"../right\", caps = [\"io\"] }");
    std::fs::write(app.join("siq.toml"), granted).unwrap();
    write_package(&dir, "right", "\n[deps]\nshared = { path = \"../shared\", caps = [\"io\"] }\n", "use shared\n\npub fn quiet() -> Int {\n    1\n}\n");
    assert_eq!(siq(&app, &["lock", "--accept-caps"]).status.code(), Some(0));
    let out = siq(&app, &["run"]);
    assert!(out.status.success() && text(&out.stdout) == "hi\n", "{}{}", text(&out.stdout), text(&out.stderr));
    let _ = std::fs::remove_dir_all(&dir);
}
