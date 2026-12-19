"""Operand streams: exhaustive edge classes and seeded random pairs of several kinds."""
import random

EDGE = [0x00000000, 0x80000000, 0x00000001, 0x80000001, 0x007FFFFF, 0x807FFFFF, 0x00800000, 0x80800000, 0x00800001, 0x3F800000, 0xBF800000, 0x3F800001,
        0x3F7FFFFF, 0x40000000, 0xC0000000, 0x40400000, 0x3F000000, 0x7F7FFFFF, 0xFF7FFFFF, 0x7F800000, 0xFF800000, 0x7FC00000, 0xFFC00000, 0x7F800001,
        0xFF800001, 0x7FBFFFFF, 0x7FFFFFFF, 0xFFFFFFFF, 0x4B000000, 0x4B000001, 0x4AFFFFFF, 0x4B800000, 0x34000000, 0x33800000, 0x33FFFFFF, 0x33800001,
        0x00400000, 0x00000002, 0x00000003, 0x7F000000, 0x7E800000, 0x3FFFFFFF, 0x3F800002, 0x3DCCCCCD, 0x40490FDB, 0x5F000000, 0xDF000000, 0x5F7FFFFF,
        0x5EFFFFFF, 0x4EFFFFFF, 0x4F000000, 0xCF000000, 0xCF000001, 0x4F7FFFFF, 0x4F800000, 0x0000FFFF, 0x00010000, 0x7F7FFFFE, 0x1F800000, 0x5E800000]


def operand(rnd):
    k = rnd.randrange(10)
    if k == 0:
        return rnd.getrandbits(32)
    if k == 1:
        return (rnd.getrandbits(1) << 31) | ((120 + rnd.randrange(16)) << 23) | rnd.getrandbits(23)
    if k == 2:
        return (rnd.getrandbits(1) << 31) | (rnd.randrange(3) << 23) | rnd.getrandbits(23)
    if k == 3:
        return (rnd.getrandbits(1) << 31) | ((252 + rnd.randrange(3)) << 23) | rnd.getrandbits(23)
    if k == 4:
        return (rnd.getrandbits(1) << 31) | ((1 + rnd.randrange(254)) << 23) | rnd.getrandbits(23)
    if k == 5:
        return (rnd.getrandbits(1) << 31) | ((127 + rnd.randrange(-24, 25)) << 23) | (rnd.getrandbits(23) & ~((1 << rnd.randrange(0, 23)) - 1))
    if k == 6:
        return rnd.choice(EDGE)
    if k == 7:
        n = rnd.randrange(-1000, 1000)
        import struct
        return struct.unpack('<I', struct.pack('<f', float(n)))[0]
    if k == 8:
        return (rnd.getrandbits(1) << 31) | ((rnd.randrange(100, 160)) << 23) | (rnd.getrandbits(23) & 0x7FF000)
    return (rnd.getrandbits(1) << 31) | (rnd.getrandbits(8) << 23) | rnd.getrandbits(23)


def pair(rnd):
    a = operand(rnd)
    k = rnd.randrange(8)
    if k == 0:
        # same exponent, near-equal magnitudes (cancellation)
        b = a ^ (rnd.getrandbits(rnd.randrange(1, 24)))
        if rnd.randrange(2):
            b ^= 0x80000000
        return a, b
    if k == 1:
        # exponent one apart
        e = (a >> 23) & 255
        e2 = min(255, max(0, e + rnd.choice((-2, -1, 1, 2))))
        return a, (a & 0x80000000 ^ (rnd.getrandbits(1) << 31)) | (e2 << 23) | rnd.getrandbits(23)
    if k == 2:
        # product / quotient near the extremes
        e = (a >> 23) & 255
        e2 = max(0, min(255, 254 - e + rnd.randrange(-3, 4)))
        return a, (rnd.getrandbits(1) << 31) | (e2 << 23) | rnd.getrandbits(23)
    if k == 3:
        e = (a >> 23) & 255
        e2 = max(0, min(255, 127 + 127 - e + rnd.randrange(-2, 3)))
        return a, (rnd.getrandbits(1) << 31) | (e2 << 23) | rnd.getrandbits(23)
    return a, operand(rnd)


def pairs(seed, n):
    rnd = random.Random(seed)
    out = []
    for a in EDGE:
        for b in EDGE:
            out.append((a, b))
    while len(out) < n + len(EDGE) * len(EDGE):
        out.append(pair(rnd))
    return out


def ints(seed, n):
    rnd = random.Random(seed)
    out = [0, 1, -1, 2, -2, 3, 16777215, 16777216, 16777217, 16777219, -16777217, 2**31 - 1, 2**31, 2**31 + 1, -2**31, -2**31 - 1, 2**32 - 1, 2**32, 2**63 - 1, -2**63, -2**63 + 1,
           2**63 - 2**39, 2**63 - 2**40, 2**62, 2**62 + 1, 2**53, 2**53 + 1, 2**53 + 2, 2**53 + 3, 2**40 + 2**16, 2**40 + 2**16 + 1, 2**40 + 2**15 - 1, 2**40 + 2**15,
           2**40 + 2**15 + 1, 2**24 + 1, 2**24 + 3, 255, 256, 65535, 65536, -128, 127, 128, 12345678901234, -12345678901234]
    while len(out) < n:
        k = rnd.randrange(3)
        if k == 0:
            out.append(rnd.getrandbits(rnd.randrange(1, 64)) * rnd.choice((1, -1)))
        elif k == 1:
            out.append(rnd.randrange(-2**63, 2**63))
        else:
            m = rnd.getrandbits(24) << rnd.randrange(0, 40)
            out.append((m + rnd.randrange(-2, 3)) * rnd.choice((1, -1)) if m < 2**62 else m)
    return [max(-2**63, min(2**63 - 1, x)) for x in out]
