//! V.1b SIMD vector operations: shifts, rotations, conversions (`I32x4 <-> F32x4`, `I64x2 <-> F64x2`),
//! integer multiplication (`*`, `wrap_mul`), and `U8x16` stores into `Bytes` and `Buf[U8]`, including
//! all trap conditions on both the interpreter and native code.

mod common;

const WANT_V1B: &str = "\
U8x16.shift ok
U8x16.rot ok
U8x16.wrap_mul ok
U8x16.mul ok
U8x16.store ok
I32x4.shift ok
I32x4.rot ok
I32x4.wrap_mul ok
I32x4.mul ok
I32x4.conv ok
I64x2.shift ok
I64x2.rot ok
I64x2.wrap_mul ok
I64x2.mul ok
I64x2.conv ok
";

fn v1b_source() -> String {
    std::fs::read_to_string(common::root().join("compiler/tests/lib/simd_v1b.sq"))
        .unwrap()
        .replace("\r\n", "\n")
}

#[test]
fn v1b_ops_match_scalar_reference_on_interpreter() {
    let out = common::interp(&v1b_source()).unwrap_or_else(|e| panic!("interpreter trapped: {e}"));
    assert_eq!(out, WANT_V1B);
}

#[cfg(any(
    all(target_arch = "x86_64", any(windows, target_os = "linux")),
    all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))
))]
#[test]
fn v1b_ops_match_scalar_reference_in_native_code() {
    let path = common::build_exe("simd-v1b", &v1b_source(), &["--check-leaks"])
        .unwrap_or_else(|e| panic!("{e}"));
    let o = common::run_exe(&path, &[]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
    assert_eq!(o.status.code(), Some(0), "{}", String::from_utf8_lossy(&o.stderr));
    let out = String::from_utf8_lossy(&o.stdout).replace("\r\n", "\n");
    assert_eq!(out, WANT_V1B);
}

#[test]
fn v1b_traps_match_between_interpreter_and_native() {
    let cases: [(&str, &str); 18] = [
        // Shift out of range traps
        ("print(U8x16.splat(1) << -1)", "shift by -1 is out of range for a 8-bit integer"),
        ("print(U8x16.splat(1) >> 8)", "shift by 8 is out of range for a 8-bit integer"),
        ("print(I32x4.splat(1) << 32)", "shift by 32 is out of range for a 32-bit integer"),
        ("print(I32x4.splat(1).shr(-1))", "shift by -1 is out of range for a 32-bit integer"),
        ("print(I32x4.splat(1).shr_u(32))", "shift by 32 is out of range for a 32-bit integer"),
        ("print(I64x2.splat(1) << 64)", "shift by 64 is out of range for a 64-bit integer"),
        ("print(I64x2.splat(1).shr_u(-1))", "shift by -1 is out of range for a 64-bit integer"),
        // Integer multiplication overflow traps
        ("print(U8x16.splat(16) * U8x16.splat(16))", "integer overflow: does not fit in U8"),
        ("print(I32x4.of(1, 2, 100000, 3) * I32x4.of(1, 2, 100000, 3))", "integer overflow: does not fit in I32"),
        ("print(I32x4.of(0, -2147483648, 0, 0) * I32x4.of(1, -1, 1, 1))", "integer overflow: does not fit in I32"),
        ("print(I64x2.of(1, 3037000500) * I64x2.of(1, 3037000500))", "integer overflow: does not fit in Int"),
        ("print(I64x2.of(-9223372036854775807 - 1, 0) * I64x2.of(-1, 1))", "integer overflow: does not fit in Int"),
        // Float-to-int conversion traps
        ("print(F32x4.of(1.0, F32.from_bits(2143289344), 2.0, 3.0).to_i32x4())", "a float does not fit in I32"),
        ("print(F32x4.of(1.0, 2.0, 2147483648.0, 3.0).to_i32x4())", "a float does not fit in I32"),
        ("print(F64x2.of(1.0, Float.from_bits(9221120237041090560)).to_i64x2())", "a float does not fit in Int"),
        ("print(F64x2.of(9223372036854775808.0, 0.0).to_i64x2())", "a float does not fit in Int"),
        // U8x16.store and U8x16.store_buf bounds checks
        ("var bs = Bytes.of([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15])\n    U8x16.splat(1).store(mut bs, 1)", "index 16 out of bounds for length 16"),
        ("var b: Buf[U8] = Buf.new(16)\n    U8x16.splat(1).store_buf(mut b, -1)", "index -1 out of bounds for length 16"),
    ];
    for (k, (body, want)) in cases.iter().enumerate() {
        let src = format!("fn main() {{\n    {body}\n}}\n");
        assert_eq!(common::interp(&src), Err(want.to_string()), "interpreter: {body}");
        #[cfg(any(
            all(target_arch = "x86_64", any(windows, target_os = "linux")),
            all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))
        ))]
        {
            let path = common::build_exe(&format!("simd-v1b-trap{k}"), &src, &[])
                .unwrap_or_else(|e| panic!("{e}"));
            let o = common::run_exe(&path, &[]);
            let _ = std::fs::remove_dir_all(path.parent().unwrap());
            assert_eq!(o.status.code(), Some(101), "native: {body}");
            assert_eq!(common::trap_message(&String::from_utf8_lossy(&o.stderr)), *want, "native: {body}");
        }
        let _ = k;
    }
}

