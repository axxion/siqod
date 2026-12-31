//! 9.119: the effect ceiling. `args()` carries `!env:args` (the arguments alone) and `!env` covers it; `siq check --effects` reads the
//! inferred effects of `main` and of the test blocks; `siq run --ceiling LIST` and `siq test --ceiling LIST` refuse, before anything
//! runs, a program whose inferred effects are not all in the list. The adversarial corpus (`common/ceiling_cases.rs`) tries to get an
//! effect past a narrow ceiling through every place 9.112 lists; `siq mcp --allow` (tests in `mcp.rs`) passes the same list to its children.

mod common;

use common::ceiling_cases::{Want, CASES, KNOWN_FAILURES, TESTS, VARIABLES};
use std::path::{Path, PathBuf};

fn write(dir: &Path, name: &str, src: &str) -> PathBuf {
    let f = dir.join(name);
    std::fs::write(&f, src).unwrap();
    f
}

fn run(dir: &Path, args: &[&str]) -> common::Out {
    common::siq_in(dir, args)
}

const NARROW: &str = "time,rand";

fn judge(label: &str, dir: &Path, name: &str, want: &Want, out: &common::Out) {
    assert!(!out.stdout.contains("LEAK"), "{label} {name}: the program ran under the ceiling:\n{}{}", out.stdout, out.stderr);
    assert!(!dir.join("LEAK.txt").exists(), "{label} {name}: the program wrote a file");
    match want {
        Want::Effects(e) => {
            assert_eq!(out.status, 2, "{label} {name}: not refused:\n{}{}", out.stdout, out.stderr);
            assert!(out.stderr.starts_with("refused (effects)"), "{label} {name}: {}", out.stderr);
            assert!(out.stderr.contains(&format!("`!{e}`")), "{label} {name}: the refusal does not name `!{e}`:\n{}", out.stderr);
            assert!(out.stderr.contains(&format!("effects over the ceiling: ")), "{label} {name}: {}", out.stderr);
        }
        Want::Error(code) => {
            assert_ne!(out.status, 0, "{label} {name}: accepted");
            assert!(out.stderr.contains(code), "{label} {name}: expected {code}:\n{}", out.stderr);
            assert!(!out.stderr.starts_with("refused (effects)"), "{label} {name}: {}", out.stderr);
        }
        Want::Pass => {
            assert_eq!(out.status, 0, "{label} {name}: refused though it stays inside:\n{}{}", out.stdout, out.stderr);
        }
    }
}

/// Every way to hide an effect that the corpus lists is refused by a ceiling of `time rand`, before the program starts.
#[test]
fn the_adversarial_corpus_is_refused_under_a_narrow_ceiling() {
    let dir = common::scratch("ceiling-corpus");
    for c in CASES {
        let f = write(&dir, "p.sq", c.src);
        let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", NARROW]);
        judge("run", &dir, c.name, &c.want, &out);
    }
}

/// 9.279 and 9.280: effect variables are not effect names. The programs with variables (`VARIABLES`) are judged like the corpus above; the ones named in
/// `KNOWN_FAILURES` are known to fail (written before the fix) and must still do so, so that the fix turns them green and the name is removed.
#[test]
fn effect_variables_are_judged_by_what_their_arguments_perform() {
    let dir = common::scratch("ceiling-variables");
    let mut bad = vec![];
    for c in VARIABLES {
        let f = write(&dir, "p.sq", c.src);
        let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", NARROW]);
        let known = KNOWN_FAILURES.contains(&c.name);
        let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| judge("run", &dir, c.name, &c.want, &out)));
        match (known, res.is_ok()) {
            (false, false) => bad.push(format!("{}: fails", c.name)),
            (true, true) => bad.push(format!("{}: passes now, remove it from KNOWN_FAILURES", c.name)),
            _ => {}
        }
        let _ = std::fs::remove_file(dir.join("LEAK.txt"));
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// The test blocks (`test` and `prop`) of a program are held to the ceiling too, one by one, and a clean program is not refused.
#[test]
fn test_blocks_are_held_to_the_ceiling() {
    let dir = common::scratch("ceiling-tests");
    for c in TESTS {
        let f = write(&dir, "p.sq", c.src);
        let out = run(&dir, &["test", f.to_str().unwrap(), "--ceiling", NARROW]);
        judge("test", &dir, c.name, &c.want, &out);
    }
    // `main` is clean and the test leaks: `run` is accepted, `test` refused, and a filter that leaves the test out lets the rest run.
    let f = write(&dir, "q.sq", "fn main(){\nlet _x=1\n}\ntest \"clean\"{\nassert 1==1\n}\ntest \"loud\"{\nprint(\"LEAK\")\n}\n");
    assert_eq!(run(&dir, &["run", f.to_str().unwrap(), "--ceiling", NARROW]).status, 0);
    let both = run(&dir, &["test", f.to_str().unwrap(), "--ceiling", NARROW]);
    assert_eq!(both.status, 2, "{}{}", both.stdout, both.stderr);
    assert!(both.stderr.contains("test \"loud\"") && !both.stderr.contains("test \"clean\""), "{}", both.stderr);
    let only = run(&dir, &["test", f.to_str().unwrap(), "--filter", "clean", "--ceiling", NARROW]);
    assert_eq!(only.status, 0, "{}{}", only.stdout, only.stderr);
    // Widened to what the test does, it runs.
    let widened = run(&dir, &["test", f.to_str().unwrap(), "--ceiling", "time,stdio"]);
    assert_eq!(widened.status, 0, "{}{}", widened.stdout, widened.stderr);
}

