"""Exact IEEE-754 binary32 reference, stdlib only (fractions, math, struct); independent of the Siqod code.

Round to nearest even, gradual underflow, overflow to infinity, every NaN is the canonical 0x7fc00000 (what `F32.bits` gives).
Operations take and give bit patterns.
"""
from fractions import Fraction
import math, struct

NAN = 0x7FC00000
INF = 0x7F800000


def classify(b):
    s = b >> 31
    e = (b >> 23) & 255
    f = b & 0x7FFFFF
    if e == 255:
        return ('nan', s, None) if f else ('inf', s, None)
    if e == 0:
        return ('zero', s, Fraction(0)) if f == 0 else ('fin', s, Fraction(f, 1 << 149) * (-1 if s else 1))
    return ('fin', s, Fraction((f | 0x800000) * (1 << e), 1 << 150) * (-1 if s else 1))


def value(b):
    k, s, v = classify(b)
    return v


def round_frac(x):
    """The bits of the binary32 nearest to the nonzero rational x (ties to even)."""
    s = 1 if x < 0 else 0
    a = -x if x < 0 else x
    # exponent e: 2^e <= a < 2^(e+1)
    n, d = a.numerator, a.denominator
    e = n.bit_length() - d.bit_length()
    if Fraction(2) ** e > a:
        e -= 1
    elif Fraction(2) ** (e + 1) <= a:
        e += 1
    qe = max(e, -126) - 23          # the quantum is 2^qe
    q = a / (Fraction(2) ** qe)
    fl = q.numerator // q.denominator
    r = q - fl
    if r > Fraction(1, 2) or (r == Fraction(1, 2) and (fl & 1)):
        fl += 1
    # fl is the integer significand over the quantum 2^qe
    if fl == 0:
        return s << 31
    if qe == -149:                    # subnormal range (or the carry into the smallest normal)
        bits = fl                       # fl <= 2^23: 2^23 is exactly the smallest normal
    else:
        if fl == 1 << 24:
            fl >>= 1
            qe += 1
        bits = ((qe + 23 + 127) << 23) | (fl - (1 << 23))
    if bits >= INF:
        bits = INF
    return (s << 31) | bits


def zero_with(s):
    return s << 31


def add(a, b):
    ka, sa, va = classify(a)
    kb, sb, vb = classify(b)
    if ka == 'nan' or kb == 'nan':
        return NAN
    if ka == 'inf' and kb == 'inf':
        return a if sa == sb else NAN
    if ka == 'inf':
        return a
    if kb == 'inf':
        return b
    if ka == 'zero' and kb == 'zero':
        return zero_with(sa & sb)
    t = va + vb
    if t == 0:
        return 0
    return round_frac(t)


def sub(a, b):
    # a - b is a + (-b); the sign of a NaN is not observable (canonical)
    return add(a, b ^ 0x80000000)


def mul(a, b):
    ka, sa, va = classify(a)
    kb, sb, vb = classify(b)
    s = sa ^ sb
    if ka == 'nan' or kb == 'nan':
        return NAN
    if ka == 'inf' or kb == 'inf':
        if ka == 'zero' or kb == 'zero':
            return NAN
        return (s << 31) | INF
    if ka == 'zero' or kb == 'zero':
        return s << 31
    return round_frac(va * vb)


def div(a, b):
    ka, sa, va = classify(a)
    kb, sb, vb = classify(b)
    s = sa ^ sb
    if ka == 'nan' or kb == 'nan':
        return NAN
    if ka == 'inf':
        return NAN if kb == 'inf' else (s << 31) | INF
    if kb == 'inf':
        return s << 31
    if kb == 'zero':
        return NAN if ka == 'zero' else (s << 31) | INF
    if ka == 'zero':
        return s << 31
    return round_frac(va / vb)


