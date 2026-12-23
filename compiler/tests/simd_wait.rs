//! 6.3b4b: a SIMD vector that is alive while a call that may wait runs, one passed to such a function and
//! one returned by it, natively as on the interpreter (`simd_wait/main.sq`).

mod common;

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/simd_wait/main.sq")).unwrap()
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/simd_wait/main.out")).unwrap().replace("\r\n", "\n")
}

#[test]
fn on_the_interpreter() {
    let out = common::interp(&source()).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out.replace("\r\n", "\n"), expected());
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn in_native_code_optimized_and_not() {
    for (name, flags) in [("simd-wait", vec!["--check-leaks"]), ("simd-wait-noopt", vec!["--no-opt", "--check-leaks"])] {
        let path = common::build_exe(name, &source(), &flags).unwrap_or_else(|e| panic!("{e}"));
        let o = common::run_exe(&path, &[]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        assert_eq!(o.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), expected(), "{name}");
    }
}
