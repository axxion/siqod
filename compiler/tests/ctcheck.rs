//! 9.158: constant time that survives the compiler. `siq selfcheck-ct FILE` (`selfhost/src/ctcheck.sq`, not in `siq help`) is a taint check of
//! the program as the optimizer leaves it: the parameters of the secret-handling functions of `std.crypto` are seeds, and a branch, a switch, a
//! memory index, a division, a shift or rotation amount, a checked (trapping) integer operation or a comparison of whole values that depends on
//! a tainted value is a finding. The real code must have none (`tests/ct/primitives.sq`), and the seeded mutants of `tests/ct/mutants.sq`
//! (a branch on a key byte, a lookup by one, `+` for `wrap_add`, a division, shifts, a rotation, a switch, `==` of two byte strings, a loop
//! bound) must all be reported while the mask select and the wrapped sum, which are the same computations made safely, must not.

mod common;

use std::time::Instant;

/// The status of `siq selfcheck-ct` says whether it found something: 1 with a finding, 0 with none (a `note:` is not one).
fn assert_status(o: &common::Out) {
    let found = o.stdout.lines().last().is_some_and(|l| !l.starts_with("0 findings, "));
    assert_eq!(o.status, i32::from(found), "{}{}", o.stdout, o.stderr);
}

fn run(file: &str, extra: &[&str]) -> (Vec<String>, f64) {
    let path = common::root().join("compiler/tests/ct").join(file);
    let mut args = vec!["selfcheck-ct".to_string(), path.to_string_lossy().into_owned()];
    args.extend(extra.iter().map(|s| s.to_string()));
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let t = Instant::now();
    let o = common::siq_in(&common::root(), &refs);
    let secs = t.elapsed().as_secs_f64();
    assert_status(&o);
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

/// 9.682: the check runs on what the optimizer leaves, so every setting of it is a build that could differ: the real code has no finding under each list
/// the optimizer takes (none, all, each pass alone, the two-wide float loops on and off, and all of them with inlining), not only under the default one.
#[test]
fn the_secret_handling_code_has_no_finding_under_every_pass_setting() {
    let lists = [
        "none", "all", "fold", "params", "branch", "cfg", "dce", "sroa", "inline", "loop", "pure", "memo", "all,vec", "all,novec", "all,nofuse,nounroll,noguard",
    ];
    for list in lists {
        let arg = format!("--opt={list}");
        let (lines, _) = run("primitives.sq", &[&arg]);
        let last = lines.last().expect("a summary line");
        assert!(last.starts_with("0 findings, 0 notes ("), "--opt={list}: {}", lines.join("\n"));
    }
}

/// 9.682: the `memo` pass gives a pure function that calls itself twice a cache: a hit test (a branch) and a table index by the arguments. Nothing in the source of
/// `leak_memo` branches on its key, so only that pass makes the leak: it is reported with the pass on and not with it off. Decision: reported, not refused (the optimizer
/// cannot know which argument is a secret; the check, which runs after it, can).
#[test]
fn the_memo_pass_makes_a_secret_dependent_lookup_and_the_check_reports_it() {
    let seed = ["--only-seeds", "--seed", "leak_memo:0"];
    for list in ["all", "memo", "all,novec"] {
        let arg = format!("--opt={list}");
        let mut extra = seed.to_vec();
        extra.push(&arg);
        let (lines, _) = run("mutants.sq", &extra);
        assert!(lines.iter().any(|l| l.starts_with("leak_memo ") && l.contains("the memo cache of a pure function")), "--opt={list}:\n{}", lines.join("\n"));
        assert!(lines.iter().any(|l| l.starts_with("leak_memo ") && l.contains("a branch on a tainted value")), "--opt={list}:\n{}", lines.join("\n"));
    }
    for list in ["none", "fold,params,branch,cfg,dce,sroa,inline,loop,pure"] {
        let arg = format!("--opt={list}");
        let mut extra = seed.to_vec();
        extra.push(&arg);
        let (lines, _) = run("mutants.sq", &extra);
        assert!(lines.iter().all(|l| !l.contains("memo")), "--opt={list}:\n{}", lines.join("\n"));
        assert!(lines.last().unwrap().starts_with("0 findings, 0 notes ("), "--opt={list}:\n{}", lines.join("\n"));
    }
}

const LEAKS: [(&str, &str); 15] = [
    ("leak_branch", "a branch on a tainted value"),
    ("leak_table", "a list, bytes or buffer index that is tainted"),
    ("leak_checked_sum", "checked arithmetic on a tainted integer"),
    ("leak_checked_product", "checked arithmetic on a tainted integer"),
    ("leak_division", "a division or remainder with a tainted operand"),
    ("leak_shift", "a shift by a tainted amount"),
    ("leak_rotation", "a rotation by a tainted amount"),
    ("leak_narrow", "the builtin `Int.to` on a tainted value"),
    ("leak_switch", "a table index that is tainted"),
    ("leak_compare", "the builtin `eq` on a tainted value"),
    ("leak_loop", "a branch on a tainted value"),
    ("leak_memo", "the memo cache of a pure function"),
    ("leak_wide_index", "a list, bytes or buffer index that is tainted"),
    ("leak_wide_word", "a branch on a tainted value"),
    ("leak_wide_store", "a branch on a tainted value"),
];

#[test]
fn every_seeded_mutant_is_reported_and_the_safe_forms_are_not() {
    let mut extra: Vec<String> = vec!["--only-seeds".into()];
    for name in LEAKS.iter().map(|l| l.0).chain(["select_mask", "sum_wrapped", "narrow_masked", "wide_mixed"]) {
        extra.push("--seed".into());
        extra.push(format!("{name}:0"));
    }
    let refs: Vec<&str> = extra.iter().map(|s| s.as_str()).collect();
    let (lines, _) = run("mutants.sq", &refs);
    let text = lines.join("\n");
    for (name, what) in LEAKS {
        assert!(lines.iter().any(|l| l.starts_with(&format!("{name} ")) && l.contains(what)), "{name} was not reported as `{what}`:\n{text}");
    }
    for safe in ["select_mask", "sum_wrapped", "narrow_masked", "wide_mixed"] {
        assert!(!lines.iter().any(|l| l.starts_with(&format!("{safe} "))), "{safe} was reported:\n{text}");
    }
    assert!(lines.last().unwrap().contains(" notes ("), "{text}");
    assert!(lines.iter().all(|l| !l.starts_with("note:")), "a seed was lost:\n{text}");
}

/// A finding is status 1, no finding status 0, and a program that does not compile status 1 with its error: a script or CI step can ask the status alone.
#[test]
fn the_status_says_whether_there_is_a_finding() {
    let path = common::root().join("compiler/tests/ct/mutants.sq").to_string_lossy().into_owned();
    let status = |seed: &str| common::siq_in(&common::root(), &["selfcheck-ct", &path, "--only-seeds", "--seed", seed]);
    let leak = status(&format!("{}:0", LEAKS[0].0));
    assert_eq!(leak.status, 1, "{}{}", leak.stdout, leak.stderr);
    let safe = status("select_mask:0");
    assert_eq!(safe.status, 0, "{}{}", safe.stdout, safe.stderr);
    assert!(safe.stdout.lines().last().is_some_and(|l| l.starts_with("0 findings, ")), "{}", safe.stdout);
    let dir = common::program("t.sq", "fn main() {\n    nothing()\n}\n");
    let broken = common::siq_in(&dir, &["selfcheck-ct", "t.sq"]);
    assert_eq!(broken.status, 1, "{}{}", broken.stdout, broken.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A seed that is not in the program is a note, so that a check that sees nothing cannot pass for one that found nothing.
#[test]
fn a_seed_that_is_not_in_the_program_is_said() {
    let (lines, _) = run("mutants.sq", &["--only-seeds", "--seed", "no_such_function:0"]);
    assert!(lines.iter().any(|l| l.starts_with("note: seed no_such_function:0")), "{}", lines.join("\n"));
}

fn copy_dir(from: &std::path::Path, to: &std::path::Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &t);
        } else {
            std::fs::copy(e.path(), &t).unwrap();
        }
    }
}

