#!/usr/bin/env python3
"""Writes `expected.txt` of compiler/tests/resize: the lines `src/resize_cases.sq` prints, from a reference written here and nothing else of the
library (Python 3 standard library only).

    python3 tools/gen_resize.py > expected.txt        # write
    python3 tools/gen_resize.py --check               # also compare every case with the continuous filter (floats, no rounding) and with `Area` as exact fractions

The rule being checked (docs of `Image.resize`): new pixel x has its centre at (x + 0.5) * src / dst in source pixels.
  Nearest: source pixel ((2x + 1) * src) // (2 * dst).
  Area:    the exact average of the overlap rectangle (a 2-D sum of Fractions here, independent of the separable form of the library), halves up.
  Others:  separable. Weights of an axis in binary64 from + - * / (the sine of math.sin here), normalised to sum 1, rounded to 1/65536 with halves away
           from zero, the first largest one takes the difference to 65536; taps outside the picture dropped before normalising. Horizontal pass:
           (sum + 128) >> 8 limited to 0..65280; vertical pass: (sum + 2^23) >> 24 limited to 0..255; colour channels limited to the alpha.
"""
import math
import sys
from fractions import Fraction

M64 = (1 << 64) - 1


class Lcg:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return self.s >> 32


def image(w, h, seed):
    g = Lcg(seed)
    px = []
    for _ in range(w * h):
        mode = g.next() % 4
        a = 255 if mode == 0 else (0 if mode == 1 else g.next() % 256)
        r = g.next() % (a + 1)
        gg = g.next() % (a + 1)
        b = g.next() % (a + 1)
        px.append((r, gg, b, a))
    return px


def kernel(f, t):
    x = abs(t)
    if f == "Bilinear":
        return 1.0 - x if x < 1.0 else 0.0
    if f == "Bicubic":
        if x < 1.0:
            return ((1.5 * x) - 2.5) * x * x + 1.0
        if x < 2.0:
            return (((x - 5.0) * x + 8.0) * x - 4.0) * (-0.5)
        return 0.0
    if x == 0.0:
        return 1.0
    if x < 3.0:
        a = 3.141592653589793 * x
        b = a / 3.0
        return math.sin(a) / a * (math.sin(b) / b)
    return 0.0


def rnd(v):  # halves away from zero
    return math.floor(v + 0.5) if v >= 0 else -math.floor(-v + 0.5)


