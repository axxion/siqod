//! AArch64 instruction words.
//!
//! The ARM64 backend reuses the x86-64 code generator: `x64::Asm` with
//! `arm` set translates each x86-64 instruction it is asked for into one or a
//! few AArch64 instructions built here. The sixteen x86-64 registers map to
//! fixed AArch64 registers chosen so that the System V argument registers
//! are the AAPCS64 ones (rdi = x0, rsi = x1, ...) and the registers System V
//! callees preserve are preserved by C callees too (rbx, rbp, r12-r15 in
//! x19-x23 and x29). The x86-64 stack pointer is x28: the generated code
//! pushes 8-byte words, which the 16-byte aligned `sp` does not allow, so
//! `sp` is set from x28 only for calls into C.

/// AArch64 register of each x86-64 register (rax, rcx, rdx, rbx, rsp, rbp, rsi, rdi, r8-r15), then of
/// the registers only the AArch64 allocation has: the caller-saved x11-x15 and the callee-saved x24-x27.
pub const GPR: [u32; 25] = [8, 3, 2, 19, 28, 29, 1, 0, 4, 5, 6, 7, 20, 21, 22, 23, 11, 12, 13, 14, 15, 24, 25, 26, 27];
/// Scratch registers of the translation: x16 for results, x17 for addresses, x9 for memory operands.
pub const T0: u32 = 16;
pub const T1: u32 = 17;
pub const T2: u32 = 9;
/// Scratch register for immediates the instructions cannot hold.
pub const T3: u32 = 10;
/// The x86-64 stack pointer.
pub const SP: u32 = 28;
/// The zero register (or `sp`, depending on the instruction).
pub const ZR: u32 = 31;
pub const LR: u32 = 30;
/// Floating-point scratch register.
pub const FT: u32 = 31;

/// AArch64 register of an XMM register: xmm0-7 are the AAPCS64 argument
/// registers v0-v7, xmm8-15 the caller-saved v16-v23; past them, the allocation of AArch64 has
/// xmm16-23 for v8-v15, whose low halves callees keep.
pub fn fpr(x: u8) -> u32 {
    if x < 8 {
        x as u32
    } else if x < 16 {
        x as u32 + 8
    } else {
        x as u32 - 8
    }
}

// Condition codes.
pub const EQ: u32 = 0;
pub const NE: u32 = 1;
pub const HS: u32 = 2;
pub const LO: u32 = 3;
pub const MI: u32 = 4;
pub const PL: u32 = 5;
pub const VS: u32 = 6;
pub const VC: u32 = 7;
pub const HI: u32 = 8;
pub const LS: u32 = 9;
pub const GE: u32 = 10;
pub const LT: u32 = 11;
pub const GT: u32 = 12;
pub const LE: u32 = 13;

pub const NOP: u32 = 0xD503_201F;
pub const BRK: u32 = 0xD420_0000;
pub const UDF: u32 = 0;
pub const RET: u32 = 0xD65F_03C0;
/// `svc #0`: a Linux system call.
pub const SVC: u32 = 0xD400_0001;

fn sf(wide: bool) -> u32 {
    u32::from(wide) << 31
}

/// `add`/`sub` (`op` 0/1), flag-setting with `s`, of a shifted register.
pub fn addsub_rr(wide: bool, op: u32, s: bool, d: u32, n: u32, m: u32, shift: u32, amount: u32) -> u32 {
    sf(wide) | op << 30 | u32::from(s) << 29 | 0b01011 << 24 | shift << 22 | m << 16 | amount << 10 | n << 5 | d
}

/// `add`/`sub` of a 12-bit immediate, shifted left by 12 with `hi`.
pub fn addsub_ri(wide: bool, op: u32, s: bool, d: u32, n: u32, imm: u32, hi: bool) -> u32 {
    sf(wide) | op << 30 | u32::from(s) << 29 | 0b100010 << 23 | u32::from(hi) << 22 | imm << 10 | n << 5 | d
}