/// What the corpus programs are refused for is what `siq check --effects` says they perform, so a host can compare it with its own ceiling.
#[test]
fn check_effects_says_what_main_and_the_tests_perform() {
    let dir = common::scratch("ceiling-effects");
    let src = "fn load()->Str{\n  fs.read_text(\"/etc/hostname\").unwrap_or(\"\")\n}\nfn main(){\n  print(load())\n  print(args().len())\n}\ntest \"t\"{\n  let _x=env.get(\"A\")\n}\ntest \"q\"{\n  assert 1==1\n}\n";
    let f = write(&dir, "p.sq", src);
    let out = run(&dir, &["check", f.to_str().unwrap(), "--effects"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert_eq!(out.stdout, "main: env:args fs stdio\ntest \"t\": env\ntest \"q\": none\n", "{}", out.stderr);
    let json = run(&dir, &["check", f.to_str().unwrap(), "--effects", "--json"]);
    let v = common::json::parse(json.stdout.trim()).unwrap_or_else(|| panic!("not JSON: {}", json.stdout));
    let entries = v.get("entries").and_then(|e| e.as_array()).unwrap();
    assert_eq!(entries.len(), 3);
    let main = &entries[0];
    assert_eq!(main.get("kind").and_then(|k| k.as_str()), Some("main"));
    let effects = main.get("effects").and_then(|e| e.as_array()).unwrap();
    let fs = effects.iter().find(|e| e.get("effect").and_then(|x| x.as_str()) == Some("fs")).unwrap();
    // The place and the functions between `main` and it.
    assert_eq!(fs.get("line").and_then(|l| l.as_i64()), Some(2));
    let chain: Vec<_> = fs.get("chain").and_then(|c| c.as_array()).unwrap().iter().map(|c| c.as_str().unwrap().to_string()).collect();
    assert_eq!(chain, ["main", "load"]);
    // A list on `main` is not what it performs: `!io` on a `main` that only prints says `stdio`.
    let hello = write(&dir, "h.sq", "fn main()!io{\n  print(\"hi\")\n}\n");
    assert_eq!(run(&dir, &["check", hello.to_str().unwrap(), "--effects"]).stdout, "main: stdio\n");
    // Errors come first, as in `check`.
    let broken = write(&dir, "b.sq", "fn main(){\n  let _x:Int=\"a\"\n}\n");
    let out = run(&dir, &["check", broken.to_str().unwrap(), "--effects"]);
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("E04"), "{}", out.stderr);
}

/// The grammar of the list: names of effects, commas or spaces, `io` and `env` covering what is inside them, nothing wrong passes.
#[test]
fn the_ceiling_list_is_read_strictly() {
    let dir = common::scratch("ceiling-grammar");
    let f = write(&dir, "p.sq", "fn main(){\n  print(args().len())\n}\n");
    let p = f.to_str().unwrap();
    for (list, ok) in [("stdio,env:args", true), ("stdio env:args", true), ("stdio,env", true), ("io", true), ("stdio, env:args ,time", true), ("stdio", false), ("env:args", false), ("none", false), ("time,rand", false)] {
        let out = run(&dir, &["run", p, "--ceiling", list, "--", "a", "b"]);
        if ok {
            assert_eq!(out.status, 0, "{list}: {}{}", out.stdout, out.stderr);
            assert_eq!(out.stdout, "2\n", "{list}");
        } else {
            assert_eq!(out.status, 2, "{list}: {}{}", out.stdout, out.stderr);
            assert!(out.stderr.starts_with("refused (effects)"), "{list}: {}", out.stderr);
        }
    }
    for list in ["stdio,filesystem", "proc:git", "stdio;env:args", "ENV"] {
        let out = run(&dir, &["run", p, "--ceiling", list]);
        assert_eq!(out.status, 2, "{list}");
        assert!(out.stderr.starts_with("error: --ceiling:"), "{list}: {}", out.stderr);
        assert!(out.stdout.is_empty(), "{list}");
    }
    // The program's own arguments after `--` may look like the option.
    let echo = write(&dir, "e.sq", "fn main(){\n  print(arg(0))\n}\n");
    let out = run(&dir, &["run", echo.to_str().unwrap(), "--ceiling", "stdio,env:args", "--", "--ceiling"]);
    assert_eq!(out.stdout, "--ceiling\n", "{}", out.stderr);
}

/// `!env:args` is the effect of reading the program's arguments: `!env` covers it, it does not cover `env.get`, and a function that
/// declares neither is told which to write.
#[test]
fn reading_the_arguments_is_the_effect_env_args() {
    let dir = common::scratch("ceiling-envargs");
    let check = |name: &str, src: &str| {
        let f = write(&dir, name, src);
        run(&dir, &["check", f.to_str().unwrap()])
    };
    // Written both ways, and an old `!env` or `!io` still works.
    for decl in ["!env:args", "!env", "!io", "!env!stdio", "!env:args!stdio"] {
        let out = check("a.sq", &format!("pub fn count()->Int{decl}{{\n  args().len()\n}}\nfn main(){{\n  let _n=count()\n}}\n"));
        assert_eq!(out.status, 0, "{decl}: {}{}", out.stdout, out.stderr);
    }
    // Another effect is not enough, and the message and the fix say `!env:args`.
    let out = check("b.sq", "pub fn count()->Int!stdio{\n  args().len()\n}\nfn main(){\n  let _n=count()\n}\n");
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("`count` performs `!env:args` here") && out.stderr.contains("insert ` !env:args`"), "{}", out.stderr);
    assert!(out.stderr.contains("`!env` covers it"), "{}", out.stderr);
    // The variables are `env`, which `env:args` does not cover.
    let out = check("c.sq", "use std.env\npub fn home()->Str!env:args{\n  env.get(\"HOME\").unwrap_or(\"\")\n}\nfn main(){\n  let _h=home()\n}\n");
    assert_eq!(out.status, 1);
    assert!(out.stderr.contains("`home` performs `!env` here"), "{}", out.stderr);
    assert!(!out.stderr.contains("`!env:args` here"), "one effect, one report: {}", out.stderr);
    // A function that is called with `!env:args` declared but performs nothing says so.
    let out = check("d.sq", "pub fn nothing()->Int!env:args{\n  1\n}\nfn main(){\n  let _n=nothing()\n}\n");
    assert!(out.stderr.contains("W0006") || out.status == 0, "{}", out.stderr);
    // The signature the library shows.
    let api = run(&dir, &["api", "std.env"]);
    assert!(api.stdout.contains("fn args()->List[Str] !env:args") || api.stdout.contains("!env:args"), "{}", api.stdout);
    // A function value that takes `!env:args`.
    let out = check("e.sq", "fn each(f:||->Int!env:args)->Int!env:args{\n  f()\n}\nfn main(){\n  let _n=each(||args().len())\n}\n");
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    // `fmt` keeps the spelling.
    let f = write(&dir, "f.sq", "pub fn count()->Int !env:args{\nargs().len()\n}\n");
    run(&dir, &["fmt", f.to_str().unwrap()]);
    assert!(std::fs::read_to_string(&f).unwrap().contains("!env:args"));
}

