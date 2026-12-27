//! `par_map`, `par_filter` and `par_reduce` read their parts of the list in place, without a copy of the slice (9.321). The cut (`par_chunk`) and the
//! order in which the parts meet are the ones of 9.37, so every result has the bits it had before: `par_parts/cut.out` was made by the library that
//! copied the slices (a compiler of the commit before), and the program prints, for lists of 0 to 250,000 floats around the edges of the cut, the bits of
//! a sum, a maximum, a mapped list and a filtered list. The interpreter and native code on 1, 2, 3, 7 and 24 threads must print exactly those lines.
//!
//! On one thread there are no parts: `par_map` is the loop of `map`, and with threads short parts share a list. `order.sq` holds the order of the calls
//! (recorded from the library that made a list for each part) and calls cancelled where an element waits, `meet.sq` elements that wait for one another.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("par_parts/cut.sq");
const WANT: &str = include_str!("par_parts/cut.out");
const ORDER: &str = include_str!("par_parts/order.sq");
const ORDER_WANT: &str = include_str!("par_parts/order.out");
const MEET: &str = include_str!("par_parts/meet.sq");
const ALLOCS: &str = include_str!("par_parts/allocs.sq");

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

#[test]
fn the_interpreter_calls_the_closure_in_the_recorded_order() {
    for flags in [vec![], vec!["--no-opt"]] {
        let (out, trap) = common::interp_full(&lf(ORDER), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap), (lf(ORDER_WANT), None), "{flags:?}");
    }
}

/// On one thread the order is the interpreter's. With threads it is not fixed (the first two lines are left out), and a thread that is cancelled
/// inside a part releases the list it gathers its results in.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_calls_in_that_order_on_one_thread_and_a_cancelled_part_leaks_nothing() {
    for (tag, flags) in [("opt", vec!["--check-leaks"]), ("noopt", vec!["--no-opt", "--check-leaks"])] {
        let exe = common::build_exe(&format!("order_{tag}"), &lf(ORDER), &flags).expect("it builds");
        for threads in ["1", "2", "4", "24"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
            assert_eq!(out.status.code(), Some(0), "{tag}, {threads} threads: {}", String::from_utf8_lossy(&out.stderr));
            let skip = if threads == "1" { 0 } else { 2 };
            let (got, want) = (lf(&String::from_utf8_lossy(&out.stdout)), lf(ORDER_WANT));
            assert_eq!(got.lines().skip(skip).collect::<Vec<_>>(), want.lines().skip(skip).collect::<Vec<_>>(), "{tag}, {threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// Elements that wait for one another run at once where there are as many threads: an element is a part of its own up to 1024 of them, and the
/// call does not turn into a loop on one thread because its elements look cheap (nothing in the type of the closure says that they wait).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn elements_that_wait_for_one_another_all_run() {
    let exe = common::build_exe("meet", &lf(MEET), &["--check-leaks"]).expect("it builds");
    for threads in ["4", "8"] {
        let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
        assert_eq!(out.status.code(), Some(0), "{threads} threads: {}", String::from_utf8_lossy(&out.stderr));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), "[10, 20, 30, 40]\n[3, 4]\n", "{threads} threads");
    }
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
}

/// The number after `allocations: ` in the report of `siq profile --allocs`.
fn allocations(report: &str) -> u64 {
    let at = report.find("allocations: ").unwrap_or_else(|| panic!("no allocation count in\n{report}")) + "allocations: ".len();
    report[at..].split(|c: char| !c.is_ascii_digit()).next().unwrap().parse().unwrap()
}

/// On one thread a call allocates a few objects, not two for each element: a round is four calls over 1,000 elements (about 7,000 objects before).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_call_on_one_thread_does_not_allocate_for_each_element() {
    let dir = common::program("allocs.sq", &lf(ALLOCS));
    let count = |rounds: &str| {
        let o = common::siq_in_env(&dir, &["profile", "--allocs", "allocs.sq", rounds], "SIQ_THREADS", std::ffi::OsStr::new("1"));
        assert_eq!(o.status, 0, "{}\n{}", o.stdout, o.stderr);
        allocations(&o.stdout)
    };
    let (few, many) = (count("1000"), count("11000"));
    let round = (many - few) / 10_000;
    eprintln!("allocations of a round of four calls over 1,000 elements: {round}");
    assert!(round <= 80, "{round} allocations a round");
    let _ = std::fs::remove_dir_all(&dir);
}
