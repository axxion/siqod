"""A tiny RV32IM assembler for the helper routines: assembles to words exactly as the emitter of rv32.sq would (a branch to a label is the opposite
branch over a `jal`), and writes the Siqod source of the routine (calls of `self.p(rv64...)`)."""
import re

REGS = {'x0': 0, 'zero': 0, 'ra': 1, 'sp': 2, 't0': 5, 't1': 6, 't2': 7, 'a0': 10, 'a1': 11, 'a2': 12, 'a3': 13, 'a4': 14, 'a5': 15, 'a6': 16, 'a7': 17,
        't3': 28, 't4': 29, 't5': 30, 't6': 31}
SQNAME = {0: 'X0', 1: 'RA', 2: 'SP', 5: 'T0', 6: 'T1', 7: 'T2', 10: 'A0', 11: 'A1', 12: 'A2', 13: 'A3', 14: 'A4', 15: 'A5', 16: 'A6', 17: 'A7', 28: 'T3', 29: 'T4', 30: 'T5', 31: 'T6'}

RF = {  # name: (funct7, funct3)
    'add': (0, 0), 'sub': (32, 0), 'sll': (0, 1), 'slt': (0, 2), 'sltu': (0, 3), 'xor': (0, 4), 'srl': (0, 5), 'sra': (32, 5), 'or': (0, 6), 'and': (0, 7),
    'mul': (1, 0), 'mulh': (1, 1), 'mulhu': (1, 3), 'div': (1, 4), 'divu': (1, 5), 'rem': (1, 6), 'remu': (1, 7)}
IF = {'addi': 0, 'sltiu': 3, 'xori': 4, 'ori': 6, 'andi': 7}
BR = {'beq': 0, 'bne': 1, 'blt': 4, 'bge': 5, 'bltu': 6, 'bgeu': 7}
BRNAME = {0: 'BEQ', 1: 'BNE', 4: 'BLT', 5: 'BGE', 6: 'BLTU', 7: 'BGEU'}
SQRF = {'add': 'add', 'sub': 'sub', 'xor': 'xor', 'slt': 'slt', 'sltu': 'sltu', 'or': 'or_', 'and': 'and_', 'mul': 'mul', 'mulh': 'mulh', 'mulhu': 'mulhu',
        'div': 'div', 'divu': 'divu', 'rem': 'rem', 'remu': 'remu'}
SQIF = {'addi': 'addi', 'sltiu': 'sltiu', 'xori': 'xori', 'ori': 'ori', 'andi': 'andi'}


def reg(s):
    return REGS[s]


def parse(text):
    """Lines to a list of items: ('label', name) or (op, operands...) with the pseudo instructions expanded."""
    items = []
    for raw in text.split('\n'):
        line = raw.split('#')[0].strip()
        if not line:
            continue
        if line.endswith(':'):
            items.append(('label', line[:-1]))
            continue
        m = re.match(r'(\w+)\s*(.*)', line)
        op, rest = m.group(1), m.group(2)
        args = [a.strip() for a in rest.split(',')] if rest else []
        if op == 'mv':
            items.append(('addi', args[0], args[1], 0))
        elif op == 'li':
            items.append(('addi', args[0], 'x0', int(args[1])))
        elif op == 'neg':
            items.append(('sub', args[0], 'x0', args[1]))
        elif op == 'ret':
            items.append(('ret',))
        elif op == 'beqz':
            items.append(('beq', args[0], 'x0', args[1]))
        elif op == 'bnez':
            items.append(('bne', args[0], 'x0', args[1]))
        elif op == 'bltz':
            items.append(('blt', args[0], 'x0', args[1]))
        elif op == 'bgez':
            items.append(('bge', args[0], 'x0', args[1]))
        elif op == 'j':
            items.append(('j', args[0]))
        elif op in RF or op in IF or op in BR or op in ('slli', 'srli', 'srai', 'lui'):
            items.append((op,) + tuple(int(a) if re.fullmatch(r'-?\d+', a) else a for a in args))
        else:
            raise ValueError('unknown op ' + line)
    return items


