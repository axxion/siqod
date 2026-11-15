//! x86-64 instruction encoder.
//!
//! Emits machine code directly: REX prefixes, ModRM/SIB addressing with the
//! shortest displacement, RIP-relative operands, labels with rel32 fixups, and
//! relocations against external symbols for the linker.
//!
//! With `arm` set, the same instructions are translated into AArch64 words
//! (`a64.rs`) instead, which is how the ARM64 backend reuses the code
//! generator and the runtime: registers map one to one, memory operands
//! become loads and stores with an address computed in a scratch register
//! where needed, `push`/`pop`/`call`/`ret` work on an emulated stack pointer
//! (x28), and the flags of the last flag-setting instruction decide how an
//! x86-64 condition reads the AArch64 flags (`Flags`).

use crate::a64;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reg(pub u8);

impl Reg {
    pub const RAX: Reg = Reg(0);
    pub const RCX: Reg = Reg(1);
    pub const RDX: Reg = Reg(2);
    pub const RBX: Reg = Reg(3);
    pub const RSP: Reg = Reg(4);
    pub const RBP: Reg = Reg(5);
    pub const RSI: Reg = Reg(6);
    pub const RDI: Reg = Reg(7);
    pub const R8: Reg = Reg(8);
    pub const R9: Reg = Reg(9);
    pub const R10: Reg = Reg(10);
    pub const R11: Reg = Reg(11);
    pub const R12: Reg = Reg(12);
    pub const R13: Reg = Reg(13);
    pub const R14: Reg = Reg(14);
    pub const R15: Reg = Reg(15);

    fn low(self) -> u8 {
        self.0 & 7
    }

