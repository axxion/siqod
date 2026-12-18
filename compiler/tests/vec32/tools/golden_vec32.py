"""The goldens of `std.vec32` (5.11a1): the lines `src/main.sq` must print, from `mirror32.py` (numpy's `float32`).

    python -I golden_vec32.py > ../expected_vec32.txt

The inputs come from SplitMix64 and are built with integer operations only, exactly as `src/gen.sq` builds them (the operations
and their arguments are the table of `ops.py`), so the two programs see the same bits. Nothing here is the compiler's own output.
"""
import os
import struct
import sys

import numpy as np

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mirror32 as M
import ops

F = np.float32
M64 = (1 << 64) - 1
H0 = 0xCBF29CE484222325


class Split:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)


def mix(h, v):
    x = ((h ^ v) * 0x100000001B3) & M64
    return x ^ (x >> 29)


def bits(x):
    x = F(x)
    if x != x:
        return 2143289344
    return int(np.array([x], dtype=np.float32).view(np.uint32)[0])


def from_bits32(b):
    return np.array([b & 0xFFFFFFFF], dtype=np.uint32).view(np.float32)[0]


def make(u, lo, hi):
    frac = u & 0x7FFFFF
    field = lo + ((u >> 23) & 0xFF) % (hi - lo + 1)
    b = (field << 23) | frac
    if (u >> 63) == 1:
        b |= 2147483648
    return from_bits32(b)


POOL = [0, 2147483648, 1065353216, 3212836864, 1056964608, 3204448256, 1073741824, 3225419776]


def fv(r):
    u = r.next()
    if (u & 7) == 0:
        return from_bits32(POOL[(u >> 8) & 7])
    return make(u, 118, 134)


def ang(r):
    return make(r.next(), 118, 133)


def pos(r):
    return np.abs(make(r.next(), 118, 130))


def unit(r):
    u = r.next() >> 40
    return F(u) / F(16777216.0)


def dbl(r):
    u = r.next()
    e = 1015 + (u >> 52) % 16
    b = ((u >> 63) << 63) | (e << 52) | (u & 0xFFFFFFFFFFFFF)
    return struct.unpack('<d', struct.pack('<Q', b))[0]


def vec(n):
    return lambda r: tuple(fv(r) for _ in range(n))


def lst(n):
    return lambda r: [fv(r) for _ in range(n)]


DRAW = {"f": fv, "g": ang, "p": pos, "t": unit, "v2": vec(2), "v3": vec(3), "v4": vec(4), "q": vec(4), "m3": lst(9), "m4": lst(16),
        "d3": lambda r: tuple(F(dbl(r)) for _ in range(3)), "d4": lambda r: [F(dbl(r)) for _ in range(16)]}


def hl(h, xs):
    for x in xs:
        h = mix(h, bits(x))
    return h


def hres(h, kind, v):
    if kind == "f":
        return mix(h, bits(v))
    if kind == "b":
        return mix(h, 1 if v else 0)
    if kind in ("v2", "v3", "v4", "q", "m3", "m4"):
        return hl(h, v)
    if kind == "va":
        return hl(h, list(v[0]) + [v[1]])
    if kind in ("o3", "o4"):
        return mix(h, 57005) if v is None else hl(h, v)
    raise ValueError(kind)


def lines():
    out = []
    for fi, (name, args, res, _siq, py) in enumerate(ops.OPS):
        fn = eval("lambda " + ", ".join(ops.LETTERS[: len(args.split())]) + ": " + py, {"M": M, "F": F})
        h = H0
        rng = Split(5000 + fi)
        for i in range(1000):
            xs = [DRAW[a](rng) for a in args.split()]
            h = hres(h, res, fn(*xs))
            if i + 1 in (300, 1000):
                out.append(f"{name} {i + 1} {h:016x}")
    return out


def par_line():
    """`src/par_main.sq`: 64 chains of `Mat4` products, one after the other."""
    h = H0
    t = F(0.0)
    for i in range(64):
        rng = Split(900 + i)
        m = M.m4_identity()
        for _ in range(40):
            a = ang(rng)
            tr = vec(3)(rng)
            m = M.m4_mul(M.m4_mul(m, M.m4_rotation_y(a)), M.m4_translation(tr))
        x = M.m4_point(m, (F(1.0), F(2.0), F(3.0)))[0]
        h = mix(h, bits(x))
        t = t + x
    return f"parts {h:016x} total {mix(H0, bits(t)):016x}"


if __name__ == "__main__":
    sys.stdout.reconfigure(newline="\n")
    if sys.argv[1:] == ["par"]:
        print(par_line())
    else:
        for l in lines():
            print(l)
