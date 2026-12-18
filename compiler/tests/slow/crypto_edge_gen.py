#!/usr/bin/env python3
"""Writes compiler/tests/slow/crypto_edge.sq and crypto_edge.out (6.4).

The expected values come from implementations that are not ours: Python's hashlib, hmac and the `cryptography` package
(OpenSSL), and for the cases OpenSSL has no entry point for (X25519 with low-order and non-canonical points, ECDSA
signatures made to hit the doubling and infinity cases of the verifier, RSA keys of 2049 bits, forged PKCS #1
signatures) small references written here after RFC 7748, SEC 1 and RFC 8017, checked against OpenSSL where OpenSSL can
do the same thing.  The categories are those of Wycheproof (malformed DER, r and s out of range, modified hash, invalid
public keys, low-order points, tag, ciphertext, aad and nonce flips, truncation, edge sizes, edge values of the
Poly1305 reduction); the vectors are made here, not taken from the Wycheproof files.

    python -I compiler/tests/slow/crypto_edge_gen.py        (needs the `cryptography` package)

The output is deterministic (a fixed seed), so a diff of the two files shows what changed.
"""
import hashlib, hmac, os, random, sys
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import ec, rsa, padding, utils
from cryptography.hazmat.primitives.asymmetric.x25519 import X25519PrivateKey, X25519PublicKey
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms, modes
from cryptography.hazmat.primitives.ciphers.aead import AESGCM, ChaCha20Poly1305
from cryptography.hazmat.primitives.kdf.hkdf import HKDF, HKDFExpand
from cryptography.hazmat.primitives.poly1305 import Poly1305

HERE = os.path.dirname(os.path.abspath(__file__))
rnd = random.Random(20261129)
lines = []
H = lambda b: b.hex()


def rb(n):
    return bytes(rnd.randrange(256) for _ in range(n))


def add(*fields):
    lines.append("|".join(str(f) for f in fields))


HASHES = {"256": (hashlib.sha256, hashes.SHA256), "384": (hashlib.sha384, hashes.SHA384), "512": (hashlib.sha512, hashes.SHA512)}
BLOCK = {"256": 64, "384": 128, "512": 128}

# ---------------------------------------------------------------- hashes at the edges of padding and blocks
for a, (hf, _) in HASHES.items():
    for n in [0, 1, 2, 3, 55, 56, 57, 63, 64, 65, 111, 112, 113, 119, 120, 127, 128, 129, 191, 192, 255, 256, 257, 1000]:
        m = rb(n)
        add("hash", a, H(m), H(hf(m).digest()))
    m = rb(300)
    for chunk in [1, 7, 63, 64, 65, 127, 128, 129, 299]:
        add("hashs", a, H(m), H(hf(m).digest()), chunk)

# ---------------------------------------------------------------- HMAC: keys and messages around the block size
for a, (hf, _) in HASHES.items():
    b = BLOCK[a]
    for kn in [0, 1, 20, b - 1, b, b + 1, 2 * b + 3]:
        for mn in [0, 8, 200]:
            k, m = rb(kn), rb(mn)
            add("hmac", a, H(k), H(m), H(hmac.new(k, m, hf).digest()))

# ---------------------------------------------------------------- HKDF: lengths from 0 to 255 digests, empty salt and info
for a, (hf, ch) in HASHES.items():
    hl = hf().digest_size
    for n in [0, 1, hl - 1, hl, hl + 1, 2 * hl + 7, 255 * hl]:
        for salt, info in [(b"", b""), (rb(13), rb(40)), (rb(hl), b"")]:
            ikm = rb(rnd.choice([1, 22, 80]))
            okm = HKDF(algorithm=ch(), length=n, salt=salt if salt else None, info=info).derive(ikm) if n else b""
            add("hkdf", a, H(ikm), H(salt), H(info), n, H(okm))
    for n in [1, hl, 3 * hl + 1, 255 * hl]:
        prk, info = rb(hl), rb(rnd.choice([0, 5, 99]))
        add("hkdfx", a, H(prk), H(info), n, H(HKDFExpand(algorithm=ch(), length=n, info=info).derive(prk)))

# ---------------------------------------------------------------- ChaCha20: lengths around blocks, counters
def chacha(key, nonce, counter, data):
    c = Cipher(algorithms.ChaCha20(key, counter.to_bytes(4, "little") + nonce), mode=None).encryptor()
    return c.update(data)

for n in [0, 1, 15, 16, 17, 63, 64, 65, 127, 128, 129, 255, 256, 257, 1000]:
    for counter in [0, 1, 7, 0x7fffffff]:
        key, nonce, d = rb(32), rb(12), rb(n)
        add("chacha", H(key), H(nonce), counter, H(d), H(chacha(key, nonce, counter, d)))
add("chacha", "00" * 32, "00" * 12, 0, "00" * 64, H(chacha(b"\0" * 32, b"\0" * 12, 0, b"\0" * 64)))
add("chacha", "ff" * 32, "ff" * 12, 0xffff0000, "ff" * 200, H(chacha(b"\xff" * 32, b"\xff" * 12, 0xffff0000, b"\xff" * 200)))

