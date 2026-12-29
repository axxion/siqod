//! Optimizer verification, pass disabling, bisecting, and tracing (SP.7):
//! `--verify-each`, `--disable-pass=NAMES`, `--opt-bisect-limit=N`, `--opt-trace`,
//! `SIQ_OPT_TRACE_FN`, and `bench/matrix/bisect.py` on the five deliberate pass mutants
//! (`thrmut`, `pairmut_len`, `pairmut_idx`, `vecmut_tail`, `vecmut_len`).

mod common;

use common::{root, scratch, siq, siq_in, siq_in_env};
use std::ffi::OsStr;
use std::process::Command;

const ALL_PASSES: [&str; 47] = [
    "fuse",
    "inline",
    "specialize",
    "pair_inline",
    "pair_fuse",
    "flat_tuples",
    "tail",
    "iv",
    "guard_calls",
    "fold_pure_calls",
    "memoize",
    "fold",
    "rem_test",
    "params",
    "branch",
    "dispatch",
    "cfg",
    "array_expand",
    "sroa",
    "vsplit",
    "thread_cond",
    "list_sroa",
    "lit_list",
    "cse",
    "elemfld",
    "nested_sets",
    "flat_pops",
    "flat_swaps",
    "row_args",
    "whole_rows",
    "room",
    "flatrows",
    "elem_cse",
    "cell_fwd",
    "cell_sink",
    "cell_promote",
    "unroll",
    "hoist",
    "unchecked_indexing",
    "masked_indexing",
    "sum_loop",
    "dce",
    "unswitch",
    "version_loops",
    "version_blocks",
    "vector_loops",
    "switch_table",
];

fn python() -> &'static str {
    ["python", "python3"]
        .into_iter()
        .find(|p| Command::new(p).arg("-c").arg("pass").output().is_ok_and(|o| o.status.success()))
        .expect("python is required for bisect.py tests")
}

