//! 9.712: every word of the AArch64 (`a64.sq`) and RV64 (`rv64.sq`) encoders against the GNU assembler. `Row`s are made here from edge and seeded
//! random operands (every register including 31, immediates at their limits, every shift and condition code); each row names one call of an
//! encoder (`enc.sq`, in `selfhost/`) and the assembly text of the same instruction. `encoders/{a64,rv64}.golden` keep, per row, the word GNU
//! `as` made of the text, the call and the text. Three tests:
//!   * `the_golden_tables_are_the_rows_and_the_encoders_agree` runs everywhere: the golden files are the rows this file makes, and the
//!     Siqod test of `enc.sq` (the interpreter) finds every encoder giving the word of its row;
//!   * `the_assembler_agrees_with_the_golden_tables` needs the cross assembler (WSL Ubuntu or a Linux host with `aarch64-linux-gnu-as`,
//!     `riscv64-linux-gnu-as`, both `objdump` and `llvm-mc`; prints why it skips): the text of every row is assembled again and its word
//!     must be the golden one, the words are disassembled and must decode (no `.inst`), and the disassembly assembles to the same word;
//!   * `the_sweeps_agree_with_the_assembler`: 100,000 values of the logical immediate (`bitmask`: the assembler must refuse exactly what
//!     it refuses), of `fmov` immediates, of `li` (RV64) and of the loads of constants and the offsets of the AArch64 translation, whose
//!     words are decoded by `objdump` and evaluated here.
//! `SIQ_BLESS=1` writes the golden files from the assembler. The counts of the last run are printed (`encoders: ...`) and go to docs/verification.md.

mod common;

use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545F4914F6CDD1D)
    }
    /// 0..n
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
    /// lo..=hi
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        lo + (self.below((hi - lo) as u64 + 1) as i64)
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        v[self.below(v.len() as u64) as usize]
    }
}

/// One instruction: the call of the encoder, the text of the assembler, which assembler, and whether the disassembly may be assembled again
/// (a line with an address in it may not).
#[derive(Clone)]
struct Row {
    call: String,
    text: String,
    llvm: bool,
    again: bool,
}

struct Rows {
    v: Vec<Row>,
    rng: Rng,
}

impl Rows {
    fn new(seed: u64) -> Self {
        Rows { v: vec![], rng: Rng(seed) }
    }
    fn add(&mut self, call: String, text: String) {
        self.v.push(Row { call, text, llvm: false, again: true });
    }
    fn add_pc(&mut self, call: String, text: String) {
        self.v.push(Row { call, text, llvm: false, again: false });
    }
    fn add_llvm(&mut self, call: String, text: String) {
        self.v.push(Row { call, text, llvm: true, again: false });
    }
    /// A register: half edges, half uniform.
    fn reg(&mut self) -> i64 {
        if self.rng.below(2) == 0 { self.rng.pick(&[0, 1, 2, 3, 7, 8, 9, 10, 15, 16, 17, 18, 19, 28, 29, 30, 31]) } else { self.rng.range(0, 31) }
    }
    /// A register that is not `avoid` (a register that is written back may not be the one that is loaded).
    fn reg_not(&mut self, avoid: i64) -> i64 {
        loop {
            let r = self.reg();
            if r != avoid || avoid == 31 {
                return r;
            }
        }
    }
    fn pick<T: Copy>(&mut self, v: &[T]) -> T {
        self.rng.pick(v)
    }
    fn range(&mut self, lo: i64, hi: i64) -> i64 {
        self.rng.range(lo, hi)
    }
    /// A value of `lo..=hi`: the limits and their neighbours half the time.
    fn limit(&mut self, lo: i64, hi: i64) -> i64 {
        if self.rng.below(2) == 0 {
            let c = [lo, lo + 1, hi, hi - 1, 0, 1, -1, hi / 2, lo / 2];
            let x = self.rng.pick(&c);
            x.clamp(lo, hi)
        } else {
            self.rng.range(lo, hi)
        }
    }
}

// ---------------------------------------------------------------------------------------------------------------- AArch64

fn xz(n: i64) -> String {
    if n == 31 { "xzr".into() } else { format!("x{n}") }
}
fn wz(n: i64) -> String {
    if n == 31 { "wzr".into() } else { format!("w{n}") }
}
fn xs(n: i64) -> String {
    if n == 31 { "sp".into() } else { format!("x{n}") }
}
fn ws(n: i64) -> String {
    if n == 31 { "wsp".into() } else { format!("w{n}") }
}
fn rz(wide: bool, n: i64) -> String {
    if wide { xz(n) } else { wz(n) }
}
fn rs(wide: bool, n: i64) -> String {
    if wide { xs(n) } else { ws(n) }
}
fn bx(b: bool) -> i64 {
    b as i64
}
const CONDS: [&str; 16] = ["eq", "ne", "hs", "lo", "mi", "pl", "vs", "vc", "hi", "ls", "ge", "lt", "gt", "le", "al", "nv"];

/// The 64 or 32 bit value of a logical immediate: an element of `e` bits holding `n` ones rotated by `r`, repeated.
fn logical_value(e: u32, n: u32, r: u32, wide: bool) -> u64 {
    let mask = if e == 64 { u64::MAX } else { (1u64 << e) - 1 };
    let run = if n == 64 { u64::MAX } else { (1u64 << n) - 1 };
    let elt = if r == 0 { run } else { ((run << r) | (run >> (e - r))) & mask };
    let mut v = 0u64;
    let mut k = 0;
    while k < 64 {
        v |= elt << k;
        k += e;
    }
    if wide { v } else { v & 0xFFFF_FFFF }
}

/// A value that is a logical immediate, or one step from being one, or any value.
fn logical_candidate(rng: &mut Rng, wide: bool) -> u64 {
    let maxe = if wide { 64 } else { 32 };
    let es = [2u32, 4, 8, 16, 32, 64];
    let e = loop {
        let e = es[rng.below(6) as usize];
        if e <= maxe {
            break e;
        }
    };
    let n = 1 + rng.below(e as u64 - 1).min(e as u64 - 1) as u32;
    let n = n.min(e - 1).max(1);
    let r = rng.below(e as u64) as u32;
    let v = logical_value(e, n, r, wide);
    let mask = if wide { u64::MAX } else { 0xFFFF_FFFF };
    match rng.below(10) {
        0 => rng.next() & mask,
        1 => v.wrapping_add(1) & mask,
        2 => v.wrapping_sub(1) & mask,
        3 => (v ^ (1u64 << rng.below(if wide { 64 } else { 32 }))) & mask,
        4 => (v << 1) & mask,
        5 => rng.pick(&[0u64, 1, mask, mask - 1, 0x8000_0000, 0x7FFF_FFFF, 0xFFFF_0000, 0x5555_5555, 0xAAAA_AAAA, 0x0000_FFFF, 0xFF00_FF00]) & mask,
        _ => v,
    }
}

