//! The laws of the core containers (9.69): `List`, `Opt`, `Res`, `Map`, `OrdMap`, `Set`, `Buf`, `Bytes`, `Str`, the codecs `base64`, `csv`,
//! `url` and `json`, and `Deque`, `Heap` and `SlotMap` on more element types. The package `tests/std_props` holds the blocks (`src/props.sq`): each
//! is a plain `test` that checks the library against a reference written from loops (an insertion and a merge sort, a list of pairs for a map, a
//! list of code points for a text, the bits of a number for the wide reads of a buffer) and the laws that follow from the types, on inputs of a
//! seeded generator. They run on the interpreter, natively (`siq test --native`, every block as a program) and under `--sim --sim-allow env` (the scale is read from the environment); `main` prints one
//! digest of the inputs and results per area (`expected.txt`), the same on the interpreter, natively and on wasm. The calls that the documentation
//! says trap (`src/traps.sq`) end the program with the same message on both. `SIQ_PROPS_SCALE=N` makes every run N times longer for a campaign.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const PKG: &str = "compiler/tests/std_props";

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(PKG), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join(PKG).join("expected.txt")).unwrap().replace("\r\n", "\n")
}

fn assert_lines(out: &str, what: &str) {
    let got = out.replace("\r\n", "\n");
    let want = expected();
    if got != want {
        let first = got.lines().zip(want.lines()).position(|(a, b)| a != b).unwrap_or(got.lines().count().min(want.lines().count()));
        panic!("{what}: the lines differ from expected.txt, first at line {}:\n got: {}\nwant: {}", first + 1, got.lines().nth(first).unwrap_or("(none)"), want.lines().nth(first).unwrap_or("(none)"));
    }
}

#[test]
fn the_digests_are_the_expected_ones_on_the_interpreter() {
    let dir = package("std-props-interp");
    let o = common::siq_in(&dir, &["run", "src/props.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_lines(&o.stdout, "interpreter");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_laws_hold_on_the_interpreter() {
    let dir = package("std-props-test");
    let o = common::siq_in(&dir, &["test", "src/props.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_laws_hold_natively_and_every_block_runs_as_a_native_program() {
    let dir = package("std-props-native-test");
    let o = common::siq_in(&dir, &["test", "--native", "src/props.sq", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains(" passed, 0 failed") && all.contains("tests ran natively") && all.contains("0 ran on the interpreter"), "{all}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_digests_are_the_same_natively() {
    let dir = package("std-props-native");
    let exe = dir.join(if cfg!(windows) { "run.exe" } else { "run" });
    let o = common::siq_in(&dir, &["build", "src/props.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(Command::new(&exe).env("SIQ_THREADS", "1")).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_lines(&common::text(&ran.stdout), "native");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Three blocks (they are pure container code, one seed each: `@sim(once)`) run under the scheduler: a reach for the clock or a fault would be
/// refused; the other blocks would add time only.
#[test]
fn the_laws_hold_under_the_seeded_scheduler() {
    let dir = package("std-props-sim");
    let o = common::siq_in(&dir, &["test", "--sim", "--sim-allow", "env", "src/props.sq", "--filter", "Opt and Res", "--filter", "small key range", "--filter", "Buf and Bytes", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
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
fn the_digests_are_the_same_on_wasm() {
    let dir = package("std-props-wasm");
    let module = dir.join("run.wasm");
    let o = common::siq_in(&dir, &["build", "src/props.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_lines(&common::text(&ran.stdout), "wasm");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// (case number of `src/traps.sq`, the message the call traps with).
const TRAPS: &[(u32, &str)] = &[
    (1, "index 100 out of bounds for length 3"),
    (2, "index 100 out of bounds for length 3"),
    (3, "index 100 out of bounds for length 3"),
    (4, "index 100 out of bounds for length 3"),
    (5, "index -1 out of bounds for length 3"),
    (6, "called `unwrap` on `none`"),
    (7, "needed a value"),
    (8, "called `unwrap` on an error: boom"),
    (9, "called `unwrap_err` on an ok value"),
    (10, "bad buffer length"),
    (11, "index 100 out of bounds for length 4"),
    (12, "index 100 out of bounds for length 4"),
    (13, "slice 3..5 out of bounds for length 4"),
    (14, "slice 2..100 out of bounds for length 4"),
    (15, "index 100 out of bounds for length 3"),
    (16, "slice 1..100 out of bounds for length 3"),
    (17, "byte range 0..1 is not within a text of 2 bytes at character boundaries"),
    (18, "key not found in map"),
    (19, "requires #1 of `pow` failed"),
    (20, "division by zero"),
    (21, "integer overflow: does not fit in U8"),
    (22, "dot: the lists have different lengths (2 and 1)"),
    (23, "integer overflow: does not fit in Int"),
    (24, "slice 0..100 out of bounds for length 3"),
    (25, "deque index 100 out of range 0..3"),
    (26, "integer overflow: does not fit in Int"),
    (27, "requires #1 of `radix` failed"),
    (28, "requires #1 of `parse_radix` failed"),
];

fn first_error(stderr: &str) -> String {
    stderr.lines().find(|l| l.starts_with("error: ")).map_or(String::new(), |l| l["error: ".len()..].to_string())
}

#[test]
fn the_documented_traps_end_the_program_with_the_same_message_on_both() {
    let dir = package("std-props-traps");
    let none = common::siq_in(&dir, &["run", "src/traps.sq", "0"]);
    assert_eq!((none.status, none.stdout.as_str()), (0, "no trap\n"));
    let native = cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))));
    let exe = dir.join(if cfg!(windows) { "traps.exe" } else { "traps" });
    if native {
        let o = common::siq_in(&dir, &["build", "src/traps.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
    }
    for (n, want) in TRAPS {
        let arg = n.to_string();
        let i = common::siq_in(&dir, &["run", "src/traps.sq", &arg]);
        assert_eq!((i.status, first_error(&i.stderr).as_str()), (101, *want), "case {n} on the interpreter: {}", i.stderr);
        if native {
            let r = common::output_within(Command::new(&exe).arg(&arg)).unwrap();
            let stderr = common::text(&r.stderr);
            assert_eq!((r.status.code(), first_error(&stderr).as_str()), (Some(101), *want), "case {n} natively: {stderr}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
