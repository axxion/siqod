//! 9.720: an `F32` in a register is a single (`addss`, `mulss`, ... on x86-64, `fadd s`, ... on AArch64, `fadd.s`, ... on RISC-V), and the results are
//! bit for bit those of the double operation rounded once to single. `tests/lib/f32_single.sq` prints a hash of the result bits of every operation over
//! the edge values and 140,000 random pairs each (`tests/lib/f32_single.out` was recorded by the compiler before the change, which agreed with the
//! interpreter); the interpreter and the native program must print the same lines, with and without the optimizer.

mod common;

fn lf(s: &str) -> String {
    s.replace("\r\n", "\n")
}

const SRC: &str = include_str!("lib/f32_single.sq");
const WANT: &str = include_str!("lib/f32_single.out");
const CHAIN: &str = include_str!("lib/f32_chain.sq");
const SQRT_TINY: &str = include_str!("lib/f32_sqrt_tiny.sq");

#[test]
fn the_interpreter_prints_the_recorded_hashes() {
    let got = common::interp_named("f32_single.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
#[test]
fn the_native_program_prints_the_recorded_hashes() {
    for flags in [vec![], vec!["--no-opt"], vec!["--check-leaks"], vec!["--verify-regs"]] {
        let exe = common::build_exe("f32_single", &lf(SRC), &flags).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!((out.status.code(), String::from_utf8_lossy(&out.stderr).as_ref()), (Some(0), ""), "{flags:?}");
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(WANT), "{flags:?}");
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
}

/// `F3 [REX] 0F op`: the scalar single instruction `op` (0x58 addss, 0x59 mulss) with a register operand.
fn has_ss(image: &[u8], op: u8) -> bool {
    image.windows(4).any(|w| w[0] == 0xF3 && ((w[1] == 0x0F && w[2] == op) || (w[1] & 0xF0 == 0x40 && w[2] == 0x0F && w[3] == op)))
}

fn words(image: &[u8]) -> impl Iterator<Item = u32> + '_ {
    image.chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
}

/// The images of the three native back ends hold the single-precision instructions of the loop.
#[test]
fn the_dot_product_loop_uses_single_precision_instructions() {
    if let Some(Ok(img)) = common::build_target("f32_chain", CHAIN, "linux", false) {
        assert!(has_ss(&img, 0x59) && has_ss(&img, 0x58), "x86-64: no mulss and addss");
    }
    if let Some(Ok(img)) = common::build_target("f32_chain", CHAIN, "linux-arm64", false) {
        // fmul s: 0x1E200800, fadd s: 0x1E202800 (register fields masked).
        assert!(words(&img).any(|w| w & 0xFFE0FC00 == 0x1E200800) && words(&img).any(|w| w & 0xFFE0FC00 == 0x1E202800), "AArch64: no fmul and fadd of singles");
    }
    if let Some(Ok(img)) = common::build_target("f32_chain", CHAIN, "linux-riscv64", false) {
        // fmul.s: funct7 0b0001000, fadd.s: funct7 0, opcode 0x53 (rounding mode and registers masked).
        assert!(words(&img).any(|w| w & 0xFE00007F == 0x10000053) && words(&img).any(|w| w & 0xFE00007F == 0x00000053), "RISC-V: no fmul.s and fadd.s");
    }
}

/// The single-precision chain prints what the interpreter prints.
#[test]
fn the_chain_prints_what_the_interpreter_prints() {
    let want = common::interp_named("f32_chain.sq", &lf(CHAIN), &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", any(target_os = "macos", target_os = "linux"))))]
    {
        let exe = common::build_exe("f32_chain", &lf(CHAIN), &[]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(&want));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    assert!(!want.is_empty());
}

/// `F3 [REX] 0F 51` is `sqrtss`, `F2 [REX] 0F 51` is `sqrtsd`.
fn has_sqrt(image: &[u8], prefix: u8) -> bool {
    image.windows(4).any(|w| w[0] == prefix && ((w[1] == 0x0F && w[2] == 0x51) || (w[1] & 0xF0 == 0x40 && w[2] == 0x0F && w[3] == 0x51)))
}

/// The root of an `F32` is the single instruction on the three native back ends, not the double one and two conversions (the review of 9.720's loop found `fsqrt d`, `fcvt`
/// and `fsqrt.d` in the AArch64 and RISC-V images); a `Float` root is still the double one.
#[test]
fn the_root_of_a_single_is_the_single_instruction() {
    let double_src = SQRT_TINY.replace("let x = (i * 3 + 1).to[F32]()", "let x = (i * 3 + 1).to[Float]()").replace("fn root(x: F32) -> F32", "fn root(x: Float) -> Float");
    if let Some(Ok(img)) = common::build_target("f32_sqrt", SQRT_TINY, "linux", false) {
        assert!(has_sqrt(&img, 0xF3), "x86-64: no sqrtss");
    }
    if let Some(Ok(img)) = common::build_target("f64_sqrt", &double_src, "linux", false) {
        assert!(has_sqrt(&img, 0xF2), "x86-64: a Float root is sqrtsd");
    }
    if let Some(Ok(img)) = common::build_target("f32_sqrt", SQRT_TINY, "linux-arm64", false) {
        // fsqrt s: 0x1E21C000, fsqrt d: 0x1E61C000 (register fields masked).
        assert!(words(&img).any(|w| w & 0xFFFFFC00 == 0x1E21C000), "AArch64: no fsqrt of a single");
        assert!(!words(&img).any(|w| w & 0xFFFFFC00 == 0x1E61C000), "AArch64: a double root in the program of a single");
    }
    if let Some(Ok(img)) = common::build_target("f32_sqrt", SQRT_TINY, "linux-riscv64", false) {
        // fsqrt.s: funct7 0b0101100, rs2 0; fsqrt.d: funct7 0b0101101 (opcode 0x53, rounding mode and registers masked).
        assert!(words(&img).any(|w| w & 0xFFF0007F == 0x58000053), "RISC-V: no fsqrt.s");
        assert!(!words(&img).any(|w| w & 0xFFF0007F == 0x5A000053), "RISC-V: a double root in the program of a single");
    }
}

/// 9.13: the negation of an `F32` is one `xorps`-class instruction on the single (a sign mask of 32 bits), not a widening, a 64-bit mask and a second narrowing.
/// The program reads and negates the elements of a list; the same program on `Float` has the 64-bit mask (`movabs rax, 0x8000000000000000`), the `F32` one has none.
#[test]
fn the_negation_of_a_single_is_done_on_the_single() {
    const NEG: &str = "fn f(a: List[F32], b: List[F32]) -> F32 {\n    var s: F32 = 0.0\n    for i in 0..a.len() {\n        s = s - (-a[i]) * b[i]\n    }\n    s\n}\nfn main() {\n    let a: List[F32] = [1.5, 2.5]\n    print(\"{f(a, a)}\")\n}\n";
    let double_src = NEG.replace("F32", "Float");
    let mask64 = [0x48u8, 0xB8, 0, 0, 0, 0, 0, 0, 0, 0x80];
    let count = |img: &[u8]| img.windows(10).filter(|w| **w == mask64).count();
    if let (Some(Ok(single)), Some(Ok(double))) = (common::build_target("f32_neg", NEG, "linux", false), common::build_target("f64_neg", &double_src, "linux", false)) {
        assert!(count(&double) > count(&single), "x86-64: the negation of an F32 still uses the 64-bit mask ({} against {})", count(&single), count(&double));
    }
    let want = common::interp_named("f32_neg.sq", NEG, &[], &[]).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(want.trim(), "8.5");
}
