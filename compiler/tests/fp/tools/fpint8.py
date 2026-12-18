"""MXINT8 (OCP MX v1.0 section 5.3.4, Table 6) from the oracle's point of view: Fractions and the text of the specification, no code of the library.

The element is 8 bits of two's complement with the implicit scale 2^-6: the code c from -128 to 127 is the number c / 64 (one sign bit, one integer bit,
six fractional bits).  The conversion rounds ONCE to a multiple of 1/64 by the mode (`fporacle.quant_pick`, the integer rounding of the oracle), clamps a
value beyond the range (the specification requires clamping: with `sat` to +-127/64, the symmetric range, otherwise to 127/64 and -128/64), and turns a
NaN and a zero of either sign into the code 0 (the specification leaves the NaN open and a two's complement code has no negative zero).  A block is the
scale of section 6.3 (2^(floor(log2 max|V|) - 0): the largest power of two of the element is 2^0) and the elements V / X converted saturating.
"""
from fractions import Fraction

import fporacle as o
import fpmx

MASK32 = 0xFFFFFFFF
NAN_BITS = 0x7FC00000


def value(code):
    s = code - 256 if code >= 128 else code
    return Fraction(s, 64)


def convert(x, rm, sat, rand=0):
    """The code of x (a Fraction, 'nan', 'inf', '-inf' or ('-0',))."""
    if x == 'nan' or x == ('-0',):
        return 0
    if x == 'inf' or x == '-inf':
        neg = x == '-inf'
        n = 255
    else:
        if x == 0:
            return 0
        neg = x < 0
        t = abs(x) * 64
        n = o.quant_pick(t.numerator // t.denominator, t, rm, neg, rand)
    lim = 127 if (sat or not neg) else 128
    n = min(n, lim)
    if n == 0:
        return 0
    return (256 - n) & 255 if neg else n


def f32_bits_of_code(code):
    v = value(code)
    return o.f32_bits(v)


def structured_inputs():
    """The F32 patterns of the structured conversion inputs (the same list as the Siqod test)."""
    out = []
    for sign in (0, 0x80000000):
        for c in range(129):
            out.append(sign | o.f32_bits(Fraction(c, 64)))
        for c in range(128):
            b = o.f32_bits(Fraction(2 * c + 1, 128))
            out += [sign | b, sign | (b + 1), sign | (b - 1)]
        for v in (Fraction(1, 256), Fraction(3, 256), Fraction(4), Fraction(2) ** 100):
            out.append(sign | o.f32_bits(v))
        b = o.f32_bits(Fraction(255, 128))          # 1.9921875, the tie between 127/64 and 2
        out += [sign | b, sign | (b + 1), sign | (b - 1)]
        out += [sign | 0x7F7FFFFF, sign | 0x00800000, sign | 1]
    out += [0x7FC00000, 0x7F800000, 0xFF800000]
    return out


def random_inputs(n=100000):
    rng = o.Lcg(0x1A8)
    out = []
    for i in range(n):
        d = rng.draw()
        if i % 2 == 0:
            out.append(d)
        else:
            d2 = rng.draw()
            e = 112 + d % 19
            out.append(((d2 >> 31) << 31) | (e << 23) | (d2 & 0x7FFFFF))
    return out


def conv_lines():
    lines = []
    d = o.Digest()
    for c in range(256):
        b = f32_bits_of_code(c)
        d.add(b & 0x7FFFFFFF)
        d.add(b >> 31)
    lines.append('decode int8 %s' % d.text())
    confs = []
    for otag, sat in (('nat', False), ('sat', True)):
        for rtag, rm in (('rne', 0), ('rz', 1), ('ru', 2), ('rd', 3)):
            confs.append(('%s-%s' % (rtag, otag), rm, sat, None))
        confs.append(('sr0-%s' % otag, 4, sat, 'zero'))
        confs.append(('srF-%s' % otag, 4, sat, 'ones'))
        confs.append(('srH-%s' % otag, 4, sat, 'hash'))
    ins = structured_inputs()
    for tag, rm, sat, rk in confs:
        d = o.Digest()
        for i, b in enumerate(ins):
            d.add(convert(o.bits_to_input_special(b), rm, sat, o.rand_of(rk, i)))
        lines.append('conv int8 %s struct %s' % (tag, d.text()))
    ins = random_inputs()
    d = o.Digest()
    for i, b in enumerate(ins):
        tag, rm, sat, rk = confs[i % len(confs)]
        d.add(convert(o.bits_to_input_special(b), rm, sat, o.rand_of(rk, i)))
    lines.append('conv int8 mixed random %s' % d.text())
    return lines


def quantize(bits, rm, rand):
    vals = [o.bits_to_input_special(b) for b in bits]
    if any(v in ('nan', 'inf', '-inf') for v in vals):
        return 255, [0] * len(bits)
    mags = [abs(v) if isinstance(v, Fraction) else Fraction(0) for v in vals]
    amax = max(mags)
    code = 127 if amax == 0 else max(-127, min(127, o.floor_log2(amax))) + 127
    X = Fraction(2) ** (code - 127)
    codes = []
    for i, v in enumerate(vals):
        scaled = ('-0',) if v == ('-0',) else v / X
        codes.append(convert(scaled, rm, True, fpmx.mx_word(rand, i)))
    return code, codes


def dequant_bits(scode, codes):
    if scode == 255:
        return [NAN_BITS] * len(codes)
    X = Fraction(2) ** (scode - 127)
    return [o.f32_bits(o.f32_round(value(c) * X)) for c in codes]


def dot_bits(sa, ca, sb, cb):
    if sa == 255 or sb == 255:
        return NAN_BITS
    acc = Fraction(0)
    for x, y in zip(ca, cb):
        acc = o.f32_round(acc + o.f32_round(value(x) * value(y)))
    exact = acc * Fraction(2) ** (sa + sb - 254)
    return o.f32_bits(o.f32_round(exact), neg_zero=exact < 0)


def mx_lines():
    lines = []
    for rtag, rm in (('rne', 0), ('rz', 1), ('sr', 4)):
        rng = o.Lcg(0x3D + 8 * 31 + rm + 1000)
        blocks = [fpmx.gen_block(rng) for _ in range(201)]
        d = o.Digest()
        for j in range(200):
            rand = (j * 40503 + 77) & MASK32
            sc, codes = quantize(blocks[j], rm, rand)
            d.add(sc)
            for c in codes:
                d.add(c)
            for b in dequant_bits(sc, codes):
                d.add(b)
            sc2, codes2 = quantize(blocks[j + 1], rm, rand)
            d.add(dot_bits(sc, codes, sc2, codes2))
        lines.append('mx int8 v11 %s %s' % (rtag, d.text()))
    return lines


def exact_lines():
    from fpexact import f32_confs, f32_round_mode
    lines = []
    rng = o.Lcg(0xD07 + 8 * 17 + 1000)
    blocks = [fpmx.gen_block(rng) for _ in range(101)]
    quant = [quantize(b, 0, 0) for b in blocks]
    exact = []
    for j in range(100):
        sa, ca = quant[j]
        sb, cb = quant[j + 1]
        if sa == 255 or sb == 255:
            exact.append(None)
        else:
            exact.append(sum(value(x) * value(y) for x, y in zip(ca, cb)) * Fraction(2) ** (sa + sb - 254))
    for tag, rm, sat, rk in f32_confs():
        d = o.Digest()
        for j, x in enumerate(exact):
            if x is None:
                d.add(NAN_BITS)
            elif x == 0:
                d.add(0)
            else:
                d.add(f32_round_mode(x, rm, sat, o.rand_of(rk, j)))
        lines.append('exactdot int8 %s %s' % (tag, d.text()))
    rng = o.Lcg(0xD08 + 8 * 19 + 1000)
    d = o.Digest()
    for _ in range(20):
        x = Fraction(0)
        nan = False
        for _b in range(8):
            a = quantize(fpmx.gen_block(rng), 0, 0)
            b = quantize(fpmx.gen_block(rng), 0, 0)
            if a[0] == 255 or b[0] == 255:
                nan = True
            else:
                x += sum(value(p) * value(q) for p, q in zip(a[1], b[1])) * Fraction(2) ** (a[0] + b[0] - 254)
        d.add(NAN_BITS if nan else (0 if x == 0 else f32_round_mode(x, 0, False, 0)))
    lines.append('exactdot int8 long %s' % d.text())
    d = o.Digest()
    for i in range(256 * 256):
        v = value(i // 256) * value(i % 256) * Fraction(2) ** ((i % 61) - 30)
        d.add(0 if v == 0 else f32_round_mode(v, 0, False, 0))
    lines.append('exactpair int8 %s' % d.text())
    return lines


def int8_lines():
    return conv_lines() + mx_lines() + exact_lines()


if __name__ == '__main__':
    print('\n'.join(int8_lines()))