/// The words of the encoders of `a64.sq`.
fn a64_rows() -> Rows {
    let mut t = Rows::new(0xA64_0001);
    // add/sub and adds/subs, shifted register.
    for _ in 0..140 {
        let (wide, op, s) = (t.pick(&[true, false]), t.range(0, 1), t.pick(&[true, false]));
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        let shift = t.range(0, 2);
        let amount = t.limit(0, if wide { 63 } else { 31 });
        let name = ["add", "sub"][op as usize].to_string() + if s { "s" } else { "" };
        let sh = ["lsl", "lsr", "asr"][shift as usize];
        t.add(format!("a64.addsub_rr {} {op} {} {d} {n} {m} {shift} {amount}", bx(wide), bx(s)), format!("{name} {}, {}, {}, {sh} #{amount}", rz(wide, d), rz(wide, n), rz(wide, m)));
    }
    // add/sub immediate: register 31 is sp for the destination unless the flags are set, and for the source always.
    for _ in 0..140 {
        let (wide, op, s) = (t.pick(&[true, false]), t.range(0, 1), t.pick(&[true, false]));
        let (d, n) = (t.reg(), t.reg());
        let imm = t.limit(0, 4095);
        let hi = t.pick(&[true, false]);
        let name = ["add", "sub"][op as usize].to_string() + if s { "s" } else { "" };
        let dn = if s { rz(wide, d) } else { rs(wide, d) };
        let sh = if hi { ", lsl #12" } else { "" };
        t.add(format!("a64.addsub_ri {} {op} {} {d} {n} {imm} {}", bx(wide), bx(s), bx(hi)), format!("{name} {dn}, {}, #{imm}{sh}", rs(wide, n)));
    }
    for _ in 0..24 {
        let (n, m) = (t.reg(), t.reg());
        t.add(format!("a64.cmp_sxtw {n} {m}"), format!("cmp {}, {}, sxtw", xs(n), wz(m)));
    }
    // logical, shifted register.
    for _ in 0..140 {
        let (wide, opc, inv) = (t.pick(&[true, false]), t.range(0, 3), t.pick(&[true, false]));
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        let shift = t.range(0, 3);
        let amount = t.limit(0, if wide { 63 } else { 31 });
        let name = [["and", "bic"], ["orr", "orn"], ["eor", "eon"], ["ands", "bics"]][opc as usize][inv as usize];
        let sh = ["lsl", "lsr", "asr", "ror"][shift as usize];
        t.add(format!("a64.logic_rr {} {opc} {} {d} {n} {m} {shift} {amount}", bx(wide), bx(inv)), format!("{name} {}, {}, {}, {sh} #{amount}", rz(wide, d), rz(wide, n), rz(wide, m)));
    }
    // logical immediate: sp as the destination except for `ands`, xzr as the source; a value that is no logical immediate is refused by both.
    for _ in 0..240 {
        let (wide, opc) = (t.pick(&[true, false]), t.range(0, 3));
        let (d, n) = (t.reg(), t.reg());
        let v = logical_candidate(&mut t.rng, wide);
        let name = ["and", "orr", "eor", "ands"][opc as usize];
        let dn = if opc == 3 { rz(wide, d) } else { rs(wide, d) };
        let shown = if wide { v as i64 } else { v as u32 as i64 };
        t.add(format!("a64.logic_ri {} {opc} {d} {n} {shown}", bx(wide)), format!("{name} {dn}, {}, #0x{v:x}", rz(wide, n)));
    }
    for _ in 0..40 {
        let (wide, op, s) = (t.pick(&[true, false]), t.range(0, 1), t.pick(&[true, false]));
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        let name = ["adc", "sbc"][op as usize].to_string() + if s { "s" } else { "" };
        t.add(format!("a64.adc {} {op} {} {d} {n} {m}", bx(wide), bx(s)), format!("{name} {}, {}, {}", rz(wide, d), rz(wide, n), rz(wide, m)));
    }
    for _ in 0..90 {
        let (wide, opc) = (t.pick(&[true, false]), t.pick(&[0i64, 2, 3]));
        let d = t.reg();
        let imm = t.limit(0, 65535);
        let hw = t.range(0, if wide { 3 } else { 1 });
        let name = [("movn"), "", "movz", "movk"][opc as usize];
        t.add(format!("a64.movw {} {opc} {d} {imm} {hw}", bx(wide)), format!("{name} {}, #0x{imm:x}, lsl #{}", rz(wide, d), hw * 16));
    }
    for _ in 0..90 {
        let (wide, opc) = (t.pick(&[true, false]), t.range(0, 2));
        let (d, n) = (t.reg(), t.reg());
        let lim = if wide { 63 } else { 31 };
        let (immr, imms) = (t.limit(0, lim), t.limit(0, lim));
        let name = ["sbfm", "bfm", "ubfm"][opc as usize];
        t.add(format!("a64.bfm {} {opc} {d} {n} {immr} {imms}", bx(wide)), format!("{name} {}, {}, #{immr}, #{imms}", rz(wide, d), rz(wide, n)));
    }
    for _ in 0..36 {
        let (wide, op) = (t.pick(&[true, false]), t.range(0, 2));
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        let name = ["lslv", "lsrv", "asrv"][op as usize];
        t.add(format!("a64.shiftv {} {op} {d} {n} {m}", bx(wide)), format!("{name} {}, {}, {}", rz(wide, d), rz(wide, n), rz(wide, m)));
    }
    for _ in 0..40 {
        let (wide, sub) = (t.pick(&[true, false]), t.pick(&[true, false]));
        let (d, n, m, a) = (t.reg(), t.reg(), t.reg(), t.reg());
        let name = if sub { "msub" } else { "madd" };
        t.add(format!("a64.madd {} {} {d} {n} {m} {a}", bx(wide), bx(sub)), format!("{name} {}, {}, {}, {}", rz(wide, d), rz(wide, n), rz(wide, m), rz(wide, a)));
    }
    for _ in 0..24 {
        let (signed, d, n, m) = (t.pick(&[true, false]), t.reg(), t.reg(), t.reg());
        t.add(format!("a64.mulh {} {d} {n} {m}", bx(signed)), format!("{} {}, {}, {}", if signed { "smulh" } else { "umulh" }, xz(d), xz(n), xz(m)));
    }
    for _ in 0..12 {
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        t.add(format!("a64.smull {d} {n} {m}"), format!("smull {}, {}, {}", xz(d), wz(n), wz(m)));
    }
    for _ in 0..40 {
        let (wide, signed) = (t.pick(&[true, false]), t.pick(&[true, false]));
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        t.add(format!("a64.div {} {} {d} {n} {m}", bx(wide), bx(signed)), format!("{} {}, {}, {}", if signed { "sdiv" } else { "udiv" }, rz(wide, d), rz(wide, n), rz(wide, m)));
    }
    for cond in 0..16 {
        for inc in [false, true] {
            let wide = t.pick(&[true, false]);
            let (d, n, m) = (t.reg(), t.reg(), t.reg());
            t.add(format!("a64.csel {} {} {d} {n} {m} {cond}", bx(wide), bx(inc)), format!("{} {}, {}, {}, {}", if inc { "csinc" } else { "csel" }, rz(wide, d), rz(wide, n), rz(wide, m), CONDS[cond as usize]));
        }
    }
    // loads and stores: scaled unsigned offset, unscaled, pre and post index, register offset, pairs.
    let int_names = |size: i64, opc: i64| -> (String, bool) {
        // (mnemonic, x register)
        match (opc, size) {
            (0, 0) => ("strb".into(), false),
            (0, 1) => ("strh".into(), false),
            (0, 2) => ("str".into(), false),
            (0, _) => ("str".into(), true),
            (1, 0) => ("ldrb".into(), false),
            (1, 1) => ("ldrh".into(), false),
            (1, 2) => ("ldr".into(), false),
            (1, _) => ("ldr".into(), true),
            (_, 0) => ("ldrsb".into(), true),
            (_, 1) => ("ldrsh".into(), true),
            _ => ("ldrsw".into(), true),
        }
    };
    let unscaled = |m: &str| -> String { if let Some(rest) = m.strip_prefix("str") { format!("stur{rest}") } else { format!("ldur{}", &m[3..]) } };
    let fp_reg = |size: i64, n: i64| -> String { format!("{}{n}", ["b", "h", "s", "d"][size as usize]) };
    for _ in 0..170 {
        let (size, opc) = (t.range(0, 3), t.range(0, 2));
        if opc == 2 && size == 3 {
            continue;
        }
        let (rt, n) = (t.reg(), t.reg());
        let scaled = t.limit(0, 4095);
        let (m, x) = int_names(size, opc);
        t.add(format!("a64.ldst_imm {size} 0 {opc} {rt} {n} {scaled}"), format!("{m} {}, [{}, #{}]", rz(x, rt), xs(n), scaled << size));
    }
    for _ in 0..40 {
        let (size, opc) = (t.range(0, 3), t.range(0, 1));
        let (rt, n) = (t.range(0, 31), t.reg());
        let scaled = t.limit(0, 4095);
        t.add(format!("a64.ldst_imm {size} 1 {opc} {rt} {n} {scaled}"), format!("{} {}, [{}, #{}]", ["str", "ldr"][opc as usize], fp_reg(size, rt), xs(n), scaled << size));
    }
    for _ in 0..16 {
        let opc = t.range(2, 3);
        let (rt, n) = (t.range(0, 31), t.reg());
        let scaled = t.limit(0, 4095);
        t.add(format!("a64.ldst_imm 0 1 {opc} {rt} {n} {scaled}"), format!("{} q{rt}, [{}, #{}]", ["str", "ldr"][(opc - 2) as usize], xs(n), scaled << 4));
    }
    for _ in 0..170 {
        let (size, opc) = (t.range(0, 3), t.range(0, 2));
        if opc == 2 && size == 3 {
            continue;
        }
        let (rt, n) = (t.reg(), t.reg());
        let off = t.limit(-256, 255);
        let (m, x) = int_names(size, opc);
        t.add(format!("a64.ldst_unscaled {size} 0 {opc} {rt} {n} {off}"), format!("{} {}, [{}, #{off}]", unscaled(&m), rz(x, rt), xs(n)));
    }
    for _ in 0..40 {
        let (size, opc) = (t.range(0, 3), t.range(0, 1));
        let (rt, n) = (t.range(0, 31), t.reg());
        let off = t.limit(-256, 255);
        t.add(format!("a64.ldst_unscaled {size} 1 {opc} {rt} {n} {off}"), format!("{} {}, [{}, #{off}]", ["stur", "ldur"][opc as usize], fp_reg(size, rt), xs(n)));
    }
    for _ in 0..12 {
        let opc = t.range(2, 3);
        let (rt, n) = (t.range(0, 31), t.reg());
        let off = t.limit(-256, 255);
        t.add(format!("a64.ldst_unscaled 0 1 {opc} {rt} {n} {off}"), format!("{} q{rt}, [{}, #{off}]", ["stur", "ldur"][(opc - 2) as usize], xs(n)));
    }
    for _ in 0..90 {
        let (opc, pre) = (t.range(0, 1), t.pick(&[true, false]));
        let n = t.reg();
        let rt = t.reg_not(n);
        let off = t.limit(-256, 255);
        let m = ["str", "ldr"][opc as usize];
        let addr = if pre { format!("[{}, #{off}]!", xs(n)) } else { format!("[{}], #{off}", xs(n)) };
        t.add(format!("a64.ldst_index {opc} {} {rt} {n} {off}", bx(pre)), format!("{m} {}, {addr}", xz(rt)));
    }
    for _ in 0..70 {
        let opc = t.range(0, 1);
        let (rt, rt2, n) = (t.reg(), t.reg_not(0), t.reg());
        let rt2 = if rt2 == rt && opc == 1 { (rt + 1) % 31 } else { rt2 };
        let off = t.limit(-64, 63) * 8;
        t.add(format!("a64.ldst_pair {opc} {rt} {rt2} {n} {off}"), format!("{} {}, {}, [{}, #{off}]", ["stp", "ldp"][opc as usize], xz(rt), xz(rt2), xs(n)));
        let (f, f2) = (t.range(0, 31), t.range(0, 31));
        let f2 = if f2 == f && opc == 1 { (f + 1) % 32 } else { f2 };
        t.add(format!("a64.fpair {opc} {f} {f2} {n} {off}"), format!("{} d{f}, d{f2}, [{}, #{off}]", ["stp", "ldp"][opc as usize], xs(n)));
    }
    for _ in 0..40 {
        let n = t.reg();
        let rt = t.reg_not(n);
        let mut rt2 = t.reg_not(n);
        if rt2 == rt {
            rt2 = (rt + 1) % 31;
            if rt2 == n {
                rt2 = (rt2 + 1) % 31;
            }
        }
        let off = t.limit(-64, 63) * 8;
        t.add(format!("a64.ldp_post {rt} {rt2} {n} {off}"), format!("ldp {}, {}, [{}], #{off}", xz(rt), xz(rt2), xs(n)));
        t.add(format!("a64.stp_pre {rt} {rt2} {n} {off}"), format!("stp {}, {}, [{}, #{off}]!", xz(rt), xz(rt2), xs(n)));
    }
    for _ in 0..120 {
        let (size, opc, fp) = (t.range(0, 3), t.range(0, 2), t.pick(&[false, false, true]));
        if (opc == 2 && size == 3) || (fp && opc == 2) {
            continue;
        }
        let (rt, n, m) = (t.reg(), t.reg(), t.reg());
        let scaled = t.pick(&[true, false]);
        let amount = if scaled { format!(", lsl #{size}") } else { String::new() };
        if fp {
            let rt = rt % 31;
            t.add(format!("a64.ldst_reg {size} 1 {opc} {rt} {n} {m} {}", bx(scaled)), format!("{} {}, [{}, {}{amount}]", ["str", "ldr"][opc as usize], fp_reg(size, rt), xs(n), xz(m)));
        } else {
            let (mn, x) = int_names(size, opc);
            t.add(format!("a64.ldst_reg {size} 0 {opc} {rt} {n} {m} {}", bx(scaled)), format!("{mn} {}, [{}, {}{amount}]", rz(x, rt), xs(n), xz(m)));
        }
    }
    for _ in 0..12 {
        let opc = t.range(2, 3);
        let (rt, n, m) = (t.range(0, 31), t.reg(), t.reg());
        let scaled = t.pick(&[true, false]);
        let amount = if scaled { ", lsl #4" } else { "" };
        t.add(format!("a64.ldst_reg 0 1 {opc} {rt} {n} {m} {}", bx(scaled)), format!("{} q{rt}, [{}, {}{amount}]", ["str", "ldr"][(opc - 2) as usize], xs(n), xz(m)));
    }
    // pc-relative: `adr` (a byte offset), `adrp` (llvm-mc: GNU as leaves a relocation), branches in instructions.
    for _ in 0..40 {
        let d = t.reg();
        let off = t.limit(-1048576, 1048575);
        t.add_pc(format!("a64.adr 0 {d} {off}"), format!("adr {}, .{:+}", xz(d), off));
        let page = t.limit(-1048576, 1048575);
        t.add_llvm(format!("a64.adr 1 {d} {page}"), format!("adrp {}, #{}", xz(d), page * 4096));
    }
    for _ in 0..50 {
        let link = t.pick(&[true, false]);
        let off = t.limit(-33554432, 33554431);
        t.add_pc(format!("a64.branch {} {off}", bx(link)), format!("{} .{:+}", if link { "bl" } else { "b" }, off * 4));
    }
    for cond in 0..16 {
        let off = t.limit(-262144, 262143);
        t.add_pc(format!("a64.bcond {cond} {off}"), format!("b.{} .{:+}", CONDS[cond as usize], off * 4));
    }
    for _ in 0..30 {
        let (wide, nz, r) = (t.pick(&[true, false]), t.pick(&[true, false]), t.reg());
        t.add_pc(format!("a64.cbz {} {} {r}", bx(wide), bx(nz)), format!("{} {}, .+0", if nz { "cbnz" } else { "cbz" }, rz(wide, r)));
    }
    for _ in 0..24 {
        let (link, n) = (t.pick(&[true, false]), t.reg());
        t.add(format!("a64.branch_reg {} {n}", bx(link)), format!("{} {}", if link { "blr" } else { "br" }, xz(n)));
    }
    for _ in 0..12 {
        let n = t.reg();
        t.add(format!("a64.ret {n}"), format!("ret {}", xz(n)));
    }
    // floating point.
    for _ in 0..90 {
        let (double, op) = (t.pick(&[true, false]), t.range(0, 3));
        let (d, n, m) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
        let p = if double { "d" } else { "s" };
        t.add(format!("a64.farith {} {op} {d} {n} {m}", bx(double)), format!("{} {p}{d}, {p}{n}, {p}{m}", ["fmul", "fdiv", "fadd", "fsub"][op as usize]));
    }
    for _ in 0..40 {
        let (double, d, n, m) = (t.pick(&[true, false]), t.range(0, 31), t.range(0, 31), t.range(0, 31));
        let p = if double { "d" } else { "s" };
        t.add(format!("a64.fsqrt {} {d} {n}", bx(double)), format!("fsqrt {p}{d}, {p}{n}"));
        t.add(format!("a64.fcmp {} {n} {m}", bx(double)), format!("fcmp {p}{n}, {p}{m}"));
        let cond = t.range(0, 15);
        t.add(format!("a64.fcsel {} {d} {n} {m} {cond}", bx(double)), format!("fcsel {p}{d}, {p}{n}, {p}{m}, {}", CONDS[cond as usize]));
    }
    for _ in 0..16 {
        let (d, n) = (t.range(0, 31), t.range(0, 31));
        t.add(format!("a64.fmov {d} {n}"), format!("fmov d{d}, d{n}"));
    }
    for _ in 0..24 {
        let (d, n, to_fp) = (t.reg(), t.reg(), t.pick(&[true, false]));
        if to_fp {
            t.add(format!("a64.fmov_gen 1 {} {n}", d % 32), format!("fmov d{}, {}", d % 32, xz(n)));
        } else {
            t.add(format!("a64.fmov_gen 0 {d} {}", n % 32), format!("fmov {}, d{}", xz(d), n % 32));
        }
        t.add(format!("a64.scvtf {} {n}", d % 32), format!("scvtf d{}, {}", d % 32, xz(n)));
        t.add(format!("a64.fcvtzs {d} {}", n % 32), format!("fcvtzs {}, d{}", xz(d), n % 32));
        let widen = t.pick(&[true, false]);
        t.add(format!("a64.fcvt {} {} {}", bx(widen), d % 32, n % 32), if widen { format!("fcvt d{}, s{}", d % 32, n % 32) } else { format!("fcvt s{}, d{}", d % 32, n % 32) });
    }
    // the 256 constants of `fmov dd, #imm8`, as the double they stand for.
    for imm8 in 0..256u64 {
        let sign = (imm8 >> 7) & 1;
        let b = (imm8 >> 6) & 1;
        let low6 = imm8 & 63;
        let e = ((b ^ 1) << 10) | (if b == 1 { 0xFF } else { 0 }) << 2 | ((imm8 >> 4) & 3);
        let bits = (sign << 63) | (e << 52) | ((low6 & 15) << 48);
        let v = f64::from_bits(bits);
        let d = (imm8 % 32) as i64;
        t.add(format!("a64.fmov_imm {d} {}", bits as i64), format!("fmov d{d}, #{v:?}"));
    }
    // Advanced SIMD, 128 bits.
    let simd_ops: [(i64, &str, &str); 14] = [
        (1310727168, "and", "b"),
        (1319115776, "orr", "b"),
        (1847598080, "eor", "b"),
        (1314921472, "bic", "b"),
        (1851792384, "bsl", "b"),
        (1847604224, "cmhi", "b"),
        (1847616512, "umax", "b"),
        (1847608320, "ushl", "b"),
        (1310774272, "fadd", "f"),
        (1319162880, "fsub", "f"),
        (1847647232, "fmul", "f"),
        (1847655424, "fdiv", "f"),
        (1310778368, "fcmeq", "f"),
        (1856037888, "fcmgt", "f"),
    ];
    let simd_int: [(i64, &str); 6] = [(1310753792, "add"), (1847624704, "sub"), (1847593984, "uqadd"), (1847602176, "uqsub"), (1847626752, "cmeq"), (1310733312, "cmgt")];
    let arr_int = ["16b", "8h", "4s", "2d"];
    for (base, name, kind) in simd_ops {
        for _ in 0..3 {
            let (d, n, m) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
            match kind {
                "b" => t.add(format!("a64.simd3 {base} {d} {n} {m}"), format!("{name} v{d}.16b, v{n}.16b, v{m}.16b")),
                _ => {
                    for (sz, a) in [(0i64, "4s"), (1 << 22, "2d")] {
                        t.add(format!("a64.simd3 {} {d} {n} {m}", base | sz), format!("{name} v{d}.{a}, v{n}.{a}, v{m}.{a}"));
                    }
                }
            }
        }
    }
    // The ones the base of `fcmge` (1847649280) and `bsl` use differ by the second source: `fcmge` is the base itself.
    for sz in [0i64, 1 << 22] {
        let (d, n, m) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
        let a = if sz == 0 { "4s" } else { "2d" };
        t.add(format!("a64.simd3 {} {d} {n} {m}", 1847649280 | sz), format!("fcmge v{d}.{a}, v{n}.{a}, v{m}.{a}"));
    }
    for (base, name) in simd_int {
        for size in 0..4i64 {
            let (d, n, m) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
            let a = arr_int[size as usize];
            t.add(format!("a64.simd3 {} {d} {n} {m}", base | (size << 22)), format!("{name} v{d}.{a}, v{n}.{a}, v{m}.{a}"));
        }
    }
    for _ in 0..8 {
        let (d, n) = (t.range(0, 31), t.range(0, 31));
        t.add(format!("a64.eor_vec {d} {n} {d}"), format!("eor v{d}.8b, v{n}.8b, v{d}.8b"));
        t.add(format!("a64.simd_not {d} {n}"), format!("mvn v{d}.16b, v{n}.16b"));
        t.add(format!("a64.simd_addv8 {d} {n}"), format!("addv b{d}, v{n}.8b"));
        t.add(format!("a64.simd_cnt8 {d} {n}"), format!("cnt v{d}.8b, v{n}.8b"));
        let (r, k) = (t.reg(), t.range(0, 15));
        t.add(format!("a64.simd_ext {d} {n} {} {k}", (d + 7) % 32), format!("ext v{d}.16b, v{n}.16b, v{}.16b, #{k}", (d + 7) % 32));
        let m = (n + 3) % 32;
        t.add(format!("a64.rev64 {r} {m}"), format!("rev {}, {}", xz(r), xz(m)));
    }
    for (bits, arr, lane) in [(8i64, "16b", "b"), (16, "8h", "h"), (32, "4s", "s"), (64, "2d", "d")] {
        for _ in 0..4 {
            let (d, n, r) = (t.range(0, 31), t.range(0, 31), t.reg());
            let w = if bits == 64 { xz(r) } else { wz(r) };
            t.add(format!("a64.simd_dup_gen {bits} {d} {r}"), format!("dup v{d}.{arr}, {w}"));
            t.add(format!("a64.simd_dup_elem {bits} {d} {n}"), format!("dup v{d}.{arr}, v{n}.{lane}[0]"));
            let i = t.range(0, 128 / bits - 1);
            let dest = if bits == 64 { xz(r) } else { wz(r) };
            t.add(format!("a64.simd_umov {bits} {r} {n} {i}"), format!("umov {dest}, v{n}.{lane}[{i}]"));
            let shift = t.range(1, bits);
            t.add(format!("a64.simd_ushr {bits} {d} {n} {shift}"), format!("ushr v{d}.{arr}, v{n}.{arr}, #{shift}"));
        }
    }
    for _ in 0..16 {
        let clz = t.pick(&[true, false]);
        let (d, n) = (t.reg(), t.reg());
        t.add(format!("a64.bit_count {} {d} {n}", bx(clz)), format!("{} {}, {}", if clz { "clz" } else { "rbit" }, xz(d), xz(n)));
    }
    // exclusive and ordered accesses: the status register differs from the data and the base (constrained unpredictable otherwise).
    for _ in 0..24 {
        let (r, n) = (t.reg(), t.reg());
        t.add(format!("a64.ldaxr {r} {n}"), format!("ldaxr {}, [{}]", xz(r), xs(n)));
        t.add(format!("a64.ldar {r} {n}"), format!("ldar {}, [{}]", xz(r), xs(n)));
        t.add(format!("a64.stlr {r} {n}"), format!("stlr {}, [{}]", xz(r), xs(n)));
        let mut s = t.range(0, 30);
        while s == r || s == n {
            s = (s + 1) % 31;
        }
        t.add(format!("a64.stlxr {s} {r} {n}"), format!("stlxr {}, {}, [{}]", wz(s), xz(r), xs(n)));
    }
    for _ in 0..16 {
        let (d, n) = (t.reg(), t.reg());
        t.add(format!("a64.mov_sp {d} {n}"), format!("add {}, {}, #0", xs(d), xs(n)));
    }
    t.add("a64.NOP".into(), "nop".into());
    t.add("a64.BRK".into(), "brk #0".into());
    t.add("a64.SVC".into(), "svc #0".into());
    // The fixed registers of the translation, the forms it uses: `and sp, x28, #-16`.
    t.add("a64.logic_ri 1 0 31 28 -16".into(), "and sp, x28, #0xfffffffffffffff0".into());
    t.add("a64.mov_sp 31 28".into(), "add sp, x28, #0".into());
    t.add("a64.mov_sp 28 31".into(), "add x28, sp, #0".into());
    t.add("a64.ldst_index 0 1 30 28 -8".into(), "str x30, [x28, #-8]!".into());
    t.add("a64.ldst_index 1 0 30 28 8".into(), "ldr x30, [x28], #8".into());
    for cond in 0..16 {
        let wide = t.pick(&[true, false]);
        let (d, n, m) = (t.reg(), t.reg(), t.reg());
        t.add(format!("a64.csneg {} {d} {n} {m} {cond}", bx(wide)), format!("csneg {}, {}, {}, {}", rz(wide, d), rz(wide, n), rz(wide, m), CONDS[cond as usize]));
        let (imm, nzcv) = (t.range(0, 31), t.range(0, 15));
        t.add(format!("a64.ccmp_ri {} {n} {imm} {nzcv} {cond}", bx(wide)), format!("ccmp {}, #{imm}, #{nzcv}, {}", rz(wide, n), CONDS[cond as usize]));
    }
    for (mode, name) in ["frintn", "frintp", "frintm", "frintz", "frinta"].iter().enumerate() {
        for double in [true, false] {
            let (d, n) = (t.range(0, 31), t.range(0, 31));
            let p = if double { "d" } else { "s" };
            t.add(format!("a64.frint {} {mode} {d} {n}", bx(double)), format!("{name} {p}{d}, {p}{n}"));
        }
    }
    t
}

