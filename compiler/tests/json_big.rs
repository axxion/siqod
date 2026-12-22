//! 6.6a1: the JSON form of `bigint.Big` and `decimal.Dec` (`json_big/main.sq`), natively as on the interpreter.

mod common;

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/json_big/main.sq")).unwrap()
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/json_big/main.out")).unwrap().replace("\r\n", "\n")
}

#[test]
fn on_the_interpreter() {
    let out = common::interp(&source()).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out.replace("\r\n", "\n"), expected());
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn in_native_code_optimized_and_not() {
    for (name, flags) in [("json-big", vec!["--check-leaks"]), ("json-big-noopt", vec!["--no-opt", "--check-leaks"])] {
        let path = common::build_exe(name, &source(), &flags).unwrap_or_else(|e| panic!("{e}"));
        let o = common::run_exe(&path, &[]);
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
        assert_eq!(o.status.code(), Some(0), "{name}: {}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n"), expected(), "{name}");
    }
}
