"""An independent oracle for the low-precision formats of `std.fp` (8.2): plain integers and `fractions.Fraction`, no numpy.

It is written from the formulas of the specifications (sign, exponent bias, mantissa, subnormals, special codes), not from the library:
every format is a SORTED LIST of the exact values of its codes, and a conversion finds the two neighbours of a number in that list by
bisection and picks one by the rounding mode (an exact comparison of Fractions).  The library rounds with shifts and masks on the
bits of a double, so a mistake in one is not repeated in the other.

The extended grid: the codes continue past the largest finite one by the same formula (unbounded exponent), which is what the OFP8
and MX texts mean by "rounded to the destination precision with an unbounded exponent".  A code's index is the code itself, so the
parity of the index is the parity of the mantissa's last bit (ties to even).
"""
from fractions import Fraction
from bisect import bisect_right

MASK32 = 0xFFFFFFFF


class Fmt:
    def __init__(self, name, e, m, bias, kind):
        self.name, self.e, self.m, self.bias, self.kind = name, e, m, bias, kind
        self.width = 1 + e + m
        self.ncodes = 1 << self.width
        # kind: 'ieee' (infinity and NaNs on the all-ones exponent), 'e4m3' (one NaN code per sign, no infinity), 'fin' (neither)
        top = (1 << e) - 1
        if kind == 'ieee':
            self.maxc = ((top - 1) << m) | ((1 << m) - 1)
            self.infc = top << m
            self.nanc = (top << m) | (1 << (m - 1))   # the quiet NaN: top mantissa bit set (as an F32 quiet NaN truncated)
        elif kind == 'e4m3':
            self.maxc = (1 << (e + m)) - 2
            self.infc = None
            self.nanc = (1 << (e + m)) - 1
        else:
            self.maxc = (1 << (e + m)) - 1
            self.infc = None
            self.nanc = None
        # the exact values of the magnitude codes, extended by four binades beyond the largest finite one
        ext = self.maxc + (4 << m) + 1
        self.grid = [self.formula(c) for c in range(ext)]

    def formula(self, mag):
        """The value of the magnitude code `mag` by the specification's formula (no special codes)."""
        E = mag >> self.m
        M = mag & ((1 << self.m) - 1)
        if E == 0:
            return Fraction(M, 1 << self.m) * Fraction(2) ** (1 - self.bias)
        return (1 + Fraction(M, 1 << self.m)) * Fraction(2) ** (E - self.bias)

    def classify(self, code):
        """('nan',) | ('inf', neg) | ('fin', value Fraction, neg)."""
        neg = (code >> (self.e + self.m)) & 1
        mag = code & ((1 << (self.e + self.m)) - 1)
        E = mag >> self.m
        M = mag & ((1 << self.m) - 1)
        top = (1 << self.e) - 1
        if self.kind == 'ieee' and E == top:
            return ('inf', neg) if M == 0 else ('nan',)
        if self.kind == 'e4m3' and E == top and M == (1 << self.m) - 1:
            return ('nan',)
        v = self.grid[mag]
        return ('fin', -v if neg else v, neg)

    def finite_mags(self):
        return self.grid[:self.maxc + 1]


FP16 = Fmt('fp16', 5, 10, 15, 'ieee')
BF16 = Fmt('bf16', 8, 7, 127, 'ieee')
E5M2 = Fmt('e5m2', 5, 2, 15, 'ieee')
E4M3 = Fmt('e4m3', 4, 3, 7, 'e4m3')
E3M2 = Fmt('e3m2', 3, 2, 3, 'fin')
E2M3 = Fmt('e2m3', 2, 3, 1, 'fin')
E2M1 = Fmt('e2m1', 2, 1, 1, 'fin')
FORMATS = [FP16, BF16, E4M3, E5M2, E2M3, E3M2, E2M1]
BY_NAME = {f.name: f for f in FORMATS}


# ---------------------------------------------------------------- the single-precision helper (the exact value of an F32 operation)

def floor_log2(x):
    """floor(log2 x) for a positive Fraction."""
    n, d = x.numerator, x.denominator
    e = n.bit_length() - d.bit_length()
    # 2^e <= x < 2^(e+1) or off by one
    if Fraction(2) ** e > x:
        e -= 1
    elif Fraction(2) ** (e + 1) <= x:
        e += 1
    return e


