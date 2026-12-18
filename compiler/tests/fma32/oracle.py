"""The oracle of `tests/lib/fma32.sq` and `tests/fma.rs`: the fused multiply-add of single floats computed with exact
rationals (no float arithmetic anywhere), over the same generated inputs as the Siqod program. Prints the running
digest after every 100000 inputs (`python oracle.py 1000000` gives the ten lines of `expected_fma32.txt`)."""
from fractions import Fraction
import sys

M64 = (1 << 64) - 1


class Rng:
    def __init__(self, s):
        self.s = s

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        sg = self.s - (1 << 64) if self.s >> 63 else self.s
        return (sg >> 11) & 9007199254740991


def is_nan(b):
    return (b & 0x7F800000) == 0x7F800000 and (b & 0x7FFFFF) != 0


def is_inf(b):
    return (b & 0x7FFFFFFF) == 0x7F800000


def is_zero(b):
    return (b & 0x7FFFFFFF) == 0


def value(b):
    s = -1 if b >> 31 else 1
    e = (b >> 23) & 255
    m = b & 0x7FFFFF
    if e == 0:
        return s * Fraction(m, 1 << 149)
    return s * Fraction((m | 0x800000) << e, 1 << 150)


def round_bits(fr):
    """A non-zero Fraction rounded to the nearest single (ties to even), as bits."""
    sign = 0x80000000 if fr < 0 else 0
    a = abs(fr)
    e = a.numerator.bit_length() - a.denominator.bit_length()
    if Fraction(2) ** e > a:
        e -= 1
    if Fraction(2) ** (e + 1) <= a:
        e += 1
    e = max(e, -126)
    q = a / Fraction(2) ** (e - 23)
    n = q.numerator // q.denominator
    rem = q - n
    if rem > Fraction(1, 2) or (rem == Fraction(1, 2) and n & 1):
        n += 1
    if n == 1 << 24:
        n >>= 1
        e += 1
    if e > 127:
        return sign | 0x7F800000
    if n < (1 << 23):
        return sign | n
    return sign | ((e + 127) << 23) | (n & 0x7FFFFF)


def fma_bits(a, b, c):
    if is_nan(a) or is_nan(b) or is_nan(c):
        return 0x7FC00000
    sa, sb = a >> 31, b >> 31
    if is_inf(a) or is_inf(b):
        if is_zero(a) or is_zero(b):
            return 0x7FC00000
        ps = sa ^ sb
        if is_inf(c) and (c >> 31) != ps:
            return 0x7FC00000
        return (ps << 31) | 0x7F800000
    if is_inf(c):
        return c
    p = value(a) * value(b)
    v = p + value(c)
    if v == 0:
        if p == 0 and value(c) == 0:
            return 0x80000000 if (sa ^ sb) and (c >> 31) else 0
        return 0
    return round_bits(v)


def rnd(r):
    k = r.next() % 16
    sign = (r.next() % 2) << 31
    m = r.next() % 8388608
    if k == 0:
        return sign
    if k == 1:
        return sign | 2139095040
    if k == 2:
        return 2143289344
    if k == 3:
        return sign | m
    if k == 4:
        return sign | 2139095039
    if k < 7:
        e = 1 + r.next() % 254
        return sign | (e << 23) | m
    e = 100 + r.next() % 55
    return sign | (e << 23) | m


def mul_bits(a, b):
    """The product rounded to a single (used to make `c` cancel it)."""
    if is_nan(a) or is_nan(b):
        return 0x7FC00000
    if is_inf(a) or is_inf(b):
        if is_zero(a) or is_zero(b):
            return 0x7FC00000
        return (((a >> 31) ^ (b >> 31)) << 31) | 0x7F800000
    p = value(a) * value(b)
    if p == 0:
        return ((a >> 31) ^ (b >> 31)) << 31
    return round_bits(p)


def triple(r):
    a = rnd(r)
    b = rnd(r)
    c = rnd(r)
    if r.next() % 3 == 0:
        p = mul_bits(a, b)
        if (p & 0x7F800000) != 0 and (p & 0x7F800000) != 0x7F800000:
            d = r.next() % 7 - 3
            c = ((p ^ 0x80000000) + d) & 0xFFFFFFFF
    return a, b, c


def digests(n):
    r = Rng(7)
    h = 0
    out = []
    for i in range(1, n + 1):
        a, b, c = triple(r)
        h = (h * 1099511628211 + fma_bits(a, b, c)) & M64
        if i % 100000 == 0:
            out.append(h - (1 << 64) if h >> 63 else h)
    return out


if __name__ == "__main__":
    for d in digests(int(sys.argv[1]) if len(sys.argv) > 1 else 1000000):
        print(d)
