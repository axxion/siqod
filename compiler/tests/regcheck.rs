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
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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
