//! SP.5 (Lane L5): IV/range and known-bits pass (`opt_iv.sq`):
//! - Exhaustive 8-bit sweep over all 256 I8 values for signed div/rem by powers of two.
//! - Collatz loop range/known-bits div->shr and back-edge jump threading.
//! - Trapping boundary values (i64::MIN / -1, div by zero, 3*n+1 overflow).
//! - `--verify --opt-again` convergence and the deliberate `ivmut` mutant.

mod common;

use std::process::Command;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn func(text: &str, name: &str) -> String {
    let head = format!("fn {name} -> ");
    text.split("\n\n")
        .find(|f| f.starts_with(&head))
        .unwrap_or_else(|| panic!("no function {name} in\n{text}"))
        .to_string()
}

// Exhaustive 8-bit sweep: tests all 256 signed I8 values (-128..=127) across
// (a) unconstrained div/rem by 2, 4, 8, 16, 32, 64 (must NOT miscompile negative odd values),
// (b) non-negative guarded div/rem (`x >= 0`),
// (c) parity/exact-multiple guarded div/rem (`x % 2^k == 0`, including negative multiples and -128).
const EXH_I8: &str = r#"
fn test_i8(x: I8) -> Int {
    var acc = 0
    // Unconstrained (includes negative odd numbers where div != shr!)
    acc = acc.wrap_mul(31).wrap_add((x / 2.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x / 4.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x / 8.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x / 16.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x / 32.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x / 64.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x % 2.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x % 4.to[I8]()).to[Int]())
    acc = acc.wrap_mul(31).wrap_add((x % 8.to[I8]()).to[Int]())
    // Non-negative guarded
    if x >= 0.to[I8]() {
        acc = acc.wrap_mul(31).wrap_add((x / 2.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x / 4.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x / 8.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x % 2.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x % 4.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x % 8.to[I8]()).to[Int]())
    }
    // Exact-multiple guarded (even negative multiples, including -128)
    if x % 2.to[I8]() == 0.to[I8]() {
        acc = acc.wrap_mul(31).wrap_add((x / 2.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x % 2.to[I8]()).to[Int]())
    }
    if x % 4.to[I8]() == 0.to[I8]() {
        acc = acc.wrap_mul(31).wrap_add((x / 4.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x % 4.to[I8]()).to[Int]())
    }
    if x % 8.to[I8]() == 0.to[I8]() {
        acc = acc.wrap_mul(31).wrap_add((x / 8.to[I8]()).to[Int]())
        acc = acc.wrap_mul(31).wrap_add((x % 8.to[I8]()).to[Int]())
    }
    acc
}

fn main() {
    var total = 0
    for i in -128..=127 {
        total = total.wrap_mul(131).wrap_add(test_i8(i.to[I8]()))
    }
    print(total)
}
"#;

#[test]
fn exhaustive_i8_div_rem_sweep_matches_unoptimized() {
    let dir = common::program("exh.sq", EXH_I8);
    let v = common::siq_in(&dir, &["sir", "exh.sq", "--opt=all,iv", "--verify", "--opt-again"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(v.status, 0, "verify failed:\n{}\n{}", v.stdout, v.stderr);

    let base = common::interp_named("exh.sq", EXH_I8, &[], &["--no-opt"]).unwrap();
    let iv_i = common::interp_named("exh.sq", EXH_I8, &[], &["--opt=all,iv"]).unwrap();
    assert_eq!(lf(&base), lf(&iv_i), "interp mismatch on exhaustive I8 sweep");

    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("exh_iv", EXH_I8, &["--opt=all,iv"]).unwrap();
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(&base), "native mismatch on exhaustive I8 sweep");
    }
}

const COLLATZ_SMALL: &str = r#"
fn collatz_len(start: Int) -> Int {
    var n = start
    var steps = 0
    while n != 1 {
        if n % 2 == 0 {
            n = n / 2
        } else {
            n = 3 * n + 1
        }
        steps += 1
    }
    steps
}
fn main() {
    var best_n = 1
    var best_len = 0
    for i in 1..2000 {
        let len = collatz_len(i)
        if len > best_len {
            best_len = len
            best_n = i
        }
    }
    print("{best_n} {best_len}")
}
"#;

