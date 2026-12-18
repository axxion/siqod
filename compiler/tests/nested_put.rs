//! `xs[i][k] = y` on a list of lists of scalars (`opt.nested_sets`, `List.put2`): in place when the list and the row are unique and a copy of what is shared otherwise, with
//! the two bounds tests of `index` and `List.set` in their order. `tests/lib/nested_put.out` was recorded by the compiler before the change. The lines are the same on the
//! interpreter (with and without the optimizer, and with `--always-copy`) and natively (with the leak check and without the optimizer).

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("lib/nested_put.sq");
const WANT: &str = include_str!("lib/nested_put.out");
const TRAP_I: &str = include_str!("lib/nested_put_trap_i.sq");
const TRAP_K: &str = include_str!("lib/nested_put_trap_k.sq");
const TRAP_LOOP: &str = include_str!("lib/nested_put_trap_loop.sq");
const TRAP_UNROLLED: &str = include_str!("lib/nested_put_trap_unrolled.sq");
const TRAP_ROW: &str = include_str!("lib/nested_put_trap_row.sq");
const TRAP_READ: &str = include_str!("lib/nested_put_trap_read.sq");
const TRAP_CONST: &str = include_str!("lib/nested_put_trap_const.sq");
const TRAP_REM: &str = include_str!("lib/nested_put_trap_rem.sq");

#[test]
fn the_nested_stores_answer_alike_on_the_interpreter() {
    let got = common::interp_named("nested_put.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_nested_stores_answer_alike_natively() {
    for flags in [vec!["--check-leaks"], vec!["--no-opt"]] {
        let exe = common::build_exe("nested_put", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn a_nested_store_out_of_range_traps_with_the_message_of_the_index_that_is_out() {
    for (name, src, want) in [("nested_put_trap_i", TRAP_I, "index 5 out of bounds for length 2"), ("nested_put_trap_k", TRAP_K, "index 7 out of bounds for length 2"),
        ("nested_put_trap_loop", TRAP_LOOP, "index 14 out of bounds for length 14"),
        ("nested_put_trap_unrolled", TRAP_UNROLLED, "index 8 out of bounds for length 8"),
        ("nested_put_trap_row", TRAP_ROW, "index -1 out of bounds for length 2"),
        ("nested_put_trap_read", TRAP_READ, "index 2 out of bounds for length 2"),
        ("nested_put_trap_const", TRAP_CONST, "index 3 out of bounds for length 3"),
        ("nested_put_trap_rem", TRAP_REM, "index 3 out of bounds for length 3"),
    ] {
        let interp = common::interp_named(&format!("{name}.sq"), &lf(src), &[], &[]).expect_err("a trap");
        assert!(interp.contains(want), "{name}: {interp}");
        let exe = common::build_exe(name, &lf(src), &[]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_ne!(out.status.code(), Some(0), "{name}");
        assert!(String::from_utf8_lossy(&out.stderr).contains(want), "{name}: {}", String::from_utf8_lossy(&out.stderr));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