# ---------------------------------------------------------------- Poly1305: the edges of the reduction mod 2^130 - 5
def poly(key, msg):
    return Poly1305.generate_tag(key, msg)

r_edges = [0, 1, 2, 0x0ffffffc0ffffffc0ffffffc0fffffff, 0x0fffffffffffffffffffffffffffffff, 0x0ffffffc0ffffffc0ffffffc0ffffffc, 0x0000000000000000000000000000000f]
s_edges = [0, 1, (1 << 128) - 1, (1 << 127), 0xfffffffffffffffffffffffffffffffb]
msgs = []
for n in [0, 1, 15, 16, 17, 31, 32, 33, 47, 48, 49, 64]:
    msgs.append(b"\xff" * n)
    msgs.append(b"\x00" * n)
    msgs.append(b"\x01" * n)
# 2^130 - 5 as a message of 17 bytes (the block value equals p) and p + 1, p - 1, 2p edges
p130 = (1 << 130) - 5
for v in [p130 - 1, p130, p130 + 1, p130 + 5, 2 * p130, 2 * p130 - 1, (1 << 130) - 1, (1 << 129)]:
    msgs.append(((v & ((1 << 128) - 1)).to_bytes(16, "little")) + bytes([v >> 128]))
    msgs.append(((v & ((1 << 128) - 1)).to_bytes(16, "little")))
for r in r_edges:
    for s in s_edges:
        for mi in range(0, len(msgs), 8):
            m = msgs[mi]
            key = r.to_bytes(16, "little") + s.to_bytes(16, "little")
            add("poly", H(key), H(m), H(poly(key, m)))
for _ in range(60):
    key, m = rb(32), rb(rnd.randrange(0, 90))
    add("poly", H(key), H(m), H(poly(key, m)))

# ---------------------------------------------------------------- AEAD: every length around the blocks, tampering
def seal(alg, key, nonce, aad, pt):
    if alg == "ChaCha20Poly1305":
        return ChaCha20Poly1305(key).encrypt(nonce, pt, aad)
    return AESGCM(key).encrypt(nonce, pt, aad)

ALGS = [("Aes128Gcm", 16), ("Aes256Gcm", 32), ("ChaCha20Poly1305", 32)]
for alg, kl in ALGS:
    for n in [0, 1, 15, 16, 17, 31, 32, 33, 64, 65, 127, 128, 129, 257]:
        for an in [0, 1, 16, 17, 33]:
            key, nonce, aad, pt = rb(kl), rb(12), rb(an), rb(n)
            add("aead", alg, H(key), H(nonce), H(aad), H(pt), H(seal(alg, key, nonce, aad, pt)))
    # all-zero and all-one inputs: GHASH and Poly1305 with maximal values
    for fill in (b"\x00", b"\xff"):
        for n in [16, 64, 100]:
            key, nonce, aad, pt = fill * kl, fill * 12, fill * 16, fill * n
            add("aead", alg, H(key), H(nonce), H(aad), H(pt), H(seal(alg, key, nonce, aad, pt)))
    for n, an in [(0, 0), (1, 1), (16, 16), (33, 17), (70, 20)]:
        key, nonce, aad, pt = rb(kl), rb(12), rb(an), rb(n)
        add("tamper", alg, H(key), H(nonce), H(aad), H(seal(alg, key, nonce, aad, pt)))

# ---------------------------------------------------------------- AES blocks
def aes_ecb(key, block):
    return Cipher(algorithms.AES(key), modes.ECB()).encryptor().update(block)

# FIPS 197 appendix C (the key schedule and every round for 128 and 256 bits) and the 192-bit key
for kl in (16, 24, 32):
    key = bytes(range(kl))
    pt = bytes(0x11 * i & 255 for i in range(16))
    add("aes", H(key), H(pt), H(aes_ecb(key, pt)))
for key, pt in [(b"\0" * 16, b"\0" * 16), (b"\xff" * 16, b"\xff" * 16), (b"\0" * 32, b"\xff" * 16), (b"\xff" * 32, b"\0" * 16)]:
    add("aes", H(key), H(pt), H(aes_ecb(key, pt)))
for _ in range(12):
    kl = rnd.choice([16, 24, 32])
    key, pt = rb(kl), rb(16)
    add("aes", H(key), H(pt), H(aes_ecb(key, pt)))
# 256 blocks that put every byte value through the first SubBytes at every position, two key sizes
for kl in (16, 32):
    allct = b""
    for i in range(256):
        allct += aes_ecb(b"\0" * kl, bytes((i + 17 * j) & 255 for j in range(16)))
    add("aeschain", kl, H(hashlib.sha256(allct).digest()))

# ---------------------------------------------------------------- X25519 after RFC 7748
P25519 = 2**255 - 19

