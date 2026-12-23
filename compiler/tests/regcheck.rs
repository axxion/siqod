//! The register allocation checker (9.145, `selfhost/src/regcheck.sq`, `docs/verification.md`): `siq build --verify-regs` (hidden) checks, for
//! every function, the answer of the allocator and the moves and frames the code generator made, with a liveness of its own, and reports an
//! `internal error: register allocation` with the function and the value when the answer could lose one. Here it runs over the programs of the
//! test suite and of `examples/` for every backend that has an allocator (x86-64 Windows, AArch64 Linux and macOS, RISC-V), and over the compiler
//! itself: nothing may be reported. The deliberately broken allocators that it must catch are `tools/regcheck_mutants.py`.

mod common;

use std::path::{Path, PathBuf};

const MARK: &str = "internal error: register allocation";

fn collect(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    let mut entries: Vec<PathBuf> = rd.filter_map(|e| e.ok()).map(|e| e.path()).collect();
    entries.sort();
    for p in entries {
        if p.is_dir() {
            if p.file_name().is_some_and(|n| n == "target") {
                continue;
            }
            collect(&p, out);
        } else if p.extension().is_some_and(|e| e == "sq") {
            out.push(p);
        }
    }
}

/// Every program (a file with a `fn main`) of the test suite and of `examples/`.
fn programs() -> Vec<PathBuf> {
    let mut all = vec![];
    collect(&common::root().join("compiler/tests"), &mut all);
    collect(&common::root().join("examples"), &mut all);
    all.into_iter().filter(|p| std::fs::read_to_string(p).is_ok_and(|t| t.contains("fn main"))).collect()
}

/// `siq build FILE --verify-regs [--target T] -o OUT`: (built, what the compiler printed).
fn build(file: &Path, target: Option<&str>, out: &Path) -> (bool, String) {
    let dir = file.parent().unwrap();
    let name = file.file_name().unwrap().to_string_lossy().to_string();
    let out_s = out.to_string_lossy().to_string();
    let mut args = vec!["build", name.as_str(), "--verify-regs", "-o", out_s.as_str()];
    if let Some(t) = target {
        args.push("--target");
        args.push(t);
    }
    let o = common::siq_in(dir, &args);
    (o.status == 0, format!("{}{}", o.stdout, o.stderr))
}

fn run_all(targets: &[Option<&str>], tag: &str) {
    let files = programs();
    assert!(files.len() > 300, "{} programs found", files.len());
    let work = common::scratch(tag);
    let jobs: Vec<(PathBuf, Option<&str>)> = files.iter().flat_map(|f| targets.iter().map(move |t| (f.clone(), *t))).collect();
    let results = common::parallel(&jobs, |(file, target)| {
        let stem = file.file_stem().unwrap().to_string_lossy().to_string();
        let out = work.join(format!("{}-{}-{}", stem, target.unwrap_or("host"), file.parent().unwrap().file_name().unwrap().to_string_lossy()));
        let r = build(file, *target, &out);
        let _ = std::fs::remove_file(&out);
        r
    });
    let mut built = 0;
    let mut findings = vec![];
    for ((file, target), (ok, text)) in jobs.iter().zip(results) {
        if text.contains(MARK) {
            findings.push(format!("{} [{}]: {}", file.display(), target.unwrap_or("host"), text.lines().find(|l| l.contains(MARK)).unwrap_or("")));
        }
        if ok {
            built += 1;
        }
    }
    let _ = std::fs::remove_dir_all(&work);
    eprintln!("{tag}: {} programs, {built} of {} builds worked, {} findings", files.len(), jobs.len(), findings.len());
    assert!(findings.is_empty(), "the register allocation checker found:\n{}", findings.join("\n"));
    // Programs that do not build for a target (a feature it lacks, a negative test) are not counted; most of them do.
    assert!(built * 10 > jobs.len() * 5, "only {built} of {} builds worked", jobs.len());
}

/// The suite's programs and the examples, built for the host (x86-64 Windows or Linux, or AArch64 macOS), for AArch64 Linux and for RISC-V.
#[test]
fn corpus_has_no_findings() {
    run_all(&[None, Some("linux-arm64"), Some("linux-riscv64")], "regcheck-corpus");
}

/// The same for the other x86-64 and AArch64 targets (a different runtime and ABI around the same allocator).
#[test]
fn corpus_has_no_findings_on_the_other_targets() {
    run_all(&[Some("linux"), Some("macos")], "regcheck-corpus2");
}

