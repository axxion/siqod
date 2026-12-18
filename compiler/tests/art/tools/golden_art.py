"""The lines `src/art_lines.sq` (`colour_lines`) must print for the colour arithmetic of `std.art` (5.11e), from the Python mirror of
`std.math` (`proto.py`) and the definitions written again here: sRGB to OKLab and back, the palette vote on gradients (`pick`) and
the octahedral normal. The inputs come from SplitMix64 as in `gen.sq`.

    python -I golden_art.py > ../expected_art.txt
"""
import math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto as P
from golden import Split, mix, H0, b64, canon

HEX = ["#1c1a22", "#2a2433", "#43384a", "#5e5063", "#7b6c68", "#a09084", "#c7b8a2", "#e8dcc4", "#3a2418", "#5a3a24", "#7c5232",
       "#a37444", "#c99a5c", "#6f2a22", "#a0392a", "#c9502f", "#e8793a", "#f4a94e", "#fbd783", "#2b3a2a", "#3e5a33", "#5e8040",
       "#8fa84e", "#27384f", "#3b5f87", "#5f8fb5", "#9cc3da", "#4a4f5c", "#6d7480", "#9aa1aa", "#6a4a73", "#f6f1e6"]


def mixf(h, v): return mix(h, b64(canon(v)))


def unit_float(r): return (r.next() >> 11) / 9007199254740992.0


def cl01(x): return 0.0 if x < 0.0 else (1.0 if x > 1.0 else x)


def byte(x):
    v = math.floor(x * 255.0 + 0.5)
    return 0 if v < 0 else (255 if v > 255 else v)


def to_linear(c): return c / 12.92 if c <= 0.04045 else P.pow_((c + 0.055) / 1.055, 2.4)


def from_linear(c): return c * 12.92 if c <= 0.0031308 else 1.055 * P.pow_(c, 1.0 / 2.4) - 0.055


def oklab(c):
    r, g, b = to_linear(c[0]), to_linear(c[1]), to_linear(c[2])
    l = P.cbrt(0.4122214708 * r + 0.5363325363 * g + 0.0514459929 * b)
    m = P.cbrt(0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b)
    s = P.cbrt(0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b)
    return (0.2104542553 * l + 0.793617785 * m - 0.0040720468 * s,
            1.9779984951 * l - 2.428592205 * m + 0.4505937099 * s,
            0.0259040371 * l + 0.7827717662 * m - 0.808675766 * s)


def from_oklab(c):
    l1 = c[0] + 0.3963377774 * c[1] + 0.2158037573 * c[2]
    m1 = c[0] - 0.1055613458 * c[1] - 0.0638541728 * c[2]
    s1 = c[0] - 0.0894841775 * c[1] - 1.291485548 * c[2]
    l, m, s = l1 * l1 * l1, m1 * m1 * m1, s1 * s1 * s1
    r = 4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s
    g = -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s
    b = -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s
    return (from_linear(cl01(r)), from_linear(cl01(g)), from_linear(cl01(b)))


def smooth(e0, e1, x):
    t = cl01((x - e0) / (e1 - e0))
    return t * t * (3.0 - 2.0 * t)


def hdir(l):
    n = math.sqrt(l[1] * l[1] + l[2] * l[2]) + 0.035
    return (l[1] / n, l[2] / n)


def pick(lab, target, base, pull):
    t = oklab((cl01(target[0]), cl01(target[1]), cl01(target[2])))
    bl = oklab(base)
    hb = hdir(bl)
    sat = smooth(0.025, 0.07, math.sqrt(bl[1] * bl[1] + bl[2] * bl[2]))
    lit = smooth(0.06, 0.3, t[0])
    pen = 0.12 * (1.0 - pull) * sat * lit
    best, bd = 0, 1.0e30
    for i, l in enumerate(lab):
        ex, ey, ez = t[0] - l[0], t[1] - l[1], t[2] - l[2]
        h = hdir(l)
        d0, d1 = h[0] - hb[0], h[1] - hb[1]
        d = 1.4 * ex * ex + ey * ey + ez * ez + pen * (d0 * d0 + d1 * d1) + 8.0 * (1.0 - sat) * (l[1] * l[1] + l[2] * l[2])
        if d < bd:
            bd, best = d, i
    return best