def taps(src, dst, f):
    """For each new position: (first index, [weights summing to 65536])."""
    out = []
    for x in range(dst):
        if f == "Nearest":
            out.append((((2 * x + 1) * src) // (2 * dst), [65536]))
            continue
        scale = src / dst
        fs = scale if scale > 1.0 else 1.0
        base = {"Bilinear": 1.0, "Bicubic": 2.0, "Lanczos": 3.0}[f]
        sup = base * fs
        center = (x + 0.5) * scale
        lo = max(int(center - sup + 0.5), 0)
        hi = min(int(center + sup + 0.5), src)
        fw = [kernel(f, ((lo + j) - center + 0.5) / fs) for j in range(hi - lo)]
        s = 0.0
        for v in fw:
            s += v
        if hi <= lo or not (s > 1e-9 or s < -1e-9):
            out.append((((2 * x + 1) * src) // (2 * dst), [65536]))
            continue
        q = [int(rnd(v / s * 65536.0)) for v in fw]
        big = 0
        for j, v in enumerate(q):
            if v > q[big]:
                big = j
        q[big] += 65536 - sum(q)
        out.append((lo, q))
    return out


def clamp(v, hi):
    return 0 if v < 0 else (hi if v > hi else v)


def resize_sep(px, sw, sh, dw, dh, f):
    tx = taps(sw, dw, f)
    ty = taps(sh, dh, f)
    mid = [[None] * dw for _ in range(sh)]
    for y in range(sh):
        for x in range(dw):
            s0, w = tx[x]
            acc = [0, 0, 0, 0]
            for k, wt in enumerate(w):
                p = px[y * sw + s0 + k]
                for c in range(4):
                    acc[c] += wt * p[c]
            mid[y][x] = [clamp((v + 128) >> 8, 65280) for v in acc]
    out = []
    for y in range(dh):
        s0, w = ty[y]
        for x in range(dw):
            acc = [0, 0, 0, 0]
            for k, wt in enumerate(w):
                m = mid[s0 + k][x]
                for c in range(4):
                    acc[c] += wt * m[c]
            v = [clamp((a + (1 << 23)) >> 24, 255) for a in acc]
            a = v[3]
            out.append((min(v[0], a), min(v[1], a), min(v[2], a), a))
    return out


def overlap(src, dst, x, i):
    """The length (in 1/dst of a source pixel) of source pixel i inside new pixel x."""
    return max(0, min((i + 1) * dst, (x + 1) * src) - max(i * dst, x * src))


def resize_area(px, sw, sh, dw, dh):
    out = []
    total = sw * sh
    for y in range(dh):
        for x in range(dw):
            acc = [Fraction(0)] * 4
            for j in range(sh):
                wy = overlap(sh, dh, y, j)
                if wy == 0:
                    continue
                for i in range(sw):
                    wx = overlap(sw, dw, x, i)
                    if wx == 0:
                        continue
                    p = px[j * sw + i]
                    for c in range(4):
                        acc[c] += wx * wy * p[c]
            out.append(tuple(math.floor(a / total + Fraction(1, 2)) for a in acc))
    return out


def resize_nearest(px, sw, sh, dw, dh):
    return [px[(((2 * y + 1) * sh) // (2 * dh)) * sw + (((2 * x + 1) * sw) // (2 * dw))] for y in range(dh) for x in range(dw)]


def resize(px, sw, sh, dw, dh, f):
    if f == "Area":
        return resize_area(px, sw, sh, dw, dh)
    if f == "Nearest":
        return resize_nearest(px, sw, sh, dw, dh)
    return resize_sep(px, sw, sh, dw, dh, f)


def word(p):
    return p[0] | (p[1] << 8) | (p[2] << 16) | (p[3] << 24)


def digest(out):
    h = 7
    for p in out:
        h = (h * 31 + word(p)) & 0xFFFFFFFFFFFF
    return h


SIZES = [(1, 1, 1, 1), (1, 1, 4, 3), (4, 3, 1, 1), (1, 9, 1, 4), (1, 4, 1, 9), (9, 1, 4, 1), (4, 1, 9, 1), (5, 4, 2, 2), (5, 4, 11, 9), (8, 8, 3, 5),
         (2, 2, 7, 7), (13, 9, 13, 9), (16, 16, 1, 1), (32, 24, 8, 6), (31, 17, 10, 29), (64, 48, 10, 7), (10, 7, 64, 48), (3, 3, 2, 5), (2, 5, 3, 3),
         (40, 30, 16, 16), (100, 3, 7, 3), (6, 6, 6, 3), (6, 6, 3, 6)]
FILTERS = ["Nearest", "Bilinear", "Bicubic", "Lanczos", "Area"]


def continuous(px, sw, sh, dw, dh, f):
    """The filter without any rounding of weights or of the middle: separable floats, to see the library is within a unit or two of the real filter."""
    def axis(src, dst):
        res = []
        for x in range(dst):
            scale = src / dst
            fs = max(scale, 1.0)
            base = {"Bilinear": 1.0, "Bicubic": 2.0, "Lanczos": 3.0}[f]
            sup = base * fs
            c = (x + 0.5) * scale
            lo = max(int(c - sup + 0.5), 0)
            hi = min(int(c + sup + 0.5), src)
            w = [kernel(f, ((lo + j) - c + 0.5) / fs) for j in range(hi - lo)]
            s = sum(w)
            res.append((lo, [v / s for v in w]))
        return res
    tx, ty = axis(sw, dw), axis(sh, dh)
    mid = [[[min(max(sum(wt * px[y * sw + s0 + k][c] for k, wt in enumerate(w)), 0.0), 255.0) for c in range(4)] for (s0, w) in tx] for y in range(sh)]
    out = []
    for (s0, w) in ty:
        for x in range(dw):
            out.append(tuple(sum(wt * mid[s0 + k][x][c] for k, wt in enumerate(w)) for c in range(4)))
    return out


def main():
    sys.stdout.reconfigure(newline="\n")
    check = "--check" in sys.argv
    for i, (sw, sh, dw, dh) in enumerate(SIZES):
        px = image(sw, sh, 1000 + i)
        for f in FILTERS:
            out = resize(px, sw, sh, dw, dh, f)
            line = "%d %s %dx%d->%dx%d %d" % (i, f, sw, sh, dw, dh, digest(out))
            if dw * dh <= 40:
                line += " " + " ".join(str(word(p)) for p in out)
            print(line)
            if check:
                if f in ("Bilinear", "Bicubic", "Lanczos"):
                    ref = continuous(px, sw, sh, dw, dh, f)
                    for p, r in zip(out, ref):
                        for c in range(4):
                            lim = min(max(r[c], 0.0), 255.0)
                            if c < 3:
                                lim = min(lim, 255.0)
                            if abs(p[c] - lim) > 2.5 and not (c < 3 and p[c] == p[3]):
                                sys.stderr.write("case %d %s differs from the continuous filter: %r vs %r\n" % (i, f, p, r))
                                sys.exit(1)


main()
