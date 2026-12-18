#!/usr/bin/env python3
"""Independent check of `std.bigint` and `std.decimal` (compiler/tests/bigint). Writes the lines `src/main.sq` prints, computed with
Python's own integers (`int`, `math.gcd`, `math.isqrt`, `pow(a, -1, m)`), `decimal` (exact sums, products and `quantize`) and
`fractions` (the quotients, rounded by hand), from the same generator (a 64-bit linear congruential generator, the top 31 bits).
`python tools/golden_bigint.py [edges|big|decedges|dec]` (no argument: all four) prints them; `expected.txt` is its output and the
test compares the interpreter, native code and wasm with it. No third-party package is needed."""
import hashlib, math, re, sys
from decimal import Context, Decimal, ROUND_CEILING, ROUND_DOWN, ROUND_FLOOR, ROUND_HALF_DOWN, ROUND_HALF_EVEN, ROUND_HALF_UP, ROUND_UP
from fractions import Fraction

if hasattr(sys, "set_int_max_str_digits"):
    sys.set_int_max_str_digits(0)

M64 = (1 << 64) - 1
HEXD = "0123456789abcdef"
CTX = Context(prec=200000, Emax=10**9, Emin=-10**9)
MODES = [ROUND_DOWN, ROUND_UP, ROUND_FLOOR, ROUND_CEILING, ROUND_HALF_UP, ROUND_HALF_DOWN, ROUND_HALF_EVEN]
DIGITS36 = "0123456789abcdefghijklmnopqrstuvwxyz"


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


def sgn(x):
    return (x > 0) - (x < 0)


def tdivmod(a, b):
    q = abs(a) // abs(b)
    if (a < 0) != (b < 0):
        q = -q
    return q, a - q * b


def to_radix(x, base):
    if x == 0:
        return "0"
    out, n = [], abs(x)
    while n:
        n, d = divmod(n, base)
        out.append(DIGITS36[d])
    return ("-" if x < 0 else "") + "".join(reversed(out))


def to_hex(x):
    return to_radix(x, 16)


