"""The goldens of `F32` (5.9g0a): the lines `src/main.sq` must print, from numpy's `float32` (the machine's single-precision
arithmetic, which rounds every operation once) and the Python mirror of `std.math` for the functions that go through
a double.

    python -I golden_f32.py > ../expected_f32.txt

The inputs come from SplitMix64 and are built with integer operations only, exactly as `src/gen.sq` builds them, so the two
programs see the same bits. Nothing here is the compiler's own output: a single in Siqod is a double that is always a
single, and numpy's `float32` is real single-precision arithmetic, so the two agree only if the rounding is right.
"""
import math, os, struct, sys
import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "art", "tools"))
import proto as P

M64 = (1 << 64) - 1
F = np.float32
np.seterr(all="ignore")


class Split:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)


H0 = 0xCBF29CE484222325


def mix(h, v):
    x = ((h ^ v) * 0x100000001B3) & M64
    return x ^ (x >> 29)


def bits(x):
    x = F(x)
    if x != x:
        return 2143289344
    return int(np.array([x], dtype=np.float32).view(np.uint32)[0])


def bits64(x):
    if x != x:
        return 9221120237041090560
    return struct.unpack('<Q', struct.pack('<d', x))[0]


def mix_f(h, x):
    return mix(h, bits(x))


def from_bits32(b):
    return np.array([b & 0xFFFFFFFF], dtype=np.uint32).view(np.float32)[0]


def raw(u):
    return from_bits32(u & 0xFFFFFFFF)


def make(u, lo, hi):
    frac = u & 0x7FFFFF
    field = lo + ((u >> 23) & 0xFF) % (hi - lo + 1)
    b = (field << 23) | frac
    if (u >> 63) == 1:
        b |= 2147483648
    return from_bits32(b)


def double(u):
    return struct.unpack('<d', struct.pack('<Q', u))[0]


EDGE = [0, 2147483648, 1065353216, 3212836864, 1056964608, 1077936128, 1036831949, 1266679808, 1266679809,
        2139095039, 8388608, 1, 2139095040, 4286578688, 2143289344, 1063675494, 1078530011, 3221225472]

NAMES = ["add", "sub", "mul", "div", "neg", "abs", "min", "max", "lt", "le", "eq", "sqrt", "floor", "ceil", "round", "trunc",
         "fract", "from_f64", "from_i64", "widen", "to_i64", "powi", "sin", "cos", "exp", "ln", "sum", "dot", "horner"]


def nargs(fi):
    return 2 if fi <= 3 or 6 <= fi <= 10 else 1


def pair(i, rng):
    u = rng.next()
    v = rng.next()
    if i % 4 == 0:
        return raw(u), raw(v)
    if i % 4 == 1:
        return make(u, 1, 254), make(v, 1, 254)
    return make(u, 118, 136), make(v, 118, 136)


def apply2(fi, a, b, h):
    if fi == 0:
        return mix_f(h, a + b)
    if fi == 1:
        return mix_f(h, a - b)
    if fi == 2:
        return mix_f(h, a * b)
    if fi == 3:
        return mix_f(h, a / b)
    if fi == 6:
        return mix_f(h, a if a < b else b)
    if fi == 7:
        return mix_f(h, b if a < b else a)
    if fi == 8:
        return mix(h, 1 if a < b else 0)
    if fi == 9:
        return mix(h, 1 if a <= b else 0)
    return mix(h, 1 if a == b else 0)


def d_trunc(x):
    x = float(x)
    if not (x < 4503599627370496.0 and x > -4503599627370496.0):
        return x
    r = float(int(x))
    # a zero result keeps the sign of the argument (IEEE 754: trunc(-0.5) is -0.0)
    return 0.0 * x if r == 0.0 else r


def d_floor(x):
    t = d_trunc(x)
    return t - 1.0 if t > float(x) else t


def d_ceil(x):
    t = d_trunc(x)
    return t + 1.0 if t < float(x) else t


def d_round(x):
    x = float(x)
    t = d_trunc(x)
    d = x - t
    if d >= 0.5:
        return t + 1.0
    if d <= -0.5:
        return t - 1.0
    return t


def narrow(u):
    x = make(u, 1, 254)
    return F(abs(x))


def f64fn(fn, x):
    try:
        return fn(float(x))
    except Exception:
        return float('nan')


def powi(x, n):
    e = -n if n < 0 else n
    result = F(1.0)
    b = x
    while e > 0:
        if e % 2 == 1:
            result = result * b
        e //= 2
        if e > 0:
            b = b * b
    return F(1.0) / result if n < 0 else result


