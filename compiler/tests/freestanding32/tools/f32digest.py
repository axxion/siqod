"""The Python mirror of compiler/tests/freestanding32/f32.sq: the same operands and digests from the exact reference (f32ref), no Siqod code involved."""
import sys
sys.path.insert(0, '.')
import f32ref as R, vectors

M64 = (1 << 64) - 1
EDGE = vectors.EDGE[:32]


def s64(x):
    x &= M64
    return x - (1 << 64) if x >> 63 else x


def nxt(x):
    y = x
    y = s64(y ^ (y << 13))
    y = s64(y ^ (y >> 7))
    y = s64(y ^ (y << 17))
    return y


def mix(h, v):
    return s64((h << 5) ^ (h >> 3) ^ v)


def operand(r):
    bits = (r >> 16) & 0xFFFFFFFF
    k = (r >> 8) & 7
    if k in (0, 1):
        return bits
    if k == 2:
        return (bits & 0x807FFFFF) | ((100 + ((bits >> 23) & 63)) << 23)
    if k == 3:
        return (bits & 0x807FFFFF) | (((bits >> 23) & 3) << 23)
    if k == 4:
        return (bits & 0x807FFFFF) | (((((bits >> 23) & 7) + 250) & 255) << 23)
    if k == 5:
        return R.from_int((bits & 2047) - 1024)
    if k == 6:
        return EDGE[(bits >> 8) & 31]
    return (bits & 0x807FFFFF) | ((120 + ((bits >> 23) & 15)) << 23)


def canon(b):
    return R.NAN if R.isnan(b) else b


def second(r, a):
    sel = (r >> 4) & 7
    low = (r >> 24) & 4194303
    ab = canon(a)
    if sel == 0:
        return ab ^ low
    if sel == 1:
        return ab ^ 0x80000000 ^ low
    if sel == 2:
        return ab ^ 0x80000000
    return operand(r)


def cmp_(h, a, b):
    r = h
    if R.lt(a, b): r = mix(r, 1)
    if R.le(a, b): r = mix(r, 2)
    if R.lt(b, a): r = mix(r, 3)
    if R.le(b, a): r = mix(r, 4)
    if R.eq(a, b): r = mix(r, 5)
    if not R.eq(a, b): r = mix(r, 6)
    return r


def integer(r):
    return r >> ((r >> 8) & 63)


def from_ints(h, v):
    r = h
    r = mix(r, canon(R.from_int(v)))
    r = mix(r, R.from_int(((v & 0xFFFFFFFF) - 2147483648)))
    r = mix(r, R.from_int(v & 0xFFFFFFFF))
    r = mix(r, R.from_int((v & 65535) - 32768))
    r = mix(r, R.from_int(v & 65535))
    r = mix(r, R.from_int((v & 255) - 128))
    r = mix(r, R.from_int(v & 255))
    return r


def fl(b):
    return R.float_of(b)


def to_ints(h, x):
    r = h
    if R.isnan(x):
        return r
    f = fl(x)
    t = None
    def trunc():
        v, ok = R.to_int(x)
        return v
    if f >= -2.0**63 and f < 2.0**63:
        r = mix(r, trunc())
    if f >= -2.0**31 and f < 2.0**31:
        r = mix(r, trunc())
    if f > -1.0 and f < 2.0**32:
        r = mix(r, trunc())
    if f > -32769.0 and f < 32768.0:
        r = mix(r, trunc())
    if f > -1.0 and f < 65536.0:
        r = mix(r, trunc())
    if f > -129.0 and f < 128.0:
        r = mix(r, trunc())
    if f > -1.0 and f < 256.0:
        r = mix(r, trunc())
    return r


def step(g, a, b, n, h):
    r = h
    if g == 0:
        r = mix(r, R.add(a, b))
        r = mix(r, R.sub(a, b))
    elif g == 1:
        r = mix(r, R.mul(a, b))
    elif g == 2:
        r = mix(r, R.div(a, b))
    elif g == 3:
        r = mix(r, R.sqrt(a))
        r = mix(r, canon(a ^ 0x80000000))
        r = mix(r, canon(a) & 0x7FFFFFFF)
    elif g == 4:
        r = cmp_(r, a, b)
    elif g == 5:
        r = from_ints(r, integer(n))
    elif g == 6:
        r = to_ints(r, a)
        r = to_ints(r, R.sqrt(R.mul(a, b)))
    else:
        c = R.div(R.add(R.mul(a, b), b), R.sub(a, b))
        r = mix(r, c)
        r = mix(r, R.sub(R.mul(c, a), b))
    return r


def run(g, count):
    s = 1234567 + g
    h = 1469598103
    for i in range(count):
        s = nxt(s)
        a = operand(s)
        s = nxt(s)
        b = second(s, a)
        s = nxt(s)
        h = step(g, a, b, s, h)
    return h


if __name__ == '__main__':
    count = int(sys.argv[1])
    for g in range(8):
        print('%016x' % (run(g, count) & M64), flush=True)
