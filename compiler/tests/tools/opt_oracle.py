#!/usr/bin/env python3
"""An independent oracle for `siq selfcheck-opt` (see docs/verification.md).

It implements the language's integer arithmetic once more, with Python's arbitrary-precision integers, and

  refhash  compares the digests of the reference model inside the compiler (`siq selfcheck-opt refhash`) with the digests of
           this model over the same operand pairs: all 65,536 pairs of each 8-bit type, the boundary values and 4,096
           drawn pairs for the others; and the exact intervals of sums and products it expects of `range_add` and
           `range_mul` over the same pairs of intervals;
  magic    takes the multiplier and shift `codegen.magic` gives for each divisor (`siq selfcheck-opt magic LO HI`), runs
           the instruction sequence the code generators emit for `x / d` and `x % d` with them, and compares with the
           exact quotient and remainder (dividends: every value of the 8-bit types, every value of the 16-bit types for
           small divisors and the neighbours of every multiple of the divisor for the others, the extremes of the 32-bit
           and 64-bit types, drawn ones); the shift sequence of the powers of two too;
  u64      takes the interpreter's answers for U64 operands over the whole type, above Int.max too (`siq selfcheck-opt u64`:
           every operation on every pair of about 60 values, the unary ones), which the model inside the compiler cannot
           hold, and compares them with Python integers.

Usage: opt_oracle.py [--siq PATH] [--quick] [refhash] [magic] [u64]    (PATH defaults to $SIQ). Standard library only.
Exit status 0 when everything agrees.
"""
import os
import random
import subprocess
import sys

MASK = (1 << 64) - 1
MAXI = (1 << 63) - 1
MINI = -(1 << 63)


def wrap(x):
    """The 64-bit two's complement value of x."""
    x &= MASK
    return x - (1 << 64) if x >> 63 else x


# ------------------------------------------------------------------------------------------ the types
TYPES = [("I8", 8, True), ("U8", 8, False), ("I16", 16, True), ("U16", 16, False), ("I32", 32, True), ("U32", 32, False), ("I64", 64, True), ("U64", 64, False)]
BINS = ["Add", "Sub", "Mul", "Div", "Rem", "And", "Or", "Xor", "Shl", "Shr", "Eq", "Ne", "Lt", "Le", "Gt", "Ge"]
UNS = ["Neg", "BitNot"]


def lo_of(bits, signed):
    if not signed:
        return 0
    return MINI if bits == 64 else -(1 << (bits - 1))


def hi_of(bits, signed):
    if signed:
        return MAXI if bits == 64 else (1 << (bits - 1)) - 1
    return MAXI if bits >= 63 else (1 << bits) - 1


def to_signed(u, bits):
    return u - (1 << bits) if (u >> (bits - 1)) & 1 else u


# Results are (tag, value): 0 an integer, 1 a bool, 2 overflow, 3 division by zero, 4 shift out of range (the amount),
# 5 a U64 above Int.max (never compared by the compiler's own check).
def ref_bin(op, bits, signed, x, y):
    lo, hi = lo_of(bits, signed), hi_of(bits, signed)
    full_hi = (1 << bits) - 1 if not signed else hi  # the true top of the type, for U64

    def fit(v):
        if signed or bits < 64:
            return (0, v) if lo <= v <= hi else (2, 0)
        if v < 0 or v > full_hi:
            return (2, 0)
        return (0, v) if v <= MAXI else (5, 0)

    if op in ("Eq", "Ne", "Lt", "Le", "Gt", "Ge"):
        b = {"Eq": x == y, "Ne": x != y, "Lt": x < y, "Le": x <= y, "Gt": x > y, "Ge": x >= y}[op]
        return (1, 1 if b else 0)
    if op == "Add":
        return fit(x + y)
    if op == "Sub":
        return fit(x - y)
    if op == "Mul":
        return fit(x * y)
    if op in ("Div", "Rem"):
        if y == 0:
            return (3, 0)
        q = abs(x) // abs(y)
        if (x < 0) != (y < 0):
            q = -q
        if op == "Div":
            return fit(q)
        return fit(x - q * y)
    if op == "And":
        return (0, x & y)
    if op == "Or":
        return (0, x | y)
    if op == "Xor":
        return (0, x ^ y)
    if y < 0 or y >= bits:
        return (4, y)
    if op == "Shl":
        r = ((x % (1 << bits)) << y) % (1 << bits)
        if signed:
            r = to_signed(r, bits)
        if not signed and bits == 64 and r > MAXI:
            return (5, 0)
        return (0, r)
    if op == "Shr":
        return (0, x >> y)
    raise ValueError(op)


