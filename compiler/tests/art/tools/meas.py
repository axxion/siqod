import os
import sys, random, math
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import mpmath as mp
import proto as P

mp.mp.prec = 300


def ulp_of(v):
    """spacing of doubles at v (v a float)."""
    if v == 0 or v != v:
        return 2.0 ** -1074
    m, e = math.frexp(abs(v))
    return max(math.ldexp(1.0, e - 53), 2.0 ** -1074)


def measure(fn, ref, inputs, label=''):
    """max error in ulps (continuous, vs exact) and max bit distance from correctly rounded."""
    worst = 0.0
    wx = None
    worst_bits = 0
    for x in inputs:
        got = fn(*x) if isinstance(x, tuple) else fn(x)
        ex = ref(*[mp.mpf(a) for a in x]) if isinstance(x, tuple) else ref(mp.mpf(x))
        if isinstance(ex, mp.mpc):
            continue
        try:
            cr = float(ex)
        except OverflowError:
            cr = P.INF
        if got != got and cr != cr:
            continue
        if got == cr:
            continue
        if cr in (P.INF, -P.INF) or got in (P.INF, -P.INF):
            bd = abs(P.bits(got) - P.bits(cr))
            if bd > worst_bits:
                worst_bits = bd
                wx = x
            continue
        e = abs(mp.mpf(got) - ex) / ulp_of(cr)
        if e > worst:
            worst = float(e)
            wx = x
        bd = abs(P.bits(got) - P.bits(cr))
        if bd > worst_bits:
            worst_bits = bd
    print(f"{label:12s} max {worst:.3f} ulp  max bit distance {worst_bits}  at {wx}")
    return worst


def rnd_log(rng, lo, hi, n, signed=False):
    out = []
    for _ in range(n):
        v = math.exp(rng.uniform(math.log(lo), math.log(hi)))
        if signed and rng.random() < 0.5:
            v = -v
        out.append(v)
    return out


if __name__ == '__main__':
    rng = random.Random(1)
    N = int(sys.argv[1]) if len(sys.argv) > 1 else 3000
    xs = rnd_log(rng, 1e-6, 1.6e6, N, True) + [rng.uniform(-10, 10) for _ in range(N)]
    # near multiples of pi/2
    for k in range(1, 400):
        a = k * math.pi / 2
        xs += [a, math.nextafter(a, 0), math.nextafter(a, 1e9)]
    xs += [10.0 ** 5 * math.pi / 2, 1647099.0]
    measure(P.sin, mp.sin, xs, 'sin')
    measure(P.cos, mp.cos, xs, 'cos')
    measure(P.tan, mp.tan, xs, 'tan')
