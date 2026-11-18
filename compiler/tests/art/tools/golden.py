"""The goldens of `std.math` (5.11a): the lines `src/main.sq` must print, from the Python mirror of the library
(`proto.py`), and the accuracy references of `ref.bin` from mpmath at 400 bits.

    python -I golden.py lines  > ../expected_math.txt    (the hash of every function's results, bit for bit)
    python -I golden.py ref    > ../ref/math.bin         (inputs and correctly rounded results, for the ulp check)
    python -I golden.py ulps [N]                         (maximum error in ulps over the first N (10,000) inputs of each function)

The inputs come from SplitMix64 and are built with integer operations only, exactly as `src/gen.sq` builds them, so
the two programs see the same bits. Nothing here is the library's own output: the library is checked against an
independent implementation of the same algorithms (bit for bit) and against correctly rounded values (in ulps).
"""
import math, os, struct, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto as P

M64 = (1 << 64) - 1


class Split:
    """SplitMix64."""

    def __init__(self, seed):
        self.s = seed & M64

    def next(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)


def f64(bits):
    return struct.unpack('<d', struct.pack('<Q', bits))[0]


def b64(x):
    return struct.unpack('<Q', struct.pack('<d', x))[0]


def make(u, flo, fhi, signed):
    frac = u & 0xFFFFFFFFFFFFF
    field = flo + ((u >> 52) & 0x7FF) % (fhi - flo + 1)
    bits = (field << 52) | frac
    if signed and (u >> 63) == 1:
        bits |= 1 << 63
    return f64(bits)


INF = float('inf')
NAN = float('nan')
EDGE = [0.0, -0.0, 1.0, -1.0, 0.5, -0.5, 2.0, 3.0, 0.25, INF, -INF, NAN, 5e-324, 1e-310, 2.2250738585072014e-308,
        1.7976931348623157e308, 3.141592653589793, 1.5707963267948966, 0.7853981633974483, 1e22, 1647099.0,
        1647099.5, 1e-10, 709.782712893384, 709.79, -745.1332191019412, -746.0, 1e300, 1e-300, 10.0, 100.0, 0.1]
EDGE_PAIR = EDGE[:12] + [2.5, 0.1, 10.0, 1e300, -3.0, 4.0]

# name, number of arguments
FUNCS = [('sin', 1), ('cos', 1), ('tan', 1), ('atan', 1), ('atan2', 2), ('exp', 1), ('log', 1), ('powf', 2),
         ('cbrt', 1), ('asin', 1), ('acos', 1)]


def impl(name):
    return {'sin': P.sin, 'cos': P.cos, 'tan': P.tan, 'atan': P.atan, 'atan2': P.atan2, 'exp': P.exp, 'log': P.log,
            'powf': P.pow_, 'cbrt': P.cbrt, 'asin': P.asin, 'acos': P.acos}[name]


def draw(fi, i, rng):
    """The arguments of input `i` of function number `fi`."""
    u = rng.next()
    if fi in (0, 1, 2):
        if i % 10 == 9:
            return (make(u, 1043, 2046, True),)
        return (make(u, 1023 - 40, 1023 + 20, True),)
    if fi == 3:
        return (make(u, 1023 - 40, 1023 + 75, True),)
    if fi == 4:
        v = rng.next()
        return (make(u, 1023 - 60, 1023 + 60, True), make(v, 1023 - 60, 1023 + 60, True))
    if fi == 5:
        return (make(u, 1023 - 60, 1023 + 9, True),)
    if fi == 6:
        if i % 10 < 7:
            return (make(u, 0, 2046, False),)
        return (make(u, 1021, 1024, False),)
    if fi == 7:
        v = rng.next()
        x = make(u, 1023 - 30, 1023 + 30, i % 8 == 0)
        if i % 4 == 0:
            y = float(((v >> 8) % 41) - 20)
        else:
            y = make(v, 1023 - 6, 1023 + 6, True)
        return (x, y)
    if fi == 8:
        return (make(u, 0, 2046, True),)
    return (make(u, 1023 - 60, 1023 + 1, True),)


def canon(r):
    return NAN if r != r else r


