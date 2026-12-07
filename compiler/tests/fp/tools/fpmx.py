"""The block formats of `std.fp` (MXFP8, MXFP6, MXFP4 of the OCP MX specification, and NVFP4) from the oracle's point of view.

MX: section 6.3 of MX 1.1 (and 6.3 of 1.0) with Fractions: the scale 2^(floor(log2 max|V|) - maxExp + expAdj) clamped to the scale's range,
the elements V / X converted to the element format with the oracle's `convert` (saturating), the dequantized values X * P rounded once to
single, and `Dot` with the products exact, the sum made in single in index order and the scales applied once.
NVFP4: appendix B of the NVFP4 paper with every operation of the recipe rounded to single by `fporacle.f32_op`.
"""
from fractions import Fraction

import fporacle as o

MASK32 = 0xFFFFFFFF
ELEMS = [('e5m2', o.E5M2), ('e4m3', o.E4M3), ('e3m2', o.E3M2), ('e2m3', o.E2M3), ('e2m1', o.E2M1)]
BLOCK_N = 200
NAN_BITS = 0x7FC00000


def emax_of(fmt):
    """The exponent of the largest power of two the format represents (the maxExp of MX 1.1 section 6.3)."""
    return o.floor_log2(fmt.grid[fmt.maxc])


def mx_word(rand, i):
    return (rand + i * 2654435761) & MASK32


def quantize(fmt, bits, rm, v10, exp_adj, rand):
    """(scale code, element codes) of the block whose F32 patterns are `bits`."""
    vals = [o.bits_to_input_special(b) for b in bits]
    if any(v in ('nan', 'inf', '-inf') for v in vals):
        return 255, [0] * len(bits)
    mags = [abs(v) if isinstance(v, Fraction) else Fraction(0) for v in vals]
    amax = max(mags)
    if amax == 0:
        code = 127
    else:
        fl = o.floor_log2(amax)
        adj = 0
        if not v10 and exp_adj:
            q = Fraction(2) ** (fl - fmt.m)
            n1 = o.round_half_even(amax / q)
            r1 = n1 * q
            if o.floor_log2(r1) > fl:
                adj = 1
            elif fmt is o.E4M3 and r1 == Fraction(15, 8) * Fraction(2) ** fl:
                adj = 1
        s = max(-127, min(127, fl - emax_of(fmt) + adj))
        code = s + 127
    X = Fraction(2) ** (code - 127)
    codes = []
    for i, v in enumerate(vals):
        scaled = ('-0',) if v == ('-0',) else v / X
        codes.append(o.convert(fmt, scaled, rm, True, mx_word(rand, i), v10))
    return code, codes


def elem_value(fmt, code):
    c = fmt.classify(code)
    assert c[0] == 'fin', 'element codes of a block are finite'
    return c[1]


def dequant_bits(fmt, scode, codes):
    if scode == 255:
        return [NAN_BITS] * len(codes)
    X = Fraction(2) ** (scode - 127)
    out = []
    for c in codes:
        v = elem_value(fmt, c) * X
        neg = (c >> (fmt.e + fmt.m)) & 1
        out.append(o.f32_bits(o.f32_round(v), neg_zero=bool(neg)))
    return out


def dot_bits(fa, sa, ca, fb, sb, cb):
    if sa == 255 or sb == 255:
        return NAN_BITS
    acc = Fraction(0)
    for x, y in zip(ca, cb):
        acc = o.f32_round(acc + o.f32_round(elem_value(fa, x) * elem_value(fb, y)))
        assert acc not in ('inf', '-inf')
    exact = acc * Fraction(2) ** (sa + sb - 254)
    return o.f32_bits(o.f32_round(exact), neg_zero=exact < 0)


def gen_block(rng):
    """The 32 F32 patterns of one random block; the number of draws does not depend on the branch taken."""
    k = rng.draw() % 16
    pos = rng.draw() % 32
    base = rng.draw() % 90 - 45
    if k == 4:
        base = 100 + (base + 45) % 27
    out = []
    for i in range(32):
        d = rng.draw()
        d2 = rng.draw()
        sign = (d2 >> 31) << 31
        if k == 0 or d % 8 == 0:
            b = sign
        elif k == 1:
            b = sign | (d2 & 0x1FFFFF)
        else:
            e = base + ((d >> 4) % 9) - 4
            e = max(-126, min(127, e))
            b = sign | ((127 + e) << 23) | (d2 & 0x7FFFFF)
        out.append(b)
    if k == 2:
        out[pos] = 0x7F800000 | (out[pos] & 0x80000000)
    if k == 3:
        out[pos] = NAN_BITS
    return out