// ---------------------------------------------------------------------------------------------------------------- RV64

fn xr(n: i64) -> String {
    format!("x{n}")
}
fn fr(n: i64) -> String {
    format!("f{n}")
}

fn rv64_rows() -> Rows {
    let mut t = Rows::new(0x4C56_0001);
    for _ in 0..40 {
        let (rd, imm) = (t.range(0, 31), t.limit(0, 1048575));
        t.add(format!("rv64.lui {rd} {imm}"), format!("lui {}, 0x{imm:x}", xr(rd)));
        t.add(format!("rv64.auipc {rd} {imm}"), format!("auipc {}, 0x{imm:x}", xr(rd)));
    }
    for _ in 0..40 {
        let rd = t.range(0, 31);
        let off = t.limit(-524288, 524287) * 2;
        t.add_pc(format!("rv64.jal {rd} {off}"), format!("jal {}, .{:+}", xr(rd), off));
        let (rs1, imm) = (t.range(0, 31), t.limit(-2048, 2047));
        t.add(format!("rv64.jalr {rd} {rs1} {imm}"), format!("jalr {}, {imm}({})", xr(rd), xr(rs1)));
    }
    t.add("rv64.ret".into(), "jalr x0, 0(x1)".into());
    for (f3, name) in [(0, "beq"), (1, "bne"), (4, "blt"), (5, "bge"), (6, "bltu"), (7, "bgeu")] {
        for _ in 0..10 {
            let (a, b) = (t.range(0, 31), t.range(0, 31));
            let off = t.limit(-2048, 2047) * 2;
            t.add_pc(format!("rv64.btype {f3} {a} {b} {off}"), format!("{name} {}, {}, .{:+}", xr(a), xr(b), off));
        }
    }
    let rops: [(i64, i64, &str); 18] = [
        (0, 0, "add"),
        (32, 0, "sub"),
        (0, 1, "sll"),
        (0, 2, "slt"),
        (0, 3, "sltu"),
        (0, 4, "xor"),
        (0, 5, "srl"),
        (32, 5, "sra"),
        (0, 6, "or"),
        (0, 7, "and"),
        (1, 0, "mul"),
        (1, 1, "mulh"),
        (1, 2, "mulhsu"),
        (1, 3, "mulhu"),
        (1, 4, "div"),
        (1, 5, "divu"),
        (1, 6, "rem"),
        (1, 7, "remu"),
    ];
    for (f7, f3, name) in rops {
        for _ in 0..5 {
            let (rd, a, b) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
            t.add(format!("rv64.rop {f7} {f3} {rd} {a} {b}"), format!("{name} {}, {}, {}", xr(rd), xr(a), xr(b)));
        }
    }
    let ropws: [(i64, i64, &str); 10] = [(0, 0, "addw"), (32, 0, "subw"), (0, 1, "sllw"), (0, 5, "srlw"), (32, 5, "sraw"), (1, 0, "mulw"), (1, 4, "divw"), (1, 5, "divuw"), (1, 6, "remw"), (1, 7, "remuw")];
    for (f7, f3, name) in ropws {
        for _ in 0..4 {
            let (rd, a, b) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
            t.add(format!("rv64.ropw {f7} {f3} {rd} {a} {b}"), format!("{name} {}, {}, {}", xr(rd), xr(a), xr(b)));
        }
    }
    for name in ["add", "sub", "and_", "or_", "xor", "slt", "sltu", "mul", "mulh", "mulhu", "div", "divu", "rem", "remu"] {
        let (rd, a, b) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
        t.add(format!("rv64.{name} {rd} {a} {b}"), format!("{} {}, {}, {}", name.trim_end_matches('_'), xr(rd), xr(a), xr(b)));
    }
    for (f3, name) in [(0, "addi"), (2, "slti"), (3, "sltiu"), (4, "xori"), (6, "ori"), (7, "andi")] {
        for _ in 0..8 {
            let (rd, a, imm) = (t.range(0, 31), t.range(0, 31), t.limit(-2048, 2047));
            t.add(format!("rv64.opi {f3} {rd} {a} {imm}"), format!("{name} {}, {}, {imm}", xr(rd), xr(a)));
        }
    }
    for name in ["addi", "addiw", "andi", "ori", "xori", "sltiu"] {
        for _ in 0..6 {
            let (rd, a, imm) = (t.range(0, 31), t.range(0, 31), t.limit(-2048, 2047));
            t.add(format!("rv64.{name} {rd} {a} {imm}"), format!("{name} {}, {}, {imm}", xr(rd), xr(a)));
        }
    }
    for _ in 0..6 {
        let (rd, a) = (t.range(0, 31), t.range(0, 31));
        t.add(format!("rv64.mv {rd} {a}"), format!("addi {}, {}, 0", xr(rd), xr(a)));
    }
    for name in ["slli", "srli", "srai"] {
        for _ in 0..12 {
            let (rd, a, n) = (t.range(0, 31), t.range(0, 31), t.limit(0, 63));
            t.add(format!("rv64.{name} {rd} {a} {n}"), format!("{name} {}, {}, {n}", xr(rd), xr(a)));
        }
    }
    for (f3, name) in [(0, "lb"), (1, "lh"), (2, "lw"), (3, "ld"), (4, "lbu"), (5, "lhu"), (6, "lwu")] {
        for _ in 0..8 {
            let (rd, a, imm) = (t.range(0, 31), t.range(0, 31), t.limit(-2048, 2047));
            t.add(format!("rv64.load {f3} {rd} {a} {imm}"), format!("{name} {}, {imm}({})", xr(rd), xr(a)));
        }
    }
    for (f3, name) in [(0, "sb"), (1, "sh"), (2, "sw"), (3, "sd")] {
        for _ in 0..8 {
            let (b, a, imm) = (t.range(0, 31), t.range(0, 31), t.limit(-2048, 2047));
            t.add(format!("rv64.store {f3} {b} {a} {imm}"), format!("{name} {}, {imm}({})", xr(b), xr(a)));
        }
    }
    for (f3, ld, st) in [(2, "flw", "fsw"), (3, "fld", "fsd")] {
        for _ in 0..8 {
            let (r, a, imm) = (t.range(0, 31), t.range(0, 31), t.limit(-2048, 2047));
            t.add(format!("rv64.fload {f3} {r} {a} {imm}"), format!("{ld} {}, {imm}({})", fr(r), xr(a)));
            t.add(format!("rv64.fstore {f3} {r} {a} {imm}"), format!("{st} {}, {imm}({})", fr(r), xr(a)));
        }
    }
    // atomics, always `.aqrl`.
    for (f3, w) in [(3, "d"), (2, "w")] {
        for (f5, name) in [(0, "amoadd"), (1, "amoswap"), (4, "amoxor"), (8, "amoor"), (12, "amoand"), (3, "sc")] {
            for _ in 0..4 {
                let (rd, a, s) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
                t.add(format!("rv64.amo {f5} {f3} {rd} {a} {s}"), format!("{name}.{w}.aqrl {}, {}, ({})", xr(rd), xr(s), xr(a)));
            }
        }
        for _ in 0..4 {
            let (rd, a) = (t.range(0, 31), t.range(0, 31));
            t.add(format!("rv64.amo 2 {f3} {rd} {a} 0"), format!("lr.{w}.aqrl {}, ({})", xr(rd), xr(a)));
        }
    }
    for double in [true, false] {
        let p = if double { "d" } else { "s" };
        for (f5, name) in [(0, "fadd"), (1, "fsub"), (2, "fmul"), (3, "fdiv")] {
            for _ in 0..4 {
                let (rd, a, b) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
                t.add(format!("rv64.farith {} {f5} {rd} {a} {b}", bx(double)), format!("{name}.{p} {}, {}, {}, rne", fr(rd), fr(a), fr(b)));
            }
        }
        for _ in 0..4 {
            let (rd, a) = (t.range(0, 31), t.range(0, 31));
            t.add(format!("rv64.farith {} 11 {rd} {a} 0", bx(double)), format!("fsqrt.{p} {}, {}, rne", fr(rd), fr(a)));
            t.add(format!("rv64.fmv {} {rd} {a}", bx(double)), format!("fsgnj.{p} {}, {}, {}", fr(rd), fr(a), fr(a)));
            t.add(format!("rv64.fcvt_from_int {} {rd} {a}", bx(double)), format!("fcvt.{p}.l {}, {}, rne", fr(rd), xr(a)));
            t.add(format!("rv64.fcvt_to_int {} {rd} {a}", bx(double)), format!("fcvt.l.{p} {}, {}, rtz", xr(rd), fr(a)));
            t.add(format!("rv64.fmv_to_int {} {rd} {a}", bx(double)), format!("fmv.x.{} {}, {}", if double { "d" } else { "w" }, xr(rd), fr(a)));
            t.add(format!("rv64.fmv_from_int {} {rd} {a}", bx(double)), format!("fmv.{}.x {}, {}", if double { "d" } else { "w" }, fr(rd), xr(a)));
        }
        for (f3, name) in [(0, "fsgnj"), (1, "fsgnjn"), (2, "fsgnjx")] {
            let (rd, a, b) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
            t.add(format!("rv64.fsgn {} {f3} {rd} {a} {b}", bx(double)), format!("{name}.{p} {}, {}, {}", fr(rd), fr(a), fr(b)));
        }
        for (f3, name) in [(2, "feq"), (1, "flt"), (0, "fle")] {
            for _ in 0..3 {
                let (rd, a, b) = (t.range(0, 31), t.range(0, 31), t.range(0, 31));
                t.add(format!("rv64.fcmp {} {f3} {rd} {a} {b}", bx(double)), format!("{name}.{p} {}, {}, {}", xr(rd), fr(a), fr(b)));
            }
        }
    }
    for _ in 0..6 {
        let (rd, a) = (t.range(0, 31), t.range(0, 31));
        t.add(format!("rv64.fcvt_fp 1 {rd} {a}"), format!("fcvt.d.s {}, {}", fr(rd), fr(a)));
        t.add(format!("rv64.fcvt_fp 0 {rd} {a}"), format!("fcvt.s.d {}, {}", fr(rd), fr(a)));
    }
    t.add("rv64.NOP".into(), "addi x0, x0, 0".into());
    t.add("rv64.ECALL".into(), "ecall".into());
    t.add("rv64.EBREAK".into(), "ebreak".into());
    t.add("rv64.FENCE".into(), "fence iorw, iorw".into());
    t
}


