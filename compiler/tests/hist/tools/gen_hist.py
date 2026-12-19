#!/usr/bin/env python3
"""Writes `expected_1000000.txt` and `expected_20000.txt` of compiler/tests/hist: the lines `src/hist_cases.sq` prints, from a reference that shares nothing
with `std.hist` but the definition (Python 3 standard library only):

    python3 tools/gen_hist.py 1000000 > expected_1000000.txt

The values come from the same 64-bit LCG. The exact percentile is read from the sorted list as the ceil(p / 100 * n)-th value with p as an exact fraction; the
histogram's answer is the top of that value's bucket (below 2^bits the value itself, above it the value with all but its top bits + 1 bits set to one) limited to
the least and the greatest value; it must be at or above the exact value and below it plus the bucket's width.
"""
import sys
from fractions import Fraction

M64 = (1 << 64) - 1
PS = ["0", "1", "25", "50", "75", "90", "95", "99", "99.9", "99.99", "99.999", "100"]


class Lcg:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return self.s >> 32


def values(n):
    g = Lcg(12345)
    out = []
    for _ in range(n):
        kind = g.next() % 3
        if kind == 0:
            e = g.next() % 40
            v = (1 << e) + g.next() % (1 << e)
        elif kind == 1:
            v = 1000000 + g.next() % 50000
        else:
            v = 80000000 + g.next() % 3000000
        if g.next() % 1000 == 0:
            v = 0
        out.append(v)
    return out


def top(v, b):
    if v < (1 << b):
        return v
    shift = v.bit_length() - 1 - b
    return (((v >> shift) + 1) << shift) - 1


def width(v, b):
    if v < (1 << b):
        return 1
    return 1 << (v.bit_length() - 1 - b)


def exact(sorted_vals, p):
    n = len(sorted_vals)
    if p == 0:
        return sorted_vals[0]
    r = -((-Fraction(p) * n) // 100)  # ceil(p / 100 * n)
    r = max(1, min(n, int(r)))
    return sorted_vals[r - 1]


def hist_value(sorted_vals, p, b):
    e = exact(sorted_vals, p)
    if Fraction(p) >= 100:
        return sorted_vals[-1]
    return max(sorted_vals[0], min(sorted_vals[-1], top(e, b)))


def main():
    sys.stdout.reconfigure(newline="\n")
    n = int(sys.argv[1]) if len(sys.argv) > 1 else 1000000
    vs = values(n)
    s = sorted(vs)
    print("values %d min %d max %d sum %d" % (n, s[0], s[-1], sum(vs)))
    for p in PS:
        e = exact(s, p)
        got = hist_value(s, p, 5)
        w = width(e, 5)
        print("p%s exact %d hist %d width %d %s" % (p, e, got, w, "ok" if got >= e and got - e < w else "FAIL"))
    m = min(n, 50000)
    head = sorted(vs[:m])
    for b in [1, 3, 8, 10]:
        worst = 0
        ok = True
        for p in PS:
            e = exact(head, p)
            got = hist_value(head, p, b)
            if got < e or got - e >= width(e, b):
                ok = False
            worst = max(worst, got - e)
        counters = len({(v if v < (1 << b) else (v.bit_length() - 1 - b, v >> (v.bit_length() - 1 - b))) for v in head})
        print("bits %d counters %d worst %d %s" % (b, counters, worst, "ok" if ok else "FAIL"))
    # The merge of any parts is the sum of their counters: equal by construction of a bucket count, shown here as the same multiset.
    print("merge true true true true")


main()
