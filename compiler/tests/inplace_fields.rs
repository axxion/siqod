//! A field written through a place that has an owner of its own (`c.cur[i].f = v` and `s.a.b = x` through a `mut` struct, a list that is a field of one, a struct
//! inside a struct) is stored where it is when nothing else holds the value, and on a copy when something does (9.798). `tests/lib/inplace_fields.sq` writes every kind
//! of place while a second name holds the value or the whole context; `tests/lib/inplace_fields.out` was recorded by the compiler before the change. The lines are the same on
//! the interpreter (with and without the optimizer, and with `--always-copy`) and natively (with the leak check and without the optimizer). A benchmark counts the allocations
//! of the writes.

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

const SRC: &str = include_str!("lib/inplace_fields.sq");
const WANT: &str = include_str!("lib/inplace_fields.out");
const TRAP: &str = include_str!("lib/inplace_fields_trap.sq");
const BENCH: &str = include_str!("lib/inplace_fields_bench.sq");

#[test]
fn the_writes_answer_alike_on_the_interpreter() {
    for flags in [vec![], vec!["--no-opt"], vec!["--always-copy"]] {
        let got = common::interp_named("inplace_fields.sq", &lf(SRC), &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), lf(WANT), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_writes_answer_alike_natively() {
    for flags in [vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("inplace_fields", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[test]
fn the_writes_answer_alike_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("inplace_fields.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("inplace-fields-wasm");
    let path = dir.join("inplace_fields.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_write_out_of_range_traps_with_the_message_of_the_index() {
    let want = "index 2 out of bounds for length 2";
    let interp = common::interp_named("inplace_fields_trap.sq", &lf(TRAP), &[], &[]).expect_err("a trap");
    assert!(interp.contains(want), "{interp}");
    let exe = common::build_exe("inplace_fields_trap", &lf(TRAP), &[]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_ne!(out.status.code(), Some(0));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), "5\n");
    assert!(String::from_utf8_lossy(&out.stderr).contains(want), "{}", String::from_utf8_lossy(&out.stderr));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// The allocations of each bench, by name, from `siq bench --json`.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
fn allocs(json: &str) -> Vec<(String, f64)> {
    let mut out = vec![];
    for part in json.split("{\"name\":\"").skip(1) {
        let name = part.split('"').next().unwrap().to_string();
        let at = part.find("\"allocs_per_op\":").unwrap_or_else(|| panic!("{part}")) + "\"allocs_per_op\":".len();
        out.push((name, part[at..].split(',').next().unwrap().parse().unwrap()));
    }
    out
}

/// A thousand writes of a field made a thousand copies of the element (or of the struct that holds it); now they make none.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_writes_allocate_nothing() {
    let dir = common::program("inplace_fields_bench.sq", &lf(BENCH));
    let o = common::siq_in(&dir, &["bench", "inplace_fields_bench.sq", "--json"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let all = allocs(&o.stdout);
    assert_eq!(all.len(), 8, "{all:?}");
    let base = all.iter().find(|a| a.0 == "setup").unwrap().1;
    for (name, n) in &all {
        assert!(n - base < 10.0, "{name}: {n} allocations where the setup alone makes {base} (a thousand copies is +1000)");
    }
}