/// `cmp xn, wm, sxtw`: compare with a sign-extended 32-bit register.
pub fn cmp_sxtw(n: u32, m: u32) -> u32 {
    sf(true) | 1 << 30 | 1 << 29 | 0b01011001 << 21 | m << 16 | 0b110 << 13 | n << 5 | ZR
}

/// Logical operation (`opc`: 0 and, 1 orr, 2 eor, 3 ands) of a shifted
/// register, inverted with `not` (bic, orn, eon).
pub fn logic_rr(wide: bool, opc: u32, not: bool, d: u32, n: u32, m: u32, shift: u32, amount: u32) -> u32 {
    sf(wide) | opc << 29 | 0b01010 << 24 | shift << 22 | u32::from(not) << 21 | m << 16 | amount << 10 | n << 5 | d
}

/// Logical operation with an immediate encoded by `bitmask`.
pub fn logic_ri(wide: bool, opc: u32, d: u32, n: u32, (bn, immr, imms): (u32, u32, u32)) -> u32 {
    sf(wide) | opc << 29 | 0b100100 << 23 | bn << 22 | immr << 16 | imms << 10 | n << 5 | d
}

/// The (N, immr, imms) fields of a logical immediate, if `v` (its low 32 bits
/// unless `wide`) is a rotated run of ones repeated in elements of 2 to 64 bits.
pub fn bitmask(v: u64, wide: bool) -> Option<(u32, u32, u32)> {
    let v = if wide { v } else { (v & 0xFFFF_FFFF) | v << 32 };
    if v == 0 || v == u64::MAX {
        return None;
    }
    let mut e = 64;
    while e > 2 {
        let h = e / 2;
        let mask = (1u64 << h) - 1;
        if (v & mask) != ((v >> h) & mask) {
            break;
        }
        e = h;
    }
    let mask = if e == 64 { u64::MAX } else { (1u64 << e) - 1 };
    let elt = v & mask;
    let ones = elt.count_ones();
    let run = if ones == 64 { u64::MAX } else { (1u64 << ones) - 1 };
    for r in 0..e {
        let rot = if r == 0 { elt } else { ((elt << r) | (elt >> (e - r))) & mask };
        if rot == run {
            let imms = ((!(e - 1) << 1) & 0x3F) | (ones - 1);
            return Some((u32::from(e == 64), r, imms));
        }
    }
    None
}

/// The number of instructions `x64::Asm` takes to load `v` (one `orr` of a logical immediate, or
/// one `movz`/`movn` and a `movk` per further 16 bits that are not all zeros or all ones).
pub fn mov_imm_len(v: i64) -> u32 {
    let u = v as u64;
    let zeros = (0..4).filter(|k| (u >> (16 * k)) & 0xFFFF == 0).count() as u32;
    let ones = (0..4).filter(|k| (u >> (16 * k)) & 0xFFFF == 0xFFFF).count() as u32;
    let n = 4 - zeros.max(ones);
    if n > 1 && bitmask(u, true).is_some() { 1 } else { n.max(1) }
}

/// `adc`/`sbc` (`op` 0/1), flag-setting with `s`.
pub fn adc(wide: bool, op: u32, s: bool, d: u32, n: u32, m: u32) -> u32 {
    sf(wide) | op << 30 | u32::from(s) << 29 | 0b11010000 << 21 | m << 16 | n << 5 | d
}

/// `movn`/`movz`/`movk` (`opc` 0/2/3) of a 16-bit chunk at position `hw`.
pub fn movw(wide: bool, opc: u32, d: u32, imm: u32, hw: u32) -> u32 {
    sf(wide) | opc << 29 | 0b100101 << 23 | hw << 21 | imm << 5 | d
}

/// Bitfield move (`opc`: 0 sbfm, 1 bfm, 2 ubfm).
pub fn bfm(wide: bool, opc: u32, d: u32, n: u32, immr: u32, imms: u32) -> u32 {
    sf(wide) | opc << 29 | 0b100110 << 23 | u32::from(wide) << 22 | immr << 16 | imms << 10 | n << 5 | d
}

