//! `std.mldsa` (item 9.481): the package `tests/mldsa` has the test blocks (`src/mldsa_cases.sq`: the known answers of NIST ACVP that are in the repository, the building blocks of FIPS 204 against plain
//! definitions, the samplers bit by bit, round trips, the pre-hash interface for every hash, every kind of wrong input) and a program (`src/main.sq`) that checks Power2Round, Decompose and UseHint
//! against the definitions for every residue modulo q, runs round trips and runs the large files of NIST ACVP (`SIQ_ACVP_DIR`) and of Wycheproof (`SIQ_WYCHEPROOF_DIR`) natively; `src/kat.sq`
//! prints the known answers of the repository's own vectors and the lines are the same on the interpreter, natively and on wasm. The large files are not in the repository: without the variables the program
//! says so and these tests check only that it says so; with them, every kind of test must pass, and the counts are those of the files. The taint check (9.158) and its mutants, and the interoperability with
//! OpenSSL 3.5 (`SIQ_INTEROP_OPENSSL`, skipped when it is not set), are the last tests.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/mldsa"), &dir);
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
    let dir = package("mldsa-cases");
    let o = common::siq_in(&dir, &["test", "src/mldsa_cases.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let passed: usize = o.stdout.lines().rev().find(|l| l.contains(" passed, ")).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(passed >= 17, "{}", o.stdout);
}

/// The lines the program prints, and how many tests each kind has (the arithmetic checks, and the files of ACVP vsId 42 and of Wycheproof v1).
const EXPECTED: &[(&str, u32)] = &[
    ("decompose equals the definition for every residue modulo q (ML-DSA-44, exhaustive)", 1),
    ("decompose equals the definition for every residue modulo q (ML-DSA-65, exhaustive)", 1),
    ("make_hint equals the definition (ML-DSA-44, 400,000 pairs)", 1),
    ("make_hint equals the definition (ML-DSA-65, 400,000 pairs)", 1),
    ("ntt, pointwise product and inverse equal the school-book product modulo X^256 + 1 (40 pairs)", 1),
    ("power2round equals the definition for every residue modulo q (exhaustive)", 1),
    ("reduce equals x % q for numbers below 2^50 (random, around every multiple of q, powers of two)", 1),
    ("rej_bounded_poly equals the bit-by-bit text (2,000 seeds, eta 2 and 4)", 1),
    ("round trip ML-DSA-44 (keygen, sign, verify, a changed byte of signature, message and context)", 60),
    ("round trip ML-DSA-65 (keygen, sign, verify, a changed byte of signature, message and context)", 60),
    ("round trip ML-DSA-87 (keygen, sign, verify, a changed byte of signature, message and context)", 60),
    ("use_hint equals the definition for every residue modulo q (ML-DSA-44, both hint values, exhaustive)", 1),
    ("use_hint equals the definition for every residue modulo q (ML-DSA-65, both hint values, exhaustive)", 1),
    ("acvp ML-DSA-keyGen-FIPS204 ML-DSA-44 keyGen", 25),
    ("acvp ML-DSA-keyGen-FIPS204 ML-DSA-65 keyGen", 25),
    ("acvp ML-DSA-keyGen-FIPS204 ML-DSA-87 keyGen", 25),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 external preHash deterministic", 11),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 external preHash hedged", 12),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 external pure deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 external pure hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 internal external mu deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 internal external mu hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 internal internal deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 internal internal hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 external preHash deterministic", 10),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 external preHash hedged", 11),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 external pure deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 external pure hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 internal external mu deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 internal external mu hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 internal internal deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 internal internal hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 external preHash deterministic", 12),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 external preHash hedged", 12),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 external pure deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 external pure hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 internal external mu deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 internal external mu hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 internal internal deterministic", 15),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 internal internal hedged", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external preHash deterministic (expanded)", 12),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external preHash deterministic (seed)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external preHash hedged (expanded)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external preHash hedged (seed)", 12),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external pure deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external pure deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external pure hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 external pure hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal external mu deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal external mu deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal external mu hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal external mu hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal internal deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal internal deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal internal hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 internal internal hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external preHash deterministic (expanded)", 12),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external preHash deterministic (seed)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external preHash hedged (expanded)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external preHash hedged (seed)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external pure deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external pure deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external pure hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 external pure hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal external mu deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal external mu deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal external mu hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal external mu hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal internal deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal internal deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal internal hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 internal internal hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external preHash deterministic (expanded)", 12),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external preHash deterministic (seed)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external preHash hedged (expanded)", 12),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external preHash hedged (seed)", 11),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external pure deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external pure deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external pure hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 external pure hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal external mu deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal external mu deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal external mu hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal external mu hedged (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal internal deterministic (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal internal deterministic (seed)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal internal hedged (expanded)", 15),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 internal internal hedged (seed)", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 external preHash", 11),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 external pure", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 internal external mu", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 internal internal", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 external preHash", 12),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 external pure", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 internal external mu", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 internal internal", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 external preHash", 10),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 external pure", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 internal external mu", 15),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 internal internal", 15),
    ("wycheproof mldsa_44_sign_noseed_test", 73),
    ("wycheproof mldsa_44_sign_seed_test", 86),
    ("wycheproof mldsa_44_verify_test", 180),
    ("wycheproof mldsa_65_sign_noseed_test", 78),
    ("wycheproof mldsa_65_sign_seed_test", 105),
    ("wycheproof mldsa_65_verify_test", 210),
    ("wycheproof mldsa_87_sign_noseed_test", 69),
    ("wycheproof mldsa_87_sign_seed_test", 96),
    ("wycheproof mldsa_87_verify_test", 241),
];