/// The compiler compiles itself with the checker on, for the host and for AArch64 Linux.
#[test]
fn selfhost_compiles_with_the_checker_on() {
    let dir = common::root().join("selfhost");
    let work = common::scratch("regcheck-self");
    for target in [None, Some("linux-arm64")] {
        let out = work.join("siq-out");
        let mut args = vec!["build", "--verify-regs", "-o"];
        let out_s = out.to_string_lossy().to_string();
        args.push(&out_s);
        if let Some(t) = target {
            args.push("--target");
            args.push(t);
        }
        let o = common::siq_in(&dir, &args);
        assert!(o.status == 0 && !o.stderr.contains(MARK), "{target:?}: {}{}", o.stdout, o.stderr);
        assert!(out.is_file());
        let _ = std::fs::remove_file(&out);
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// The environment variable has the same effect as the flag, and a build with the checker gives the same program as one without it.
#[test]
fn the_checker_changes_no_code() {
    let src = "use std.io\nfn mix(a: Int, b: Int, c: Int) -> Int {\n    let x = a * b + c\n    let y = (a << 3) ^ (b >> 1)\n    x / (c + 1) + y % (b + 2)\n}\npub fn main() !io {\n    var s = 0\n    for i in 0..50 {\n        s += mix(i, s + 3, i + 1)\n    }\n    io.print(\"{s}\")\n}\n";
    let dir = common::program("regcheck_same.sq", src);
    let plain = dir.join("plain.out");
    let flagged = dir.join("flagged.out");
    let enved = dir.join("enved.out");
    for (out, flag) in [(&plain, false), (&flagged, true)] {
        let out_s = out.to_string_lossy().to_string();
        let mut args = vec!["build", "regcheck_same.sq", "-o", out_s.as_str()];
        if flag {
            args.push("--verify-regs");
        }
        let o = common::siq_in(&dir, &args);
        assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    }
    let out_s = enved.to_string_lossy().to_string();
    let o = common::siq_in_env(&dir, &["build", "regcheck_same.sq", "-o", out_s.as_str()], "SIQ_VERIFY_REGS", "1".as_ref());
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let a = std::fs::read(&plain).unwrap();
    assert_eq!(a, std::fs::read(&flagged).unwrap(), "the flag changed the program");
    assert_eq!(a, std::fs::read(&enved).unwrap(), "the environment variable changed the program");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The hulls of a function with loops (9.421: from the loops and not from sets, `live.sq`) are the old ones: the checker makes the intervals both ways and compares
/// them, and the program, whose loops are of the shapes that matter (a value read only after a loop or only in an inner one, `break`, `continue`, an early
/// `return`), prints what the interpreter does.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn loop_shapes_have_the_old_intervals_and_the_interpreters_answers() {
    let src = include_str!("lib/loop_live.sq");
    let want = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let exe = common::build_exe("loop-live", src, &["--verify-regs"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want);
}

/// Park-around-call verification (SP.6): valid parked plans pass with zero findings, all 6 park mutants
/// (missing save, missing reload, wrong reload register, shared park slot, reload before result move,
/// save after argument parallel moves) are caught, and 2,000 random park scenarios pass.
#[test]
fn park_checker_catches_all_six_mutants_and_passes_fuzz() {
    let work = common::scratch("regcheck-park");
    let script = common::root().join("compiler/tests/fuzz/park_fuzz.py");
    let py = if cfg!(windows) { "python" } else { "python3" };
    let o = std::process::Command::new(py)
        .args([
            script.to_str().unwrap(),
            "--seed",
            common::siq().to_str().unwrap(),
            "--work",
            work.to_str().unwrap(),
            "--mode",
            "all",
        ])
        .output()
        .expect("failed to run park_fuzz.py");
    let _ = std::fs::remove_dir_all(&work);
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success(), "park_fuzz.py failed:\n{out}");
    for m in ["p01", "p02", "p03", "p04", "p05", "p06"] {
        assert!(out.contains(&format!("CAUGHT {m}: {MARK}")), "mutant {m} was not caught:\n{out}");
    }
    assert!(out.contains("OK all"), "unexpected output:\n{out}");
}

/// SP.6b: real compiler park-around-call (`SIQ_PARK=1`) on `g14_deque_window.sq` passes `--verify-regs`,
/// produces the same output as `SIQ_PARK=0`, changes the generated binary (proving values were parked),
/// respects `SIQ_PARK_LIMIT=0` (byte-identical to park off), and catches both `no_save` and `no_reload` mutants.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn park_codegen_passes_verify_regs_and_catches_mutants() {
    let g14 = common::root().join("bench/perf/gaps/g14_deque_window.sq");
    let work = common::scratch("regcheck-park-sp6b");
    let exe_off = work.join("g14_off.exe");
    let exe_on = work.join("g14_on.exe");
    let exe_lim0 = work.join("g14_lim0.exe");
    let run_build = |out: &Path, envs: &[(&str, &str)]| -> std::process::Output {
        let mut cmd = std::process::Command::new(common::siq());
        cmd.args(["build", g14.to_str().unwrap(), "--verify-regs", "-o", out.to_str().unwrap()]);
        for (k, v) in envs {
            cmd.env(k, v);
        }
        cmd.output().expect("failed to run siq")
    };
    let o_off = run_build(&exe_off, &[("SIQ_PARK", "0")]);
    assert!(o_off.status.success(), "park=0 failed: {}", String::from_utf8_lossy(&o_off.stderr));
    let o_on = run_build(&exe_on, &[("SIQ_PARK", "1")]);
    assert!(o_on.status.success(), "park=1 failed: {}", String::from_utf8_lossy(&o_on.stderr));
    let o_lim0 = run_build(&exe_lim0, &[("SIQ_PARK", "1"), ("SIQ_PARK_LIMIT", "0")]);
    assert!(o_lim0.status.success(), "park limit=0 failed: {}", String::from_utf8_lossy(&o_lim0.stderr));
    let b_off = std::fs::read(&exe_off).unwrap();
    let b_on = std::fs::read(&exe_on).unwrap();
    let b_lim0 = std::fs::read(&exe_lim0).unwrap();
    assert_ne!(b_off, b_on, "SIQ_PARK=1 did not park any values in g14_deque_window.sq");
    assert_eq!(b_off, b_lim0, "SIQ_PARK_LIMIT=0 should match SIQ_PARK=0 byte for byte");
    let out_off = common::run_exe(&exe_off, &[]);
    let out_on = common::run_exe(&exe_on, &[]);
    assert_eq!(out_off.status.code(), Some(0));
    assert_eq!(out_on.status.code(), Some(0));
    assert_eq!(out_off.stdout, out_on.stdout, "park=1 output differs from park=0");
    for mut_kind in ["no_save", "no_reload"] {
        let exe_m = work.join(format!("g14_{mut_kind}.exe"));
        let om = run_build(&exe_m, &[("SIQ_PARK", "1"), ("SIQ_PARK_MUTANT", mut_kind)]);
        let txt = format!("{}{}", String::from_utf8_lossy(&om.stdout), String::from_utf8_lossy(&om.stderr));
        assert!(!om.status.success() && txt.contains(MARK), "mutant {mut_kind} was not caught by --verify-regs:\n{txt}");
    }
    let _ = std::fs::remove_dir_all(&work);
}

/// SP.6b: trapping while parked values are live across a call preserves trap text, stack trace, exit code, and `--check-leaks`.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn park_trap_and_check_leaks_match_park_off() {
    let src = r#"use std.io
fn maybe_boom(i: Int, limit: Int) -> Int {
    if i == limit {
        panic("park trap at {i}")
    }
    (i * 7 + 3) % 997
}
fn run_loop(n: Int, limit: Int) -> Int {
    var a = 1
    var b = 2
    var c = 3
    var d = 4
    var e = 5
    var f = 6
    var g = 7
    var h = 8
    var s = 0
    for i in 0..n {
        let k = maybe_boom(i, limit)
        s += a + b + c + d + e + f + g + h + k
        a = (a + b + k) % 991
        b = (b + c + a) % 983
        c = (c + d + b) % 977
        d = (d + e + c) % 971
        e = (e + f + d) % 967
        f = (f + g + e) % 953
        g = (g + h + f) % 947
        h = (h + a + g) % 941
    }
    s
}
pub fn main() !io {
    io.print("{run_loop(100, 17)}")
}
"#;
    let dir = common::program("park_trap.sq", src);
    let exe_off = dir.join("off.exe");
    let exe_on = dir.join("on.exe");
    for (out, pk) in [(&exe_off, "0"), (&exe_on, "1")] {
        let o = std::process::Command::new(common::siq())
            .current_dir(&dir)
            .args(["build", "park_trap.sq", "--verify-regs", "--check-leaks", "-o", out.to_str().unwrap()])
            .env("SIQ_PARK", pk)
            .output()
            .expect("failed to build park_trap");
        assert!(o.status.success(), "park={pk} build failed: {}", String::from_utf8_lossy(&o.stderr));
    }
    let r_off = common::run_exe(&exe_off, &[]);
    let r_on = common::run_exe(&exe_on, &[]);
    assert_eq!(r_off.status.code(), Some(101));
    assert_eq!(r_on.status.code(), Some(101));
    assert_eq!(r_off.stdout, r_on.stdout);
    assert_eq!(r_off.stderr, r_on.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A valid plan whose live value sits in frame slot 230 passes the checker: the cells of the upper XMM halves
/// (`HIGH + XBASE + x`) must never collide with the cells of frame slots (`SBASE + slot`) of a large function.
#[test]
fn park_checker_keeps_large_frame_slots_apart_from_the_upper_xmm_halves() {
    let work = common::scratch("regcheck-bigframe");
    let script = common::root().join("compiler/tests/fuzz/park_fuzz.py");
    let py = if cfg!(windows) { "python" } else { "python3" };
    let o = std::process::Command::new(py)
        .args([script.to_str().unwrap(), "--seed", common::siq().to_str().unwrap(), "--work", work.to_str().unwrap(), "--mode", "bigframe"])
        .output()
        .expect("failed to run park_fuzz.py");
    let _ = std::fs::remove_dir_all(&work);
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    assert!(o.status.success(), "park_fuzz.py failed:\n{out}");
    assert!(out.contains("OK bigframe"), "unexpected output:\n{out}");
}
