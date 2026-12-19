#!/usr/bin/env python3
"""Writes `expected_at.txt` and `expected_sum.txt` of compiler/tests/exact: the lines `src/at_cases.sq` and `src/sum_cases.sq` print, from references that share nothing with the library
(Python 3 standard library only):

    python3 tools/gen_exact.py at  > expected_at.txt
    python3 tools/gen_exact.py sum > expected_sum.txt

at:  SplitMix64 as published (state += 0x9E3779B97F4A7C15; the two xor-shift-multiply rounds with 0xBF58476D1CE4E5B9 and 0x94D049BB133111EB; a final xor-shift), the counter form
     `at(seed, i)` is the output after `i + 1` increments, read as a signed 64-bit number; floats, ranges (rejection sampling on the stream of the child seed) and dice counts.
sum: the exact sum is a Fraction rounded once to the nearest double (ties to even, what `float(Fraction)` does) and must equal `math.fsum` where that does not overflow; `sum_comp` (Neumaier)
     and `dot_comp` (Dot2 with Dekker and Veltkamp splitting) are written out here with the same operations in the same order, and their error against the exact value is checked.
"""
import math
import struct
import sys
from fractions import Fraction

M64 = (1 << 64) - 1
GAMMA = 0x9E3779B97F4A7C15


def signed(x):
    x &= M64
    return x - (1 << 64) if x >> 63 else x


def at(seed, i):
    z = (seed + (i + 1) * GAMMA) & M64
    z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
    z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
    return signed(z ^ (z >> 31))


def at_float_bits(seed, i):
    w = at(seed, i) & M64
    f = (w >> 11) / 9007199254740992.0
    return struct.unpack("<q", struct.pack("<d", f))[0]


def at_int(seed, i, lo, hi):
    child = at(seed, i)
    size = (hi - lo) & M64
    size = signed(size)
    k = 0
    if size <= 0:
        while True:
            x = at(child, k)
            if lo <= x < hi:
                return x
            k += 1
    rem = (0x7FFFFFFFFFFFFFFF % size + 1) % size
    top = 0x7FFFFFFFFFFFFFFF - rem
    while True:
        x = at(child, k) & 0x7FFFFFFFFFFFFFFF
        if x <= top:
            return lo + x % size
        k += 1


SEEDS = [0, 1, 5, 42, 1234567, -1, 9223372036854775807, -9223372036854775808, 3735928559, -6148914691236517206]
PLACES = [0, 1, 2, 3, 4, 5, 7, 8, 63, 64, 100, 1000, 65535, 4294967296, -1, -2, 9223372036854775807, -9223372036854775808]


def gen_at():
    for seed in SEEDS:
        print("seed %d: %s" % (seed, " ".join(str(at(seed, i)) for i in PLACES)))
    for seed in SEEDS:
        # the stream of the generator as bytes, 8 to a number: equal by construction here (state advances by GAMMA, the output is the same function)
        print("stream %d true" % seed)
    for seed in [0, 7, -3]:
        print("float %d: %s" % (seed, " ".join(str(at_float_bits(seed, i)) for i in [0, 1, 2, 3, 10, 1000000])))
    ranges = [(0, 6), (10, 20), (-5, 5), (1, 2), (-4611686018427387904, 4611686018427387904), (-9223372036854775808, 9223372036854775807), (0, 9223372036854775807), (100, 101), (-3, -1)]
    for lo, hi in ranges:
        print("int %d %d: %s" % (lo, hi, " ".join(str(at_int(99, i, lo, hi)) for i in range(8))))
    counts = [0] * 6
    for i in range(60000):
        counts[at_int(3, i, 0, 6)] += 1
    print("dice " + " ".join(str(c) for c in counts))


# ---- sums

class Lcg:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return self.s >> 32


def bits_to_float(b):
    return struct.unpack("<d", struct.pack("<Q", b & M64))[0]


def float_bits(x):
    return struct.unpack("<q", struct.pack("<d", x))[0]


def rnd(g, emin, emax):
    hi = g.next()
    lo = g.next()
    mant = ((hi & 0xFFFFFFFF) << 20) | (lo & 0xFFFFF)
    e = 1023 + emin + g.next() % (emax - emin + 1)
    f = bits_to_float((e << 52) | mant)
    return -f if g.next() % 2 == 0 else f


def shuffle(xs, g):
    i = len(xs) - 1
    while i > 0:
        j = g.next() % (i + 1)
        xs[i], xs[j] = xs[j], xs[i]
        i -= 1


def show(x):
    if x != x:
        return "nan"
    if x in (math.inf, -math.inf):
        return "inf" if x > 0 else "-inf"
    return str(float_bits(x))


def exact_sum(xs):
    """The exact sum rounded once (ties to even); inf past the largest double. NaN and infinities by IEEE."""
    if any(x != x or x in (math.inf, -math.inf) for x in xs):
        bad = 0.0
        for x in xs:
            if x != x or x in (math.inf, -math.inf):
                bad += x
        return bad
    total = sum((Fraction(x) for x in xs), Fraction(0))
    if total == 0:
        # the sign of an exact zero: -0.0 only if every element is -0.0 (and there is one)
        return -0.0 if xs and all(math.copysign(1.0, x) < 0 and x == 0 for x in xs) else 0.0
    try:
        return float(total)
    except OverflowError:
        return math.inf if total > 0 else -math.inf


