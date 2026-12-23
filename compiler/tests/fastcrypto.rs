//! The bulk kernels of the interpreter (item 9.573: `fastk.sys_run`, `selfhost/src/hostcrypto.sq`): the package `tests/fastcrypto` computes Keccak, ChaCha20, Poly1305,
//! the field of Curve25519, SHA-256 and SHA-512, the modular arithmetic of ECDSA and the transforms of ML-DSA with the kernels and again with `crypto.use_hardware(false)` (the portable code of the library)
//! and compares the bytes; the known answers of FIPS 180 and 202, RFC 7748, 8032 and 8439 hold on both paths. The same tests run natively, where there are no kernels and both runs are the portable code.

mod common;

use std::path::{Path, PathBuf};

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join("compiler/tests/fastcrypto"), &dir);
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
fn kernels_and_portable_code_agree_on_the_interpreter() {
    let dir = package("fastcrypto-interp");
    let o = common::siq_in(&dir, &["test", "src/main.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let passed: usize = o.stdout.lines().rev().find(|l| l.contains(" passed, ")).unwrap().split(' ').next().unwrap().parse().unwrap();
    assert!(passed >= 9, "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The kernels are what makes the interpreter fast: the AEAD over 256 KiB takes about 30 ms with them and about 5 s without; the margin is for a loaded machine.
#[test]
fn the_interpreter_runs_the_kernels() {
    let dir = package("fastcrypto-speed");
    let o = common::siq_in(&dir, &["run", "src/speed.sq"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert_eq!(o.stdout.replace("\r\n", "\n"), "fast: true\nportable path still runs: true\n");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Natively there are no kernels (`fastk.sys_on(0)` is 0): the tests run in a native program and pass on the portable code, and the program of the speed check builds for every target.
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_same_tests_pass_natively_and_every_target_builds() {
    let dir = package("fastcrypto-native");
    let o = common::siq_in(&dir, &["test", "src/main.sq", "--coverage", "--native"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    for target in ["linux", "linux-arm64", "linux-riscv64", "macos", "wasm"] {
        let out = dir.join(format!("speed-{target}"));
        let b = common::siq_in(&dir, &["build", "src/speed.sq", "--target", target, "-o", &out.to_string_lossy()]);
        assert_eq!(b.status, 0, "{target}: {}{}", b.stdout, b.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Item 9.625 (F-011): the arguments of `fastk.sys_run` are checked without arithmetic that can overflow (`n + 256` was `n > len - 256`), so a call at the edge of `Int`
/// ends with the argument error the library documents, or answers, and never with a trap of the compiler's own code. `src/boundary.sq OP V N` makes one call (lists filled with V, count N).
#[test]
fn the_kernels_refuse_the_edges_of_int_with_their_own_error() {
    let dir = package("fastcrypto-edges");
    let max = i64::MAX;
    let mut cases: Vec<(u32, i64, i64)> = vec![];
    for op in (1..=11u32).chain([15, 16]) {
        for v in [0, 1, 255, 4294967296, max, i64::MIN, -1] {
            cases.push((op, v, 0));
        }
        for n in [-1, 4294967295, 4294967296, max - 255, max - 10, max, i64::MIN] {
            cases.push((op, 0, n));
        }
    }
    cases.push((99, 0, 0));
    let results = common::parallel(&cases, |&(op, v, n)| {
        let o = common::siq_in(&dir, &["run", "src/boundary.sq", "--", &op.to_string(), &v.to_string(), &n.to_string()]);
        (op, v, n, o.status, o.stdout, o.stderr)
    });
    for (op, v, n, status, out, err) in results {
        let what = format!("op {op}, value {v}, n {n}: status {status}\n{out}{err}");
        match status {
            0 => assert!(out.starts_with("ok "), "{what}"),
            101 => {
                let errors: Vec<&str> = err.lines().filter(|l| l.starts_with("error")).collect();
                assert!(errors.len() == 1 && errors[0].starts_with("error: fastk.sys_run: "), "{what}");
                assert!(!err.contains("interp.sq") && !err.contains("overflow"), "{what}");
            }
            _ => panic!("{what}"),
        }
    }
    let o = common::siq_in(&dir, &["run", "src/boundary.sq", "--", "7", "0", &(i64::MAX - 10).to_string()]);
    assert_eq!(o.status, 101);
    assert!(o.stderr.contains("fastk.sys_run: the polynomial is out of the list"), "{}", o.stderr);
    let _ = std::fs::remove_dir_all(&dir);
}