/// 9.443: the elliptic-curve code is checked as the rest is, not just listed. Each mutant puts back a leak that the code had (a branch for a mask in `reduce`, a checked sum in
/// `Mont.add`, a division in `Mont.sub`, a ladder that adds when the scalar's bit is set, a nonce range test that is not declassified) into a copy of the library, and the
/// check on that copy must report it in the function that has it.
#[test]
fn the_leaks_of_the_elliptic_curve_code_are_reported() {
    let dir = common::scratch("ctec");
    copy_dir(&common::root().join("compiler/std"), &dir);
    let crypto = std::fs::read_to_string(dir.join("crypto.sq")).unwrap().replace("\r\n", "\n");
    let prog = common::root().join("compiler/tests/ct/primitives.sq");
    let mutants: [(&str, &str, &str); 5] = [
        ("out[j]=(t[j]&keep)|(d[j]&~keep)", "out[j]=if keep!=0{t[j]}else{d[j]}", "crypto.reduce "),
        ("let x=a[j].wrap_add(b[j]).wrap_add(c)\ns[j]=", "let x=a[j]+b[j]+c\ns[j]=", "crypto.Mont.add "),
        ("let back=c>>63", "let back=c/(1<<63)", "crypto.Mont.sub "),
        (
            "let bit=(k[i/30]>>(i%30))&1\ncrypto.point_swap(mut r0,mut r1,bit)",
            "let bit=(k[i/30]>>(i%30))&1\nif bit==1{\nr1=self.add(r1,a)\n}\ncrypto.point_swap(mut r0,mut r1,bit)",
            "crypto.Group.times ",
        ),
        ("if crypto.nonce_ok(k,q.n){", "if not crypto.nat_zero(k)and crypto.nat_less(k,q.n){", "crypto.ecdsa_sign "),
    ];
    for (from, to, func) in mutants {
        assert_eq!(crypto.matches(from).count(), 1, "the mutant `{from}` does not apply: the code changed");
        std::fs::write(dir.join("crypto.sq"), crypto.replace(from, to)).unwrap();
        let o = common::siq_in(&common::root(), &["selfcheck-ct", &prog.to_string_lossy(), "--std", &dir.to_string_lossy()]);
        assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
        assert!(o.stdout.lines().any(|l| l.starts_with(func)), "the leak `{to}` was not reported in {func}:\n{}", o.stdout);
    }
}

