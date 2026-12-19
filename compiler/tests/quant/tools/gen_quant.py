#!/usr/bin/env python3
"""Writes `expected_small.txt` and `expected_full.txt` of compiler/tests/quant: the lines `src/quant_cases.sq` prints, from a model of the contract at the head of
`compiler/std/quant.sq` that shares no code with it (Python 3 standard library only):

    python3 tools/gen_quant.py small > expected_small.txt
    python3 tools/gen_quant.py full > expected_full.txt
    python3 tools/gen_quant.py kernels > expected_kernels.txt
    python3 tools/gen_quant.py kernels_small > expected_kernels_small.txt
    python3 tools/gen_quant.py --error        # the error of `exp` against 60-digit decimals and the exact dot products

Python floats are IEEE doubles without a fused multiply-add. An `F32` operation is the double operation rounded once to single (`f32`: `struct` rounds to nearest even; for `+ - * / sqrt`
the double has more than twice the bits, so the double rounding is innocuous). Integers are exact. The bytes of the weights and the activations come from the same 64-bit LCG.
"""
import hashlib
import math
import struct
import sys
from decimal import Decimal, getcontext

M64 = (1 << 64) - 1
INF = math.inf


def f32(x):
    try:
        return struct.unpack("<f", struct.pack("<f", x))[0]
    except OverflowError:
        return math.copysign(INF, x)


def bits32(x):
    if x != x:
        return 0x7FC00000
    return struct.unpack("<I", struct.pack("<f", x))[0]


def f16_to_f32(code):
    return struct.unpack("<e", struct.pack("<H", code))[0]


def f16_code(x):
    try:
        return struct.unpack("<H", struct.pack("<e", x))[0]
    except OverflowError:
        return 0xFC00 if x < 0 else 0x7C00


def round_away(x):
    """Halves away from zero (C's roundf); x is exact in a double."""
    return math.copysign(math.floor(abs(x) + 0.5), x)


class Lcg:
    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return self.s >> 32


def hexsha(b):
    return hashlib.sha256(bytes(b)).hexdigest()


def digest(xs):
    return hashlib.sha256(b"".join(struct.pack("<I", bits32(x)) for x in xs)).hexdigest()


EDGES = [0x0000, 0x0001, 0x03FF, 0x0400, 0x7BFF, 0x8000, 0xBC00, 0xFBFF, 0x3C00, 0x8001, 0x0200, 0x5640]