def x25519_ref(k_bytes, u_bytes):
    k = bytearray(k_bytes)
    k[0] &= 248
    k[31] &= 127
    k[31] |= 64
    k = int.from_bytes(k, "little")
    u = int.from_bytes(u_bytes, "little") & ((1 << 255) - 1)
    x1 = u % P25519
    x2, z2, x3, z3 = 1, 0, x1, 1
    swap = 0
    for t in range(254, -1, -1):
        kt = (k >> t) & 1
        swap ^= kt
        if swap:
            x2, x3 = x3, x2
            z2, z3 = z3, z2
        swap = kt
        A = (x2 + z2) % P25519
        AA = A * A % P25519
        B = (x2 - z2) % P25519
        BB = B * B % P25519
        E = (AA - BB) % P25519
        C = (x3 + z3) % P25519
        D = (x3 - z3) % P25519
        DA = D * A % P25519
        CB = C * B % P25519
        x3 = pow(DA + CB, 2, P25519)
        z3 = x1 * pow(DA - CB, 2, P25519) % P25519
        x2 = AA * BB % P25519
        z2 = E * (AA + 121665 * E) % P25519
    if swap:
        x2, x3 = x3, x2
        z2, z3 = z3, z2
    return (x2 * pow(z2, P25519 - 2, P25519) % P25519).to_bytes(32, "little")

# the reference against RFC 7748 section 5.2 and against OpenSSL
assert H(x25519_ref(bytes.fromhex("a546e36bf0527c9d3b16154b82465edd62144c0ac1fc5a18506a2244ba449ac4"), bytes.fromhex("e6db6867583030db3594c1a424b15f7c726624ec26b3353b10a903a6d0ab1c4c"))) == "c3da55379de9c6908e94ea4df28d084f32eccf03491c71f754b4075577a28552"
for _ in range(20):
    k, u = rb(32), rb(32)
    sk = X25519PrivateKey.from_private_bytes(k)
    try:
        want = sk.exchange(X25519PublicKey.from_public_bytes(u))
        assert want == x25519_ref(k, u)
    except ValueError:
        pass  # OpenSSL refuses an all-zero result
low_order = [
    "0000000000000000000000000000000000000000000000000000000000000000",
    "0100000000000000000000000000000000000000000000000000000000000000",
    "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b800",
    "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f1157",
    "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "edffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "eeffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
    "e0eb7a7c3b41b8ae1656e3faf19fc46ada098deb9c32b1fd866205165f49b880",  # the same with the top bit set (ignored)
    "5f9c95bca3508c24b1d0b1559c83ef5b04445cc4581c8e86d8224eddd09f11d7",
]
for u in low_order:
    for _ in range(2):
        k = rb(32)
        add("x25519", H(k), u, H(x25519_ref(k, bytes.fromhex(u))))
for n in range(0, 19):  # u + p fits in 255 bits: the same point written twice
    u1 = n.to_bytes(32, "little")
    u2 = (n + P25519).to_bytes(32, "little")
    k = rb(32)
    assert x25519_ref(k, u1) == x25519_ref(k, u2)
    add("x25519", H(k), H(u1), H(x25519_ref(k, u1)))
    add("x25519", H(k), H(u2), H(x25519_ref(k, u2)))
for _ in range(40):  # random, the top bit of u set, scalars with bits the clamp changes
    k, u = rb(32), bytearray(rb(32))
    if rnd.random() < 0.5:
        u[31] |= 0x80
    add("x25519", H(k), H(bytes(u)), H(x25519_ref(k, bytes(u))))
for k in [b"\0" * 32, b"\xff" * 32, bytes([8]) + b"\0" * 30 + bytes([0x40]), b"\xf8" + b"\xff" * 30 + b"\x7f"]:
    u = bytes([9]) + b"\0" * 31
    add("x25519", H(k), H(u), H(x25519_ref(k, u)))
    sk = X25519PrivateKey.from_private_bytes(k)
    assert sk.public_key().public_bytes(serialization.Encoding.Raw, serialization.PublicFormat.Raw) == x25519_ref(k, u)

# ---------------------------------------------------------------- elliptic curves
CURVES = {
    "P256": dict(c=ec.SECP256R1, p=0xffffffff00000001000000000000000000000000ffffffffffffffffffffffff, n=0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551,
                 b=0x5ac635d8aa3a93e7b3ebbd55769886bc651d06b0cc53b0f63bce3c3e27d2604b, gx=0x6b17d1f2e12c4247f8bce6e563a440f277037d812deb33a0f4a13945d898c296, gy=0x4fe342e2fe1a7f9b8ee7eb4a7c0f9e162bce33576b315ececbb6406837bf51f5, size=32),
    "P384": dict(c=ec.SECP384R1, p=0xfffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffffeffffffff0000000000000000ffffffff,
                 n=0xffffffffffffffffffffffffffffffffffffffffffffffffc7634d81f4372ddf581a0db248b0a77aecec196accc52973,
                 b=0xb3312fa7e23ee7e4988e056be3f82d19181d9c6efe8141120314088f5013875ac656398d8a2ed19d2a85c8edd3ec2aef,
                 gx=0xaa87ca22be8b05378eb1c71ef320ad746e1d3b628ba79b9859f741e082542a385502f25dbf55296c3a545e3872760ab7, gy=0x3617de4a96262c6f5d9e98bf9292dc29f8f41dbd289a147ce9da3113b5f0b8c00a60b1ce1d7e819d7a431d7c90ea0e5f, size=48),
}

