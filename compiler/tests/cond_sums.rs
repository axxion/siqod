//! `if c { s += x }` as `s += (c ? x : 0)` on x86-64 and AArch64 (`selfhost/src/opt_sum.sq`): the same answers as the interpreter without the
//! optimizer, the trap of a sum that overflows where it was and only when the condition holds, no conversion where the
//! condition is made from the sum, and the conditional instruction really in the image.

mod common;

const SRC: &str = include_str!("lib/cond_sums.sq");
const WANT: &str = include_str!("lib/cond_sums.out");

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

fn trap(cond: &str, op: &str, args: &str) -> String {
    format!("fn f(xs: List[Int], k: Int, s0: Int) -> Int {{\n    var s = s0\n    for x in xs {{\n        if {cond} {{ s {op} x }}\n    }}\n    s\n}}\nfn main() {{\n    let top = 9223372036854775807\n    print(f([1, 2, 3], 2, 0))\n    print(f({args}))\n}}\n")
}

#[test]
fn the_interpreter_prints_the_recorded_lines() {
    for flags in [&["--no-opt"][..], &["--opt=all"][..]] {
        let got = common::interp_named("t.sq", &lf(SRC), &[], flags).unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(lf(&got), lf(WANT), "{flags:?}");
    }
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux", windows))))]
#[test]
fn native_code_prints_the_same_and_traps_where_it_did() {
    let native = |src: &str, flags: &[&str]| {
        let exe = common::build_exe("t", src, flags).unwrap_or_else(|e| panic!("{flags:?}: {e}"));
        let out = common::run_exe(&exe, &[]);
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
        (out.status.code(), lf(&common::text(&out.stdout)), lf(&common::text(&out.stderr)))
    };
    for flags in [&["--verify", "--verify-regs", "--check-leaks"][..], &["--no-opt"][..]] {
        assert_eq!(native(&lf(SRC), flags), (Some(0), lf(WANT), String::new()), "{flags:?}");
    }
    let cases = [
        trap("x > k", "+=", "[top, 1, 5], 2, 0"),
        trap("x != k", "+=", "[0 - top, 0 - 2], 1, 0"),
        trap("x <= k", "-=", "[top, 2], top, 0"),
        trap("x < k", "-=", "[0 - top - 1], 0, 0"),
    ];
    for src in &cases {
        let dir = common::program("t.sq", src);
        let want = common::siq_in(&dir, &["run", "t.sq"]);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(want.status, 101, "{src}\n{}", want.stdout);
        let got = native(src, &["--verify"]);
        assert_ne!(got.0, Some(0));
        assert_eq!((got.1, got.2), (lf(&want.stdout), lf(&want.stderr)), "{src}");
    }
    // The sum would overflow, but the condition does not hold.
    let src = trap("x < k", "+=", "[top, top, 1], top, 5");
    assert_eq!(native(&src, &[]), (Some(0), "1\n6\n".into(), String::new()));
}

/// How many instructions `csel x, x, xzr` the image for `linux-arm64` of `src` has.
fn kept(src: &str) -> usize {
    match common::build_target_with("t.sq", src, "linux-arm64", &[]) {
        Some(Ok(b)) => b.chunks_exact(4).filter(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]]) & 0xffff_0c00 == 0x9a9f_0000).count(),
        other => panic!("the program does not build: {other:?}"),
    }
}

#[test]
fn the_number_added_is_chosen_and_not_the_branch() {
    let none = kept("fn main() {\n    print(args().len())\n}\n");
    assert!(kept(&trap("x != k", "+=", "[4], 2, 0")) > none, "the sum of a filter has a branch");
    assert!(kept(&trap("x % k == 0", "+=", "[4], 2, 0")) > none, "the sum of a filter has a branch");
    assert_eq!(kept(&trap("s != k", "+=", "[4], 2, 0")), none, "a condition made from the sum: its branch is predicted, the sum is not waited for");
}

/// Without the pass that takes blocks away (`cfg`) the arm stays in the function, and must not still hold what was moved out of it.
#[test]
fn the_arm_is_left_empty_when_no_later_pass_removes_it() {
    let dir = common::program("t.sq", &lf(SRC));
    for passes in ["--opt=branch", "--opt=branch,inline", "--opt=fold,params,branch,dce,inline,memo"] {
        let o = common::siq_in(&dir, &["build", "t.sq", "-o", "t.exe", "--verify-each", passes]);
        assert_eq!(o.status, 0, "{passes}\n{}{}", o.stdout, o.stderr);
    }
    let _ = std::fs::remove_dir_all(&dir);
}