def sgn(x): return 1.0 if x >= 0.0 else -1.0


def oct_encode(n):
    l = abs(n[0]) + abs(n[1]) + abs(n[2])
    if l < 1.0e-12:
        return (128, 128)
    x, y = n[0] / l, n[1] / l
    if n[2] < 0.0:
        ox = x
        x = (1.0 - abs(y)) * sgn(ox)
        y = (1.0 - abs(ox)) * sgn(y)
    return (byte(x * 0.5 + 0.5), byte(y * 0.5 + 0.5))


def oct_decode(bx, by):
    x = bx / 255.0 * 2.0 - 1.0
    y = by / 255.0 * 2.0 - 1.0
    z = 1.0 - abs(x) - abs(y)
    t = cl01(-z)
    x = x + (-t if x >= 0.0 else t)
    y = y + (-t if y >= 0.0 else t)
    l = math.sqrt(x * x + y * y + z * z)
    return (x / l, y / l, z / l) if l > 1.0e-12 else (0.0, 1.0, 0.0)


def lines():
    out = []
    r = Split(11)
    h = back = H0
    worst = 0
    for _ in range(2000):
        c = (unit_float(r), unit_float(r), unit_float(r))
        lab = oklab(c)
        h = mixf(mixf(mixf(h, lab[0]), lab[1]), lab[2])
        q = tuple(byte(v) / 255.0 for v in c)
        rt = from_oklab(oklab(q))
        d = max(abs(byte(rt[k]) - byte(q[k])) for k in range(3))
        worst = max(worst, d)
        back = mix(mix(mix(back, byte(rt[0])), byte(rt[1])), byte(rt[2]))
    out.append(f"art oklab 2000 {h:016x}")
    out.append(f"art oklab back 2000 {worst} {back:016x}")
    pal = [tuple(int(s[1 + 2 * k:3 + 2 * k], 16) / 255.0 for k in range(3)) for s in HEX]
    lab = [oklab(c) for c in pal]
    out.append(f"art palette {len(pal)} {mixf(mixf(mixf(H0, lab[5][0]), lab[17][1]), lab[30][2]):016x}")
    ph = H0
    distinct = set()
    for g in range(3):
        for t in range(64):
            x = t / 63.0
            target, base, pull = (x, 0.1 + 0.6 * x, 0.3), (0.8, 0.4, 0.2), 0.0
            if g == 1:
                target, base = (0.2 + 0.7 * x, 0.25 + 0.6 * x, 0.3 + 0.5 * x), (0.5, 0.5, 0.5)
            elif g == 2:
                target, base, pull = (0.1 * x, 0.2 + 0.5 * x, 0.3 + 0.4 * x), (0.2, 0.5, 0.7), 0.5
            i = pick(lab, target, base, pull)
            distinct.add(i)
            ph = mix(ph, i)
    out.append(f"art pick 192 {len(distinct)} {ph:016x}")
    oh = H0
    bad = 0
    for _ in range(2000):
        n0 = (unit_float(r) * 2.0 - 1.0, unit_float(r) * 2.0 - 1.0, unit_float(r) * 2.0 - 1.0)
        l = math.sqrt(n0[0] * n0[0] + n0[1] * n0[1] + n0[2] * n0[2])
        n = (0.0, 0.0, 1.0) if l < 0.001 else (n0[0] / l, n0[1] / l, n0[2] / l)
        e = oct_encode(n)
        d = oct_decode(e[0], e[1])
        oh = mix(mix(oh, e[0]), e[1])
        if n[0] * d[0] + n[1] * d[1] + n[2] * d[2] < 0.99985:
            bad += 1
    out.append(f"art oct 2000 {bad} {oh:016x}")
    return out


if __name__ == '__main__':
    sys.stdout.reconfigure(newline="\n")
    print("\n".join(lines()))