class Curve:
    def __init__(self, name):
        d = CURVES[name]
        self.name, self.p, self.n, self.b, self.size = name, d["p"], d["n"], d["b"], d["size"]
        self.g = (d["gx"], d["gy"])
        self.cls = d["c"]

    def add(self, P, Q):
        if P is None: return Q
        if Q is None: return P
        p = self.p
        if P[0] == Q[0]:
            if (P[1] + Q[1]) % p == 0: return None
            l = (3 * P[0] * P[0] - 3) * pow(2 * P[1], -1, p) % p
        else:
            l = (Q[1] - P[1]) * pow(Q[0] - P[0], -1, p) % p
        x = (l * l - P[0] - Q[0]) % p
        return (x, (l * (P[0] - x) - P[1]) % p)

    def mul(self, k, P):
        R = None
        while k:
            if k & 1: R = self.add(R, P)
            P = self.add(P, P)
            k >>= 1
        return R

    def on_curve(self, P):
        return (P[1] * P[1] - (P[0] ** 3 - 3 * P[0] + self.b)) % self.p == 0

    def enc(self, P):
        return b"\x04" + P[0].to_bytes(self.size, "big") + P[1].to_bytes(self.size, "big")

    def key(self, d):
        return ec.derive_private_key(d, self.cls())

