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

/// The checker on certificates made by hand (each wrong in one way) and 3000 random systems of two variables: every refutation the prover
/// makes is accepted, none of them contradicts the brute force over a box.
#[test]
fn the_checker_rejects_bad_certificates_and_accepts_the_provers() {
    let (ok, out) = run(&["selfcheck-proofs"], &common::root());
    assert!(ok, "{out}");
    let fails: Vec<&str> = out.lines().filter(|l| l.starts_with("FAIL")).collect();
    assert!(fails.is_empty(), "{} failures:\n{}", fails.len(), fails.join("\n"));
    let info = out.lines().find(|l| l.starts_with("info: 3000 random systems")).unwrap_or_else(|| panic!("no info line:\n{out}"));
    let refuted: u64 = info.split("systems: ").nth(1).and_then(|r| r.split(' ').next()).and_then(|n| n.parse().ok()).unwrap();
    assert!(refuted > 500, "only {refuted} refutations were checked: {info}");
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