def minbytes(x):
    x = abs(x)
    return x.to_bytes((x.bit_length() + 7) // 8, "big")


def cmp(a, b):
    return -1 if a < b else (0 if a == b else 1)


def flag(b):
    return "1" if b else "0"


def opt(x):
    return "none" if x is None else str(x)


def parse_dec(s):
    return int(s) if re.fullmatch(r"[+-]?[0-9]+", s) else None


def parse_hex(s):
    sign = ""
    if s[:1] in ("-", "+"):
        sign, s = s[0], s[1:]
    if s[:2] in ("0x", "0X"):
        s = s[2:]
    if not re.fullmatch(r"[0-9a-fA-F]+", s):
        return None
    return int(sign + s, 16)


def big_case(i, r):
    size = 3000 if i % 6 == 0 else (400 if i % 6 == 1 else 90)
    a = gen(r, size)
    b = gen(r, size if i % 3 == 0 else 40)
    p = []
    p.append("add=" + digest(str(a + b)))
    p.append("sub=" + digest(str(a - b)))
    p.append("mul=" + digest(str(a * b)))
    if b == 0:
        p.append("dm=none df=none")
    else:
        q, rem = tdivmod(a, b)
        p.append("dm=" + digest(f"{q},{rem}"))
        p.append("df=" + digest(f"{a // b},{a % b}"))
    p.append("gcd=" + digest(str(math.gcd(a, b))))
    p.append("lcm=" + digest(str(0 if a == 0 or b == 0 else abs(a * b) // math.gcd(a, b))))
    p.append(f"cmp={cmp(a, b)}")
    n1 = r.next() % 100
    n2 = r.next() % 200
    p.append("shl=" + digest(str(a << n1)))
    p.append("shr=" + digest(str(a >> n2)))
    p.append("and=" + digest(str(a & b)))
    p.append("or=" + digest(str(a | b)))
    p.append("xor=" + digest(str(a ^ b)))
    p.append("not=" + digest(str(~a)))
    p.append("hex=" + digest(to_hex(a)))
    rb = 2 + r.next() % 35
    p.append(f"r{rb}=" + digest(to_radix(a, rb)))
    base = a if abs(a).bit_length() <= 200 else (a >> (abs(a).bit_length() - 200))
    e = r.next() % 7
    p.append(f"pow{e}=" + digest(str(base ** e)))
    p.append("isqrt=" + digest(str(math.isqrt(abs(a)))))
    m = abs(gen(r, 50)) + 1
    ex = abs(gen(r, 16))
    p.append("mp=" + digest(str(pow(a, ex, m))))
    m2 = abs(gen(r, 50)) + 2
    try:
        inv = pow(a, -1, m2)
    except ValueError:
        inv = None
    p.append("inv=" + opt(inv))
    bl = abs(a).bit_length()
    tz = 0 if a == 0 else (abs(a) & -abs(a)).bit_length() - 1
    p.append(f"bits={bl},{tz},{bin(abs(a)).count('1')}")
    k = r.next() % (bl + 5)
    p.append(f"bit{k}=" + flag((a >> k) & 1))
    p.append("int=" + (str(a) if -(1 << 63) <= a < (1 << 63) else "none"))
    p.append("bytes=" + digest(minbytes(a).hex()))
    p.append("rt=1")
    return f"{i} " + " ".join(p)


def edges():
    out = []
    vals = ["0", "1", "-1", "1073741823", "1073741824", "1073741825", "1152921504606846976", "-1152921504606846976",
            "9223372036854775807", "9223372036854775808", "-9223372036854775808", "-9223372036854775809", "18446744073709551616",
            "1000000000000000000", "10000000000000000000", "1000000000000000000000000000000", "-1000000000000000000000000000000"]
    for v in vals:
        x = int(v)
        toint = str(x) if -(1 << 63) <= x < (1 << 63) else "none"
        tz = 0 if x == 0 else (abs(x) & -abs(x)).bit_length() - 1
        out.append(f"val {x} {to_hex(x)} {abs(x).bit_length()} {toint} {sgn(x)} {str(x % 2 == 0).lower()} {tz}")
    for n in [0, 1, -1, 9223372036854775807, -9223372036854775808, 1073741823, 1073741824, -1073741824]:
        out.append(f"of {n} {n} true {n}")
    for t in ["", "-", "+", "0", "-0", "+5", "00012", "1_0", " 1", "1 ", "12a", "--1", "-+1", "9" * 48, "-0000"]:
        out.append(f"parse [{t}] {opt(parse_dec(t))}")
    for t in ["0x", "-0xFF", "ff", "0XfF", "x1", "", "0x0x1", "+0Xa", "-", "0", "-0x0", "DEADbeef", "g"]:
        out.append(f"hex [{t}] {opt(parse_hex(t))}")
    for x, y in [(7, 2), (-7, 2), (7, -2), (-7, -2), (6, 3), (-6, 3), (0, 5), (5, 7), (-5, 7), (5, -7), (-5, -7)]:
        q, rem = tdivmod(x, y)
        out.append(f"div {x} {y} {q} {rem} {x // y} {x % y} {q} {rem} {x % y}")
    for x in [-1, -2, -3, -5, -1073741824, -1073741825, 5, 0, 1073741824]:
        out.append(f"shift {x} {x >> 1} {x >> 31} {x >> 100} {x << 1} {x << 31} {~x} {x & 255} {x | -256} {x ^ -1073741825}")
    for x in [0, 1, -1, 5, -5, 1073741823, -1073741824]:
        out.append(f"bits {x} " + "".join(flag((x >> i) & 1) for i in range(34)))
    for raw in [[], [0], [0, 0, 1], [255], [1, 0], [255] * 5, list(range(1, 18)), [0, 128, 0, 0, 0, 0, 0, 0, 0]]:
        x = int.from_bytes(bytes(raw), "big")
        out.append(f"bytes {len(raw)} {x} {minbytes(x).hex()}")
    for b, e, m in [(3, 1000, 1000000007), (2, 0, 1), (0, 0, 5), (-3, 5, 7), (5, 3, 13), (7, 100, 1), (10, 18, 997)]:
        out.append(f"modpow {b} {e} {m} {pow(b, e, m)}")
    for a, m in [(3, 7), (2, 4), (0, 5), (-3, 7), (10, 17), (5, 2), (1, 2)]:
        try:
            v = pow(a, -1, m)
        except ValueError:
            v = None
        out.append(f"modinv {a} {m} {opt(v)}")
    for x in [0, 1, 2, 3, 4, 15, 16, 17, 99, 100, 1000000, 999999999999, 1073741823, 1073741824]:
        out.append(f"isqrt {x} {math.isqrt(x)}")
    for a, b in [(0, 0), (0, 5), (-12, 18), (12, -18), (17, 5), (1073741824, 6)]:
        g = math.gcd(a, b)
        out.append(f"gcd {a} {b} {g} {0 if a == 0 or b == 0 else abs(a * b) // g}")
    for e in [0, 1, 2, 3, 10, 64, 100]:
        out.append(f"pow {e} {(-2) ** e} {10 ** e}")
    return out


# ---------------------------------------------------------------- decimals
def dec(num, scale):
    return Decimal((1 if num < 0 else 0, tuple(int(c) for c in str(abs(num))), -scale))


def fmt(d):
    if d == 0:
        d = abs(d)
    return format(d, "f")


def pyround(x, mode):
    """The Fraction `x` as a whole number by a mode, by hand."""
    s = sgn(x)
    ax = abs(x)
    if mode == ROUND_DOWN:
        return s * math.floor(ax)
    if mode == ROUND_UP:
        return s * math.ceil(ax)
    if mode == ROUND_FLOOR:
        return math.floor(x)
    if mode == ROUND_CEILING:
        return math.ceil(x)
    if mode == ROUND_HALF_UP:
        return s * math.floor(ax + Fraction(1, 2))
    if mode == ROUND_HALF_DOWN:
        return s * math.ceil(ax - Fraction(1, 2))
    return round(x)


def shown(num, scale):
    return fmt(dec(num, scale))


def dec_gen(r):
    u = gen(r, 40)
    sc = r.next() % 30
    return u, sc


def dquant(num, scale, rs, mode):
    return dec(num, scale).quantize(Decimal((0, (1,), -rs)), rounding=mode, context=CTX)


def dec_case(i, r):
    x = dec_gen(r)
    y = dec_gen(r)
    dx, dy = dec(*x), dec(*y)
    p = ["x=" + digest(fmt(dx))]
    p.append("add=" + digest(fmt(CTX.add(dx, dy))))
    p.append("sub=" + digest(fmt(CTX.subtract(dx, dy))))
    p.append("mul=" + digest(fmt(CTX.multiply(dx, dy))))
    p.append("neg=" + digest(fmt(CTX.minus(dx))))
    p.append("abs=" + digest(fmt(CTX.abs(dx))))
    p.append("cmp=" + str(cmp(dx, dy)))
    rs = r.next() % (x[1] + 3)
    parts = [fmt(dquant(x[0], x[1], rs, m)) for m in MODES]
    bigs = [str(int(dquant(x[0], x[1], 0, m))) for m in MODES]
    p.append(f"round{rs}=" + digest(",".join(parts)))
    p.append("tobig=" + digest(",".join(bigs)))
    ds = r.next() % 25
    if y[0] == 0:
        p.append("div=none")
    else:
        val = Fraction(x[0], 10 ** x[1]) / Fraction(y[0], 10 ** y[1]) * 10 ** ds
        q = [shown(pyround(val, m), ds) for m in MODES]
        p.append(f"div{ds}=" + digest(",".join(q)))
    n, sc = x
    while sc > 0 and n % 10 == 0:
        n //= 10
        sc -= 1
    p.append("trim=" + digest(shown(n, sc)))
    e = 1 + r.next() % 4
    p.append(f"pow{e}=" + digest(shown(x[0] ** e, x[1] * e)))
    p.append("parse=1")
    return f"{i} " + " ".join(p)


def parse_text(t):
    m = re.fullmatch(r"([+-]?)(\d+\.?\d*|\.\d+)(?:[eE]([+-]?\d{1,6}))?", t)
    if not m:
        return None
    neg, mant, ex = m.group(1) == "-", m.group(2), int(m.group(3) or 0)
    frac = len(mant.split(".")[1]) if "." in mant else 0
    num = int(mant.replace(".", ""))
    scale = frac - ex
    if scale < 0:
        num *= 10 ** (-scale)
        scale = 0
    return (-num if neg else num), scale


def dec_edges():
    out = []
    texts = ["0", "-0", "0.00", "-0.00", "1", "+1", "-1.50", "1.10", "1.1", ".5", "5.", "-.5e1", "1e3", "1.5e3", "1.50e1", "25E-2", "1e-2",
             "12.5e-1", "0.1e1", "1e0", "00.100", "-0.005", "123456789012345678901234567890.123456789", "1e", "e5", ".", " 1", "1 ",
             "1.2.3", "1e+", "1e1000000", "1e-5", "--1", "1_0", "0x10", "NaN", "inf", "1E+2", "7e0000"]
    for t in texts:
        v = parse_text(t)
        if v is None:
            out.append(f"parse [{t}] none")
        else:
            out.append(f"parse [{t}] {shown(*v)} {v[1]} {v[0]}")
    a, b = Decimal("0.1"), Decimal("0.2")
    out.append(f"sum {fmt(CTX.add(a, b))} {str(CTX.add(a, b) == Decimal('0.3')).lower()} {fmt(CTX.multiply(a, b))} {fmt(CTX.subtract(a, b))} {fmt(CTX.subtract(b, a))} {fmt(CTX.subtract(a, a))}")
    out.append(f"eq {str(Decimal('1.10') == Decimal('1.1')).lower()} 2 1 {str(Decimal('1.1') < Decimal('1.10')).lower()}")
    for t in ["2.5", "-2.5", "3.5", "-3.5", "2.51", "-2.51", "2.49", "-2.49", "0.5", "-0.5", "0.4", "0", "7", "-7.000001", "0.05", "-0.05"]:
        n, sc = parse_text(t)
        r5 = [fmt(dquant(n, sc, 0, m)) for m in MODES]
        out.append(f"half {t} {' '.join(r5)} {fmt(dquant(n, sc, 1, ROUND_HALF_EVEN))} {fmt(dquant(n, sc, 5, ROUND_DOWN))}")
    for n, d in [(1, 3), (2, 3), (-1, 3), (1, -3), (-1, -3), (10, 4), (1, 8), (5, 2), (-5, 2), (0, 7), (1, 7)]:
        q0 = [shown(pyround(Fraction(n, d), m), 0) for m in MODES]
        q6 = shown(pyround(Fraction(n, d) * 10 ** 6, ROUND_HALF_EVEN), 6)
        q2 = shown(pyround(Fraction(n, d) * 100, ROUND_UP), 2)
        out.append(f"div0 {n} {d} {' '.join(q0)} {q6} {q2}")
    out.append(f"pow {shown(110 ** 2, 4)} {shown((-5) ** 3, 3)} 1 {2 ** 70}")
    out.append(f"trim {Decimal('1.500').normalize():f} 100 0 {Decimal('-10.0100').normalize():f}")
    out.append(f"float {float('1.5')} {float('-0.1')} {float('123456789.123456789')}")
    out.append(f"int {shown(250, 2)} {shown(-7, 0)} {shown(-5, 3)}")
    return out


def main():
    which = sys.argv[1] if len(sys.argv) > 1 else ""
    lines = []
    if which in ("", "edges"):
        lines += edges()
    if which in ("", "big"):
        r = Rng(20261129)
        lines += [big_case(i, r) for i in range(150)]
    if which in ("", "decedges"):
        lines += dec_edges()
    if which in ("", "dec"):
        r = Rng(7777)
        lines += [dec_case(i, r) for i in range(120)]
    sys.stdout.buffer.write(("\n".join(lines) + "\n").encode())


main()