/// Shift by a register (`op`: 0 lslv, 1 lsrv, 2 asrv).
pub fn shiftv(wide: bool, op: u32, d: u32, n: u32, m: u32) -> u32 {
    sf(wide) | 0b11010110 << 21 | m << 16 | 0b0010 << 12 | op << 10 | n << 5 | d
}

/// `madd` (`sub` false) or `msub`: d = a +- n * m.
pub fn madd(wide: bool, sub: bool, d: u32, n: u32, m: u32, a: u32) -> u32 {
    sf(wide) | 0b11011 << 24 | m << 16 | u32::from(sub) << 15 | a << 10 | n << 5 | d
}

/// High 64 bits of a 128-bit product, signed or unsigned.
pub fn mulh(signed: bool, d: u32, n: u32, m: u32) -> u32 {
    (if signed { 0x9B40_0000 } else { 0x9BC0_0000 }) | m << 16 | ZR << 10 | n << 5 | d
}

/// `smull xd, wn, wm`.
pub fn smull(d: u32, n: u32, m: u32) -> u32 {
    0x9B20_0000 | m << 16 | ZR << 10 | n << 5 | d
}

/// `udiv`/`sdiv`.
pub fn div(wide: bool, signed: bool, d: u32, n: u32, m: u32) -> u32 {
    sf(wide) | 0x1AC0_0800 | u32::from(signed) << 10 | m << 16 | n << 5 | d
}

/// `csel` (or `csinc` with `inc`): d = cond ? n : m (+ 1).
pub fn csel(wide: bool, inc: bool, d: u32, n: u32, m: u32, cond: u32) -> u32 {
    sf(wide) | 0x1A80_0000 | m << 16 | cond << 12 | u32::from(inc) << 10 | n << 5 | d
}

/// Loads and stores: `size` 0-3 (bytes to doublewords), `opc` 0 store,
/// 1 load, 2 load sign-extended to 64 bits; `fp` for floating-point registers.
pub fn ldst_imm(size: u32, fp: bool, opc: u32, t: u32, n: u32, scaled: u32) -> u32 {
    0x3900_0000 | size << 30 | u32::from(fp) << 26 | opc << 22 | scaled << 10 | n << 5 | t
}

/// Unscaled 9-bit signed offset (`ldur`/`stur`).
pub fn ldst_unscaled(size: u32, fp: bool, opc: u32, t: u32, n: u32, off: i32) -> u32 {
    0x3800_0000 | size << 30 | u32::from(fp) << 26 | opc << 22 | (off as u32 & 0x1FF) << 12 | n << 5 | t
}

/// Pre-indexed (`[n, #off]!`) or post-indexed (`[n], #off`) 64-bit access.
pub fn ldst_index(opc: u32, pre: bool, t: u32, n: u32, off: i32) -> u32 {
    0x3800_0400 | 3 << 30 | u32::from(pre) << 11 | opc << 22 | (off as u32 & 0x1FF) << 12 | n << 5 | t
}

/// `stp`/`ldp` (`opc` 0/1) of two 64-bit registers at `[n, #off]`.
pub fn ldst_pair(opc: u32, t: u32, t2: u32, n: u32, off: i32) -> u32 {
    0xA900_0000 | opc << 22 | ((off >> 3) as u32 & 0x7F) << 15 | t2 << 10 | n << 5 | t
}

/// `ldp t, t2, [n], #off`.
pub fn ldp_post(t: u32, t2: u32, n: u32, off: i32) -> u32 {
    0xA8C0_0000 | ((off >> 3) as u32 & 0x7F) << 15 | t2 << 10 | n << 5 | t
}

/// `stp t, t2, [n, #off]!`.
pub fn stp_pre(t: u32, t2: u32, n: u32, off: i32) -> u32 {
    0xA980_0000 | ((off >> 3) as u32 & 0x7F) << 15 | t2 << 10 | n << 5 | t
}

/// Register offset, `m` shifted left by the access size with `scaled`.
pub fn ldst_reg(size: u32, fp: bool, opc: u32, t: u32, n: u32, m: u32, scaled: bool) -> u32 {
    0x3820_0800 | size << 30 | u32::from(fp) << 26 | opc << 22 | m << 16 | 0b011 << 13 | u32::from(scaled) << 12 | n << 5 | t
}