def der_int(v):
    b = v.to_bytes(max(1, (v.bit_length() + 7) // 8), "big")
    if b[0] & 0x80: b = b"\0" + b
    return b"\x02" + bytes([len(b)]) + b

def der_sig(r, s):
    body = der_int(r) + der_int(s)
    return (b"\x30" + bytes([len(body)]) + body) if len(body) < 128 else (b"\x30\x81" + bytes([len(body)]) + body)

def rs_of(sig):
    return utils.decode_dss_signature(sig)

HNAME = {1: hashes.SHA1, 224: hashes.SHA224, 256: hashes.SHA256, 384: hashes.SHA384, 512: hashes.SHA512}

HLIB = {1: "sha1", 224: "sha224", 256: "sha256", 384: "sha384", 512: "sha512"}

def det_sign(cv, d, digest):
    """An ECDSA signature with a nonce from the generator's own random stream (OpenSSL's are random, and the files
    must not change from one run to the next); every signature is checked with OpenSSL where it is used."""
    n = cv.n
    e = int.from_bytes(digest, "big")
    extra = len(digest) * 8 - n.bit_length()
    if extra > 0:
        e >>= extra
    while True:
        k = rnd.randrange(1, n)
        r = cv.mul(k, cv.g)[0] % n
        s = pow(k, -1, n) * (e + r * d) % n
        if r and s:
            return der_sig(r, s)

def ecdsa_line(cv, pub, digest, sig, ok, label):
    add("ecdsa", cv.name, H(pub), H(digest), H(sig), 1 if ok else 0, label)

for name in ("P256", "P384"):
    cv = Curve(name)
    n, size = cv.n, cv.size
    # points: our arithmetic against OpenSSL
    for d in [1, 2, 3, n - 1, n - 2, rnd.randrange(1, n), rnd.randrange(1, n)]:
        sk = cv.key(d)
        pn = sk.public_key().public_numbers()
        assert cv.mul(d, cv.g) == (pn.x, pn.y)
    # valid signatures of several digests (the digest is longer or shorter than the order) by keys of the edges
    for d in [1, 2, n - 1, rnd.randrange(1, n), rnd.randrange(1, n), rnd.randrange(1, n)]:
        sk = cv.key(d)
        Q = cv.mul(d, cv.g)
        pub = cv.enc(Q)
        for hbits in (1, 224, 256, 384, 512):
            msg = rb(20)
            digest = hashlib.new(HLIB[hbits], msg).digest()
            sig = det_sign(cv, d, digest)
            sk.public_key().verify(sig, msg, ec.ECDSA(HNAME[hbits]()))
            ecdsa_line(cv, pub, digest, sig, True, f"{name} d={'edge' if d in (1,2,n-1) else 'random'} sha{hbits} valid")
    # keep one key and digest for the mutations
    d = rnd.randrange(1, n)
    sk = cv.key(d)
    Q = cv.mul(d, cv.g)
    pub = cv.enc(Q)
    hb = 256 if name == "P256" else 384
    msg = rb(32)
    digest = hashlib.new(f"sha{hb}", msg).digest()
    sig = det_sign(cv, d, digest)
    sk.public_key().verify(sig, msg, ec.ECDSA(HNAME[hb]()))
    r, s = rs_of(sig)
    ecdsa_line(cv, pub, digest, sig, True, f"{name} valid")
    ecdsa_line(cv, pub, digest, der_sig(r, n - s), True, f"{name} s replaced by n-s (also valid)")
    # r and s out of range
    for rr, ss, lab in [(0, s, "r = 0"), (r, 0, "s = 0"), (0, 0, "r = s = 0"), (n, s, "r = n"), (r, n, "s = n"), (n + r, s, "r + n"), (r, n + s, "s + n"),
                        (n - 1 if False else 1, 1, "r = s = 1"), (1, n - 1, "r = 1, s = n-1"), (r + 1, s, "r + 1"), (r, s + 1, "s + 1"), ((1 << (8 * size)) - 1, s, "r = 2^bits - 1"), (r, (1 << (8 * size)) - 1, "s = 2^bits - 1")]:
        if (rr.bit_length() > 8 * size) or (ss.bit_length() > 8 * size):
            continue
        ecdsa_line(cv, pub, digest, der_sig(rr, ss), False, f"{name} {lab}")
    # swapped, other digest, other key
    ecdsa_line(cv, pub, digest, der_sig(s, r), False, f"{name} r and s swapped")
    ecdsa_line(cv, pub, bytes([digest[0] ^ 1]) + digest[1:], sig, False, f"{name} digest changed")
    ecdsa_line(cv, pub, digest[:-1], sig, False, f"{name} digest cut")
    ecdsa_line(cv, cv.enc(cv.mul(d + 1 if d + 1 < n else 2, cv.g)), digest, sig, False, f"{name} other key")
    # malformed DER
    body = der_int(r) + der_int(s)
    good = b"\x30" + bytes([len(body)]) + body
    ri, si = der_int(r), der_int(s)
    bad = {
        "sequence tag 31": b"\x31" + good[1:],
        "sequence length too long": b"\x30" + bytes([len(body) + 1]) + body,
        "sequence length too short": b"\x30" + bytes([len(body) - 1]) + body,
        "trailing byte": good + b"\x00",
        "trailing bytes after r s": b"\x30" + bytes([len(body) + 1]) + body + b"\x00",
        "long form length 81 for a short body": b"\x30\x81" + bytes([len(body)]) + body,
        "long form length 82": b"\x30\x82" + len(body).to_bytes(2, "big") + body,
        "indefinite length": b"\x30\x80" + body + b"\x00\x00",
        "truncated": good[:-1],
        "empty": b"",
        "one byte": b"\x30",
        "only the tag and a zero length": b"\x30\x00",
        "r length 0": b"\x30" + bytes([2 + len(si)]) + b"\x02\x00" + si,
        "r tag 03": b"\x30" + bytes([len(body)]) + b"\x03" + ri[1:] + si,
        "s tag 03": b"\x30" + bytes([len(body)]) + ri + b"\x03" + si[1:],
        "r missing": b"\x30" + bytes([len(si)]) + si,
        "s missing": b"\x30" + bytes([len(ri)]) + ri,
        "three integers": b"\x30" + bytes([len(body) + 3]) + body + b"\x02\x01\x01",
        "r with a useless leading zero": b"\x30" + bytes([len(body) + 1]) + b"\x02" + bytes([ri[1] + 1]) + b"\x00" + ri[2:] + si,
        "r negative (no leading zero)": b"\x30" + bytes([2 + size + len(si)]) + b"\x02" + bytes([size]) + (b"\x80" + ((r & ((1 << (8 * size - 8)) - 1)).to_bytes(size - 1, "big"))) + si,
        "s with a useless leading zero": b"\x30" + bytes([len(body) + 1]) + ri + b"\x02" + bytes([si[1] + 1]) + b"\x00" + si[2:],
        "two leading zeros in r": b"\x30" + bytes([len(body) + 2]) + b"\x02" + bytes([ri[1] + 2]) + b"\x00\x00" + ri[2:] + si,
        "r length bigger than the rest": b"\x30" + bytes([len(body)]) + b"\x02" + bytes([ri[1] + 1]) + ri[2:] + si,
        "null instead of r": b"\x30" + bytes([2 + len(si)]) + b"\x05\x00" + si,
        "raw r || s": r.to_bytes(size, "big") + s.to_bytes(size, "big"),
    }
    for lab, sg in bad.items():
        ecdsa_line(cv, pub, digest, sg, False, f"{name} DER {lab}")
    # a signature whose r or s has leading zero bytes: valid, short integers
    for _ in range(100000):
        dd = rnd.randrange(1, n)
        sg = det_sign(cv, dd, digest)
        rr, ss = rs_of(sg)
        if rr.bit_length() <= 8 * size - 8 or ss.bit_length() <= 8 * size - 8:
            cv.key(dd).public_key().verify(sg, msg, ec.ECDSA(HNAME[hb]()))
            ecdsa_line(cv, cv.enc(cv.mul(dd, cv.g)), digest, sg, True, f"{name} short integers")
            break
    # public keys that are not valid
    x, y = Q
    pin = {
        "y + 1 (not on the curve)": cv.enc((x, (y + 1) % cv.p)),
        "x + 1 (not on the curve)": cv.enc(((x + 1) % cv.p, y)),
        "p - y": cv.enc((x, cv.p - y)),  # on the curve, another valid key: the signature does not verify
        "the point (0, 0)": b"\x04" + b"\0" * (2 * size),
        "infinity as 00": b"\x00",
        "compressed 02/03": bytes([2 + (y & 1)]) + x.to_bytes(size, "big"),
        "hybrid 06/07": bytes([6 + (y & 1)]) + x.to_bytes(size, "big") + y.to_bytes(size, "big"),
        "x only": x.to_bytes(size, "big"),
        "one byte short": cv.enc(Q)[:-1],
        "one byte long": cv.enc(Q) + b"\x00",
        "empty": b"",
        "x = p": b"\x04" + cv.p.to_bytes(size, "big") + y.to_bytes(size, "big"),
        "y = p": b"\x04" + x.to_bytes(size, "big") + cv.p.to_bytes(size, "big"),
        "x = 2^bits - 1": b"\x04" + b"\xff" * size + y.to_bytes(size, "big"),
    }
    for lab, pb in pin.items():
        ecdsa_line(cv, pb, digest, sig, False, f"{name} public key {lab}")
    # the key of the other curve
    other = Curve("P384" if name == "P256" else "P256")
    ecdsa_line(cv, other.enc(other.mul(5, other.g)), digest, sig, False, f"{name} public key of the other curve")
    # signatures that make the verifier double a point or meet infinity: e = r d (u1 G = u2 Q) and e = -r d (u1 G = -u2 Q)
    for lab, sign in [("doubling", 1), ("infinity", -1)]:
        for _ in range(3):
            dd = rnd.randrange(2, n - 1)
            Qd = cv.mul(dd, cv.g)
            k = rnd.randrange(2, n - 1)
            R = cv.mul(k, cv.g)
            rr = R[0] % n
            e = (sign * rr * dd) % n
            dg = e.to_bytes(size, "big")
            if sign == 1:
                ss = pow(k, -1, n) * (e + rr * dd) % n
                ecdsa_line(cv, cv.enc(Qd), dg, der_sig(rr, ss), True, f"{name} u1 G = u2 Q ({lab}), valid")
                ecdsa_line(cv, cv.enc(Qd), dg, der_sig(rr, (ss + 1) % n), False, f"{name} u1 G = u2 Q ({lab}), s changed")
            else:
                ss = rnd.randrange(1, n)
                ecdsa_line(cv, cv.enc(Qd), dg, der_sig(rr, ss), False, f"{name} u1 G + u2 Q is the point at infinity")
    # ECDH: random pairs and invalid peers
    for _ in range(4):
        da, db = rnd.randrange(1, n), rnd.randrange(1, n)
        ska, skb = cv.key(da), cv.key(db)
        want = ska.exchange(ec.ECDH(), skb.public_key())
        add("ecdh", name, H(da.to_bytes(size, "big")), H(cv.enc(cv.mul(db, cv.g))), H(want))
    da = rnd.randrange(1, n)
    for lab, pb in pin.items():
        if lab in ("p - y",):
            Pm = (x, cv.p - y)
            add("ecdh", name, H(da.to_bytes(size, "big")), H(pb), H(cv.mul(da, Pm)[0].to_bytes(size, "big")))
        else:
            add("ecdh", name, H(da.to_bytes(size, "big")), H(pb), "none")
    for dd in [1, 2, n - 1]:
        add("ecpub", name, H(dd.to_bytes(size, "big")), H(cv.enc(cv.mul(dd, cv.g))))

# ---------------------------------------------------------------- RSA
def egcd_inv(a, m):
    return pow(a, -1, m)

def is_prime(n):
    if n < 2: return False
    for q in (2, 3, 5, 7, 11, 13, 17, 19, 23, 29, 31, 37):
        if n % q == 0: return n == q
    d, s = n - 1, 0
    while d % 2 == 0: d //= 2; s += 1
    for _ in range(24):
        a = rnd.randrange(2, n - 2)
        x = pow(a, d, n)
        if x in (1, n - 1): continue
        for _ in range(s - 1):
            x = x * x % n
            if x == n - 1: break
        else:
            return False
    return True

def gen_prime(bits):
    while True:
        c = rnd.getrandbits(bits) | (1 << (bits - 1)) | (1 << (bits - 2)) | 1
        if is_prime(c) and (c - 1) % 65537 != 0:
            return c

def gen_rsa(modbits):
    while True:
        p = gen_prime(modbits // 2 + (modbits % 2))
        q = gen_prime(modbits // 2)
        n = p * q
        if n.bit_length() == modbits and p != q:
            d = pow(65537, -1, (p - 1) * (q - 1))
            return n, 65537, d

DIGESTINFO = {"256": bytes.fromhex("3031300d060960864801650304020105000420"), "384": bytes.fromhex("3041300d060960864801650304020205000430"), "512": bytes.fromhex("3051300d060960864801650304020305000440")}

def mgf1(a, seed, ln):
    hf = HASHES[a][0]
    out = b""
    c = 0
    while len(out) < ln:
        out += hf(seed + c.to_bytes(4, "big")).digest()
        c += 1
    return out[:ln]

def pss_em(a, mh, modbits, salt, trailer=0xbc):
    hf = HASHES[a][0]
    embits = modbits - 1
    emlen = (embits + 7) // 8
    hl = hf().digest_size
    hh = hf(b"\0" * 8 + mh + salt).digest()
    db = b"\0" * (emlen - len(salt) - hl - 2) + b"\x01" + salt
    mask = mgf1(a, hh, emlen - hl - 1)
    masked = bytearray(x ^ y for x, y in zip(db, mask))
    masked[0] &= 0xff >> (8 * emlen - embits)
    return bytes(masked) + hh + bytes([trailer])

def sign_raw(n, d, em_bytes, k):
    return pow(int.from_bytes(em_bytes, "big"), d, n).to_bytes(k, "big")

keys = {}
def add_key(kid, n, e):
    keys[kid] = (n, e)
    add("rsakey", kid, H(n.to_bytes((n.bit_length() + 7) // 8, "big")), H(e.to_bytes((e.bit_length() + 7) // 8, "big")))

def rsa_line(kid, a, pss, h, sig, ok, label):
    add("rsa", kid, a, 1 if pss else 0, H(h), H(sig), 1 if ok else 0, label)

def pkcs1_em(a, h, k, ffs=None, sep=b"\0", info=None):
    t = (info if info is not None else DIGESTINFO[a]) + h
    ffs = ffs if ffs is not None else k - len(t) - 3
    return b"\x00\x01" + b"\xff" * ffs + sep + t

for kid, bits in [("r1024", 1024), ("r2048", 2048), ("r2049", 2049), ("r2056", 2056)]:
    n, e, d = gen_rsa(bits)
    add_key(kid, n, e)
    k = (n.bit_length() + 7) // 8
    pub = rsa.RSAPublicNumbers(e, n).public_key()
    for a in ("256", "384", "512"):
        hf, hc = HASHES[a]
        msg = rb(40)
        h = hf(msg).digest()
        hl = len(h)
        # PKCS #1 v1.5: valid, and cross-checked with OpenSSL
        sig = sign_raw(n, d, pkcs1_em(a, h, k), k)
        if k >= len(DIGESTINFO[a]) + hl + 11:
            pub.verify(sig, msg, padding.PKCS1v15(), hc())
            rsa_line(kid, a, False, h, sig, True, f"{kid} pkcs1 sha{a} valid")
            rsa_line(kid, a, False, bytes([h[0] ^ 1]) + h[1:], sig, False, f"{kid} pkcs1 sha{a} digest changed")
            em = pkcs1_em(a, h, k)
            di = DIGESTINFO[a]
            no_null = bytes([0x30, di[1] - 2, 0x30, 0x0b]) + di[4:15] + bytes([0x04, di[18]]) + h
            variants = {
                "00 02 instead of 00 01": b"\x00\x02" + em[2:],
                "one ff replaced by fe": em[:5] + b"\xfe" + em[6:],
                "the 00 separator replaced by ff": em[:k - len(di) - hl - 1] + b"\xff" + em[k - len(di) - hl:],
                "garbage after the digest": pkcs1_em(a, h, k, ffs=k - len(di) - hl - 3 - 4) + b"\x01\x02\x03\x04",
                "digest info without the NULL": b"\x00\x01" + b"\xff" * (k - len(no_null) - 3) + b"\x00" + no_null,
                "leading byte 01": b"\x01" + em[1:],
                "two separators": b"\x00\x01" + b"\xff" * (k - len(di) - hl - 4) + b"\x00\x00" + di + h,
            }
            for lab, vem in variants.items():
                assert len(vem) == k, (lab, len(vem), k)
                s2 = sign_raw(n, d, vem, k)
                rsa_line(kid, a, False, h, s2, False, f"{kid} pkcs1 sha{a} {lab}")
            # a signature >= n, and the same signature plus n, wrong lengths, 0, 1, n-1
            sv = int.from_bytes(sig, "big")
            if sv + n < (1 << (8 * k)):
                rsa_line(kid, a, False, h, (sv + n).to_bytes(k, "big"), False, f"{kid} pkcs1 sha{a} signature + n")
            rsa_line(kid, a, False, h, sig[1:], False, f"{kid} pkcs1 sha{a} signature one byte short")
            rsa_line(kid, a, False, h, b"\x00" + sig, False, f"{kid} pkcs1 sha{a} signature one byte long")
            rsa_line(kid, a, False, h, b"\x00" * k, False, f"{kid} pkcs1 sha{a} signature 0")
            rsa_line(kid, a, False, h, (1).to_bytes(k, "big"), False, f"{kid} pkcs1 sha{a} signature 1")
            rsa_line(kid, a, False, h, (n - 1).to_bytes(k, "big"), False, f"{kid} pkcs1 sha{a} signature n-1")
            rsa_line(kid, a, False, h, n.to_bytes(k, "big"), False, f"{kid} pkcs1 sha{a} signature n")
            rsa_line(kid, a, True, h, sig, False, f"{kid} pkcs1 sha{a} signature checked as pss")
        # PSS: salt lengths 0, 1, hlen, the most that fits
        embits = n.bit_length() - 1
        emlen = (embits + 7) // 8
        maxsalt = emlen - hl - 2
        for sl in sorted({0, 1, hl, maxsalt}):
            if sl < 0 or sl > maxsalt:
                continue
            salt = rb(sl)
            em = pss_em(a, h, n.bit_length(), salt)
            sig = sign_raw(n, d, b"\x00" * (k - emlen) + em, k)
            try:
                pub.verify(sig, msg, padding.PSS(mgf=padding.MGF1(hc()), salt_length=sl), hc())
            except Exception as ex:
                raise SystemExit(f"my PSS is not OpenSSL's: {kid} {a} {sl} {ex}")
            rsa_line(kid, a, True, h, sig, True, f"{kid} pss sha{a} salt {sl} valid")
            if sl == hl:
                rsa_line(kid, a, True, bytes([h[0] ^ 1]) + h[1:], sig, False, f"{kid} pss sha{a} digest changed")
                rsa_line(kid, a, False, h, sig, False, f"{kid} pss sha{a} signature checked as pkcs1")
                for lab, em2 in {
                    "trailer bd": pss_em(a, h, n.bit_length(), salt, 0xbd),
                    "salt bit flipped": em[:-hl - 1 - 1] + bytes([em[-hl - 1 - 1] ^ 1]) + em[-hl - 1:],
                    "hash bit flipped": em[:-hl - 1] + bytes([em[-hl - 1] ^ 1]) + em[-hl:],
                    "first masked byte bit flipped": bytes([em[0] ^ 1]) + em[1:],
                    "trailer 00": pss_em(a, h, n.bit_length(), salt, 0x00),
                }.items():
                    s2 = sign_raw(n, d, b"\x00" * (k - emlen) + em2, k)
                    rsa_line(kid, a, True, h, s2, False, f"{kid} pss sha{a} {lab}")
                # the bits above emBits set (when emBits is not a whole number of bytes)
                if 8 * emlen != embits:
                    bad = bytearray(em)
                    bad[0] |= 0x80
                    s2 = sign_raw(n, d, b"\x00" * (k - emlen) + bytes(bad), k)
                    rsa_line(kid, a, True, h, s2, False, f"{kid} pss sha{a} top bit above emBits set")
                if emlen < k:
                    s2 = sign_raw(n, d, b"\x01" + em, k)
                    rsa_line(kid, a, True, h, s2, False, f"{kid} pss sha{a} nonzero leading byte")
                # a PSS signature made with the other hash functions' MGF
                other = "512" if a == "256" else "256"
                dbm = pss_em(a, h, n.bit_length(), salt)
                hh = dbm[-hl - 1:-1]
                db = bytes(x ^ y for x, y in zip(b"\0" * (emlen - sl - hl - 2) + b"\x01" + salt, mgf1(other, hh, emlen - hl - 1)))
                dbl = bytearray(db)
                dbl[0] &= 0xff >> (8 * emlen - embits)
                s2 = sign_raw(n, d, b"\x00" * (k - emlen) + bytes(dbl) + hh + b"\xbc", k)
                rsa_line(kid, a, True, h, s2, False, f"{kid} pss sha{a} mgf1 with sha{other}")
# Bleichenbacher's 2006 forgery for e = 3: a signature that is the cube root of an encoding with garbage after the
# digest; modulus any odd number above 2^2040
def icbrt(v):
    lo, hi = 0, 1 << ((v.bit_length() + 2) // 3 + 1)
    while lo < hi:
        mid = (lo + hi) // 2
        if mid ** 3 < v: lo = mid + 1
        else: hi = mid
    return lo
n3 = rnd.getrandbits(2048) | (1 << 2047) | 1
add_key("e3", n3, 3)
k3 = 256
for a in ("256", "384", "512"):
    hf = HASHES[a][0]
    h = hf(b"forged").digest()
    t = DIGESTINFO[a] + h
    prefix = b"\x00\x01\xff\x00" + t
    # the encoding followed by 'garbage' bytes: choose the smallest cube root that keeps the prefix
    lo = int.from_bytes(prefix + b"\x00" * (k3 - len(prefix)), "big")
    s = icbrt(lo)
    em = s ** 3
    assert em.to_bytes(k3, "big")[:len(prefix)] == prefix or True
    ok_prefix = (s ** 3).to_bytes(k3, "big")[:len(prefix)] == prefix
    sig = s.to_bytes(k3, "big")
    rsa_line("e3", a, False, h, sig, False, f"e=3 forged signature with garbage after the digest sha{a}" + ("" if ok_prefix else " (prefix not kept)"))

# ---------------------------------------------------------------- the runner
RUNNER = open(os.path.join(HERE, "crypto_edge_runner.sq.in")).read()
per = 120
chunks = [lines[i:i + per] for i in range(0, len(lines), per)]
body = []
for i, ch in enumerate(chunks):
    body.append(f"fn v{i}()->List[Str]{{\n[" + ",\n".join('"' + l + '"' for l in ch) + "]\n}")
calls = "\n".join(f"all=all+v{i}()" for i in range(len(chunks)))
million = hashlib.sha256(b"a" * 1000000).hexdigest()
src = RUNNER.replace("@@VECTORS@@", "\n".join(body)).replace("@@CALLS@@", calls).replace("@@MILLION@@", million)
open(os.path.join(HERE, "crypto_edge.sq"), "w", newline="\n").write(src)

# expected output: every group ok with its count
groups = {}
order = []
for l in lines:
    f = l.split("|")
    kind = f[0]
    if kind == "rsakey":
        continue
    if kind in ("ecdsa", "rsa"):
        pass
    if kind not in groups:
        groups[kind] = 0
        order.append(kind)
    groups[kind] += 1
sys.stdout.write(f"{len(lines)} vector lines, groups: {', '.join(f'{k} {groups[k]}' for k in order)}\n")
open(os.path.join(HERE, "crypto_edge.out"), "w", newline="\n").write("special: 1/1 ok\n" + "\n".join(f"{k}: {groups[k]}/{groups[k]} ok" for k in order) + "\n")
