//! `--check-ptr` (semantics U4): a native build traps a wrong use of a raw pointer, `siq test --native --check-ptr` takes the native
//! trap as the test's result, and the flag is refused where it cannot be had. x86-64 Windows and Linux only.
#![cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
mod common;

use std::process::Command;

fn siq(args: &[&str]) -> common::Out {
    common::out_of(common::output_within(Command::new(common::siq()).args(args)).unwrap())
}

fn path(p: &std::path::Path) -> &str {
    p.to_str().unwrap()
}

fn source(name: &str) -> std::path::PathBuf {
    common::root().join("compiler/tests/check_ptr").join(name)
}

fn build(name: &str, extra: &[&str]) -> std::path::PathBuf {
    let dir = common::scratch("check_ptr_build");
    let exe = dir.join(format!("{name}{}{}", extra.len(), if cfg!(windows) { ".exe" } else { "" }));
    let file = source(&format!("{name}.sq"));
    let mut args = vec!["build", path(&file), "-o", path(&exe), "--check-ptr"];
    args.extend_from_slice(extra);
    let built = siq(&args);
    assert_eq!(built.status, 0, "{}{}", built.stdout, built.stderr);
    exe
}

fn run(exe: &std::path::Path, arg: Option<&str>) -> common::Out {
    let mut cmd = Command::new(exe);
    cmd.args(arg);
    common::out_of(common::output_within(&mut cmd).unwrap())
}

#[test]
fn a_right_program_runs_as_before() {
    for extra in [&[][..], &["--no-opt"][..]] {
        let out = run(&build("ok", extra), None);
        assert_eq!(out.status, 0, "{extra:?}: {}{}", out.stdout, out.stderr);
        assert_eq!(out.stdout.trim().replace("\r\n", "\n"), "16 hello\ndone 6000", "{extra:?}");
    }
}

#[test]
fn each_wrong_use_traps() {
    let exe = build("bad", &[]);
    for (which, want) in [
        ("over", "write of 4 bytes outside the block"),
        ("over4", "write of 4 bytes outside the block"),
        ("under", "read of 4 bytes outside the block"),
        ("uaf", "read of 4 bytes of freed memory"),
        ("double", "double free"),
        ("inner", "did not give"),
        ("foreign", "did not give"),
        ("null", "through a null or low address"),
        ("low", "through a null or low address"),
        ("cstr", "read of 1 bytes outside the block"),
    ] {
        let out = run(&exe, Some(which));
        assert_eq!(out.status, 101, "{which}: {}{}", out.stdout, out.stderr);
        assert!(out.stderr.contains("check-ptr:") && out.stderr.contains(want), "{which}: {}", out.stderr);
    }
    let out = run(&exe, Some("none"));
    assert_eq!((out.status, out.stdout.trim()), (0, "survived none"), "{}", out.stderr);
}

#[test]
fn the_native_tests_take_the_trap_as_their_result() {
    let file = source("tests.sq");
    let out = siq(&["test", path(&file), "--native", "--check-ptr"]);
    let text = format!("{}{}", out.stdout, out.stderr);
    assert_eq!(out.status, 1, "{text}");
    assert!(text.contains("check-ptr: write of 8 bytes outside the block"), "{text}");
    assert!(text.contains("1 passed, 1 failed"), "{text}");
    assert!(text.contains("0 ran on the interpreter"), "{text}");
}

#[test]
fn the_flag_is_refused_where_it_cannot_be_had() {
    let dir = common::scratch("check_ptr_refused");
    let file = source("ok.sq");
    let out = dir.join("p");
    for (extra, want) in [
        (&["--check-leaks"][..], "cannot be used with `--check-leaks`"),
        (&["--sim"][..], "cannot be used with `--sim`"),
        (&["--target", "wasm"][..], "(x86-64) so far"),
        (&["--target", "linux-arm64"][..], "(x86-64) so far"),
    ] {
        let mut args = vec!["build", path(&file), "-o", path(&out), "--check-ptr"];
        args.extend_from_slice(extra);
        let got = siq(&args);
        assert_ne!(got.status, 0, "{extra:?}");
        assert!(got.stderr.contains(want), "{extra:?}: {}", got.stderr);
    }
    let got = siq(&["test", path(&file), "--check-ptr"]);
    assert_eq!(got.status, 2, "{}{}", got.stdout, got.stderr);
}