/// The loads of constants and the addresses of the translation (`x64.sq`) at their edges, and `li` of RV64. The words are what the compiler makes (the
/// assembler has no text for them); `check_translation` decodes them with `objdump` and runs them, so the golden file holds words that were checked.
/// The text of a row is what the words must do: `x8 = V` (AArch64 `rax`), `x10 = V` (RV64 `li`), `load A`, `store A`, `x8 = base + A`.
fn translation_rows() -> Vec<(String, String)> {
    let mut rows = vec![];
    let values: [i64; 40] = [
        0, 1, -1, 2, 255, 256, 4095, 4096, 65535, 65536, 0xFFFF_0000, 0x7FFF_FFFF, 0x8000_0000, 0xFFFF_FFFF, 0x1_0000_0000, -0x8000, -0x8001, -65536, -65537, i64::MIN,
        i64::MAX, 0x00FF_00FF_00FF_00FF, 0x5555_5555_5555_5555, -0x5555_5555_5555_5556, 0x1234_5678_9ABC_DEF0, 0x7FFF_F7FF, 0x7FFF_F800, 0x7FFF_FFFF_FFFF_F800, -0x7FFF_F800, 0x0000_FFFF_0000_FFFF,
        0x0000_0000_FFFF_0000, -0x1_0000_0000, 0xFFFF_FFFF_0000, 0x0FF0_0FF0_0FF0_0FF0, 0x8000_0000_0000, 0xDEAD_BEEF, -0xDEAD_BEEF, 0xFF, 0xFF00, 1 << 40,
    ];
    for v in values {
        rows.push((format!("x64.arm_mov_ri {v}"), format!("x8 = {v}")));
        rows.push((format!("rv64.li 10 {v}"), format!("x10 = {v}")));
    }
    let disps: [i64; 28] = [
        -4097, -4096, -257, -256, -255, -9, -8, -1, 0, 1, 7, 8, 255, 256, 257, 4095, 4096, 4097, 4095 * 8, 4096 * 8, 4095 * 8 + 1, 32760, 32761, 1 << 20, -(1 << 20), 1 << 31, -(1 << 31), 1 << 32,
    ];
    for d in disps {
        for lg in 0..4 {
            rows.push((format!("x64.arm_load {lg} {d}"), format!("load {d}")));
            rows.push((format!("x64.arm_store {lg} {d}"), format!("store {d}")));
        }
        rows.push((format!("x64.arm_lea {d}"), format!("lea {d}")));
    }
    rows
}

