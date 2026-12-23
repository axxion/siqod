//! 9.186: a call through a closure value in a loop, where the program makes at most four closure functions of that type, is a chain of tests
//! (`closure_is:F`) and direct calls of the closure functions with the captures read from the closure (`closure_cap:K`), the last test falling
//! through to the call through the pointer (`opt.sq`, `guard_calls`). None of it may be seen from the program: `closure_guard/shapes.sq` (captures
//! of every kind, a closure that changes an outer `var`, closures that are returned, kept in a struct and in a list, recursion through a closure,
//! a closure with no capture, a type with more than four closure functions, a generic function, `dyn` with a method, closures called in two
//! threads, a closure that traps) prints the lines of `shapes.out` (made by the interpreter without the optimizer) on the interpreter, as native
//! code and as wasm, with the optimizer, without it and without the chain (`--opt=all,noguard`), the program ending with the same trap.

mod common;

use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SHAPES: &str = include_str!("closure_guard/shapes.sq");
const WANT: &str = include_str!("closure_guard/shapes.out");

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for flags in [vec![], vec!["--no-opt"], vec!["--opt=all,noguard"]] {
        let (out, trap) = common::interp_full(&lf(SHAPES), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap.as_deref()), (lf(WANT), Some("division by zero")), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_them_with_and_without_the_chain() {
    for (tag, flags) in [("opt", vec!["--check-leaks"]), ("noopt", vec!["--no-opt", "--check-leaks"]), ("noguard", vec!["--opt=all,noguard", "--check-leaks"])] {
        let exe = common::build_exe(&format!("guard_{tag}"), &lf(SHAPES), &flags).expect("it builds");
        for threads in ["1", "4"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
            assert_eq!(out.status.code(), Some(101), "{tag}, {threads} threads: {}", String::from_utf8_lossy(&out.stderr));
            assert!(String::from_utf8_lossy(&out.stderr).starts_with("error: division by zero"), "{tag}: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{tag}, {threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

fn wasm_runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn wasm_prints_the_same() {
    let Some(cmd) = wasm_runtime() else {
        eprintln!("skipped: no WASI runtime (wasmtime or node)");
        return;
    };
    let bytes = common::build_target("shapes.sq", &lf(SHAPES), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("guard-wasm");
    let path = dir.join("shapes.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{}", String::from_utf8_lossy(&out.stderr));
    assert_ne!(out.status.code(), Some(0), "the last line traps");
}

/// What the optimizer makes of the loop of a closure list: `run_list` tests the closure's function and calls the closure functions directly (no
/// call through a pointer is left but the last test's), the captures are read from the closure and the closure functions are inlined; with
/// `noguard` the loop is the call through the pointer. A type with more than four closure functions (`many`) is not guarded.
#[test]
fn the_loop_of_a_closure_list_is_a_chain_of_tests() {
    let dir = common::program("shapes.sq", &lf(SHAPES));
    let func = |flags: &str, name: &str| {
        let out = common::siq_in(&dir, &["sir", "shapes.sq", flags]);
        assert_eq!(out.status, 0, "{}", out.stderr);
        let dump = format!("\n{}", out.stdout);
        dump.split("\nfn ").find(|f| f.starts_with(&format!("{name} "))).unwrap_or_else(|| panic!("{name} in the dump")).to_string()
    };
    let with = func("--opt=all", "run_floats");
    assert!(with.contains("closure_is:") && with.matches("call_indirect").count() == 1, "{with}");
    let without = func("--opt=all,noguard", "run_floats");
    assert!(!without.contains("closure_is:") && without.contains("call_indirect"), "{without}");
    let many = func("--opt=all", "many");
    assert!(!many.contains("closure_is:"), "{many}");
    let _ = std::fs::remove_dir_all(&dir);
}
