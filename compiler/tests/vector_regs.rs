//! Vectors in registers on x86-64 (9.422 of docs/tasks.md): an operation of two vectors is made in the register of its result (`op d, y`
//! after `d = x`, not through xmm0 and xmm1 with a copy in and a copy out), the result takes the register of the first operand when it
//! dies, a block parameter and its argument share a register, the store of a vector into a list is no call for the allocator (its
//! out-of-line path keeps every register) and xmm15 is allocatable. The answers must be the interpreter's, to the bit, and the code must
//! not have the old shapes: the second test counts the register copies (`movaps xmm, xmm`) in the image of a program and of the same
//! program with more functions (the runtime has some of them too, so the count is of what the added functions bring).

mod common;

/// What the program prints, natively (with the register checker on) and on the interpreter (they must agree to the bit).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
#[test]
fn vectors_in_registers_give_the_interpreters_answers() {
    let src = include_str!("lib/vector_regs.sq");
    let want = common::interp(src).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    let exe = common::build_exe("vector-regs", src, &["--verify-regs"]).unwrap_or_else(|e| panic!("{e}"));
    let out = common::run_exe(&exe, &[]);
    let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"), want);
}

/// `k` copies of a function that sums two products into four accumulators and of one that stores a vector it computed into a list
/// while three others are live.
fn program(k: usize) -> String {
    let mut s = String::from("use std.io\n");
    for i in 0..k {
        s += &format!(
            "fn acc{i}(a: List[Float], b: List[Float], n: Int) -> Float {{\n    var c0 = F64x2.splat(0.0)\n    var c1 = F64x2.splat(0.0)\n    var c2 = F64x2.splat(0.0)\n    var c3 = F64x2.splat(0.0)\n    var p = 0\n    while p + 4 <= n {{\n        let b0 = F64x2.load(b, p)\n        let b1 = F64x2.load(b, p + 2)\n        let s0 = F64x2.splat(a[p])\n        let s1 = F64x2.splat(a[p + 1])\n        c0 = c0 + s0 * b0\n        c1 = c1 + s0 * b1\n        c2 = c2 - s1 * b0\n        c3 = c3 + s1 * b1\n        p += 4\n    }}\n    let r = c0 + c1 + c2 + c3\n    r.extract(0) + r.extract(1)\n}}\n"
        );
        s += &format!(
            "fn st{i}(a: List[Float], n: Int) -> Float {{\n    var c = a\n    let k0 = F64x2.load(a, 0)\n    let k1 = F64x2.load(a, 2)\n    var acc = F64x2.splat(0.0)\n    var j = 0\n    while j + 2 <= n {{\n        let v = F64x2.load(c, j)\n        let w = v * k0 + k1\n        w.store(mut c, j)\n        acc = acc + w\n        j += 2\n    }}\n    acc.extract(0) + acc.extract(1) + c[0]\n}}\n"
        );
    }
    s += "pub fn main() !io {\n    let a = [1.5, 2.25, -0.5, 4.0, 8.5, 0.25, 3.0, 1.0]\n    var f = 0.0\n";
    for i in 0..k {
        s += &format!("    f += acc{i}(a, a, 8) + st{i}(a, 8)\n");
    }
    s += "    io.print(\"{f}\")\n}\n";
    s
}

/// `movaps xmm, xmm` (`0F 28` with a register operand, after an optional REX): the copy of a register to a register.
fn movaps_register_copies(b: &[u8]) -> usize {
    (1..b.len().saturating_sub(3)).filter(|&j| b[j] == 0x0f && b[j + 1] == 0x28 && b[j + 2] >= 0xc0).count()
}

#[test]
fn vector_arithmetic_is_made_in_the_result_register() {
    let image = |k: usize| match common::build_target_with(&format!("vregs{k}"), &program(k), "linux", &[]) {
        Some(Ok(b)) => b,
        other => panic!("the program does not build: {other:?}"),
    };
    let (one, five) = (image(1), image(5));
    assert!(five.len() > one.len());
    // Four accumulators, each a product and a sum: the old code copied the operands into xmm0 and xmm1 and the result out (five copies for each of
    // the eight operations, 300 in the four added pairs of functions); the new code copies a splat that two products read and little else (52).
    let added = movaps_register_copies(&five) - movaps_register_copies(&one);
    assert!(added <= 4 * 18, "{added} register copies in four added pairs of functions: the vector operations are made through xmm0 and xmm1 again");
}
