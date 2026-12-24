//! `checked_add` and `checked_sub` of every integer type: `none` exactly where `+` and `-` would trap, the same on the
//! interpreter (optimized or not) and natively (optimized or not, with the leak check). The program is `tests/lib/checked_add.sq`:
//! both sides of each limit of each type, and a `!nopanic` function that uses them.

mod common;

const SRC: &str = include_str!("lib/checked_add.sq");
const WANT: &str = include_str!("lib/checked_add.out");

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

#[test]
fn checked_add_and_sub_agree_on_the_interpreter_and_natively() {
    let (src, want) = (lf(SRC), lf(WANT));
    for flags in [vec![], vec!["--no-opt"]] {
        let got = common::interp_named("checked_add.sq", &src, &[], &flags).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
        assert_eq!(lf(&got), want, "interpreter {flags:?}");
    }
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    for flags in [vec!["--check-leaks", "--verify"], vec!["--no-opt", "--check-leaks"]] {
        let exe = common::build_exe("checked_add", &src, &flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), want, "native {flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