/// Runs the words of a translation row (decoded by `objdump`) and checks what the text of the row says.
fn check_translation(tools: &Tools, rows: &[(String, String)], words: &[Vec<u32>], tag: &str) -> Vec<String> {
    const BASE: u64 = 0x0123_4567_89AB_CDEF;
    let (mut flat_a, mut own_a, mut flat_r, mut own_r) = (vec![], vec![], vec![], vec![]);
    for (i, (call, _)) in rows.iter().enumerate() {
        for &w in &words[i] {
            if call.starts_with("rv64.") {
                flat_r.push(w);
                own_r.push(i);
            } else {
                flat_a.push(w);
                own_a.push(i);
            }
        }
    }
    let dis_a = tools.disassemble("a64", &flat_a, &format!("{tag}-a64"));
    let dis_r = tools.disassemble("rv64", &flat_r, &format!("{tag}-rv64"));
    let mut cpus: Vec<Cpu> = (0..rows.len()).map(|_| Cpu::new()).collect();
    for c in cpus.iter_mut() {
        c.x[19] = BASE;
    }
    for (k, d) in dis_a.iter().enumerate() {
        cpus[own_a[k]].a64(d);
    }
    for (k, d) in dis_r.iter().enumerate() {
        cpus[own_r[k]].rv(d);
    }
    let mut bad = vec![];
    for (i, (call, text)) in rows.iter().enumerate() {
        let (what, num) = text.split_once(' ').map(|(a, b)| (a, b.trim_start_matches("= "))).unwrap();
        let ok = match what {
            "x8" => cpus[i].x[8] == num.parse::<i64>().unwrap() as u64,
            "x10" => cpus[i].x[10] == num.parse::<i64>().unwrap() as u64,
            "load" | "store" => cpus[i].mem == vec![BASE.wrapping_add(num.parse::<i64>().unwrap() as u64)],
            "lea" => cpus[i].x[8] == BASE.wrapping_add(num.parse::<i64>().unwrap() as u64),
            _ => false,
        };
        if !ok {
            bad.push(format!("{call}: words {:x?} do not do `{text}`", words[i]));
        }
    }
    bad
}

// ---------------------------------------------------------------------------------------------------------------- the tools

struct Tools {
    /// `wsl.exe -d Ubuntu` in front of every command (Windows).
    wsl: bool,
    scratch: PathBuf,
    /// The process that holds `/root/linux-slot.lock` of the distro for as long as the tools are in use (the Linux machine is shared: one job at a time, and
    /// one wait for the lock, not one for each of the dozens of tool calls); its standard input is closed to let go.
    holder: Option<std::process::Child>,
}

impl Drop for Tools {
    fn drop(&mut self) {
        if let Some(mut h) = self.holder.take() {
            drop(h.stdin.take());
            let _ = h.wait();
        }
    }
}

fn skip(why: &str) -> Option<Tools> {
    eprintln!("encoders: the assembler is not available here ({why}), the comparison with it is not run");
    None
}

fn tools() -> Option<Tools> {
    let need = "aarch64-linux-gnu-as riscv64-linux-gnu-as aarch64-linux-gnu-objdump riscv64-linux-gnu-objdump aarch64-linux-gnu-objcopy riscv64-linux-gnu-objcopy llvm-mc";
    let probe = format!("for t in {need}; do command -v $t > /dev/null || exit 1; done; exit 0");
    let scratch = common::scratch("enc");
    if cfg!(windows) {
        // The first start of the virtual machine can time out: ask again.
        let mut why = String::new();
        for _ in 0..3 {
            match Command::new("wsl").args(["-d", "Ubuntu", "--", "bash", "-c", &format!("test -d /root/.siq && {probe}")]).output() {
                Ok(o) if o.status.success() => {
                    let mut h = Command::new("wsl")
                        .args(["-d", "Ubuntu", "--", "flock", "-w", "7200", "/root/linux-slot.lock", "bash", "-c", "echo locked; read x"])
                        .stdin(std::process::Stdio::piped())
                        .stdout(std::process::Stdio::piped())
                        .spawn()
                        .expect("wsl");
                    let mut line = String::new();
                    std::io::BufRead::read_line(&mut std::io::BufReader::new(h.stdout.take().unwrap()), &mut line).unwrap();
                    assert!(line.starts_with("locked"), "the lock of the Linux slot was not given: {line:?}");
                    return Some(Tools { wsl: true, scratch, holder: Some(h) });
                }
                Ok(o) => why = format!("status {:?}", o.status.code()),
                Err(e) => why = e.to_string(),
            }
            std::thread::sleep(std::time::Duration::from_secs(5));
        }
        return skip(&format!("no WSL distro Ubuntu with /root/.siq and the cross binutils and llvm-mc ({why})"));
    } else if cfg!(target_os = "linux") {
        let ok = Command::new("bash").args(["-c", &probe]).output().map(|o| o.status.success()).unwrap_or(false);
        if !ok {
            return skip("the cross binutils or llvm-mc are not installed");
        }
        Some(Tools { wsl: false, scratch, holder: None })
    } else {
        skip("neither WSL nor a Linux host")
    }
}