MX_CONFS = [
    ('v11', False, False),
    ('v11adj', False, True),
    ('v10', True, False),
]
RMS = [('rne', 0), ('rz', 1), ('sr', 4)]


def mx_lines():
    lines = []
    for ename, fmt in ELEMS:
        for ctag, v10, adj in MX_CONFS:
            for rtag, rm in RMS:
                rng = o.Lcg(0x3D + fmt.width * 31 + rm)
                blocks = [gen_block(rng) for _ in range(BLOCK_N + 1)]
                d = o.Digest()
                prev = None
                for j in range(BLOCK_N):
                    rand = (j * 40503 + 77) & MASK32
                    sc, codes = quantize(fmt, blocks[j], rm, v10, adj, rand)
                    d.add(sc)
                    for c in codes:
                        d.add(c)
                    for b in dequant_bits(fmt, sc, codes):
                        d.add(b)
                    sc2, codes2 = quantize(fmt, blocks[j + 1], rm, v10, adj, rand)
                    d.add(dot_bits(fmt, sc, codes, fmt, sc2, codes2))
                lines.append('mx %s %s %s %s' % (ename, ctag, rtag, d.text()))
    # mixed element formats in one dot
    rng = o.Lcg(0x77)
    d = o.Digest()
    for j in range(100):
        fa = ELEMS[j % 5][1]
        fb = ELEMS[(j * 3 + 1) % 5][1]
        a = quantize(fa, gen_block(rng), 0, False, False, 0)
        b = quantize(fb, gen_block(rng), 0, False, False, 0)
        d.add(dot_bits(fa, a[0], a[1], fb, b[0], b[1]))
    lines.append('mx mixed dot %s' % d.text())
    return lines


# ---------------------------------------------------------------- NVFP4

def f32v(x):
    assert x not in ('inf', '-inf', 'nan'), 'an intermediate overflowed'
    return x


def nvfp4_quantize(bits, s_enc=None):
    vals = [o.f32_value(b) for b in bits]
    negz = [(b >> 31) == 1 and v == 0 for b, v in zip(bits, vals)] + [False] * 16
    amax = max([abs(v) for v in vals] + [Fraction(0)])
    if s_enc is None:
        if amax == 0:
            s_enc = Fraction(1)
        else:
            s = o.f32_round(Fraction(2688) / amax)
            s_enc = Fraction(1) if s in ('inf',) else s
    s_dec = f32v(o.f32_round(Fraction(1) / s_enc))
    blocks = []
    n = len(vals)
    for at in range(0, n, 16):
        part = vals[at:at + 16] + [Fraction(0)] * (16 - len(vals[at:at + 16]))
        pz = negz[at:at + 16] + [False] * 16
        ab = max(abs(v) for v in part)
        sdb = o.f32_round(ab / 6)
        t = f32v(o.f32_round(sdb * s_enc))
        scode = o.convert(o.E4M3, t, 0, True)
        scale = o.E4M3.classify(scode)[1]
        den = f32v(o.f32_round(scale * s_dec))
        if scale == 0 or den == 0:
            blocks.append((scode, [0] * 16))
            continue
        s_enc_b = f32v(o.f32_round(Fraction(1) / den))
        codes = []
        for k, v in enumerate(part):
            q = f32v(o.f32_round(v * s_enc_b))
            codes.append(o.convert(o.E2M1, ('-0',) if pz[k] else q, 0, True))
        blocks.append((scode, codes))
    return s_dec, n, blocks


def nvfp4_dequant_bits(t):
    s_dec, n, blocks = t
    out = []
    for scode, codes in blocks:
        scale = o.E4M3.classify(scode)[1]
        for c in codes:
            if len(out) < n:
                v = o.f32_round(o.f32_round(o.E2M1.classify(c)[1] * scale) * s_dec)
                neg = (c >> 3) & 1
                out.append(o.f32_bits(v, neg_zero=bool(neg)))
    return out