def round_half_even(q):
    """The nearest integer to the Fraction q, ties to even."""
    n = q.numerator // q.denominator
    r = q - n
    if r > Fraction(1, 2) or (r == Fraction(1, 2) and n % 2 == 1):
        n += 1
    return n


def f32_round(x):
    """The single nearest to the exact Fraction x (ties to even): a Fraction, or 'inf' / '-inf' beyond the range."""
    if x == 0:
        return Fraction(0)
    s = -1 if x < 0 else 1
    m = abs(x)
    e = max(floor_log2(m), -126)
    q = Fraction(2) ** (e - 23)
    r = round_half_even(m / q) * q
    if r >= Fraction(2) ** 128:
        return 'inf' if s > 0 else '-inf'
    return s * r


def f32_bits(v, neg_zero=False):
    """The bits of the single whose value is the Fraction `v` (exactly representable), 'inf', '-inf' or 'nan'."""
    if v == 'inf':
        return 0x7F800000
    if v == '-inf':
        return 0xFF800000
    if v == 'nan':
        return 0x7FC00000
    sign = 0
    if v < 0 or (v == 0 and neg_zero):
        sign = 0x80000000
    m = abs(v)
    if m == 0:
        return sign
    e = floor_log2(m)
    if e < -126:
        mant = m / Fraction(2) ** (-149)
        assert mant.denominator == 1
        return sign | int(mant)
    mant = (m / Fraction(2) ** e - 1) * (1 << 23)
    assert mant.denominator == 1 and e <= 127, (v,)
    return sign | ((e + 127) << 23) | int(mant)


def f32_value(bits):
    """The exact value of the single with the bits `bits`: a Fraction, or 'inf', '-inf', 'nan'."""
    s = -1 if bits >> 31 else 1
    E = (bits >> 23) & 255
    M = bits & 0x7FFFFF
    if E == 255:
        return 'nan' if M else ('inf' if s > 0 else '-inf')
    if E == 0:
        return s * Fraction(M, 1 << 23) * Fraction(2) ** (-126)
    return s * (1 + Fraction(M, 1 << 23)) * Fraction(2) ** (E - 127)


def f32_op(op, a, b):
    """The single result of a + b, a * b or a / b for finite F32 Fractions (inf and NaN are not needed by the callers)."""
    if op == '+':
        return f32_round(a + b)
    if op == '*':
        return f32_round(a * b)
    if op == '/':
        return f32_round(a / b)
    raise ValueError(op)


# ---------------------------------------------------------------- conversion to a format

RM = {'rne': 0, 'rz': 1, 'ru': 2, 'rd': 3, 'sr': 4}


def pick(grid, lo, m, rm, neg, rand):
    """The index of the grid value that the mode picks for the magnitude m between grid[lo] and grid[lo + 1] (not equal to grid[lo])."""
    glo, ghi = grid[lo], grid[lo + 1]
    if rm == 0:
        twice = 2 * (m - glo)
        gap = ghi - glo
        if twice > gap:
            return lo + 1
        if twice < gap:
            return lo
        return lo if lo % 2 == 0 else lo + 1
    if rm == 1:
        return lo
    if rm == 2:
        return lo if neg else lo + 1
    if rm == 3:
        return lo + 1 if neg else lo
    f = ((m - glo) * (1 << 32)) // (ghi - glo)   # floor(fraction * 2^32), as a Fraction floor-division gives an int
    f = int(f)
    return lo + 1 if f + (rand & MASK32) >= (1 << 32) else lo


def round_index(fmt, m, rm, neg, rand):
    """The extended-grid index that magnitude m rounds to (m > 0): None beyond the extended grid (an overflow whatever the mode)."""
    g = fmt.grid
    i = bisect_right(g, m) - 1
    if i >= len(g) - 1:
        return None
    if g[i] == m:
        return i
    return pick(g, i, m, rm, neg, rand)


