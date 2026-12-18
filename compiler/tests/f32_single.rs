//! 9.716: an `F32` in a register is a single (`addss`, `mulss`, ... on x86-64, `fadd s`, ... on AArch64, `fadd.s`, ... on RISC-V), and the results are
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

#[test]
fn the_interpreter_prints_the_recorded_hashes() {
    let got = common::interp_named("f32_single.sq", &lf(SRC), &[], &[]).unwrap_or_else(|e| panic!("the interpreter trapped: {e}"));
    assert_eq!(lf(&got), lf(WANT));
}

#[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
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
    #[cfg(any(all(target_arch = "x86_64", any(windows, target_os = "linux")), all(target_arch = "aarch64", target_os = "macos")))]
    {
        let exe = common::build_exe("f32_chain", &lf(CHAIN), &[]).unwrap_or_else(|e| panic!("{e}"));
        let out = common::run_exe(&exe, &[]);
        assert_eq!(lf(&String::from_utf8_lossy(&out.stdout)), lf(&want));
        let _ = std::fs::remove_dir_all(exe.parent().unwrap());
    }
    assert!(!want.is_empty());
}
