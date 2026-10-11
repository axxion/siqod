//! x86-64 instruction encoder.
//!
//! Emits machine code directly: REX prefixes, ModRM/SIB addressing with the
//! shortest displacement, RIP-relative operands, labels with rel32 fixups, and
//! relocations against external symbols for the linker.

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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelocKind {
    /// 32-bit PC-relative: `S + A - P`.
    Rel32,
    /// 64-bit absolute address: `S + A`.
    Abs64,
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

#[derive(Default)]
pub struct Asm {
    pub code: Vec<u8>,
    labels: Vec<Option<usize>>,
    /// (position of rel32, label, bytes after the rel32 that belong to the instruction).
    fixups: Vec<(usize, Label, usize)>,
    pub relocs: Vec<Reloc>,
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
        Label(self.labels.len() as u32 - 1)
    }

    pub fn bind(&mut self, l: Label) {
        assert!(self.labels[l.0 as usize].is_none(), "label bound twice");
        self.labels[l.0 as usize] = Some(self.code.len());
    }

    pub fn label_pos(&self, l: Label) -> Option<usize> {
        self.labels[l.0 as usize]
    }

    /// Resolve label references. Fails if a referenced label was never bound.
    pub fn finish(&mut self) -> Result<(), String> {
        for &(pos, l, tail) in &self.fixups {
            let target = self.labels[l.0 as usize].ok_or_else(|| format!("label {} is never bound", l.0))?;
            let rel = target as i64 - (pos as i64 + 4 + tail as i64);
            let rel = i32::try_from(rel).map_err(|_| "jump out of rel32 range".to_string())?;
            self.code[pos..pos + 4].copy_from_slice(&rel.to_le_bytes());
        }
        self.fixups.clear();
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
        let op = if size == Size::B8 { 0x88 } else { 0x89 };
        let rex8 = size == Size::B8 && (src.0 >= 4 || dst.0 >= 4);
        self.emit(None, size == Size::B16, size == Size::B64, &[op], src.0, RmOperand::Reg(dst.0), rex8, 0);
    }

    /// Load a 64-bit constant with the shortest encoding.
    pub fn mov_ri(&mut self, dst: Reg, v: i64) {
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
        match size {
            Size::B8 => self.emit(None, false, false, &[0x0F, 0xB6], dst.0, RmOperand::Mem(m), false, 0),
            Size::B16 => self.emit(None, false, false, &[0x0F, 0xB7], dst.0, RmOperand::Mem(m), false, 0),
            Size::B32 => self.emit(None, false, false, &[0x8B], dst.0, RmOperand::Mem(m), false, 0),
            Size::B64 => self.emit(None, false, true, &[0x8B], dst.0, RmOperand::Mem(m), false, 0),
        }
    }

    /// Load, sign-extending narrow values to 64 bits.
    pub fn load_signed(&mut self, size: Size, dst: Reg, m: Mem) {
        match size {
            Size::B8 => self.emit(None, false, true, &[0x0F, 0xBE], dst.0, RmOperand::Mem(m), false, 0),
            Size::B16 => self.emit(None, false, true, &[0x0F, 0xBF], dst.0, RmOperand::Mem(m), false, 0),
            Size::B32 => self.emit(None, false, true, &[0x63], dst.0, RmOperand::Mem(m), false, 0),
            Size::B64 => self.emit(None, false, true, &[0x8B], dst.0, RmOperand::Mem(m), false, 0),
        }
    }

    pub fn store(&mut self, size: Size, m: Mem, src: Reg) {
        let op = if size == Size::B8 { 0x88 } else { 0x89 };
        self.emit(None, size == Size::B16, size == Size::B64, &[op], src.0, RmOperand::Mem(m), size == Size::B8 && src.0 >= 4, 0);
    }

    /// Store an immediate (sign-extended to 64 bits for `B64`).
    pub fn store_imm(&mut self, size: Size, m: Mem, v: i32) {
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
        match size {
            Size::B8 => self.emit(None, false, true, &[0x0F, 0xBE], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B16 => self.emit(None, false, true, &[0x0F, 0xBF], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B32 => self.emit(None, false, true, &[0x63], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B64 => self.mov_rr(Size::B64, dst, src),
        }
    }

    /// Zero-extend the low `size` bits of `src` into `dst`.
    pub fn movzx_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        match size {
            Size::B8 => self.emit(None, false, false, &[0x0F, 0xB6], dst.0, RmOperand::Reg(src.0), src.0 >= 4, 0),
            Size::B16 => self.emit(None, false, false, &[0x0F, 0xB7], dst.0, RmOperand::Reg(src.0), false, 0),
            Size::B32 => self.mov_rr(Size::B32, dst, src),
            Size::B64 => self.mov_rr(Size::B64, dst, src),
        }
    }

    pub fn lea(&mut self, dst: Reg, m: Mem) {
        self.emit(None, false, true, &[0x8D], dst.0, RmOperand::Mem(m), false, 0);
    }

    // ------------------------------------------------------------ integer arithmetic

    pub fn alu_rr(&mut self, op: Alu, size: Size, dst: Reg, src: Reg) {
        let base = (op as u8) * 8;
        let opc = if size == Size::B8 { base } else { base + 1 };
        let rex8 = size == Size::B8 && (src.0 >= 4 || dst.0 >= 4);
        self.emit(None, size == Size::B16, size == Size::B64, &[opc], src.0, RmOperand::Reg(dst.0), rex8, 0);
    }

    pub fn alu_ri(&mut self, op: Alu, size: Size, dst: Reg, v: i32) {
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
        let opc = (op as u8) * 8 + 3;
        self.emit(None, size == Size::B16, size == Size::B64, &[opc], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn test_rr(&mut self, size: Size, a: Reg, b: Reg) {
        self.emit(None, size == Size::B16, size == Size::B64, &[0x85], b.0, RmOperand::Reg(a.0), false, 0);
    }

    pub fn imul_rr(&mut self, size: Size, dst: Reg, src: Reg) {
        self.emit(None, size == Size::B16, size == Size::B64, &[0x0F, 0xAF], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn imul_rri(&mut self, size: Size, dst: Reg, src: Reg, v: i32) {
        if let Ok(v8) = i8::try_from(v) {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x6B], dst.0, RmOperand::Reg(src.0), false, 1);
            self.byte(v8 as u8);
        } else {
            self.emit(None, size == Size::B16, size == Size::B64, &[0x69], dst.0, RmOperand::Reg(src.0), false, 4);
            self.imm32(v);
        }
    }

    pub fn unary(&mut self, op: Unary, size: Size, r: Reg) {
        self.emit(None, size == Size::B16, size == Size::B64, &[0xF7], op as u8, RmOperand::Reg(r.0), false, 0);
    }

    /// Sign-extend rax into rdx:rax (before `idiv`).
    pub fn cqo(&mut self) {
        self.bytes(&[0x48, 0x99]);
    }

    /// Sign-extend eax into edx:eax.
    pub fn cdq(&mut self) {
        self.byte(0x99);
    }

    pub fn shift_cl(&mut self, op: Shift, size: Size, r: Reg) {
        self.emit(None, size == Size::B16, size == Size::B64, &[0xD3], op as u8, RmOperand::Reg(r.0), false, 0);
    }

    pub fn shift_ri(&mut self, op: Shift, size: Size, r: Reg, n: u8) {
        self.emit(None, size == Size::B16, size == Size::B64, &[0xC1], op as u8, RmOperand::Reg(r.0), false, 1);
        self.byte(n);
    }

    /// `r8 = cond ? 1 : 0` (low byte only).
    pub fn setcc(&mut self, c: Cond, r: Reg) {
        self.emit(None, false, false, &[0x0F, 0x90 + c as u8], 0, RmOperand::Reg(r.0), r.0 >= 4, 0);
    }

    pub fn cmov(&mut self, c: Cond, size: Size, dst: Reg, src: Reg) {
        self.emit(None, size == Size::B16, size == Size::B64, &[0x0F, 0x40 + c as u8], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    // ------------------------------------------------------------ control flow

    pub fn jmp(&mut self, l: Label) {
        self.byte(0xE9);
        self.fixups.push((self.code.len(), l, 0));
        self.imm32(0);
    }

    pub fn jcc(&mut self, c: Cond, l: Label) {
        self.bytes(&[0x0F, 0x80 + c as u8]);
        self.fixups.push((self.code.len(), l, 0));
        self.imm32(0);
    }

    pub fn call(&mut self, l: Label) {
        self.byte(0xE8);
        self.fixups.push((self.code.len(), l, 0));
        self.imm32(0);
    }

    pub fn call_sym(&mut self, sym: u32) {
        self.byte(0xE8);
        self.relocs.push(Reloc { offset: self.code.len(), sym, addend: -4, kind: RelocKind::Rel32 });
        self.imm32(0);
    }

    pub fn call_r(&mut self, r: Reg) {
        self.emit(None, false, false, &[0xFF], 2, RmOperand::Reg(r.0), false, 0);
    }

    /// `call [m]` (e.g. through an import address table).
    pub fn call_m(&mut self, m: Mem) {
        self.emit(None, false, false, &[0xFF], 2, RmOperand::Mem(m), false, 0);
    }

    pub fn jmp_r(&mut self, r: Reg) {
        self.emit(None, false, false, &[0xFF], 4, RmOperand::Reg(r.0), false, 0);
    }

    pub fn ret(&mut self) {
        self.byte(0xC3);
    }

    pub fn push(&mut self, r: Reg) {
        if r.high() != 0 {
            self.byte(0x41);
        }
        self.byte(0x50 + r.low());
    }

    pub fn pop(&mut self, r: Reg) {
        if r.high() != 0 {
            self.byte(0x41);
        }
        self.byte(0x58 + r.low());
    }

    pub fn ud2(&mut self) {
        self.bytes(&[0x0F, 0x0B]);
    }

    pub fn int3(&mut self) {
        self.byte(0xCC);
    }

    pub fn nop(&mut self) {
        self.byte(0x90);
    }

    pub fn syscall(&mut self) {
        self.bytes(&[0x0F, 0x05]);
    }

    // ------------------------------------------------------------ SSE2

    pub fn movsd_rr(&mut self, dst: Xmm, src: Xmm) {
        self.emit(Some(0xF2), false, false, &[0x0F, 0x10], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn movsd_load(&mut self, dst: Xmm, m: Mem) {
        self.emit(Some(0xF2), false, false, &[0x0F, 0x10], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movsd_store(&mut self, m: Mem, src: Xmm) {
        self.emit(Some(0xF2), false, false, &[0x0F, 0x11], src.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movss_load(&mut self, dst: Xmm, m: Mem) {
        self.emit(Some(0xF3), false, false, &[0x0F, 0x10], dst.0, RmOperand::Mem(m), false, 0);
    }

    pub fn movss_store(&mut self, m: Mem, src: Xmm) {
        self.emit(Some(0xF3), false, false, &[0x0F, 0x11], src.0, RmOperand::Mem(m), false, 0);
    }

    /// Scalar double arithmetic: `dst = dst op src`.
    pub fn sse_sd(&mut self, op: Sse, dst: Xmm, src: Xmm) {
        self.emit(Some(0xF2), false, false, &[0x0F, op as u8], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Scalar single arithmetic.
    pub fn sse_ss(&mut self, op: Sse, dst: Xmm, src: Xmm) {
        self.emit(Some(0xF3), false, false, &[0x0F, op as u8], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Compare doubles, setting ZF/PF/CF (unordered sets all three).
    pub fn ucomisd(&mut self, a: Xmm, b: Xmm) {
        self.emit(Some(0x66), false, false, &[0x0F, 0x2E], a.0, RmOperand::Reg(b.0), false, 0);
    }

    pub fn ucomiss(&mut self, a: Xmm, b: Xmm) {
        self.emit(None, false, false, &[0x0F, 0x2E], a.0, RmOperand::Reg(b.0), false, 0);
    }

    pub fn cvtsi2sd(&mut self, dst: Xmm, src: Reg) {
        self.emit(Some(0xF2), false, true, &[0x0F, 0x2A], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Truncating double-to-integer conversion.
    pub fn cvttsd2si(&mut self, dst: Reg, src: Xmm) {
        self.emit(Some(0xF2), false, true, &[0x0F, 0x2C], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn cvtss2sd(&mut self, dst: Xmm, src: Xmm) {
        self.emit(Some(0xF3), false, false, &[0x0F, 0x5A], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    pub fn cvtsd2ss(&mut self, dst: Xmm, src: Xmm) {
        self.emit(Some(0xF2), false, false, &[0x0F, 0x5A], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Bit-copy a general register into an XMM register.
    pub fn movq_xr(&mut self, dst: Xmm, src: Reg) {
        self.emit(Some(0x66), false, true, &[0x0F, 0x6E], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    /// Bit-copy an XMM register into a general register.
    pub fn movq_rx(&mut self, dst: Reg, src: Xmm) {
        self.emit(Some(0x66), false, true, &[0x0F, 0x7E], src.0, RmOperand::Reg(dst.0), false, 0);
    }

    pub fn xorpd(&mut self, dst: Xmm, src: Xmm) {
        self.emit(Some(0x66), false, false, &[0x0F, 0x57], dst.0, RmOperand::Reg(src.0), false, 0);
    }

    // ------------------------------------------------------------ data

    pub fn align(&mut self, n: usize, fill: u8) {
        while self.code.len() % n != 0 {
            self.byte(fill);
        }
    }

    pub fn data(&mut self, bs: &[u8]) {
        self.bytes(bs);
    }

    /// 64-bit absolute address of a symbol (data relocation).
    pub fn data_abs64(&mut self, sym: u32, addend: i64) {
        self.relocs.push(Reloc { offset: self.code.len(), sym, addend, kind: RelocKind::Abs64 });
        self.bytes(&[0; 8]);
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