/// The functions of `public_by_design` (9.683) that the shipped post-quantum code has findings in: decisions that are public by design (a rejection loop, a check of a public key, the digits and
/// indices that the signature shows). Each is listed in a `public by design:` line and not counted; a finding in any other function is a finding. With a function missing here the list would have
/// a stale entry (a decision that is no longer there), with one more here the code has a new one: both fail.
const BY_DESIGN: [&str; 19] = [
    "mlkem.check_ek", "mlkem.ek_modulus_ok", "mlkem.sample_ntt_at", "mlkem.check_dk",
    "mldsa.check_sk", "mldsa.sign_core", "mldsa.rej_bounded_poly_at", "mldsa.rej_ntt_poly_at", "mldsa.sample_in_ball", "mldsa.hint_pack",
    "slhdsa.chain", "slhdsa.fors_indices", "slhdsa.fors_node", "slhdsa.fors_pk_from_sig", "slhdsa.fors_sign", "slhdsa.wots_digits", "slhdsa.wots_pk_from_sig", "slhdsa.xmss_node", "slhdsa.xmss_pk_from_sig",
];

/// 9.683 (R31 audit T5): `std.sha3`, `std.mlkem`, `std.mldsa` and `std.slhdsa` are in `default_seeds`, so `siq selfcheck-ct tests/ct/primitives.sq` covers them without a seed of a test of their own: no finding but
/// the listed decisions that are public by design, and the seeds are all in the program (no note).
#[test]
fn the_post_quantum_code_is_in_the_default_seeds_and_has_only_the_decisions_that_are_public_by_design() {
    let (lines, _) = run("primitives.sq", &[]);
    let text = lines.join("\n");
    assert!(lines.last().unwrap().starts_with("0 findings, 0 notes ("), "{text}");
    let seen: Vec<&str> = lines.iter().filter_map(|l| l.strip_prefix("public by design: ")).map(|l| l.split(' ').next().unwrap()).collect();
    for f in BY_DESIGN {
        assert!(seen.contains(&f), "{f} has no finding any more (remove it from `public_by_design` and from this list):\n{text}");
    }
    assert_eq!(seen.len(), BY_DESIGN.len(), "a function that is not listed has a decision that is public by design:\n{text}");
    // the check saw the secrets flow (a check that sees nothing would also report nothing)
    let tainted: usize = lines.last().unwrap().trim_end_matches(" tainted values)").rsplit(", ").next().unwrap().parse().unwrap();
    assert!(tainted > 5000, "{tainted}");
    // `--only-seeds` leaves the list out: the raw findings are there
    let (raw, _) = run("primitives.sq", &["--only-seeds", "--seed", "mlkem.keygen:1", "--seed", "mlkem.encaps:1"]);
    assert!(raw.iter().any(|l| l.starts_with("mlkem.check_ek ")), "{}", raw.join("\n"));
}

/// 9.683: KyberSlash (a division by q of a value made from the secret) put back into a copy of `std.mlkem` is reported with the default seeds alone.
#[test]
fn a_division_in_the_mlkem_reduction_is_reported_by_the_default_seeds() {
    let dir = common::scratch("ctmlkem");
    copy_dir(&common::root().join("compiler/std"), &dir);
    let src = std::fs::read_to_string(dir.join("mlkem.sq")).unwrap().replace("\r\n", "\n");
    let from = "fn div_q(x:Int)->Int{\n(x.wrap_mul(mlkem.DIV_M))>>40\n}";
    assert_eq!(src.matches(from).count(), 1, "the mutant does not apply: the code changed");
    std::fs::write(dir.join("mlkem.sq"), src.replace(from, "fn div_q(x:Int)->Int{\nx/3329\n}")).unwrap();
    let prog = common::root().join("compiler/tests/ct/primitives.sq");
    let o = common::siq_in(&common::root(), &["selfcheck-ct", &prog.to_string_lossy(), "--std", &dir.to_string_lossy()]);
    assert_eq!(o.status, 1, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.lines().any(|l| l.starts_with("mlkem.") && l.contains("a division or remainder with a tainted operand")), "{}", o.stdout);
}
