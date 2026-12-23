//! The floating-point environment guard (9.59): a foreign library may leave flush-to-zero, denormals-are-zero or another rounding
//! mode set (MXCSR, FPCR), which would silently change the results of the program ("same bits on every target" is a claim of the
//! language). The programs change the environment with a function of the C runtime (`_controlfp_s` on Windows, `fesetround`
//! elsewhere) and compute subnormal and rounding-sensitive arithmetic before and after it: the lines must be those of the
//! interpreter, which never sees a foreign environment. On POSIX a small C library (built when the host has a C compiler) also
//! calls back into the program with the rounding mode upward.
#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

#[cfg(unix)]
use std::path::Path;
#[cfg(unix)]
use std::process::Command;

fn source(body: &str) -> String {
    let dir = common::root().join("compiler/tests/fenv");
    let read = |n: &str| std::fs::read_to_string(dir.join(n)).unwrap().replace("\r\n", "\n");
    format!("{}\n{}", read(body), read("probe.sq"))
}

/// The line of `probe` as the interpreter computes it.
fn reference() -> String {
    let out = common::interp(&source("plain.sq")).unwrap_or_else(|e| panic!("{e}"));
    let line = out.trim().to_string();
    // The reference itself must show the subnormal and rounding behaviour the checks are about.
    assert!(line.starts_with("2e-310 true 1e-320 1e-323 0.3333333333333333 0.30000000000000004 3.333333333333e-311"), "{line}");
    line
}

fn run(name: &str, src: &str) -> Vec<String> {
    let exe = common::build_exe(name, src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0), "{}", common::text(&out.stderr));
    common::text(&out.stdout).lines().map(str::to_string).collect()
}

/// The lines of the program in order: a `probe` line (ten fields) must be the reference, any other line is `others` as it is.
fn check(lines: &[String], reference: &str, others: &[&str]) {
    let seen: Vec<String> = lines.iter().map(|l| if l.split(' ').count() == 10 { "probe".to_string() } else { l.clone() }).collect();
    let want: Vec<String> = others.iter().map(|o| o.to_string()).collect();
    assert_eq!(seen, want, "{}", lines.join("
"));
    for l in lines.iter().filter(|l| l.split(' ').count() == 10) {
        assert_eq!(l, reference, "the environment of a foreign library reached the program:
{}", lines.join("
"));
    }
}

#[cfg(windows)]
#[test]
fn the_c_runtime_changes_the_float_environment_and_the_program_does_not_see_it() {
    let reference = reference();
    let lines = run("fenv-win", &source("win.sq"));
    check(&lines, &reference, &["probe", "flush 0 16777216", "probe", "up 0 512", "probe", "both 0 16777728", "probe"]);
}

#[cfg(unix)]
#[test]
fn the_math_library_changes_the_rounding_mode_and_the_program_does_not_see_it() {
    let reference = reference();
    let upward = if cfg!(target_arch = "x86_64") { "2048" } else { "4194304" };
    let lines = run("fenv-posix", &source("posix.sq").replace("UPWARD", upward));
    check(&lines, &reference, &["probe", "up 0", "probe", "nearest 0 0", "probe"]);
}

/// The library leaves the rounding mode upward and calls back: the callback and the code after the call compute as usual.
#[cfg(unix)]
#[test]
fn a_callback_runs_with_the_default_environment() {
    let work = common::scratch("fenv-callback");
    std::fs::copy(common::root().join("compiler/tests/fenv/fixture.c"), work.join("fixture.c")).unwrap();
    let lib = if cfg!(target_os = "macos") { "libfenv.dylib" } else { "libfenv.so" };
    let pic: &[&str] = if cfg!(target_os = "macos") { &[] } else { &["-fPIC"] };
    let built = ["cc", "gcc", "clang"].into_iter().any(|cc| {
        Command::new(cc).args(["-shared", "-O1", "-w"]).args(pic).args(["-o", lib, "fixture.c", "-lm"]).current_dir(&work).output().is_ok_and(|o| o.status.success())
    });
    if !built {
        eprintln!("skipped: no C compiler");
        let _ = std::fs::remove_dir_all(&work);
        return;
    }
    let reference = reference();
    let exe = common::build_exe("fenv-callback", &source("callback.sq"), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let mut cmd = Command::new(&exe);
    cmd.env("SIQ_FENV_LIB", Path::new(&work).join(lib));
    let out = common::output_within(&mut cmd).unwrap();
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    let _ = std::fs::remove_dir_all(&work);
    assert_eq!(out.status.code(), Some(0), "{}", common::text(&out.stderr));
    let lines: Vec<String> = common::text(&out.stdout).lines().map(str::to_string).collect();
    check(&lines, &reference, &["probe", "callback 0.3333333333333333", "probe"]);
}
