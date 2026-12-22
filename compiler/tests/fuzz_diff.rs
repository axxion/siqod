//! The differential compiler fuzzer (`compiler/tests/fuzz/`, `docs/fuzzing.md`) on a small fixed batch: the programs of seeds 1 to
//! 200 (`fuzz/gen.py`) run on the interpreter (the oracle, with and without the optimizer, and the always-copy one that updates nothing in place) and as native code (optimizer on
//! and off); standard output, exit status and the text of a trap must be the same for every program. A long run is
//! `python compiler/tests/fuzz/run.py --siq PATH --work DIR --seeds FIRST COUNT`; `SIQ_FUZZ_SEEDS=FIRST,COUNT` makes this test run
//! other seeds. The test is skipped where there is no Python 3.

mod common;

use std::path::Path;
use std::process::Command;

fn python() -> Option<&'static str> {
    ["python3", "python", "py"].into_iter().find(|c| Command::new(c).arg("--version").output().is_ok_and(|o| o.status.success()))
}

fn fuzz_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fuzz")
}

#[test]
fn the_generator_is_deterministic() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let gen_text = |seed: &str| {
        let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).args(["gen.py", seed, "3"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        o.stdout
    };
    let a = gen_text("11");
    assert_eq!(a, gen_text("11"));
    assert_ne!(a, gen_text("12"));
    assert!(String::from_utf8_lossy(&a).contains("fn p11()"));
}

/// 9.420: a generated program must print the same whatever seed the run started at. The harness starts a run at the seed after a
/// program that trapped, and a back end that leaves programs out (wasm has no SIMD) restarts at other seeds than the interpreter
/// does, so a program that printed something of `arg(0).len()` (the digits of the start seed) "differed" on wasm for seed 17 though
/// both back ends were right. The argument may be read only as an opaque zero (`arg(0).len() - arg(0).len()`) or against the
/// limit of the guard of `blocks.py`.
#[test]
fn a_generated_program_does_not_depend_on_the_seed_the_run_started_at() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).args(["gen.py", "1", "400"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let text = String::from_utf8_lossy(&o.stdout).into_owned();
    let mut reads = 0;
    for line in text.lines().filter(|l| l.contains("arg(0)")) {
        reads += 1;
        let zero = line.contains("arg(0).len() - arg(0).len()");
        let guard = line.contains("arg(0).len() > 40");
        let start = line.contains("var k = arg(0).int_or(");
        assert!(zero || guard || start, "a program reads the start argument: {line}");
    }
    assert!(reads >= 30, "{reads} reads of the argument in 400 programs: the generator changed, so did this test");
}

#[test]
fn two_hundred_generated_programs_agree_on_interpreter_and_native() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let (first, count) = match std::env::var("SIQ_FUZZ_SEEDS") {
        Ok(v) => {
            let mut it = v.split(',').map(|x| x.parse::<u64>().unwrap());
            (it.next().unwrap(), it.next().unwrap())
        }
        Err(_) => (1, 200),
    };
    let work = common::scratch("fuzzdiff");
    let jobs = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 8));
    let o = Command::new(py)
        .env("PYTHONUTF8", "1")
        .current_dir(fuzz_dir())
        .arg("run.py")
        .arg("--siq")
        .arg(common::siq())
        .arg("--work")
        .arg(&work)
        .args(["--seeds", &first.to_string(), &count.to_string(), "--batch", "20", "--jobs", &jobs.to_string(), "--backends", "interp-noopt,interp-copy,native"])
        .output()
        .unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if !o.status.success() {
        let findings = std::fs::read_to_string(work.join("findings/findings.jsonl")).unwrap_or_default();
        panic!("generated programs differ between backends or do not compile:\n{out}\n{findings}\n(the programs are in {})", work.join("findings").display());
    }
    assert!(out.contains(&format!("\"compared:native\": {count}")), "{out}");
    assert!(out.contains(&format!("\"compared:interp-copy\": {count}")), "{out}");
    let _ = std::fs::remove_dir_all(&work);
}

/// 9.311: the generation policies of `fuzz/policy.py` (`SIQ_FUZZ_POLICY`) are valid and deterministic, each one changes the program of a
/// seed, an unset, empty, `off` or `default` policy gives the bytes of the unset one, and the hidden `--opt-stats` of the compiler
/// writes `OPT-STAT: name count` lines to standard error and changes no output (`fuzz/test_policy.py`).
#[test]
fn generation_policies_are_deterministic_and_opt_stats_changes_no_output() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let work = common::scratch("fuzzpolicy");
    let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).arg("test_policy.py").arg("--siq").arg(common::siq()).arg("--work").arg(&work).output().unwrap();
    let text = common::text(&o.stdout) + &common::text(&o.stderr);
    assert!(o.status.success() && text.contains("all checks passed"), "{text}");
    let _ = std::fs::remove_dir_all(&work);
}

/// 9.26: type-level mutants of generated programs (`fuzz/typemutants.py`): whatever the checker accepts ends in a value or in a documented
/// trap, the same on the interpreter and natively.
#[test]
fn an_accepted_type_level_mutant_ends_in_a_value_or_a_documented_trap() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let work = common::scratch("typemutants");
    let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).arg("typemutants.py").arg("--siq").arg(common::siq()).arg("--work").arg(&work).args(["--seeds", "1", "6", "--per-seed", "10"]).output().unwrap();
    let text = common::text(&o.stdout) + &common::text(&o.stderr);
    assert!(o.status.success() && text.contains("ran ") && text.contains("refused "), "{text}");
    let _ = std::fs::remove_dir_all(&work);
}

