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

/// Places beside each other in one variable: a field and an element, a receiver and an argument, three places, a part of a tuple; a copy of the variable keeps its value.
#[test]
fn mut_places_beside_each_other_all_keep_their_change() {
    let src = r#"struct P {
    xs: List[List[Int]]
    n: Int
    l: List[Int]
}
impl P {
    fn eat(mut self, mut o: List[Int]) {
        self.l.push(o.len())
        o.push(self.n)
    }
}
struct W {
    p: P
    ps: List[P]
    m: Map[Str, List[List[Int]]]
    t: (List[List[Int]], P)
}
fn li(mut a: List[Int], mut b: Int) {
    a.push(b)
    b += a.len()
}
fn il(mut b: Int, mut a: List[Int]) {
    a.push(b)
    b += a.len()
}
fn ii(mut a: Int, mut b: Int) {
    a += 1
    b += 100
}
fn three(mut a: List[Int], mut b: List[Int], mut c: List[Int]) {
    a.push(1)
    b.push(a.len())
    c.push(b.len())
}
fn mk(k: Int) -> P {
    P { xs: [[k], [k + 1]], n: k, l: [k] }
}
fn main() {
    var w = W { p: mk(1), ps: [mk(10), mk(20)], m: Map.new(), t: ([[7], [8]], mk(30)) }
    w.m["a"] = [[1], [2]]
    let keep = w
    li(mut w.p.xs[0], mut w.p.n)
    il(mut w.p.n, mut w.p.l)
    print("{w.p.xs} {w.p.n} {w.p.l}")
    ii(mut w.t.1.n, mut w.t.1.xs[0][0])
    ii(mut w.p.n, mut w.p.xs[1][0])
    print("{w.t.1.n} {w.t.1.xs} {w.p.n} {w.p.xs}")
    three(mut w.ps[0].l, mut w.ps[1].xs[0], mut w.m["a"][1])
    three(mut w.t.0[1], mut w.t.1.l, mut w.t.0[0])
    print("{w.ps[0].l} {w.ps[1].xs} {w.m["a"]} {w.t.0} {w.t.1.l}")
    w.ps[0].eat(mut w.ps[1].l)
    w.p.eat(mut w.t.1.xs[1])
    w.ps[w.t.0.len() - 2].eat(mut w.t.1.l)
    print("{w.ps[0].l} {w.ps[1].l} {w.p.l} {w.t.1.xs} {w.t.1.l}")
    print("{keep.p.xs} {keep.p.n} {keep.ps[0].l} {keep.m["a"]} {keep.t.0} {keep.t.1.n}")
}
"#;
    let want = "[[1, 1], [2]] 5 [1, 3]\n31 [[130], [31]] 6 [[1, 1], [102]]\n[10, 1] [[20, 2], [21]] [[1], [2, 2]] [[7, 2], [8, 1]] [30, 2]\n[10, 1, 1, 2] [20, 10] [1, 3, 1] [[130], [31, 6]] [30, 2, 10]\n[[1], [2]] 1 [10] [[1], [2]] [[7], [8]] 30\n";
    assert_eq!(common::interp(src).unwrap(), want, "interpreter");
    for flags in [&["--check-leaks"][..], &["--check-leaks", "--no-opt"][..]] {
        let exe = common::build_exe("pm_beside", src, flags).unwrap();
        let o = common::run_exe(&exe, &[]);
        assert!(o.status.success(), "{flags:?}: {}", common::text(&o.stderr));
        assert_eq!(common::text(&o.stdout), want, "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
