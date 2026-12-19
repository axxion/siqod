//! The independent checker of the provers' refutations (`selfhost/src/proofcheck.sq`, 9.62, `docs/verification.md`, "What a proved claim
//! rests on"): hand-made certificates, good and bad, and the Fourier-Motzkin of `linarith.sq` against brute force (`siq selfcheck-proofs`),
//! and `siq check --verify-proofs` (every refutation behind a proved contract or `where` bound re-checked) over the programs of
//! `tests/proofs`, the negative corpus, the `where` programs and the examples. A rejected certificate is a bug of the prover.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(args: &[&str], dir: &Path) -> (bool, String) {
    let o = common::output_within(Command::new(common::siq()).current_dir(dir).args(args)).unwrap();
    (o.status.success(), format!("{}{}", common::text(&o.stdout), common::text(&o.stderr)))
}

/// `(certificates checked, rejected, the lines that say "internal error")` of `siq check --verify-proofs PATH`.
fn verify(path: &Path) -> (u64, u64, Vec<String>) {
    let (_, out) = run(&["check", "--verify-proofs", &path.to_string_lossy()], &common::root());
    let line = out.lines().find_map(|l| l.strip_prefix("proofs: ")).unwrap_or("");
    let mut nums = line.split(|c: char| !c.is_ascii_digit()).filter(|s| !s.is_empty()).map(|s| s.parse::<u64>().unwrap());
    let checked = nums.next().unwrap_or(0);
    let rejected = nums.next().unwrap_or(0);
    (checked, rejected, out.lines().filter(|l| l.contains("internal error")).map(String::from).collect())
}

fn sq_files(dir: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).filter(|p| p.extension().is_some_and(|e| e == "sq")).collect();
    v.sort();
    v
}

/// The checker on certificates made by hand (each wrong in one way), 3000 random systems of two variables and 1000 of three (every
/// comparison, equalities, `proves` with assumptions and a goal, half of the runs bounded to the box so that "unknown" is exact
/// imprecision): every refutation the prover makes is accepted, none of them contradicts the brute force over a box (9.23).
/// `SIQ_FUZZ_RUNS=N SIQ_FUZZ_SEED=S` makes the campaign larger (N systems of two variables, N/3 of three).
#[test]
fn the_checker_rejects_bad_certificates_and_accepts_the_provers() {
    let runs = std::env::var("SIQ_FUZZ_RUNS").ok().and_then(|v| v.parse::<u64>().ok()).unwrap_or(3000);
    let seed = std::env::var("SIQ_FUZZ_SEED").unwrap_or_else(|_| "1".to_string());
    let (ok, out) = run(&["selfcheck-proofs", &runs.to_string(), &seed], &common::root());
    assert!(ok, "{out}");
    let fails: Vec<&str> = out.lines().filter(|l| l.starts_with("FAIL")).collect();
    assert!(fails.is_empty(), "{} failures:\n{}", fails.len(), fails.join("\n"));
    let info = out.lines().find(|l| l.starts_with(&format!("info: {runs} random systems"))).unwrap_or_else(|| panic!("no info line:\n{out}"));
    let refuted: u64 = info.split("systems: ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap();
    assert!(refuted > 500, "only {refuted} refutations were checked: {info}");
    // Imprecision, counted (9.23): where every variable is bounded to the box a "no" is "do not know" for a true statement. The rates of the
    // sound prover are about 0.5 percent of the systems of two variables, 0.7 percent of those of three and 0.1 percent of the questions;
    // a prover that rounds a cut the safe way and loses power (the last mutant below) is at 3, 4 and 4 percent.
    let imp = Imprecision::of(&out);
    imp.within(runs);
    // The laws of the lemmas (9.306): each family ran on many operands and none failed.
    for name in ["divc", "divv", "divdef", "abs", "min/max", "clamp", "range", "shr/mask", "and/or/xor", "shl"] {
        let line = out.lines().find(|l| l.starts_with(&format!("info: lemma `{name}`: "))).unwrap_or_else(|| panic!("no law for `{name}`:
{out}"));
        let cases: u64 = line.split(": ").nth(2).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap();
        assert!(cases > 50, "the law of `{name}` ran on only {cases} cases: {line}");
    }
}

/// Contracts proved by refutations of every shape (a sum of bounds, an equality used to eliminate, one with no integer solution, a cut that
/// rounds, a quotient, a remainder, an overflow test): every one is re-checked, none is rejected.
#[test]
fn the_refutations_behind_proved_contracts_check() {
    let (n, rejected, internal) = verify(&common::root().join("compiler/tests/proofs/refutations.sq"));
    assert!(internal.is_empty(), "{internal:?}");
    assert_eq!(rejected, 0);
    assert!(n >= 40, "only {n} certificates were checked");
}

/// The facts of 9.300 (a list's length crosses a call) and 9.303 (shifts, masks, bit tests): every refutation behind them is re-checked.
#[test]
fn the_refutations_of_lengths_and_bit_operations_check() {
    for (file, least) in [("lists.sq", 30), ("bits.sq", 80)] {
        let (n, rejected, internal) = verify(&common::root().join("compiler/tests/proofs").join(file));
        assert!(internal.is_empty(), "{file}: {internal:?}");
        assert_eq!(rejected, 0, "{file}");
        assert!(n >= least, "{file}: only {n} certificates were checked");
    }
}

/// Every program the tests keep (`compiler/tests`, with the negative corpus of `tests/diag` and its `where` programs, and `examples`): a
/// package is one target, a lone `.sq` file another. A rejected certificate is an internal error in the output.
#[test]
fn every_proof_of_the_corpus_checks() {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
        if dir.join("siq.toml").exists() {
            out.push(dir.to_path_buf());
            return;
        }
        let mut entries: Vec<PathBuf> = std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().path()).collect();
        entries.sort();
        for p in entries {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|e| e == "sq") {
                out.push(p);
            }
        }
    }
    let root = common::root();
    let mut targets = vec![];
    walk(&root.join("compiler/tests"), &mut targets);
    walk(&root.join("examples"), &mut targets);
    let results = common::parallel(&targets, |p| (p.clone(), verify(p)));
    let mut total = 0;
    for (p, (n, rejected, internal)) in &results {
        assert!(internal.is_empty() && *rejected == 0, "{}: {internal:?}", p.display());
        total += n;
    }
    assert!(total >= 60, "only {total} certificates in {} programs", results.len());
}