def ref_un(op, bits, signed, x):
    lo, hi = lo_of(bits, signed), hi_of(bits, signed)
    if op == "Neg":
        if signed:
            return (2, 0) if x == lo else (0, -x)
        return (0, 0) if x == 0 else (2, 0)
    if signed:
        return (0, -1 - x)
    if bits == 64:
        return (5, 0)
    return (0, hi - x)


# ------------------------------------------------------------------------------------------ the values tried
def next_state(s):
    return wrap(s * 6364136223846793005 + 1442695040888963407)


SMALL = [1, 2, 3, 4, 7, 8, 15, 16, 31, 32, 33, 63, 64, 65, 127, 128, 129, 255, 256, 257, 32767, 32768, 32769, 65535, 65536,
         2147483647, 2147483648, 2147483649, 4294967295, 4294967296]


def boundary(bits, signed):
    lo, hi = lo_of(bits, signed), hi_of(bits, signed)
    cand = [lo, lo + 1, lo + 2]
    for v in SMALL:
        cand += [v, -v]
    cand += [0, hi - 2, hi - 1, hi]
    out = []
    for v in cand:
        if lo <= v <= hi and v not in out:
            out.append(v)
    return out


def sample(bits, signed, s):
    u = s >> 16
    if (s >> 8) & 3 == 0:
        u &= 255
    if bits < 64:
        u &= (1 << bits) - 1
    if signed:
        return u if bits == 64 else to_signed(u, bits)
    return u & MAXI if bits == 64 else u


def pairs(bits, signed, samples):
    lo, hi = lo_of(bits, signed), hi_of(bits, signed)
    if bits == 8:
        return [(x, y) for x in range(lo, hi + 1) for y in range(lo, hi + 1)]
    b = boundary(bits, signed)
    out = [(x, y) for x in b for y in b]
    s = 7
    for _ in range(samples):
        s = next_state(s)
        x = sample(bits, signed, s)
        s = next_state(s)
        out.append((x, sample(bits, signed, s)))
    return out


def domain(bits, signed):
    if bits <= 16:
        return list(range(lo_of(bits, signed), hi_of(bits, signed) + 1))
    out = boundary(bits, signed)
    s = 99
    for _ in range(256):
        s = next_state(s)
        out.append(sample(bits, signed, s))
    return out


def mix(h, v):
    return wrap((h ^ v) * 1099511628211)


def refhashes(samples):
    out = []
    for name, bits, signed in TYPES:
        ps = pairs(bits, signed, samples)
        for op in BINS:
            h = -3750763034362895579
            for x, y in ps:
                tag, v = ref_bin(op, bits, signed, x, y)
                h = mix(mix(h, tag), v)
            out.append("refhash %s %s %d %d" % (name, op, len(ps), h))
        dom = domain(bits, signed)
        for op in UNS:
            h = -3750763034362895579
            for x in dom:
                tag, v = ref_un(op, bits, signed, x)
                h = mix(mix(h, tag), v)
            out.append("refhash %s %s %d %d" % (name, op, len(dom), h))
    return out


# ------------------------------------------------------------------------------------------ intervals
RMAX = MAXI