def sum_comp(xs):
    s = 0.0
    c = 0.0
    for x in xs:
        t = s + x
        if abs(s) >= abs(x):
            c += (s - t) + x
        else:
            c += (x - t) + s
        s = t
    return s + c


def dot_comp(xs, ys):
    s = 0.0
    c = 0.0
    for a, b in zip(xs, ys):
        p = a * b
        ca = 134217729.0 * a
        ah = ca - (ca - a)
        al = a - ah
        cb = 134217729.0 * b
        bh = cb - (cb - b)
        bl = b - bh
        pe = ((ah * bh - p) + ah * bl + al * bh) + al * bl
        t = s + p
        bb = t - s
        se = (s - (t - bb)) + (p - bb)
        s = t
        c += pe + se
    return s + c


EPS = 2.0 ** -53


def check_sum(xs, got_exact, got_comp):
    ex = exact_sum(xs)
    if all(x == x and abs(x) != math.inf for x in xs):
        try:
            f = math.fsum(xs)
            assert float_bits(f) == float_bits(ex) or (f == 0 and ex == 0), (xs, f, ex)
        except OverflowError:
            pass
        total = sum((Fraction(x) for x in xs), Fraction(0))
        absum = sum((abs(Fraction(x)) for x in xs), Fraction(0))
        if math.isfinite(ex) and math.isfinite(got_comp):
            err = abs(Fraction(got_comp) - total)
            bound = 2 * Fraction(EPS) * abs(total) + 4 * len(xs) * Fraction(EPS) ** 2 * absum + Fraction(2) ** -1070
            assert err <= bound, ("sum_comp outside its bound", xs)


def check_dot(xs, ys, got):
    total = sum((Fraction(a) * Fraction(b) for a, b in zip(xs, ys)), Fraction(0))
    absum = sum((abs(Fraction(a) * Fraction(b)) for a, b in zip(xs, ys)), Fraction(0))
    n = len(xs)
    err = abs(Fraction(got) - total)
    bound = 2 * Fraction(EPS) * abs(total) + 4 * n * n * Fraction(EPS) ** 2 * absum + Fraction(2) ** -1000
    assert err <= bound, ("dot_comp outside its bound", xs, ys, got)


def gen_sum():
    inf = math.inf
    nan = float("nan")
    hand = [[], [0.0], [-0.0], [0.0, -0.0], [-0.0, -0.0], [1e100, 1.0, -1e100], [1.0, 1e100, 1.0, -1e100], [0.1] * 10, [1e16, 1.0, 1e-16], [1.0, 1e-16, 1e16],
            [5e-324, 5e-324, -5e-324], [1.7976931348623157e308, 1.7976931348623157e308, -1.7976931348623157e308], [1.7976931348623157e308, 1.7976931348623157e308],
            [-1.7976931348623157e308, -1.7976931348623157e308], [9007199254740992.0, 1.0, 1.0], [9007199254740992.0, 1.0, 1.0, 1.0], [9007199254740992.0, 1.0, 1.0e-300],
            [inf], [inf, -inf], [-inf, 1.0, 2.0], [nan, 1.0], [1.0, inf, 3.0], [4.5e307, 4.5e307, 4.5e307, -4.5e307]]
    for i, xs in enumerate(hand):
        ex = exact_sum(xs)
        print("hand %d exact %s comp %s equal_reversed true" % (i, show(ex), show(sum_comp(xs))))
        check_sum(xs, ex, sum_comp(xs))
    ns = [0, 1, 2, 3, 4, 5, 8, 13, 21, 50, 200]
    ranges = [(-5, 5), (-60, 60), (-300, 300), (-1023, -1000), (1013, 1023), (-1022, 1022)]
    case = 0
    for emin, emax in ranges:
        for n in ns:
            g = Lcg(1000 + case)
            xs = []
            for _ in range(n):
                v = rnd(g, emin, emax)
                xs.append(v)
                if g.next() % 2 == 0:
                    xs.append(-v)
            shuffle(xs, g)
            ys = [xs[(i + 1) % len(xs)] for i in range(len(xs))]
            other = list(xs)
            shuffle(other, g)
            ex = exact_sum(xs)
            comp = sum_comp(xs)
            if emax <= 300 and emin >= -300:
                d = dot_comp(xs, ys)
                dot = show(d)
                check_dot(xs, ys, d)
            else:
                dot = "skip"
            check_sum(xs, ex, comp)
            assert show(exact_sum(other)) == show(ex) and show(exact_sum(list(reversed(xs)))) == show(ex)
            print("case %d n %d exact %s comp %s dot %s orders true" % (case, len(xs), show(ex), show(comp), dot))
            case += 1


def main():
    sys.stdout.reconfigure(newline="\n")
    {"at": gen_at, "sum": gen_sum}[sys.argv[1]]()


main()