def enc_r(f7, f3, rd, rs1, rs2):
    return (f7 << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | 0x33


def enc_i(imm, rs1, f3, rd, op=0x13):
    assert -2048 <= imm <= 2047, imm
    return ((imm & 0xFFF) << 20) | (rs1 << 15) | (f3 << 12) | (rd << 7) | op


def enc_b(f3, rs1, rs2, off):
    assert -4096 <= off <= 4094 and off % 2 == 0
    return ((((off >> 12) & 1) << 31) | (((off >> 5) & 63) << 25) | (rs2 << 20) | (rs1 << 15) | (f3 << 12) | (((off >> 1) & 15) << 8) | (((off >> 11) & 1) << 7) | 0x63)


def enc_jal(rd, off):
    return ((((off >> 20) & 1) << 31) | (((off >> 1) & 1023) << 21) | (((off >> 11) & 1) << 20) | (((off >> 12) & 255) << 12) | (rd << 7) | 0x6F)


def size_of(it):
    if it[0] == 'label':
        return 0
    if it[0] in BR:
        return 2
    return 1


def assemble(items, ext=None, base_labels=None):
    """Words of the items; `ext` maps the labels defined elsewhere to their word index (relative to the same origin)."""
    labels = dict(ext or {})
    pos = 0
    for it in items:
        if it[0] == 'label':
            labels[it[1]] = pos
        pos += size_of(it)
    words = []
    pos = 0
    for it in items:
        op = it[0]
        if op == 'label':
            continue
        if op in RF:
            f7, f3 = RF[op]
            words.append(enc_r(f7, f3, reg(it[1]), reg(it[2]), reg(it[3])))
        elif op in IF:
            words.append(enc_i(it[3], reg(it[2]), IF[op], reg(it[1])))
        elif op in ('slli', 'srli', 'srai'):
            assert 0 <= it[3] < 32
            f3 = 1 if op == 'slli' else 5
            imm = it[3] | (1024 if op == 'srai' else 0)
            words.append(enc_i(imm if imm < 2048 else imm - 4096, reg(it[2]), f3, reg(it[1])))
        elif op == 'lui':
            words.append(((it[2] & 0xFFFFF) << 12) | (reg(it[1]) << 7) | 0x37)
        elif op == 'ret':
            words.append(enc_i(0, 1, 0, 0, 0x67))
        elif op == 'j':
            words.append(enc_jal(0, (labels[it[1]] - pos) * 4))
        elif op in BR:
            f3 = BR[op]
            words.append(enc_b(f3 ^ 1, reg(it[1]), reg(it[2]), 8))
            words.append(enc_jal(0, (labels[it[3]] - (pos + 1)) * 4))
        pos += size_of(it)
    return words, labels


def siqod(items, entry_names, ext_names, fname, comment):
    """The Siqod source of the helper: `entry_names` are labels bound to `self.fl[k]` (k given), `ext_names` the labels of other helpers (name -> k)."""
    local = []
    for it in items:
        if it[0] == 'label' and it[1] not in entry_names and it[1] not in ext_names and it[1] not in local:
            local.append(it[1])
    out = []
    out.append('// ' + comment)
    out.append('fn %s(mut self){' % fname)
    ks = sorted(set(list(entry_names.values()) + list(ext_names.values())))
    for k in ks:
        out.append('let f%d=self.fl[%d]' % (k, k))
    for n in local:
        out.append('let l_%s=self.label()' % n)

    def lab(n):
        if n in entry_names:
            return 'f%d' % entry_names[n]
        if n in ext_names:
            return 'f%d' % ext_names[n]
        return 'l_' + n
    for it in items:
        op = it[0]
        if op == 'label':
            out.append('self.bind(%s)' % lab(it[1]))
        elif op in RF:
            if op in SQRF:
                out.append('self.p(rv64.%s(%s,%s,%s))' % (SQRF[op], SQNAME[reg(it[1])], SQNAME[reg(it[2])], SQNAME[reg(it[3])]))
            else:
                out.append('self.p(rv64.rop(%d,%d,%s,%s,%s))' % (RF[op][0], RF[op][1], SQNAME[reg(it[1])], SQNAME[reg(it[2])], SQNAME[reg(it[3])]))
        elif op in IF:
            out.append('self.p(rv64.%s(%s,%s,%d))' % (SQIF[op], SQNAME[reg(it[1])], SQNAME[reg(it[2])], it[3]))
        elif op in ('slli', 'srli', 'srai'):
            out.append('self.p(rv64.%s(%s,%s,%d))' % (op, SQNAME[reg(it[1])], SQNAME[reg(it[2])], it[3]))
        elif op == 'lui':
            out.append('self.p(rv64.lui(%s,%d))' % (SQNAME[reg(it[1])], it[2]))
        elif op == 'ret':
            out.append('self.p(rv64.ret())')
        elif op == 'j':
            out.append('self.jmp(%s)' % lab(it[1]))
        elif op in BR:
            out.append('self.br(rv64.%s,%s,%s,%s)' % (BRNAME[BR[op]], SQNAME[reg(it[1])], SQNAME[reg(it[2])], lab(it[3])))
    out.append('}')
    return '\n'.join(out)