def convert(fmt, x, rm, sat, rand=0, v10=False):
    """The code of the value `x` in `fmt`.  x: a Fraction, 'nan', 'inf' or '-inf', or ('-0',) for minus zero.  rm: 0..4 (`RM`).
    sat: overflow saturates.  v10: the literal two-step order of OFP8 1.0 and MX 1.0."""
    width = fmt.e + fmt.m
    if x == 'nan':
        return fmt.nanc if fmt.nanc is not None else 0
    if x in ('inf', '-inf'):
        sgn = (1 << width) if x == '-inf' else 0
        if sat or fmt.kind == 'fin':
            return sgn | fmt.maxc
        return sgn | (fmt.infc if fmt.infc is not None else fmt.nanc)
    if x == ('-0',):
        return 1 << width
    neg = x < 0
    sgn = (1 << width) if neg else 0
    if x == 0:
        return sgn
    m = abs(x)
    g = fmt.grid
    minnormal = g[1 << fmt.m]
    if v10 and m < minnormal:
        # first rounding: to the mantissa width, exponent unbounded
        q = Fraction(2) ** (floor_log2(m) - fmt.m)
        n = m / q
        n0 = n.numerator // n.denominator
        r1 = quant_pick(n0, n, rm, neg, rand) * q
        if r1 < g[1]:
            return sgn
        i = round_index(fmt, r1, rm, neg, rand)
        return sgn | i
    i = round_index(fmt, m, rm, neg, rand)
    if i is not None and i <= fmt.maxc:
        return sgn | i
    # overflow: the rounded value exceeds the largest finite one
    if sat or fmt.kind == 'fin':
        return sgn | fmt.maxc
    ovf = fmt.infc if fmt.infc is not None else fmt.nanc
    if rm == 1:
        r = fmt.maxc
    elif rm == 2:
        r = fmt.maxc if neg else ovf
    elif rm == 3:
        r = ovf if neg else fmt.maxc
    else:
        r = ovf
    return sgn | r