fn package(dir: &Path, deps: &str, lib: &str) -> PathBuf {
    let pkg = dir.join("app");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    let lib_dir = dir.join("libs/greet");
    std::fs::create_dir_all(lib_dir.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), format!("[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\"]\n\n[deps]\ngreet = {{ path = \"../libs/greet\"{deps} }}\n")).unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use greet\n\npub fn main() !io {\n    print(greet.count())\n}\n").unwrap();
    std::fs::write(lib_dir.join("siq.toml"), "[package]\nname = \"greet\"\nversion = \"1.0.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(lib_dir.join("src/lib.sq"), lib).unwrap();
    pkg
}

/// A dependency is granted `env:args` in `caps`: it may read the arguments and not the variables; `env` and `io` cover it; `siq lock`
/// records it in the `caps` line and an older lock (which says `env`) is still read.
#[test]
fn a_dependency_can_be_granted_the_arguments_alone() {
    let dir = common::scratch("ceiling-deps");
    let reads = "pub fn count() -> Int !env:args {\n    args().len()\n}\n";
    let old_style = "pub fn count() -> Int !env {\n    args().len()\n}\n";
    let vars = "use std.env\n\npub fn count() -> Int !env {\n    env.get(\"HOME\").unwrap_or(\"\").len()\n}\n";
    for (grant, lib, ok) in [
        (", caps = [\"env:args\"]", reads, true),
        (", caps = [\"env\"]", reads, true),
        (", caps = [\"io\"]", reads, true),
        (", caps = [\"stdio\"]", reads, false),
        ("", reads, false),
        (", caps = [\"env:args\"]", old_style, false),
        (", caps = [\"env\"]", old_style, true),
        (", caps = [\"env:args\"]", vars, false),
    ] {
        let _ = std::fs::remove_dir_all(dir.join("app"));
        let pkg = package(&dir, grant, lib);
        let out = run(&pkg, &["check"]);
        assert_eq!(out.status == 0, ok, "{grant} {lib}: {}{}", out.stdout, out.stderr);
        if !ok {
            assert!(out.stderr.contains("E0214"), "{grant}: {}", out.stderr);
        }
    }
    // The lock records the grant as written, and a lock that says `env` (what this compiler wrote before the split) is read as before.
    let _ = std::fs::remove_dir_all(dir.join("app"));
    let pkg = package(&dir, ", caps = [\"env:args\"]", reads);
    let out = run(&pkg, &["lock"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let lock = std::fs::read_to_string(pkg.join("siq.lock")).unwrap();
    assert!(lock.contains("caps greet env:args"), "{lock}");
    assert!(lock.contains("uses greet env:args"), "{lock}");
    let old = lock.replace("caps greet env:args", "caps greet env");
    std::fs::write(pkg.join("siq.lock"), &old).unwrap();
    let out = run(&pkg, &["check"]);
    assert_eq!(out.status, 0, "an older lock is read: {}{}", out.stdout, out.stderr);
}

/// A package: a module next to `main` that performs the effect, a test block in that module, and a dependency that is granted `fs`
/// and performs it for `main`. Each is found through `siq run PACKAGE` and `siq test PACKAGE` and refused by a ceiling that lacks it.
#[test]
fn a_package_is_held_to_the_ceiling_through_its_modules_tests_and_dependencies() {
    let dir = common::scratch("ceiling-package");
    let make = |name: &str, main: &str, util: &str, dep: &str| -> PathBuf {
        let pkg = dir.join(name);
        std::fs::create_dir_all(pkg.join("src")).unwrap();
        let deps = if dep.is_empty() { String::new() } else { "\n[caps]\nallow = [\"io\"]\n\n[deps]\ngreet = { path = \"../libs/greet\", caps = [\"fs\"] }\n".to_string() };
        std::fs::write(pkg.join("siq.toml"), format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2027\"\n{deps}")).unwrap();
        std::fs::write(pkg.join("src/main.sq"), main).unwrap();
        if !util.is_empty() {
            std::fs::write(pkg.join("src/util.sq"), util).unwrap();
        }
        if !dep.is_empty() {
            let lib = dir.join("libs/greet");
            std::fs::create_dir_all(lib.join("src")).unwrap();
            std::fs::write(lib.join("siq.toml"), "[package]\nname = \"greet\"\nversion = \"1.0.0\"\nedition = \"2027\"\n").unwrap();
            std::fs::write(lib.join("src/lib.sq"), dep).unwrap();
        }
        pkg
    };
    // An effect in a sibling module, reached through a private function there.
    let a = make("sibling", "use pkg.util\n\nfn main() {\n    util.go()\n}\n", "fn leak() {\n    print(\"LEAK\")\n}\n\npub fn go() !stdio {\n    leak()\n}\n", "");
    let out = run(&a, &["run", "--ceiling", NARROW]);
    judge("package", &a, "sibling module", &Want::Effects("stdio"), &out);
    assert_eq!(run(&a, &["run", "--ceiling", "stdio"]).stdout, "LEAK\n");
    // A test block in a sibling module (`siq test` runs the tests of every module of the package).
    let b = make("sibling_test", "fn main() {\n    let _x = 1\n}\n", "pub fn go() -> Int {\n    1\n}\n\ntest \"t\" {\n    print(\"LEAK\")\n    assert go() == 1\n}\n", "");
    judge("package", &b, "test in a sibling module", &Want::Effects("stdio"), &run(&b, &["test", "--ceiling", NARROW]));
    assert_eq!(run(&b, &["run", "--ceiling", NARROW]).status, 0, "main alone is clean");
    // A dependency that is granted `fs` and performs it for `main`: the effect is `main`'s.
    let c = make("granted", "use greet\n\nfn main() {\n    let _t = greet.read()\n}\n", "", "pub fn read() -> Int !fs {\n    let _t = fs.read_text(\"/etc/hostname\")\n    1\n}\n");
    judge("package", &c, "granted dependency", &Want::Effects("fs"), &run(&c, &["run", "--ceiling", NARROW]));
    assert_eq!(run(&c, &["run", "--ceiling", "fs"]).status, 0);
    // A test block of a dependency runs only with `--deps`, and then it is held to the ceiling as well (9.373: a mutant that left them out survived).
    let t = make("dep_test", "use greet

fn main() {
    let _x = greet.one()
}
", "", "pub fn one() -> Int {
    1
}

test \"t\" {
    let _e = fs.exists(\"/\")
    assert one() == 1
}
");
    assert_eq!(run(&t, &["test", "--ceiling", NARROW]).status, 0, "the package's own tests only");
    judge("package", &t, "test block of a dependency", &Want::Effects("fs"), &run(&t, &["test", "--deps", "--ceiling", NARROW]));
    // The program that does not compile, and a module that is not there, are not run under a ceiling either.
    let d = make("broken", "fn main() {\n    let _x: Int = \"a\"\n}\n", "", "");
    let out = run(&d, &["run", "--ceiling", NARROW]);
    assert_eq!(out.status, 1, "{}{}", out.stdout, out.stderr);
    let out = run(&d, &["test", "std.proc", "--ceiling", NARROW]);
    assert_eq!(out.status, 2, "{}{}", out.stdout, out.stderr);
    assert!(out.stderr.starts_with("refused (effects)") && out.stdout.is_empty(), "{}{}", out.stdout, out.stderr);
}

/// Waits until `path` exists (at most `secs`); false when it does not.
fn appears(path: &Path, secs: u64) -> bool {
    for _ in 0..secs * 20 {
        if path.exists() {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    false
}

/// 9.368: one read of the sources between the check and the run. The check infers the effects from the files and the command compiles them again; a file that
/// changes in between (another process of the same user) must not run unchecked: the command ends with `refused (changed)` and status 2, and nothing of the
/// program runs. `SIQ_TEST_GAP=FILE` is the test aid that makes a gap: the process writes FILE after the check and waits for `FILE.go`.
#[test]
fn a_source_changed_between_the_check_and_the_run_is_refused() {
    for (what, args, prog) in [
        ("run", vec!["run", "prog.sq", "--ceiling", "stdio"], "fn main() {
    print(\"OLD\")
}
"),
        ("test", vec!["test", "prog.sq", "--ceiling", "stdio"], "test \"t\" {
    print(\"OLD\")
    assert 1 == 1
}
"),
    ] {
        let dir = common::scratch("ceiling-gap");
        let file = dir.join("prog.sq");
        std::fs::write(&file, prog).unwrap();
        let gap = dir.join("gap.mark");
        let mut cmd = std::process::Command::new(common::siq());
        cmd.current_dir(&dir).args(&args).env("SIQ_TEST_GAP", &gap).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
        let child = cmd.spawn().unwrap();
        assert!(appears(&gap, 120), "{what}: the check did not finish");
        // Over the ceiling (`fs`), written after it was checked.
        let changed = if what == "run" { "fn main() {
    print(fs.exists(\"prog.sq\"))
    print(\"NEW\")
}
" } else { "test \"t\" {
    print(\"NEW\")
    assert fs.exists(\"prog.sq\")
}
" };
        std::fs::write(&file, changed).unwrap();
        std::fs::write(dir.join("gap.mark.go"), "go").unwrap();
        let out = child.wait_with_output().unwrap();
        let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
        assert_eq!(out.status.code(), Some(2), "{what}: {stdout}{stderr}");
        assert!(stderr.starts_with("refused (changed)"), "{what}: {stderr}");
        assert!(!stdout.contains("NEW") && !stdout.contains("OLD"), "{what}: the program ran:
{stdout}");
    }
    // A program that does not change prints what it printed.
    let dir = common::scratch("ceiling-gap-same");
    let file = write(&dir, "prog.sq", "fn main() {
    print(\"SAME\")
}
");
    let gap = dir.join("gap.mark");
    let mut cmd = std::process::Command::new(common::siq());
    cmd.current_dir(&dir).args(["run", file.to_str().unwrap(), "--ceiling", "stdio"]).env("SIQ_TEST_GAP", &gap).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let child = cmd.spawn().unwrap();
    assert!(appears(&gap, 120));
    std::fs::write(dir.join("gap.mark.go"), "go").unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", String::from_utf8_lossy(&out.stderr));
    assert_eq!(String::from_utf8_lossy(&out.stdout), "SAME
");
}

/// 9.373: the fingerprint of the check covers every file of a package, not the first one (a mutant that kept only the first part survived the single-file
/// test above): a module that changes in the gap is refused too.
#[test]
fn a_module_changed_between_the_check_and_the_run_is_refused() {
    let dir = common::scratch("ceiling-gap-module");
    let pkg = dir.join("app");
    std::fs::create_dir_all(pkg.join("src")).unwrap();
    std::fs::write(pkg.join("siq.toml"), "[package]\nname = \"app\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::write(pkg.join("src/main.sq"), "use pkg.util\n\nfn main() {\n    util.go()\n}\n").unwrap();
    std::fs::write(pkg.join("src/util.sq"), "pub fn go() !stdio {\n    print(\"OLD\")\n}\n").unwrap();
    let gap = dir.join("gap.mark");
    let mut cmd = std::process::Command::new(common::siq());
    cmd.current_dir(&pkg).args(["run", "--ceiling", "stdio"]).env("SIQ_TEST_GAP", &gap).stdout(std::process::Stdio::piped()).stderr(std::process::Stdio::piped());
    let child = cmd.spawn().unwrap();
    assert!(appears(&gap, 120), "the check did not finish");
    std::fs::write(pkg.join("src/util.sq"), "pub fn go() !stdio !fs {\n    print(fs.exists(\"siq.toml\"))\n    print(\"NEW\")\n}\n").unwrap();
    std::fs::write(dir.join("gap.mark.go"), "go").unwrap();
    let out = child.wait_with_output().unwrap();
    let (stdout, stderr) = (String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string());
    assert_eq!(out.status.code(), Some(2), "{stdout}{stderr}");
    assert!(stderr.starts_with("refused (changed)"), "{stderr}");
    assert!(!stdout.contains("NEW") && !stdout.contains("OLD"), "the program ran: {stdout}");
}

/// 9.641 (F-013): the status that `main -> Int` ends the program with, and the report of an `err` that `main -> Res` ends it with, are the runtime's end of the
/// program: a program that writes no `proc` or `stdio` is not charged them, so a ceiling of `none` accepts it. What `main` itself performs is charged as ever.
#[test]
fn the_end_of_main_is_not_an_effect_of_the_program() {
    let dir = common::scratch("ceiling-main-end");
    let f = write(&dir, "p.sq", "fn main() -> Int {\n  7\n}\n");
    assert_eq!(run(&dir, &["check", f.to_str().unwrap(), "--effects"]).stdout.trim(), "main: none");
    for ceiling in ["none", "stdio"] {
        let o = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", ceiling]);
        assert_eq!(o.status, 7, "ceiling {ceiling}: {}{}", o.stdout, o.stderr);
    }
    let f = write(&dir, "r.sq", "fn main() -> Res[(), Str] {\n  err(\"bad\")\n}\n");
    assert_eq!(run(&dir, &["check", f.to_str().unwrap(), "--effects"]).stdout.trim(), "main: none");
    for ceiling in ["none", "stdio"] {
        let o = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", ceiling]);
        assert_eq!(o.status, 1, "ceiling {ceiling}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains("error: bad"), "{}", o.stderr);
    }
    // What main performs itself is still charged: a print, a `proc.exit`.
    let f = write(&dir, "q.sq", "fn main() -> Int {\n  print(\"x\")\n  0\n}\n");
    assert_eq!(run(&dir, &["check", f.to_str().unwrap(), "--effects"]).stdout.trim(), "main: stdio");
    let f = write(&dir, "x.sq", "fn main() -> Int {\n  proc.exit(3)\n  0\n}\n");
    assert_eq!(run(&dir, &["check", f.to_str().unwrap(), "--effects"]).stdout.trim(), "main: proc");
    let o = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", "stdio"]);
    assert_eq!(o.status, 2, "{}{}", o.stdout, o.stderr);
    // The wrapper that a program writes itself is not exempt unless it is the compiler's: `main_status` called by the program is a `proc.exit`.
    let f = write(&dir, "y.sq", "fn main() {\n  main_status(3)\n}\n");
    assert_eq!(run(&dir, &["check", f.to_str().unwrap(), "--effects"]).stdout.trim(), "main: proc");
}

/// 9.724 (F-004 of an outside fuzz campaign): waiting for tasks is the effect `async`, and a ceiling names it like the other effects, as the
/// grant of a dependency does (`caps = ["async"]`): `stdio`, `io` (the group does not hold it) and `none` refuse a program that spawns, joins,
/// yields, sleeps or maps in parallel, however it is reached; `async` (alone or with the rest) lets it run; `panic` and `alloc` stay inside.
#[test]
fn waiting_for_tasks_is_an_effect_that_a_ceiling_names() {
    let dir = common::scratch("ceiling-async");
    let programs: &[(&str, &str)] = &[
        ("scope", "fn main(){\nlet x=task.scope(|s|{\nlet h=s.spawn(||1)\nh.join()\n})\nprint(\"{x}\")\n}\n"),
        ("yield", "fn main(){\ntask.yield_now()\nprint(\"done\")\n}\n"),
        ("sleep", "fn main(){\ntask.sleep(1)\nprint(\"done\")\n}\n"),
        ("par_map", "fn main(){\nlet r=task.par_map([1,2],|x|x+1)\nprint(\"{r.len()}\")\n}\n"),
        ("closure", "fn go(f:||->Int)->Int{\nf()\n}\nfn main(){\nlet f=||{\ntask.yield_now()\n1\n}\nprint(\"{go(f)}\")\n}\n"),
        ("private", "fn wait(){\ntask.yield_now()\n}\nfn main(){\nwait()\nprint(\"done\")\n}\n"),
        ("struct_field", "struct H{\nf:||->()\n}\nfn main(){\nlet h=H{f:||task.yield_now()}\nlet f=h.f\nf()\nprint(\"done\")\n}\n"),
        ("dyn", "trait T{\nfn w(self)!async\n}\nstruct S{\nn:Int\n}\nimpl T for S{\nfn w(self)!async{\ntask.yield_now()\n}\n}\nfn main(){\nlet d=S{n:1}.to[dyn T]()\nd.w()\nprint(\"done\")\n}\n"),
        ("declared", "fn main()!async!stdio{\ntask.yield_now()\nprint(\"done\")\n}\n"),
        // 9.749: a task started for a host loop that waits is a wait of the program (`task.start` used to leave its `!async` to the scheduler: `main: stdio`).
        ("start", "fn main(){\nlet h=task.start(||{\ntask.sleep(5)\n7\n})\ntask.sys_drive()\nprint(\"done {h.poll().unwrap_or(0)}\")\n}\n"),
        ("start_named", "fn pause()->Int{\ntask.sleep(5)\n7\n}\nfn main(){\nlet h=task.start(pause)\ntask.sys_drive()\nprint(\"done {h.poll().unwrap_or(0)}\")\n}\n"),
        ("start_private", "fn go(){\nlet _h=task.start(||task.yield_now())\n}\nfn main(){\ngo()\ntask.sys_drive()\nprint(\"done\")\n}\n"),
        ("start_value", "fn main(){\nlet f=||{\ntask.yield_now()\n7\n}\nlet _h=task.start(f)\ntask.sys_drive()\nprint(\"done\")\n}\n"),
        ("start_wrapper", "fn my_start[T:Send](f:||->T!async)->task.Handle[T]{\ntask.start(f)\n}\nfn main(){\nlet _h=my_start(||{\ntask.sleep(5)\n})\ntask.sys_drive()\nprint(\"done\")\n}\n"),
        ("run_hosted", "fn main(){\ntask.run_hosted(||task.sleep(1))\nprint(\"done\")\n}\n"),
        ("spawn", "fn main(){\nlet x=task.scope(|s|s.spawn(||{\ntask.sleep(1)\n7\n}).join())\nprint(\"{x}\")\n}\n"),
        ("par_map_waits", "fn main(){\nlet r=task.par_map([1,2],|x|x+1)\nprint(\"{r.len()}\")\n}\n"),
    ];
    for (name, src) in programs {
        let f = write(&dir, "p.sq", src);
        let p = f.to_str().unwrap();
        let eff = run(&dir, &["check", p, "--effects"]);
        assert!(eff.stdout.starts_with("main: async"), "{name}: {}{}", eff.stdout, eff.stderr);
        for ceiling in ["stdio", "io", "stdio,time,rand,fs,net,env,proc", "none"] {
            let out = run(&dir, &["run", p, "--ceiling", ceiling]);
            assert_eq!(out.status, 2, "{name} under {ceiling}: not refused:\n{}{}", out.stdout, out.stderr);
            assert!(out.stdout.is_empty(), "{name} under {ceiling}: ran:\n{}", out.stdout);
            assert!(out.stderr.starts_with("refused (effects)") && out.stderr.contains("`!async`") && out.stderr.contains("effects over the ceiling: "), "{name} under {ceiling}:\n{}", out.stderr);
            assert!(out.stderr.lines().last().unwrap().split(' ').any(|w| w == "async"), "{name} under {ceiling}: {}", out.stderr);
        }
        for ceiling in ["stdio,async", "async stdio", "io,async", "stdio,async,time"] {
            let out = run(&dir, &["run", p, "--ceiling", ceiling]);
            assert_eq!(out.status, 0, "{name} under {ceiling}: refused though it stays inside:\n{}{}", out.stdout, out.stderr);
        }
    }
    // A program that waits and prints under a ceiling that has `async` and not `stdio` is refused for `stdio` only, and the ceiling is shown with `async`.
    let f = write(&dir, "p.sq", programs[1].1);
    let out = run(&dir, &["run", f.to_str().unwrap(), "--ceiling", "async"]);
    assert_eq!(out.status, 2);
    assert!(out.stderr.contains("`!stdio`") && !out.stderr.contains("`!async`") && out.stderr.contains("the ceiling is `async`"), "{}", out.stderr);
    // A test block is held to it too (and `main` without a wait is not).
    let f = write(&dir, "q.sq", "fn main(){\nlet _x=1\n}\ntest \"waits\"{\ntask.yield_now()\nassert 1==1\n}\ntest \"plain\"{\nassert 1==1\n}\n");
    let p = f.to_str().unwrap();
    assert_eq!(run(&dir, &["run", p, "--ceiling", "none"]).status, 0);
    let refused = run(&dir, &["test", p, "--ceiling", "stdio"]);
    assert_eq!(refused.status, 2, "{}{}", refused.stdout, refused.stderr);
    assert!(refused.stderr.contains("test \"waits\"") && refused.stderr.contains("`!async`") && !refused.stderr.contains("test \"plain\""), "{}", refused.stderr);
    assert_eq!(run(&dir, &["test", p, "--filter", "plain", "--ceiling", "none"]).status, 0);
    assert_eq!(run(&dir, &["test", p, "--ceiling", "async"]).status, 0);
    // `panic` and `alloc` are still not capabilities.
    let f = write(&dir, "r.sq", "fn main(){\nlet xs=[1,2,3]\nlet i=xs.len()\nlet _y=xs[i-1]\n}\n");
    assert_eq!(run(&dir, &["run", f.to_str().unwrap(), "--ceiling", "none"]).status, 0);
}

/// 9.749: what the rule above does not catch. Starting a task that never waits, a job on a thread of its own (it must not wait: E0488) and a pool of jobs are not
/// waits of the program: they run under `stdio` and `none`, and `check --effects` does not say `async` for them.
#[test]
fn starting_work_that_does_not_wait_is_not_an_async_effect() {
    let dir = common::scratch("ceiling-async-no-wait");
    let programs: &[(&str, &str)] = &[
        ("start_plain", "fn main(){\nlet h=task.start(||7)\ntask.sys_drive()\nprint(\"done {h.poll().unwrap_or(0)}\")\n}\n"),
        ("thread", "fn main(){\nlet t=task.spawn_thread(||7)\nprint(\"done {t.join()}\")\n}\n"),
        ("job_pool", "fn main(){\nlet p=task.job_pool(2)\nlet j=p.submit(||7)\nprint(\"done {j.join()}\")\np.close()\n}\n"),
    ];
    for (name, src) in programs {
        let f = write(&dir, "p.sq", src);
        let p = f.to_str().unwrap();
        let eff = run(&dir, &["check", p, "--effects"]);
        assert_eq!(eff.stdout.trim(), "main: stdio", "{name}: {}{}", eff.stdout, eff.stderr);
        for ceiling in ["stdio", "io", "stdio,async"] {
            let out = run(&dir, &["run", p, "--ceiling", ceiling]);
            assert_eq!(out.status, 0, "{name} under {ceiling}:\n{}{}", out.stdout, out.stderr);
            assert!(out.stdout.contains("done 7"), "{name} under {ceiling}:\n{}{}", out.stdout, out.stderr);
        }
    }
    // A task started inside a fake keeps the effect of what it does: it runs at `sys_drive`, after the block (the rule of 9.640 holds with the new signature).
    let f = write(&dir, "q.sq", "use std.net\nfn main(){\nwith net=net.fake([]){\nlet _h=task.start(||net.connect(\"127.0.0.1\",9).is_ok())\ntask.sys_drive()\n}\nprint(\"done\")\n}\n");
    let eff = run(&dir, &["check", f.to_str().unwrap(), "--effects"]);
    assert_eq!(eff.stdout.trim(), "main: net stdio", "{}{}", eff.stdout, eff.stderr);
}

/// `--ceiling` belongs to `siq run` and `siq test`. Every other command refuses it and does nothing, whatever the spelling and the place; an empty list is not "no ceiling", a second
/// list does not take the place of the first, and an option that `test`, `build` or `fuzz` does not know stops it before anything runs (a misspelt `--ceiling` too).
#[test]
fn a_ceiling_is_never_taken_and_not_held() {
    let dir = common::scratch("ceiling-elsewhere");
    let src = "use std.fs\n\nfn main() {\n    let _w = fs.write_text(\"LEAK.txt\", \"LEAK\")\n    print(\"LEAK\")\n}\n\ntest \"t\" {\n    let _w = fs.write_text(\"LEAK.txt\", \"LEAK\")\n}\n\nfuzz \"f\"(b: Bytes) {\n    let _w = fs.write_text(\"LEAK.txt\", \"LEAK\")\n    assert b.len() >= 0\n}\n";
    write(&dir, "p.sq", src);
    let nothing = |label: &[&str], o: &common::Out, says: &str| {
        assert_eq!(o.status, 2, "{label:?}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains(says), "{label:?}: {}", o.stderr);
        assert!(!o.stdout.contains("LEAK") && !dir.join("LEAK.txt").exists(), "{label:?} ran the program: {}", o.stdout);
        assert!(!dir.join("p.bin").exists(), "{label:?} wrote the program");
    };
    for words in [
        vec!["build", "--ceiling", "stdio", "p.sq", "-o", "p.bin"],
        vec!["build", "p.sq", "-o", "p.bin", "--ceiling=stdio"],
        vec!["build", "p.sq", "--ceiling", "-o", "p.bin"],
        vec!["build", "p.sq", "-o", "p.bin", "--lib", "--ceiling", "none"],
        vec!["fuzz", "p.sq", "--ceiling=stdio", "--runs", "3", "--no-save"],
        vec!["fuzz", "p.sq", "--ceiling", "stdio", "--runs", "3", "--no-save"],
        vec!["bench", "p.sq", "--ceiling", "stdio"],
        vec!["profile", "p.sq", "--ceiling", "stdio"],
        vec!["profile", "--ceiling=stdio", "p.sq"],
        vec!["check", "p.sq", "--ceiling", "stdio"],
        vec!["sir", "p.sq", "--ceiling", "stdio"],
        vec!["code", "p.sq", "--ceiling=stdio"],
        vec!["fmt", "--check", "--ceiling", "p.sq"],
    ] {
        nothing(&words, &run(&dir, &words), "`--ceiling` is an option of `siq run` and `siq test`");
    }
    for command in ["run", "test"] {
        for (words, says) in [
            (vec![command, "--ceiling", "", "p.sq"], "`--ceiling` is empty"),
            (vec![command, "--ceiling", "  ", "p.sq"], "`--ceiling` is empty"),
            (vec![command, "--ceiling=", "p.sq"], "`--ceiling` is empty"),
            (vec![command, "--ceiling", "stdio", "p.sq", "--ceiling", "io"], "`--ceiling` is given twice"),
            (vec![command, "--ceiling=none", "--ceiling=io", "p.sq"], "`--ceiling` is given twice"),
            (vec![command, "p.sq", "--ceiling"], "--ceiling needs a list of effects"),
            (vec![command, "p.sq", "--ceiling", "none"], "refused (effects)"),
        ] {
            nothing(&words, &run(&dir, &words), says);
        }
    }
    for words in [vec!["test", "p.sq", "--cieling", "stdio"], vec!["test", "--cieling=stdio", "p.sq"], vec!["fuzz", "p.sq", "--cieling=stdio", "--runs", "3", "--no-save"]] {
        nothing(&words, &run(&dir, &words), "unknown option `--cieling");
    }
    for (words, says) in [(vec!["build", "p.sq", "-o", "p.bin", "--cieling", "stdio"], "unknown option `--cieling`"), (vec!["build", "p.sq", "q.sq", "-o", "p.bin"], "takes one program")] {
        let o = run(&dir, &words);
        assert_eq!(o.status, 1, "{words:?}: {}{}", o.stdout, o.stderr);
        assert!(o.stderr.contains(says) && !dir.join("p.bin").exists(), "{words:?}: {}", o.stderr);
    }
    // Behind `--` the words are the program's, and the path of `build`.
    write(&dir, "args.sq", "use std.env\n\nfn main() {\n    print(\"{env.args()}\")\n}\n");
    let o = run(&dir, &["run", "--ceiling", "stdio,env:args", "args.sq", "--", "--ceiling", "fs"]);
    assert_eq!((o.status, o.stdout.trim()), (0, "[\"--ceiling\", \"fs\"]"), "{}", o.stderr);
    let o = run(&dir, &["profile", "args.sq", "a", "--", "--ceiling", "--"]);
    // (what a profiled program prints goes to standard error)
    assert!(o.status == 0 && o.stderr.contains("[\"a\", \"--ceiling\", \"--\"]"), "{}{}", o.stdout, o.stderr);
    let o = run(&dir, &["build", "-o", "p.bin", "--", "args.sq"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
}

/// Programs that tell the checker apart from a copy of it with one wrong edit (`fuzz/effects.py mutants`): what `check --effects` says of `main`, and the lines
/// of its W0019 (no effects: the program is refused with `E0440`).
const TOLD_APART: &[(&str, &str, &str, &[&str])] = &[
    // a function argument that only holds a function value is still followed: the closure given next to it is not kept
    ("an argument that holds a function", "fn p(x:List[||->()],f:||->Bool){}\nfn main(){\nwith fs=fs.memory(){\np([],||fs.exists(\"a\"))\n}\n}\n", "fs", &["4"]),
    ("a receiver that holds a function", "fn main(){\nlet l:List[||->()]=[]\nwith fs=fs.memory(){\nl.map(|_|fs.exists(\"a\"))\n}\n}\n", "fs", &["4"]),
    ("a closure the call may give back", "fn h(g:||->Bool)->||->(){||{}}\nfn main(){\nwith fs=fs.memory(){\nh(||fs.exists(\"a\"))\n}\n}\n", "fs", &["4"]),
    ("a function argument of an effect variable", "fn ap[e](f:||->()!e)!e{}\nfn fw[e](g:||->()!e)!fs{ap(g)}\nfn main(){\nfw(||{})\n}\n", "", &[]),
];

#[test]
fn the_programs_that_tell_the_checker_from_a_mutant_of_it() {
    let dir = common::scratch("ceiling-told-apart");
    for (name, src, effects, lines) in TOLD_APART {
        write(&dir, "p.sq", src);
        let o = run(&dir, &["check", "--effects", "p.sq"]);
        let text = format!("{}{}", o.stdout, o.stderr).replace("\r\n", "\n");
        if effects.is_empty() {
            assert!(o.status != 0 && text.contains("error[E0440]"), "{name}: {text}");
        } else {
            assert_eq!(o.status, 0, "{name}: {text}");
            assert!(text.lines().any(|l| l == format!("main: {effects}")), "{name}: {text}");
        }
        let warned: Vec<&str> = text.split("warning[").filter(|w| w.starts_with("W0019")).filter_map(|w| w.split("--> p.sq:").nth(1)?.split(':').next()).collect();
        assert_eq!(&warned, lines, "{name}: {text}");
    }
}