def apply1(fi, i, rng, h):
    u = rng.next()
    x = raw(u) if i % 3 == 0 else make(u, 90, 160)
    if fi == 4:
        return mix_f(h, -x)
    if fi == 5:
        return mix_f(h, F(abs(x)))
    if fi == 11:
        y = raw(u & 0x7FFFFFFF) if i % 3 == 0 else narrow(u)
        return h if y != y else mix_f(h, np.sqrt(y))
    if fi == 12:
        return mix_f(h, F(d_floor(x)))
    if fi == 13:
        return mix_f(h, F(d_ceil(x)))
    if fi == 14:
        return mix_f(h, F(d_round(x)))
    if fi == 15:
        return mix_f(h, F(d_trunc(x)))
    if fi == 16:
        return mix_f(h, x - F(d_floor(x)))
    if fi == 17:
        return mix_f(h, F(double(u)))
    if fi == 18:
        sh = (u >> 58) & 63
        m = (u & 0x7FFFFFFFFFFFFFFF) >> sh
        n = -m if (u >> 57) & 1 == 1 else m
        return mix_f(h, F(float(n)))
    if fi == 19:
        d = float(x)
        return mix(mix_f(h, F(d)), bits64(d))
    if fi == 20:
        y = make(u, 100, 160)
        return mix(h, int(float(y)) + 4611686018427387904)
    if fi == 21:
        n = ((u >> 40) & 15) - 7
        return mix_f(h, powi(make(u, 120, 134), n))
    if fi == 22:
        return mix_f(h, F(f64fn(P.sin, make(u, 100, 135))))
    if fi == 23:
        return mix_f(h, F(f64fn(P.cos, make(u, 100, 135))))
    if fi == 24:
        return mix_f(h, F(f64fn(P.exp, make(u, 100, 133))))
    if fi == 25:
        return mix_f(h, F(f64fn(P.log, narrow(u))))
    if fi == 26:
        r = Split(u >> 2)
        t = F(0.0)
        for _ in range(40):
            t = t + make(r.next(), 118, 138)
        return mix_f(mix_f(h, t), t)
    if fi == 27:
        r = Split(u >> 2)
        t = F(0.0)
        for _ in range(40):
            a = make(r.next(), 118, 136)
            b = make(r.next(), 118, 136)
            t = t + a * b
        return mix_f(h, t)
    t = make(u, 120, 126)
    z = make(u >> 3, 120, 126)
    r = Split(u >> 2)
    for _ in range(8):
        t = t * z + make(r.next(), 120, 130)
    return mix_f(h, t)


def edge_step(fi, a, b, h):
    if nargs(fi) == 2:
        return apply2(fi, a, b, h)
    if fi == 4:
        return mix_f(h, -a)
    if fi == 5:
        return mix_f(h, F(abs(a)))
    if fi == 11:
        return h if a != a else mix_f(h, np.sqrt(F(abs(a))))
    if fi == 12:
        return mix_f(h, F(d_floor(a)))
    if fi == 13:
        return mix_f(h, F(d_ceil(a)))
    if fi == 14:
        return mix_f(h, F(d_round(a)))
    if fi == 15:
        return mix_f(h, F(d_trunc(a)))
    if fi == 16:
        return mix_f(h, a - F(d_floor(a)))
    if fi == 22:
        return mix_f(h, F(f64fn(P.sin, a)))
    if fi == 23:
        return mix_f(h, F(f64fn(P.cos, a)))
    if fi == 24:
        return mix_f(h, F(f64fn(P.exp, a)))
    if fi == 25:
        return mix_f(h, F(f64fn(P.log, a)))
    return h


def lines():
    out = []
    e = [from_bits32(b) for b in EDGE]
    for fi, name in enumerate(NAMES):
        h = H0
        for a in e:
            for b in e:
                h = edge_step(fi, a, b, h)
        out.append("%s edge %016x" % (name, h))
        rng = Split(2000 + fi)
        for i in range(3000):
            if nargs(fi) == 2:
                a, b = pair(i, rng)
                h = apply2(fi, a, b, h)
            else:
                h = apply1(fi, i, rng, h)
            if i + 1 in (1000, 3000):
                out.append("%s %d %016x" % (name, i + 1, h))
    return out


def simd_lines():
    """The lines of `src/simd_main.sq`: the vector and buffer checks say 0 disagreements; the hashes are of the single results."""
    out = ["vector add 0 sub 0 mul 0 div 0 of 12000", "vector sum 0 min 0 lane 0 of 3000"]
    rng = Split(78)
    n = 3000
    h = H0
    total = F(0.0)
    for i in range(n):
        a, _ = pair(i, rng)
        h = mix_f(h, a * F(2.0))
        total = total + a
    out.append("buffer 0 of %d %016x" % (n, h))
    out.append("buffer total %016x" % mix_f(H0, total))
    h = H0
    t = F(0.0)
    for i in range(64):
        r = Split(500 + i)
        p = F(0.0)
        for _ in range(500):
            p = p + make(r.next(), 118, 138) * F(0.5)
        h = mix_f(h, p)
        t = t + p
    out.append("parts %016x total %016x" % (h, mix_f(H0, t)))
    return out


if __name__ == "__main__":
    sys.stdout.reconfigure(newline="\n")
    print("\n".join(simd_lines() if sys.argv[1:] == ["simd"] else lines()))
