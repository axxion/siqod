//! 7.9b2: a function with two `mut` parameters and no result returns `((), a, b)` as the pair `(a, b)` in two registers (`codegen.sq`: `pair_lead`).
//! The programs below call such functions in every shape; the native executable (with the leak check, on 1, 2 and 8 threads) prints what the interpreter
//! prints. The other targets (wasm, linux-arm64, linux-riscv64) run `tests/opt/pair_mut.sq` in their own suites.

#![cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]

mod common;

use std::path::Path;

fn source(rel: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests").join(rel)).unwrap()
}

fn same_everywhere(rel: &str, threads: &[&str]) {
    let src = source(rel);
    let want = common::interp(&src).unwrap_or_else(|e| panic!("{rel}: the interpreter: {e}"));
    assert!(!want.is_empty(), "{rel}: no output");
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"][..]] {
        let exe = match common::build_exe("pm", &src, flags) {
            Ok(e) => e,
            Err(e) if flags.contains(&"--no-opt") && e.contains("--no-opt") => continue,
            Err(e) => panic!("{rel} {flags:?}: {e}"),
        };
        for t in threads {
            let o = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(t))]);
            assert!(o.status.success(), "{rel} {flags:?} on {t} threads: {}", common::text(&o.stderr));
            assert_eq!(common::text(&o.stdout), want, "{rel} {flags:?} on {t} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

#[test]
fn two_mut_functions_print_what_the_interpreter_prints() {
    same_everywhere("opt/pair_mut.sq", &["1"]);
}

#[test]
fn two_mut_functions_in_the_parts_of_par_map_on_1_2_and_8_threads() {
    same_everywhere("threads/pair_mut_par.sq", &["1", "2", "8"]);
}

#[test]
fn a_last_expression_with_a_value_gives_back_unit_as_the_first_part() {
    same_everywhere("opt/pair_mut_tail.sq", &["1"]);
}

#[test]
fn two_mut_places_under_same_root_preserve_containers_and_updates() {
    let src = r#"struct S {
    xs: List[List[Int]]
}
struct M {
    m: Map[Int, List[Int]]
}
fn add_both(mut x: List[Int], mut y: List[Int]) {
    x.push(1)
    y.push(2)
}
fn main() {
    var w = S { xs: [[3], [4]] }
    add_both(mut w.xs[0], mut w.xs[1])
    print("list {w.xs}")

    var mm = M { m: Map.new() }
    mm.m[0] = [10]
    mm.m[1] = [20]
    add_both(mut mm.m[0], mut mm.m[1])
    print("map {mm.m[0]} {mm.m[1]}")

    var deep = [[[5], [6]], [[7]]]
    add_both(mut deep[0][0], mut deep[0][1])
    print("deep {deep}")

    var tup = ([[8], [9]], 0)
    add_both(mut tup.0[0], mut tup.0[1])
    print("tup {tup.0}")
}
"#;
    let want = "list [[3, 1], [4, 2]]\nmap [10, 1] [20, 2]\ndeep [[[5, 1], [6, 2]], [[7]]]\ntup [[8, 1], [9, 2]]\n";
    assert_eq!(common::interp(src).unwrap(), want, "interpreter");
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"][..]] {
        let exe = common::build_exe("pm_same_root", src, flags).unwrap();
        let o = common::run_exe(&exe, &[]);
        assert!(o.status.success(), "{flags:?}: {}", common::text(&o.stderr));
        assert_eq!(common::text(&o.stdout), want, "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