def sqrt(a):
    k, s, v = classify(a)
    if k == 'nan':
        return NAN
    if k == 'zero':
        return a
    if s:
        return NAN
    if k == 'inf':
        return a
    # correctly rounded: find the quantum, take n = floor(sqrt(v)/q), decide with an exact comparison
    n, d = v.numerator, v.denominator
    e = (n.bit_length() - d.bit_length()) // 2     # rough exponent of the root
    # fix e so that 2^e <= sqrt(v) < 2^(e+1)
    while Fraction(2) ** (2 * e) > v:
        e -= 1
    while Fraction(2) ** (2 * (e + 1)) <= v:
        e += 1
    qe = max(e, -126) - 23
    q2 = Fraction(2) ** (2 * qe)
    y = v / q2
    fl = math.isqrt(y.numerator // y.denominator)      # floor(sqrt(y))
    # compare v with ((2 fl + 1) q / 2)^2: sqrt(v)/q vs fl + 1/2
    if v > Fraction((2 * fl + 1) ** 2, 4) * q2 or (v == Fraction((2 * fl + 1) ** 2, 4) * q2 and (fl & 1)):
        fl += 1
    if fl == 1 << 24:
        fl >>= 1
        qe += 1
    if qe == -149:
        return fl
    return ((qe + 23 + 127) << 23) | (fl - (1 << 23))


def isnan(b):
    return (b & 0x7FFFFFFF) > 0x7F800000


def lt(a, b):
    if isnan(a) or isnan(b):
        return 0
    va, vb = float_of(a), float_of(b)
    return 1 if va < vb else 0


def le(a, b):
    if isnan(a) or isnan(b):
        return 0
    return 1 if float_of(a) <= float_of(b) else 0


def eq(a, b):
    if isnan(a) or isnan(b):
        return 0
    return 1 if float_of(a) == float_of(b) else 0


def float_of(b):
    return struct.unpack('<f', struct.pack('<I', b & 0xFFFFFFFF))[0]


def bits_of_double_round(x):
    """binary32 bits of a double (struct rounds to nearest even; used only to cross-check the exact reference)."""
    try:
        return struct.unpack('<I', struct.pack('<f', x))[0]
    except OverflowError:
        return INF if x > 0 else INF | 0x80000000


def from_int(n):
    """Int64 (signed python int) to binary32."""
    if n == 0:
        return 0
    return round_frac(Fraction(n))


def to_int(b):
    """trunc to an integer: (value, ok) ok False for NaN / infinity / out of the 64-bit signed range."""
    k, s, v = classify(b)
    if k in ('nan', 'inf'):
        return 0, False
    t = int(v)          # truncates toward zero for Fraction
    if t < -(1 << 63) or t >= (1 << 63):
        return 0, False
    return t, True


if __name__ == '__main__':
    # self-check against struct for + - * / (the double operation rounded once to single is the single operation)
    import random
    rnd = random.Random(7)
    def rb():
        k = rnd.randrange(4)
        if k == 0:
            return rnd.getrandbits(32)
        if k == 1:
            return (rnd.getrandbits(1) << 31) | ((100 + rnd.randrange(60)) << 23) | rnd.getrandbits(23)
        if k == 2:
            return (rnd.getrandbits(1) << 31) | (rnd.randrange(3) << 23) | rnd.getrandbits(23)
        return (rnd.getrandbits(1) << 31) | ((rnd.randrange(250, 255)) << 23) | rnd.getrandbits(23)
    bad = 0
    for i in range(200000):
        a, b = rb(), rb()
        fa, fb = float_of(a), float_of(b)
        if isnan(a) or isnan(b):
            continue
        for name, f, g in (('add', add, lambda x, y: x + y), ('sub', sub, lambda x, y: x - y), ('mul', mul, lambda x, y: x * y), ('div', div, None)):
            if name == 'div':
                if fb == 0:
                    continue
                if math.isinf(fa) or math.isinf(fb):
                    continue
                dv = fa / fb
            else:
                if math.isinf(fa) or math.isinf(fb):
                    continue
                dv = g(fa, fb)
            if dv != dv:
                exp = NAN
            else:
                exp = bits_of_double_round(dv)
                if dv == 0:
                    exp = bits_of_double_round(dv)
            got = f(a, b)
            if got != exp and not (isnan(got) and isnan(exp)):
                bad += 1
                if bad < 10:
                    print(name, hex(a), hex(b), hex(got), hex(exp))
    for i in range(100000):
        a = rb() & 0x7FFFFFFF
        fa = float_of(a)
        if isnan(a) or math.isinf(fa):
            continue
        exp = bits_of_double_round(math.sqrt(fa))
        if sqrt(a) != exp:
            bad += 1
            if bad < 20:
                print('sqrt', hex(a), hex(sqrt(a)), hex(exp))
    for i in range(100000):
        n = rnd.getrandbits(rnd.randrange(1, 64)) * rnd.choice((1, -1))
        # numpy-free check: via exact double only when n fits a double exactly; use struct on Python float(n) which rounds correctly to double,
        # then to single: double rounding is NOT innocuous here, so compare only when |n| < 2^53
        if abs(n) < (1 << 53):
            exp = bits_of_double_round(float(n))
            if from_int(n) != exp:
                bad += 1
                if bad < 30:
                    print('i2f', n, hex(from_int(n)), hex(exp))
    print('reference self-check bad =', bad)
