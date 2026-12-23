//! Vectors in registers on x86-64 (9.422 of docs/tasks.md): an operation of two vectors is made in the register of its result (`op d, y`
//! after `d = x`, not through xmm0 and xmm1 with a copy in and a copy out), the result takes the register of the first operand when it
//! dies, a block parameter and its argument share a register, the store of a vector into a list is no call for the allocator (its
//! out-of-line path keeps every register) and xmm15 is allocatable. The answers must be the interpreter's, to the bit, and the code must
//! not have the old shapes: the second test counts the register copies (`movaps xmm, xmm`) in the image of a program and of the same
//! program with more functions (the runtime has some of them too, so the count is of what the added functions bring).

mod common;

/// What the program prints, natively (with the register checker on) and on the interpreter (they must agree to the bit).
#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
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

/// `k` copies of the loop of the packed 4 x 4 tile: eight accumulators, two loads of `b`, four splats and the products, with the stores of the
/// accumulators after the loop (the exit edge of the loop reads the loop parameters).
fn tile_program(k: usize) -> String {
    let mut s = String::from("use std.io\n");
    for i in 0..k {
        s += &format!(
            "fn tile{i}(pa: List[Float], pb: List[Float], mut c: List[Float], n: Int, len: Int) {{\n    var c00 = F64x2.load(c, 0)\n    var c01 = F64x2.load(c, 2)\n    var c10 = F64x2.load(c, n)\n    var c11 = F64x2.load(c, n + 2)\n    var c20 = F64x2.load(c, 2 * n)\n    var c21 = F64x2.load(c, 2 * n + 2)\n    var c30 = F64x2.load(c, 3 * n)\n    var c31 = F64x2.load(c, 3 * n + 2)\n    var p = 0\n    let end = len * 4\n    while p < end {{\n        let b0 = F64x2.load(pb, p)\n        let b1 = F64x2.load(pb, p + 2)\n        let s0 = F64x2.splat(pa[p])\n        c00 = c00 + s0 * b0\n        c01 = c01 + s0 * b1\n        let s1 = F64x2.splat(pa[p + 1])\n        c10 = c10 + s1 * b0\n        c11 = c11 + s1 * b1\n        let s2 = F64x2.splat(pa[p + 2])\n        c20 = c20 + s2 * b0\n        c21 = c21 + s2 * b1\n        let s3 = F64x2.splat(pa[p + 3])\n        c30 = c30 + s3 * b0\n        c31 = c31 + s3 * b1\n        p += 4\n    }}\n    c00.store(mut c, 0)\n    c01.store(mut c, 2)\n    c10.store(mut c, n)\n    c11.store(mut c, n + 2)\n    c20.store(mut c, 2 * n)\n    c21.store(mut c, 2 * n + 2)\n    c30.store(mut c, 3 * n)\n    c31.store(mut c, 3 * n + 2)\n}}\n"
        );
    }
    s += "pub fn main() !io {\n    var c = [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]\n    let a = [1.5, 2.25, -0.5, 4.0, 8.5, 0.25, 3.0, 1.0, 1.5, 2.25, -0.5, 4.0, 8.5, 0.25, 3.0, 1.0]\n";
    for i in 0..k {
        s += &format!("    tile{i}(a, a, mut c, 4, 2)\n");
    }
    s += "    io.print(\"{c[0]}\")\n}\n";
    s
}

/// `movdqu xmm, [rbp + disp]` and `movdqu [rbp + disp], xmm` (`F3 [REX] 0F 6F` and `0F 7F` with the base rbp and a displacement of one or four
/// bytes): a vector that lives in the frame.
fn frame_vector_accesses(b: &[u8]) -> usize {
    let mut n = 0;
    for j in 0..b.len().saturating_sub(5) {
        if b[j] != 0xf3 {
            continue;
        }
        let k = if b[j + 1] == 0x44 { j + 2 } else { j + 1 };
        if b[k] == 0x0f && (b[k + 1] == 0x6f || b[k + 1] == 0x7f) && matches!(b[k + 2] & 0xc7, 0x45 | 0x85) {
            n += 1;
        }
    }
    n
}

