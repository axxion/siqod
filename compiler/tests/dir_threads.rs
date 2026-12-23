//! Directory listings from eight threads at once: each sees the names of its own directory only, on the interpreter and natively with one and with four threads. The macOS
//! runtime read directories through one stream kept in its data, so two listings at once mixed their entries and closed the stream twice (an abort of the process, found as a
//! crash of `siq test --native --jobs 4` there); `getdents64` there reads at the descriptor's own position now.

mod common;

const SRC: &str = include_str!("lib/dir_threads.sq");
const WANT: &str = "nested 8 directories, 1200 names\nmixed up [0, 0, 0, 0, 0, 0, 0, 0]\n";

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

#[test]
fn listings_on_the_interpreter_do_not_mix() {
    let got = common::interp_named("dir_threads.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), WANT);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn listings_natively_do_not_mix_whatever_the_number_of_threads() {
    let exe = common::build_exe("dir_threads", &lf(SRC), &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    for threads in ["1", "4", "8"] {
        for _ in 0..5 {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", threads.as_ref())]);
            assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "threads={threads}");
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), WANT, "threads={threads}");
        }
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}