impl Tools {
    /// The path as the shell of the tools sees it.
    fn path(&self, p: &Path) -> String {
        if !self.wsl {
            return p.to_string_lossy().into_owned();
        }
        let o = Command::new("wsl").args(["-d", "Ubuntu", "--", "wslpath", "-u", &p.to_string_lossy().replace('\\', "/")]).output().expect("wslpath");
        String::from_utf8_lossy(&o.stdout).trim().to_string()
    }
    fn run(&self, args: &[&str]) -> Result<(), String> {
        let script = self.path(&Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/encoders/enc.sh"));
        let out = if self.wsl {
            let mut c = Command::new("wsl");
            // This process holds the lock (`holder`).
            c.args(["-d", "Ubuntu", "--", "bash", &script]);
            c.args(args);
            common::output_within(&mut c)
        } else {
            let mut c = Command::new("bash");
            c.arg(&script).args(args);
            common::output_within(&mut c)
        }
        .map_err(|e| e.to_string())?;
        if out.status.success() { Ok(()) } else { Err(format!("{args:?}: status {:?}\n{}{}", out.status.code(), String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr))) }
    }
    /// The lines GNU `as` (or llvm-mc) made of `texts`: `Some(word)` or `None` when it refused the line. Warnings are returned too.
    fn assemble(&self, arch: &str, tool: &str, texts: &[String], tag: &str) -> (Vec<Option<u32>>, Vec<String>) {
        let inp = self.scratch.join(format!("{tag}.s"));
        let outp = self.scratch.join(format!("{tag}.out"));
        let mut s = String::new();
        for t in texts {
            assert!(!t.contains('\n'));
            s.push_str(t);
            s.push('\n');
        }
        std::fs::write(&inp, s).unwrap();
        self.run(&["asm", arch, tool, &self.path(&inp), &self.path(&outp)]).unwrap_or_else(|e| panic!("{e}"));
        let got = std::fs::read_to_string(&outp).unwrap();
        let words: Vec<Option<u32>> = got.lines().map(|l| l.strip_prefix("W ").map(|h| u32::from_str_radix(h.trim(), 16).unwrap())).collect();
        assert_eq!(words.len(), texts.len(), "{tag}: the assembler gave {} lines for {} texts", words.len(), texts.len());
        let warns = std::fs::read_to_string(format!("{}.warn", outp.display())).unwrap_or_default().lines().map(String::from).collect();
        (words, warns)
    }
    /// objdump of the words, one text per word.
    fn disassemble(&self, arch: &str, words: &[u32], tag: &str) -> Vec<String> {
        let inp = self.scratch.join(format!("{tag}.hex"));
        let outp = self.scratch.join(format!("{tag}.dis"));
        let mut s = String::new();
        for w in words {
            let _ = writeln!(s, "{w:08x}");
        }
        std::fs::write(&inp, s).unwrap();
        self.run(&["dis", arch, &self.path(&inp), &self.path(&outp)]).unwrap_or_else(|e| panic!("{e}"));
        let got = std::fs::read_to_string(&outp).unwrap();
        let v: Vec<String> = got.lines().map(|l| l.split_once('\t').map(|x| x.1).unwrap_or("").trim().to_string()).collect();
        assert_eq!(v.len(), words.len(), "{tag}: objdump gave {} lines for {} words", v.len(), words.len());
        v
    }
}

fn golden_path(arch: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/encoders/{arch}.golden"))
}

struct Golden {
    word: String,
    call: String,
    text: String,
}

fn read_golden(arch: &str) -> Vec<Golden> {
    let t = std::fs::read_to_string(golden_path(arch)).unwrap_or_default().replace("\r\n", "\n");
    t.lines()
        .filter(|l| !l.is_empty())
        .map(|l| {
            let f: Vec<&str> = l.split('\t').collect();
            Golden { word: f[0].to_string(), call: f[1].to_string(), text: f[2].to_string() }
        })
        .collect()
}

fn bless() -> bool {
    std::env::var("SIQ_BLESS").is_ok_and(|v| v == "1")
}

fn rows_of(arch: &str) -> Rows {
    if arch == "a64" { a64_rows() } else { rv64_rows() }
}

/// The rows of the golden file of the translation, as `Row`s (no assembler text).
fn translation_golden_rows() -> Rows {
    let mut r = Rows::new(0);
    for (call, text) in translation_rows() {
        r.add(call, text);
    }
    r
}

#[test]
fn the_golden_tables_are_the_rows_and_the_encoders_agree() {
    for arch in ["a64", "rv64", "x64"] {
        let rows = if arch == "x64" { translation_golden_rows() } else { rows_of(arch) };
        let gold = read_golden(arch);
        if !bless() {
            assert_eq!(gold.len(), rows.v.len(), "{arch}.golden has {} rows, the generator makes {}: SIQ_BLESS=1 with the assembler writes it", gold.len(), rows.v.len());
            for (g, r) in gold.iter().zip(&rows.v) {
                assert_eq!((&g.call, &g.text), (&r.call, &r.text), "{arch}.golden is not what the generator makes: SIQ_BLESS=1 writes it again");
            }
        }
    }
    // The Siqod side: every encoder gives the word the assembler gave (the interpreter runs `enc.sq`).
    if bless() {
        return;
    }
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let o = common::siq_in(&dir, &["test", "src/enc.sq"]);
    assert!(o.status == 0 && o.stdout.contains("encoders are the ones the assembler gives"), "{}{}", o.stdout, o.stderr);
    for l in o.stdout.lines().filter(|l| l.contains("enc.sq")) {
        assert!(!l.starts_with("FAIL"), "{}", o.stdout);
    }
}

#[test]
fn the_assembler_agrees_with_the_golden_tables() {
    let Some(tools) = tools() else { return };
    let mut checked = 0;
    for arch in ["a64", "rv64"] {
        let rows = rows_of(arch);
        let mut words: Vec<Option<u32>> = vec![None; rows.v.len()];
        let mut warnings = vec![];
        for (tool, llvm) in [("gas", false), ("llvm", true)] {
            let idx: Vec<usize> = (0..rows.v.len()).filter(|&i| rows.v[i].llvm == llvm).collect();
            if idx.is_empty() {
                continue;
            }
            let texts: Vec<String> = idx.iter().map(|&i| rows.v[i].text.clone()).collect();
            let (w, warn) = tools.assemble(arch, tool, &texts, &format!("{arch}-{tool}"));
            warnings.extend(warn);
            for (k, &i) in idx.iter().enumerate() {
                words[i] = w[k];
            }
        }
        let mut text = String::new();
        let mut refused = vec![];
        for (r, w) in rows.v.iter().zip(&words) {
            match w {
                Some(w) => {
                    let _ = writeln!(text, "{w:08x}\t{}\t{}", r.call, r.text);
                }
                None => {
                    // A value that is no logical immediate is refused by both, nothing else may be.
                    if r.text.starts_with("and ") || r.text.starts_with("orr ") || r.text.starts_with("eor ") || r.text.starts_with("ands ") || r.text.starts_with("fmov ") {
                        let _ = writeln!(text, "NONE\t{}\t{}", r.call, r.text);
                    } else {
                        refused.push(r.text.clone());
                    }
                }
            }
        }
        assert!(refused.is_empty(), "{arch}: the assembler refused {} lines, the first: {:?}", refused.len(), &refused[..refused.len().min(8)]);
        assert!(warnings.is_empty(), "{arch}: the assembler warned: {:?}", &warnings[..warnings.len().min(8)]);
        if bless() {
            std::fs::write(golden_path(arch), &text).unwrap();
        } else {
            let want = std::fs::read_to_string(golden_path(arch)).unwrap_or_default().replace("\r\n", "\n");
            assert_eq!(text, want, "{arch}.golden differs from what the assembler makes of the rows");
        }
        // The words decode, and the disassembly is the same instruction.
        let (idx, ws): (Vec<usize>, Vec<u32>) = words.iter().enumerate().filter_map(|(i, w)| w.map(|w| (i, w))).unzip();
        let dis = tools.disassemble(arch, &ws, &format!("{arch}-dis"));
        for (k, d) in dis.iter().enumerate() {
            assert!(!d.contains(".inst") && !d.contains("undefined") && !d.contains("unknown") && !d.contains("(bad)"), "{arch}: objdump cannot decode {:08x} (`{}`): {d}", ws[k], rows.v[idx[k]].text);
        }
        let again: Vec<usize> = (0..dis.len()).filter(|&k| rows.v[idx[k]].again).collect();
        let texts: Vec<String> = again.iter().map(|&k| dis[k].split("//").next().unwrap().trim().to_string()).collect();
        let (w2, warn2) = tools.assemble(arch, "gas", &texts, &format!("{arch}-again"));
        assert!(warn2.is_empty(), "{arch}: {:?}", &warn2[..warn2.len().min(4)]);
        for (j, &k) in again.iter().enumerate() {
            assert_eq!(w2[j], Some(ws[k]), "{arch}: `{}` disassembles to `{}`, which assembles to {:?}", rows.v[idx[k]].text, texts[j], w2[j]);
        }
        eprintln!("encoders: {arch}: {} rows, {} words equal to the assembler, {} refused by both, {} disassembled and assembled again, 0 mismatches", rows.v.len(), ws.len(), words.iter().filter(|w| w.is_none()).count(), again.len());
        checked += rows.v.len();
    }
    // The translation (`x64.sq`): the words are the compiler's own; objdump decodes them and a small machine runs them, and the golden file holds them.
    {
        let rows = translation_rows();
        let words: Vec<Vec<u32>> = if bless() {
            let calls: Vec<String> = rows.iter().map(|r| r.0.clone()).collect();
            siqod_calls(&calls, "x64golden").iter().map(|l| hex_words(l)).collect()
        } else {
            read_golden("x64").iter().map(|g| hex_words(&g.word)).collect()
        };
        assert_eq!(words.len(), rows.len(), "x64.golden has another number of rows than the generator");
        let bad = check_translation(&tools, &rows, &words, "x64golden");
        assert!(bad.is_empty(), "the translation: {:?}", &bad[..bad.len().min(6)]);
        if bless() {
            let mut text = String::new();
            for (r, w) in rows.iter().zip(&words) {
                let hex: Vec<String> = w.iter().map(|x| format!("{x:08x}")).collect();
                let _ = writeln!(text, "{}\t{}\t{}", hex.join(" "), r.0, r.1);
            }
            std::fs::write(golden_path("x64"), text).unwrap();
        }
        eprintln!("encoders: x64 translation: {} rows, {} words decoded by objdump and run, 0 mismatches", rows.len(), words.iter().map(|w| w.len()).sum::<usize>());
        checked += rows.len();
    }
    assert!(checked > 2000);
    let _ = std::fs::remove_dir_all(&tools.scratch);
}

// ---------------------------------------------------------------------------------------------------------------- the sweeps

