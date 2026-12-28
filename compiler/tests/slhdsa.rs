//! `std.slhdsa` (item 9.482): the package `tests/slhdsa` has the test blocks (`src/slhdsa_cases.sq`: the hash of the lanes against SHAKE256, the sizes, key generation of the `f` sets and the verification of three signatures of NIST
//! ACVP that are in the repository, and every kind of wrong input) and a program (`src/main.sq`) that checks the same hash, signs the vectors of the repository, runs round trips and runs the large files of NIST ACVP
//! (`SIQ_ACVP_DIR`) natively; `src/kat.sq` prints the known answers the interpreter can compute in a minute and the lines are the same on the interpreter, natively and on wasm. The large files are not in the repository: without
//! the variable the program says so and these tests check only that it says so; with it, every kind of test must pass, and the counts are those of the files. The taint check (9.158) and its mutant, and the interoperability
//! with OpenSSL 3.5 and node (`SIQ_INTEROP_OPENSSL`, skipped when it is not set), are the last tests.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/slhdsa"), &dir);
    dir
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let p = e.unwrap().path();
        let target = to.join(p.file_name().unwrap());
        if p.is_dir() {
            copy(&p, &target);
        } else {
            std::fs::copy(&p, &target).unwrap();
        }
    }
}

#[test]
fn the_cases_pass_on_the_interpreter() {
    let dir = package("slhdsa-cases");
    let o = common::siq_in(&dir, &["test", "src/slhdsa_cases.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let passed: usize = o.stdout.lines().rev().find(|l| l.contains(" passed, ")).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(passed >= 7, "{}", o.stdout);
}

/// The lines the program prints, and how many tests each kind has (the checks of the repository, and the files of ACVP vsId 42).
const EXPECTED: &[(&str, u32)] = &[
    ("repository vector SLH-DSA-SHAKE-128f keygen", 1),
    ("repository vector SLH-DSA-SHAKE-128f sign, deterministic", 1),
    ("repository vector SLH-DSA-SHAKE-128f sign, hedged", 1),
    ("repository vector SLH-DSA-SHAKE-128f sign, pre-hash SHA3-256", 1),
    ("repository vector SLH-DSA-SHAKE-128f verify, a valid signature", 1),
    ("repository vector SLH-DSA-SHAKE-128s keygen", 1),
    ("repository vector SLH-DSA-SHAKE-128s sign, deterministic", 1),
    ("repository vector SLH-DSA-SHAKE-128s sign, hedged", 1),
    ("repository vector SLH-DSA-SHAKE-128s sign, pre-hash SHA2-384", 1),
    ("repository vector SLH-DSA-SHAKE-128s verify, a valid signature", 1),
    ("repository vector SLH-DSA-SHAKE-192f keygen", 1),
    ("repository vector SLH-DSA-SHAKE-192f sign, deterministic", 1),
    ("repository vector SLH-DSA-SHAKE-192f sign, hedged", 1),
    ("repository vector SLH-DSA-SHAKE-192f sign, pre-hash SHA2-512", 1),
    ("repository vector SLH-DSA-SHAKE-192s keygen", 1),
    ("repository vector SLH-DSA-SHAKE-192s sign, deterministic", 1),
    ("repository vector SLH-DSA-SHAKE-192s sign, hedged", 1),
    ("repository vector SLH-DSA-SHAKE-192s sign, pre-hash SHA2-384", 1),
    ("repository vector SLH-DSA-SHAKE-192s verify, a valid signature", 1),
    ("repository vector SLH-DSA-SHAKE-256f keygen", 1),
    ("repository vector SLH-DSA-SHAKE-256f sign, deterministic", 1),
    ("repository vector SLH-DSA-SHAKE-256f sign, hedged", 1),
    ("repository vector SLH-DSA-SHAKE-256f sign, pre-hash SHA2-512", 1),
    ("repository vector SLH-DSA-SHAKE-256s keygen", 1),
    ("repository vector SLH-DSA-SHAKE-256s sign, deterministic", 1),
    ("repository vector SLH-DSA-SHAKE-256s sign, hedged", 1),
    ("repository vector SLH-DSA-SHAKE-256s sign, pre-hash SHA3-256", 1),
    ("round trip SLH-DSA-SHAKE-128f (keygen, sign, verify, a changed byte in the randomizer, FORS, hypertree and last byte, message and context)", 20),
    ("round trip SLH-DSA-SHAKE-128s (keygen, sign, verify, a changed byte in the randomizer, FORS, hypertree and last byte, message and context)", 1),
    ("round trip SLH-DSA-SHAKE-192f (keygen, sign, verify, a changed byte in the randomizer, FORS, hypertree and last byte, message and context)", 6),
    ("round trip SLH-DSA-SHAKE-192s (keygen, sign, verify, a changed byte in the randomizer, FORS, hypertree and last byte, message and context)", 1),
    ("round trip SLH-DSA-SHAKE-256f (keygen, sign, verify, a changed byte in the randomizer, FORS, hypertree and last byte, message and context)", 6),
    ("round trip SLH-DSA-SHAKE-256s (keygen, sign, verify, a changed byte in the randomizer, FORS, hypertree and last byte, message and context)", 1),
    ("tweakable_hash equals SHAKE256 of PK.seed, ADRS and M (30 cases, n of 16, 24 and 32, from one lane to 200)", 1),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHAKE-128f keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHAKE-128s keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHAKE-192f keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHAKE-192s keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHAKE-256f keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHAKE-256s keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-128f keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-128s keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-192f keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-192s keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-256f keyGen", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-256s keyGen", 10),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f internal internal hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s external preHash deterministic", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s external preHash hedged", 9),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s external pure deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s external pure hedged", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s internal internal deterministic", 7),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s internal internal hedged", 7),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128f external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128f external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128f internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128s external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128s external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128s internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192f external preHash", 11),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192f external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192f internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192s external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192s external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192s internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256f external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256f external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256f internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256s external preHash", 11),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256s external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256s internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128f external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128f external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128f internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128s external preHash", 11),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128s external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128s internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192f external preHash", 11),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192f external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192f internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192s external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192s external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192s internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256f external preHash", 11),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256f external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256f internal internal", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256s external preHash", 10),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256s external pure", 14),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256s internal internal", 14),
];