/// 9.64: the second pass of the generator (`fuzz/contracts.py`) gives the same annotated programs for the same seed (it observes
/// one interpreter run, and that run is deterministic), and the programs have clauses.
#[test]
fn the_second_pass_is_deterministic_per_seed() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let work = common::scratch("fuzzpass2");
    let annotate = |tag: &str| {
        let dir = work.join(tag);
        std::fs::create_dir_all(&dir).unwrap();
        let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).arg("contracts.py").arg("--siq").arg(common::siq()).arg("--work").arg(&dir).args(["41", "6"]).output().unwrap();
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        o.stdout
    };
    let a = annotate("a");
    assert_eq!(a, annotate("b"), "the second pass is not deterministic");
    let text = String::from_utf8_lossy(&a);
    assert!(text.contains("requires ") && text.contains("ensures |") && text.contains("assert "), "no clause was inserted");
    let _ = std::fs::remove_dir_all(&work);
}

/// 9.64: programs with contracts, effect lists and asserts that hold for their run print what the plain programs print, with
/// the proved tests removed and kept, on the interpreter and natively; the prover never disproves a clause that holds, never
/// proves one that is false, and the effect and `!nopanic` checkers refuse what the run showed to be wrong (no finding).
#[test]
fn programs_with_clauses_agree_and_the_checkers_hold() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let (first, count) = match std::env::var("SIQ_FUZZ_SEEDS") {
        Ok(v) => {
            let mut it = v.split(',').map(|x| x.parse::<u64>().unwrap());
            (it.next().unwrap(), it.next().unwrap())
        }
        Err(_) => (1, 40),
    };
    let work = common::scratch("fuzzcontracts");
    let jobs = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4));
    let o = Command::new(py)
        .env("PYTHONUTF8", "1")
        .current_dir(fuzz_dir())
        .arg("run.py")
        .arg("--siq")
        .arg(common::siq())
        .arg("--work")
        .arg(&work)
        .args(["--seeds", &first.to_string(), &count.to_string(), "--batch", "20", "--jobs", &jobs.to_string(), "--backends", "interp-noopt,native", "--contracts"])
        .output()
        .unwrap();
    let out = format!("{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
    if !o.status.success() {
        let findings = std::fs::read_to_string(work.join("findings/findings.jsonl")).unwrap_or_default();
        panic!("programs with clauses differ or a checker is wrong:\n{out}\n{findings}\n(the programs are in {})", work.join("findings").display());
    }
    for key in ["compared:native-keep", "compared:interp-keep", "compared:native"] {
        assert!(out.contains(&format!("\"{key}\": {count}")), "{key}: {out}");
    }
    // what is left of the clauses after the compiler's refusals (a pass that silently dropped everything would leave none)
    for key in ["c:final-ensures", "c:final-requires", "c:final-asserts", "c:final-effect-lists", "c:negC-stopped", "c:negA-stopped", "c:negE-refused:eff"] {
        assert!(out.contains(&format!("\"{key}\"")), "{key} is missing, the second pass did not annotate: {out}");
    }
    assert!(!out.contains("\"c:settle-gave-up\""), "the second pass gave up: {out}");
    let _ = std::fs::remove_dir_all(&work);
}

/// 9.64: the grammar coverage report of the generator runs and says how many (parent kind, child kind) pairs were made.
#[test]
fn the_generator_reports_its_grammar_coverage() {
    let Some(py) = python() else {
        eprintln!("skipped: no python");
        return;
    };
    let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).args(["gencov.py", "1", "40"]).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let t = String::from_utf8_lossy(&o.stdout);
    assert!(t.contains("pairs produced") && t.contains("pairs never produced"), "{t}");
}

/// 9.30: the pass subsets of `fuzz/run.py` hold every pair of the passes that `siq help` names in all four states, and generated programs
/// agree with the interpreter under each subset, on the interpreter, natively and on wasm (when there is a node).
#[test]
fn the_pairwise_pass_subsets_cover_every_pair_and_agree() {
    let Some(py) = python() else {
        return;
    };
    let help = common::siq_in(&fuzz_dir(), &["help"]).stdout;
    let named = help.split("--opt=").nth(1).and_then(|t| t.split([']', ' ', '\n']).next()).expect("siq help names the passes").to_string();
    let program = "import run\nP = run.PASSES\nrows = [set(r.split(',')) - {''} for r in run.PAIRWISE]\n\
        bad = [(a, b, x, y) for i, a in enumerate(P) for b in P[i + 1:] for x in (False, True) for y in (False, True) if not any((a in r) == x and (b in r) == y for r in rows)]\n\
        print(','.join(P), len(run.PAIRWISE), bad)\n";
    let o = Command::new(py).env("PYTHONUTF8", "1").current_dir(fuzz_dir()).args(["-c", program]).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), format!("{named} 6 []"), "{}", String::from_utf8_lossy(&o.stderr));
    let work = common::scratch("pairwise");
    let node = Command::new("node").arg("--version").output().is_ok();
    let backends = if node { "interp,native,wasm" } else { "interp,native" };
    let out = Command::new(py)
        .env("PYTHONUTF8", "1")
        .current_dir(fuzz_dir())
        .arg("run.py")
        .arg("--siq")
        .arg(common::siq())
        .arg("--work")
        .arg(&work)
        .args(["--seeds", "1", "8", "--batch", "4", "--jobs", "2", "--pairwise", "--backends", backends])
        .output()
        .unwrap();
    let text = format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr));
    let findings = std::fs::read_to_string(work.join("findings/findings.jsonl")).unwrap_or_default();
    assert!(out.status.success(), "a pass subset changes what a program does:\n{text}\n{findings}");
    assert!(text.contains("\"compared:native@5\": 8"), "{text}");
}
