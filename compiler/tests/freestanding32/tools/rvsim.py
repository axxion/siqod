"""A small RV32IM interpreter for the leaf helpers: registers only (no memory), the call returns when `ret` jumps to RA == SENTINEL."""
M = 0xFFFFFFFF
SENTINEL = 0xFFFFFFF0


def sx(v, bits):
    v &= (1 << bits) - 1
    return v - (1 << bits) if v >> (bits - 1) else v


def run(words, entry, regs, limit=100000):
    """`words`: the code (a list of 32-bit words at pc = 4*index); returns (regs, instruction count)."""
    r = [0] * 32
    for k, v in regs.items():
        r[k] = v & M
    r[1] = SENTINEL
    pc = entry * 4
    n = 0
    while pc != SENTINEL:
        w = words[pc >> 2]
        n += 1
        if n > limit:
            raise RuntimeError('too many instructions')
        op = w & 0x7F
        rd = (w >> 7) & 31
        f3 = (w >> 12) & 7
        rs1 = (w >> 15) & 31
        rs2 = (w >> 20) & 31
        f7 = w >> 25
        npc = pc + 4
        a = r[rs1]
        b = r[rs2]
        val = None
        if op == 0x33:
            if f7 == 1:
                sa, sb = sx(a, 32), sx(b, 32)
                if f3 == 0: val = (a * b) & M
                elif f3 == 1: val = ((sa * sb) >> 32) & M
                elif f3 == 3: val = ((a * b) >> 32) & M
                elif f3 == 4:
                    val = M if b == 0 else (0x80000000 if (sa == -(1 << 31) and sb == -1) else (abs(sa) // abs(sb) * (1 if (sa < 0) == (sb < 0) else -1)) & M)
                elif f3 == 5: val = M if b == 0 else a // b
                elif f3 == 6:
                    val = a if b == 0 else (0 if (sa == -(1 << 31) and sb == -1) else (abs(sa) % abs(sb) * (1 if sa >= 0 else -1)) & M)
                elif f3 == 7: val = a if b == 0 else a % b
                else: raise ValueError('m op')
            else:
                if f3 == 0: val = (a + b) & M if f7 == 0 else (a - b) & M
                elif f3 == 1: val = (a << (b & 31)) & M
                elif f3 == 2: val = 1 if sx(a, 32) < sx(b, 32) else 0
                elif f3 == 3: val = 1 if a < b else 0
                elif f3 == 4: val = a ^ b
                elif f3 == 5: val = (a >> (b & 31)) if f7 == 0 else (sx(a, 32) >> (b & 31)) & M
                elif f3 == 6: val = a | b
                elif f3 == 7: val = a & b
        elif op == 0x13:
            imm = sx(w >> 20, 12)
            if f3 == 0: val = (a + imm) & M
            elif f3 == 2: val = 1 if sx(a, 32) < imm else 0
            elif f3 == 3: val = 1 if a < (imm & M) else 0
            elif f3 == 4: val = (a ^ imm) & M
            elif f3 == 6: val = (a | imm) & M
            elif f3 == 7: val = (a & imm) & M
            elif f3 == 1: val = (a << ((w >> 20) & 31)) & M
            elif f3 == 5:
                sh = (w >> 20) & 31
                val = (a >> sh) if (w >> 30) == 0 else (sx(a, 32) >> sh) & M
        elif op == 0x37:
            val = w & 0xFFFFF000
        elif op == 0x63:
            off = sx(((w >> 31) << 12) | (((w >> 7) & 1) << 11) | (((w >> 25) & 63) << 5) | (((w >> 8) & 15) << 1), 13)
            sa, sb = sx(a, 32), sx(b, 32)
            t = {0: a == b, 1: a != b, 4: sa < sb, 5: sa >= sb, 6: a < b, 7: a >= b}[f3]
            if t:
                npc = pc + off
        elif op == 0x6F:
            off = sx(((w >> 31) << 20) | (((w >> 12) & 255) << 12) | (((w >> 20) & 1) << 11) | (((w >> 21) & 1023) << 1), 21)
            val = pc + 4
            npc = pc + off
        elif op == 0x67:
            val = pc + 4
            npc = (a + sx(w >> 20, 12)) & ~1 & M
        else:
            raise ValueError('opcode %x at %x' % (op, pc))
        if val is not None and rd != 0:
            r[rd] = val & M
        pc = npc
    return r, n
