//! 9.321: a closure made with a known closure as a capture, which only calls it, gets a copy with the captures of that closure in its place
//! (`opt.sq`, `flatten_closure`): the thread of `par_reduce` calls the closure of the reduction directly, not through four pointers. What it
//! must not change is what the program does: `closure_caps/shapes.sq` (the thread of a scope that folds with a closure of the caller, with one
//! more closure in between, the same closure in two threads, a closure that is kept as well as called, `par_map`, `par_filter`, `par_reduce`)
//! prints the lines of `shapes.out` (made by the interpreter without the optimizer) on the interpreter with and without the optimizer and as native
//! code with and without it, on 1, 2 and 4 threads; `closure_caps/trap.sq` ends with the same status and first error line everywhere.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SHAPES: &str = include_str!("closure_caps/shapes.sq");
const WANT: &str = include_str!("closure_caps/shapes.out");
const TRAP: &str = include_str!("closure_caps/trap.sq");
const WAITS: &str = include_str!("closure_caps/waits.sq");
const WAITS_WANT: &str = include_str!("closure_caps/waits.out");

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for flags in [vec![], vec!["--no-opt"]] {
        let (out, trap) = common::interp_full(&lf(SHAPES), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap), (lf(WANT), None), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn native_code_prints_them_on_every_number_of_threads() {
    for (tag, flags) in [("opt", vec!["--check-leaks"]), ("noopt", vec!["--no-opt", "--check-leaks"])] {
        let exe = common::build_exe(&format!("shapes_{tag}"), &lf(SHAPES), &flags).expect("it builds");
        for threads in ["1", "2", "4"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
            assert_eq!(out.status.code(), Some(0), "{tag}, {threads} threads: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{tag}, {threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

fn first_error(stderr: &str) -> String {
    stderr.lines().find(|l| l.starts_with("error")).unwrap_or("").to_string()
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_trap_in_the_closure_ends_the_program_the_same_way() {
    let mut seen: Vec<(String, i32, String, String)> = vec![];
    for flags in [vec![], vec!["--no-opt"]] {
        let dir = common::program("t.sq", &lf(TRAP));
        let mut args = vec!["run", "t.sq"];
        args.extend_from_slice(&flags);
        let o = common::siq_in(&dir, &args);
        seen.push((format!("interp {flags:?}"), o.status, first_error(&o.stderr), lf(&o.stdout)));
        let _ = std::fs::remove_dir_all(&dir);
    }
    for (tag, flags) in [("opt", vec![]), ("noopt", vec!["--no-opt"])] {
        let exe = common::build_exe(&format!("trap_{tag}"), &lf(TRAP), &flags).expect("it builds");
        for threads in ["1", "4"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
            seen.push((
                format!("native {tag} {threads}"),
                out.status.code().unwrap_or(-1),
                first_error(&String::from_utf8_lossy(&out.stderr)),
                lf(&String::from_utf8_lossy(&out.stdout)),
            ));
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    let first = seen[0].clone();
    assert_eq!(first.1, 101, "{first:?}");
    assert_eq!(first.2, "error: division by zero", "{first:?}");
    assert!(first.3.starts_with("start\nfold "), "{first:?}");
    for s in &seen {
        assert_eq!((s.1, &s.2, &s.3), (first.1, &first.2, &first.3), "{} differs from {}", s.0, first.0);
    }
}

/// A closure that waits, with an `own` or `mut` parameter: its frame takes over what the caller hands it (`coro.sq`, `start_fn`). It took a copy and
/// kept the caller's reference for ever, so without the optimizer (which calls most closures directly) every such call leaked its argument.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn a_waiting_closure_releases_what_it_is_handed() {
    for flags in [vec![], vec!["--no-opt"]] {
        let (out, trap) = common::interp_full(&lf(WAITS), &flags).expect("it compiles");
        assert_eq!((lf(&out), trap), (lf(WAITS_WANT), None), "{flags:?}");
    }
    for (tag, flags) in [("opt", vec!["--check-leaks"]), ("noopt", vec!["--no-opt", "--check-leaks"])] {
        let exe = common::build_exe(&format!("waits_{tag}"), &lf(WAITS), &flags).expect("it builds");
        for threads in ["1", "4"] {
            let out = common::run_exe_env(&exe, &[], &[("SIQ_THREADS", std::ffi::OsStr::new(threads))]);
            assert_eq!(out.status.code(), Some(0), "{tag}, {threads} threads: {}", String::from_utf8_lossy(&out.stderr));
            assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WAITS_WANT), "{tag}, {threads} threads");
        }
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}