/// The three places where `linarith.sq` gives up (a number past 2^30 in a bound, a sum of products past it, more than 400 constraints at one
/// step) say "cannot prove", exactly for the functions named `*_bad`, while the same shapes under the limits are accepted: a prover that
/// answered yes where it gives up (9.182) would take a bound it cannot show.
#[test]
fn the_prover_that_gives_up_says_cannot_prove() {
    let (_, out) = run(&["check", "compiler/tests/proofs/gives_up.sq"], &common::root());
    let errs: Vec<&str> = out.lines().filter(|l| l.starts_with("error[E0521]")).collect();
    assert_eq!(errs.len(), 3, "{out}");
    for bound in ["`M >= 2000000000`", "`K + N >= 1`", "`N >= 50`"] {
        assert!(errs.iter().any(|e| e.contains(bound)), "{bound} is accepted:
{out}");
    }
}

/// What `selfcheck-proofs` says about "do not know" (all of it counted over systems whose answer is a certain yes).
struct Imprecision {
    open2: u64,
    unknown3: u64,
    unknown_proves: u64,
}

impl Imprecision {
    fn of(out: &str) -> Imprecision {
        fn before(line: &str, word: &str) -> u64 {
            let head = line.split(word).next().unwrap_or("");
            head.trim_end().rsplit(|c: char| !c.is_ascii_digit()).next().and_then(|n| n.parse().ok()).unwrap_or_else(|| panic!("no number before `{word}` in `{line}`"))
        }
        let find = |start: &str| out.lines().find(|l| l.starts_with(start)).unwrap_or_else(|| panic!("no `{start}` line:\n{out}")).to_string();
        Imprecision {
            open2: before(&find("info: ").replace("with no point in the box and no refutation", "OPEN"), "OPEN"),
            unknown3: before(&find("info: three variables"), " unknown"),
            unknown_proves: before(&find("info: proves"), " unknown"),
        }
    }

    /// The rates of the sound prover, with room for another seed (`runs` systems of two variables, `runs / 3` of three, as many questions).
    fn within(&self, runs: u64) {
        let (n3, q) = (runs / 3, runs / 3);
        assert!(self.open2 * 1000 <= runs * 15, "{} of {runs} systems of two variables have no point and no refutation (the sound prover leaves about 5 in 1000)", self.open2);
        assert!(self.unknown3 * 1000 <= n3 * 25, "{} of {n3} systems of three variables are unknown (about 7 in 1000 for the sound prover)", self.unknown3);
        assert!(self.unknown_proves * 100 <= q, "{} of {q} questions are true in the box and not proved (about 1 in 1000 for the sound prover)", self.unknown_proves);
    }
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

/// 9.23: the harness notices a prover that went wrong. Each mutant of `linarith.sq` is built into a small program (the test driver of
/// `proofcheck_tests.sq` and what it uses, a few seconds each) and run on the default campaign. The unsound ones (a cut rounded the wrong
/// way, a negated goal made too strong, no cut at all while the certificate records one) must give a `FAIL` line; the sound ones that
/// only lose power (the cut rounded up, so a constraint is weaker than it can be) must push the count of "do not know" over the limits. Two of the five edits (the first and the last, both in `tighten`) run by default, a few seconds each; `SIQ_FUZZ_MUTANTS=all` runs all five.
#[test]
fn mutants_of_the_prover_are_noticed() {
    // (name, text it replaces, replacement, times, whether a FAIL line is the way it is noticed)
    let mutants: [(&str, &str, &str, usize, bool); 5] = [
        ("cut rounded down once more", "q=q-1\n", "q=q-2\n", 1, true),
        ("negated goal `<=` too strong", "if op==\"<=\"{\nreturn [[diff(l,r,-1)]]", "if op==\"<=\"{\nreturn [[diff(l,r,-3)]]", 1, true),
        ("no tightening of a row", "g<=1{\nreturn c", "g>=1{\nreturn c", 1, true),
        ("cuts not recorded", "if g>1 and not", "if g>100000 and not", 2, true),
        ("cut rounded up (sound, weaker)", "q=q-1\n", "q=q\n", 1, false),
    ];
    // The two edits of `tighten` (the item names it) are the default; `SIQ_FUZZ_MUTANTS=all` runs the others as well.
    let all = std::env::var("SIQ_FUZZ_MUTANTS").is_ok_and(|v| v == "all");
    let mutants: Vec<_> = mutants.iter().enumerate().filter(|(i, _)| all || *i == 0 || *i == 4).map(|(_, m)| *m).collect();
    let root = common::root();
    let main = "use pkg.proofcheck_tests\nuse std.env\nfn main(){\nfor line in proofcheck_tests.run(3000,1){\nprint(line)\n}\n}\n";
    let results = common::parallel(&mutants, |(name, from, to, times, fails)| {
        let dir = common::scratch("linmutant");
        copy_tree(&root.join("selfhost/src"), &dir.join("src"));
        std::fs::copy(root.join("selfhost/siq.toml"), dir.join("siq.toml")).unwrap();
        std::fs::write(dir.join("src/main.sq"), main).unwrap();
        let path = dir.join("src/linarith.sq");
        let src = std::fs::read_to_string(&path).unwrap().replace("\r\n", "\n");
        assert_eq!(src.matches(from).count(), *times, "the mutant `{name}` does not apply: linarith.sq changed");
        std::fs::write(&path, src.replace(from, to)).unwrap();
        let exe = dir.join(if cfg!(windows) { "mutant.exe" } else { "mutant" });
        let b = common::siq_in(&dir, &["build", "-o", &exe.to_string_lossy()]);
        assert_eq!(b.status, 0, "{name}: {}", b.stderr);
        let o = common::output_within(Command::new(&exe).current_dir(&dir)).unwrap();
        let out = common::text(&o.stdout);
        let n_fail = out.lines().filter(|l| l.starts_with("FAIL")).count();
        let noticed = if *fails {
            n_fail > 0
        } else {
            n_fail == 0 && std::panic::catch_unwind(|| Imprecision::of(&out).within(3000)).is_err()
        };
        (name.to_string(), noticed, n_fail, out.lines().filter(|l| l.starts_with("info: ") && !l.contains("lemma")).collect::<Vec<_>>().join(" | "))
    });
    for (name, noticed, n_fail, info) in &results {
        assert!(noticed, "the mutant `{name}` was not noticed ({n_fail} FAIL lines): {info}");
    }
}