/// The value of `#0x10`, `#-8`, `0x10` (a number the disassembler writes), as 64 bits.
fn imm_of(s: &str) -> u64 {
    let s = s.trim().trim_start_matches('#');
    let (neg, s) = match s.strip_prefix('-') {
        Some(r) => (true, r),
        None => (false, s),
    };
    let v = if let Some(h) = s.strip_prefix("0x") { u64::from_str_radix(h, 16).unwrap() } else { s.parse::<u64>().unwrap_or_else(|_| panic!("the number `{s}`")) };
    if neg { v.wrapping_neg() } else { v }
}

/// The operands of a disassembled line, split at the commas outside brackets.
fn operands(s: &str) -> Vec<String> {
    let (mut out, mut cur, mut depth) = (vec![], String::new(), 0);
    for c in s.chars() {
        match c {
            '[' => depth += 1,
            ']' => depth -= 1,
            _ => {}
        }
        if c == ',' && depth == 0 {
            out.push(cur.trim().to_string());
            cur.clear();
        } else {
            cur.push(c);
        }
    }
    if !cur.trim().is_empty() {
        out.push(cur.trim().to_string());
    }
    out
}

/// A tiny machine for the instructions a constant or an address is made of: registers `x0`-`x31` (31 reads 0 in AArch64 text as `xzr`), the
/// address of each memory access and what a register holds are what the test looks at.
struct Cpu {
    x: [u64; 33],
    /// The effective address of each load and store, in order.
    mem: Vec<u64>,
}

