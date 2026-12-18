"""One rounding of an exact value (9.683): the oracle of `fp.round_exact`, `fp.round_exact_f32`, `FixAcc` and `fp.mx_dot_exact`.

An exact number is `(-1)^neg * mant * 2^exp2` with a big integer `mant`; its Fraction is rounded by `fporacle.convert` (the formats of the oracle are sorted
lists of exact values) or, for single precision (whose list is too long), by `f32_round_mode` below, written from IEEE 754: the quantum of the binade, the
integer part, the remainder as a Fraction and the decision of the mode on it.  Nothing here reads the library.

The cases are made by a fixed number of draws of the generator `fporacle.Lcg` (the same as the Siqod test's `Rng`): the exponent of the leading bit is
drawn in the range of the format (a few binades below the least subnormal to a few above the largest value, now and then far outside), the significand has
1 to 150 bits, and the kind of the case puts the value at a rounding boundary: a tie (the discarded part is exactly half a quantum), a tie plus or minus
one unit of the last place of the significand, an exact grid value, or a random one.
"""
from fractions import Fraction

import fporacle as o
import fpmx

MASK32 = 0xFFFFFFFF
CASES = 1000
PAIR_FRAC = 70
PAIR_WIDTH = 192


class Params:
    """The range of a format: bias, mantissa bits, the exponent of the largest finite value."""
    def __init__(self, bias, m, emax):
        self.bias, self.m, self.emax = bias, m, emax


def params_of(fmt):
    return Params(fmt.bias, fmt.m, o.floor_log2(fmt.grid[fmt.maxc]))


F32P = Params(127, 23, 127)


def make_case(rng, p):
    """(neg, mant, exp2) of one case, 9 draws."""
    d_kind, d_len, d_e2, d_sign = rng.draw(), rng.draw(), rng.draw(), rng.draw()
    words = [rng.draw() for _ in range(5)]
    kind = d_kind % 16
    L = 1 + d_len % 150
    emin = 1 - p.bias
    lo = emin - p.m - 4
    hi = p.emax + 3
    e2 = lo + d_e2 % (hi - lo + 1)
    if kind == 14:
        e2 = (d_e2 % 6001) - 3000
    if kind == 15:
        L = 1
    big = 0
    for w in words:
        big = (big << 32) | w
    mant = (big & ((1 << L) - 1)) | (1 << (L - 1))
    exp2 = e2 - (L - 1)
    q = max(e2, emin) - p.m          # the exponent of the quantum
    k = q - exp2                     # the number of bits of mant below the quantum
    if k >= 1 and L > k:
        if 6 <= kind <= 12:
            mant = ((mant >> k) << k) | (1 << (k - 1))      # a tie
            if 9 <= kind <= 10:
                mant += 1
            elif 11 <= kind <= 12:
                mant -= 1
        elif kind == 13:
            mant = (mant >> k) << k                          # a grid value
    return bool(d_sign >> 31), mant, exp2


def exact_value(neg, mant, exp2):
    v = Fraction(mant) * Fraction(2) ** exp2
    return -v if neg else v


def f32_round_mode(x, rm, sat, rand):
    """The bits of the single that the mode `rm` (0 to 4 as `fporacle.RM`) makes of the non-zero Fraction x; `sat`: overflow gives the largest."""
    neg = x < 0
    m = abs(x)
    e = max(o.floor_log2(m), -126)
    q = Fraction(2) ** (e - 23)
    t = m / q
    n = t.numerator // t.denominator
    r = t - n
    up = False
    if r != 0:
        if rm == 0:
            up = r > Fraction(1, 2) or (r == Fraction(1, 2) and n % 2 == 1)
        elif rm == 2:
            up = not neg
        elif rm == 3:
            up = neg
        elif rm == 4:
            f = (r.numerator * (1 << 32)) // r.denominator
            up = f + (rand & MASK32) >= (1 << 32)
    if up:
        n += 1
    val = n * q
    sgn = 0x80000000 if neg else 0
    maxbits = 0x7F7FFFFF
    if val >= Fraction(2) ** 128:
        if sat:
            return sgn | maxbits
        inf = 0x7F800000
        if rm == 1:
            return sgn | maxbits
        if rm == 2:
            return sgn | (maxbits if neg else inf)
        if rm == 3:
            return sgn | (inf if neg else maxbits)
        return sgn | inf
    if val == 0:
        return sgn                    # underflow keeps the sign
    return o.f32_bits(-val if neg else val)