/// `adr` with a byte offset, or `adrp` with a page offset.
pub fn adr(page: bool, d: u32, off: i64) -> u32 {
    let imm = off as u32;
    u32::from(page) << 31 | 0x1000_0000 | (imm & 3) << 29 | ((imm >> 2) & 0x7FFFF) << 5 | d
}

/// `b` or `bl` with an offset in instructions.
pub fn branch(link: bool, off: i64) -> u32 {
    (if link { 0x9400_0000 } else { 0x1400_0000 }) | (off as u32 & 0x03FF_FFFF)
}

/// `b.cond` with an offset in instructions.
pub fn bcond(cond: u32, off: i64) -> u32 {
    0x5400_0000 | (off as u32 & 0x7FFFF) << 5 | cond
}

/// `cbz` (`cbnz` with `nonzero`) of `t`, offset 0 (patched like `b.cond`).
pub fn cbz(wide: bool, nonzero: bool, t: u32) -> u32 {
    sf(wide) | 0x3400_0000 | u32::from(nonzero) << 24 | t
}

/// `br`, `blr`.
pub fn branch_reg(link: bool, n: u32) -> u32 {
    (if link { 0xD63F_0000 } else { 0xD61F_0000 }) | n << 5
}

/// `ret xn` (a return predicted through the return stack).
pub fn ret(n: u32) -> u32 {
    0xD65F_0000 | n << 5
}

/// Scalar floating-point arithmetic (`op`: 0 mul, 1 div, 2 add, 3 sub), double or single.
pub fn farith(double: bool, op: u32, d: u32, n: u32, m: u32) -> u32 {
    0x1E20_0800 | u32::from(double) << 22 | m << 16 | op << 12 | n << 5 | d
}

pub fn fsqrt(double: bool, d: u32, n: u32) -> u32 {
    0x1E21_C000 | u32::from(double) << 22 | n << 5 | d
}

pub fn fcmp(double: bool, n: u32, m: u32) -> u32 {
    0x1E20_2000 | u32::from(double) << 22 | m << 16 | n << 5
}

pub fn fcsel(double: bool, d: u32, n: u32, m: u32, cond: u32) -> u32 {
    0x1E20_0C00 | u32::from(double) << 22 | m << 16 | cond << 12 | n << 5 | d
}

/// `fmov dd, dn`.
pub fn fmov(d: u32, n: u32) -> u32 {
    0x1E60_4000 | n << 5 | d
}

/// `fmov dd, xn` (`to_fp`) or `fmov xd, dn`.
pub fn fmov_gen(to_fp: bool, d: u32, n: u32) -> u32 {
    (if to_fp { 0x9E67_0000 } else { 0x9E66_0000 }) | n << 5 | d
}

/// `scvtf dd, xn`.
pub fn scvtf(d: u32, n: u32) -> u32 {
    0x9E62_0000 | n << 5 | d
}

/// `fcvtzs xd, dn`.
pub fn fcvtzs(d: u32, n: u32) -> u32 {
    0x9E78_0000 | n << 5 | d
}

/// `fcvt`: single to double (`widen`) or double to single.
pub fn fcvt(widen: bool, d: u32, n: u32) -> u32 {
    (if widen { 0x1E22_C000 } else { 0x1E62_4000 }) | n << 5 | d
}

/// `eor vd.8b, vn.8b, vm.8b`.
pub fn eor_vec(d: u32, n: u32, m: u32) -> u32 {
    0x2E20_1C00 | m << 16 | n << 5 | d
}

/// Advanced SIMD on all 128 bits: an instruction word of the three-register form (`base` holds the
/// opcode, the lane size and Q), `d = n op m`.
pub fn simd3(base: u32, d: u32, n: u32, m: u32) -> u32 {
    base | m << 16 | n << 5 | d
}

/// The lane size field of an integer SIMD instruction (bytes 0, words 2, doublewords 3).
pub fn simd_size(bits: u32) -> u32 {
    match bits {
        8 => 0,
        16 => 1,
        32 => 2,
        _ => 3,
    }
}