impl Cpu {
    fn new() -> Self {
        Cpu { x: [0; 33], mem: vec![] }
    }
    fn reg(&self, s: &str) -> u64 {
        match s {
            "xzr" | "wzr" => 0,
            "sp" => self.x[32],
            _ => {
                let n: usize = s[1..].parse().unwrap();
                if s.starts_with('w') { self.x[n] & 0xFFFF_FFFF } else { self.x[n] }
            }
        }
    }
    fn set(&mut self, s: &str, v: u64) {
        match s {
            "xzr" | "wzr" => {}
            "sp" => self.x[32] = v,
            _ => {
                let n: usize = s[1..].parse().unwrap();
                self.x[n] = if s.starts_with('w') { v & 0xFFFF_FFFF } else { v };
            }
        }
    }
    fn shifted(&self, ops: &[String], k: usize) -> u64 {
        // operand k is a register or an immediate, optionally followed by `lsl #n`.
        let v = if ops[k].starts_with('#') { imm_of(&ops[k]) } else { self.reg(&ops[k]) };
        match ops.get(k + 1).and_then(|s| s.strip_prefix("lsl ")) {
            Some(n) => v << imm_of(n),
            None => v,
        }
    }
    /// One AArch64 line (objdump, no aliases).
    fn a64(&mut self, line: &str) {
        let (m, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let ops = operands(rest);
        match m {
            "movz" => self.set(&ops[0], self.shifted(&ops, 1)),
            "movn" => self.set(&ops[0], !self.shifted(&ops, 1)),
            "movk" => {
                let sh = ops.get(2).and_then(|s| s.strip_prefix("lsl ")).map(imm_of).unwrap_or(0);
                let old = self.reg(&ops[0]);
                self.set(&ops[0], (old & !(0xFFFFu64 << sh)) | (imm_of(&ops[1]) << sh));
            }
            "orr" => {
                let v = self.reg(&ops[1]) | if ops[2].starts_with('#') { imm_of(&ops[2]) } else { self.shifted(&ops, 2) };
                self.set(&ops[0], v);
            }
            "add" => self.set(&ops[0], self.reg(&ops[1]).wrapping_add(self.shifted(&ops, 2))),
            "sub" => self.set(&ops[0], self.reg(&ops[1]).wrapping_sub(self.shifted(&ops, 2))),
            _ if m.starts_with("ld") || m.starts_with("st") => {
                let mem = ops.last().unwrap().trim_start_matches('[').trim_end_matches(']').to_string();
                let parts: Vec<String> = mem.split(',').map(|s| s.trim().to_string()).collect();
                let mut a = self.reg(&parts[0]);
                if let Some(p) = parts.get(1) {
                    a = a.wrapping_add(if p.starts_with('#') { imm_of(p) } else { self.reg(p) });
                }
                self.mem.push(a);
            }
            _ => panic!("the test machine does not know `{line}`"),
        }
    }
    /// One RISC-V line (objdump, numeric registers, no aliases).
    fn rv(&mut self, line: &str) {
        // objdump adds `# 0x...` (the value as a 64-bit address) to some lines.
        let line = line.split(" #").next().unwrap();
        let (m, rest) = line.split_once(char::is_whitespace).unwrap_or((line, ""));
        let ops: Vec<String> = rest.split(',').map(|s| s.trim().to_string()).collect();
        let r = |s: &str| -> usize { s[1..].parse().unwrap() };
        let sext32 = |v: u64| v as u32 as i32 as i64 as u64;
        match m {
            "lui" => self.x[r(&ops[0])] = sext32(imm_of(&ops[1]) << 12),
            "addi" => self.x[r(&ops[0])] = self.x[r(&ops[1])].wrapping_add(imm_of(&ops[2])),
            "addiw" => self.x[r(&ops[0])] = sext32(self.x[r(&ops[1])].wrapping_add(imm_of(&ops[2]))),
            "slli" => self.x[r(&ops[0])] = self.x[r(&ops[1])] << imm_of(&ops[2]),
            _ => panic!("the test machine does not know `{line}`"),
        }
        self.x[0] = 0;
    }
}

/// `siq test src/enc.sq` with the calls of `lines`: the line of words (or `NONE`, or a number) each gave.
fn siqod_calls(lines: &[String], tag: &str) -> Vec<String> {
    let dir = common::scratch(&format!("encsweep-{tag}"));
    let (inp, outp) = (dir.join("in.txt"), dir.join("out.txt"));
    std::fs::write(&inp, lines.join("\n") + "\n").unwrap();
    let selfhost = Path::new(env!("CARGO_MANIFEST_DIR")).join("../selfhost");
    let mut c = Command::new(common::siq());
    c.current_dir(selfhost).args(["test", "src/enc.sq"]).env("SIQ_ENC_IN", &inp).env("SIQ_ENC_OUT", &outp);
    let o = common::out_of(common::output_within(&mut c).unwrap());
    // The golden tests of `enc.sq` run too and may fail while the files are being written: the answers are what counts here.
    let got: Vec<String> = std::fs::read_to_string(&outp).unwrap_or_else(|_| panic!("no answers:\n{}{}", o.stdout, o.stderr)).lines().map(String::from).collect();
    assert_eq!(got.len(), lines.len(), "{tag}: {} answers for {} calls", got.len(), lines.len());
    let _ = std::fs::remove_dir_all(&dir);
    got
}

fn hex_words(s: &str) -> Vec<u32> {
    s.split_whitespace().map(|h| u32::from_str_radix(h, 16).unwrap()).collect()
}

/// Constants for the sweeps of immediates: the edges, the neighbours of the powers of two, the boundary of `li` (0x7FFFF7FF to 0x80000800 whole),
/// numbers made of 16-bit pieces that are 0 or all ones, and uniform values.
fn sweep_values(n: usize, seed: u64) -> Vec<i64> {
    let mut rng = Rng(seed);
    let mut v: Vec<i64> = vec![0, 1, -1, i64::MIN, i64::MAX, i64::MIN + 1, i64::MAX - 1];
    for k in 0..64 {
        for d in -3i64..=3 {
            v.push((1i64.wrapping_shl(k)).wrapping_add(d));
            v.push((1i64.wrapping_shl(k)).wrapping_neg().wrapping_add(d));
        }
    }
    for x in 0x7FFF_F7FFi64..=0x8000_0800 {
        v.push(x);
        v.push(-x);
    }
    for x in -2100i64..=2100 {
        v.push(x);
        v.push(x << 12);
        v.push((x << 12) + 2047);
        v.push(x << 32);
    }
    while v.len() < n {
        let r = rng.below(6);
        let x = match r {
            0 => rng.next() as i64,
            1 => (rng.next() as i64) >> rng.below(64),
            2 => {
                let mut x = 0u64;
                for k in 0..4 {
                    let rnd = rng.next() & 0xFFFF;
                    let piece = rng.pick(&[0u64, 0xFFFF, rnd, 0x8000, 0x7FFF]);
                    x |= piece << (16 * k);
                }
                x as i64
            }
            3 => (rng.next() as i64) & (rng.next() as i64),
            4 => ((rng.next() & 0xFFFF_FFFF) as i64) << rng.below(33),
            _ => (rng.next() as i64) >> 32,
        };
        v.push(x);
    }
    v.truncate(n.max(v.len().min(n)));
    v
}

#[test]
fn the_sweeps_agree_with_the_assembler() {
    let Some(tools) = tools() else { return };
    let n: usize = std::env::var("SIQ_ENC_SWEEP").ok().and_then(|s| s.parse().ok()).unwrap_or(100_000);
    let mut report = vec![];

    // (1) Logical immediates: the same refusals and the same fields as the assembler, 64 and 32 bit.
    {
        let vals = sweep_values(n, 1);
        let mut calls = vec![];
        let mut texts = vec![];
        for (k, &v) in vals.iter().enumerate() {
            let wide = k % 2 == 0;
            let u = if wide { v as u64 } else { (v as u64) & 0xFFFF_FFFF };
            // half of the values are made logical immediates first (or one step from being one), so that both outcomes are well represented.
            let u = if k % 4 < 2 { u } else {
                let mut rng = Rng(v as u64 ^ 0x9E37);
                logical_candidate(&mut rng, wide)
            };
            calls.push(format!("a64.logic_ri {} 0 0 0 {}", bx(wide), if wide { u as i64 } else { u as u32 as i64 }));
            texts.push(if wide { format!("and x0, x0, #0x{u:x}") } else { format!("and w0, w0, #0x{u:x}") });
        }
        let (words, warns) = tools.assemble("a64", "gas", &texts, "sweep-bitmask");
        assert!(warns.is_empty());
        let ours = siqod_calls(&calls, "bitmask");
        let mut mismatches = vec![];
        let (mut accepted, mut refused) = (0, 0);
        for i in 0..calls.len() {
            let want = words[i].map(|w| format!("{w:08x}")).unwrap_or("NONE".into());
            if words[i].is_some() { accepted += 1 } else { refused += 1 }
            if ours[i] != want {
                mismatches.push(format!("{} -> {}, the assembler: {want} (`{}`)", calls[i], ours[i], texts[i]));
            }
        }
        report.push(format!("logical immediates: {} values ({accepted} accepted, {refused} refused by both), {} mismatches", calls.len(), mismatches.len()));
        assert!(mismatches.is_empty(), "bitmask differs from the assembler: {:?}", &mismatches[..mismatches.len().min(8)]);
    }

    // (2) `fmov dd, #imm`: the constants and what is not one.
    {
        let mut rng = Rng(77);
        let mut bits: Vec<u64> = vec![];
        for imm8 in 0..256u64 {
            let (sign, b) = ((imm8 >> 7) & 1, (imm8 >> 6) & 1);
            let e = ((b ^ 1) << 10) | ((if b == 1 { 0xFF } else { 0 }) << 2) | ((imm8 >> 4) & 3);
            let c = (sign << 63) | (e << 52) | ((imm8 & 15) << 48);
            bits.push(c);
            // GNU as reads the decimal text of an immediate as a single precision number: a flip below bit 29 does not show in it.
            for k in [29u32, 35, 47, 52, 56, 60, 61, 62, 63] {
                bits.push(c ^ (1u64 << k));
            }
        }
        while bits.len() < n / 5 {
            let e = 1000 + rng.below(48);
            let frac = rng.next() & 0xF_FFFF_FFFF_FFFF;
            if (frac >> 29) & 0x7FFFF != 0 {
                bits.push((rng.below(2) << 63) | (e << 52) | frac);
            }
            bits.push((rng.below(2) << 63) | (e << 52) | ((rng.next() & 15) << 48));
        }
        bits.retain(|&b| f64::from_bits(b).is_finite() && f64::from_bits(b) != 0.0);
        let calls: Vec<String> = bits.iter().map(|&b| format!("a64.fmov_imm 0 {}", b as i64)).collect();
        let texts: Vec<String> = bits.iter().map(|&b| format!("fmov d0, #{:?}", f64::from_bits(b))).collect();
        let (words, _) = tools.assemble("a64", "gas", &texts, "sweep-fmov");
        let ours = siqod_calls(&calls, "fmov");
        let mut bad = vec![];
        let (mut yes, mut no) = (0, 0);
        for i in 0..calls.len() {
            let want = words[i].map(|w| format!("{w:08x}")).unwrap_or("NONE".into());
            if words[i].is_some() { yes += 1 } else { no += 1 }
            if ours[i] != want {
                bad.push(format!("{} -> {}, the assembler: {want} (`{}`)", calls[i], ours[i], texts[i]));
            }
        }
        report.push(format!("fmov immediates: {} values ({yes} constants, {no} not), {} mismatches", calls.len(), bad.len()));
        assert!(bad.is_empty(), "fmov_imm differs from the assembler: {:?}", &bad[..bad.len().min(8)]);
    }

    // (3) RV64 `li`: the words, decoded by objdump, load the value; the length is the one `li_len` says; `hi20` and `lo12` rebuild an offset.
    {
        let vals = sweep_values(n, 3);
        let calls: Vec<String> = vals.iter().map(|v| format!("rv64.li 10 {v}")).collect();
        let lens: Vec<String> = vals.iter().map(|v| format!("rv64.li_len {v}")).collect();
        let ours = siqod_calls(&calls, "li");
        let our_len = siqod_calls(&lens, "li_len");
        let mut flat = vec![];
        let mut owner = vec![];
        for (i, l) in ours.iter().enumerate() {
            for w in hex_words(l) {
                flat.push(w);
                owner.push(i);
            }
        }
        let dis = tools.disassemble("rv64", &flat, "sweep-li");
        let mut cpus: Vec<Cpu> = (0..vals.len()).map(|_| Cpu::new()).collect();
        for (k, d) in dis.iter().enumerate() {
            cpus[owner[k]].rv(d);
        }
        let mut bad = vec![];
        for (i, &v) in vals.iter().enumerate() {
            if cpus[i].x[10] != v as u64 {
                bad.push(format!("li x10, {v}: {} gives {:#x}", ours[i], cpus[i].x[10]));
            } else if our_len[i].parse::<usize>().unwrap() != hex_words(&ours[i]).len() {
                bad.push(format!("li_len {v} = {} but {} words", our_len[i], hex_words(&ours[i]).len()));
            }
        }
        report.push(format!("RV64 li: {} values, {} words decoded and run, {} mismatches", vals.len(), flat.len(), bad.len()));
        assert!(bad.is_empty(), "li: {:?}", &bad[..bad.len().min(8)]);
        // `auipc` + `jalr`/`addi`: the high and the low part rebuild the offset within +-2 GiB (not the last 2 KiB below 2^31: see the Log of 9.712).
        let mut rng = Rng(5);
        let offs: Vec<i64> = (0..n as i64 / 4).map(|k| if k < 4096 { k - 2048 } else if k < 8192 { (k - 6144) << 12 } else { (rng.next() as i64) >> 33 }).chain([0x7FFF_F7FF, i32::MIN as i64, 0x7FFF_F800]).collect();
        let hi: Vec<String> = offs.iter().map(|o| format!("rv64.hi20 {o}")).collect();
        let lo: Vec<String> = offs.iter().map(|o| format!("rv64.lo12 {o}")).collect();
        let (his, los) = (siqod_calls(&hi, "hi20"), siqod_calls(&lo, "lo12"));
        let mut bad = vec![];
        for (i, &o) in offs.iter().enumerate() {
            let h: i64 = his[i].parse().unwrap();
            let l: i64 = los[i].parse().unwrap();
            let rebuilt = (((h << 12) as u32 as i32) as i64) + l;
            let fits = o >= i32::MIN as i64 && o <= 0x7FFF_F7FF;
            if fits && rebuilt != o || !(-2048..=2047).contains(&l) || !(0..1 << 20).contains(&h) {
                bad.push(format!("offset {o}: hi20 {h} lo12 {l} rebuild {rebuilt}"));
            }
        }
        report.push(format!("RV64 hi20/lo12: {} offsets, {} mismatches", offs.len(), bad.len()));
        assert!(bad.is_empty(), "hi20/lo12: {:?}", &bad[..bad.len().min(8)]);
    }

    // (4) The translation to AArch64: constants, and the addresses of loads, stores and `lea`.
    {
        let vals = sweep_values(n, 4);
        let calls: Vec<String> = vals.iter().map(|v| format!("x64.arm_mov_ri {v}")).collect();
        let lens: Vec<String> = vals.iter().map(|v| format!("a64.mov_imm_len {v}")).collect();
        let ours = siqod_calls(&calls, "armmov");
        let our_len = siqod_calls(&lens, "movlen");
        let mut flat = vec![];
        let mut owner = vec![];
        for (i, l) in ours.iter().enumerate() {
            for w in hex_words(l) {
                flat.push(w);
                owner.push(i);
            }
        }
        let dis = tools.disassemble("a64", &flat, "sweep-armmov");
        let mut cpus: Vec<Cpu> = (0..vals.len()).map(|_| Cpu::new()).collect();
        for (k, d) in dis.iter().enumerate() {
            cpus[owner[k]].a64(d);
        }
        let mut bad = vec![];
        for (i, &v) in vals.iter().enumerate() {
            if cpus[i].x[8] != v as u64 {
                bad.push(format!("mov rax, {v}: {} gives {:#x}", ours[i], cpus[i].x[8]));
            } else if our_len[i].parse::<usize>().unwrap() != hex_words(&ours[i]).len() {
                bad.push(format!("mov_imm_len {v} = {} but {} words", our_len[i], hex_words(&ours[i]).len()));
            }
        }
        report.push(format!("AArch64 constants: {} values, {} words decoded and run, {} mismatches", vals.len(), flat.len(), bad.len()));
        assert!(bad.is_empty(), "arm constants: {:?}", &bad[..bad.len().min(8)]);
        // Addresses: base x19 holds BASE; one access of the size, at BASE + disp.
        const BASE: u64 = 0x0123_4567_89AB_CDEF;
        let mut rng = Rng(9);
        let mut disps: Vec<i64> = vec![];
        for lg in 0..4 {
            for k in [-4097i64, -4096, -257, -256, -255, -9, -8, -1, 0, 1, 7, 8, 255, 256, 257, 4095, 4096, 4097] {
                disps.push(k << lg);
                disps.push((k << lg) + 1);
            }
            disps.push(4095 << lg);
            disps.push(4096 << lg);
            disps.push((4095 << lg) + 1);
        }
        while disps.len() < n / 5 {
            disps.push(match rng.below(4) {
                0 => rng.range(-300, 300),
                1 => rng.range(-40000, 40000),
                2 => (rng.next() as i64) >> rng.below(63).max(1),
                _ => rng.range(-1 << 31, 1 << 31),
            });
        }
        for (what, kind) in [("load", "x64.arm_load"), ("store", "x64.arm_store"), ("lea", "x64.arm_lea")] {
            let mut calls = vec![];
            for (i, d) in disps.iter().enumerate() {
                if what == "lea" { calls.push(format!("{kind} {d}")) } else { calls.push(format!("{kind} {} {d}", i % 4)) }
            }
            let ours = siqod_calls(&calls, what);
            let (mut flat, mut owner) = (vec![], vec![]);
            for (i, l) in ours.iter().enumerate() {
                for w in hex_words(l) {
                    flat.push(w);
                    owner.push(i);
                }
            }
            let dis = tools.disassemble("a64", &flat, &format!("sweep-{what}"));
            let mut cpus: Vec<Cpu> = (0..disps.len()).map(|_| Cpu::new()).collect();
            for c in cpus.iter_mut() {
                c.x[19] = BASE;
            }
            for (k, d) in dis.iter().enumerate() {
                cpus[owner[k]].a64(d);
            }
            let mut bad = vec![];
            for (i, &d) in disps.iter().enumerate() {
                let want = BASE.wrapping_add(d as u64);
                let ok = if what == "lea" { cpus[i].x[8] == want } else { cpus[i].mem == vec![want] };
                if !ok {
                    bad.push(format!("{what} [rbx{d:+}]: {} gives {:?} / {:#x}, wanted {want:#x}", ours[i], cpus[i].mem, cpus[i].x[8]));
                }
            }
            report.push(format!("AArch64 {what} offsets: {} displacements, {} words decoded and run, {} mismatches", disps.len(), flat.len(), bad.len()));
            assert!(bad.is_empty(), "arm {what}: {:?}", &bad[..bad.len().min(8)]);
        }
    }
    for r in &report {
        eprintln!("encoders: sweep: {r}");
    }
    let _ = std::fs::remove_dir_all(&tools.scratch);
}