def f32_confs():
    out = []
    for otag, sat in (('nat', False), ('sat', True)):
        for rtag, rm in (('rne', 0), ('rz', 1), ('ru', 2), ('rd', 3)):
            out.append(('%s-%s' % (rtag, otag), rm, sat, None))
        out.append(('srH-%s' % otag, 4, sat, 'hash'))
    return out


def exact_lines():
    lines = []
    for fmt in o.FORMATS:
        p = params_of(fmt)
        rng = o.Lcg(0xE4AC7 + fmt.width * 131 + fmt.m)
        cases = [make_case(rng, p) for _ in range(CASES)]
        for tag, rm, sat, v10, rk in o.configs(fmt):
            d = o.Digest()
            for i, (neg, mant, exp2) in enumerate(cases):
                d.add(o.convert(fmt, exact_value(neg, mant, exp2), rm, sat, o.rand_of(rk, i), v10))
            lines.append('exact %s %s %s' % (fmt.name, tag, d.text()))
    rng = o.Lcg(0xE4AC7 + 32)
    cases = [make_case(rng, F32P) for _ in range(CASES)]
    for tag, rm, sat, rk in f32_confs():
        d = o.Digest()
        for i, (neg, mant, exp2) in enumerate(cases):
            d.add(f32_round_mode(exact_value(neg, mant, exp2), rm, sat, o.rand_of(rk, i)))
        lines.append('exact f32 %s %s' % (tag, d.text()))
    return lines


def block_dot_exact(fa, sa, ca, fb, sb, cb):
    """The exact dot product of two quantized blocks as a Fraction, or None when a scale is the NaN."""
    if sa == 255 or sb == 255:
        return None
    acc = Fraction(0)
    for x, y in zip(ca, cb):
        acc += fpmx.elem_value(fa, x) * fpmx.elem_value(fb, y)
    return acc * Fraction(2) ** (sa + sb - 254)


def exactdot_lines():
    lines = []
    confs = f32_confs()
    for ename, fmt in fpmx.ELEMS:
        rng = o.Lcg(0xD07 + fmt.width * 17)
        blocks = [fpmx.gen_block(rng) for _ in range(101)]
        quant = [fpmx.quantize(fmt, b, 0, False, False, 0) for b in blocks]
        exact = [block_dot_exact(fmt, quant[j][0], quant[j][1], fmt, quant[j + 1][0], quant[j + 1][1]) for j in range(100)]
        for tag, rm, sat, rk in confs:
            d = o.Digest()
            for j, x in enumerate(exact):
                if x is None:
                    d.add(fpmx.NAN_BITS)
                elif x == 0:
                    d.add(0)
                else:
                    d.add(f32_round_mode(x, rm, sat, o.rand_of(rk, j)))
            lines.append('exactdot %s %s %s' % (ename, tag, d.text()))
    # one long dot of 8 blocks (K = 256) per element format: the width of `exact_for` for the whole list
    for ename, fmt in fpmx.ELEMS:
        rng = o.Lcg(0xD08 + fmt.width * 19)
        d = o.Digest()
        for _ in range(20):
            x = Fraction(0)
            nan = False
            for _b in range(8):
                a = fpmx.quantize(fmt, fpmx.gen_block(rng), 0, False, False, 0)
                b = fpmx.quantize(fmt, fpmx.gen_block(rng), 0, False, False, 0)
                t = block_dot_exact(fmt, a[0], a[1], fmt, b[0], b[1])
                if t is None:
                    nan = True
                else:
                    x += t
            d.add(fpmx.NAN_BITS if nan else (0 if x == 0 else f32_round_mode(x, 0, False, 0)))
        lines.append('exactdot %s long %s' % (ename, d.text()))
    # every pair of codes of each narrow format, the product times 2^s with s from -30 to 30, rounded to nearest even
    for ename, fmt in fpmx.ELEMS:
        n = fmt.ncodes
        ops = [fmt.classify(c) for c in range(n)]
        d = o.Digest()
        for i in range(n * n):
            x, y = ops[i // n], ops[i % n]
            if x[0] != 'fin' or y[0] != 'fin':
                d.add(fpmx.NAN_BITS)
                continue
            v = x[1] * y[1] * Fraction(2) ** ((i % 61) - 30)
            d.add(0 if v == 0 else f32_round_mode(v, 0, False, 0))
        lines.append('exactpair %s %s' % (ename, d.text()))
    return lines


if __name__ == '__main__':
    print('\n'.join(exact_lines() + exactdot_lines()))
