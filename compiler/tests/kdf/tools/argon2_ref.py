#!/usr/bin/env python3
"""Argon2 (RFC 9106) in pure Python, written from the text of the RFC and sharing no code with std.crypto.
It is the second implementation that `gen_cases.py` falls back on when the `cryptography` package (OpenSSL's Argon2) is not installed: it reads the
reference set as the RFC describes it (a set of blocks, a position in it) rather than as the C reference's index arithmetic. Slow: use it for m <= 512 KiB.
Run the file itself to check it against the three vectors of RFC 9106 section 5."""
import hashlib
import struct

M64 = (1 << 64) - 1


def le32(x):
    return struct.pack("<I", x)


def h_prime(t, x):
    """H' of RFC 9106 3.3: t bytes."""
    def b2(data, n):
        return hashlib.blake2b(data, digest_size=n).digest()
    if t <= 64:
        return b2(le32(t) + x, t)
    r = -(-t // 32) - 2
    v = b2(le32(t) + x, 64)
    out = [v[:32]]
    for _ in range(2, r + 1):
        v = b2(v, 64)
        out.append(v[:32])
    out.append(b2(v, t - 32 * r))
    return b"".join(out)


def rotr(x, n):
    return ((x >> n) | (x << (64 - n))) & M64


def gb(v, a, b, c, d):
    def mul(x, y):
        return (x + y + 2 * (x & 0xFFFFFFFF) * (y & 0xFFFFFFFF)) & M64
    v[a] = mul(v[a], v[b]); v[d] = rotr(v[d] ^ v[a], 32)
    v[c] = mul(v[c], v[d]); v[b] = rotr(v[b] ^ v[c], 24)
    v[a] = mul(v[a], v[b]); v[d] = rotr(v[d] ^ v[a], 16)
    v[c] = mul(v[c], v[d]); v[b] = rotr(v[b] ^ v[c], 63)


def perm(v):
    gb(v, 0, 4, 8, 12); gb(v, 1, 5, 9, 13); gb(v, 2, 6, 10, 14); gb(v, 3, 7, 11, 15)
    gb(v, 0, 5, 10, 15); gb(v, 1, 6, 11, 12); gb(v, 2, 7, 8, 13); gb(v, 3, 4, 9, 14)


def compress(x, y):
    """G(X, Y) of RFC 9106 3.5: the two blocks are lists of 128 words."""
    r = [a ^ b for a, b in zip(x, y)]
    q = list(r)
    # q is an 8 x 8 matrix of 16-byte registers (two words each): rows first, then columns
    for i in range(8):
        v = q[16 * i:16 * i + 16]
        perm(v)
        q[16 * i:16 * i + 16] = v
    for i in range(8):
        idx = [2 * i + 16 * k + j for k in range(8) for j in range(2)]
        v = [q[k] for k in idx]
        perm(v)
        for k, val in zip(idx, v):
            q[k] = val
    return [a ^ b for a, b in zip(q, r)]


def argon2(typ, password, salt, m, t, p, tag_len, secret=b"", ad=b""):
    h0 = hashlib.blake2b(le32(p) + le32(tag_len) + le32(m) + le32(t) + le32(0x13) + le32(typ) + le32(len(password)) + password
                         + le32(len(salt)) + salt + le32(len(secret)) + secret + le32(len(ad)) + ad, digest_size=64).digest()
    mp = 4 * p * (m // (4 * p))
    q = mp // p
    seg = q // 4
    lanes = [[None] * q for _ in range(p)]
    for i in range(p):
        for j in range(2):
            lanes[i][j] = list(struct.unpack("<128Q", h_prime(1024, h0 + le32(j) + le32(i))))
    for pas in range(t):
        for sl in range(4):
            # every lane of a slice reads the slices before it, never the same slice of another lane
            for lane in range(p):
                indep = typ == 1 or (typ == 2 and pas == 0 and sl < 2)
                counter = 0
                addr = None
                for idx in range(seg):
                    col = sl * seg + idx
                    if pas == 0 and col < 2:
                        continue
                    prev = lanes[lane][(col - 1) % q]
                    if indep:
                        if addr is None or idx % 128 == 0 or (pas == 0 and sl == 0 and idx == 2):
                            counter += 1
                            inp = [pas, lane, sl, mp, t, typ, counter] + [0] * 121
                            addr = compress([0] * 128, compress([0] * 128, inp))
                        rnd = addr[idx % 128]
                    else:
                        rnd = prev[0]
                    j1, j2 = rnd & 0xFFFFFFFF, rnd >> 32
                    ref_lane = lane if (pas == 0 and sl == 0) else j2 % p
                    # the reference set: the blocks of ref_lane that are finished and may be read, in the order the position counts them
                    if pas == 0:
                        if ref_lane == lane:
                            window = [c for c in range(sl * seg + idx) if c != (col - 1) % q]
                        else:
                            window = [c for c in range(sl * seg) if not (idx == 0 and c == sl * seg - 1)]
                        start = 0
                    else:
                        first = ((sl + 1) % 4) * seg
                        window = [(first + c) % q for c in range(q - seg)]
                        if ref_lane == lane:
                            window += [(sl * seg + c) for c in range(idx)]
                        if idx == 0:
                            window = [c for c in window if c != (col - 1) % q]
                        elif ref_lane == lane:
                            window = [c for c in window if c != (col - 1) % q]
                        start = 0
                    size = len(window)
                    x = (j1 * j1) >> 32
                    y = (size * x) >> 32
                    z = size - 1 - y
                    ref = lanes[ref_lane][window[z]] if pas == 0 else lanes[ref_lane][window[z]]
                    new = compress(prev, ref)
                    if pas > 0:
                        new = [a ^ b for a, b in zip(new, lanes[lane][col])]
                    lanes[lane][col] = new
    final = [0] * 128
    for lane in range(p):
        final = [a ^ b for a, b in zip(final, lanes[lane][q - 1])]
    return h_prime(tag_len, struct.pack("<128Q", *final))


if __name__ == "__main__":
    args = (bytes([1]) * 32, bytes([2]) * 16, 32, 3, 4, 32, bytes([3]) * 8, bytes([4]) * 12)
    want = {
        0: "512b391b6f1162975371d30919734294f868e3be3984f3c1a13a4db9fabe4acb",
        1: "c814d9d1dc7f37aa13f0d77f2494bda1c8de6b016dd388d29952a4c4672b6ce8",
        2: "0d640df58d78766c08c037a34a8b53c9d01ef0452d75b65eb52520e96b01e659",
    }
    for typ in (0, 1, 2):
        got = argon2(typ, *args).hex()
        print(typ, got == want[typ])
        assert got == want[typ]
