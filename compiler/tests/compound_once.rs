//! A compound assignment (`xs[f()] += g()`, `g[f()][h()] -= 1`, `m[k()] *= 2`, `b.rows[i()].tags[j()] %= 3`) and a plain assignment
//! evaluate each part of their place once, left to right, before the right-hand side. The program in `tests/lib` runs a table of
//! shapes of place and operators and prints each call it makes; it must print its `.out` on every backend.

mod common;

use std::path::Path;
use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("
", "
")
}

/// The command that runs a wasm module (the module's path follows it), if there is one.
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

const PROGRAMS: &[(&str, &str, &str)] = &[("compound_once", include_str!("lib/compound_once.sq"), include_str!("lib/compound_once.out"))];

/// Every program prints its recorded output on the interpreter (optimized or not), natively (optimized or not, with the
/// leak check and the SIR verifier, on 1, 2 and 8 threads) and on wasm.
#[test]
fn a_compound_assignment_evaluates_its_place_once_on_every_backend() {
    let wasm = wasm_runtime();
    for (name, src, want) in PROGRAMS {
        let (src, want) = (lf(src), lf(want));
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &[]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter");
        let got = common::interp_named(&format!("{name}.sq"), &src, &[], &["--no-opt"]).unwrap_or_else(|e| panic!("{name}: the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "{name}: interpreter --no-opt");
        #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
        for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
            let exe = common::build_exe(name, &src, &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
            for threads in ["1", "2", "8"] {
                let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
                assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{name} {flags:?} threads={threads}");
                assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name} {flags:?} threads={threads}");
            }
            let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        }
        if let Some(cmd) = &wasm {
            let bytes = common::build_target(&format!("{name}.sq"), &src, "wasm", true).expect("it has a main").unwrap_or_else(|e| panic!("{name}: {e:?}"));
            let dir = common::scratch(&format!("compound-{name}-wasm"));
            let path = dir.join(format!("{name}.wasm"));
            std::fs::write(&path, &bytes).unwrap();
            let out = Command::new(&cmd[0]).args(&cmd[1..]).arg(&path).output().unwrap();
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "{name}: wasm: {}", String::from_utf8_lossy(&out.stderr));
        }
    }
}