/// The ACVP tests of the sets that are not offered (the SHA-2 sets, the `-24` sets of the `tr1` files) and the pre-hash tests with SHA-224, SHA-512/224 and SHA-512/256: counted as skipped, per file.
const SKIPPED: &[(&str, u32)] = &[
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHA2-128f", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHA2-128s", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHA2-192f", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHA2-192s", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHA2-256f", 10),
    ("acvp SLH-DSA-keyGen-FIPS205 SLH-DSA-SHA2-256s", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-128-24", 5),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-128f", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-128s", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-192-24", 5),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-192f", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-192s", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-256-24", 5),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-256f", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHA2-256s", 10),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-128-24", 5),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-192-24", 5),
    ("acvp SLH-DSA-keyGen-FIPS205-tr1 SLH-DSA-SHAKE-256-24", 5),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHA2-128f", 52),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHA2-128s", 52),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHA2-192f", 52),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHA2-192s", 52),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHA2-256f", 52),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHA2-256s", 52),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128f preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-128s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192f preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-192s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256f preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205 SLH-DSA-SHAKE-256s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-128-24", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-128f", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-128s", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-192-24", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-192f", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-192s", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-256-24", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-256f", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHA2-256s", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128-24", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128f preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-128s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192-24", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192f preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-192s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256-24", 52),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256f preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigGen-FIPS205-tr1 SLH-DSA-SHAKE-256s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHA2-128f", 42),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHA2-128s", 42),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHA2-192f", 42),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHA2-192s", 42),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHA2-256f", 42),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHA2-256s", 42),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128f preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128f preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128s preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-128s preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192f preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192f preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192f preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192s preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192s preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-192s preHash with SHA2-512/256", 2),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256f preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256f preHash with SHA2-512/224", 2),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256f preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256s preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256s preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205 SLH-DSA-SHAKE-256s preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-128-24", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-128f", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-128s", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-192-24", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-192f", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-192s", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-256-24", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-256f", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHA2-256s", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128-24", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128f preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128f preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128f preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128s preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128s preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-128s preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192-24", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192f preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192f preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192f preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192s preHash with SHA2-224", 2),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192s preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-192s preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256-24", 42),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256f preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256f preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256f preHash with SHA2-512/256", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256s preHash with SHA2-224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256s preHash with SHA2-512/224", 1),
    ("acvp SLH-DSA-sigVer-FIPS205-tr1 SLH-DSA-SHAKE-256s preHash with SHA2-512/256", 2),
];

