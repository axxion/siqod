//! The matcher of `std.regex` that the interpreter runs as its own code (item 9.694: `fastk.sys_text`, `selfhost/src/hostregex.sq`): `tests/lib/regex_kernel.sq` computes 2,103
//! cases (the pattern of a log line, groups, loops, lazy forms, anchors, `\b`, non-ASCII, empty matches, a sweep of 300 generated patterns on 1,200 texts, a long text) with the kernel and
//! without it and compares every match, every group, `count`, `replace` and `split`; its digest is the same on the interpreter (kernel on), natively (with the leak check), on `wasm`
//! (no kernel there) and was recorded from the Pike VM before the kernel existed. The kernel is a primitive any program can call: a program that is not the library's gets an error.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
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
        let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

const SRC: &str = include_str!("lib/regex_kernel.sq");
const WANT: &str = "cases 2103 differ 0\ndigest 1237310993\n";

#[test]
fn the_kernel_and_the_pike_vm_answer_alike_on_the_interpreter() {
    let got = common::interp_named("regex_kernel.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), format!("kernel 1\n{WANT}"));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_same_digest_natively() {
    let exe = common::build_exe("regex_kernel", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), format!("kernel 0\n{WANT}"));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_same_digest_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("regex_kernel.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("regex-kernel-wasm");
    let path = dir.join("regex_kernel.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), format!("kernel 0\n{WANT}"), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}

/// A program that calls the kernel with a made-up program, a start outside the text or an unknown operation gets an error, never a trap of the interpreter's own code.
#[test]
fn a_made_up_program_is_an_error() {
    let call = |args: &str| common::interp(&format!("fn main() {{\n    print(\"{{fastk.sys_text({args}).len()}}\")\n}}\n"));
    for (args, why) in [
        ("1, [1, 2], \"a\", 0", "malformed"),
        ("1, [1, 2, 0, 0, 0, 0, 0, 0, 0, 7, 99, 0, 0, 11, 0, 0, 0], \"a\", 0", "malformed"),
        ("1, [1, 2, 1, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0], \"a\", 0", "malformed"),
        // `Save(0) Loop(2, 2) Back(1)`: a `Back` that ends its loop would go on at an op that is not there
        ("1, [1, 3, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 4, 2, 2, 1, 5, 1, 0, 0], \"a\", 0", "malformed"),
        ("2, [], \"a\", 0", "no kernel 2"),
        ("1, [1, 2, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0], \"a\", 5", "out of the text"),
        ("1, [1, 2, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 11, 0, 0, 0], \"a\", -1", "out of the text"),
    ] {
        let e = call(args).expect_err(args);
        assert!(e.contains(why) && !e.contains("interp.sq"), "{args}: {e}");
    }
    // a well-formed program: group 0 only, `Save(0) Save(1) Done`: the empty match at 0
    let ok = call("1, [1, 3, 0, 0, 0, 0, 0, 0, 0, 7, 0, 0, 0, 7, 1, 0, 0, 11, 0, 0, 0], \"a\", 0").unwrap();
    assert_eq!(ok.trim(), "2");
}
