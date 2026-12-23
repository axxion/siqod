//! 6.6a1: the JSON form of `bigint.Big` and `decimal.Dec` (`json_big/main.sq`), natively as on the interpreter.

mod common;

/// The programs: the forms themselves, and the codec reached only through `std.toml`, `std.template` and `std.save`.
const PROGRAMS: [&str; 2] = ["main", "indirect"];

fn source(name: &str) -> String {
    std::fs::read_to_string(common::root().join(format!("compiler/tests/json_big/{name}.sq"))).unwrap()
}

fn expected(name: &str) -> String {
    std::fs::read_to_string(common::root().join(format!("compiler/tests/json_big/{name}.out"))).unwrap().replace("\r\n", "\n")
}

#[test]
fn on_the_interpreter() {
    for p in PROGRAMS {
        let out = common::interp(&source(p)).unwrap_or_else(|e| panic!("{p}: the interpreter trapped: {e}"));
        assert_eq!(out.replace("\r\n", "\n"), expected(p), "{p}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn in_native_code_optimized_and_not() {
    for p in PROGRAMS {
        for (name, flags) in [(format!("json-big-{p}"), vec!["--check-leaks"]), (format!("json-big-{p}-noopt"), vec!["--no-opt", "--check-leaks"])] {
            let path = common::build_exe(&name, &source(p), &flags).unwrap_or_else(|e| panic!("{e}"));
            let o = common::run_exe(&path, &[]);
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
            assert_eq!(o.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&o.stderr));
            assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), expected(p), "{name}");
        }
    }
}

/// `main` on wasm, run when node is there (`indirect` uses files, which wasm has not).
#[test]
fn on_wasm() {
    let path = common::build_exe("json-big-wasm", &source("main"), &["--target", "wasm", "--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    match std::process::Command::new("node").arg("--no-warnings").arg(common::root().join("compiler/tests/wasm_node.mjs")).arg(&path).output() {
        Err(_) => eprintln!("skipped: no node"),
        Ok(o) => {
            assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
            assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), expected("main"));
        }
    }
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}
