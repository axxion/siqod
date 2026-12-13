//! 9.158: constant time that survives the compiler. `siq selfcheck-ct FILE` (`selfhost/src/ctcheck.sq`, not in `siq help`) is a taint check of
//! the program as the optimizer leaves it: the parameters of the secret-handling functions of `std.crypto` are seeds, and a branch, a switch, a
//! memory index, a division, a shift or rotation amount, a checked (trapping) integer operation or a comparison of whole values that depends on
//! a tainted value is a finding. The real code must have none (`tests/ct/primitives.sq`), and the seeded mutants of `tests/ct/mutants.sq`
//! (a branch on a key byte, a lookup by one, `+` for `wrap_add`, a division, shifts, a rotation, a switch, `==` of two byte strings, a loop
//! bound) must all be reported while the mask select and the wrapped sum, which are the same computations made safely, must not.

mod common;

use std::time::Instant;

fn run(file: &str, extra: &[&str]) -> (Vec<String>, f64) {
    let path = common::root().join("compiler/tests/ct").join(file);
    let mut args = vec!["selfcheck-ct".to_string(), path.to_string_lossy().into_owned()];
    args.extend(extra.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let t = Instant::now();
    let o = common::siq_in(&common::root(), &refs);
    let secs = t.elapsed().as_secs_f64();
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    (o.stdout.lines().map(String::from).collect(), secs)
}

#[test]
fn the_secret_handling_code_of_std_crypto_has_no_finding() {
    for extra in [&[][..], &["--inline"][..]] {
        let (lines, secs) = run("primitives.sq", extra);
        let last = lines.last().expect("a summary line");
        assert!(last.starts_with("0 findings, 0 notes ("), "{extra:?}: {}", lines.join("\n"));
        // the cost is a fraction of a second on a desktop machine; the margin is for a loaded one (the compile is most of it)
        assert!(secs < 20.0, "{extra:?}: {secs} s");
    }
}

const LEAKS: [(&str, &str); 10] = [
    ("leak_branch", "a branch on a tainted value"),
    ("leak_table", "a list, bytes or buffer index that is tainted"),
    ("leak_checked_sum", "checked arithmetic on a tainted integer"),
    ("leak_checked_product", "checked arithmetic on a tainted integer"),
    ("leak_division", "a division or remainder with a tainted operand"),
    ("leak_shift", "a shift by a tainted amount"),
    ("leak_rotation", "a rotation by a tainted amount"),
    ("leak_switch", "a switch on a tainted value"),
    ("leak_compare", "the builtin `eq` on a tainted value"),
    ("leak_loop", "a branch on a tainted value"),
];

#[test]
fn every_seeded_mutant_is_reported_and_the_safe_forms_are_not() {
    let mut extra: Vec<String> = vec!["--only-seeds".into()];
    for name in LEAKS.iter().map(|l| l.0).chain(["select_mask", "sum_wrapped"]) {
        extra.push("--seed".into());
        extra.push(format!("{name}:0"));
    }
    let refs: Vec<&str> = extra.iter().map(|s| s.as_str()).collect();
    let (lines, _) = run("mutants.sq", &refs);
    let text = lines.join("\n");
    for (name, what) in LEAKS {
        assert!(lines.iter().any(|l| l.starts_with(&format!("{name} ")) && l.contains(what)), "{name} was not reported as `{what}`:\n{text}");
    }
    for safe in ["select_mask", "sum_wrapped"] {
        assert!(!lines.iter().any(|l| l.starts_with(&format!("{safe} "))), "{safe} was reported:\n{text}");
    }
    assert!(lines.last().unwrap().contains(" notes ("), "{text}");
    assert!(lines.iter().all(|l| !l.starts_with("note:")), "a seed was lost:\n{text}");
}

/// A seed that is not in the program is a note, so that a check that sees nothing cannot pass for one that found nothing.
#[test]
fn a_seed_that_is_not_in_the_program_is_said() {
    let (lines, _) = run("mutants.sq", &["--only-seeds", "--seed", "no_such_function:0"]);
    assert!(lines.iter().any(|l| l.starts_with("note: seed no_such_function:0")), "{}", lines.join("\n"));
}
