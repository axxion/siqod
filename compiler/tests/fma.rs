//! `F32.fma` (7.15d): the fused multiply-add of single floats, one rounding, the same bits on every target. `lib/fma32.sq`
//! runs generated inputs (zeros, infinities, NaNs, subnormals, the whole exponent range, and a `c` that nearly cancels the
//! product) and prints a digest of the result bits after every 100000; `fma32/oracle.py` computes the digests with exact
//! rationals (Python `fractions`, no float arithmetic), and `fma32/expected_fma32.txt` holds its ten lines for a million inputs.

mod common;

fn source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/lib/fma32.sq")).unwrap().replace("\r\n", "\n")
}

fn expected() -> Vec<String> {
    std::fs::read_to_string(common::root().join("compiler/tests/fma32/expected_fma32.txt")).unwrap().lines().map(String::from).collect()
}

#[test]
fn the_first_hundred_thousand_agree_with_the_exact_oracle_on_the_interpreter() {
    let out = common::interp(&source()).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(out.lines().collect::<Vec<_>>(), vec![expected()[0].as_str()]);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_million_inputs_agree_with_the_exact_oracle_in_native_code() {
    let src = source().replace("const BATCHES = 1", "const BATCHES = 10");
    let path = common::build_exe("fma32-million", &src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert_eq!(out.lines().map(String::from).collect::<Vec<_>>(), expected());
}
