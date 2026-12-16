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
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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