    fn high(self) -> u8 {
        self.0 >> 3
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Xmm(pub u8);

/// Operand width of an integer instruction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    B8,
    B16,
    B32,
    B64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Label(pub u32);

/// A memory operand.
#[derive(Clone, Copy, Debug)]
pub enum Mem {
    /// `[base + index * scale + disp]`, scale in {1, 2, 4, 8}.
    Base { base: Reg, index: Option<(Reg, u8)>, disp: i32 },
    /// `[rip + label]`.
    Label(Label),
    /// `[rip + symbol]`, resolved by the linker.
    Sym(u32),
}

/// Relocation symbols at or above this value address the writable data
/// section (`symbol - DATA_SYM` is the byte offset); lower values are imports.
pub const DATA_SYM: u32 = 1 << 31;

impl Mem {
    /// `[rip + data + offset]`: a location in the writable data section.
    pub fn data(offset: u32) -> Mem {
        Mem::Sym(DATA_SYM + offset)
    }

    pub fn base(base: Reg, disp: i32) -> Mem {
        Mem::Base { base, index: None, disp }
    }

    pub fn indexed(base: Reg, index: Reg, scale: u8, disp: i32) -> Mem {
        Mem::Base { base, index: Some((index, scale)), disp }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cond {
    O = 0,
    No = 1,
    B = 2,
    Ae = 3,
    E = 4,
    Ne = 5,
    Be = 6,
    A = 7,
    S = 8,
    Ns = 9,
    P = 10,
    Np = 11,
    L = 12,
    Ge = 13,
    Le = 14,
    G = 15,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Alu {
    Add = 0,
    Or = 1,
    Adc = 2,
    Sbb = 3,
    And = 4,
    Sub = 5,
    Xor = 6,
    Cmp = 7,
}

/// Group-3 unary operations (`F7 /n`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Unary {
    Not = 2,
    Neg = 3,
    Mul = 4,
    Imul = 5,
    Div = 6,
    Idiv = 7,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shift {
    Shl = 4,
    Shr = 5,
    Sar = 7,
}

/// Scalar SSE arithmetic.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sse {
    Add = 0x58,
    Mul = 0x59,
    Sub = 0x5C,
    Div = 0x5E,
    Sqrt = 0x51,
    Min = 0x5D,
    Max = 0x5F,
}

/// The lanes of a packed operation: 8-, 32- and 64-bit integers, singles, doubles.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Pk {
    B,
    D,
    Q,
    Ps,
    Pd,
}

impl Pk {
    pub fn bits(self) -> u32 {
        match self {
            Pk::B => 8,
            Pk::D | Pk::Ps => 32,
            Pk::Q | Pk::Pd => 64,
        }
    }

    pub fn float(self) -> bool {
        matches!(self, Pk::Ps | Pk::Pd)
    }
}

/// Packed operations, `dst = dst op src` lane by lane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Vop {
    Add,
    Sub,
    /// Unsigned saturating `+` and `-` (bytes; on AArch64 also 64-bit lanes).
    AddSat,
    SubSat,
    /// Floats.
    Mul,
    Div,
    /// Floats: `dst` where it is less (greater) than `src`, else `src`.
    Min,
    Max,
    And,
    Or,
    Xor,
    /// `!dst & src`.
    AndNot,
    /// Lanes of all ones where equal, or where `dst > src` (signed; bytes and words).
    Eq,
    Gt,
    /// Unsigned maximum (bytes).
    MaxU,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelocKind {
    /// 32-bit PC-relative: `S + A - P`.
    Rel32,
    /// 64-bit absolute address: `S + A`.
    Abs64,
    /// AArch64 `adrp`: the 4 KiB page of `S + A` relative to the page of `P`.
    Page21,
    /// AArch64 `add` or load/store: the low 12 bits of `S + A`, scaled by the access size.
    PageOff12,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reloc {
    pub offset: usize,
    pub sym: u32,
    pub addend: i64,
    pub kind: RelocKind,
}

enum RmOperand {
    Reg(u8),
    Mem(Mem),
}

/// What the last flag-setting AArch64 instruction stands for, which decides
/// how an x86-64 condition reads its flags. AArch64 sets the carry on a
/// subtraction without borrow where x86-64 sets it on a borrow.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Flags {
    /// `cmp`, `sub`, `neg`: carry inverted.
    #[default]
    Sub,
    /// `add` and logical operations: carry as on x86-64.
    Add,
    /// Overflow of a multiplication: `ne` when it overflowed.
    Mul,
    /// `fcmp`: unordered sets C and V.
    Float,
}

/// Second operand of an AArch64 data-processing instruction.
#[derive(Clone, Copy)]
enum Src {
    Reg(u32),
    Imm(i64),
}

/// An AArch64 address.
#[derive(Clone, Copy)]
enum Addr {
    /// Base and an offset that is a multiple of the access size.
    Scaled(u32, i32),
    /// Base and a 9-bit signed offset.
    Unscaled(u32, i32),
    /// Base and an index, shifted by the access size or not.
    Index(u32, u32, bool),
    /// Base holding the page of a symbol; the access adds its low bits.
    Page(u32, u32),
}

// Kinds of AArch64 label references.
const FIX_B26: u8 = 0;
const FIX_B19: u8 = 1;
const FIX_PAGE: u8 = 2;
const FIX_LO12: u8 = 3;

#[derive(Default)]
pub struct Asm {
    pub code: Vec<u8>,
    labels: Vec<Option<usize>>,
    /// (position of rel32, label, bytes after the rel32 that belong to the instruction).
    fixups: Vec<(usize, Label, usize)>,
    pub relocs: Vec<Reloc>,
    /// Translate into AArch64.
    pub arm: bool,
    /// AArch64 label references: (position of the instruction, label, kind).
    arm_fixups: Vec<(usize, Label, u8)>,
    flags: Flags,
    /// AArch64: the routine `syscall` calls (Linux system calls on top of the C library).
    pub shim: Option<Label>,
    /// AArch64: the first instruction with no translation, reported by `finish`.
    arm_error: Option<String>,
    /// AArch64: the x86-64 stack pointer is x28 plus this many bytes. Pushes, pops and
    /// adjustments of rsp only change it, so that they do not wait on each other, until code
    /// needs x28 itself (a call, a branch, a label, rsp as a value).
    sp_off: i32,
    /// AArch64: the last instruction, when the next one may merge into it.
    last: Last,
    /// AArch64: x9 holds `[base + disp]` of this size (log2 of bytes) after a `cmp` of memory,
    /// until another instruction than a conditional branch follows.
    t2_mem: Option<(u8, i32, u32)>,
    /// AArch64: constants the code generator keeps in registers here (in loops), used in place of
    /// immediates the instructions cannot hold.
    pub arm_consts: Vec<(i64, Reg)>,
    /// AArch64: the run of pops that ends the code (`pop_end` is the code's length after it): the
    /// position of its first word and that word's offset from the pending stack pointer.
    pop_start: Option<(usize, i32)>,
    pop_end: usize,
    /// AArch64: per label, the label of the word before it that pushes the return address
    /// (`str x30, [x28, #-8]!`), for calls made before the label is bound: they are one `bl`.
    stubs: Vec<Option<Label>>,
}

/// An AArch64 instruction the next one may merge into (always the last word of the code).
#[derive(Clone, Copy, Default)]
enum Last {
    #[default]
    None,
    /// `stur r, [x28, #off]` of a push.
    Push(u32, i32),
    /// `stp lo, hi, [x28, #off]` of two pushes.
    PushPair(u32, u32, i32),
    /// `ldur r, [x28, #off]` of a pop.
    Pop(u32, i32),
    /// `mov d, s` (64-bit).
    Mov(u32, u32),
    /// The two words of `setcc` into `r` with the AArch64 condition.
    Setcc(u32, u32),
}

impl Asm {
    pub fn new() -> Asm {
        Asm::default()
    }

    pub fn pos(&self) -> usize {
        self.code.len()
    }

    pub fn new_label(&mut self) -> Label {
        self.labels.push(None);
        self.stubs.push(None);
        Label(self.labels.len() as u32 - 1)
    }

    pub fn bind(&mut self, l: Label) {
        if self.arm {
            self.arm_sync();
            self.last = Last::None;
            self.pop_start = None;
            if let Some(s) = self.stubs[l.0 as usize] {
                // Code that falls into the label jumps over the push.
                if !self.arm_ends_flow() {
                    self.arm_fixup(l, FIX_B26, a64::branch(false, 0));
                }
                self.labels[s.0 as usize] = Some(self.code.len());
                self.word(a64::ldst_index(0, true, a64::LR, a64::SP, -8));
            }
        }
        assert!(self.labels[l.0 as usize].is_none(), "label bound twice");
        self.labels[l.0 as usize] = Some(self.code.len());
    }

    pub fn label_pos(&self, l: Label) -> Option<usize> {
        self.labels[l.0 as usize]
    }

    /// Resolve label references. Fails if a referenced label was never bound.
    pub fn finish(&mut self) -> Result<(), String> {
        if let Some(e) = &self.arm_error {
            return Err(e.clone());
        }
        for &(pos, l, tail) in &self.fixups {
            let target = self.labels[l.0 as usize].ok_or_else(|| format!("label {} is never bound", l.0))?;
            let rel = target as i64 - (pos as i64 + 4 + tail as i64);
            let rel = i32::try_from(rel).map_err(|_| "jump out of rel32 range".to_string())?;
            self.code[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
        }
        self.fixups.clear();
        // AArch64: code is placed at a page boundary, so pages are those of code offsets.
        for &(pos, l, kind) in &self.arm_fixups {
            let target = self.labels[l.0 as usize].ok_or_else(|| format!("label {} is never bound", l.0))? as i64;
            let p = pos as i64;
            let (field, bits) = match kind {
                FIX_B26 => ((target - p) >> 2, 26),
                FIX_B19 => ((target - p) >> 2, 19),
                FIX_PAGE => ((target >> 12) - (p >> 12), 21),
                _ => (target & 0xFFF, 13),
            };
            if field < -(1 << (bits - 1)) || field >= 1 << (bits - 1) {
                return Err("branch out of AArch64 range".into());
            }
            let w = u32::from_le_bytes(self.code[pos..pos + 4].try_into().unwrap());
            let w = w | match kind {
                FIX_B26 => a64::branch(false, field) & 0x03FF_FFFF,
                // `b.cond`, `cbz` and `cbnz` hold the offset in the same bits.
                FIX_B19 => (field as u32 & 0x7FFFF) << 5,
                FIX_PAGE => a64::adr(false, 0, field) & 0x7FFF_FFFF,
                _ => (field as u32) << 10,
            };
            self.code[pos..pos + 4].copy_from_slice(&w.to_le_bytes());
        }
        self.arm_fixups.clear();
        Ok(())
    }

    fn byte(&mut self, b: u8) {
        self.code.push(b);
    }

    fn bytes(&mut self, bs: &[u8]) {
        self.code.extend_from_slice(bs);
    }

    fn imm32(&mut self, v: i32) {
        self.bytes(&v.to_le_bytes());
    }

    /// Emit one instruction.
    /// `prefix`: mandatory prefix (66/F2/F3) placed before REX. `reg`: ModRM.reg (register or `/digit`).
    /// `force_rex`: byte operations on SPL/BPL/SIL/DIL need a REX prefix. `imm_len`: immediate bytes that follow.
    #[allow(clippy::too_many_arguments)]
    fn emit(&mut self, prefix: Option<u8>, size16: bool, w: bool, op: &[u8], reg: u8, rm: RmOperand, force_rex: bool, imm_len: usize) {
        if size16 {
            self.byte(0x66);
        }
        if let Some(p) = prefix {
            self.byte(p);
        }
        let (x, b) = match &rm {
            RmOperand::Reg(r) => (0, r >> 3),
            RmOperand::Mem(Mem::Base { base, index, .. }) => (index.map_or(0, |(i, _)| i.high()), base.high()),
            RmOperand::Mem(_) => (0, 0),
        };
        let rex = 0x40 | (u8::from(w) << 3) | ((reg >> 3) << 2) | (x << 1) | b;
        if rex != 0x40 || force_rex {
            self.byte(rex);
        }
        self.bytes(op);
        let reg = reg & 7;
        match rm {
            RmOperand::Reg(r) => self.byte(0xC0 | (reg << 3) | (r & 7)),
            RmOperand::Mem(Mem::Label(l)) => {
                self.byte((reg << 3) | 0b101);
                self.fixups.push((self.code.len(), l, imm_len));
                self.imm32(0);
            }
            RmOperand::Mem(Mem::Sym(s)) => {
                self.byte((reg << 3) | 0b101);
                self.relocs.push(Reloc { offset: self.code.len(), sym: s, addend: -4 - imm_len as i64, kind: RelocKind::Rel32 });
                self.imm32(0);
            }
            RmOperand::Mem(Mem::Base { base, index, disp }) => {
                // rbp/r13 cannot be encoded with mod=00 (that means RIP/disp32): use disp8 = 0.
                let md = if disp == 0 && base.low() != 5 {
                    0b00
                } else if i8::try_from(disp).is_ok() {
                    0b01
                } else {
                    0b10
                };
                match index {
                    None if base.low() != 4 => self.byte((md << 6) | (reg << 3) | base.low()),
                    _ => {
                        // SIB form, required for rsp/r12 bases and for indexes.
                        self.byte((md << 6) | (reg << 3) | 0b100);
                        let (idx, scale) = match index {
                            Some((i, s)) => {
                                assert!(i != Reg::RSP, "rsp cannot be an index");
                                (i.low(), match s {
                                    1 => 0,
                                    2 => 1,
                                    4 => 2,
                                    8 => 3,
                                    _ => panic!("scale must be 1, 2, 4 or 8"),
                                })
                            }
                            None => (0b100, 0),
                        };
                        self.byte((scale << 6) | (idx << 3) | base.low());
                    }
                }
                match md {
                    0b01 => self.byte(disp as i8 as u8),
                    0b10 => self.imm32(disp),
                    _ => {}
                }
            }
        }
    }

    // ------------------------------------------------------------ moves

    pub fn mov_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        if self.arm {
            if size == Size::B64 && (dst == Reg::RSP || src == Reg::RSP) {
                // rsp as x28 plus the pending offset; writing it discards the offset.
                if src == Reg::RSP {
                    if dst != Reg::RSP {
                        self.arm_add_imm(a64::GPR[dst.0 as usize], a64::SP, self.sp_off as i64);
                    }
                    return;
                }
                self.sp_off = 0;
            }
            self.arm_sp_regs(&[dst, src]);
            return self.arm_mov_rr(size, dst, src);
        }
        let op = if size == Size::B8 { 0x88 } else { 0x89 };
        let rex8 = size == Size::B8 && (src.0 >= 4 || dst.0 >= 4);
        self.emit(None, size == Size::B16, size == Size::B64, &[op], src.0, RmOperand::Reg(dst.0), rex8, 0);
    }

    /// Load a 64-bit constant with the shortest encoding.
    pub fn mov_ri(&mut self, dst: Reg, v: i64) {
        if self.arm {
            return self.arm_mov_imm(a64::GPR[dst.0 as usize], v);
        }
        if (0..=u32::MAX as i64).contains(&v) {
            // `mov r32, imm32` zero-extends.
            if dst.high() != 0 {
                self.byte(0x41);
            }
            self.byte(0xB8 + dst.low());
            self.imm32(v as u32 as i32);
        } else if let Ok(v32) = i32::try_from(v) {
            self.emit(None, false, true, &[0xC7], 0, RmOperand::Reg(dst.0), false, 4);
            self.imm32(v32);
        } else {
            self.byte(0x48 | dst.high());
            self.byte(0xB8 + dst.low());
            self.bytes(&v.to_le_bytes());
        }
    }

    /// Load, zero-extending narrow values to 64 bits.
    pub fn load(&mut self, size: Size, dst: Reg, m: Mem) {
        if self.arm {
            self.arm_ldst(size, false, 1, a64::GPR[dst.0 as usize], m);
            if dst == Reg::RSP {
                self.sp_off = 0;
            }
            return;
        }
        match size {
            Size::B8 => self.emit(None, false, false, &[0x0F, 0xB6], dst.0, RmOperand::Mem(m), false, 0),
            Size::B16 => self.emit(None, false, false, &[0x0F, 0xB7], dst.0, RmOperand::Mem(m), false, 0),
            Size::B32 => self.emit(None, false, false, &[0x8B], dst.0, RmOperand::Mem(m), false, 0),
            Size::B64 => self.emit(None, false, true, &[0x8B], dst.0, RmOperand::Mem(m), false, 0),
        }
    }

    /// Load, sign-extending narrow values to 64 bits.
    pub fn load_signed(&mut self, size: Size, dst: Reg, m: Mem) {
        if self.arm {
            return self.arm_ldst(size, false, if size == Size::B64 { 1 } else { 2 }, a64::GPR[dst.0 as usize], m);
        }
        match size {
            Size::B8 => self.emit(None, false, true, &[0x0F, 0xBE], dst.0, RmOperand::Mem(m), false, 0),
            Size::B16 => self.emit(None, false, true, &[0x0F, 0xBF], dst.0, RmOperand::Mem(m), false, 0),
            Size::B32 => self.emit(None, false, true, &[0x63], dst.0, RmOperand::Mem(m), false, 0),
            Size::B64 => self.emit(None, false, true, &[0x8B], dst.0, RmOperand::Mem(m), false, 0),
        }
    }

    pub fn store(&mut self, size: Size, m: Mem, src: Reg) {
        if self.arm {
            self.arm_sp_regs(&[src]);
            return self.arm_ldst(size, false, 0, a64::GPR[src.0 as usize], m);
        }
        let op = if size == Size::B8 { 0x88 } else { 0x89 };
        self.emit(None, size == Size::B16, size == Size::B64, &[op], src.0, RmOperand::Mem(m), size == Size::B8 && src.0 >= 4, 0);
    }

    /// Store an immediate (sign-extended to 64 bits for `B64`).
    pub fn store_imm(&mut self, size: Size, m: Mem, v: i32) {
        if self.arm {
            return self.arm_store_imm(size, m, v);
        }
        match size {
            Size::B8 => {
                self.emit(None, false, false, &[0xC6], 0, RmOperand::Mem(m), false, 1);
                self.byte(v as u8);
            }
            Size::B16 => {
                self.emit(None, true, false, &[0xC7], 0, RmOperand::Mem(m), false, 2);
                self.bytes(&(v as i16).to_le_bytes());
            }
            _ => {
                self.emit(None, false, size == Size::B64, &[0xC7], 0, RmOperand::Mem(m), false, 4);
                self.imm32(v);
            }
        }
    }

    /// Sign-extend the low `size` bits of `src` into `dst` (64-bit).
    pub fn movsx_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        if self.arm {
            self.arm_sp_regs(&[dst, src]);
            return self.arm_extend(true, size, dst, src);
        }
        match size {
            Size::B8 => self.emit(None, false, true, &[0x0F, 0xBE], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B16 => self.emit(None, false, true, &[0x0F, 0xBF], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B32 => self.emit(None, false, true, &[0x63], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B64 => self.mov_rr(Size::B64, dst, src),
        }
    }

    /// Zero-extend the low `size` bits of `src` into `dst`.
    pub fn movzx_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        if self.arm {
            self.arm_sp_regs(&[dst, src]);
            return self.arm_extend(false, size, dst, src);
        }
        match size {
            Size::B8 => self.emit(None, false, false, &[0x0F, 0xB6], dst.0, RmOperand::Reg(src.0), src.0 >= 4, 0),
            Size::B16 => self.emit(None, false, false, &[0x0F, 0xB7], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B32 => self.mov_rr(Size::B32, dst, src),
            Size::B64 => self.mov_rr(Size::B64, dst, src),
        }
    }

    pub fn lea(&mut self, dst: Reg, m: Mem) {
        if self.arm {
            self.arm_lea(a64::GPR[dst.0 as usize], m);
            if dst == Reg::RSP {
                self.sp_off = 0;
            }
            return;
        }
        self.emit(None, false, true, &[0x8D], dst.0, RmOperand::Mem(m), false, 0);
    }

    // ------------------------------------------------------------ integer arithmetic

    pub fn alu_rr(&mut self, op: Alu, size: Size, dst: Reg, src: Reg) {
        if self.arm {
            self.arm_sp_regs(&[dst, src]);
            return self.arm_alu(op, size, a64::GPR[dst.0 as usize], Src::Reg(a64::GPR[src.0 as usize]));
        }
        let base = (op as u8) * 8;
        let opc = if size == Size::B8 { base } else { base + 1 };
        let rex8 = size == Size::B8 && (src.0 >= 4 || dst.0 >= 4);
        self.emit(None, size == Size::B16, size == Size::B64, &[opc], src.0, RmOperand::Reg(dst.0), rex8, 0);
    }

    pub fn alu_ri(&mut self, op: Alu, size: Size, dst: Reg, v: i32) {
        if self.arm {
            if dst == Reg::RSP && size == Size::B64 && (op == Alu::Add || op == Alu::Sub) {
                return self.arm_sp_move(if op == Alu::Add { v } else { -v });
            }
            self.arm_sp_regs(&[dst]);
            return self.arm_alu(op, size, a64::GPR[dst.0 as usize], Src::Imm(v as i64));
        }
        if let Ok(v8) = i8::try_from(v) {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x83], op as u8, RmOperand::Reg(dst.0), false, 1);
            self.byte(v8 as u8);
        } else {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x81], op as u8, RmOperand::Reg(dst.0), false, 4);
            self.imm32(v);
        }
    }

    /// `[m] op= v`.
    pub fn alu_mi(&mut self, op: Alu, size: Size, m: Mem, v: i32) {
        if self.arm {
            return self.arm_alu_mem(op, size, m, v);
        }
        if let Ok(v8) = i8::try_from(v) {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x83], op as u8, RmOperand::Mem(m), false, 1);
            self.byte(v8 as u8);
        } else {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x81], op as u8, RmOperand::Mem(m), false, 4);
            self.imm32(v);
        }
    }

    /// `dst op= [m]`.
    pub fn alu_rm(&mut self, op: Alu, size: Size, dst: Reg, m: Mem) {
        if self.arm {
            self.arm_sp_regs(&[dst]);
            return self.arm_alu_rm(op, size, dst, m);
        }
        let opc = (op as u8) * 8 + 3;
        self.emit(None, size == Size::B16, size == Size::B64, &[opc], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn test_rr(&mut self, size: Size, a: Reg, b: Reg) {
        if self.arm {
            self.arm_sp_regs(&[a, b]);
            return self.arm_test(size, a, b);
        }
        self.emit(None, size == Size::B16, size == Size::B64, &[0x85], b.0, RmOperand::Reg(a.0), false, 0);
    }

    pub fn imul_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        if self.arm {
            self.arm_sp_regs(&[dst, src]);
            return self.arm_imul(size, dst, dst, Src::Reg(a64::GPR[src.0 as usize]));
        }
        self.emit(None, size == Size::B16, size == Size::B64, &[0x0F, 0xAF], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn imul_rri(&mut self, size: Size, dst: Reg, src: Reg, v: i32) {
        if self.arm {
            self.arm_sp_regs(&[dst, src]);
            return self.arm_imul(size, dst, src, Src::Imm(v as i64));
        }
        if let Ok(v8) = i8::try_from(v) {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x6B], dst.0, RmOperand::Reg(src.0), false, 1);
            self.byte(v8 as u8);
        } else {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x69], dst.0, RmOperand::Reg(src.0), false, 4);
            self.imm32(v);
        }
    }

    /// `dst = src * v` where nothing reads the flags afterwards: AArch64 then skips the
    /// overflow test.
    pub fn mul_rri(&mut self, size: Size, dst: Reg, src: Reg, v: i32) {
        if self.arm && (size == Size::B64 || size == Size::B32) {
            self.arm_sp_regs(&[dst, src]);
            let mut s = a64::GPR[src.0 as usize];
            let d = a64::GPR[dst.0 as usize];
            if dst == src {
                s = self.arm_source(d, None);
            }
            let k = self.arm_imm(a64::T3, v as i64);
            return self.word(a64::madd(wide(size), false, d, s, k, a64::ZR));
        }
        self.imul_rri(size, dst, src, v);
    }

    /// `dst *= src` where nothing reads the flags afterwards.
    pub fn mul_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        if self.arm && (size == Size::B64 || size == Size::B32) {
            self.arm_sp_regs(&[dst, src]);
            let (d, m) = (a64::GPR[dst.0 as usize], a64::GPR[src.0 as usize]);
            let s = self.arm_source(d, Some(m));
            return self.word(a64::madd(wide(size), false, d, s, m, a64::ZR));
        }
        self.imul_rr(size, dst, src);
    }

    /// rdx = the quotient of rcx by the divisor whose magic number and shift are `m` and `s`
    /// (Hacker's Delight 10-4: the high half of rcx * m, plus rcx when m is negative, shifted
    /// right, plus one when negative). Clobbers rax and the flags.
    pub fn magic_quotient(&mut self, m: i64, s: u32) {
        if self.arm {
            return self.magic_quotient_of(Reg::RCX, m, s);
        }
        self.mov_ri(Reg::RAX, m);
        self.imul_high(Reg::RCX);
        if m < 0 {
            self.alu_rr(Alu::Add, Size::B64, Reg::RDX, Reg::RCX);
        }
        if s > 0 {
            self.shift_ri(Shift::Sar, Size::B64, Reg::RDX, s as u8);
        }
        self.mov_rr(Size::B64, Reg::RAX, Reg::RDX);
        self.shift_ri(Shift::Shr, Size::B64, Reg::RAX, 63);
        self.alu_rr(Alu::Add, Size::B64, Reg::RDX, Reg::RAX);
    }

    /// AArch64 only: `magic_quotient` of `x` instead of rcx (rdx must not be `x`).
    pub fn magic_quotient_of(&mut self, x: Reg, m: i64, s: u32) {
        let (rax, rdx, x) = (a64::GPR[0], a64::GPR[2], a64::GPR[x.0 as usize]);
        let k = self.arm_imm(rax, m);
        self.word(a64::mulh(true, rdx, k, x));
        if m < 0 {
            self.word(a64::addsub_rr(true, 0, false, rdx, rdx, x, 0, 0));
        }
        if s > 0 {
            self.word(a64::bfm(true, 0, rdx, rdx, s, 63));
        }
        // add rdx, rdx, rdx, lsr #63
        self.word(a64::addsub_rr(true, 0, false, rdx, rdx, rdx, 1, 63));
    }

    /// `dst -= src * v`; clobbers rax and the flags.
    pub fn sub_product(&mut self, dst: Reg, src: Reg, v: i32) {
        if self.arm {
            return self.sub_product_of(dst, dst, src, v);
        }
        self.mul_rri(Size::B64, Reg::RAX, src, v);
        self.alu_rr(Alu::Sub, Size::B64, dst, Reg::RAX);
    }

    /// AArch64 only: `dst = x - q * v` (`msub`).
    pub fn sub_product_of(&mut self, dst: Reg, x: Reg, q: Reg, v: i32) {
        let k = self.arm_imm(a64::T3, v as i64);
        let (d, x, q) = (a64::GPR[dst.0 as usize], a64::GPR[x.0 as usize], a64::GPR[q.0 as usize]);
        self.word(a64::madd(true, true, d, q, k, x));
    }

    /// rdx = the high half of the signed product of rax and `r`; rax and the flags are not
    /// kept.
    pub fn imul_high(&mut self, r: Reg) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.word(a64::mulh(true, a64::GPR[2], a64::GPR[0], a64::GPR[r.0 as usize]));
        }
        self.unary(Unary::Imul, Size::B64, r);
    }

    pub fn unary(&mut self, op: Unary, size: Size, r: Reg) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.arm_unary(op, size, r);
        }
        self.emit(None, size == Size::B16, size == Size::B64, &[0xF7], op as u8, RmOperand::Reg(r.0), false, 0);
    }

    /// Sign-extend rax into rdx:rax (before `idiv`).
    pub fn cqo(&mut self) {
        if self.arm {
            return self.word(a64::bfm(true, 0, 2, 8, 63, 63));
        }
        self.bytes(&[0x48, 0x99]);
    }

    /// Sign-extend eax into edx:eax.
    pub fn cdq(&mut self) {
        if self.arm {
            return self.word(a64::bfm(false, 0, 2, 8, 31, 31));
        }
        self.byte(0x99);
    }

    pub fn shift_cl(&mut self, op: Shift, size: Size, r: Reg) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.arm_shift(op, size, r, -1);
        }
        self.emit(None, size == Size::B16, size == Size::B64, &[0xD3], op as u8, RmOperand::Reg(r.0), false, 0);
    }

    pub fn shift_ri(&mut self, op: Shift, size: Size, r: Reg, n: u8) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.arm_shift(op, size, r, n as i32);
        }
        self.emit(None, size == Size::B16, size == Size::B64, &[0xC1], op as u8, RmOperand::Reg(r.0), false, 1);
        self.byte(n);
    }

    /// `r8 = cond ? 1 : 0` (low byte only).
    pub fn setcc(&mut self, c: Cond, r: Reg) {
        if self.arm {
            return self.arm_setcc(c, r);
        }
        self.emit(None, false, false, &[0x0F, 0x90 + c as u8], 0, RmOperand::Reg(r.0), r.0 >= 4, 0);
    }

    pub fn cmov(&mut self, c: Cond, size: Size, dst: Reg, src: Reg) {
        if self.arm {
            self.arm_sp_regs(&[dst, src]);
            return self.arm_cmov(c, size, dst, src);
        }
        self.emit(None, size == Size::B16, size == Size::B64, &[0x0F, 0x40 + c as u8], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    // ------------------------------------------------------------ control flow

    pub fn jmp(&mut self, l: Label) {
        if self.arm {
            self.arm_sync();
            if let Some(p) = self.labels[l.0 as usize]
                && self.arm_repeat_test(p)
            {
                return;
            }
            return self.arm_fixup(l, FIX_B26, a64::branch(false, 0));
        }
        self.byte(0xE9);
        self.fixups.push((self.code.len(), l, 0));
        self.imm32(0);
    }

    pub fn jcc(&mut self, c: Cond, l: Label) {
        if self.arm {
            return self.arm_jcc(c, l);
        }
        self.bytes(&[0x0F, 0x80 + c as u8]);
        self.fixups.push((self.code.len(), l, 0));
        self.imm32(0);
    }

    /// Jump to `l` when the 64-bit `r` is zero (`zero`) or not: `test r, r` and `je`/`jne`; AArch64
    /// `cbz`/`cbnz`, which leaves the flags alone (so only where nothing reads them after).
    pub fn jz(&mut self, r: Reg, zero: bool, l: Label) {
        if self.arm {
            return self.arm_cbz(r, zero, l);
        }
        self.test_rr(Size::B64, r, r);
        self.jcc(if zero { Cond::E } else { Cond::Ne }, l);
    }

    /// `jz` after `cmp r, 0` on x86-64 (the code of a comparison with zero).
    pub fn jz_cmp(&mut self, r: Reg, zero: bool, l: Label) {
        if self.arm {
            return self.arm_cbz(r, zero, l);
        }
        self.alu_ri(Alu::Cmp, Size::B64, r, 0);
        self.jcc(if zero { Cond::E } else { Cond::Ne }, l);
    }

    pub fn call(&mut self, l: Label) {
        if self.arm {
            return self.arm_call_label(l);
        }
        self.byte(0xE8);
        self.fixups.push((self.code.len(), l, 0));
        self.imm32(0);
    }

    /// A call of a Siqod function, which saves the return address itself (`fn_entry`): AArch64 needs
    /// only the `bl`.
    pub fn call_fn(&mut self, l: Label) {
        if self.arm {
            self.arm_sync();
            return self.arm_fixup(l, FIX_B26, a64::branch(true, 0));
        }
        self.call(l)
    }

    /// The first instruction of a Siqod function (`call_fn`): AArch64 pushes the return address, as
    /// the x86-64 `call` did, where it pairs with the pushes of the prologue.
    pub fn fn_entry(&mut self) {
        if self.arm {
            self.arm_push(a64::LR);
        }
    }

    /// Jump to a Siqod function from code that was itself called (a closure's trampoline): AArch64
    /// takes the return address back into x30 first.
    pub fn jmp_fn(&mut self, l: Label) {
        if self.arm {
            self.arm_pop(a64::LR);
        }
        self.jmp(l)
    }

    pub fn call_sym(&mut self, sym: u32) {
        if self.arm {
            return self.arm_fail(format!("call_sym({sym}) has no AArch64 form"));
        }
        self.byte(0xE8);
        self.relocs.push(Reloc { offset: self.code.len(), sym, addend: -4, kind: RelocKind::Rel32 });
        self.imm32(0);
    }

    pub fn call_r(&mut self, r: Reg) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.arm_call_reg(a64::GPR[r.0 as usize]);
        }
        self.emit(None, false, false, &[0xFF], 2, RmOperand::Reg(r.0), false, 0);
    }

    /// `call [m]` (e.g. through an import address table).
    pub fn call_m(&mut self, m: Mem) {
        if self.arm {
            return self.arm_call_m(m);
        }
        self.emit(None, false, false, &[0xFF], 2, RmOperand::Mem(m), false, 0);
    }

    pub fn jmp_r(&mut self, r: Reg) {
        if self.arm {
            self.arm_sync();
            return self.word(a64::branch_reg(false, a64::GPR[r.0 as usize]));
        }
        self.emit(None, false, false, &[0xFF], 4, RmOperand::Reg(r.0), false, 0);
    }

    pub fn ret(&mut self) {
        if self.arm {
            return self.arm_ret();
        }
        self.byte(0xC3);
    }

    /// The return of a Siqod function before its prologue (nothing pushed): AArch64 returns through
    /// x30, where the call left the return address.
    pub fn leaf_ret(&mut self) {
        if self.arm {
            self.arm_sync();
            return self.word(a64::ret(a64::LR));
        }
        self.byte(0xC3);
    }

    pub fn push(&mut self, r: Reg) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.arm_push(a64::GPR[r.0 as usize]);
        }
        if r.high() != 0 {
            self.byte(0x41);
        }
        self.byte(0x50 + r.low());
    }

    pub fn pop(&mut self, r: Reg) {
        if self.arm {
            self.arm_sp_regs(&[r]);
            return self.arm_pop(a64::GPR[r.0 as usize]);
        }
        if r.high() != 0 {
            self.byte(0x41);
        }
        self.byte(0x58 + r.low());
    }

    pub fn ud2(&mut self) {
        if self.arm {
            return self.word(a64::UDF);
        }
        self.bytes(&[0x0F, 0x0B]);
    }

    pub fn int3(&mut self) {
        if self.arm {
            return self.word(a64::BRK);
        }
        self.byte(0xCC);
    }

    pub fn nop(&mut self) {
        if self.arm {
            return self.word(a64::NOP);
        }
        self.byte(0x90);
    }

    pub fn syscall(&mut self) {
        if self.arm {
            return match self.shim {
                Some(l) => self.arm_call_label(l),
                None => self.arm_fail("a system call without the shim".into()),
            };
        }
        self.bytes(&[0x0F, 0x05]);
    }

    /// AArch64 only: `svc #0`, the Linux system call (number in x8 = rax, arguments in x0-x5 = rdi,
    /// rsi, rdx, rcx, r8, r9, the result in x0 = rdi; every other register is kept).
    pub fn svc(&mut self) {
        if !self.arm {
            return self.arm_fail("`svc` is an AArch64 instruction".into());
        }
        self.word(a64::SVC);
    }

    // ------------------------------------------------------------ SSE2

    pub fn movsd_rr(&mut self, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.word(a64::fmov(a64::fpr(dst.0), a64::fpr(src.0)));
        }
        self.emit(Some(0xF2), false, false, &[0x0F, 0x10], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn movsd_load(&mut self, dst: Xmm, m: Mem) {
        if self.arm {
            return self.arm_ldst(Size::B64, true, 1, a64::fpr(dst.0), m);
        }
        self.emit(Some(0xF2), false, false, &[0x0F, 0x10], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movsd_store(&mut self, m: Mem, src: Xmm) {
        if self.arm {
            return self.arm_ldst(Size::B64, true, 0, a64::fpr(src.0), m);
        }
        self.emit(Some(0xF2), false, false, &[0x0F, 0x11], src.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movss_load(&mut self, dst: Xmm, m: Mem) {
        if self.arm {
            return self.arm_ldst(Size::B32, true, 1, a64::fpr(dst.0), m);
        }
        self.emit(Some(0xF3), false, false, &[0x0F, 0x10], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movss_store(&mut self, m: Mem, src: Xmm) {
        if self.arm {
            return self.arm_ldst(Size::B32, true, 0, a64::fpr(src.0), m);
        }
        self.emit(Some(0xF3), false, false, &[0x0F, 0x11], src.0, RmOperand::Mem(m), false, 0);
    }

    /// Scalar double arithmetic: `dst = dst op src`.
    pub fn sse_sd(&mut self, op: Sse, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.arm_sse(true, op, dst, src);
        }
        self.emit(Some(0xF2), false, false, &[0x0F, op as u8], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Scalar single arithmetic.
    pub fn sse_ss(&mut self, op: Sse, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.arm_sse(false, op, dst, src);
        }
        self.emit(Some(0xF3), false, false, &[0x0F, op as u8], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Compare doubles, setting ZF/PF/CF (unordered sets all three).
    pub fn ucomisd(&mut self, a: Xmm, b: Xmm) {
        if self.arm {
            return self.arm_fcmp(true, a, b);
        }
        self.emit(Some(0x66), false, false, &[0x0F, 0x2E], a.0, RmOperand::Reg(b.0), false, 0);
    }

    pub fn ucomiss(&mut self, a: Xmm, b: Xmm) {
        if self.arm {
            return self.arm_fcmp(false, a, b);
        }
        self.emit(None, false, false, &[0x0F, 0x2E], a.0, RmOperand::Reg(b.0), false, 0);
    }

    pub fn cvtsi2sd(&mut self, dst: Xmm, src: Reg) {
        if self.arm {
            return self.word(a64::scvtf(a64::fpr(dst.0), a64::GPR[src.0 as usize]));
        }
        self.emit(Some(0xF2), false, true, &[0x0F, 0x2A], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Truncating double-to-integer conversion.
    pub fn cvttsd2si(&mut self, dst: Reg, src: Xmm) {
        if self.arm {
            return self.word(a64::fcvtzs(a64::GPR[dst.0 as usize], a64::fpr(src.0)));
        }
        self.emit(Some(0xF2), false, true, &[0x0F, 0x2C], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn cvtss2sd(&mut self, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.word(a64::fcvt(true, a64::fpr(dst.0), a64::fpr(src.0)));
        }
        self.emit(Some(0xF3), false, false, &[0x0F, 0x5A], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn cvtsd2ss(&mut self, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.word(a64::fcvt(false, a64::fpr(dst.0), a64::fpr(src.0)));
        }
        self.emit(Some(0xF2), false, false, &[0x0F, 0x5A], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Bit-copy a general register into an XMM register.
    pub fn movq_xr(&mut self, dst: Xmm, src: Reg) {
        if self.arm {
            return self.word(a64::fmov_gen(true, a64::fpr(dst.0), a64::GPR[src.0 as usize]));
        }
        self.emit(Some(0x66), false, true, &[0x0F, 0x6E], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Bit-copy an XMM register into a general register.
    pub fn movq_rx(&mut self, dst: Reg, src: Xmm) {
        if self.arm {
            return self.word(a64::fmov_gen(false, a64::GPR[dst.0 as usize], a64::fpr(src.0)));
        }
        self.emit(Some(0x66), false, true, &[0x0F, 0x7E], src.0, RmOperand::Reg(dst.0), false, 0);
    }

    pub fn xorpd(&mut self, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.word(a64::eor_vec(a64::fpr(dst.0), a64::fpr(dst.0), a64::fpr(src.0)));
        }
        self.emit(Some(0x66), false, false, &[0x0F, 0x57], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    // ------------------------------------------------------------ packed (SIMD)

    /// Copy all 128 bits.
    pub fn movaps_rr(&mut self, dst: Xmm, src: Xmm) {
        if self.arm {
            let s = a64::fpr(src.0);
            return self.word(a64::simd3(0x4EA0_1C00, a64::fpr(dst.0), s, s));
        }
        self.emit(None, false, false, &[0x0F, 0x28], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Load 128 bits from memory of any alignment.
    pub fn movdqu_load(&mut self, dst: Xmm, m: Mem) {
        if self.arm {
            return self.arm_ldst_q(3, a64::fpr(dst.0), m);
        }
        self.emit(Some(0xF3), false, false, &[0x0F, 0x6F], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movdqu_store(&mut self, m: Mem, src: Xmm) {
        if self.arm {
            return self.arm_ldst_q(2, a64::fpr(src.0), m);
        }
        self.emit(Some(0xF3), false, false, &[0x0F, 0x7F], src.0, RmOperand::Mem(m), false, 0);
    }

    /// `dst = dst op src` on packed lanes.
    pub fn vop(&mut self, op: Vop, pk: Pk, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.arm_vop(op, pk, dst, src);
        }
        let int = |b: u8, d: u8, q: u8| match pk {
            Pk::B => b,
            Pk::D => d,
            _ => q,
        };
        let code = match op {
            Vop::Add if pk.float() => 0x58,
            Vop::Sub if pk.float() => 0x5C,
            Vop::Add => int(0xFC, 0xFE, 0xD4),
            Vop::Sub => int(0xF8, 0xFA, 0xFB),
            Vop::AddSat => 0xDC,
            Vop::SubSat => 0xD8,
            Vop::Mul => 0x59,
            Vop::Div => 0x5E,
            Vop::Min => 0x5D,
            Vop::Max => 0x5F,
            Vop::And => 0xDB,
            Vop::Or => 0xEB,
            Vop::Xor => 0xEF,
            Vop::AndNot => 0xDF,
            Vop::Eq => int(0x74, 0x76, 0x76),
            Vop::Gt => int(0x64, 0x66, 0x66),
            Vop::MaxU => 0xDE,
        };
        // Single-precision float operations have no 0x66 prefix.
        let p66 = !(pk == Pk::Ps && matches!(op, Vop::Add | Vop::Sub | Vop::Mul | Vop::Div | Vop::Min | Vop::Max));
        self.emit(None, p66, false, &[0x0F, code], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Float comparison of packed lanes into masks: `pred` 0 equal, 1 less, 2 less or equal, 4 not equal.
    pub fn vcmpf(&mut self, pk: Pk, pred: u8, dst: Xmm, src: Xmm) {
        if self.arm {
            let sz = u32::from(pk == Pk::Pd) << 22;
            let (d, s) = (a64::fpr(dst.0), a64::fpr(src.0));
            match pred {
                0 => self.word(a64::simd3(0x4E20_E400 | sz, d, d, s)),
                1 => self.word(a64::simd3(0x6EA0_E400 | sz, d, s, d)),
                2 => self.word(a64::simd3(0x6E20_E400 | sz, d, s, d)),
                _ => {
                    self.word(a64::simd3(0x4E20_E400 | sz, d, d, s));
                    self.word(a64::simd_not(d, d));
                }
            }
            return;
        }
        self.emit(None, pk == Pk::Pd, false, &[0x0F, 0xC2], dst.0, RmOperand::Reg(src.0), false, 1);
        self.byte(pred);
    }

    /// `dst = !dst` (all 128 bits), with `tmp` as scratch.
    pub fn vnot(&mut self, dst: Xmm, tmp: Xmm) {
        if self.arm {
            return self.word(a64::simd_not(a64::fpr(dst.0), a64::fpr(dst.0)));
        }
        self.vop(Vop::Eq, Pk::D, tmp, tmp);
        self.vop(Vop::Xor, Pk::D, dst, tmp);
    }

    /// Masks of 64-bit lanes: `dst = dst == src`, with `tmp` as scratch (SSE2 compares 32-bit halves).
    pub fn veq_q(&mut self, dst: Xmm, src: Xmm, tmp: Xmm) {
        if self.arm {
            let d = a64::fpr(dst.0);
            return self.word(a64::simd3(0x6E20_8C00 | 3 << 22, d, d, a64::fpr(src.0)));
        }
        self.vop(Vop::Eq, Pk::D, dst, src);
        self.pshufd(tmp, dst, 0xB1);
        self.vop(Vop::And, Pk::D, dst, tmp);
    }

    /// Masks of signed 64-bit lanes: `dst = dst > src`, with two scratch registers. SSE2 has no such
    /// compare: the sign of `src - dst`, corrected where it overflowed, broadcast over each lane.
    pub fn vgt_q(&mut self, dst: Xmm, src: Xmm, t1: Xmm, t2: Xmm) {
        if self.arm {
            let d = a64::fpr(dst.0);
            return self.word(a64::simd3(0x4E20_3400 | 3 << 22, d, d, a64::fpr(src.0)));
        }
        self.movaps_rr(t1, src);
        self.vop(Vop::Sub, Pk::Q, t1, dst);
        self.movaps_rr(t2, src);
        self.vop(Vop::Xor, Pk::Q, t2, dst);
        self.movaps_rr(dst, src);
        self.vop(Vop::Xor, Pk::Q, dst, t1);
        self.vop(Vop::And, Pk::Q, dst, t2);
        self.vop(Vop::Xor, Pk::Q, dst, t1);
        // psrad dst, 31
        self.emit(None, true, false, &[0x0F, 0x72], 4, RmOperand::Reg(dst.0), false, 1);
        self.byte(31);
        self.pshufd(dst, dst, 0xF5);
    }

    /// Masks of unsigned bytes: `dst = dst > src`, with `tmp` as scratch.
    pub fn vgt_ub(&mut self, dst: Xmm, src: Xmm, tmp: Xmm) {
        if self.arm {
            let d = a64::fpr(dst.0);
            return self.word(a64::simd3(0x6E20_3400, d, d, a64::fpr(src.0)));
        }
        self.movaps_rr(tmp, dst);
        self.vop(Vop::MaxU, Pk::B, tmp, src);
        self.vop(Vop::Eq, Pk::B, tmp, src);
        self.vop(Vop::Eq, Pk::D, dst, dst);
        self.vop(Vop::Xor, Pk::D, dst, tmp);
    }

    fn pshufd(&mut self, dst: Xmm, src: Xmm, order: u8) {
        self.emit(None, true, false, &[0x0F, 0x70], dst.0, RmOperand::Reg(src.0), false, 1);
        self.byte(order);
    }

    /// Every lane of `dst` the low lane of the general register `src` (integer lanes).
    pub fn vsplat(&mut self, pk: Pk, dst: Xmm, src: Reg) {
        if self.arm {
            return self.word(a64::simd_dup_gen(pk.bits(), a64::fpr(dst.0), a64::GPR[src.0 as usize]));
        }
        self.movq_xr(dst, src);
        match pk {
            Pk::Q => self.emit(None, true, false, &[0x0F, 0x6C], dst.0, RmOperand::Reg(dst.0), false, 0),
            Pk::B => {
                self.emit(None, true, false, &[0x0F, 0x60], dst.0, RmOperand::Reg(dst.0), false, 0);
                self.emit(None, true, false, &[0x0F, 0x61], dst.0, RmOperand::Reg(dst.0), false, 0);
                self.pshufd(dst, dst, 0);
            }
            _ => self.pshufd(dst, dst, 0),
        }
    }

    /// Every lane of `dst` the low lane of `src` (float lanes).
    pub fn vsplatf(&mut self, pk: Pk, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.word(a64::simd_dup_elem(pk.bits(), a64::fpr(dst.0), a64::fpr(src.0)));
        }
        self.pshufd(dst, src, if pk == Pk::Pd { 0x44 } else { 0 });
    }

    /// An instruction without operands of inline `asm` (`asm::PLAIN`); on AArch64 its equivalent, or an error.
    pub fn plain(&mut self, name: &str) {
        if self.arm {
            let w = match name {
                "nop" => a64::NOP,
                "pause" => 0xD503_203F,
                "mfence" | "lfence" | "sfence" => 0xD503_3BBF,
                "int3" => a64::BRK,
                _ => return self.arm_fail(format!("`asm` instruction `{name}` has no AArch64 equivalent")),
            };
            return self.word(w);
        }
        let bytes = crate::asm::PLAIN.iter().find(|p| p.0 == name).map_or(&[0x90u8][..], |p| p.1);
        self.bytes(bytes);
    }

    /// AArch64: `ldp q, q` of the 32 bytes at `base`, which then moves past them.
    pub fn vload_pair(&mut self, a: Xmm, b: Xmm, base: Reg) {
        if self.arm {
            return self.word(0xACC1_0000 | a64::fpr(b.0) << 10 | a64::GPR[base.0 as usize] << 5 | a64::fpr(a.0));
        }
        self.movdqu_load(a, Mem::base(base, 0));
        self.movdqu_load(b, Mem::base(base, 16));
        self.alu_ri(Alu::Add, Size::B64, base, 32);
    }

    /// AArch64: 64-bit lane `i` of `src` into `dst` (`umov`); on x86-64 lane 0 only.
    pub fn vlane(&mut self, dst: Reg, src: Xmm, i: u32) {
        if self.arm {
            return self.word(a64::simd_umov(64, a64::GPR[dst.0 as usize], a64::fpr(src.0), i));
        }
        self.movq_rx(dst, src);
    }

    /// The high 64 bits of `src` in both halves of `dst`.
    pub fn vhigh(&mut self, dst: Xmm, src: Xmm) {
        if self.arm {
            return self.word(0x4E18_0400 | a64::fpr(src.0) << 5 | a64::fpr(dst.0));
        }
        self.pshufd(dst, src, 0xEE);
    }

    /// The top bit of each lane of `src` into the low bits of `dst`, lane 0 in bit 0 (`tmp` is scratch).
    pub fn vmask(&mut self, pk: Pk, dst: Reg, src: Xmm, tmp: Xmm) {
        if self.arm {
            return self.arm_vmask(pk, a64::GPR[dst.0 as usize], a64::fpr(src.0), a64::fpr(tmp.0));
        }
        match pk {
            Pk::B => self.emit(None, true, false, &[0x0F, 0xD7], dst.0, RmOperand::Reg(src.0), false, 0),
            Pk::D | Pk::Ps => self.emit(None, false, false, &[0x0F, 0x50], dst.0, RmOperand::Reg(src.0), false, 0),
            Pk::Q | Pk::Pd => self.emit(None, true, false, &[0x0F, 0x50], dst.0, RmOperand::Reg(src.0), false, 0),
        }
    }

    /// `dst` = the number of zero bits of `src` below its lowest one bit, 64 when `src` is 0 (`tmp` is scratch).
    pub fn tzcnt(&mut self, dst: Reg, src: Reg, tmp: Reg) {
        if self.arm {
            self.word(a64::bit_count(false, a64::T0, a64::GPR[src.0 as usize]));
            return self.word(a64::bit_count(true, a64::GPR[dst.0 as usize], a64::T0));
        }
        self.emit(None, false, true, &[0x0F, 0xBC], dst.0, RmOperand::Reg(src.0), false, 0);
        self.mov_ri(tmp, 64);
        self.cmov(Cond::E, Size::B64, dst, tmp);
    }

    // ------------------------------------------------------------ data

    pub fn align(&mut self, n: usize, fill: u8) {
        if self.arm && fill != 0 {
            self.arm_sync();
            // Code: the rest of a word, then no-ops.
            while self.code.len() % 4 != 0 {
                self.byte(0);
            }
            while self.code.len() % n != 0 {
                self.word(a64::NOP);
            }
            return;
        }
        while self.code.len() % n != 0 {
            self.byte(fill);
        }
    }

    pub fn data(&mut self, bs: &[u8]) {
        self.bytes(bs);
    }

    /// 64-bit absolute address of a symbol (data relocation).
    pub fn data_abs64(&mut self, sym: u32, addend: i64) {
        if self.arm {
            return self.arm_fail(format!("absolute relocations ({sym}+{addend}) have no AArch64 form"));
        }
        self.relocs.push(Reloc { offset: self.code.len(), sym, addend, kind: RelocKind::Abs64 });
        self.bytes(&[0; 8]);
    }
}

// ------------------------------------------------------------ AArch64 translation

fn wide(size: Size) -> bool {
    size == Size::B64
}

/// log2 of the bytes of a size.
fn size_log(size: Size) -> u32 {
    match size {
        Size::B8 => 0,
        Size::B16 => 1,
        Size::B32 => 2,
        Size::B64 => 3,
    }
}

/// Whether `v` fits an `add`/`sub` immediate: 12 bits, optionally shifted by 12.
pub fn arith_imm(v: i64) -> Option<(u32, bool)> {
    if (0..4096).contains(&v) {
        Some((v as u32, false))
    } else if v & 0xFFF == 0 && (0..4096).contains(&(v >> 12)) {
        Some(((v >> 12) as u32, true))
    } else {
        None
    }
}

impl Asm {
    /// Emit one AArch64 instruction.
    pub fn word(&mut self, w: u32) {
        self.bytes(&w.to_le_bytes());
        self.last = Last::None;
        self.t2_mem = None;
    }

    /// `x28 = sp`: the start of code called from C (the entry point, signal handlers).
    pub fn c_entry(&mut self) {
        self.word(a64::mov_sp(a64::SP, a64::ZR));
        self.sp_off = 0;
    }

    /// Make x28 the x86-64 stack pointer again (without touching the flags).
    fn arm_sync(&mut self) {
        let off = std::mem::take(&mut self.sp_off);
        self.arm_add_imm(a64::SP, a64::SP, off as i64);
    }

    /// Code that uses rsp as a register needs x28 to be it.
    fn arm_sp_regs(&mut self, regs: &[Reg]) {
        if regs.contains(&Reg::RSP) {
            self.arm_sync();
        }
    }

    /// `rsp += by`, pending while it stays within the reach of unscaled offsets.
    fn arm_sp_move(&mut self, by: i32) {
        self.sp_off += by;
        if !(-256..256).contains(&self.sp_off) {
            self.arm_sync();
        }
    }

    /// `push`: a store below the pending stack pointer; two in a row become one `stp`.
    fn arm_push(&mut self, r: u32) {
        if self.sp_off - 8 < -256 {
            self.arm_sync();
        }
        self.sp_off -= 8;
        let off = self.sp_off;
        if let Last::Push(prev, at) = self.last
            && at == off + 8
        {
            self.code.truncate(self.code.len() - 4);
            self.word(a64::ldst_pair(0, r, prev, a64::SP, off));
            self.last = Last::PushPair(r, prev, off);
            return;
        }
        self.word(a64::ldst_unscaled(3, false, 0, r, a64::SP, off));
        self.last = Last::Push(r, off);
    }

    /// The end of a prologue: x28 becomes the stack pointer, in the last push when that push is the
    /// lowest (as a pre-indexed store), else by an `add`.
    pub fn settle(&mut self) {
        if !self.arm || self.sp_off == 0 {
            return;
        }
        let off = self.sp_off;
        match self.last {
            Last::Push(r, at) if at == off => {
                self.code.truncate(self.code.len() - 4);
                self.word(a64::ldst_index(0, true, r, a64::SP, off));
                self.sp_off = 0;
            }
            Last::PushPair(lo, hi, at) if at == off && off >= -512 => {
                self.code.truncate(self.code.len() - 4);
                self.word(a64::stp_pre(lo, hi, a64::SP, off));
                self.sp_off = 0;
            }
            _ => self.arm_sync(),
        }
    }

    /// `pop`: a load at the pending stack pointer; two in a row become one `ldp`.
    fn arm_pop(&mut self, r: u32) {
        if self.sp_off > 248 {
            self.arm_sync();
        }
        let off = self.sp_off;
        self.sp_off += 8;
        if self.pop_start.is_none() || self.pop_end != self.code.len() {
            self.pop_start = Some((self.code.len(), off));
        }
        if let Last::Pop(prev, at) = self.last
            && at + 8 == off
            && prev != r
        {
            self.code.truncate(self.code.len() - 4);
            self.word(a64::ldst_pair(1, prev, r, a64::SP, at));
            self.pop_end = self.code.len();
            return;
        }
        self.word(a64::ldst_unscaled(3, false, 1, r, a64::SP, off));
        self.last = Last::Pop(r, off);
        self.pop_end = self.code.len();
    }

    /// The register an instruction that writes `d` may read instead of `d`: `s` right after
    /// `mov d, s`, which it then replaces (unless the instruction reads `d` again as `y`).
    fn arm_source(&mut self, d: u32, y: Option<u32>) -> u32 {
        if let Last::Mov(md, s) = self.last
            && md == d
            && y != Some(d)
        {
            self.code.truncate(self.code.len() - 4);
            self.last = Last::None;
            return s;
        }
        d
    }

    /// A jump back to a test (up to three plain instructions and a conditional branch, as at the
    /// top of a loop) repeats the test instead, so that a loop takes one branch per iteration:
    /// the instructions, the `b.cond` and a `b` to what follows them.
    fn arm_repeat_test(&mut self, p: usize) -> bool {
        for k in 0..4 {
            let at = p + 4 * k;
            if at + 4 > self.code.len() || self.relocs.binary_search_by_key(&at, |r| r.offset).is_ok() {
                return false;
            }
            let w = u32::from_le_bytes(self.code[at..at + 4].try_into().unwrap());
            if let Ok(i) = self.arm_fixups.binary_search_by_key(&at, |f| f.0) {
                let (_, l, kind) = self.arm_fixups[i];
                // The copy must reach the branch's target too (a bound one is behind the test).
                let copy = self.code.len() + 4 * k;
                if kind != FIX_B19 || self.labels[l.0 as usize].is_some_and(|t| copy - t >= 1 << 19) {
                    return false;
                }
                for j in 0..k {
                    let v = u32::from_le_bytes(self.code[p + 4 * j..p + 4 * j + 4].try_into().unwrap());
                    self.word(v);
                }
                self.arm_fixup(l, FIX_B19, w);
                let back = (at as i64 + 4 - self.code.len() as i64) >> 2;
                self.word(a64::branch(false, back));
                return true;
            }
            // Instructions that depend on where they are: `adr`/`adrp` and branches.
            if w & 0x1F00_0000 == 0x1000_0000 || w & 0x7C00_0000 == 0x1400_0000 || w & 0xFF00_0010 == 0x5400_0000 || w & 0xFE00_0000 == 0xD600_0000 || w & 0x7C00_0000 == 0x3400_0000 {
                return false;
            }
        }
        false
    }

    /// Record an instruction that has no translation (the first one is reported).
    fn arm_fail(&mut self, msg: String) {
        if self.arm_error.is_none() {
            self.arm_error = Some(msg);
        }
    }

    fn arm_fixup(&mut self, l: Label, kind: u8, w: u32) {
        self.arm_fixups.push((self.code.len(), l, kind));
        self.word(w);
    }

    fn arm_reloc(&mut self, sym: u32, kind: RelocKind, w: u32) {
        self.relocs.push(Reloc { offset: self.code.len(), sym, addend: 0, kind });
        self.word(w);
    }

    /// The AArch64 condition under which the x86-64 condition `c` holds after the last flag-setting instruction.
    fn arm_cond(&mut self, c: Cond) -> u32 {
        use a64::*;
        match (self.flags, c) {
            (_, Cond::E) => EQ,
            (_, Cond::Ne) => NE,
            (Flags::Mul, Cond::O | Cond::B) => NE,
            (Flags::Mul, Cond::No | Cond::Ae) => EQ,
            (Flags::Float, Cond::B) => LT,
            (Flags::Float, Cond::Ae) => GE,
            (Flags::Float, Cond::A) => GT,
            (Flags::Float, Cond::Be) => LE,
            (Flags::Float, Cond::P) => VS,
            (Flags::Float, Cond::Np) => VC,
            (Flags::Sub | Flags::Add, Cond::O) => VS,
            (Flags::Sub | Flags::Add, Cond::No) => VC,
            (Flags::Sub | Flags::Add, Cond::S) => MI,
            (Flags::Sub | Flags::Add, Cond::Ns) => PL,
            (Flags::Sub | Flags::Add, Cond::L) => LT,
            (Flags::Sub | Flags::Add, Cond::Ge) => GE,
            (Flags::Sub | Flags::Add, Cond::Le) => LE,
            (Flags::Sub | Flags::Add, Cond::G) => GT,
            (Flags::Sub, Cond::B) => LO,
            (Flags::Sub, Cond::Ae) => HS,
            (Flags::Sub, Cond::Be) => LS,
            (Flags::Sub, Cond::A) => HI,
            (Flags::Add, Cond::B) => HS,
            (Flags::Add, Cond::Ae) => LO,
            (f, c) => {
                self.arm_fail(format!("no AArch64 condition for {c:?} after {f:?}"));
                NE
            }
        }
    }

    /// The register that holds the constant `v` (`arm_consts`), if any.
    fn arm_const(&self, v: i64) -> Option<u32> {
        self.arm_consts.iter().find(|c| c.0 == v).map(|c| a64::GPR[c.1.0 as usize])
    }

    /// A register holding `v`: the one of `arm_consts`, or `t` after loading `v` into it.
    fn arm_imm(&mut self, t: u32, v: i64) -> u32 {
        if let Some(k) = self.arm_const(v) {
            return k;
        }
        self.arm_mov_imm(t, v);
        t
    }

    /// Load a 64-bit constant: one `orr` of a logical immediate, or the fewest `movz`/`movn` and `movk`,
    /// or a `mov` from the register that holds it when that takes fewer.
    fn arm_mov_imm(&mut self, d: u32, v: i64) {
        if let Some(k) = self.arm_const(v)
            && a64::mov_imm_len(v) > 1
        {
            self.word(a64::logic_rr(true, 1, false, d, a64::ZR, k, 0, 0));
            return;
        }
        let u = v as u64;
        let chunks: Vec<u32> = (0..4).map(|k| ((u >> (16 * k)) & 0xFFFF) as u32).collect();
        let zeros = chunks.iter().filter(|&&c| c == 0).count();
        let ones = chunks.iter().filter(|&&c| c == 0xFFFF).count();
        let inverted = ones > zeros;
        let skip = if inverted { 0xFFFF } else { 0 };
        if 4 - zeros.max(ones) > 1
            && let Some(m) = a64::bitmask(u, true)
        {
            self.word(a64::logic_ri(true, 1, d, a64::ZR, m));
            return;
        }
        if zeros == 4 || ones == 4 {
            self.word(a64::movw(true, if inverted { 0 } else { 2 }, d, 0, 0));
            return;
        }
        let mut first = true;
        for (k, &c) in chunks.iter().enumerate() {
            if c == skip {
                continue;
            }
            if first {
                let imm = if inverted { !c & 0xFFFF } else { c };
                self.word(a64::movw(true, if inverted { 0 } else { 2 }, d, imm, k as u32));
                first = false;
            } else {
                self.word(a64::movw(true, 3, d, c, k as u32));
            }
        }
    }

    /// An address for an access of `2^log` bytes; may compute into x17.
    fn arm_addr(&mut self, m: Mem, log: u32) -> Addr {
        match self.arm_mem(m) {
            Mem::Base { base, index: None, disp } => self.arm_offset(a64::GPR[base.0 as usize], disp, log),
            Mem::Base { base, index: Some((i, s)), disp } => {
                let (b, x) = (a64::GPR[base.0 as usize], a64::GPR[i.0 as usize]);
                if disp == 0 && (s == 1 || s == 1 << log) {
                    return Addr::Index(b, x, s != 1);
                }
                self.word(a64::addsub_rr(true, 0, false, a64::T1, b, x, 0, s.trailing_zeros()));
                self.arm_offset(a64::T1, disp, log)
            }
            Mem::Label(l) => {
                self.arm_fixup(l, FIX_PAGE, a64::adr(true, a64::T1, 0));
                self.arm_fixup(l, FIX_LO12, a64::addsub_ri(true, 0, false, a64::T1, a64::T1, 0, false));
                Addr::Scaled(a64::T1, 0)
            }
            Mem::Sym(s) => {
                self.arm_reloc(s, RelocKind::Page21, a64::adr(true, a64::T1, 0));
                // The data section and import slots start on a page; an unaligned offset needs an `add`.
                if s < DATA_SYM || (s - DATA_SYM) % (1 << log) == 0 {
                    return Addr::Page(a64::T1, s);
                }
                self.arm_reloc(s, RelocKind::PageOff12, a64::addsub_ri(true, 0, false, a64::T1, a64::T1, 0, false));
                Addr::Scaled(a64::T1, 0)
            }
        }
    }

    /// `m` with the pending offset of the stack pointer added when rsp is its base.
    fn arm_mem(&self, m: Mem) -> Mem {
        match m {
            Mem::Base { base: Reg::RSP, index, disp } => Mem::Base { base: Reg::RSP, index, disp: disp + self.sp_off },
            m => m,
        }
    }

    fn arm_offset(&mut self, b: u32, disp: i32, log: u32) -> Addr {
        if disp >= 0 && disp % (1 << log) == 0 && disp >> log < 4096 {
            Addr::Scaled(b, disp)
        } else if (-256..256).contains(&disp) {
            Addr::Unscaled(b, disp)
        } else {
            self.arm_mov_imm(a64::T1, disp as i64);
            Addr::Index(b, a64::T1, false)
        }
    }

    /// Load (`opc` 1, or 2 sign-extending) or store (`opc` 0) register `t` at `m`.
    fn arm_ldst(&mut self, size: Size, fp: bool, opc: u32, t: u32, m: Mem) {
        let log = size_log(size);
        // Floating-point accesses keep the size in `size` and need no sign extension.
        let w = match self.arm_addr(m, log) {
            Addr::Scaled(b, off) => a64::ldst_imm(log, fp, opc, t, b, (off >> log) as u32),
            Addr::Unscaled(b, off) => a64::ldst_unscaled(log, fp, opc, t, b, off),
            Addr::Index(b, x, scaled) => a64::ldst_reg(log, fp, opc, t, b, x, scaled),
            Addr::Page(b, sym) => {
                self.relocs.push(Reloc { offset: self.code.len(), sym, addend: 0, kind: RelocKind::PageOff12 });
                a64::ldst_imm(log, fp, opc, t, b, 0)
            }
        };
        self.word(w);
    }

    fn arm_store_imm(&mut self, size: Size, m: Mem, v: i32) {
        let t = if v == 0 {
            a64::ZR
        } else {
            self.arm_mov_imm(a64::T0, v as i64);
            a64::T0
        };
        self.arm_ldst(size, false, 0, t, m);
    }

    /// `d = s`; narrow moves keep the upper bits, as on x86-64.
    fn arm_mov_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        let (d, s) = (a64::GPR[dst.0 as usize], a64::GPR[src.0 as usize]);
        match size {
            Size::B64 | Size::B32 => self.word(a64::logic_rr(wide(size), 1, false, d, a64::ZR, s, 0, 0)),
            _ => self.word(a64::bfm(true, 1, d, s, 0, (8 << size_log(size)) - 1)),
        }
        if size == Size::B64 && d != s {
            self.last = Last::Mov(d, s);
        }
    }

    fn arm_extend(&mut self, signed: bool, size: Size, dst: Reg, src: Reg) {
        let (d, s) = (a64::GPR[dst.0 as usize], a64::GPR[src.0 as usize]);
        // `setcc r; movzx r, r8` is `cset r`.
        if let Last::Setcc(r, cond) = self.last
            && r == d
            && d == s
            && size == Size::B8
            && !signed
        {
            self.code.truncate(self.code.len() - 8);
            return self.word(a64::csel(true, true, d, a64::ZR, a64::ZR, cond ^ 1));
        }
        match (size, signed) {
            (Size::B64, _) => self.word(a64::logic_rr(true, 1, false, d, a64::ZR, s, 0, 0)),
            (Size::B32, false) => self.word(a64::logic_rr(false, 1, false, d, a64::ZR, s, 0, 0)),
            _ => self.word(a64::bfm(true, if signed { 0 } else { 2 }, d, s, 0, (8 << size_log(size)) - 1)),
        }
    }

    /// `d = b + disp`.
    fn arm_add_imm(&mut self, d: u32, b: u32, disp: i64) {
        if disp == 0 {
            if d != b {
                self.word(a64::logic_rr(true, 1, false, d, a64::ZR, b, 0, 0));
            }
        } else if let Some((imm, hi)) = arith_imm(disp) {
            self.word(a64::addsub_ri(true, 0, false, d, b, imm, hi));
        } else if let Some((imm, hi)) = arith_imm(-disp) {
            self.word(a64::addsub_ri(true, 1, false, d, b, imm, hi));
        } else {
            self.arm_mov_imm(a64::T1, disp);
            self.word(a64::addsub_rr(true, 0, false, d, b, a64::T1, 0, 0));
        }
    }

    fn arm_lea(&mut self, d: u32, m: Mem) {
        match self.arm_mem(m) {
            Mem::Base { base, index: None, disp } => self.arm_add_imm(d, a64::GPR[base.0 as usize], disp as i64),
            Mem::Base { base, index: Some((i, s)), disp } => {
                let (b, x) = (a64::GPR[base.0 as usize], a64::GPR[i.0 as usize]);
                let t = if disp == 0 { d } else { a64::T1 };
                self.word(a64::addsub_rr(true, 0, false, t, b, x, 0, s.trailing_zeros()));
                if disp != 0 {
                    self.arm_add_imm(d, t, disp as i64);
                }
            }
            Mem::Label(l) => {
                self.arm_fixup(l, FIX_PAGE, a64::adr(true, d, 0));
                self.arm_fixup(l, FIX_LO12, a64::addsub_ri(true, 0, false, d, d, 0, false));
            }
            Mem::Sym(s) => {
                self.arm_reloc(s, RelocKind::Page21, a64::adr(true, d, 0));
                self.arm_reloc(s, RelocKind::PageOff12, a64::addsub_ri(true, 0, false, d, d, 0, false));
            }
        }
    }

    /// `d op= y`, setting the flags like x86-64. Narrow operations compute in
    /// 32 bits and insert the low bits; their flags are only right for `e`/`ne`.
    fn arm_alu(&mut self, op: Alu, size: Size, d: u32, y: Src) {
        let narrow = size == Size::B8 || size == Size::B16;
        let bits = 8 << size_log(size);
        let w = wide(size);
        if narrow {
            let y = match y {
                Src::Reg(r) => r,
                Src::Imm(v) => self.arm_imm(a64::T3, v),
            };
            if op == Alu::Cmp {
                self.word(a64::bfm(false, 2, a64::T0, d, 0, bits - 1));
                self.word(a64::bfm(false, 2, a64::T3, y, 0, bits - 1));
                self.word(a64::addsub_rr(false, 1, true, a64::ZR, a64::T0, a64::T3, 0, 0));
                self.flags = Flags::Sub;
                return;
            }
            self.word(a64::logic_rr(false, 1, false, a64::T0, a64::ZR, d, 0, 0));
            self.arm_alu(op, Size::B32, a64::T0, Src::Reg(y));
            self.word(a64::bfm(true, 1, d, a64::T0, 0, bits - 1));
            return;
        }
        let rd = if op == Alu::Cmp { a64::ZR } else { d };
        // Three operands: `mov d, s; add d, y` is `add d, s, y`.
        let n = match (op, y) {
            (Alu::Cmp | Alu::Adc | Alu::Sbb, _) => d,
            (_, Src::Reg(r)) => self.arm_source(d, Some(r)),
            (_, Src::Imm(_)) => self.arm_source(d, None),
        };
        match op {
            Alu::Add | Alu::Sub | Alu::Cmp => {
                let sub = u32::from(op != Alu::Add);
                self.flags = if op == Alu::Add { Flags::Add } else { Flags::Sub };
                match y {
                    Src::Reg(r) => self.word(a64::addsub_rr(w, sub, true, rd, n, r, 0, 0)),
                    Src::Imm(v) => {
                        if let Some((imm, hi)) = arith_imm(v) {
                            self.word(a64::addsub_ri(w, sub, true, rd, n, imm, hi));
                        } else if let Some((imm, hi)) = arith_imm(-v) {
                            // The opposite operation of the negated immediate sets the same carry.
                            self.word(a64::addsub_ri(w, 1 - sub, true, rd, n, imm, hi));
                        } else {
                            let k = self.arm_imm(a64::T3, v);
                            self.word(a64::addsub_rr(w, sub, true, rd, n, k, 0, 0));
                        }
                    }
                }
            }
            Alu::And | Alu::Or | Alu::Xor => {
                let opc = match op {
                    Alu::And => 3,
                    Alu::Or => 1,
                    _ => 2,
                };
                match y {
                    Src::Imm(v) => match a64::bitmask(v as u64, w) {
                        Some(m) => self.word(a64::logic_ri(w, opc, d, n, m)),
                        None => {
                            let k = self.arm_imm(a64::T3, v);
                            self.word(a64::logic_rr(w, opc, false, d, n, k, 0, 0));
                        }
                    },
                    Src::Reg(r) => self.word(a64::logic_rr(w, opc, false, d, n, r, 0, 0)),
                }
                // `orr` and `eor` set no flags: test the result.
                if op != Alu::And {
                    self.word(a64::logic_rr(w, 3, false, a64::ZR, d, d, 0, 0));
                }
                self.flags = Flags::Add;
            }
            Alu::Adc | Alu::Sbb => {
                let want = if op == Alu::Adc { Flags::Add } else { Flags::Sub };
                if self.flags != want {
                    self.arm_fail(format!("{op:?} after {:?} flags", self.flags));
                }
                let r = match y {
                    Src::Reg(r) => r,
                    Src::Imm(v) => self.arm_imm(a64::T3, v),
                };
                self.word(a64::adc(w, u32::from(op == Alu::Sbb), true, d, d, r));
            }
        }
    }

    fn arm_alu_mem(&mut self, op: Alu, size: Size, m: Mem, v: i32) {
        // `cmp [m], v; jcc; sub [m], w` (a reference count) loads `[m]` once.
        let key = match m {
            Mem::Base { base, index: None, disp } if base != Reg::RSP => Some((base.0, disp, size_log(size))),
            _ => None,
        };
        if key.is_none() || self.t2_mem != key {
            self.arm_ldst(size, false, 1, a64::T2, m);
        }
        self.arm_alu(op, size, a64::T2, Src::Imm(v as i64));
        if op != Alu::Cmp {
            self.arm_ldst(size, false, 0, a64::T2, m);
        } else {
            self.t2_mem = key;
        }
    }

    fn arm_alu_rm(&mut self, op: Alu, size: Size, dst: Reg, m: Mem) {
        self.arm_ldst(size, false, 1, a64::T2, m);
        self.arm_alu(op, size, a64::GPR[dst.0 as usize], Src::Reg(a64::T2));
    }

    fn arm_test(&mut self, size: Size, a: Reg, b: Reg) {
        let (x, y) = (a64::GPR[a.0 as usize], a64::GPR[b.0 as usize]);
        match size {
            Size::B64 | Size::B32 => self.word(a64::logic_rr(wide(size), 3, false, a64::ZR, x, y, 0, 0)),
            _ => {
                // The low 8 or 16 bits as a logical immediate.
                let mask = (0, 0, (8 << size_log(size)) - 1);
                let r = if x == y {
                    x
                } else {
                    self.word(a64::logic_rr(false, 0, false, a64::T0, x, y, 0, 0));
                    a64::T0
                };
                self.word(a64::logic_ri(false, 3, a64::ZR, r, mask));
            }
        }
        self.flags = Flags::Add;
    }

    /// `dst = src * y`, signed; the flags say whether it overflowed.
    fn arm_imul(&mut self, size: Size, dst: Reg, src: Reg, y: Src) {
        let (d, mut s) = (a64::GPR[dst.0 as usize], a64::GPR[src.0 as usize]);
        if dst == src {
            s = self.arm_source(d, if let Src::Reg(r) = y { Some(r) } else { None });
        }
        let m = match y {
            Src::Reg(r) => r,
            Src::Imm(v) => self.arm_imm(a64::T3, v),
        };
        match size {
            Size::B64 => {
                self.word(a64::mulh(true, a64::T0, s, m));
                self.word(a64::madd(true, false, d, s, m, a64::ZR));
                // Overflow: the high half is not the sign of the low half (cmp x16, d, asr #63).
                self.word(a64::addsub_rr(true, 1, true, a64::ZR, a64::T0, d, 2, 63));
            }
            Size::B32 => {
                self.word(a64::smull(a64::T0, s, m));
                self.word(a64::cmp_sxtw(a64::T0, a64::T0));
                self.word(a64::logic_rr(false, 1, false, d, a64::ZR, a64::T0, 0, 0));
            }
            _ => self.arm_fail("16-bit multiplication has no AArch64 translation".into()),
        }
        self.flags = Flags::Mul;
    }

    fn arm_unary(&mut self, op: Unary, size: Size, r: Reg) {
        let x = a64::GPR[r.0 as usize];
        let w = wide(size);
        let (rax, rdx) = (a64::GPR[0], a64::GPR[2]);
        match op {
            Unary::Not => {
                let s = self.arm_source(x, None);
                self.word(a64::logic_rr(w, 1, true, x, a64::ZR, s, 0, 0));
            }
            Unary::Neg => {
                let s = self.arm_source(x, None);
                self.word(a64::addsub_rr(w, 1, true, x, a64::ZR, s, 0, 0));
                self.flags = Flags::Sub;
            }
            Unary::Mul | Unary::Imul => {
                // rdx:rax = rax * x; the flags say whether rdx is more than the extension of rax.
                if !w {
                    self.arm_fail("only 64-bit wide multiplication is translated".into());
                }
                let signed = op == Unary::Imul;
                self.word(a64::mulh(signed, a64::T0, rax, x));
                self.word(a64::madd(true, false, rax, rax, x, a64::ZR));
                self.word(a64::logic_rr(true, 1, false, rdx, a64::ZR, a64::T0, 0, 0));
                if signed {
                    self.word(a64::addsub_rr(true, 1, true, a64::ZR, rdx, rax, 2, 63));
                } else {
                    self.word(a64::addsub_ri(true, 1, true, a64::ZR, rdx, 0, false));
                }
                self.flags = Flags::Mul;
            }
            Unary::Div | Unary::Idiv => {
                // rax = rax / x, rdx = rax % x (rdx holds the extension of rax, which is not read).
                if !w {
                    self.arm_fail("only 64-bit division is translated".into());
                }
                self.word(a64::div(true, op == Unary::Idiv, a64::T0, rax, x));
                self.word(a64::madd(true, true, rdx, a64::T0, x, rax));
                self.word(a64::logic_rr(true, 1, false, rax, a64::ZR, a64::T0, 0, 0));
            }
        }
    }

    /// Shift by `n` bits, or by cl when `n` is negative.
    fn arm_shift(&mut self, op: Shift, size: Size, r: Reg, n: i32) {
        let x = a64::GPR[r.0 as usize];
        let w = wide(size);
        if !w && size != Size::B32 {
            self.arm_fail("narrow shifts are not translated".into());
        }
        let top = if w { 63 } else { 31 };
        if n < 0 {
            let kind = match op {
                Shift::Shl => 0,
                Shift::Shr => 1,
                Shift::Sar => 2,
            };
            let s = self.arm_source(x, Some(a64::GPR[1]));
            self.word(a64::shiftv(w, kind, x, s, a64::GPR[1]));
            return;
        }
        let n = n as u32;
        let s = self.arm_source(x, None);
        match op {
            Shift::Shl => self.word(a64::bfm(w, 2, x, s, (top + 1 - n) & top, top - n)),
            Shift::Shr => self.word(a64::bfm(w, 2, x, s, n, top)),
            Shift::Sar => self.word(a64::bfm(w, 0, x, s, n, top)),
        }
    }

    fn arm_setcc(&mut self, c: Cond, r: Reg) {
        // cset w16, c; then insert the low byte, as `setcc` writes only that.
        let cond = self.arm_cond(c);
        self.word(a64::csel(false, true, a64::T0, a64::ZR, a64::ZR, cond ^ 1));
        self.word(a64::bfm(true, 1, a64::GPR[r.0 as usize], a64::T0, 0, 7));
        self.last = Last::Setcc(a64::GPR[r.0 as usize], cond);
    }

    fn arm_cmov(&mut self, c: Cond, size: Size, dst: Reg, src: Reg) {
        let (d, s) = (a64::GPR[dst.0 as usize], a64::GPR[src.0 as usize]);
        let cond = self.arm_cond(c);
        self.word(a64::csel(wide(size), false, d, s, d, cond));
    }

    fn arm_cbz(&mut self, r: Reg, zero: bool, l: Label) {
        self.arm_sp_regs(&[r]);
        self.arm_sync();
        self.arm_fixup(l, FIX_B19, a64::cbz(true, !zero, a64::GPR[r.0 as usize]));
    }

    fn arm_jcc(&mut self, c: Cond, l: Label) {
        let cond = self.arm_cond(c);
        self.arm_sync();
        let t2 = self.t2_mem;
        self.arm_fixup(l, FIX_B19, a64::bcond(cond, 0));
        self.t2_mem = t2;
    }

    /// Push the return address on the emulated stack: `adr x16, after; str x16, [x28, #-8]!`
    /// (the pending offset of the stack pointer joins the write-back), followed by the
    /// `bl`/`blr`, which also feeds the return predictor.
    fn arm_push_return(&mut self) {
        if self.sp_off - 8 < -256 {
            self.arm_sync();
        }
        let off = std::mem::take(&mut self.sp_off) - 8;
        self.word(a64::adr(false, a64::T0, 12));
        self.word(a64::ldst_index(0, true, a64::T0, a64::SP, off));
    }

    /// Whether the last word never falls through (`b`, `br`, `ret`, `udf`, `brk`), or there is none.
    fn arm_ends_flow(&self) -> bool {
        let n = self.code.len();
        if n < 4 {
            return true;
        }
        let w = u32::from_le_bytes(self.code[n - 4..].try_into().unwrap());
        w & 0xFC00_0000 == 0x1400_0000 || w & 0xFFFF_FC1F == 0xD61F_0000 || w & 0xFFFF_FC1F == 0xD65F_0000 || w & 0xFFFF_0000 == 0 || w & 0xFFE0_001F == 0xD420_0000
    }

    /// A call of a label not bound yet is a `bl` to the word before it, which pushes the return
    /// address (`stubs`); a bound one pushes the return address itself.
    fn arm_call_label(&mut self, l: Label) {
        if self.labels[l.0 as usize].is_none() {
            let s = match self.stubs[l.0 as usize] {
                Some(s) => s,
                None => {
                    let s = self.new_label();
                    self.stubs[l.0 as usize] = Some(s);
                    s
                }
            };
            self.arm_sync();
            return self.arm_fixup(s, FIX_B26, a64::branch(true, 0));
        }
        self.arm_push_return();
        self.arm_fixup(l, FIX_B26, a64::branch(true, 0));
    }

    fn arm_call_reg(&mut self, r: u32) {
        self.arm_push_return();
        self.word(a64::branch_reg(true, r));
    }

    /// `ret`: the return address is popped like a register, so it pairs with a pop before it.
    fn arm_ret(&mut self) {
        if !(-256..=248).contains(&self.sp_off) {
            self.arm_sync();
        }
        let off = std::mem::take(&mut self.sp_off);
        // A run of pops from the stack pointer itself: its first word moves after the others and
        // after the load of the return address, and frees the frame by post-indexing.
        if let Some((p, 0)) = self.pop_start
            && self.pop_end == self.code.len()
            && p + 4 < self.code.len()
        {
            let w = u32::from_le_bytes(self.code[p..p + 4].try_into().unwrap());
            let (t, t2) = (w & 31, (w >> 10) & 31);
            let total = off + 8;
            let pair = w & 0xFFC0_0000 == 0xA940_0000 && (w >> 15) & 0x7F == 0;
            let single = w & 0xFFE0_0C00 == 0xF840_0000 && (w >> 12) & 0x1FF == 0;
            // The later pops must not load the registers it loads.
            let mut apart = t != a64::LR && (single || t2 != a64::LR);
            for q in (p + 4..self.code.len()).step_by(4) {
                let v = u32::from_le_bytes(self.code[q..q + 4].try_into().unwrap());
                let loads = [v & 31, if v & 0xFFC0_0000 == 0xA940_0000 { (v >> 10) & 31 } else { v & 31 }];
                if loads.iter().any(|&r| r == t || (pair && r == t2)) {
                    apart = false;
                }
            }
            if apart && ((pair && total <= 504) || (single && total <= 255)) {
                self.code.drain(p..p + 4);
                match self.last {
                    Last::Pop(prev, at) if at + 8 == off => {
                        self.code.truncate(self.code.len() - 4);
                        self.word(a64::ldst_pair(1, prev, a64::LR, a64::SP, at));
                    }
                    _ => self.arm_ldst(Size::B64, false, 1, a64::LR, Mem::base(Reg::RSP, off)),
                }
                self.word(if pair { a64::ldp_post(t, t2, a64::SP, total) } else { a64::ldst_index(1, false, t, a64::SP, total) });
                self.word(a64::ret(a64::LR));
                return;
            }
        }
        match self.last {
            Last::Pop(prev, at) if at + 8 == off => {
                self.code.truncate(self.code.len() - 4);
                if at == 0 {
                    self.word(a64::ldp_post(prev, a64::LR, a64::SP, 16));
                } else {
                    self.word(a64::ldst_pair(1, prev, a64::LR, a64::SP, at));
                    self.arm_add_imm(a64::SP, a64::SP, off as i64 + 8);
                }
            }
            _ if off == 0 => self.word(a64::ldst_index(1, false, a64::LR, a64::SP, 8)),
            _ => {
                self.word(a64::ldst_unscaled(3, false, 1, a64::LR, a64::SP, off));
                self.arm_add_imm(a64::SP, a64::SP, off as i64 + 8);
            }
        }
        self.word(a64::ret(a64::LR));
    }

    /// `call [m]`: an import slot is a C function, called with `sp` set
    /// from x28 (16-byte aligned) and its result moved to rax; any other
    /// slot holds generated code.
    fn arm_call_m(&mut self, m: Mem) {
        if let Mem::Sym(s) = m
            && s < DATA_SYM
        {
            self.arm_sync();
            // and sp, x28, #-16
            self.word(a64::logic_ri(true, 0, a64::ZR, a64::SP, (1, 60, 59)));
            self.arm_ldst(Size::B64, false, 1, a64::T0, m);
            self.word(a64::branch_reg(true, a64::T0));
            self.word(a64::logic_rr(true, 1, false, a64::GPR[0], a64::ZR, 0, 0, 0));
            return;
        }
        self.arm_ldst(Size::B64, false, 1, a64::T1, m);
        self.arm_call_reg(a64::T1);
    }

    fn arm_sse(&mut self, double: bool, op: Sse, dst: Xmm, src: Xmm) {
        let (d, s) = (a64::fpr(dst.0), a64::fpr(src.0));
        match op {
            Sse::Add => self.word(a64::farith(double, 2, d, d, s)),
            Sse::Sub => self.word(a64::farith(double, 3, d, d, s)),
            Sse::Mul => self.word(a64::farith(double, 0, d, d, s)),
            Sse::Div => self.word(a64::farith(double, 1, d, d, s)),
            Sse::Sqrt => self.word(a64::fsqrt(double, d, s)),
            // x86-64 picks the second operand unless the first is strictly smaller (larger).
            Sse::Min | Sse::Max => {
                self.word(a64::fcmp(double, d, s));
                self.word(a64::fcsel(double, d, d, s, if op == Sse::Min { a64::MI } else { a64::GT }));
                self.flags = Flags::Float;
            }
        }
    }

    /// `ldr q`/`str q` (`opc` 3/2) of `t` at `m`.
    fn arm_ldst_q(&mut self, opc: u32, t: u32, m: Mem) {
        let w = match self.arm_addr(m, 4) {
            Addr::Scaled(b, off) => a64::ldst_imm(0, true, opc, t, b, (off >> 4) as u32),
            Addr::Unscaled(b, off) => a64::ldst_unscaled(0, true, opc, t, b, off),
            Addr::Index(b, x, scaled) => a64::ldst_reg(0, true, opc, t, b, x, scaled),
            Addr::Page(b, sym) => {
                self.relocs.push(Reloc { offset: self.code.len(), sym, addend: 0, kind: RelocKind::PageOff12 });
                a64::ldst_imm(0, true, opc, t, b, 0)
            }
        };
        self.word(w);
    }

    fn arm_vop(&mut self, op: Vop, pk: Pk, dst: Xmm, src: Xmm) {
        let (d, s) = (a64::fpr(dst.0), a64::fpr(src.0));
        let size = a64::simd_size(pk.bits()) << 22;
        let sz = u32::from(pk == Pk::Pd) << 22;
        let w = |base: u32| a64::simd3(base, d, d, s);
        let word = match op {
            Vop::Add if pk.float() => w(0x4E20_D400 | sz),
            Vop::Sub if pk.float() => w(0x4EA0_D400 | sz),
            Vop::Add => w(0x4E20_8400 | size),
            Vop::Sub => w(0x6E20_8400 | size),
            Vop::AddSat => w(0x6E20_0C00 | size),
            Vop::SubSat => w(0x6E20_2C00 | size),
            Vop::Mul => w(0x6E20_DC00 | sz),
            Vop::Div => w(0x6E20_FC00 | sz),
            Vop::And => w(0x4E20_1C00),
            Vop::Or => w(0x4EA0_1C00),
            Vop::Xor => w(0x6E20_1C00),
            Vop::AndNot => a64::simd3(0x4E60_1C00, d, s, d),
            Vop::Eq => w(0x6E20_8C00 | size),
            Vop::Gt => w(0x4E20_3400 | size),
            Vop::MaxU => w(0x6E20_6400),
            Vop::Min | Vop::Max => {
                // As on x86-64: `dst` where it is less (greater), else `src` (also when either is NaN).
                let ft = a64::FT;
                let (n, m) = if op == Vop::Min { (s, d) } else { (d, s) };
                self.word(a64::simd3(0x6EA0_E400 | sz, ft, n, m));
                self.word(a64::simd3(0x6E60_1C00, ft, d, s));
                a64::simd3(0x4EA0_1C00, d, ft, ft)
            }
        };
        self.word(word);
    }

    fn arm_vmask(&mut self, pk: Pk, r: u32, s: u32, t: u32) {
        let (x16, x17) = (a64::T0, a64::T1);
        let bits = pk.bits();
        self.word(a64::simd_ushr(bits, t, s, bits - 1));
        match bits {
            64 => {
                self.word(a64::simd_umov(64, x16, t, 0));
                self.word(a64::simd_umov(64, x17, t, 1));
                self.word(a64::logic_rr(true, 1, false, r, x16, x17, 0, 1));
            }
            32 => {
                self.word(a64::simd_umov(32, x16, t, 0));
                for i in 1..4 {
                    self.word(a64::simd_umov(32, x17, t, i));
                    self.word(a64::logic_rr(true, 1, false, if i == 3 { r } else { x16 }, x16, x17, 0, i));
                }
            }
            _ => {
                // Each byte's bit moved to its place within its half (shifts 0-7), then the halves summed.
                let ft = a64::FT;
                self.arm_mov_imm(x16, 0x0706_0504_0302_0100);
                self.word(a64::simd_dup_gen(64, ft, x16));
                self.word(a64::simd3(0x6E20_4400, t, t, ft));
                self.word(a64::simd_ext(ft, t, t, 8));
                self.word(a64::simd_addv8(t, t));
                self.word(a64::simd_addv8(ft, ft));
                self.word(a64::simd_umov(8, x16, t, 0));
                self.word(a64::simd_umov(8, x17, ft, 0));
                self.word(a64::logic_rr(true, 1, false, r, x16, x17, 0, 8));
            }
        }
    }

    fn arm_fcmp(&mut self, double: bool, a: Xmm, b: Xmm) {
        self.word(a64::fcmp(double, a64::fpr(a.0), a64::fpr(b.0)));
        self.flags = Flags::Float;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(f: impl FnOnce(&mut Asm)) -> Vec<u8> {
        let mut a = Asm::new();
        f(&mut a);
        a.finish().unwrap();
        a.code
    }

    fn hex(bs: &[u8]) -> String {
        bs.iter().map(|b| format!("{b:02X}")).collect::<Vec<_>>().join(" ")
    }

    #[track_caller]
    fn check(f: impl FnOnce(&mut Asm), want: &str) {
        assert_eq!(hex(&enc(f)), want);
    }

    #[test]
    fn moves() {
        check(|a| a.mov_rr(Size::B64, Reg::RAX, Reg::RBX), "48 89 D8");
        check(|a| a.mov_rr(Size::B64, Reg::R8, Reg::R9), "4D 89 C8");
        check(|a| a.mov_rr(Size::B32, Reg::RAX, Reg::RCX), "89 C8");
        check(|a| a.mov_rr(Size::B8, Reg::RSI, Reg::RAX), "40 88 C6");
        check(|a| a.mov_ri(Reg::RAX, 1), "B8 01 00 00 00");
        check(|a| a.mov_ri(Reg::R9, 1), "41 B9 01 00 00 00");
        check(|a| a.mov_ri(Reg::RAX, -1), "48 C7 C0 FF FF FF FF");
        check(|a| a.mov_ri(Reg::RAX, 0x1_0000_0000), "48 B8 00 00 00 00 01 00 00 00");
        check(|a| a.mov_ri(Reg::R10, -0x1_0000_0000), "49 BA 00 00 00 00 FF FF FF FF");
    }

    #[test]
    fn addressing() {
        check(|a| a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBP, -8)), "48 8B 45 F8");
        check(|a| a.store(Size::B64, Mem::base(Reg::RSP, 8), Reg::RAX), "48 89 44 24 08");
        check(|a| a.load(Size::B64, Reg::RAX, Mem::base(Reg::R12, 0)), "49 8B 04 24");
        check(|a| a.load(Size::B64, Reg::RAX, Mem::base(Reg::R13, 0)), "49 8B 45 00");
        check(|a| a.load(Size::B64, Reg::RAX, Mem::base(Reg::RAX, 0)), "48 8B 00");
        check(|a| a.load(Size::B64, Reg::RAX, Mem::base(Reg::RBX, 0x1000)), "48 8B 83 00 10 00 00");
        check(|a| a.load(Size::B64, Reg::RCX, Mem::indexed(Reg::RAX, Reg::RBX, 8, 16)), "48 8B 4C D8 10");
        check(|a| a.load(Size::B64, Reg::RAX, Mem::indexed(Reg::R8, Reg::R9, 4, 0)), "4B 8B 04 88");
        check(|a| a.lea(Reg::RAX, Mem::base(Reg::RSP, 16)), "48 8D 44 24 10");
        check(|a| a.load(Size::B8, Reg::RAX, Mem::base(Reg::RAX, 0)), "0F B6 00");
        check(|a| a.load(Size::B32, Reg::RAX, Mem::base(Reg::RAX, 0)), "8B 00");
        check(|a| a.load_signed(Size::B8, Reg::RAX, Mem::base(Reg::RAX, 0)), "48 0F BE 00");
        check(|a| a.load_signed(Size::B32, Reg::RAX, Mem::base(Reg::RAX, 0)), "48 63 00");
        check(|a| a.store(Size::B8, Mem::base(Reg::RAX, 0), Reg::RCX), "88 08");
        check(|a| a.store(Size::B16, Mem::base(Reg::RAX, 0), Reg::RCX), "66 89 08");
        check(|a| a.store(Size::B32, Mem::base(Reg::RAX, 0), Reg::RCX), "89 08");
        check(|a| a.store_imm(Size::B64, Mem::base(Reg::RSP, 0), 7), "48 C7 04 24 07 00 00 00");
    }

    #[test]
    fn arithmetic() {
        check(|a| a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RCX), "48 01 C8");
        check(|a| a.alu_rr(Alu::Cmp, Size::B64, Reg::RAX, Reg::RCX), "48 39 C8");
        check(|a| a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 8), "48 83 EC 08");
        check(|a| a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 0x100), "48 81 EC 00 01 00 00");
        check(|a| a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::base(Reg::RBP, -16)), "48 03 45 F0");
        check(|a| a.alu_mi(Alu::Cmp, Size::B64, Mem::base(Reg::RBX, 0), 1), "48 83 3B 01");
        check(|a| a.alu_mi(Alu::Sub, Size::B64, Mem::base(Reg::RAX, 8), 1), "48 83 68 08 01");
        check(|a| a.alu_mi(Alu::Add, Size::B64, Mem::base(Reg::R12, 16), 1000), "49 81 44 24 10 E8 03 00 00");
        check(|a| a.test_rr(Size::B64, Reg::RAX, Reg::RAX), "48 85 C0");
        check(|a| a.imul_rr(Size::B64, Reg::RAX, Reg::RCX), "48 0F AF C1");
        check(|a| a.imul_rri(Size::B64, Reg::RAX, Reg::RCX, 10), "48 6B C1 0A");
        check(|a| a.unary(Unary::Neg, Size::B64, Reg::RAX), "48 F7 D8");
        check(|a| a.unary(Unary::Not, Size::B64, Reg::RAX), "48 F7 D0");
        check(|a| a.unary(Unary::Idiv, Size::B64, Reg::RCX), "48 F7 F9");
        check(|a| a.cqo(), "48 99");
        check(|a| a.shift_cl(Shift::Shl, Size::B64, Reg::RAX), "48 D3 E0");
        check(|a| a.shift_cl(Shift::Sar, Size::B64, Reg::RAX), "48 D3 F8");
        check(|a| a.shift_ri(Shift::Shl, Size::B64, Reg::RAX, 3), "48 C1 E0 03");
        check(|a| a.setcc(Cond::E, Reg::RAX), "0F 94 C0");
        check(|a| a.setcc(Cond::L, Reg::RSI), "40 0F 9C C6");
        check(|a| a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX), "0F B6 C0");
        check(|a| a.cmov(Cond::E, Size::B64, Reg::RAX, Reg::RCX), "48 0F 44 C1");
    }

    #[test]
    fn control_flow() {
        check(|a| a.ret(), "C3");
        check(|a| a.push(Reg::RBP), "55");
        check(|a| a.push(Reg::R12), "41 54");
        check(|a| a.pop(Reg::R15), "41 5F");
        check(|a| a.call_r(Reg::RAX), "FF D0");
        check(|a| a.call_m(Mem::base(Reg::RAX, 0)), "FF 10");
        check(
            |a| {
                let l = a.new_label();
                a.bind(l);
                a.jmp(l);
            },
            "E9 FB FF FF FF",
        );
        check(
            |a| {
                let l = a.new_label();
                a.jcc(Cond::Ne, l);
                a.bind(l);
            },
            "0F 85 00 00 00 00",
        );
        check(|a| a.syscall(), "0F 05");
        check(|a| a.ud2(), "0F 0B");
    }

    #[test]
    fn sse() {
        check(|a| a.movsd_rr(Xmm(0), Xmm(1)), "F2 0F 10 C1");
        check(|a| a.sse_sd(Sse::Add, Xmm(0), Xmm(1)), "F2 0F 58 C1");
        check(|a| a.sse_sd(Sse::Div, Xmm(8), Xmm(9)), "F2 45 0F 5E C1");
        check(|a| a.ucomisd(Xmm(0), Xmm(1)), "66 0F 2E C1");
        check(|a| a.cvtsi2sd(Xmm(0), Reg::RAX), "F2 48 0F 2A C0");
        check(|a| a.cvttsd2si(Reg::RAX, Xmm(0)), "F2 48 0F 2C C0");
        check(|a| a.movq_xr(Xmm(0), Reg::RAX), "66 48 0F 6E C0");
        check(|a| a.movq_rx(Reg::RAX, Xmm(0)), "66 48 0F 7E C0");
        check(|a| a.movsd_load(Xmm(0), Mem::base(Reg::RAX, 0)), "F2 0F 10 00");
        check(|a| a.movsd_store(Mem::base(Reg::RAX, 0), Xmm(0)), "F2 0F 11 00");
    }

    /// The packed (SIMD) instructions, one of each kind (`seq`), on x86-64 and translated for AArch64.
    fn packed_seq(a: &mut Asm) {
        a.movaps_rr(Xmm(0), Xmm(9));
        a.movdqu_load(Xmm(1), Mem::indexed(Reg::RCX, Reg::RAX, 8, 24));
        a.movdqu_store(Mem::base(Reg::RBP, -32), Xmm(14));
        for (op, pk) in [(Vop::Add, Pk::Q), (Vop::Sub, Pk::B), (Vop::Add, Pk::Ps), (Vop::Mul, Pk::Pd), (Vop::Div, Pk::Ps), (Vop::AddSat, Pk::B), (Vop::SubSat, Pk::B)] {
            a.vop(op, pk, Xmm(0), Xmm(1));
        }
        for (op, pk) in [(Vop::And, Pk::D), (Vop::Or, Pk::Q), (Vop::Xor, Pk::B), (Vop::AndNot, Pk::Q), (Vop::Eq, Pk::B), (Vop::Gt, Pk::D), (Vop::MaxU, Pk::B), (Vop::Min, Pk::Pd), (Vop::Max, Pk::Ps)] {
            a.vop(op, pk, Xmm(13), Xmm(2));
        }
        a.vcmpf(Pk::Pd, 1, Xmm(0), Xmm(1));
        a.vcmpf(Pk::Ps, 4, Xmm(0), Xmm(1));
        a.vnot(Xmm(0), Xmm(13));
        a.veq_q(Xmm(0), Xmm(1), Xmm(13));
        a.vgt_q(Xmm(0), Xmm(1), Xmm(13), Xmm(14));
        a.vgt_ub(Xmm(0), Xmm(1), Xmm(13));
        a.vsplat(Pk::B, Xmm(0), Reg::RAX);
        a.vsplat(Pk::Q, Xmm(0), Reg::RSI);
        a.vsplatf(Pk::Pd, Xmm(0), Xmm(1));
        a.vsplatf(Pk::Ps, Xmm(0), Xmm(1));
        a.vmask(Pk::B, Reg::RAX, Xmm(0), Xmm(13));
        a.vmask(Pk::D, Reg::RAX, Xmm(0), Xmm(13));
        a.vmask(Pk::Pd, Reg::RAX, Xmm(0), Xmm(13));
        a.tzcnt(Reg::RAX, Reg::RCX, Reg::R11);
        a.vhigh(Xmm(1), Xmm(8));
        a.vload_pair(Xmm(6), Xmm(9), Reg::RDI);
        a.vlane(Reg::R11, Xmm(0), 0);
        a.vop(Vop::AddSat, Pk::Q, Xmm(2), Xmm(3));
    }

    #[test]
    fn packed() {
        check(packed_seq, "41 0F 28 C1 F3 0F 6F 4C C1 18 F3 44 0F 7F 75 E0 66 0F D4 C1 66 0F F8 C1 0F 58 C1 66 0F 59 C1 0F 5E C1 66 0F DC C1 66 0F D8 C1 66 44 0F DB EA 66 44 0F EB EA 66 44 0F EF EA 66 44 0F DF EA 66 44 0F 74 EA 66 44 0F 66 EA 66 44 0F DE EA 66 44 0F 5D EA 44 0F 5F EA 66 0F C2 C1 01 0F C2 C1 04 66 45 0F 76 ED 66 41 0F EF C5 66 0F 76 C1 66 44 0F 70 E8 B1 66 41 0F DB C5 44 0F 28 E9 66 44 0F FB E8 44 0F 28 F1 66 44 0F EF F0 0F 28 C1 66 41 0F EF C5 66 41 0F DB C6 66 41 0F EF C5 66 0F 72 E0 1F 66 0F 70 C0 F5 44 0F 28 E8 66 44 0F DE E9 66 44 0F 74 E9 66 0F 76 C0 66 41 0F EF C5 66 48 0F 6E C0 66 0F 60 C0 66 0F 61 C0 66 0F 70 C0 00 66 48 0F 6E C6 66 0F 6C C0 66 0F 70 C1 44 66 0F 70 C1 00 66 0F D7 C0 0F 50 C0 66 0F 50 C0 48 0F BC C1 41 BB 40 00 00 00 49 0F 44 C3 66 41 0F 70 C8 EE F3 0F 6F 37 F3 44 0F 6F 4F 10 48 83 C7 20 66 49 0F 7E C3 66 0F DC D3");
        let mut a = Asm::new();
        a.arm = true;
        packed_seq(&mut a);
        a.finish().unwrap();
        assert_eq!(hex(&a.code), "20 1E B1 4E 71 0C 08 8B 21 82 C1 3C B6 03 9E 3C 00 84 E1 4E 00 84 21 6E 00 D4 21 4E 00 DC 61 6E 00 FC 21 6E 00 0C 21 6E 00 2C 21 6E B5 1E 22 4E B5 1E A2 4E B5 1E 22 6E 55 1C 75 4E B5 8E 22 6E B5 36 A2 4E B5 66 22 6E 5F E4 F5 6E BF 1E 62 6E F5 1F BF 4E BF E6 A2 6E BF 1E 62 6E F5 1F BF 4E 20 E4 E0 6E 00 E4 21 4E 00 58 20 6E 00 58 20 6E 00 8C E1 6E 00 34 E1 4E 00 34 21 6E 00 0D 01 4E 20 0C 08 4E 20 04 08 4E 20 04 04 4E 15 04 09 6F 10 20 80 D2 50 60 A0 F2 90 A0 C0 F2 D0 E0 E0 F2 1F 0E 08 4E B5 46 3F 6E BF 42 15 6E B5 BA 31 0E FF BB 31 0E B0 3E 01 0E F1 3F 01 0E 08 22 11 AA 15 04 21 6F B0 3E 04 0E B1 3E 0C 0E 10 06 11 AA B1 3E 14 0E 10 0A 11 AA B1 3E 1C 0E 08 0E 11 AA 15 04 41 6F B0 3E 08 4E B1 3E 18 4E 08 06 11 AA 70 00 C0 DA 08 12 C0 DA 01 06 18 4E 06 44 C1 AC 07 3C 08 4E 42 0C E3 6E");
    }

    #[test]
    fn rip_relative_and_relocations() {
        let mut a = Asm::new();
        let data = a.new_label();
        a.load(Size::B64, Reg::RAX, Mem::Label(data));
        a.ret();
        a.bind(data);
        a.data(&42u64.to_le_bytes());
        a.finish().unwrap();
        // 7-byte load + ret: the data is 1 byte past the end of the load.
        assert_eq!(hex(&a.code[..7]), "48 8B 05 01 00 00 00");
        let mut b = Asm::new();
        b.call_sym(3);
        b.store_imm(Size::B32, Mem::Sym(5), 1);
        assert_eq!(b.relocs[0], Reloc { offset: 1, sym: 3, addend: -4, kind: RelocKind::Rel32 });
        // RIP-relative with a trailing imm32: the addend accounts for it.
        assert_eq!(b.relocs[1].addend, -8);
        let mut c = Asm::new();
        let l = c.new_label();
        c.jmp(l);
        assert!(c.finish().is_err());
    }

    // ------------------------------------------------------------ execution

    /// Assemble a System V function `fn(i64, i64) -> i64` (args in rdi, rsi) and call it.
    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    fn run2(f: impl FnOnce(&mut Asm), x: i64, y: i64) -> i64 {
        let mut a = Asm::new();
        f(&mut a);
        a.finish().unwrap();
        let p = crate::jit::alloc(&a.code);
        let func: extern "sysv64" fn(i64, i64) -> i64 = unsafe { std::mem::transmute(p) };
        func(x, y)
    }

    #[cfg(all(target_arch = "x86_64", any(windows, target_os = "linux")))]
    #[test]
    fn executes() {
        // a + b
        let add = |a: &mut Asm| {
            a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
            a.alu_rr(Alu::Add, Size::B64, Reg::RAX, Reg::RSI);
            a.ret();
        };
        assert_eq!(run2(add, 40, 2), 42);

        // gcd with a loop, idiv and labels
        let gcd = |a: &mut Asm| {
            let top = a.new_label();
            let done = a.new_label();
            a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
            a.mov_rr(Size::B64, Reg::RCX, Reg::RSI);
            a.bind(top);
            a.test_rr(Size::B64, Reg::RCX, Reg::RCX);
            a.jcc(Cond::E, done);
            a.cqo();
            a.unary(Unary::Idiv, Size::B64, Reg::RCX);
            a.mov_rr(Size::B64, Reg::RAX, Reg::RCX);
            a.mov_rr(Size::B64, Reg::RCX, Reg::RDX);
            a.jmp(top);
            a.bind(done);
            a.ret();
        };
        assert_eq!(run2(gcd, 1071, 462), 21);

        // Stack frame, rbp/rsp/r12/r13 addressing, imul with immediate.
        let frame = |a: &mut Asm| {
            a.push(Reg::RBP);
            a.mov_rr(Size::B64, Reg::RBP, Reg::RSP);
            a.push(Reg::R12);
            a.push(Reg::R13);
            a.alu_ri(Alu::Sub, Size::B64, Reg::RSP, 32);
            a.store(Size::B64, Mem::base(Reg::RBP, -24), Reg::RDI);
            a.store(Size::B64, Mem::base(Reg::RSP, 0), Reg::RSI);
            a.lea(Reg::R12, Mem::base(Reg::RSP, 0));
            a.lea(Reg::R13, Mem::base(Reg::RBP, -24));
            a.load(Size::B64, Reg::RAX, Mem::base(Reg::R13, 0));
            a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::base(Reg::R12, 0));
            a.imul_rri(Size::B64, Reg::RAX, Reg::RAX, 1000);
            a.alu_ri(Alu::Add, Size::B64, Reg::RSP, 32);
            a.pop(Reg::R13);
            a.pop(Reg::R12);
            a.pop(Reg::RBP);
            a.ret();
        };
        assert_eq!(run2(frame, 3, 4), 7000);

        // setcc + movzx: a < b
        let lt = |a: &mut Asm| {
            a.alu_rr(Alu::Cmp, Size::B64, Reg::RDI, Reg::RSI);
            a.setcc(Cond::L, Reg::RAX);
            a.movzx_rr(Size::B8, Reg::RAX, Reg::RAX);
            a.ret();
        };
        assert_eq!(run2(lt, -5, 3), 1);
        assert_eq!(run2(lt, 5, 3), 0);

        // Shifts by cl and sign-extending narrow loads through the stack.
        let shifts = |a: &mut Asm| {
            a.mov_rr(Size::B64, Reg::RCX, Reg::RSI);
            a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
            a.shift_cl(Shift::Shl, Size::B64, Reg::RAX);
            a.push(Reg::RAX);
            a.load_signed(Size::B8, Reg::RAX, Mem::base(Reg::RSP, 0));
            a.pop(Reg::RCX);
            a.ret();
        };
        assert_eq!(run2(shifts, 0x7F, 1), -2); // 0x7F << 1 = 0xFE, which is -2 as a signed byte
        // Doubles: (a / b) * 10, truncated.
        let fdiv = |a: &mut Asm| {
            a.cvtsi2sd(Xmm(0), Reg::RDI);
            a.cvtsi2sd(Xmm(1), Reg::RSI);
            a.sse_sd(Sse::Div, Xmm(0), Xmm(1));
            a.mov_ri(Reg::RAX, 10);
            a.cvtsi2sd(Xmm(9), Reg::RAX);
            a.sse_sd(Sse::Mul, Xmm(0), Xmm(9));
            a.cvttsd2si(Reg::RAX, Xmm(0));
            a.ret();
        };
        assert_eq!(run2(fdiv, 7, 2), 35);

        // RIP-relative data and an internal call.
        let rip = |a: &mut Asm| {
            let data = a.new_label();
            let helper = a.new_label();
            a.call(helper);
            a.alu_rm(Alu::Add, Size::B64, Reg::RAX, Mem::Label(data));
            a.ret();
            a.bind(helper);
            a.mov_ri(Reg::RAX, 0x1_0000_0000);
            a.ret();
            a.align(8, 0xCC);
            a.bind(data);
            a.data(&5u64.to_le_bytes());
        };
        assert_eq!(run2(rip, 0, 0), 0x1_0000_0005);

        // cmov: max(a, b)
        let max = |a: &mut Asm| {
            a.mov_rr(Size::B64, Reg::RAX, Reg::RDI);
            a.alu_rr(Alu::Cmp, Size::B64, Reg::RDI, Reg::RSI);
            a.cmov(Cond::L, Size::B64, Reg::RAX, Reg::RSI);
            a.ret();
        };
        assert_eq!(run2(max, 3, 9), 9);
        assert_eq!(run2(max, -3, -9), -3);
    }
}