/// A vector shift traps from the lane width on, so `!nopanic` takes it only by a literal count below the width.
#[test]
fn a_vector_shift_that_can_trap_is_not_nopanic() {
    for (ty, count, fine) in [("U8x16", "7", true), ("U8x16", "8", false), ("I32x4", "31", true), ("I32x4", "32", false), ("I64x2", "63", true), ("I64x2", "n", false), ("U8x16", "n", false)] {
        for op in ["<<", ">>"] {
            let src = format!("fn f(a: {ty}, n: Int) -> {ty} !nopanic {{\n    a {op} {count}\n}}\nfn main() {{\n    print(f({ty}.splat(1), 1))\n}}\n");
            assert_eq!(common::interp_full(&src, &[]).is_some(), fine, "{ty} {op} {count}");
        }
    }
}

/// The bounds test of a vector load or store does not add to the index: near the end of `Int` the interpreter's `at + 16` overflowed
/// and stopped with "integer overflow" in the compiler's own code instead of the index out of bounds native code reports.
#[test]
fn an_index_near_the_end_of_int_is_out_of_bounds() {
    let ops: [(&str, usize); 6] = [
        ("print(U8x16.load_text(\"abcdefghijklmnopqrstu\", at))", 21),
        ("var b: Buf[U8] = Buf.new(32)\n    print(U8x16.load_buf(b, at))", 32),
        ("var b: Buf[U16] = Buf.new(32)\n    print(U8x16.load_buf(b, at))", 32),
        ("var b: Buf[Int] = Buf.new(32)\n    print(U8x16.load_buf(b, at))", 32),
        ("var b: Buf[U8] = Buf.new(32)\n    U8x16.splat(1).store_buf(mut b, at)", 32),
        ("var bs = Bytes.of([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15])\n    U8x16.splat(1).store(mut bs, at)", 16),
    ];
    // 2^60 and 2^61 times the size of an element wrap to a small number of bytes.
    let ats = ["9223372036854775807", "9223372036854775800", "1152921504606846976", "2305843009213693952"];
    let mut k = 0;
    for (op, len) in ops {
        for at in ats {
            let src = format!("fn main() {{\n    let at = {at}\n    {op}\n}}\n");
            let want = format!("index {at} out of bounds for length {len}");
            assert_eq!(common::interp(&src), Err(want.clone()), "interpreter: {op} at {at}");
            #[cfg(any(
                all(target_arch = "x86_64", any(windows, target_os = "linux")),
                all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))
            ))]
            {
                let path = common::build_exe(&format!("simd-v1b-far{k}"), &src, &[]).unwrap_or_else(|e| panic!("{e}"));
                let o = common::run_exe(&path, &[]);
                let _ = std::fs::remove_dir_all(path.parent().unwrap());
                assert_eq!(o.status.code(), Some(101), "native: {op} at {at}");
                assert_eq!(common::trap_message(&String::from_utf8_lossy(&o.stderr)), want, "native: {op} at {at}");
            }
            k += 1;
        }
    }
}
