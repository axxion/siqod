#!/usr/bin/env python3
"""Independent check of `std.rational` (compiler/tests/rational). Writes the lines `src/main.sq` prints, computed with Python's
`fractions.Fraction` (its arithmetic, `floor`, `ceil`, `round` (ties to even), `limit_denominator`, `float()` (correctly rounded)
and the exact `Fraction(float)`), from the same generator (a 64-bit linear congruential generator, the top 31 bits). A long number is
shown as the first ten hexadecimal digits of its SHA-256. `python tools/golden_rational.py [cases|floats|ties|parse|edges]` prints
the lines (no argument: all of them); `expected.txt` is its output and the test compares the interpreter, native code and wasm
with it. No third-party package is needed."""
import hashlib, struct, sys
from fractions import Fraction

if hasattr(sys, "set_int_max_str_digits"):
    sys.set_int_max_str_digits(0)

M64 = (1 << 64) - 1
HEXD = "0123456789abcdef"
MODES = ["Down", "Up", "Floor", "Ceiling", "HalfUp", "HalfDown", "HalfEven"]
MAXDENS = [1, 2, 3, 10, 100, 1000, 10**6, 10**20]
CASES = 2400


class Rng:
    def __init__(self, s):
        self.s = s & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return (self.s >> 33) & 0x7FFFFFFF


def digest(text):
    return text if len(text) <= 24 else hashlib.sha256(text.encode()).hexdigest()[:10]


def hexrun(r, n):
    return "".join(HEXD[r.next() % 16] for _ in range(n))