#[test]
fn collatz_iv_rewrites_div_and_threads_backedge() {
    let dir = common::program("c.sq", COLLATZ_SMALL);
    let v = common::siq_in(&dir, &["sir", "c.sq", "--opt=all,iv", "--verify", "--opt-again"]);
    assert_eq!(v.status, 0, "verify failed:\n{}\n{}", v.stdout, v.stderr);
    let dump = common::siq_in(&dir, &["sir", "c.sq", "--opt=all,iv"]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(dump.status, 0);
    let f = func(&lf(&dump.stdout), "collatz_len");
    assert!(!f.contains(" = div "), "div by 2 should become shr:\n{f}");
    assert!(f.matches(" = shr ").count() >= 2, "expected shr in both even arm and threaded odd arm:\n{f}");

    let base = common::interp_named("c.sq", COLLATZ_SMALL, &[], &["--no-opt"]).unwrap();
    let iv_i = common::interp_named("c.sq", COLLATZ_SMALL, &[], &["--opt=all,iv"]).unwrap();
    assert_eq!(lf(&base), lf(&iv_i));

    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("collatz_iv", COLLATZ_SMALL, &["--opt=all,iv"]).unwrap();
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        assert_eq!(out.status.code(), Some(0));
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(&base));
    }
}

#[test]
fn trapping_boundaries_are_preserved_under_iv() {
    // 1. i64::MIN / -1 overflow trap
    let min_div = r#"
fn f(a: Int, b: Int) -> Int { a / b }
fn main() { print(f(-9223372036854775807 - 1, -1)) }
"#;
    // 2. division by zero
    let div_zero = r#"
fn f(a: Int, b: Int) -> Int { a / b }
fn main() { print(f(10, 0)) }
"#;
    // 3. 3 * n + 1 overflow in collatz
    let ovf_collatz = r#"
fn collatz_len(start: Int) -> Int {
    var n = start
    var steps = 0
    while n != 1 {
        if n % 2 == 0 { n = n / 2 } else { n = 3 * n + 1 }
        steps += 1
    }
    steps
}
fn main() { print(collatz_len(4000000000000000001)) }
"#;
    for (name, src) in [("min_div", min_div), ("div_zero", div_zero), ("ovf_collatz", ovf_collatz)] {
        let dir = common::program("tr.sq", src);
        let r_off = common::siq_in(&dir, &["run", "tr.sq", "--opt=all"]);
        let r_on = common::siq_in(&dir, &["run", "tr.sq", "--opt=all,iv"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_ne!(r_off.status, 0, "{name} should trap");
        assert_eq!(r_off.status, r_on.status, "{name} status");
        assert_eq!(lf(&r_off.stderr), lf(&r_on.stderr), "{name} interp stderr mismatch");
    }
}

#[test]
fn ivmut_is_refused_without_env_and_caught_by_i8_sweep() {
    let dir = common::program("m.sq", EXH_I8);
    let refused = common::siq_in(&dir, &["build", "m.sq", "-o", "m.exe", "--opt=all,iv,ivmut"]);
    assert_ne!(refused.status, 0, "ivmut must be refused without SIQ_ALLOW_VEC_MUTANT=1");

    let base = common::interp_named("m.sq", EXH_I8, &[], &["--no-opt"]).unwrap();
    let mut cmd = Command::new(common::siq());
    cmd.current_dir(&dir)
        .env("SIQ_ALLOW_VEC_MUTANT", "1")
        .args(["run", "m.sq", "--opt=all,iv,ivmut"]);
    let out = common::output_within(&mut cmd).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    assert!(out.status.success(), "stderr: {}", String::from_utf8_lossy(&out.stderr));
    let got = lf(&String::from_utf8_lossy(&out.stdout));
    assert_ne!(got, lf(&base), "ivmut must be caught by exhaustive I8 sweep");
}