#[test]
fn verify_each_works_on_sir_and_build() {
    let dir = common::program("t.sq", "fn f(x: Int) -> Int {\n    if x % 4 == 0 { x + 1 } else { x - 1 }\n}\nfn main() {\n    print(\"{f(8)}\")\n}\n");
    let s = siq_in(&dir, &["sir", "t.sq", "--verify-each"]);
    assert_eq!((s.status, s.stdout.trim()), (0, "ok"), "{}", s.stderr);

    let exe = dir.join(if cfg!(windows) { "t.exe" } else { "t" });
    let b = siq_in(&dir, &["build", "t.sq", "--verify-each", "-o", exe.to_str().unwrap()]);
    assert_eq!(b.status, 0, "{}{}", b.stdout, b.stderr);
    assert!(!b.stderr.contains("E0900"), "{}", b.stderr);

    let refused = siq_in_env(&dir, &["build", "t.sq", "--verify-each", "-o", exe.to_str().unwrap()], "SIQ_BENCH_UNCHECKED", OsStr::new("both"));
    assert_ne!(refused.status, 0, "--verify-each must refuse SIQ_BENCH_UNCHECKED");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A `.siq-optdbg.cfg` left in the working directory is not a session: without an optimizer debugging flag
/// (or its environment variable) it is not read and disables nothing.
#[test]
fn a_stray_cfg_in_the_working_directory_is_ignored_without_flags() {
    let dir = common::program("t.sq", "fn f(x: Int) -> Int {
    if x % 8 == 0 { x * 2 } else { x + 3 }
}
fn main() {
    print(\"{f(16)}\")
}
");
    let clean = siq_in(&dir, &["sir", "t.sq"]);
    assert_eq!(clean.status, 0, "{}", clean.stderr);
    std::fs::write(dir.join(".siq-optdbg.cfg"), "0
-1
0

rem_test
-1
0
").unwrap();
    let stray = siq_in(&dir, &["sir", "t.sq"]);
    assert_eq!((stray.status, stray.stdout.as_str(), stray.stderr.as_str()), (clean.status, clean.stdout.as_str(), clean.stderr.as_str()), "a stray .siq-optdbg.cfg was read without flags");
    let off = siq_in(&dir, &["sir", "t.sq", "--disable-pass=rem_test"]);
    assert_eq!(off.status, 0, "{}", off.stderr);
    assert_ne!(off.stdout, clean.stdout, "--disable-pass=rem_test had no effect");
    let ran = siq_in(&dir, &["run", "--disable-pass=rem_test", "t.sq"]);
    assert_eq!((ran.status, ran.stdout.as_str()), (0, "32
"), "{}{}", ran.stdout, ran.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The program of the two tests below. `x` is negative too: where it cannot be, AArch64 code has the same mask for the remainder with and without `rem_test`.
const FLAGGED: &str = "fn f(x: Int) -> Int {\n    if x % 8 == 0 { x * 2 } else { x + 3 }\n}\nfn main() {\n    var s = 0\n    for i in -50..100 { s += f(i) + 0 }\n    print(\"{s}\")\n}\n";

/// The flags of the variants of `builds_side_by_side_keep_their_own_flags`: two disabled passes, none, the reports and two limits.
const VARIANTS: [&[&str]; 7] = [
    &["--disable-pass=rem_test"],
    &["--disable-pass=inline"],
    &[],
    &["--opt-stats"],
    &["--opt-trace"],
    &["--opt-bisect-limit=0"],
    &["--opt-bisect-limit=5"],
];

/// Builds and dumps that run side by side in one directory, each with flags of its own, give what each gives alone: the settings of
/// one never reach another, and none of them goes without its own (they were once kept in one file of the working directory).
#[test]
fn builds_side_by_side_keep_their_own_flags() {
    let dir = common::program("t.sq", FLAGGED);
    // What a run gives: its status, the SIR or the image, and what it said apart from where it wrote.
    let once = |variant: usize, copy: usize, sir: bool| {
        let out = format!("v{variant}_{copy}{}", if cfg!(windows) { ".exe" } else { "" });
        let mut args = if sir { vec!["sir", "t.sq"] } else { vec!["build", "t.sq", "-o", &out] };
        args.extend_from_slice(VARIANTS[variant]);
        let o = siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{args:?}: {}", o.stderr);
        let made = if sir { o.stdout.into_bytes() } else { std::fs::read(dir.join(&out)).unwrap() };
        let said: Vec<String> = o.stderr.lines().filter(|l| !l.starts_with("wrote ")).map(str::to_string).collect();
        (made, said)
    };
    let alone: Vec<_> = (0..VARIANTS.len()).map(|v| [once(v, 0, false), once(v, 0, true)]).collect();
    // The flags tell: a disabled pass and a limit give other images, a report gives lines and the same image.
    for v in [0, 1, 5, 6] {
        assert_ne!(alone[v][0].0, alone[2][0].0, "{:?} had no effect", VARIANTS[v]);
    }
    for v in [3, 4, 5, 6] {
        assert!(!alone[v][0].1.is_empty(), "{:?} said nothing", VARIANTS[v]);
    }
    let jobs: Vec<(usize, usize, bool)> = (1..7).flat_map(|c| (0..VARIANTS.len()).map(move |v| (v, c, c % 3 == 0))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..10 {
            s.spawn(|| {
                while let Some(&(v, c, sir)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let got = once(v, c, sir);
                    let want = &alone[v][usize::from(sir)];
                    assert!(got.0 == want.0, "{:?} (sir: {sir}) side by side gave another output than alone", VARIANTS[v]);
                    assert_eq!(got.1, want.1, "{:?} (sir: {sir}) side by side said something else than alone", VARIANTS[v]);
                }
            });
        }
    });
    let _ = std::fs::remove_dir_all(&dir);
}

/// The flags use no file of the working directory: files with the names they once had are neither read, written nor removed.
#[test]
fn the_flags_leave_the_working_directory_alone() {
    let dir = common::program("t.sq", FLAGGED);
    for name in [".siq-optdbg.cfg", ".siq-optdbg.log"] {
        std::fs::write(dir.join(name), "mine\n").unwrap();
    }
    let o = siq_in(&dir, &["build", "t.sq", "-o", "t.out", "--disable-pass=rem_test", "--opt-trace"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    assert!(!o.stderr.contains("mine"), "{}", o.stderr);
    for name in [".siq-optdbg.cfg", ".siq-optdbg.log"] {
        assert_eq!(std::fs::read_to_string(dir.join(name)).ok().as_deref(), Some("mine\n"), "{name} was touched");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// `siq run` reports once, on what runs: the compilation it interprets, or the native build of a program it has to build (one that
/// opens a file).
#[test]
fn run_reports_once_on_what_runs() {
    let report = |err: &str| err.lines().filter(|l| l.starts_with("OPT-STAT: pass:fold ")).count();
    let plain = common::program("t.sq", "fn main() {\n    print(\"ran\")\n}\n");
    let o = siq_in(&plain, &["run", "--opt-stats", "t.sq"]);
    assert_eq!((o.status, o.stdout.trim(), report(&o.stderr)), (0, "ran", 1), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&plain);
    let dir = common::program("t.sq", "fn main() {\n    let w = fs.write_text(\"made.txt\", \"x\")\n    match fs.open(\"made.txt\") {\n        ok(f) => print(\"opened\")\n        err(e) => print(\"not opened\")\n    }\n}\n");
    let o = siq_in(&dir, &["run", "--opt-stats", "t.sq"]);
    assert_eq!((o.status, o.stdout.trim()), (0, "opened"), "{}", o.stderr);
    assert_eq!(report(&o.stderr), 1, "one report, of the build that ran: {}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn disable_pass_accepts_every_known_pass_and_rejects_unknown() {
    let dir = common::program("t.sq", "fn f(x: Int) -> Int {\n    if x % 8 == 0 { x * 2 } else { x + 3 }\n}\nfn main() {\n    print(\"{f(16)}\")\n}\n");
    // Every canonical name and alias must be accepted.
    for p in ALL_PASSES.iter().chain(["thread", "loop", "version", "vector"].iter()) {
        let flag = format!("--disable-pass={p}");
        let o = siq_in(&dir, &["sir", "t.sq", &flag]);
        assert_eq!(o.status, 0, "pass `{p}` failed: {}", o.stderr);
    }
    // Disabling rem_test must actually change the SIR (keeps the Rem instruction).
    let with_rem = siq_in(&dir, &["sir", "t.sq"]);
    let no_rem = siq_in(&dir, &["sir", "t.sq", "--disable-pass=rem_test"]);
    assert_eq!(with_rem.status, 0);
    assert_eq!(no_rem.status, 0);
    assert_ne!(with_rem.stdout, no_rem.stdout, "disabling rem_test had no effect");

    // Unknown pass name must be an error naming known passes.
    let bad = siq_in(&dir, &["sir", "t.sq", "--disable-pass=no_such_pass"]);
    assert_ne!(bad.status, 0, "unknown pass must fail");
    assert!(bad.stderr.contains("no_such_pass") && bad.stderr.contains("rem_test"), "{}", bad.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opt_bisect_limit_is_deterministic_and_reports_pass_list() {
    let dir = common::program("t.sq", "fn f(x: Int) -> Int {\n    let y = x + 0\n    if y % 4 == 0 { y + 1 } else { y }\n}\nfn main() {\n    print(\"{f(4)}\")\n}\n");
    let a = siq_in(&dir, &["sir", "t.sq", "--opt-bisect-limit=5"]);
    let b = siq_in(&dir, &["sir", "t.sq", "--opt-bisect-limit=5"]);
    assert_eq!(a.status, 0, "{}", a.stderr);
    assert_eq!(a.stdout, b.stdout, "bisect output must be deterministic");
    assert_eq!(a.stderr, b.stderr, "bisect stderr must be deterministic");
    assert!(a.stderr.contains("BISECT: last applied:"), "{}", a.stderr);
    assert!(a.stderr.contains("BISECT: passes:") && a.stderr.contains("rem_test"), "{}", a.stderr);

    let zero = siq_in(&dir, &["sir", "t.sq", "--opt-bisect-limit=0"]);
    assert_eq!(zero.status, 0, "{}", zero.stderr);
    assert!(zero.stderr.contains("BISECT: last applied: none none (0)"), "{}", zero.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opt_trace_and_env_filter_work() {
    let dir = common::program("t.sq", "fn helper(x: Int) -> Int {\n    x + 0\n}\nfn main() {\n    print(\"{helper(41) + 1}\")\n}\n");
    let all = siq_in(&dir, &["sir", "t.sq", "--opt-trace"]);
    assert_eq!(all.status, 0, "{}", all.stderr);
    assert!(all.stderr.contains("OPT-TRACE:"), "{}", all.stderr);

    let only_helper = siq_in_env(&dir, &["sir", "t.sq"], "SIQ_OPT_TRACE_FN", OsStr::new("helper"));
    assert_eq!(only_helper.status, 0, "{}", only_helper.stderr);
    let lines: Vec<&str> = only_helper.stderr.lines().filter(|l| l.starts_with("OPT-TRACE:")).collect();
    assert!(!lines.is_empty(), "expected OPT-TRACE lines for helper:\n{}", only_helper.stderr);
    for l in &lines {
        assert!(l.contains(" helper "), "unexpected non-helper trace line: {l}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn run_bisect(prog: &std::path::Path, opt: &str, flat: bool, extra_args: &[&str]) -> (String, String, i64) {
    let py = python();
    let script = root().join("bench/matrix/bisect.py");
    let mut cmd = Command::new(py);
    cmd.arg("-I")
        .arg(&script)
        .arg("--siq")
        .arg(siq())
        .arg(prog)
        .arg("--opt")
        .arg(opt)
        .arg("--allow-mutant")
        .arg("--json");
    if flat {
        cmd.arg("--flat-lists");
    }
    if !extra_args.is_empty() {
        cmd.arg("--").args(extra_args);
    }
    let out = common::output_within(&mut cmd).unwrap();
    let stdout = common::text(&out.stdout);
    let stderr = common::text(&out.stderr);
    assert!(out.status.success(), "bisect.py failed for {opt}:\nstdout: {stdout}\nstderr: {stderr}");
    // Parse simple flat JSON fields without external crates.
    let get_str = |key: &str| -> String {
        let pat = format!("\"{key}\": \"");
        let start = stdout.find(&pat).unwrap_or_else(|| panic!("missing {key} in {stdout}")) + pat.len();
        let end = stdout[start..].find('"').unwrap() + start;
        stdout[start..end].to_string()
    };
    let get_int = |key: &str| -> i64 {
        let pat = format!("\"{key}\": ");
        let start = stdout.find(&pat).unwrap_or_else(|| panic!("missing {key} in {stdout}")) + pat.len();
        let end = stdout[start..].find(|c: char| !c.is_ascii_digit() && c != '-').unwrap_or(stdout.len() - start) + start;
        stdout[start..end].parse().unwrap()
    };
    (get_str("pass"), get_str("func"), get_int("step"))
}

#[test]
fn bisect_finds_the_breaking_pass_for_every_mutant() {
    // 1. thrmut -> thread_cond
    let pops = root().join("compiler/tests/flatlist/pops.sq");
    let (p, _f, step) = run_bisect(&pops, "all,thrmut", false, &[]);
    assert_eq!(p, "thread_cond", "thrmut should bisect to thread_cond (step {step})");

    // 2. pairmut_len and pairmut_idx -> pair_fuse
    let pairs = root().join("compiler/tests/flatlist/pairs.sq");
    let (p, _f, step) = run_bisect(&pairs, "all,pairmut_len", false, &[]);
    assert_eq!(p, "pair_fuse", "pairmut_len should bisect to pair_fuse (step {step})");
    let (p, _f, step) = run_bisect(&pairs, "all,pairmut_idx", false, &[]);
    assert_eq!(p, "pair_fuse", "pairmut_idx should bisect to pair_fuse (step {step})");

    // 3. vecmut_tail -> vector_loops (odd length so tail element is skipped)
    let dir = scratch("bisect-vec");
    let vec_tail = dir.join("vec_tail.sq");
    std::fs::write(
        &vec_tail,
        "fn saxpy(a: Float, xs: List[Float], ys: List[Float]) -> List[Float] {\n\
         var out = ys\n\
         for i in 0..xs.len() {\n\
             out[i] = a * xs[i] + out[i]\n\
         }\n\
         out\n\
         }\n\
         fn main() {\n\
         let xs = [1.0, 2.0, 3.0, 4.0, 5.0]\n\
         let ys = [10.0, 20.0, 30.0, 40.0, 50.0]\n\
         let r = saxpy(2.0, xs, ys)\n\
         print(\"{r[0]} {r[4]}\")\n\
         }\n",
    )
    .unwrap();
    let (p, f, step) = run_bisect(&vec_tail, "all,vecmut_tail", false, &[]);
    assert_eq!(p, "vector_loops", "vecmut_tail should bisect to vector_loops (fn={f}, step={step})");

    // 4. vecmut_len -> vector_loops (shorter output list triggers missing length check)
    let vec_loops = root().join("compiler/tests/lib/vec_loops.sq");
    let (p, f, step) = run_bisect(&vec_loops, "all,vecmut_len", false, &["trap", "zip_y", "9", "2"]);
    assert_eq!(p, "vector_loops", "vecmut_len should bisect to vector_loops (fn={f}, step={step})");

    let _ = std::fs::remove_dir_all(&dir);
}
