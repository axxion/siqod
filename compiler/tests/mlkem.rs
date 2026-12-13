//! `std.mlkem` (item 9.444): the package `tests/mlkem` has the test blocks (`src/mlkem_cases.sq`: the known answers of NIST ACVP that are in the repository, SHA-3 and SHAKE against hashlib's
//! bytes, the transform, the product, the compression and the samplers against plain definitions, round trips, implicit rejection, every kind of wrong input) and a program
//! (`src/main.sq`) that checks the reduction against the remainder for every number it is made for, runs 3,000 round trips and runs the large files of NIST ACVP (`SIQ_ACVP_DIR`) and of Wycheproof
//! (`SIQ_WYCHEPROOF_DIR`) natively; `src/kat.sq` prints the known answers of the repository's own vectors and the lines are the same on the interpreter, natively and on wasm. The large files are not in the repository: without the
//! variables the program says so and these tests check only that it says so; with them, every kind of test must pass, and the counts are those of the files.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/mlkem"), &dir);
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
    let dir = package("mlkem-cases");
    let o = common::siq_in(&dir, &["test", "src/mlkem_cases.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let passed: usize = o.stdout.lines().rev().find(|l| l.contains(" passed, ")).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(passed >= 20, "{}", o.stdout);
}

/// The lines the program prints for the large files, and how many tests each kind has in them (the numbers of the files of ACVP vsId 42 and of Wycheproof v1).
const EXPECTED: &[(&str, u32)] = &[
    ("reduce equals x % 3329 for every x below 2^28 (exhaustive)", 1),
    ("round trip ML-KEM-512 (keygen, encaps, decaps, one changed byte)", 1000),
    ("round trip ML-KEM-768 (keygen, encaps, decaps, one changed byte)", 1000),
    ("round trip ML-KEM-1024 (keygen, encaps, decaps, one changed byte)", 1000),
    ("acvp ML-KEM-keyGen-FIPS203 ML-KEM-512 keyGen", 25),
    ("acvp ML-KEM-keyGen-FIPS203 ML-KEM-768 keyGen", 25),
    ("acvp ML-KEM-keyGen-FIPS203 ML-KEM-1024 keyGen", 25),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-512 encapsulation", 25),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-768 encapsulation", 25),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-1024 encapsulation", 25),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-512 decapsulation", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-768 decapsulation", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-1024 decapsulation", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-512 encapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-768 encapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-1024 encapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-512 decapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-768 decapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203 ML-KEM-1024 decapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-512 decapsulation (seed)", 15),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-768 decapsulation (seed)", 15),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-1024 decapsulation (seed)", 15),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-512 decapsulation (expanded)", 27),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-768 decapsulation (expanded)", 27),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-1024 decapsulation (expanded)", 27),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-512 encapsulation", 25),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-768 encapsulation", 25),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-1024 encapsulation", 25),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-512 encapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-768 encapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-1024 encapsulationKeyCheck", 10),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-512 decapsulationKeyCheck (expanded)", 10),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-768 decapsulationKeyCheck (expanded)", 10),
    ("acvp ML-KEM-encapDecap-FIPS203-tr1 ML-KEM-1024 decapsulationKeyCheck (expanded)", 10),
    ("wycheproof mlkem_512_test", 200),
    ("wycheproof mlkem_768_test", 201),
    ("wycheproof mlkem_1024_test", 202),
    ("wycheproof mlkem_512_encaps_test", 261),
    ("wycheproof mlkem_768_encaps_test", 265),
    ("wycheproof mlkem_1024_encaps_test", 269),
    ("wycheproof mlkem_512_keygen_seed_test", 100),
    ("wycheproof mlkem_768_keygen_seed_test", 100),
    ("wycheproof mlkem_1024_keygen_seed_test", 100),
    ("wycheproof mlkem_512_semi_expanded_decaps_test", 9),
    ("wycheproof mlkem_768_semi_expanded_decaps_test", 9),
    ("wycheproof mlkem_1024_semi_expanded_decaps_test", 9),
];

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_vector_files_pass_natively_or_are_skipped_with_a_message() {
    let dir = package("mlkem-vectors");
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
    for (name, n) in EXPECTED.iter().filter(|(n, _)| n.starts_with("reduce") || n.starts_with("round trip")) {
        assert!(out.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{out}");
    }
    match &acvp {
        None => {
            assert!(out.contains("skipped: SIQ_ACVP_DIR is not set"), "{out}");
            eprintln!("skipped: SIQ_ACVP_DIR is not set, the NIST ACVP files for ML-KEM are not run (the vectors in the repository are)");
        }
        Some(_) => {
            for (name, n) in EXPECTED.iter().filter(|(n, _)| n.starts_with("acvp")) {
                assert!(out.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{out}");
            }
        }
    }
    match &wyche {
        None => {
            assert!(out.contains("skipped: SIQ_WYCHEPROOF_DIR is not set"), "{out}");
            eprintln!("skipped: SIQ_WYCHEPROOF_DIR is not set, the Wycheproof files for ML-KEM are not run");
        }
        Some(_) => {
            for (name, n) in EXPECTED.iter().filter(|(n, _)| n.starts_with("wycheproof")) {
                assert!(out.contains(&format!("ok {name}: {n} passed, 0 failed\n")), "missing or wrong: {name} ({n})\n{out}");
            }
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Nothing in `std.mlkem` divides or takes a remainder: the reduction modulo 3329, the compression and the decompression are multiplications and shifts by constants, so no
/// division by a number that depends on a secret can be there (the machine code of the Linux build was read for `div` and `idiv` too, see the Log of item 9.444). The check reads the
/// source: a `/` or a `%` outside comments, strings and doc comments is a failure.
#[test]
fn the_module_has_no_division_and_no_remainder() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/mlkem.sq")).unwrap().replace("\r\n", "\n");
    for (i, line) in src.lines().enumerate() {
        let code = line.split("//").next().unwrap();
        let mut in_str = false;
        for c in code.chars() {
            match c {
                '"' => in_str = !in_str,
                '/' | '%' if !in_str => panic!("mlkem.sq line {}: `{c}` in `{line}`", i + 1),
                _ => {}
            }
        }
    }
}

/// The Keccak permutation of `mlkem.sq` is the text `compiler/tests/tools/gen_keccak.py` writes (the script is run by hand: `python compiler/tests/tools/gen_keccak.py --check`),
/// so that a change to the generated region without the script is seen: the region is between its two marks and has 24 lanes of locals and the 24 constants.
#[test]
fn the_keccak_region_is_marked_and_whole() {
    let src = std::fs::read_to_string(common::root().join("compiler/std/mlkem.sq")).unwrap().replace("\r\n", "\n");
    let a = src.find("// BEGIN generated by compiler/tests/tools/gen_keccak.py").expect("begin mark");
    let b = src.find("// END generated by compiler/tests/tools/gen_keccak.py").expect("end mark");
    let region = &src[a..b];
    assert_eq!(region.matches("\nvar a").count(), 25);
    assert_eq!(region.matches("\nst[").count(), 25);
    let rc = region.lines().find(|l| l.starts_with("const KECCAK_RC")).unwrap();
    assert_eq!(rc.matches(',').count(), 23);
}

fn expected() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/mlkem/expected.txt")).unwrap().replace("\r\n", "\n")
}

/// The lines of `src/kat.sq` (the known answers of ACVP in the repository, and the SHA-3 cases) are the same on the interpreter, natively and on wasm.
#[test]
fn the_known_answers_are_the_same_on_the_interpreter() {
    let dir = package("mlkem-kat-interp");
    let o = common::siq_in(&dir, &["run", "src/kat.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""));
    assert_eq!(o.stdout.replace("\r\n", "\n"), expected());
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn the_known_answers_are_the_same_natively() {
    let dir = package("mlkem-kat-native");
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
    let dir = package("mlkem-kat-wasm");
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

/// 9.158 on this module: `siq selfcheck-ct` (the taint check of the optimized SIR) with the seeds, the message and the keys, reports nothing in the secret path. Its findings are in
/// `check_ek`, `ek_modulus_ok` and `sample_ntt_at`: they handle the encapsulation key and its public seed `rho`, which the check sees as tainted because they are made from the seed `d`
/// (a declassification the checker has no way to say yet). A finding anywhere else, or none at all (a check that sees nothing), fails.
#[test]
fn the_taint_check_finds_nothing_in_the_secret_path() {
    let path = common::root().join("compiler/tests/mlkem/ct/mlkem.sq");
    let mut args: Vec<String> = vec!["selfcheck-ct".into(), path.to_string_lossy().into_owned(), "--only-seeds".into()];
    for s in ["mlkem.keygen:1", "mlkem.keygen:2", "mlkem.encaps:1", "mlkem.kpke_keygen:1", "mlkem.kpke_encrypt:2", "mlkem.kpke_encrypt:3", "mlkem.kpke_decrypt:0"] {
        args.push("--seed".into());
        args.push(s.into());
    }
    let refs: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    let o = common::siq_in(&common::root(), &refs);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let lines: Vec<&str> = o.stdout.lines().collect();
    assert!(lines.iter().all(|l| !l.starts_with("note:")), "a seed was lost:\n{}", o.stdout);
    let findings: Vec<&&str> = lines.iter().filter(|l| l.starts_with("mlkem.")).collect();
    assert!(!findings.is_empty(), "the check saw nothing:\n{}", o.stdout);
    for f in findings {
        assert!(["mlkem.check_ek ", "mlkem.ek_modulus_ok ", "mlkem.sample_ntt_at "].iter().any(|p| f.starts_with(p)), "a finding in the secret path: {f}");
    }
}