def gen(r, maxhex):
    kind = r.next() % 10
    x = 0
    if kind == 1:
        x = r.next() % 300
    elif kind == 6:
        n = 1 + r.next() % maxhex
        x = int("f" * n, 16)
    elif kind == 7:
        n = r.next() % maxhex
        x = int("1" + "0" * n, 16)
    elif kind in (8, 9):
        r1 = r.next()
        r2 = r.next()
        e = 30 * (1 + r1 % (maxhex * 4 // 30 + 1)) + r2 % 3 - 1
        x = (1 << e) + (1 if kind == 8 else -1)
    elif 2 <= kind <= 5:
        n = 1 + r.next() % maxhex
        x = int(hexrun(r, n), 16)
    neg = r.next() % 2
    return -x if neg == 1 else x


def ds(f):
    return digest(str(f))


def bt(n):
    return digest(str(n))


def frac(r, size):
    n = gen(r, size)
    dsize = size if r.next() % 2 == 0 else 6
    d = abs(gen(r, dsize))
    if d == 0:
        d = 1
    if r.next() % 5 == 0:
        m = abs(gen(r, 8)) + 1
        return Fraction(n * m, d * m)
    return Fraction(n, d)


def tof(f):
    """The `Float` nearest to `f` as the signed integer of its bits (infinities when too large)."""
    try:
        x = float(f)
    except OverflowError:
        x = float("inf") if f > 0 else float("-inf")
    return struct.unpack("<q", struct.pack("<d", x))[0]


def round_mode(x, mode):
    """The integer nearest to `x` by the mode named like `decimal.Round`."""
    fl = x.numerator // x.denominator
    frac_part = x - fl
    if frac_part == 0:
        return fl
    neg = x < 0
    tr = fl + 1 if neg else fl
    away = fl if neg else fl + 1
    if mode == "Down":
        return tr
    if mode == "Up":
        return away
    if mode == "Floor":
        return fl
    if mode == "Ceiling":
        return fl + 1
    twice = 2 * frac_part
    if twice < 1:
        return fl
    if twice > 1:
        return fl + 1
    # a tie
    if mode == "HalfUp":
        return away
    if mode == "HalfDown":
        return tr
    return fl if fl % 2 == 0 else fl + 1


def dec_text(q, places):
    digits = str(abs(q))
    if places == 0:
        text = digits
    else:
        digits = digits.rjust(places + 1, "0")
        text = digits[:-places] + "." + digits[-places:]
    return ("-" if q < 0 else "") + text


def case(i, r):
    size = 50 if i % 7 == 0 else 12 if i % 7 == 1 else 4
    a = frac(r, size)
    bsize = size if i % 3 == 0 else 3
    b = frac(r, bsize)
    p = []
    p.append("a=" + ds(a))
    p.append("b=" + ds(b))
    p.append("add=" + ds(a + b))
    p.append("sub=" + ds(a - b))
    p.append("mul=" + ds(a * b))
    p.append("div=" + ("none" if b == 0 else ds(a / b)))
    p.append("cmp=%d" % ((a > b) - (a < b)))
    p.append("floor=" + bt(a.__floor__()))
    p.append("ceil=" + bt(a.__ceil__()))
    p.append("trunc=" + bt(a.__trunc__()))
    p.append("rhe=" + bt(round(a)))
    p.append("neg=" + ds(-a))
    p.append("abs=" + ds(abs(a)))
    p.append("recip=" + ("none" if a == 0 else ds(1 / a)))
    e = r.next() % 7 - 3
    p.append("pow%d=" % e + ("none" if a == 0 and e < 0 else ds(a ** e)))
    p.append("fa=%d" % tof(a))
    p.append("fb=%d" % tof(b))
    places = r.next() % 12
    mode = MODES[r.next() % 7]
    p.append("dec%d%s=" % (places, mode) + digest(dec_text(round_mode(a * 10**places, mode), places)))
    mx = MAXDENS[r.next() % 8]
    p.append("lim%d=" % mx + ds(a.limit_denominator(mx)))
    p.append("med=" + ds(Fraction(a.numerator + b.numerator, a.denominator + b.denominator)))
    return "%d " % i + " ".join(p)


def cases():
    r = Rng(20261208)
    for i in range(CASES):
        print(case(i, r))


def bits_to_float(bits):
    return struct.unpack("<d", struct.pack("<q", bits))[0]


def floats():
    r = Rng(77)
    for i in range(1500):
        kind = r.next() % 6
        e = r.next() % 2047
        if kind == 1:
            e = r.next() % 4
        elif kind == 2:
            e = 2043 + r.next() % 4
        elif kind == 3:
            e = 1023 - 30 + r.next() % 60
        m = ((r.next() << 21) ^ r.next()) & ((1 << 52) - 1)
        if kind == 4:
            m = 0
        neg = r.next() % 2
        bits = (e << 52) | m
        if e == 2047:
            bits = (2046 << 52) | m
        x = bits_to_float(bits)
        if neg:
            x = -x
        f = Fraction(x)
        back = struct.unpack("<q", struct.pack("<d", float(f)))[0]
        print("float %d %d %s %d" % (i, struct.unpack("<q", struct.pack("<d", x))[0], ds(f), back))


def ties():
    """Values half-way between two doubles, a little above and a little below: the rounding of `to_float`."""
    r = Rng(4242)
    for i in range(900):
        m = (1 << 52) | (((r.next() << 21) ^ r.next()) & ((1 << 52) - 1))
        e = r.next() % 2200 - 1150
        sub = r.next() % 4
        if sub == 0:
            e = -1074 - 1 - r.next() % 3
            m = ((r.next() << 21) ^ r.next()) & ((1 << 52) - 1)
        kind = r.next() % 3
        v = Fraction(2 * m + 1) * Fraction(2) ** (e - 1)
        if kind == 1:
            v += Fraction(2) ** (e - 70)
        elif kind == 2:
            v -= Fraction(2) ** (e - 70)
        if r.next() % 2 == 1:
            v = -v
        print("tie %d %s %d" % (i, ds(v), tof(v)))


def parse():
    r = Rng(9)
    for i in range(300):
        kind = r.next() % 4
        sign = ["", "-", "+"][r.next() % 3]
        if kind == 0:
            text = sign + hexless(r) + "/" + hexless(r)
        elif kind == 1:
            text = sign + hexless(r) + "." + hexless(r)
        elif kind == 2:
            ex = r.next() % 40 - 20
            text = sign + hexless(r) + "." + hexless(r) + "e" + str(ex)
        else:
            text = sign + hexless(r)
        print("parse [%s] %s" % (text, parse_one(text)))
    for text in ["", "-", "+", "/", "1/", "/1", "1/0", "0/0", "1/-2", "1/+2", "1/2/3", "1.2.3", "e5", "1e", "1e+", ".", ".5", "5.", "-.5",
                 "0x10", "1/2e3", "1e3/2", "0", "-0", "0/5", "-0/5", "007/008", "3/4", "-3/4", "+3/4", "0.125", "1e0", "12e-2", "1.50"]:
        print("parse [%s] %s" % (text, parse_one(text)))


def hexless(r):
    n = 1 + r.next() % 6
    return "".join(str(r.next() % 10) for _ in range(n))


def parse_one(text):
    try:
        return str(Fraction(text))
    except (ValueError, ZeroDivisionError):
        return "none"


def edges():
    for n, d in [(0, 1), (1, 1), (-1, 1), (1, 2), (-1, 2), (3, 2), (-3, 2), (5, 2), (-5, 2), (7, 2), (1, 3), (2, 3), (-7, 3), (10**30, 3), (1, 10**30)]:
        f = Fraction(n, d)
        print("edge %d/%d %s %s %s %s %s %d" % (n, d, f, f.__floor__(), f.__ceil__(), f.__trunc__(), round(f), tof(f)))
    for x in [0.1, 0.5, 1.0, 3.0, -2.5, 1e-300, 5e-324, 2.2250738585072014e-308, 1.7976931348623157e308, 123456789.123456789, 0.0, -0.0]:
        f = Fraction(x)
        print("fromfloat %d %s" % (struct.unpack("<q", struct.pack("<d", x))[0], f))
    pi = Fraction(3141592653589793238462643383279, 10**30)
    for m in [1, 7, 100, 1000, 10**6, 10**12]:
        print("pi %d %s" % (m, pi.limit_denominator(m)))


SECTIONS = {"cases": cases, "floats": floats, "ties": ties, "parse": parse, "edges": edges}

if __name__ == "__main__":
    for name in sys.argv[1:] or ["edges", "cases", "floats", "ties", "parse"]:
        SECTIONS[name]()