def quant_pick(n0, n, rm, neg, rand):
    """Round the non-negative Fraction n (n0 = its floor) to an integer by the mode (the first rounding of the 1.0 reading)."""
    r = n - n0
    if r == 0:
        return n0
    if rm == 0:
        if r > Fraction(1, 2) or (r == Fraction(1, 2) and n0 % 2 == 1):
            return n0 + 1
        return n0
    if rm == 1:
        return n0
    if rm == 2:
        return n0 if neg else n0 + 1
    if rm == 3:
        return n0 + 1 if neg else n0
    f = int(r * (1 << 32) // 1)
    return n0 + 1 if f + (rand & MASK32) >= (1 << 32) else n0


# ---------------------------------------------------------------- E8M0

def e8_value(code):
    return 'nan' if code == 255 else Fraction(2) ** (code - 127)


def e8_convert(x, rm, sat, rand=0):
    """The scale code nearest to x by the mode: powers of two, ties of the nearest mode to the even code; below 2^-127 the code 0,
    above 2^127 the code 254 (saturating) or 255; zero is 0; a negative number and NaN are 255."""
    if x == 'nan':
        return 255
    if x == 'inf':
        return 254 if sat else 255
    if x == '-inf':
        return 255
    if x == ('-0',) or x == 0:
        return 0
    if x < 0:
        return 255
    grid = [Fraction(2) ** (c - 127) for c in range(0, 256 + 8)]   # codes 0..263 (the codes past 254 are virtual)
    if x < grid[0]:
        return 0
    i = bisect_right(grid, x) - 1
    if grid[i] != x:
        i = pick(grid, i, x, rm, False, rand)
    if i > 254:
        return 254 if sat else 255
    return i


# ---------------------------------------------------------------- the structured and random inputs (the same lists as the Siqod test)

def nextup32(bits):
    return bits + 1


def nextdown32(bits):
    return bits - 1


F32MAX = 0x7F7FFFFF


def structured_inputs(fmt):
    """The F32 bit patterns of the structured inputs of `fmt`, in the order the Siqod test builds them."""
    mags = fmt.finite_mags()
    n = len(mags) - 1
    big = fmt.width >= 16
    out = []
    for sign in (0, 0x80000000):
        def add(v):
            """v: a Fraction >= 0 that is exactly an F32."""
            if v > f32_value(F32MAX):
                return
            out.append(sign | f32_bits(v))
        for i in range(n + 1):
            add(mags[i])
        for i in range(n):
            if big and i % 7 != 0:
                continue
            mid = (mags[i] + mags[i + 1]) / 2
            b = f32_bits(mid)
            add(mid)
            out.append(sign | nextup32(b))
            out.append(sign | nextdown32(b))
        M = mags[n]
        h = (mags[n] - mags[n - 1]) / 2
        t = M + h
        b = f32_bits(t) if t <= f32_value(F32MAX) else None
        add(t)
        if b is not None:
            out.append(sign | nextup32(b))
            out.append(sign | nextdown32(b))
        add(M + 2 * h)
        add(2 * M)
        add(4 * M)
        out.append(sign | F32MAX)
        out.append(sign | 0x00800000)    # the smallest normal single
        out.append(sign | 1)             # the smallest subnormal single
        out.append(sign | 0x00400000)    # a subnormal single
        add(mags[1] / 4)
        add(Fraction(1))
    out.append(0x7FC00000)
    out.append(0x7F800000)
    out.append(0xFF800000)
    return out


class Lcg:
    """x' = a*x + c mod 2^64 (Knuth's MMIX constants); `draw()` gives the high 32 bits."""
    A = 6364136223846793005
    C = 1442695040888963407

    def __init__(self, seed):
        self.x = seed & ((1 << 64) - 1)

    def draw(self):
        self.x = (self.x * self.A + self.C) & ((1 << 64) - 1)
        return self.x >> 32


def random_f32(fmt, rng, i):
    """The i-th random F32 pattern for `fmt`: even i uniform over all 32-bit patterns, odd i with the exponent near the format's range."""
    d = rng.draw()
    if i % 2 == 0:
        return d
    d2 = rng.draw()
    lo = max(1, 127 + (1 - fmt.bias) - fmt.m - 3)
    hi = min(254, 127 + ((fmt.maxc >> fmt.m) - fmt.bias) + 3)
    e = lo + d % (hi - lo + 1)
    return ((d2 >> 31) << 31) | (e << 23) | (d2 & 0x7FFFFF)


def sr_word(i):
    return (i * 2654435761 + 0x9E3779B9) & MASK32


def configs(fmt):
    """The conversion configurations of the test: (tag, rm, sat, v10, rand-kind) in the order of the Siqod test."""
    out = []
    specs = [('', False)] if fmt.width >= 16 else [('', False), ('v10-', True)]
    for stag, v10 in specs:
        for otag, sat in (('nat', False), ('sat', True)):
            for rtag, rm in (('rne', 0), ('rz', 1), ('ru', 2), ('rd', 3)):
                out.append(('%s%s-%s' % (stag, rtag, otag), rm, sat, v10, None))
            out.append(('%ssr0-%s' % (stag, otag), 4, sat, v10, 'zero'))
            out.append(('%ssrF-%s' % (stag, otag), 4, sat, v10, 'ones'))
            out.append(('%ssrH-%s' % (stag, otag), 4, sat, v10, 'hash'))
    return out


def rand_of(kind, i):
    if kind == 'zero':
        return 0
    if kind == 'ones':
        return MASK32
    if kind == 'hash':
        return sr_word(i)
    return 0


def bits_to_input(b):
    v = f32_value(b)
    if v == 0 and (b >> 31):
        return ('-0',)
    return v


class Digest:
    """Two rolling hashes of a sequence of small integers (the same in the Siqod test)."""
    def __init__(self):
        self.h1 = 0
        self.h2 = 0
        self.n = 0

    def add(self, v):
        self.h1 = (self.h1 * 1000003 + v + 1) % 2147483647
        self.h2 = (self.h2 * 998244353 + v + 7) % 2147483629
        self.n += 1

    def text(self):
        return '%d %d %d' % (self.n, self.h1, self.h2)


def bits_to_input_special(b):
    """An F32 bit pattern as the input of `convert`: a Fraction, 'nan', 'inf', '-inf' or ('-0',)."""
    v = f32_value(b)
    if isinstance(v, Fraction) and v == 0 and (b >> 31):
        return ('-0',)
    return v
