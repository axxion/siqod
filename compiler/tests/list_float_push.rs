//! `xs.push(x)` of a float is stored in line when the list has one owner and room, and its out-of-line path keeps every register (8.6b):
//! the same output as the interpreter (`tests/lib/list_float_push.out`) natively (with the register allocation checker and the leak
//! check), in wasm, and with the integers and floats of a loop live across every growth.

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

const SRC: &str = include_str!("lib/list_float_push.sq");
const WANT: &str = include_str!("lib/list_float_push.out");

#[test]
fn pushing_floats_gives_the_interpreters_answers_on_every_backend() {
    let (src, want) = (lf(SRC), lf(WANT));
    let got = common::interp_named("list_float_push.sq", &src, &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), want, "interpreter");
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks", "--verify", "--verify-regs"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("list_float_push", &src, &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    // The other backends of the same code generator: the checker reads their registers too.
    for target in ["linux-arm64", "linux-riscv64"] {
        common::build_target_with("list_float_push.sq", &src, target, &["--verify-regs"])
            .expect("it has a main")
            .unwrap_or_else(|e| panic!("{target}: {e:?}"));
    }
    if let Some(cmd) = wasm_runtime() {
        let bytes = common::build_target("list_float_push.sq", &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{e:?}"));
        let dir = common::scratch("list-float-push-wasm");
        let path = dir.join("list_float_push.wasm");
        std::fs::write(&path, &bytes).unwrap();
        let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "wasm: {}", String::from_utf8_lossy(&out.stderr));
    }
}
