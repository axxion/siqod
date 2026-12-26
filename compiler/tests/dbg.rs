//! `dbg(x)` (9.5): `file:line: x = value` on standard error in `siq run` and `siq test`, no effect; `siq build` refuses it without `--allow-dbg`
//! (W0029), `siq check` warns, `siq fix` takes it out, and `dbg` is called, not passed (E0545).
mod common;

use std::process::Command;

fn siq(args: &[&str]) -> common::Out {
    common::out_of(common::output_within(Command::new(common::siq()).args(args)).unwrap())
}

fn path(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

#[test]
fn run_prints_the_line_the_expression_and_the_value() {
    let file = common::root().join("compiler/tests/dbg/trace.sq");
    for extra in [&[][..], &["--no-opt"][..]] {
        let mut args = vec!["run", path(&file)];
        args.extend_from_slice(extra);
        let out = siq(&args);
        assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
        assert_eq!(out.stdout.trim(), "16 2 1 1");
        let err = out.stderr.replace('\\', "/");
        // Each pass of the loop writes: a function with a `dbg` is not taken for pure.
        assert_eq!(err.matches("trace.sq:10: n / 2 = 5").count(), 3, "{err}");
        for want in [
            "trace.sq:22: total * 2 = 30",
            "trace.sq:23: \"a b\" = \"a b\"",
            "trace.sq:24: [1, 2] = [1, 2]",
            "trace.sq:14: x = (1, \"a b\")",
            "trace.sq:31: total + 1 = 16",
            "trace.sq:39: total = 15",
        ] {
            assert!(err.contains(want), "{want}\n{err}");
        }
        // Only what the program wrote: the warnings quote the source, where the literals stand.
        let traced: String = err.lines().filter(|l| l.contains("trace.sq:") && !l.starts_with(' ')).collect();
        assert!(!traced.contains("hunter2") && !traced.contains("literal9"), "{traced}");
    }
}

#[test]
fn a_native_build_needs_allow_dbg_and_then_prints_the_same() {
    let dir = common::scratch("dbg_build");
    let file = common::root().join("compiler/tests/dbg/trace.sq");
    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
    let out = siq(&["build", path(&file), "-o", path(&exe)]);
    assert_ne!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stderr.contains("W0029") && out.stderr.contains("--allow-dbg"), "{}", out.stderr);
    assert!(!exe.exists());
    let out = siq(&["build", path(&file), "-o", path(&exe), "--allow-dbg"]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let out = common::out_of(common::output_within(&mut Command::new(&exe)).unwrap());
    assert_eq!(out.stdout.trim(), "16 2 1 1", "{}", out.stderr);
    assert!(out.stderr.contains("total * 2 = 30") && !out.stderr.contains("hunter2"), "{}", out.stderr);
}

#[test]
fn a_dbg_in_a_test_block_does_not_stop_a_build() {
    let dir = common::scratch("dbg_test_block");
    let file = dir.join("p.sq");
    std::fs::write(&file, "fn main() {\n    print(1)\n}\ntest \"t\" {\n    assert dbg(1) == 1\n}\n").unwrap();
    let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p" });
    let out = siq(&["build", path(&file), "-o", path(&exe)]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let out = siq(&["test", path(&file)]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
}

#[test]
fn a_program_of_its_own_named_dbg_is_its_own() {
    let dir = common::scratch("dbg_own");
    let file = dir.join("p.sq");
    std::fs::write(&file, "fn dbg(n: Int) -> Int {\n    n + 1\n}\nfn main() {\n    print(dbg(1))\n}\n").unwrap();
    let out = siq(&["check", path(&file)]);
    assert!(out.status == 0 && !out.stdout.contains("W0029") && !out.stderr.contains("W0029"), "{}{}", out.stdout, out.stderr);
    let exe = dir.join(if cfg!(windows) { "p.exe" } else { "p" });
    let out = siq(&["build", path(&file), "-o", path(&exe)]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
}

#[test]
fn dbg_is_called_not_passed() {
    let found = common::codes("fn main() {\n    print([dbg(1)].map(dbg))\n}\n");
    assert!(found.iter().any(|c| c == "E0545"), "{found:?}");
}

#[test]
fn check_warns_and_fix_takes_the_calls_out() {
    let dir = common::scratch("dbg_fix");
    let file = dir.join("left.sq");
    std::fs::copy(common::root().join("compiler/tests/dbg/left.sq"), &file).unwrap();
    let before = siq(&["run", path(&file)]);
    assert_eq!(before.status, 0, "{}{}", before.stdout, before.stderr);
    let out = siq(&["check", path(&file)]);
    assert!(format!("{}{}", out.stdout, out.stderr).contains("W0029"), "{}{}", out.stdout, out.stderr);
    let out = siq(&["fix", path(&file)]);
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let text = std::fs::read_to_string(&file).unwrap();
    assert!(!text.contains("dbg("), "{text}");
    assert!(text.replace(' ', "").contains("(n+1)*2"), "{text}");
    assert!(text.contains("// why"), "{text}");
    let after = siq(&["run", path(&file)]);
    assert_eq!(after.status, 0, "{}{}{text}", after.stdout, after.stderr);
    assert_eq!(after.stdout, before.stdout, "{text}");
    assert_eq!(after.stderr, "", "{text}");
}

#[test]
fn publishing_takes_no_allow_dbg() {
    let dir = common::scratch("dbg_publish");
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"p1\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.sq"), "pub fn f(n: Int) -> Int {\n    n\n}\n").unwrap();
    let reg = dir.join("reg");
    let out = siq(&["pkg", "publish", path(&dir), "--registry", path(&reg), "--allow-dbg"]);
    assert_ne!(out.status, 0, "{}{}", out.stdout, out.stderr);
    assert!(out.stderr.contains("takes no `--allow-dbg`"), "{}", out.stderr);
    assert!(!reg.join("p1").exists());
}

/// A release cannot be taken back and whoever depends on it could not build with it, so `publish` refuses a `dbg` as `siq build` does (it was a warning that nobody
/// saw); one inside a `test` block is in no build and is published.
#[test]
fn publishing_refuses_a_package_that_calls_dbg() {
    let dir = common::scratch("dbg_publish_left");
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"p2\"\nversion = \"0.1.0\"\nedition = \"2027\"\n").unwrap();
    std::fs::create_dir_all(dir.join("src")).unwrap();
    let reg = dir.with_file_name(format!("{}-reg", dir.file_name().unwrap().to_str().unwrap()));
    let publish = || siq(&["pkg", "publish", path(&dir), "--registry", path(&reg)]);
    // In the root file, and in a module of the package that the root does not import.
    for (file, text) in [("src/lib.sq", "pub fn f(n: Int) -> Int {\n    dbg(n) + 1\n}\n"), ("src/other.sq", "pub fn g(n: Int) -> Int {\n    dbg(n) + 2\n}\n")] {
        std::fs::write(dir.join("src/lib.sq"), "pub fn f(n: Int) -> Int {\n    n + 1\n}\n").unwrap();
        std::fs::write(dir.join(file), text).unwrap();
        let out = publish();
        assert_eq!(out.status, 1, "{file}: {}{}", out.stdout, out.stderr);
        assert!(out.stderr.contains("error[W0029]") && out.stderr.contains("the package calls `dbg`") && out.stderr.contains("siq fix"), "{file}: {}", out.stderr);
        assert!(!reg.exists(), "{file}: something was published");
        std::fs::remove_file(dir.join(file)).unwrap();
    }
    std::fs::write(dir.join("src/lib.sq"), "pub fn f(n: Int) -> Int {\n    n + 1\n}\n\ntest \"f\" {\n    assert dbg(f(1)) == 2\n}\n").unwrap();
    let out = publish();
    assert_eq!(out.status, 0, "{}{}", out.stdout, out.stderr);
    let _ = std::fs::remove_dir_all(&reg);
}
