"""A reference of Ed25519 in plain Python integers, written after RFC 8032 section 6 (affine points, no tricks), used by
`gen_cases.py` for the verdicts of the cases that OpenSSL decides differently by design (small-order keys) and to build
points of small order and keys of mixed order, which no library offers."""
p = 2**255 - 19
L = 2**252 + 27742317777372353535851937790883648493
d = (-121665 * pow(121666, p - 2, p)) % p
I = pow(2, (p - 1) // 4, p)
O = (0, 1)


def add(P, Q):
    x1, y1 = P
    x2, y2 = Q
    t = d * x1 * x2 * y1 * y2 % p
    x3 = (x1 * y2 + x2 * y1) * pow(1 + t, p - 2, p) % p
    y3 = (y1 * y2 + x1 * x2) * pow(1 - t, p - 2, p) % p
    return (x3, y3)


def neg(P):
    return ((-P[0]) % p, P[1])


def mul(k, P):
    R = O
    while k > 0:
        if k & 1:
            R = add(R, P)
        P = add(P, P)
        k >>= 1
    return R


def encode(P):
    return int.to_bytes(P[1] | ((P[0] & 1) << 255), 32, "little")


def recover_x(y, sign):
    if y >= p:
        return None
    x2 = (y * y - 1) * pow(d * y * y + 1, p - 2, p) % p
    if x2 == 0:
        return None if sign else 0
    x = pow(x2, (p + 3) // 8, p)
    if (x * x - x2) % p != 0:
        x = x * I % p
    if (x * x - x2) % p != 0:
        return None
    if (x & 1) != sign:
        x = p - x
    return x


def decode(s):
    """RFC 8032 5.1.3: None when y >= p, when no x exists, or for x = 0 with the sign bit set."""
    if len(s) != 32:
        return None
    y = int.from_bytes(s, "little")
    sign = y >> 255
    y &= (1 << 255) - 1
    x = recover_x(y, sign)
    return None if x is None else (x, y)


gy = 4 * pow(5, p - 2, p) % p
B = (recover_x(gy, 0), gy)


def h512(*parts):
    import hashlib
    return int.from_bytes(hashlib.sha512(b"".join(parts)).digest(), "little")


def small_order(P):
    return mul(8, P) == O


def verify(pk, msg, sig):
    """The strict rule of `crypto.ed25519_verify`: lengths; S < L; A and R decoded (canonical, on the curve); A not of
    small order; the cofactorless equation [S]B = R + [k]A."""
    if len(pk) != 32 or len(sig) != 64:
        return False
    A = decode(pk)
    R = decode(sig[:32])
    S = int.from_bytes(sig[32:], "little")
    if A is None or R is None or S >= L or small_order(A):
        return False
    k = h512(sig[:32], pk, msg) % L
    return mul(S, B) == add(R, mul(k, A))


def public(seed):
    import hashlib
    h = hashlib.sha512(seed).digest()
    a = int.from_bytes(h[:32], "little")
    a &= (1 << 254) - 8
    a |= 1 << 254
    return a, h[32:]