def make_w(ggml, rows, cols, seed, scales, body):
    g = Lcg(seed)
    out = []
    for b in range(rows * cols // 32):
        r1 = g.next()
        if scales == 0:
            e = 8 + ((r1 >> 1) % 15)
            code = ((r1 & 1) << 15) | (e << 10) | ((r1 >> 5) & 1023)
        else:
            code = EDGES[b % len(EDGES)]
        out += [code & 255, code >> 8]
        nbytes = 32 if ggml == 8 else 16
        for j in range(nbytes):
            r = g.next() & 255
            v = r
            if body == 1:
                v = 128 if ggml == 8 else 0
            elif body == 2:
                v = 127 if ggml == 8 else 255
            elif body == 3:
                v = (128 if j % 2 == 0 else 127) if ggml == 8 else (15 if j % 2 == 0 else 240)
            out.append(v)
    return bytes(out)


GAINS = [1.0, 0.001, 1000.0, 0.0625, 30000.0]


def floats(n, seed):
    g = Lcg(seed)
    c = f32(0.001)
    x = []
    for i in range(n):
        r = g.next()
        v = f32(float((r % 20001) - 10000) * c)
        x.append(f32(v * f32(GAINS[((i // 32) * 7 + seed) % 5])))
    return x


def quantize(x):
    """-> (scales as f32 read back from f16, q list)"""
    n = len(x)
    d = []
    q = []
    for b in range(n // 32):
        blk = x[b * 32:(b + 1) * 32]
        amax = 0.0
        for v in blk:
            if abs(v) > amax:
                amax = abs(v)
        dd = f32(amax / f32(127.0))
        idv = f32(1.0 / dd) if dd != 0.0 else 0.0
        d.append(f16_to_f32(f16_code(dd)))
        for v in blk:
            p = f32(v * idv)
            if p != p:
                q.append(0)
            elif p >= 127.0:
                q.append(127)
            elif p <= -127.0:
                q.append(-127)
            else:
                q.append(int(round_away(p)))
    return d, q


def make_act(kind, n, seed):
    if kind == 0:
        return quantize(floats(n, seed))
    if kind == 3:
        return quantize([0.0] * n)
    g = Lcg(seed)
    d = []
    q = []
    for b in range(n // 32):
        r1 = g.next()
        code = 0x7BFF
        if kind == 1:
            e = 8 + ((r1 >> 1) % 15)
            code = ((r1 & 1) << 15) | (e << 10) | ((r1 >> 5) & 1023)
        d.append(f16_to_f32(code))
        for j in range(32):
            r = g.next() & 255
            if kind == 1:
                v = r
            else:
                v = 128 if (b + j) % 2 == 0 else 127
            q.append(v - 256 if v >= 128 else v)
    return d, q


def dot(ggml, w, at, act, blocks):
    d, q = act
    acc = 0.0
    for b in range(blocks):
        if ggml == 8:
            o = at + b * 34
            wd = f16_to_f32(w[o] | (w[o + 1] << 8))
            isum = 0
            for j in range(32):
                v = w[o + 2 + j]
                isum += (v - 256 if v >= 128 else v) * q[b * 32 + j]
        else:
            o = at + b * 18
            wd = f16_to_f32(w[o] | (w[o + 1] << 8))
            isum = 0
            for j in range(16):
                v = w[o + 2 + j]
                isum += ((v & 15) - 8) * q[b * 32 + j] + ((v >> 4) - 8) * q[b * 32 + j + 16]
        s = f32(wd * d[b])
        acc = f32(acc + f32(float(isum) * s))
    return acc


def matvec(ggml, w, rows, cols, act):
    rb = cols // 32 * (34 if ggml == 8 else 18)
    return [dot(ggml, w, r * rb, act, cols // 32) for r in range(rows)]


def case(name, ggml, rows, cols, seed, scales, body, akind):
    w = make_w(ggml, rows, cols, seed, scales, body)
    act = make_act(akind, cols, seed + 1)
    out = matvec(ggml, w, rows, cols, act)
    ad = hashlib.sha256(b"".join(struct.pack("<I", bits32(x)) for x in act[0]) + bytes(v & 255 for v in act[1])).hexdigest()
    print(f"case {name} {'q8' if ggml == 8 else 'q4'} {rows}x{cols} w {hexsha(w)} act {ad} out {digest(out)} first {bits32(out[0])} last {bits32(out[-1])} same true")


# ---- exp -----------------------------------------------------------------------------------------------------------------------------------------

LOG2E = 1.4426950408889634
LN2_HI = 0.6931471803691238
LN2_LO = 1.9082149292705877e-10
C_LO = f32(-103.97)
C_HI = f32(88.73)
COEF = [1.0 / 6227020800.0, 1.0 / 479001600.0, 1.0 / 39916800.0, 1.0 / 3628800.0, 1.0 / 362880.0, 1.0 / 40320.0, 1.0 / 5040.0, 1.0 / 720.0, 1.0 / 120.0, 1.0 / 24.0, 1.0 / 6.0, 0.5, 1.0, 1.0]


def exp32(x):
    if x != x:
        return x
    if x <= C_LO:
        return 0.0
    if x >= C_HI:
        return INF
    t = x * LOG2E
    kf = round_away(t)
    k = int(kf)
    r = (x - kf * LN2_HI) - kf * LN2_LO
    p = COEF[0]
    for c in COEF[1:]:
        p = p * r + c
    scale = struct.unpack("<d", struct.pack("<Q", (k + 1023) << 52))[0]
    return f32(p * scale)


def silu(x):
    return f32(x / f32(1.0 + exp32(-x)))


C1 = f32(0.7978845608028654)
C2 = f32(0.044715)


def gelu(x):
    t = f32(C2 * x)
    t = f32(t * x)
    t = f32(t * x)
    t = f32(x + t)
    u = f32(C1 * t)
    if u >= 10.0:
        th = 1.0
    elif u <= -10.0:
        th = -1.0
    else:
        e = exp32(f32(2.0 * u))
        th = f32(f32(e - 1.0) / f32(e + 1.0))
    return f32(f32(0.5 * x) * f32(1.0 + th))


def softmax(x):
    n = len(x)
    m = x[0]
    for v in x[1:]:
        if v > m:
            m = v
    e = [exp32(f32(v - m)) for v in x]
    s = 0.0
    for v in e:
        s = f32(s + v)
    return [f32(v / s) for v in e]


def rmsnorm(x, w, eps):
    ss = 0.0
    for v in x:
        ss = f32(ss + f32(v * v))
    r = f32(1.0 / f32(math.sqrt(f32(f32(ss / float(len(x))) + eps))))
    return [f32(f32(v * r) * u) for v, u in zip(x, w)]


def exp_inputs(n):
    g = Lcg(777)
    c6 = f32(0.000001)
    c3 = f32(0.001)
    x = []
    for i in range(n):
        r = g.next()
        if i % 4 == 0:
            x.append(f32(float((r % 2000001) - 1000000) * c6))
        else:
            x.append(f32(float((r % 260001) - 130000) * c3))
    return x


def vec_in(n, seed, span):
    g = Lcg(seed)
    c = f32(0.01)
    return [f32(float((g.next() % (2 * span + 1)) - span) * c) for _ in range(n)]


def lines(full):
    big = 4099 if full else 197
    bigc = 512 if full else 256
    nexp = 20000 if full else 2000
    for c in [
        ("one", 8, 1, 32, 1, 0, 0, 0), ("one", 2, 1, 32, 2, 0, 0, 0),
        ("odd", 8, 7, 96, 3, 0, 0, 0), ("odd", 2, 7, 96, 4, 0, 0, 0),
        ("edge_scales_raw_act", 8, 5, 128, 5, 1, 0, 1), ("edge_scales_raw_act", 2, 5, 128, 6, 1, 0, 1),
        ("edge_scales_float_act", 8, 12, 64, 7, 1, 0, 0), ("edge_scales_float_act", 2, 12, 64, 8, 1, 0, 0),
        ("lowest", 8, 4, 64, 9, 0, 1, 2), ("highest", 8, 4, 64, 10, 0, 2, 2), ("alternating", 8, 4, 64, 11, 0, 3, 2),
        ("lowest", 2, 4, 64, 12, 0, 1, 2), ("highest", 2, 4, 64, 13, 0, 2, 2), ("alternating", 2, 4, 64, 14, 0, 3, 2),
        ("lowest_edge", 8, 6, 64, 15, 1, 1, 2), ("highest_edge", 2, 6, 64, 16, 1, 2, 2),
        ("zero_act", 8, 3, 64, 17, 0, 0, 3), ("zero_act", 2, 3, 64, 18, 0, 0, 3),
        ("big", 8, big, bigc, 19, 0, 0, 0), ("big", 2, big, bigc, 20, 0, 0, 0),
    ]:
        case(*c)
    xs = exp_inputs(nexp)
    print(f"exp {nexp} in {digest(xs)} out {digest([exp32(v) for v in xs])}")
    sp = [f32(v) for v in [0.0, -0.0, 1.0, -1.0, 0.5, -103.97, -103.0, -87.5, 88.7228, 88.73, 89.0, 1.0e-30, -1.0e-30, 100.0, -200.0, 709.0]]
    print(f"exp specials {digest(sp)} {digest([exp32(v) for v in sp])} {bits32(exp32(1.0))} {bits32(exp32(-1.0))} {bits32(exp32(0.5))}")
    ys = vec_in(nexp, 31, 2500)
    print(f"silu {digest(ys)} {digest([silu(v) for v in ys])}")
    print(f"gelu {digest(ys)} {digest([gelu(v) for v in ys])}")
    for n, span in [(1, 500), (5, 500), (64, 2000), (1000, 2000), (257, 100000)]:
        v = vec_in(n, 40 + n, span)
        print(f"softmax {n} {digest(v)} {digest(softmax(v))}")
    eps = f32(0.00001)
    for n in [1, 7, 32, 96, 1000]:
        v = vec_in(n, 50 + n, 3000)
        w = vec_in(n, 60 + n, 300)
        print(f"rmsnorm {n} {digest(v)} {digest(w)} {digest(rmsnorm(v, w, eps))}")
    print(f"digest {digest([1.0, -2.0, 0.5, math.nan, -0.0])} {digest([])}")


# ---- measured error ---------------------------------------------------------------------------------------------------------------------------

def decimal_exp(x, prec=60):
    getcontext().prec = prec
    return Decimal(x).exp()


def error_report():
    getcontext().prec = 60
    ln2 = Decimal(2).ln()
    # the two parts of ln 2: the sum is ln 2 to 1e-25, the first has its low 20 mantissa bits zero (so k * LN2_HI is exact for |k| < 2^12), log2(e) is right to 1e-16
    assert abs(Decimal(LN2_HI) + Decimal(LN2_LO) - ln2) < Decimal("1e-25"), "LN2_HI + LN2_LO"
    assert struct.unpack("<Q", struct.pack("<d", LN2_HI))[0] & 0xFFFFF == 0, "LN2_HI low bits"
    assert abs(Decimal(LOG2E) - Decimal(1) / ln2) < Decimal("1e-16"), "LOG2E"
    print("constants: LN2_HI + LN2_LO = ln 2 to 1e-25, LN2_HI has 32 significant bits, LOG2E is right to 1e-16")
    xs = exp_inputs(20000) + [f32(v / 100.0) for v in range(-10300, 8873, 7)]
    worst = (0.0, None)
    worst_sub = (0.0, None)
    n_norm = n_sub = 0
    n_one_ulp = 0
    least_normal = 2.0 ** -126
    for x in xs:
        if x != x or x <= C_LO or x >= C_HI:
            continue
        ref = decimal_exp(x)
        got = exp32(x)
        if got == INF:
            continue
        exact = ref
        if exact >= Decimal(least_normal):
            rel = abs((Decimal(got) - exact) / exact)
            n_norm += 1
            if rel > worst[0]:
                worst = (float(rel), x)
        else:
            # subnormal band: error in units of the spacing of subnormals (2^-149)
            err = abs(Decimal(got) - exact) / Decimal(2.0 ** -149)
            n_sub += 1
            if float(err) > worst_sub[0]:
                worst_sub = (float(err), x)
        # one ulp of the correctly rounded F32 of the exact value
        cr = f32(float(ref)) if exact >= Decimal(least_normal) else None
        if cr is not None and got != cr:
            n_one_ulp += 1
    print(f"exp: {n_norm} normal results, maximum relative error {worst[0]:.4e} at x={worst[1]!r}; half an F32 ulp is {2.0 ** -24:.4e}")
    print(f"exp: {n_one_ulp} of them differ from the correctly rounded F32")
    print(f"exp: {n_sub} subnormal results, maximum error {worst_sub[0]:.4f} of the least subnormal (2^-149) at x={worst_sub[1]!r}")
    assert worst[0] < 6.0e-8, worst
    assert worst_sub[0] <= 0.5001, worst_sub
    # the dot product against exact rational arithmetic: the relative error of the contract's order against the exact value of the same blocks
    from fractions import Fraction
    w = make_w(8, 8, 512, 99, 0, 0)
    act = make_act(0, 512, 100)
    got = matvec(8, w, 8, 512, act)
    rb = 512 // 32 * 34
    worst_dot = 0.0
    for r in range(8):
        ex = Fraction(0)
        mag = Fraction(0)
        for b in range(16):
            o = r * rb + b * 34
            wd = Fraction(f16_to_f32(w[o] | (w[o + 1] << 8)))
            isum = sum((w[o + 2 + j] - 256 if w[o + 2 + j] >= 128 else w[o + 2 + j]) * act[1][b * 32 + j] for j in range(32))
            t = Fraction(isum) * wd * Fraction(act[0][b])
            ex += t
            mag += abs(t)
        worst_dot = max(worst_dot, float(abs(Fraction(got[r]) - ex) / mag))
    print(f"q8 dot: error against the exact sum of 16 blocks, relative to the sum of the absolute terms: {worst_dot:.3e} (the bound for 16 sequential F32 additions and 2 products is {17 * 2.0 ** -24:.3e})")


def kernels(n):
    """The lines of `quant_cases.sq kernels` (n rows of 1 to 7 blocks of each format; see the comment there): the model is the scalar loop, so there are no mismatches."""
    bodies = [0, 0, 0, 1, 2, 3]
    akinds = [0, 0, 1, 2]
    for g in (8, 2):
        out = []
        for i in range(n):
            nb = 1 + i % 7
            scales = 1 if i % 5 == 0 else 0
            w = make_w(g, 1, nb * 32, 5000 + i, scales, bodies[(i // 3) % 6])
            a = make_act(akinds[(i // 7) % 4], nb * 32, 6000 + i)
            out.append(dot(g, w, 0, a, nb))
        print(f"kernels {'q8' if g == 8 else 'q4'} {n} mismatches 0 out {digest(out)}")


if __name__ == "__main__":
    sys.stdout.reconfigure(newline="\n")
    if len(sys.argv) > 1 and sys.argv[1] == "--error":
        error_report()
    elif len(sys.argv) > 1 and sys.argv[1] in ("kernels", "kernels_small"):
        kernels(10000 if sys.argv[1] == "kernels" else 1000)
    else:
        lines(len(sys.argv) > 1 and sys.argv[1] == "full")