/// `mvn d.16b, n.16b`.
pub fn simd_not(d: u32, n: u32) -> u32 {
    0x6E20_5800 | n << 5 | d
}

/// `dup d.<lanes>, xn` (`bits` per lane).
pub fn simd_dup_gen(bits: u32, d: u32, n: u32) -> u32 {
    0x4E00_0C00 | (bits / 8) << 16 | n << 5 | d
}

/// `dup d.<lanes>, n.<lane>[0]` (`bits` per lane).
pub fn simd_dup_elem(bits: u32, d: u32, n: u32) -> u32 {
    0x4E00_0400 | (bits / 8) << 16 | n << 5 | d
}

/// `umov` of lane `i` (of `bits` bits) of `n` into the general register `d` (`x` for 64-bit lanes).
pub fn simd_umov(bits: u32, d: u32, n: u32, i: u32) -> u32 {
    let q = u32::from(bits == 64) << 30;
    0x0E00_3C00 | q | ((i << 1 | 1) << (bits / 8).trailing_zeros()) << 16 | n << 5 | d
}

/// `ushr d.<lanes>, n.<lanes>, #shift`.
pub fn simd_ushr(bits: u32, d: u32, n: u32, shift: u32) -> u32 {
    0x6F00_0400 | (2 * bits - shift) << 16 | n << 5 | d
}

/// `ext d.16b, n.16b, m.16b, #k`.
pub fn simd_ext(d: u32, n: u32, m: u32, k: u32) -> u32 {
    0x6E00_0000 | m << 16 | k << 11 | n << 5 | d
}

/// `addv bd, n.8b`: the sum of the low eight bytes.
pub fn simd_addv8(d: u32, n: u32) -> u32 {
    0x0E31_B800 | n << 5 | d
}

/// `rbit xd, xn` (`clz` with `clz`).
pub fn bit_count(clz: bool, d: u32, n: u32) -> u32 {
    0xDAC0_0000 | u32::from(clz) << 12 | n << 5 | d
}

/// `add d, n, #0`, which reads or writes `sp` as register 31.
pub fn mov_sp(d: u32, n: u32) -> u32 {
    addsub_ri(true, 0, false, d, n, 0, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn words() {
        // Checked against an assembler.
        assert_eq!(addsub_rr(true, 0, true, 8, 8, 3, 0, 0), 0xAB03_0108); // adds x8, x8, x3
        assert_eq!(addsub_ri(true, 1, true, ZR, 8, 5, false), 0xF100_151F); // cmp x8, #5
        assert_eq!(logic_rr(true, 1, false, 0, ZR, 1, 0, 0), 0xAA01_03E0); // mov x0, x1
        assert_eq!(movw(true, 2, 8, 0x1234, 1), 0xD2A2_4688); // movz x8, #0x1234, lsl #16
        assert_eq!(ldst_index(0, true, 16, 28, -8), 0xF81F_8F90); // str x16, [x28, #-8]!
        assert_eq!(ldst_index(1, false, LR, 28, 8), 0xF840_879E); // ldr x30, [x28], #8
        assert_eq!(bfm(true, 2, 8, 8, 0, 7), 0xD340_1D08); // ubfx x8, x8, #0, #8
        assert_eq!(csel(false, true, 16, ZR, ZR, NE), 0x1A9F_17F0); // cset w16, eq
        assert_eq!(farith(true, 2, 0, 0, 1), 0x1E61_2800); // fadd d0, d0, d1
        assert_eq!(mulh(true, 16, 8, 3), 0x9B43_7D10); // smulh x16, x8, x3
    }

    #[test]
    fn logical_immediates() {
        assert_eq!(bitmask(0xFF, true), Some((1, 0, 7)));
        assert_eq!(bitmask(!15, true), Some((1, 60, 59)));
        assert_eq!(bitmask(0x5555_5555_5555_5555, true), Some((0, 0, 0b111100)));
        assert_eq!(bitmask(0xFFFF, false), Some((0, 0, 15)));
        assert_eq!(bitmask(0, true), None);
        assert_eq!(bitmask(5, true), None);
    }
}