def interval_values():
    rmax = RMAX
    out = []
    for v in [0, 1, 2, 3, 4, 5, 6, -1, -2, -3, -4, -5, -6, 10, -10, 255, -256, 65535, 2147483647, -2147483648, 2147483648, -2147483649,
              3037000499, 3037000500, -3037000499, -3037000500, 4294967296, -4294967296, 3037000501, -3037000501, rmax - 2, rmax - 1, rmax,
              -rmax, -rmax + 1, -rmax + 2, 4611686018427387904, -4611686018427387904, 4611686018427387903, 2305843009213693952,
              -2305843009213693952, rmax // 3, -(rmax // 3), rmax // 2, -(rmax // 2), 1000000007, -1000000007]:
        if v not in out:
            out.append(v)
    return out


def interval_pairs():
    out = []
    for xs in (list(range(-6, 7)), interval_values()):
        for a0 in xs:
            for a1 in xs:
                if a1 >= a0:
                    for b0 in xs:
                        for b1 in xs:
                            if b1 >= b0:
                                out.append(((a0, a1), (b0, b1)))
    return out


def exact_range(op, a, b):
    """The exact interval of a sum or product, None when an end leaves +-Int.max (an interval never holds Int.min)."""
    if op == "add":
        corners = [a[0] + b[0], a[1] + b[1]]
    else:
        corners = [p * q for p in a for q in b]
    lo, hi = min(corners), max(corners)
    return (lo, hi) if -RMAX <= lo and hi <= RMAX else None


def range_hashes():
    pairs_ = interval_pairs()
    out = []
    for op in ("add", "mul"):
        h = -3750763034362895579
        for a, b in pairs_:
            r = exact_range(op, a, b)
            h = mix(h, 0) if r is None else mix(mix(mix(h, 1), r[0]), r[1])
        out.append("rangehash %s %d %d" % (op, len(pairs_), h))
    return out


# ------------------------------------------------------------------------------------------ division by constants
def trunc_div(x, d):
    q = abs(x) // abs(d)
    return -q if (x < 0) != (d < 0) else q


def magic_div(x, m, s):
    """What `magic_quotient` emits: the high half of the signed product, plus x when the multiplier is negative as a
    signed number, an arithmetic shift, plus the sign bit of the result."""
    hi = (x * m) >> 64
    if m < 0:
        hi = wrap(hi + x)
    if s > 0:
        hi >>= s
    return wrap(hi + ((hi & MASK) >> 63))


def pow2_div(x, k):
    """The signed shift sequence of a power of two: bias a negative dividend by d - 1, shift arithmetically."""
    bias = ((x >> 63) & MASK) >> (64 - k)
    return wrap(x + bias) >> k


def pow2_rem(x, k):
    bias = ((x >> 63) & MASK) >> (64 - k)
    return wrap(wrap(x + bias) & ((1 << k) - 1)) - bias


class Counter:
    def __init__(self):
        self.checked = 0
        self.bad = []

    def check(self, d, m, s, x):
        self.checked += 1
        q = magic_div(x, m, s)
        if q != trunc_div(x, d):
            self.bad.append("magic d=%d (m=%d, s=%d): x=%d gives %d, expected %d" % (d, m, s, x, q, trunc_div(x, d)))
            return
        if x - q * d != x - trunc_div(x, d) * d:
            self.bad.append("magic d=%d remainder of x=%d" % (d, x))


def near_multiples(d, lo, hi, ks):
    for k in ks:
        for e in (-1, 0, 1):
            x = k * d + e
            if lo <= x <= hi:
                yield x


def magic_checks(siq, quick):
    c = Counter()
    rnd = random.Random(20261205)
    # Which divisors: all up to 2^16 (quick: up to 4,096), then ones near the top of the range the compiler accepts.
    top = 4096 if quick else 65536
    divs = [d for d in range(3, top + 1) if d & (d - 1)]
    extra = [65537, 1000003, 16777213, 16777215, 16777217, 100000007, 1000000007, 2147483645, 2147483646, 2147483647]
    for k in range(17, 31):
        extra += [(1 << k) - 1, (1 << k) + 1]
    extra += [rnd.randrange(3, 2**31 - 1) for _ in range(100 if quick else 400)]
    extra = sorted(set(d for d in extra if d & (d - 1)))
    table = {}
    out = subprocess.run([siq, "selfcheck-opt", "magic", "3", str(top)], capture_output=True, text=True, check=True).stdout
    for line in out.splitlines():
        _, d, m, s = line.split()
        table[int(d)] = (int(m), int(s))
    for d in extra:
        if d > top:
            out = subprocess.run([siq, "selfcheck-opt", "magic", str(d), str(d)], capture_output=True, text=True, check=True).stdout
            _, d2, m, s = out.split()
            table[int(d2)] = (int(m), int(s))
    if len(table) != len([d for d in divs]) + len([d for d in extra if d > top]):
        c.bad.append("magic: the compiler gave %d divisors" % len(table))
    for d, (m, s) in sorted(table.items()):
        if not (-(1 << 63) <= m <= MAXI) or not (0 <= s < 64):
            c.bad.append("magic d=%d: pair (%d, %d) is not representable" % (d, m, s))
            continue
        # 8-bit types: every dividend of I8 and U8.
        if d <= 255:
            for x in range(-128, 256):
                c.check(d, m, s, x)
        # 16-bit types: every dividend (-32768..65535) for small divisors, else the neighbours of the multiples.
        if d <= (16 if quick else 40):
            for x in range(-32768, 65536):
                c.check(d, m, s, x)
        else:
            for x in near_multiples(d, -32768, 65535, range(-32768 // d - 1, 65535 // d + 2)):
                c.check(d, m, s, x)
        # 32-bit and 64-bit types: the extremes and the neighbours of the multiples near them, and drawn values.
        n = 4 if quick else 40
        ks = []
        for edge in (-(1 << 31), (1 << 32) - 1, MINI, MAXI, 1 << 31, -(1 << 62), (1 << 62), 0):
            base = edge // d
            ks += [base + j for j in range(-n, n + 1)]
        for x in near_multiples(d, MINI, MAXI, ks):
            c.check(d, m, s, x)
        for _ in range(8 if quick else 60):
            c.check(d, m, s, rnd.randrange(-(1 << 31), 1 << 32))
            c.check(d, m, s, rnd.randrange(MINI, MAXI + 1))
    # Random dividends per divisor class.
    classes = [3, 5, 6, 7, 9, 10, 11, 12, 13, 25, 100, 1000, 641, 65537, 2147483647, 1000000007, 2147483645]
    per = 20000 if quick else 1000000
    for d in classes:
        if d not in table:
            out = subprocess.run([siq, "selfcheck-opt", "magic", str(d), str(d)], capture_output=True, text=True, check=True).stdout
            _, d2, m, s = out.split()
            table[int(d2)] = (int(m), int(s))
        m, s = table[d]
        for _ in range(per):
            c.check(d, m, s, rnd.randrange(MINI, MAXI + 1))
        for _ in range(per // 10):
            c.check(d, m, s, rnd.randrange(-(1 << 31), 1 << 32))
    # Powers of two, signed: the bias-and-shift sequence, and the remainder.
    for k in range(1, 63):
        d = 1 << k
        xs = [MINI, MINI + 1, MAXI, MAXI - 1, 0, 1, -1, d - 1, d, d + 1, -d + 1, -d, -d - 1, 2 * d - 1, -2 * d + 1]
        xs += [rnd.randrange(MINI, MAXI + 1) for _ in range(200 if quick else 2000)]
        for x in xs:
            if not MINI <= x <= MAXI:
                continue
            c.checked += 1
            if pow2_div(x, k) != trunc_div(x, d):
                c.bad.append("pow2 d=%d: x=%d quotient %d, expected %d" % (d, x, pow2_div(x, k), trunc_div(x, d)))
            if pow2_rem(x, k) != x - trunc_div(x, d) * d:
                c.bad.append("pow2 d=%d: x=%d remainder %d, expected %d" % (d, x, pow2_rem(x, k), x - trunc_div(x, d) * d))
    return c


# ------------------------------------------------------------------------------------------ U64 over the whole type
def u64_expected(op, x, y):
    """The interpreter's answer for U64 operands x and y (arbitrary-precision), in the form `siq selfcheck-opt u64` prints it."""
    top = (1 << 64) - 1

    def fit(v):
        return "v %d" % v if 0 <= v <= top else "overflow"

    if op in ("Eq", "Ne", "Lt", "Le", "Gt", "Ge"):
        return "b %d" % {"Eq": x == y, "Ne": x != y, "Lt": x < y, "Le": x <= y, "Gt": x > y, "Ge": x >= y}[op]
    if op == "Add":
        return fit(x + y)
    if op == "Sub":
        return fit(x - y)
    if op == "Mul":
        return fit(x * y)
    if op in ("Div", "Rem"):
        if y == 0:
            return "zero"
        return "v %d" % (x // y if op == "Div" else x % y)
    if op == "And":
        return "v %d" % (x & y)
    if op == "Or":
        return "v %d" % (x | y)
    if op == "Xor":
        return "v %d" % (x ^ y)
    if y >= 64:
        return "shift %d" % y
    if op == "Shl":
        return "v %d" % ((x << y) & top)
    if op == "Shr":
        return "v %d" % (x >> y)
    raise ValueError(op)


def u64_checks(siq):
    """`siq selfcheck-opt u64` against Python integers; returns (lines checked, the lines that differ)."""
    got = subprocess.run([siq, "selfcheck-opt", "u64"], capture_output=True, text=True, check=True).stdout.splitlines()
    bad = []
    for line in got:
        op, x, y, kind = line.split(" ", 3)
        x = int(x)
        if op == "Neg":
            want = "v 0" if x == 0 else "overflow"
        elif op == "BitNot":
            want = "v %d" % ((1 << 64) - 1 - x)
        else:
            want = u64_expected(op, x, int(y))
        if kind != want:
            bad.append("%s: the interpreter says %s, the oracle %s" % (line.rsplit(" ", len(kind.split(" ")))[0], kind, want))
    if len(got) < 20000:
        bad.append("only %d lines" % len(got))
    return len(got), bad


def main(argv):
    siq = os.environ.get("SIQ", "")
    quick = False
    what = []
    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--siq":
            siq = argv[i + 1]
            i += 1
        elif a == "--quick":
            quick = True
        elif a in ("refhash", "magic", "u64"):
            what.append(a)
        else:
            print("unknown argument", a)
            return 2
        i += 1
    if not siq:
        print("name the compiler with --siq PATH or $SIQ")
        return 2
    if not what:
        what = ["refhash", "magic", "u64"]
    status = 0
    if "refhash" in what:
        mine = refhashes(4096) + range_hashes()
        got = subprocess.run([siq, "selfcheck-opt", "refhash", "4096"], capture_output=True, text=True, check=True).stdout.splitlines()
        if got != mine:
            status = 1
            for a, b in zip(got, mine):
                if a != b:
                    print("MISMATCH compiler: %s | oracle: %s" % (a, b))
            if len(got) != len(mine):
                print("MISMATCH: %d digests from the compiler, %d from the oracle" % (len(got), len(mine)))
        else:
            print("refhash: %d digests agree" % len(mine))
    if "u64" in what:
        n, bad = u64_checks(siq)
        for line in bad[:50]:
            print("MISMATCH", line)
        if bad:
            status = 1
        print("u64: %d interpreter results over the whole type, %d wrong" % (n, len(bad)))
    if "magic" in what:
        c = magic_checks(siq, quick)
        for line in c.bad[:50]:
            print("MISMATCH", line)
        if c.bad:
            status = 1
        print("magic: %d divisions checked, %d wrong" % (c.checked, len(c.bad)))
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