def nvfp4_dot_bits(a, b):
    total = Fraction(0)
    for (sa, ca), (sb, cb) in zip(a[2], b[2]):
        acc = Fraction(0)
        for x, y in zip(ca, cb):
            p = o.f32_round(o.E2M1.classify(x)[1] * o.E2M1.classify(y)[1])
            acc = o.f32_round(acc + p)
        scales = o.f32_round(o.E4M3.classify(sa)[1] * o.E4M3.classify(sb)[1])
        total = o.f32_round(total + o.f32_round(acc * scales))
    exact = total * o.f32_round(a[0] * b[0])
    return o.f32_bits(o.f32_round(exact), neg_zero=exact < 0)


def gen_vec(rng, n):
    """n F32 patterns, finite, with a random exponent window (the number of draws per element is 2)."""
    base = rng.draw() % 60 - 30
    out = []
    for i in range(n):
        d = rng.draw()
        d2 = rng.draw()
        sign = (d2 >> 31) << 31
        if d % 6 == 0:
            b = sign
        else:
            e = base + ((d >> 4) % 11) - 5
            b = sign | ((127 + e) << 23) | (d2 & 0x7FFFFF)
        out.append(b)
    return out


def nvfp4_lines():
    rng = o.Lcg(0x4F)
    d = o.Digest()
    for j in range(150):
        n = 1 + rng.draw() % 70
        xb = gen_vec(rng, n)
        yb = gen_vec(rng, n)
        x = nvfp4_quantize(xb)
        y = nvfp4_quantize(yb)
        for t in (x, y):
            d.add(o.f32_bits(t[0]))
            for sc, codes in t[2]:
                d.add(sc)
                for c in codes:
                    d.add(c)
            for b in nvfp4_dequant_bits(t):
                d.add(b)
        d.add(nvfp4_dot_bits(x, y))
    return ['nvfp4 random %s' % d.text()]


def vector_text():
    """Explicit vectors for the golden test: every input and every result in full, so that a failure names the element."""
    lines = []
    rng = o.Lcg(0xA11)
    for ename, fmt in ELEMS:
        for ctag, v10, adj in MX_CONFS:
            for j in range(4):
                bits = gen_block(rng)
                sc, codes = quantize(fmt, bits, 0, v10, adj, 0)
                lines.append('mx %s %s rne in %s' % (ename, ctag, ' '.join('%08x' % b for b in bits)))
                lines.append('mx %s %s rne scale %d codes %s deq %s' % (
                    ename, ctag, sc, ' '.join(str(c) for c in codes), ' '.join('%08x' % b for b in dequant_bits(fmt, sc, codes))))
    rng = o.Lcg(0xB22)
    for j in range(12):
        n = 1 + rng.draw() % 40
        bits = gen_vec(rng, n)
        t = nvfp4_quantize(bits)
        lines.append('nvfp4 in %s' % ' '.join('%08x' % b for b in bits))
        lines.append('nvfp4 dec %08x scales %s codes %s deq %s' % (
            o.f32_bits(t[0]), ' '.join(str(sc) for sc, _ in t[2]), ' '.join(str(c) for _, cs in t[2] for c in cs),
            ' '.join('%08x' % b for b in nvfp4_dequant_bits(t))))
    return '\n'.join(lines) + '\n'


def dump(args):
    """`gen_fp.py --dump mx ELEM CONF RM`: the raw results of the random blocks of one section."""
    ename, ctag, rtag = args
    fmt = dict(ELEMS)[ename]
    v10, adj = [(a, b) for t, a, b in MX_CONFS if t == ctag][0]
    rm = dict(RMS)[rtag]
    rng = o.Lcg(0x3D + fmt.width * 31 + rm)
    blocks = [gen_block(rng) for _ in range(BLOCK_N + 1)]
    for j in range(BLOCK_N):
        rand = (j * 40503 + 77) & MASK32
        sc, codes = quantize(fmt, blocks[j], rm, v10, adj, rand)
        sc2, codes2 = quantize(fmt, blocks[j + 1], rm, v10, adj, rand)
        print(j, sc, ' '.join(str(c) for c in codes), ' '.join('%08x' % b for b in dequant_bits(fmt, sc, codes)), '%08x' % dot_bits(fmt, sc, codes, fmt, sc2, codes2))
    return 0
