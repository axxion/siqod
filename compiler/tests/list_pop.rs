//! `List.remove` (what `pop`, `remove` and `clear` come to) gives its element and its list back in registers when the pair is only taken apart (item 9.695): no pair object is built
//! for each call. `tests/lib/list_pop.sq` takes elements of every kind (scalars, texts, lists, structs, tuples, floats, shared lists, dropped results) and the lines, recorded from the
//! compiler before the change, are the same on the interpreter, natively (with the leak check) and on `wasm`; a benchmark counts the allocations of a loop of pushes and pops.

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

const SRC: &str = include_str!("lib/list_pop.sq");
const WANT: &str = include_str!("lib/list_pop.out");

#[test]
fn the_same_lines_on_the_interpreter() {
    let got = common::interp_named("list_pop.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_same_lines_natively() {
    let exe = common::build_exe("list_pop", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""));
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT));
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

#[test]
fn the_same_lines_on_wasm() {
    let Some(cmd) = wasm_runtime() else { return };
    let bytes = common::build_target("list_pop.sq", &lf(SRC), "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
    let dir = common::scratch("list-pop-wasm");
    let path = dir.join("list_pop.wasm");
    std::fs::write(&path, &bytes).unwrap();
    let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "wasm: {}", String::from_utf8_lossy(&out.stderr));
}

/// A thousand pushes and pops of integers made a thousand pairs (one allocation of 64 bytes each); now they make none.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_pop_allocates_nothing() {
    let src = "fn run(n: Int) -> Opt[Int] {\n    var st: List[Int] = []\n    var s = 0\n    for i in 0..n {\n        st.push(i)\n        s += st.pop()?\n    }\n    some(s)\n}\nbench \"pop\" {\n    bench.black_box(run(bench.black_box(1000)))\n}\n";
    let dir = common::program("list_pop_bench.sq", src);
    let o = common::siq_in(&dir, &["bench", "list_pop_bench.sq", "--json"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let at = o.stdout.find("\"allocs_per_op\":").unwrap_or_else(|| panic!("{}", o.stdout)) + "\"allocs_per_op\":".len();
    let n: f64 = o.stdout[at..].split(',').next().unwrap().parse().unwrap();
    assert!(n < 10.0, "{n} allocations for a thousand pops (1002 with a pair object each)");
}