/// What each of the processes that run the large files does (see `wanted_file` and `wanted_set` in `src/main.sq`): the checks of the repository and the round trips; key generation and verification of every set
/// (cheap: a verification is thousands of hashes); the count of the tests of the sets that are not offered; and the signing, one process for each set and file (a signature of the `s` sets takes seconds and the files hold
/// hundreds).
fn shares() -> Vec<(Vec<(&'static str, String)>, bool)> {
    let mut v: Vec<(Vec<(&'static str, String)>, bool)> = vec![(vec![("SIQ_SLH_FILES", "self".into())], false)];
    v.push((
        vec![("SIQ_SLH_FILES", "SLH-DSA-keyGen-FIPS205,SLH-DSA-keyGen-FIPS205-tr1,SLH-DSA-sigVer-FIPS205,SLH-DSA-sigVer-FIPS205-tr1".into())],
        true,
    ));
    v.push((vec![("SIQ_SLH_FILES", "SLH-DSA-sigGen-FIPS205,SLH-DSA-sigGen-FIPS205-tr1".into()), ("SIQ_SLH_SETS", "skips".into())], true));
    for set in ["128s", "128f", "192s", "192f", "256s", "256f"] {
        for file in ["SLH-DSA-sigGen-FIPS205", "SLH-DSA-sigGen-FIPS205-tr1"] {
            v.push((vec![("SIQ_SLH_FILES", file.into()), ("SIQ_SLH_SETS", set.into())], true));
        }
    }
    v
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_vector_files_pass_natively_or_are_skipped_with_a_message() {
    let dir = package("slhdsa-vectors");
    let exe = dir.join(if cfg!(windows) { "vectors.exe" } else { "vectors" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let acvp = std::env::var_os("SIQ_ACVP_DIR").filter(|v| Path::new(v).is_dir());
    // without the files only the first share runs (the checks of the repository), and the others would only say that they skip
    let runs: Vec<_> = shares().into_iter().filter(|(_, needs)| acvp.is_some() || !needs).collect();
    let outs: Vec<String> = std::thread::scope(|s| {
        let handles: Vec<_> = runs
            .iter()
            .map(|(env, _)| {
                let exe = &exe;
                let acvp = &acvp;
                s.spawn(move || {
                    let mut cmd = std::process::Command::new(exe);
                    cmd.env_remove("SIQ_ACVP_DIR").env_remove("SIQ_SLH_FILES").env_remove("SIQ_SLH_SETS");
                    if let Some(v) = acvp {
                        cmd.env("SIQ_ACVP_DIR", v);
                    }
                    for (k, v) in env {
                        cmd.env(k, v);
                    }
                    let ran = common::output_within(&mut cmd).unwrap();
                    let out = common::text(&ran.stdout);
                    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
                    assert!(out.ends_with("done\n"), "{out}");
                    assert!(!out.contains("FAIL"), "{out}");
                    out
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    let all = outs.join("");
    let own = |n: &str| !n.starts_with("acvp");
    for (name, n) in EXPECTED.iter().filter(|(n, _)| own(n)) {
        assert!(all.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{all}");
    }
    match &acvp {
        None => {
            assert!(all.contains("skipped: SIQ_ACVP_DIR is not set"), "{all}");
            eprintln!("skipped: SIQ_ACVP_DIR is not set, the NIST ACVP files for SLH-DSA are not run (the vectors in the repository are)");
        }
        Some(_) => {
            for (name, n) in EXPECTED.iter().filter(|(n, _)| n.starts_with("acvp")) {
                assert!(all.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{all}");
            }
            for (name, n) in SKIPPED {
                assert!(all.contains(&format!("skipped {name}: {n} tests")), "missing or wrong skip line: {name} ({n})\n{all}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing in `std.slhdsa` divides or takes a remainder (the few divisions of public sizes are shifts and a table), and the secret seeds meet no arithmetic at all, only SHAKE256. The check reads the source: a `/` or a
/// `%` outside comments, strings and doc comments is a failure.
#[test]
fn the_module_has_no_division_and_no_remainder() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/slhdsa.sq")).unwrap().replace("\r\n", "\n");
    for (i, line) in src.lines().enumerate() {
        let code = line.split("//").next().unwrap();
        let mut in_str = false;
        for c in code.chars() {
            match c {
                '"' => in_str = !in_str,
                '/' | '%' if !in_str => panic!("slhdsa.sq line {}: `{c}` in `{line}`", i + 1),
                _ => {}
            }
        }
    }
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/slhdsa/expected.txt")).unwrap().replace("\r\n", "\n")
}

/// The lines of `src/kat.sq` (the known answers of ACVP in the repository) are the same on the interpreter, natively and on wasm.
#[test]
fn the_known_answers_are_the_same_on_the_interpreter() {
    let dir = package("slhdsa-kat-interp");
    let o = common::siq_in(&dir, &["run", "src/kat.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(o.stdout.replace("\r\n", "\n"), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_known_answers_are_the_same_natively() {
    let dir = package("slhdsa-kat-native");
    let exe = dir.join(if cfg!(windows) { "kat.exe" } else { "kat" });
    let o = common::siq_in(&dir, &["build", "src/kat.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command that runs a `wasm` module (the module's path follows it), if there is one: `SIQOD_WASMTIME`, `wasmtime`, or node's `wasi`.
fn runtime() -> Option<Vec<String>> {
    if let Ok(cmd) = std::env::var("SIQOD_WASMTIME") {
        return Some(cmd.split_whitespace().map(String::from).collect());
    }
    let works = |cmd: &str| Command::new(cmd).arg("--version").output().is_ok_and(|o| o.status.success());
    if works("wasmtime") {
        return Some(["wasmtime", "-W", "max-wasm-stack=67108864", "--env", "PATH"].map(String::from).to_vec());
    }
    if works("node") {
        let script = common::root().join("compiler/tests/wasm_node.mjs");
        return Some(vec!["node".into(), "--no-warnings".into(), script.to_string_lossy().into_owned()]);
    }
    None
}

#[test]
fn the_known_answers_are_the_same_on_wasm() {
    let dir = package("slhdsa-kat-wasm");
    let module = dir.join("kat.wasm");
    let o = common::siq_in(&dir, &["build", "src/kat.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), expected());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

fn expected_sign() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/slhdsa/expected_sign.txt")).unwrap().replace("\r\n", "\n")
}

/// Signing of the vectors of the repository for 128f and 192f gives the same signatures (their SHA3-256) natively, on wasm and on Linux; the interpreter takes hours for them (its one-off run is in the Log of 9.482).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_signatures_of_the_fast_sets_are_the_same_natively() {
    let dir = package("slhdsa-sign-native");
    let exe = dir.join(if cfg!(windows) { "sign.exe" } else { "sign" });
    let o = common::siq_in(&dir, &["build", "src/sign_kat.sq", "-o", &exe.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let ran = common::output_within(&mut Command::new(&exe)).unwrap();
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
    assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), expected_sign());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_signatures_of_the_fast_sets_are_the_same_on_wasm() {
    let dir = package("slhdsa-sign-wasm");
    let module = dir.join("sign.wasm");
    let o = common::siq_in(&dir, &["build", "src/sign_kat.sq", "--target", "wasm", "-o", &module.to_string_lossy(), "--check-leaks"]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    match runtime() {
        None => eprintln!("skipped: no WASI runtime (wasmtime or node)"),
        Some(cmd) => {
            let ran = Command::new(&cmd[0]).args(&cmd[1..]).arg(&module).output().unwrap();
            assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()));
            assert_eq!(common::text(&ran.stdout).replace("\r\n", "\n"), expected_sign());
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------ the taint check (9.158)

/// The seeds: SK.seed and SK.prf of `keygen` and the private key and the additional randomness of `sign_core` (everything under `sign`, `sign_internal` and `sign_prehash` goes through it).
/// `prefix` is `slhdsa` for the library module and `NAME.slhdsa` for a copy of it in a package (the mutant).
fn ct_args(program: &Path, prefix: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["selfcheck-ct".into(), program.to_string_lossy().into_owned(), "--only-seeds".into()];
    for s in ["keygen:1", "keygen:2", "sign_core:1", "sign_core:3"] {
        args.push("--seed".into());
        args.push(format!("{prefix}.{s}"));
    }
    args
}

/// The findings of `siq selfcheck-ct` as (function without its package prefix, the rest of the line).
fn findings(o: &common::Out) -> Vec<(String, String)> {
    // status 1 with a finding, 0 with none
    let found = o.stdout.lines().any(|l| !l.contains(" findings, ") && !l.starts_with("note:"));
    assert_eq!(o.status, i32::from(found), "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert!(lines.iter().all(|l| !l.starts_with("note:")), "a seed was lost:\n{}", o.stdout);
    lines
        .iter()
        .filter(|l| !l.contains(" findings, "))
        .map(|l| {
            let (func, rest) = l.split_once(' ').unwrap();
            let at = func.find("slhdsa.").map(|i| i + "slhdsa.".len()).unwrap_or(0);
            (func[at..].to_string(), rest.to_string())
        })
        .collect()
}

/// 9.158 on this module: `siq selfcheck-ct` (the taint check of the optimized SIR) with SK.seed, SK.prf, the private key and the additional randomness as secrets. The seeds meet SHAKE256 only, so the functions that make
/// the secret values and hash them (`hash_to_state`, `hash_long`, `hash1`, `fors_sk_gen`, `wots_pk_gen`, `wots_sign`, `xmss_sign`, the sponge and the lanes) have no finding at all. What it does report is the
/// arithmetic and the branches on the numbers made from the message digest H_msg(R, PK.seed, PK.root, M), a hash of the secret PRF key `SK.prf`, which the checker marks as tainted: the digits of a chain, the leaf and the tree of
/// the hypertree, the leaves of FORS. They are public by design: the signature shows each of them (the verifier recomputes them from R and the message). A finding in a function that is not on that list, or none
/// at all (a check that sees nothing), fails.
#[test]
fn the_taint_check_finds_only_the_numbers_made_from_the_public_digest() {
    let path = common::root().join("compiler/tests/slhdsa/ct/slhdsa.sq");
    let o = common::siq_in(&common::root(), &ct_args(&path, "slhdsa").iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let f = findings(&o);
    assert!(!f.is_empty(), "the check saw nothing:\n{}", o.stdout);
    let allowed = [
        "fors_indices",
        "fors_pk_from_sig",
        "xmss_pk_from_sig",
        "wots_pk_from_sig",
        "wots_digits",
        "chain",
        "fors_sign",
        "xmss_node",
        "fors_node",
        "xmss_sign",
    ];
    for (func, what) in &f {
        assert!(allowed.contains(&func.as_str()), "a finding in the secret path: {func} {what}");
    }
}

/// The mutant: a branch on the first byte of SK.seed in the function that makes the FORS secret values. The check must report it in `fors_sk_gen`, which has no finding without it.
#[test]
fn the_taint_check_reports_a_branch_on_the_seed() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/slhdsa.sq")).unwrap().replace("\r\n", "\n");
    let main = std::fs::read_to_string(common::root().join("compiler/tests/slhdsa/ct/slhdsa.sq")).unwrap().replace("use std.slhdsa", "use pkg.slhdsa\nuse pkg.mldsa");
    let dir = common::scratch("slhdsa-ct-mutant");
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("siq.toml"), "[package]\nname = \"mutant\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\", \"env\", \"rand\"]\n").unwrap();
    std::fs::write(dir.join("src/main.sq"), main.as_bytes()).unwrap();
    let mldsa = std::fs::read_to_string(common::root().join("compiler/std/mldsa.sq")).unwrap().replace("\r\n", "\n");
    std::fs::write(dir.join("src/mldsa.sq"), format!("use std.sha3\nuse std.rand\nuse std.crypto\nuse std.fastk\n{mldsa}")).unwrap();
    let anchor = "let ska=[a[0],a[1],a[2],a[3],6,a[5],0,idx]\n";
    assert_eq!(src.matches(anchor).count(), 1);
    let mutant = src.replace(anchor, "var tw=idx\nif skseed[0]==0{\ntw=idx+1\n}\nlet ska=[a[0],a[1],a[2],a[3],6,a[5],0,tw]\n");
    std::fs::write(dir.join("src/slhdsa.sq"), format!("use std.sha3\nuse std.rand\nuse pkg.mldsa\n{mutant}")).unwrap();
    let args = ct_args(Path::new("src/main.sq"), "mutant.slhdsa");
    let o = common::siq_in(&dir, &args.iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let f = findings(&o);
    assert!(f.iter().any(|(func, what)| func == "fors_sk_gen" && what.contains("a branch on a tainted value")), "{f:?}");
    let _ = std::fs::remove_dir_all(&dir);
}

// ------------------------------------------------------------------ interoperability with OpenSSL 3.5 and node (skipped without SIQ_INTEROP_OPENSSL)

/// The `openssl` that `SIQ_INTEROP_OPENSSL` names, when it lists SLH-DSA (3.5 or later: 3.0 has no post-quantum signatures).
fn openssl() -> Option<String> {
    let cmd = std::env::var("SIQ_INTEROP_OPENSSL").ok().filter(|s| !s.is_empty())?;
    let o = Command::new(&cmd).args(["list", "-signature-algorithms"]).output().ok()?;
    common::text(&o.stdout).contains("SLH-DSA-SHAKE-128s").then_some(cmd)
}

fn run_ok(cmd: &mut Command, what: &str) {
    let o = common::output_within(cmd).unwrap();
    assert_eq!(o.status.code(), Some(0), "{what}: {}{}", common::text(&o.stdout), common::text(&o.stderr));
}

/// The six SHAKE sets against OpenSSL, both ways, with the deterministic and the hedged variant and with and without a context: the key of the three seeds (the public key as OpenSSL writes it), a signature made here is verified
/// by OpenSSL, a signature made by OpenSSL is verified here, and the deterministic signatures of the two are the same bytes. Then node (24, OpenSSL 3.5 inside) verifies ours and signs for us.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn interop_with_openssl() {
    let Some(openssl) = openssl() else {
        eprintln!("skipped: SIQ_INTEROP_OPENSSL does not name an openssl with SLH-DSA (3.5 or later; 3.0 has none)");
        return;
    };
    let dir = package("slhdsa-interop");
    let exe = dir.join(if cfg!(windows) { "interop.exe" } else { "interop" });
    let o = common::siq_in(&dir, &["build", "src/interop.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    run_ok(Command::new(&exe).env("SIQ_INTEROP_DIR", &work).env("SIQ_INTEROP_MODE", "gen"), "interop gen");
    for (nn, pk_size) in [("SHAKE-128s", 32usize), ("SHAKE-128f", 32), ("SHAKE-192s", 48), ("SHAKE-192f", 48), ("SHAKE-256s", 64), ("SHAKE-256f", 64)] {
        let alg = format!("SLH-DSA-{nn}");
        let w = |f: &str| work.join(format!("{nn}.{f}"));
        let seed = std::fs::read_to_string(w("seed.txt")).unwrap();
        run_ok(Command::new(&openssl).args(["genpkey", "-algorithm", &alg, "-pkeyopt", &format!("hexseed:{}", seed.trim()), "-out"]).arg(w("key.pem")), "genpkey");
        run_ok(Command::new(&openssl).args(["pkey", "-pubout", "-outform", "DER", "-in"]).arg(w("key.pem")).arg("-out").arg(w("pub.der")), "pubout der");
        run_ok(Command::new(&openssl).args(["pkey", "-pubout", "-in"]).arg(w("key.pem")).arg("-out").arg(w("pub.pem")), "pubout pem");
        let der = std::fs::read(w("pub.der")).unwrap();
        assert_eq!(der[der.len() - pk_size..], std::fs::read(w("pk")).unwrap()[..], "{alg}: the public key of the seeds differs from OpenSSL's");
        for (sigfile, ctx) in [("sig.det", None), ("sig.hed", None), ("sig.det.ctx", Some("siqod-ctx")), ("sig.hed.ctx", Some("siqod-ctx"))] {
            let mut c = Command::new(&openssl);
            c.args(["pkeyutl", "-verify", "-pubin", "-rawin", "-inkey"]).arg(w("pub.pem")).arg("-in").arg(w("msg")).arg("-sigfile").arg(w(sigfile));
            if let Some(x) = ctx {
                c.args(["-pkeyopt", &format!("context-string:{x}")]);
            }
            run_ok(&mut c, &format!("openssl verifies {alg} {sigfile}"));
        }
        for (out, det, ctx) in [("osig.det", true, None), ("osig.hed", false, None), ("osig.det.ctx", true, Some("siqod-ctx")), ("osig.hed.ctx", false, Some("siqod-ctx"))] {
            let mut c = Command::new(&openssl);
            c.args(["pkeyutl", "-sign", "-rawin", "-inkey"]).arg(w("key.pem")).arg("-in").arg(w("msg")).arg("-out").arg(w(out));
            if det {
                c.args(["-pkeyopt", "deterministic:1"]);
            }
            if let Some(x) = ctx {
                c.args(["-pkeyopt", &format!("context-string:{x}")]);
            }
            run_ok(&mut c, &format!("openssl signs {alg} {out}"));
        }
    }
    let node = std::env::var("SIQ_INTEROP_NODE").unwrap_or_else(|_| "node".to_string());
    let node_has = Command::new(&node).args(["-e", "require('crypto').generateKeyPairSync('slh-dsa-shake-128f')"]).output().is_ok_and(|o| o.status.success());
    if node_has {
        let script = common::root().join("compiler/tests/slhdsa/interop_node.mjs");
        let o = common::output_within(Command::new(&node).arg(script).arg(&work)).unwrap();
        assert_eq!(o.status.code(), Some(0), "{}{}", common::text(&o.stdout), common::text(&o.stderr));
        assert_eq!(common::text(&o.stdout).matches(": ok").count(), 18, "{}", common::text(&o.stdout));
    } else {
        eprintln!("skipped: no node with SLH-DSA (node 24 has it; `SIQ_INTEROP_NODE` names another)");
    }
    let ran = common::output_within(Command::new(&exe).env("SIQ_INTEROP_DIR", &work).env("SIQ_INTEROP_MODE", "verify")).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(0), "{out}{}", common::text(&ran.stderr));
    assert!(!out.contains("FAIL"), "{out}");
    assert_eq!(out.matches(": ok").count(), if node_has { 36 } else { 30 }, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