#[test]
fn the_accumulators_of_a_loop_stay_in_registers() {
    // `main` gives `n` and `len` as constants; a copy of the loop made for them (9.93) has one guard test less, which the counts below do not expect.
    let image = |k: usize| match common::build_target_with(&format!("vtile{k}"), &tile_program(k), "linux", &["--disable-pass=clone_args"]) {
        Some(Ok(b)) => b,
        other => panic!("the program does not build: {other:?}"),
    };
    let (one, five) = (image(1), image(5));
    assert!(five.len() > one.len());
    // Twelve vectors are live in the loop (eight accumulators, two loads, a splat and a product): eleven registers kept a loop parameter in the
    // frame (a load and a store a step), and with the code after the loop placed before the body (the order of `rpo`) the parameters of the
    // block with the stores took the registers and five accumulators lived in the frame. With xmm15 and the body placed before the code after
    // the loop, none of the loops of the four added functions has a vector in the frame. The loop is versioned since 9.437 (a guard, a copy with no
    // tests and the original loop), and the eight values that enter it live across the guard: they are stored to the frame once (8) and read back
    // on each of the four edges where a test of the guard fails (4 x 8), so each added function has 40 accesses outside the loops; a loop that
    // keeps an accumulator in the frame adds at least two more (a load and a store each step).
    let added = frame_vector_accesses(&five) - frame_vector_accesses(&one);
    assert_eq!(added, 4 * 40, "{added} accesses to vectors in the frame in four added copies of the tile's function (40 each outside the loops)");
}

/// `movsd xmm, [base + index*8 + 0x20 | 0x28 | 0x30]` (`F2 [REX] 0F 10`, a SIB byte with scale 8 and a displacement of one byte): an element of a list
/// read 1, 2 or 3 places past the index with no sum made for the index (the elements start at 0x18).
fn movsd_past_index(b: &[u8]) -> usize {
    let mut n = 0;
    for j in 0..b.len().saturating_sub(6) {
        if b[j] != 0xf2 {
            continue;
        }
        let k = if b[j + 1] & 0xf0 == 0x40 { j + 2 } else { j + 1 };
        if b[k] == 0x0f && b[k + 1] == 0x10 && b[k + 2] & 0xc7 == 0x44 && b[k + 3] >> 6 == 3 && matches!(b[k + 4], 0x20 | 0x28 | 0x30) {
            n += 1;
        }
    }
    n
}

/// `movdqu xmm, [base + index*8 + 0x28]` (`F3 [REX] 0F 6F`): the two elements 2 places past the index.
fn movdqu_two_past_index(b: &[u8]) -> usize {
    let mut n = 0;
    for j in 0..b.len().saturating_sub(6) {
        if b[j] != 0xf3 {
            continue;
        }
        let k = if b[j + 1] & 0xf0 == 0x40 { j + 2 } else { j + 1 };
        if b[k] == 0x0f && b[k + 1] == 0x6f && b[k + 2] & 0xc7 == 0x44 && b[k + 3] >> 6 == 3 && b[k + 4] == 0x28 {
            n += 1;
        }
    }
    n
}

/// 9.437: the loop of the packed tile is versioned: a guard before it (`last <= len - K` for the end of the highest element read), a copy that reads
/// `pa[p + 1]`, `pa[p + 2]`, `pa[p + 3]` and the vector of `pb` at `p + 2` at displacements (no sum, no bounds test, no overflow test) and the
/// original loop for the guard that fails. The displaced reads are in the image once a copy (3 scalar loads and 1 vector load) and in none of
/// the loops that are not versioned; a compiler without the change has none.
#[test]
fn the_copy_of_the_tile_loop_reads_at_displacements() {
    let image = |k: usize| match common::build_target_with(&format!("vguard{k}"), &tile_program(k), "linux", &[]) {
        Some(Ok(b)) => b,
        other => panic!("the program does not build: {other:?}"),
    };
    let (one, five) = (image(1), image(5));
    let scalar = movsd_past_index(&five) - movsd_past_index(&one);
    let vector = movdqu_two_past_index(&five) - movdqu_two_past_index(&one);
    assert_eq!(scalar, 4 * 3, "{scalar} scalar loads at a displacement in four added copies of the tile: the copy of the loop is not made");
    assert_eq!(vector, 4, "{vector} vector loads at a displacement in four added copies of the tile");
}