def mix(h, v):
    x = ((h ^ v) * 0x100000001B3) & M64
    return x ^ (x >> 29)


H0 = 0xCBF29CE484222325


def lines():
    out = []
    for fi, (name, nargs) in enumerate(FUNCS):
        f = impl(name)
        h = H0
        if nargs == 1:
            for a in EDGE:
                h = mix(h, b64(canon(f(a))))
        else:
            for a in EDGE_PAIR:
                for b in EDGE_PAIR:
                    h = mix(h, b64(canon(f(a, b))))
        out.append(f"{name} edge {h:016x}")
        rng = Split(1000 + fi)
        for i in range(10000):
            args = draw(fi, i, rng)
            h = mix(h, b64(canon(f(*args))))
            if i + 1 in (1000, 10000):
                out.append(f"{name} {i + 1} {h:016x}")
    return out


def refs():
    import mpmath as mp
    mp.mp.prec = 400
    R = {'sin': mp.sin, 'cos': mp.cos, 'tan': mp.tan, 'atan': mp.atan, 'atan2': mp.atan2, 'exp': mp.exp,
         'log': mp.log, 'powf': lambda a, b: mp.power(a, b), 'cbrt': lambda v: mp.cbrt(v) if v >= 0 else -mp.cbrt(-v), 'asin': mp.asin, 'acos': mp.acos}
    return R


def correct(ref, args):
    """The correctly rounded result, or None where the reference has no finite value or is subnormal."""
    import mpmath as mp
    try:
        v = ref(*[mp.mpf(a) for a in args])
    except (ValueError, ZeroDivisionError):
        return None
    if isinstance(v, mp.mpc) or v != v or abs(v) == mp.inf:
        return None
    if any(a == 0 for a in args) and len(args) == 2:
        return None  # mpmath has no signed zero
    if v != 0 and abs(v) < mp.mpf(2) ** -1021:
        return None
    if abs(v) >= mp.mpf(2) ** 1024:
        return None
    return float(v)


def ulps(got, want):
    def order(b):
        return -(b & 0x7FFFFFFFFFFFFFFF) if b >> 63 else b
    return abs(order(b64(got)) - order(b64(want)))


def write_ref():
    out = bytearray(b'ARTM')
    for fi, (name, nargs) in enumerate(FUNCS):
        R = refs()[name]
        rng = Split(5000 + fi)
        recs = []
        # a few special inputs the algorithms treat apart, then random ones
        pool = [(a,) for a in EDGE] if nargs == 1 else [(a, b) for a in EDGE_PAIR[:6] for b in EDGE_PAIR[:6]]
        for args in pool:
            w = correct(R, args)
            if w is not None and not any(a != a for a in args):
                recs.append((args, w))
        for i in range(400):
            args = draw(fi, i, rng)
            w = correct(R, args)
            if w is not None:
                recs.append((args, w))
        out += bytes([fi, nargs]) + struct.pack('<H', len(recs))
        for args, w in recs:
            for a in args:
                out += struct.pack('<d', a)
            out += struct.pack('<d', w)
    sys.stdout.buffer.write(bytes(out))


def report_ulps(n_inputs=10000):
    import mpmath as mp
    mp.mp.prec = 400
    for fi, (name, nargs) in enumerate(FUNCS):
        f = impl(name)
        R = refs()[name]
        rng = Split(1000 + fi)
        worst = 0
        at = None
        n = 0
        for i in range(n_inputs):
            args = draw(fi, i, rng)
            w = correct(R, args)
            if w is None:
                continue
            n += 1
            d = ulps(f(*args), w)
            if d > worst:
                worst, at = d, args
        print(f"{name:6s} {n:6d} compared, max {worst} ulp from correctly rounded, at {at}")


if __name__ == '__main__':
    cmd = sys.argv[1] if len(sys.argv) > 1 else 'lines'
    if cmd == 'lines':
        print("\n".join(lines()))
    elif cmd == 'ref':
        write_ref()
    elif cmd == 'ulps':
        report_ulps(int(sys.argv[2]) if len(sys.argv) > 2 else 10000)
