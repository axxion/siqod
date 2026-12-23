//! `par_map`, `par_filter` and `par_reduce` read their parts of the list in place, without a copy of the slice (9.321). The cut (`par_chunk`) and the
//! order in which the parts meet are the ones of 9.37, so every result has the bits it had before: `par_parts/cut.out` was made by the library that
//! copied the slices (a compiler of the commit before), and the program prints, for lists of 0 to 250,000 floats around the edges of the cut, the bits of
//! a sum, a maximum, a mapped list and a filtered list. The interpreter and native code on 1, 2, 3, 7 and 24 threads must print exactly those lines.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("par_parts/cut.sq");
const WANT: &str = include_str!("par_parts/cut.out");

#[test]
fn the_interpreter_prints_the_recorded_bits() {
    for flags in [vec![], vec!["--no-opt"]] {
        let (out, trap) = common::interp_full(&lf(SRC), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap), (lf(WANT), None), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_the_recorded_bits_on_every_number_of_threads() {
    let exe = common::build_exe("cut", &lf(SRC), &["--check-leaks"]).expect("it builds");
    for threads in ["1", "2", "3", "7", "24"] {
        let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
        assert_eq!(out.status.code(), Some(0), "{threads} threads: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{threads} threads");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
