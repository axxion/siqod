//! The x86-64 backend's use of registers for floats (5.11h, the light pass): a float operation is computed in the result's own register
//! (`d = x`, `op d, y`), an ordering comparison that decides a branch branches on the flags of `ucomisd`, a conversion or a square
//! root writes the result's register, and a copy between registers copies the whole register (`movaps`, not `movsd`, which waits for
//! the last write of the destination). The answers must be the interpreter's, and the code must not have the old shapes: the second
//! test counts them in the image of a program and of the same program with more functions (the runtime has some of them too, so the
//! count is of what the added functions bring).

mod common;

/// What the program prints, natively and on the interpreter (they must agree, NaN included).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn floats_in_registers_give_the_interpreters_answers() {
    let src = include_str!("lib/float_regs.sq");
    let want = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let exe = common::build_exe("float-regs", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want);
}

/// A program with `k` copies of the functions: the four ordering comparisons as branches, and a chain of float arithmetic whose
/// operands are used again. `main` calls each with values read at run time (so nothing is folded) and prints the sums.
fn program(k: usize) -> String {
    let mut s = String::from("use std.io\n");
    for i in 0..k {
        s += &format!("fn lt{i}(x: Float, y: Float) -> Int {{\n    if x < y {{ 1 }} else {{ 2 }}\n}}\nfn le{i}(x: Float, y: Float) -> Int {{\n    if x <= y {{ 3 }} else {{ 4 }}\n}}\nfn gt{i}(x: Float, y: Float) -> Int {{\n    if x > y {{ 5 }} else {{ 6 }}\n}}\nfn ge{i}(x: Float, y: Float) -> Int {{\n    if x >= y {{ 7 }} else {{ 8 }}\n}}\n");
        s += &format!("fn ar{i}(x: Float, y: Float) -> Float {{\n    let p = x + y\n    let q = x * p\n    let r = (q - y) / (x + 0.5)\n    let t = r * p - q\n    t + p + r\n}}\n");
    }
    s += "pub fn main() !io {\n    let xs = [1.5, 2.25, -0.5]\n    var n = 0\n    var f = 0.0\n";
    for i in 0..k {
        s += &format!("    for x in xs {{\n        for y in xs {{\n            n += lt{i}(x, y) + le{i}(x, y) + gt{i}(x, y) + ge{i}(x, y)\n            f += ar{i}(x, y)\n        }}\n    }}\n");
    }
    s += "    io.print(\"{n} {f}\")\n}\n";
    s
}

/// A `ucomisd` (`66 [REX] 0F 2E` and a register operand) followed at once by a `setcc` (`0F 90` to `0F 9F`): a comparison made into a value.
fn compare_into_value(b: &[u8]) -> usize {
    (3..b.len().saturating_sub(6))
        .filter(|&j| {
            let rex = (0x40..=0x4f).contains(&b[j - 1]);
            b[j] == 0x0f && b[j + 1] == 0x2e && (b[j - 1] == 0x66 || (rex && b[j - 2] == 0x66)) && b[j + 2] >= 0xc0 && b[j + 3] == 0x0f && (0x90..=0x9f).contains(&b[j + 4])
        })
        .count()
}

/// `movsd` between two registers (`F2 [REX] 0F 10` with a register operand), which merges into the destination.
fn movsd_register_copies(b: &[u8]) -> usize {
    (3..b.len().saturating_sub(4))
        .filter(|&j| {
            let rex = (0x40..=0x4f).contains(&b[j - 1]);
            b[j] == 0x0f && b[j + 1] == 0x10 && (b[j - 1] == 0xf2 || (rex && b[j - 2] == 0xf2)) && b[j + 2] >= 0xc0
        })
        .count()
}

#[test]
fn float_code_has_no_comparison_values_and_no_register_movsd() {
    let image = |k: usize| match common::build_target_with(&format!("regs{k}"), &program(k), "linux", &[]) {
        Some(Ok(b)) => b,
        other => panic!("the program does not build: {other:?}"),
    };
    let (one, three) = (image(1), image(3));
    // The two added copies have eight comparisons that are branches and two chains of arithmetic.
    assert!(three.len() > one.len());
    assert_eq!(compare_into_value(&three), compare_into_value(&one), "a comparison that decides a branch is made into a value");
    assert_eq!(movsd_register_copies(&three), movsd_register_copies(&one), "a float copy between registers is a `movsd`");
}

/// `mov rax, imm64` (`48 B8`) followed at once by `movq xmm, rax` (`66 [REX] 0F 6E` with `rax`): a float constant made in the code.
fn constants_made_in_code(b: &[u8]) -> usize {
    (0..b.len().saturating_sub(15))
        .filter(|&j| {
            let q = &b[j + 10..];
            b[j] == 0x48 && b[j + 1] == 0xb8 && q[0] == 0x66 && (0x48..=0x4f).contains(&q[1]) && (q[1] & 1) == 0 && q[2] == 0x0f && q[3] == 0x6e && (q[4] & 0xc7) == 0xc0
        })
        .count()
}

/// A float constant is a load from the 8 bytes at the end of the code (and zero is an `xorps`), not a `mov` of 64 bits and a `movq`.
#[test]
fn float_constants_are_loaded_not_built() {
    let image = |k: usize| match common::build_target_with(&format!("regc{k}"), &program(k), "linux", &[]) {
        Some(Ok(b)) => b,
        other => panic!("the program does not build: {other:?}"),
    };
    let (one, three) = (image(1), image(3));
    assert!(three.len() > one.len());
    assert_eq!(constants_made_in_code(&three), constants_made_in_code(&one), "a float constant is built with `mov` and `movq`");
}

/// `Int` to `Float` conversions give the interpreter's answers natively (the backend clears the destination register before `cvtsi2sd`
/// so that a conversion does not wait for the register's last write; only x86-64 emits it, AArch64 `scvtf` and RISC-V `fcvt.d.l` write the
/// whole register).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn int_to_float_conversions_give_the_interpreters_answers() {
    let src = include_str!("lib/int_float.sq");
    let want = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let exe = common::build_exe("int-float", src, &["--check-leaks"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want);
}