/// The ACVP tests that carry a hash `std.crypto` does not have (SHA-224, SHA-512/224, SHA-512/256): the program counts them as skipped, per file, set and hash.
const SKIPPED: &[(&str, u32)] = &[
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 preHash with SHA2-224", 2),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 preHash with SHA2-512/224", 3),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-44 preHash with SHA2-512/256", 2),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 preHash with SHA2-224", 3),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 preHash with SHA2-512/224", 3),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-65 preHash with SHA2-512/256", 3),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 preHash with SHA2-224", 2),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 preHash with SHA2-512/224", 2),
    ("acvp ML-DSA-sigGen-FIPS204 ML-DSA-87 preHash with SHA2-512/256", 2),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 preHash with SHA2-224", 6),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 preHash with SHA2-512/224", 4),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-44 preHash with SHA2-512/256", 4),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 preHash with SHA2-224", 6),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 preHash with SHA2-512/224", 4),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-65 preHash with SHA2-512/256", 5),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 preHash with SHA2-224", 4),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 preHash with SHA2-512/224", 5),
    ("acvp ML-DSA-sigGen-FIPS204-tr1 ML-DSA-87 preHash with SHA2-512/256", 5),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 preHash with SHA2-224", 2),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 preHash with SHA2-512/224", 1),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-44 preHash with SHA2-512/256", 1),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 preHash with SHA2-224", 1),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 preHash with SHA2-512/224", 1),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-65 preHash with SHA2-512/256", 1),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 preHash with SHA2-224", 2),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 preHash with SHA2-512/224", 1),
    ("acvp ML-DSA-sigVer-FIPS204 ML-DSA-87 preHash with SHA2-512/256", 2),
];

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_vector_files_pass_natively_or_are_skipped_with_a_message() {
    let dir = package("mldsa-vectors");
    let exe = dir.join(if cfg!(windows) { "vectors.exe" } else { "vectors" });
    let o = common::siq_in(&dir, &["build", "src/main.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let acvp = std::env::var_os("SIQ_ACVP_DIR").filter(|v| Path::new(v).is_dir());
    let wyche = std::env::var_os("SIQ_WYCHEPROOF_DIR").filter(|v| Path::new(v).is_dir());
    let mut cmd = std::process::Command::new(&exe);
    cmd.env_remove("SIQ_ACVP_DIR").env_remove("SIQ_WYCHEPROOF_DIR");
    if let Some(v) = &acvp {
        cmd.env("SIQ_ACVP_DIR", v);
    }
    if let Some(v) = &wyche {
        cmd.env("SIQ_WYCHEPROOF_DIR", v);
    }
    let ran = common::output_within(&mut cmd).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!((ran.status.code(), common::text(&ran.stderr)), (Some(0), String::new()), "{out}");
    assert!(out.ends_with("done\n"), "{out}");
    assert!(!out.contains("FAIL"), "{out}");
    let own = |n: &str| !n.starts_with("acvp") && !n.starts_with("wycheproof");
    for (name, n) in EXPECTED.iter().filter(|(n, _)| own(n)) {
        assert!(out.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{out}");
    }
    match &acvp {
        None => {
            assert!(out.contains("skipped: SIQ_ACVP_DIR is not set"), "{out}");
            eprintln!("skipped: SIQ_ACVP_DIR is not set, the NIST ACVP files for ML-DSA are not run (the vectors in the repository are)");
        }
        Some(_) => {
            for (name, n) in EXPECTED.iter().filter(|(n, _)| n.starts_with("acvp")) {
                assert!(out.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{out}");
            }
            for (name, n) in SKIPPED {
                assert!(out.contains(&format!("skipped {name}: {n} tests")), "missing or wrong skip line: {name} ({n})\n{out}");
            }
        }
    }
    match &wyche {
        None => {
            assert!(out.contains("skipped: SIQ_WYCHEPROOF_DIR is not set"), "{out}");
            eprintln!("skipped: SIQ_WYCHEPROOF_DIR is not set, the Wycheproof files for ML-DSA are not run");
        }
        Some(_) => {
            for (name, n) in EXPECTED.iter().filter(|(n, _)| n.starts_with("wycheproof")) {
                assert!(out.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{out}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing in `std.mldsa` divides or takes a remainder: the reduction modulo q is a fold and a masked subtraction, and Power2Round, Decompose and HighBits are masks, a multiplication by a constant and shifts,
/// so no division by a number that depends on a secret can be there (the machine code of the Linux build was read for `div` and `idiv` too, see the Log of item 9.481). The check reads the source: a `/` or a
/// `%` outside comments, strings and doc comments is a failure.
#[test]
fn the_module_has_no_division_and_no_remainder() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/mldsa.sq")).unwrap().replace("\r\n", "\n");
    for (i, line) in src.lines().enumerate() {
        let code = line.split("//").next().unwrap();
        let mut in_str = false;
        for c in code.chars() {
            match c {
                '"' => in_str = !in_str,
                '/' | '%' if !in_str => panic!("mldsa.sq line {}: `{c}` in `{line}`", i + 1),
                _ => {}
            }
        }
    }
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/mldsa/expected.txt")).unwrap().replace("\r\n", "\n")
}

/// The lines of `src/kat.sq` (the known answers of ACVP in the repository) are the same on the interpreter, natively and on wasm.
#[test]
fn the_known_answers_are_the_same_on_the_interpreter() {
    let dir = package("mldsa-kat-interp");
    let o = common::siq_in(&dir, &["run", "src/kat.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(o.stdout.replace("\r\n", "\n"), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_known_answers_are_the_same_natively() {
    let dir = package("mldsa-kat-native");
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
    let dir = package("mldsa-kat-wasm");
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

// ------------------------------------------------------------------ the taint check (9.158)

/// The seeds: the seed `xi` of `keygen`, the private key and `rnd` of `sign_core` (everything under `sign`, `sign_mu`, `sign_internal` and `sign_prehash` goes through it), and the private key of `check_sk`.
/// `prefix` is `mldsa` for the library module and `NAME.mldsa` for a copy of it in a package (the mutants).
fn ct_args(program: &Path, prefix: &str) -> Vec<String> {
    let mut args: Vec<String> = vec!["selfcheck-ct".into(), program.to_string_lossy().into_owned(), "--only-seeds".into()];
    for s in ["keygen:1", "sign_core:1", "sign_core:3", "check_sk:0"] {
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
            let at = func.find("mldsa.").map(|i| i + "mldsa.".len()).unwrap_or(0);
            (func[at..].to_string(), rest.to_string())
        })
        .collect()
}

/// 9.158 on this module: `siq selfcheck-ct` (the taint check of the optimized SIR) with the seed, the private key and the random value as secrets. Everything it finds is a decision that is public by design and
/// that the checker has no way to know (a declassification it cannot say yet): `check_sk` (whether the key is valid), the two rejections of the signing loop (`sign_core`: the standard's lines 23 and 28 of
/// Algorithm 7), the rejection of half bytes of `s1` and `s2` (`rej_bounded_poly_at`), and what is made from the public seed or the public hash `c~` (`rej_ntt_poly_at`, `sample_in_ball`, `hint_pack`). A finding in
/// any other function, a finding of another kind than a branch (except the indices of `sample_in_ball`), more than two in `sign_core`, or none at all (a check that sees nothing) fails.
#[test]
fn the_taint_check_finds_only_the_decisions_that_are_public_by_design() {
    let path = common::root().join("compiler/tests/mldsa/ct/mldsa.sq");
    let o = common::siq_in(&common::root(), &ct_args(&path, "mldsa").iter().map(|s| s.as_str()).collect::<Vec<_>>());
    let f = findings(&o);
    assert!(!f.is_empty(), "the check saw nothing:\n{}", o.stdout);
    let allowed = ["check_sk", "sign_core", "rej_bounded_poly_at", "rej_ntt_poly_at", "sample_in_ball", "hint_pack"];
    for (func, what) in &f {
        assert!(allowed.contains(&func.as_str()), "a finding in the secret path: {func} {what}");
        if func != "sample_in_ball" {
            assert!(what.ends_with("a branch on a tainted value"), "a finding that is not a branch: {func} {what}");
        }
    }
    let in_core = f.iter().filter(|(func, _)| func == "sign_core").count();
    assert_eq!(in_core, 2, "the signing loop has two decisions (the checks of z and r0, of ct0 and the hint): {in_core}\n{}", o.stdout);
}

/// The mutants: the module is copied into a package with one change that a constant-time implementation must not have, and the check must report it (`siq selfcheck-ct` on the package, the seeds named after it).
/// (1) a branch on a coefficient of `s1` inside the transform, (2) a remainder in the reduction (the division by a number of a secret's size), (3) an early exit on the first coefficient of `z` that is out of range
/// (the rejection done as a branch on each coordinate and not as a mask over all of them).
#[test]
fn the_taint_check_reports_the_mutants() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/mldsa.sq")).unwrap().replace("\r\n", "\n");
    let main = std::fs::read_to_string(common::root().join("compiler/tests/mldsa/ct/mldsa.sq")).unwrap().replace("use std.mldsa", "use pkg.mldsa");
    let run = |tag: &str, mutate: &dyn Fn(String) -> String| -> Vec<(String, String)> {
        let dir = common::scratch(tag);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("siq.toml"), "[package]\nname = \"mutant\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\", \"env\", \"rand\"]\n").unwrap();
        std::fs::write(dir.join("src/main.sq"), main.as_bytes()).unwrap();
        let module = format!("use std.sha3\nuse std.rand\nuse std.crypto\nuse std.fastk\n{}", mutate(src.clone()));
        std::fs::write(dir.join("src/mldsa.sq"), module).unwrap();
        let args = ct_args(Path::new("src/main.sq"), "mutant.mldsa");
        let o = common::siq_in(&dir, &args.iter().map(|s| s.as_str()).collect::<Vec<_>>());
        let f = findings(&o);
        let _ = std::fs::remove_dir_all(&dir);
        f
    };
    let count = |f: &[(String, String)], name: &str| f.iter().filter(|(func, _)| func == name).count();
    let replace = |s: String, from: &str, to: &str| -> String {
        assert_eq!(s.matches(from).count(), 1, "the mutant's anchor is not unique: {from}");
        s.replace(from, to)
    };
    // the copy of the module in a package must show what the library module shows
    let base = run("mldsa-ct-base", &|s| s);
    assert_eq!(count(&base, "ntt_at"), 0);
    assert_eq!(count(&base, "red"), 0);
    assert_eq!(count(&base, "sign_core"), 2);
    // (1) a branch on a coefficient of s1 in the transform
    let m1 = run("mldsa-ct-m1", &|s| {
        replace(s, "f[o+j]=mldsa.addq(a,t)\n", "if a==0{\nf[o+j]=t\n}else{\nf[o+j]=mldsa.addq(a,t)\n}\n")
    });
    assert!(count(&m1, "ntt_at") > 0, "{m1:?}");
    // (2) a remainder by q where the fold is
    let m2 = run("mldsa-ct-m2", &|s| replace(s, "mldsa.csubq(mldsa.fold(mldsa.fold(mldsa.fold(x))))", "x%8380417"));
    assert!(m2.iter().any(|(func, what)| func == "red" && what.contains("division or remainder")), "{m2:?}");
    // (3) an early exit on the first coordinate of z that is out of range
    let m3 = run("mldsa-ct-m3", &|s| {
        replace(
            s,
            "bad=bad|((bz-1).wrap_sub(mldsa.abs_m(mldsa.center(v))))\n",
            "if mldsa.abs_m(mldsa.center(v))>=bz{\nbad=-1\nbreak\n}\n",
        )
    });
    assert!(count(&m3, "sign_core") > 2, "{m3:?}");
}

// ------------------------------------------------------------------ interoperability with OpenSSL 3.5 (skipped without SIQ_INTEROP_OPENSSL)

/// The `openssl` that `SIQ_INTEROP_OPENSSL` names, when it lists ML-DSA (3.5 or later: 3.0 has no post-quantum signatures).
fn openssl() -> Option<String> {
    let cmd = std::env::var("SIQ_INTEROP_OPENSSL").ok().filter(|s| !s.is_empty())?;
    let o = Command::new(&cmd).args(["list", "-signature-algorithms"]).output().ok()?;
    common::text(&o.stdout).contains("ML-DSA-44").then_some(cmd)
}

fn run_ok(cmd: &mut Command, what: &str) {
    let o = common::output_within(cmd).unwrap();
    assert_eq!(o.status.code(), Some(0), "{what}: {}{}", common::text(&o.stdout), common::text(&o.stderr));
}

/// ML-DSA-44, -65 and -87 against OpenSSL, both ways, with the deterministic and the hedged variant and with and without a context: the key of a seed (the public key as OpenSSL writes it), a signature
/// made here is verified by OpenSSL, a signature made by OpenSSL is verified here, and the deterministic signatures of the two are the same bytes.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn interop_with_openssl() {
    let Some(openssl) = openssl() else {
        eprintln!("skipped: SIQ_INTEROP_OPENSSL does not name an openssl with ML-DSA (3.5 or later; 3.0 has none)");
        return;
    };
    let dir = package("mldsa-interop");
    let exe = dir.join(if cfg!(windows) { "interop.exe" } else { "interop" });
    let o = common::siq_in(&dir, &["build", "src/interop.sq", "-o", &exe.to_string_lossy()]);
    assert_eq!(o.status, 0, "{}", o.stderr);
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    run_ok(Command::new(&exe).env("SIQ_INTEROP_DIR", &work).env("SIQ_INTEROP_MODE", "gen"), "interop gen");
    for (nn, size) in [("44", 1312usize), ("65", 1952), ("87", 2592)] {
        let alg = format!("ML-DSA-{nn}");
        let w = |f: &str| work.join(format!("{nn}.{f}"));
        let seed = std::fs::read_to_string(w("seed.txt")).unwrap();
        run_ok(Command::new(&openssl).args(["genpkey", "-algorithm", &alg, "-pkeyopt", &format!("hexseed:{}", seed.trim()), "-out"]).arg(w("key.pem")), "genpkey");
        run_ok(Command::new(&openssl).args(["pkey", "-pubout", "-outform", "DER", "-in"]).arg(w("key.pem")).arg("-out").arg(w("pub.der")), "pubout der");
        run_ok(Command::new(&openssl).args(["pkey", "-pubout", "-in"]).arg(w("key.pem")).arg("-out").arg(w("pub.pem")), "pubout pem");
        let der = std::fs::read(w("pub.der")).unwrap();
        assert_eq!(der[der.len() - size..], std::fs::read(w("pk")).unwrap()[..], "{alg}: the public key of the seed differs from OpenSSL's");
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
    // node (24 with OpenSSL 3.5) as a second peer, when it has ML-DSA: it verifies what was made here and writes a signature of its own
    let node = std::env::var("SIQ_INTEROP_NODE").unwrap_or_else(|_| "node".to_string());
    let node_has = Command::new(&node).args(["-e", "require('crypto').generateKeyPairSync('ml-dsa-44')"]).output().is_ok_and(|o| o.status.success());
    if node_has {
        let script = common::root().join("compiler/tests/mldsa/interop_node.mjs");
        let o = common::output_within(Command::new(&node).arg(script).arg(&work)).unwrap();
        assert_eq!(o.status.code(), Some(0), "{}{}", common::text(&o.stdout), common::text(&o.stderr));
        assert_eq!(common::text(&o.stdout).matches(": ok").count(), 12, "{}", common::text(&o.stdout));
    } else {
        eprintln!("skipped: no node with ML-DSA (node 24 has it; `SIQ_INTEROP_NODE` names another)");
    }
    let ran = common::output_within(Command::new(&exe).env("SIQ_INTEROP_DIR", &work).env("SIQ_INTEROP_MODE", "verify")).unwrap();
    let out = common::text(&ran.stdout);
    assert_eq!(ran.status.code(), Some(0), "{out}{}", common::text(&ran.stderr));
    assert!(!out.contains("FAIL"), "{out}");
    assert_eq!(out.matches(": ok").count(), if node_has { 18 } else { 15 }, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
