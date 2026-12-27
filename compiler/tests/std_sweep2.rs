//! The extreme-argument sweep of the standard library, round 11, sweep 2: the accessors of `std.window` asked before a window was opened (they read the
//! state through address 0), the length and work contracts of `std.crypto` (an AES key of 3 bytes or of a mebibyte, a key for Poly1305, the cost of a
//! password hash, `pbkdf2`, `scrypt`, `argon2`), the overflow of `Int.abs`, `gcd`, `pow`, `Float.powi` and the start positions of `find_byte`, `Bytes.find` and
//! `hash.xxh64_range`. The package `tests/std_sweep2` has a `test` block per function (`src/sweep.sq`: run by `siq test`, and by `siq test --native` as native
//! programs) and the calls that still trap (`src/traps.sq`): each ends the program with status 101 and the message of the table below, on the interpreter and natively.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

const PKG: &str = "compiler/tests/std_sweep2";

fn package(tag: &str) -> PathBuf {
    let dir = common::scratch(tag);
    copy(&common::root().join(PKG), &dir);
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
fn every_fixed_function_answers_on_the_interpreter() {
    let dir = package("std-sweep2-test");
    let o = common::siq_in(&dir, &["test", "src/sweep.sq", "--jobs", "4"]);
    assert_eq!((o.status, o.stderr.as_str()), (0, ""), "{}", o.stdout);
    assert!(o.stdout.contains(" passed, 0 failed"), "{}", o.stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn every_fixed_function_answers_natively() {
    let dir = package("std-sweep2-native");
    let o = common::siq_in(&dir, &["test", "--native", "src/sweep.sq", "--jobs", "4"]);
    assert_eq!(o.status, 0, "{}{}", o.stdout, o.stderr);
    let all = format!("{}{}", o.stdout, o.stderr);
    assert!(all.contains(" passed, 0 failed") && all.contains("tests ran natively") && all.contains("0 ran on the interpreter"), "{all}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// (case number of `src/traps.sq`, the message the call traps with).
const TRAPS: &[(u32, &str)] = &[
    (1, "crypto.aes_encrypt: the key has 3 bytes, AES takes 16, 24 or 32"),
    (2, "crypto.aes_encrypt: the key has 1048576 bytes, AES takes 16, 24 or 32"),
    (3, "crypto.aes_encrypt: the block has 15 bytes, not 16"),
    (4, "crypto.poly1305: the key has 3 bytes, not 32"),
    (5, "crypto.pbkdf2: the iteration count is 1 to 100,000,000 and the length 0 to 16,777,216 bytes"),
    (6, "crypto.pbkdf2: the iteration count is 1 to 100,000,000 and the length 0 to 16,777,216 bytes"),
    (7, "crypto.scrypt: the cost is a power of two below 2^(16 * r) with n * r at most 2^24, r and p at least 1 with r * p at most 65,536, n * r * p at most 2^26, length at most 16,777,216"),
    (8, "crypto.scrypt: the cost is a power of two below 2^(16 * r) with n * r at most 2^24, r and p at least 1 with r * p at most 65,536, n * r * p at most 2^26, length at most 16,777,216"),
    (9, "crypto.argon2: lanes 1 to 2^24 - 1, memory 8 * lanes to 2^22 KiB, passes 1 to 1,000, length 4 to 16,777,216, salt at least 8 bytes"),
    (10, "crypto.argon2: lanes 1 to 2^24 - 1, memory 8 * lanes to 2^22 KiB, passes 1 to 1,000, length 4 to 16,777,216, salt at least 8 bytes"),
    (11, "integer overflow: does not fit in Int"),
    (12, "integer overflow: does not fit in Int"),
    (13, "integer overflow: does not fit in Int"),
    (14, "integer overflow: does not fit in Int"),
    (15, "sha3.keccak_f: the state has 2 lanes, not 25"),
    (16, "mlkem.byte_decode: needs 32 * d bytes and d from 1 to 12"),
    (17, "integer overflow: does not fit in Int"),
    (18, "integer overflow: does not fit in Int"),
    (19, "fp.round_exact: the exponent is within 2^30 of zero, not -9223372036854775808"),
    (20, "mlkem.ntt: 3329 is not in 0..3328"),
    (21, "mlkem.ntt: -1 is not in 0..3328"),
    (22, "mlkem.inv_ntt: 4095 is not in 0..3328"),
    (23, "mlkem.mul_ntt: 3329 is not in 0..3328"),
    (24, "mlkem.mul_ntt: 9223372036854775807 is not in 0..3328"),
    (25, "mlkem.byte_encode: 3329 is not in 0..3328"),
    (26, "mlkem.byte_encode: 16 is not in 0..15"),
    (27, "mlkem.byte_encode: -1 is not in 0..1"),
    (28, "mldsa.ntt: 8380417 is not in 0..q-1"),
    (29, "mldsa.ntt: -1 is not in 0..q-1"),
    (30, "mldsa.inv_ntt: 9223372036854775807 is not in 0..q-1"),
    (31, "mldsa.mul_ntt: 8380417 is not in 0..q-1"),
    (32, "mldsa.mul_ntt: -1 is not in 0..q-1"),
];

fn first_error(stderr: &str) -> String {
    stderr.lines().find(|l| l.starts_with("error: ")).map_or(String::new(), |l| l["error: ".len()..].to_string())
}

#[test]
fn the_calls_that_still_trap_end_the_program_with_the_same_message_on_both() {
    let dir = package("std-sweep2-traps");
    let none = common::siq_in(&dir, &["run", "src/traps.sq", "0"]);
    assert_eq!((none.status, none.stdout.as_str()), (0, "no trap\n"));
    let native = cfg!(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))));
    let exe = dir.join(if cfg!(windows) { "traps.exe" } else { "traps" });
    if native {
        let o = common::siq_in(&dir, &["build", "src/traps.sq", "-o", &exe.to_string_lossy()]);
        assert_eq!(o.status, 0, "{}", o.stderr);
    }
    for (n, want) in TRAPS {
        let arg = n.to_string();
        let i = common::siq_in(&dir, &["run", "src/traps.sq", &arg]);
        assert_eq!((i.status, first_error(&i.stderr).as_str()), (101, *want), "case {n} on the interpreter: {}", i.stderr);
        if native {
            let r = common::output_within(Command::new(&exe).arg(&arg)).unwrap();
            let stderr = common::text(&r.stderr);
            assert_eq!((r.status.code(), first_error(&stderr).as_str()), (Some(101), *want), "case {n} natively: {stderr}");
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
}
