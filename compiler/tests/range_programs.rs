//! Programs aimed at what the native code generator leaves out or merges (`selfhost/src/ranges.sq`, `opt_sum.sq`, `same_calls` and the rounding of `opt.sq`): each file of
//! `lib/range_programs/` prints what the interpreter without the optimizer recorded, natively with and without the optimizer and with `--flat-lists`; and a short run of
//! the generator of such programs (`fuzz/ranges.py`).

mod common;

use std::path::Path;
use std::process::Command;

/// (Name, whether its traps are contained: a build for x86-64 Windows and Linux alone.)
const PROGRAMS: &[(&str, bool)] = &[
    ("compare_edges_0", true),
    ("compare_edges_1", true),
    ("compare_edges_2", true),
    ("compare_edges_3", true),
    ("division_forms", false),
    ("equal_calls", true),
    ("equal_calls_merged", true),
    ("index_of_a_changed_list", true),
    ("rounding_bits", false),
    ("sum_two_targets", false),
    ("sum_two_targets_forms", false),
    ("sum_two_targets_loop", false),
    ("trait_library_names", false),
    ("trait_list_methods", false),
    ("trait_list_methods_generic", false),
    ("trait_list_pairs", false),
    ("trait_rounding", false),
    ("trait_rounding_generic", false),
    ("vector_forms", false),
    ("wide_reads", false),
];

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn read(name: &str) -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lib/range_programs").join(name);
    lf(&std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("{}: {e}", p.display())))
}

/// `wide_reads` ends in a trap on purpose: its last read, squared, does not fit an `Int`.
fn status(name: &str) -> (i32, &'static str) {
    if name == "wide_reads" {
        (101, "error: integer overflow: does not fit in Int\n  in far at t.sq:19\n  in main at t.sq:52\n")
    } else {
        (0, "")
    }
}

#[test]
fn every_program_is_listed() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/lib/range_programs");
    let mut found: Vec<String> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().into_string().unwrap()).filter_map(|n| n.strip_suffix(".sq").map(str::to_string)).collect();
    found.sort();
    assert_eq!(found, PROGRAMS.iter().map(|p| p.0.to_string()).collect::<Vec<_>>());
}

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    common::parallel(PROGRAMS, |&(name, _)| {
        for flags in [&["--no-opt"][..], &["--opt=all"][..]] {
            let dir = common::program("t.sq", &read(&format!("{name}.sq")));
            let o = common::siq_in(&dir, &[&["run", "t.sq"], flags].concat());
            let _ = std::fs::remove_dir_all(&dir);
            assert_eq!((lf(&o.stdout), o.status), (read(&format!("{name}.out")), status(name).0), "{name} {flags:?}\n{}", o.stderr);
        }
    });
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn native_code_prints_the_same() {
    let runs: Vec<(&str, bool, &[&str])> = PROGRAMS
        .iter()
        .filter(|p| cfg!(target_arch = "x86_64") || !p.1)
        .flat_map(|&(n, c)| [(n, c, &["--verify", "--verify-regs"][..]), (n, c, &["--no-opt"][..]), (n, c, &["--flat-lists", "--verify"][..])])
        .collect();
    common::parallel(&runs, |&(name, contain, flags)| {
        let flags = [flags, if contain { &["--contain-traps"][..] } else { &[] }].concat();
        let exe = common::build_exe("t", &read(&format!("{name}.sq")), &flags).unwrap_or_else(|e| panic!("{name} {flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(lf(&common::text(&out.stdout)), read(&format!("{name}.out")), "{name} {flags:?}");
        let (code, err) = status(name);
        assert_eq!((out.status.code(), lf(&common::text(&out.stderr)).as_str()), (Some(code), err), "{name} {flags:?}");
    });
}

/// A method that a program gives `Str` has its line in a trap trace, also when the library has a method of that name whose line is left out.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn a_method_with_the_name_of_a_library_one_is_in_the_trace() {
    let src = "trait Cut {\n    fn sys_slice(self, a: Int, b: Int) -> Int\n}\nimpl Cut for Str {\n    fn sys_slice(self, a: Int, b: Int) -> Int {\n        let xs = [a, b]\n        xs[a * b]\n    }\n}\nfn main() {\n    print(Cut.sys_slice(\"abc\", 3, 4))\n}\n";
    let want = "error: index 12 out of bounds for length 2\n  in Cut.sys_slice at t.sq:7\n  in main at t.sq:11\n";
    let dir = common::program("t.sq", src);
    let run = common::siq_in(&dir, &["run", "t.sq"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(lf(&run.stderr), want);
    let exe = common::build_exe("t", src, &[]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(lf(&common::text(&out.stderr)), want);
}

/// 60 seeds of each kind of `fuzz/ranges.py` (one that gave a wrong sum to the second of two variables was found at seed 6 of `sums`).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn generated_programs_agree_with_the_interpreter() {
    let Some(py) = ["python3", "python", "py"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success())) else {
        eprintln!("skipped: no python");
        return;
    };
    let work = common::scratch("rangefuzz");
    let kinds = ["general", "indexes", "sums"];
    common::parallel(&kinds, |kind| {
        let o = Command::new(py)
            .env("PYTHONUTF8", "1")
            .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz"))
            .args(["ranges.py", "--flat", "--kinds", kind, "--seeds", "1", "60", "--siq"])
            .arg(common::siq())
            .arg("--work")
            .arg(&work)
            .output()
            .unwrap();
        let out = common::text(&o.stdout) + &common::text(&o.stderr);
        assert!(o.status.success() && out.contains("600 rows, "), "{kind}: {out}\n(the programs are in {})", work.display());
    });
    let _ = std::fs::remove_dir_all(&work);
}
