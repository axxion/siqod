#!/usr/bin/env python3
"""Writes src/main.sq, expected.txt and expected_fast.txt of the Ed25519 check (9.171), or compares them (`--check`).

The answers are those of OpenSSL through the `cryptography` package: the public keys and signatures of the RFC 8032
vectors and of every sweep, and the verdicts of the damaged inputs. The cases that OpenSSL decides differently from
`crypto.ed25519_verify` by design (a public key of small order, which the strict rule refuses and OpenSSL's cofactorless
equation takes) have their verdict from `ed_ref.py`, a plain-integer reference after RFC 8032 section 6, and the script lists
each divergence it meets and stops at one it does not expect.

    python -I tools/gen_cases.py            (needs the `cryptography` package; writes the three files)
    python -I tools/gen_cases.py --check    (writes nothing: exits 1 when a file differs)
"""
import hashlib
import os
import sys

sys.dont_write_bytecode = True
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import ed_ref as ref
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey, Ed25519PublicKey

HERE = os.path.dirname(os.path.abspath(__file__))
PKG = os.path.dirname(HERE)
MASK = (1 << 64) - 1
RAW = dict(encoding=serialization.Encoding.Raw, format=serialization.PublicFormat.Raw)


class Rng:
    def __init__(self, s):
        self.s = s

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & MASK
        return (self.s >> 20) & 0xFFFFFFFFFF

    def byte(self):
        return (self.next() >> 8) & 255

    def bytes(self, n):
        return bytes(self.byte() for _ in range(n))


def o_public(seed):
    return Ed25519PrivateKey.from_private_bytes(seed).public_key().public_bytes(**RAW)


def o_sign(seed, msg):
    return Ed25519PrivateKey.from_private_bytes(seed).sign(msg)


def o_verify(pk, msg, sig):
    try:
        Ed25519PublicKey.from_public_bytes(pk).verify(sig, msg)
        return True
    except Exception:
        return False


def flip(b, bit):
    l = bytearray(b)
    l[bit >> 3] ^= 1 << (bit & 7)
    return bytes(l)


def yes(b):
    return "true" if b else "false"


# ---- the five vectors of RFC 8032 section 7.1: (seed, message, public key, signature) as the RFC prints them
MSG1023 = (
    "08b8b2b733424243760fe426a4b54908632110a66c2f6591eabd3345e3e4eb98fa6e264bf09efe12ee50f8f54e9f77b1e355f6c50544e23fb1433ddf73be84d879de7c0046dc4996d9e773f4bc9efe5738829adb26c81b37c93a1b270b20329d658675fc6ea534e0810a4432826bf58c941efb65d57a338bbd2e26640f89ffbc1a858efcb8550ee3a5e1998bd177e93a7363c344fe6b199ee5d02e82d522c4feba15452f80288a821a579116ec6dad2b3b310da903401aa62100ab5d1a36553e06203b33890cc9b832f79ef80560ccb9a39ce767967ed628c6ad573cb116dbefefd75499da96bd68a8a97b928a8bbc103b6621fcde2beca1231d206be6cd9ec7aff6f6c94fcd7204ed3455c68c83f4a41da4af2b74ef5c53f1d8ac70bdcb7ed185ce81bd84359d44254d95629e9855a94a7c1958d1f8ada5d0532ed8a5aa3fb2d17ba70eb6248e594e1a2297acbbb39d502f1a8c6eb6f1ce22b3de1a1f40cc24554119a831a9aad6079cad88425de6bde1a9187ebb6092cf67bf2b13fd65f27088d78b7e883c8759d2c4f5c65adb7553878ad575f9fad878e80a0c9ba63bcbcc2732e69485bbc9c90bfbd62481d9089beccf80cfe2df16a2cf65bd92dd597b0707e0917af48bbb75fed413d238f5555a7a569d80c3414a8d0859dc65a46128bab27af87a71314f318c782b23ebfe808b82b0ce26401d2e22f04d83d1255dc51addd3b75a2b1ae0784504df543af8969be3ea7082ff7fc9888c144da2af58429ec96031dbcad3dad9af0dcbaaaf268cb8fcffead94f3c7ca495e056a9b47acdb751fb73e666c6c655ade8297297d07ad1ba5e43f1bca32301651339e22904cc8c42f58c30c04aafdb038dda0847dd988dcda6f3bfd15c4b4c4525004aa06eeff8ca61783aacec57fb3d1f92b0fe2fd1a85f6724517b65e614ad6808d6f6ee34dff7310fdc82aebfd904b01e1dc54b2927094b2db68d6f903b68401adebf5a7e08d78ff4ef5d63653a65040cf9bfd4aca7984a74d37145986780fc0b16ac451649de6188a7dbdf191f64b5fc5e2ab47b57f7f7276cd419c17a3ca8e1b939ae49e488acba6b965610b5480109c8b17b80e1b7b750dfc7598d5d5011fd2dcc5600a32ef5b52a1ecc820e308aa342721aac0943bf6686b64b2579376504ccc493d97e6aed3fb0f9cd71a43dd497f01f17c0e2cb3797aa2a2f256656168e6c496afc5fb93246f6b1116398a346f1a641f3b041e989f7914f90cc2c7fff357876e506b50d334ba77c225bc307ba537152f3f1610e4eafe595f6d9d90d11faa933a15ef1369546868a7f3a45a96768d40fd9d03412c091c6315cf4fde7cb68606937380db2eaaa707b4c4185c32eddcdd306705e4dc1ffc872eeee475a64dfac86aba41c0618983f8741c5ef68d3a101e8a3b8cac60c905c15fc910840b94c00a0b9d0"
)
RFC = [
    ("1", "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60", "",
     "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
     "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e065224901555fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b"),
    ("2", "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb", "72",
     "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
     "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00"),
    ("3", "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7", "af82",
     "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
     "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a"),
    ("1024", "f5e5767cf153319517630f226876b86c8160cc583bc013744c6bf255f5cc0ee5", MSG1023,
     "278117fc144c72340f67d0f2316e8386ceffbf2b2428c9c51fef7c597f1d426e",
     "0aab4c900501b3e24d7cdf4663326a3a87df5e4843b2cbdb67cbf6e460fec350aa5371b1508f9f4528ecea23c436d94b5e8fcd4f681e30a6ac00a9704a188a03"),
    ("sha-abc", "833fe62409237b9d62ec77587520911e9a759cec1d19755b7da901b96dca3d42", hashlib.sha512(b"abc").hexdigest(),
     "ec172b93ad5e563bf4932c70e1245034c35467ef2efd4d64ebf819683467e2bf",
     "dc2a4459e7369633a52b1bf277839a00201009a3efbf3ecb69bea2186c26b58909351fc9ac90b3ecfdfbc7c66431e0303dca179c138ac17ad9bef1177331a704"),
]

# the case list: (fast, siqod call, expected lines)
cases = []
divergences = []


def add(fast, call, lines):
    cases.append((fast, call, lines))


# ---------------------------------------------------------------- RFC 8032 7.1
for name, seed, msg, pk, sig in RFC:
    s, m = bytes.fromhex(seed), bytes.fromhex(msg)
    assert o_public(s).hex() == pk and o_sign(s, m).hex() == sig, name  # OpenSSL gives what the RFC prints
    assert ref.verify(bytes.fromhex(pk), m, bytes.fromhex(sig))
    add(True, f'rfc("{name}","{seed}","{msg}")', [f"rfc-{name}-public {pk}", f"rfc-{name}-sign {sig}", f"rfc-{name}-verify true"])

# ---------------------------------------------------------------- edge cases of the verifier
rng = Rng(20261213)
seed0 = rng.bytes(32)
msg0 = rng.bytes(23)
pk0 = o_public(seed0)
sig0 = o_sign(seed0, msg0)
a0, prefix0 = ref.public(seed0)
S0 = int.from_bytes(sig0[32:], "little")
O_ENC = ref.encode(ref.O)  # 01 00 .. 00
edges = []  # (name, pk, msg, sig)


def edge(name, pk, msg, sig):
    edges.append((name, pk, msg, sig))


def le32(n):
    return int.to_bytes(n, 32, "little")


edge("valid", pk0, msg0, sig0)
edge("valid-empty-message", o_public(seed0), b"", o_sign(seed0, b""))
edge("other-message", pk0, msg0 + b"x", sig0)
edge("other-key", o_public(rng.bytes(32)), msg0, sig0)
for k in (1, 2, 4, 8):
    edge(f"s-plus-{k}l", pk0, msg0, sig0[:32] + le32(S0 + k * ref.L))
edge("s-equals-l", pk0, msg0, sig0[:32] + le32(ref.L))
edge("s-l-minus-1", pk0, msg0, sig0[:32] + le32(ref.L - 1))
edge("s-zero", pk0, msg0, sig0[:32] + le32(0))
edge("s-all-ones", pk0, msg0, sig0[:32] + b"\xff" * 32)
edge("s-top-bit", pk0, msg0, sig0[:32] + le32(S0 | (1 << 255)))
edge("sig-63", pk0, msg0, sig0[:63])
edge("sig-65", pk0, msg0, sig0 + b"\0")
edge("sig-128", pk0, msg0, sig0 + sig0)
edge("sig-32", pk0, msg0, sig0[:32])
edge("sig-empty", pk0, msg0, b"")
edge("sig-zeros", pk0, msg0, bytes(64))
edge("sig-ff", pk0, msg0, b"\xff" * 64)
edge("pk-31", pk0[:31], msg0, sig0)
edge("pk-33", pk0 + b"\0", msg0, sig0)
edge("pk-empty", b"", msg0, sig0)
edge("r-sign-flipped", pk0, msg0, flip(sig0, 255))
edge("r-y-flipped", pk0, msg0, flip(sig0, 3))
edge("pk-sign-flipped", flip(pk0, 255), msg0, sig0)
# a y with no x: not a point
y = 2
while ref.recover_x(y, 0) is not None:
    y += 1
nopoint = le32(y)
edge("r-not-a-point", pk0, msg0, nopoint + sig0[32:])
edge("pk-not-a-point", nopoint, msg0, sig0)


def sign_with_r(a, prefix_unused, pk, msg, r_enc, r_scalar=None):
    """(R, S) for a chosen encoding of R that is the encoding of the point [r]B: S = r + k a, or, for R = O, S = k a."""
    k = ref.h512(r_enc, pk, msg) % ref.L
    return r_enc + le32(((r_scalar or 0) + k * a) % ref.L)


# R = the neutral element, with S = k a: the equation holds ([S]B = [k]A), so this signature is valid; the same R in the
# encodings that RFC 8032 refuses (y = 1 + p, the sign bit set on x = 0) is not, whatever S is
edge("r-neutral-valid", pk0, msg0, sign_with_r(a0, None, pk0, msg0, O_ENC))
edge("r-neutral-negative-zero", pk0, msg0, sign_with_r(a0, None, pk0, msg0, flip(O_ENC, 255)))
edge("r-neutral-y-plus-p", pk0, msg0, sign_with_r(a0, None, pk0, msg0, le32(1 + ref.p)))
Y0 = ref.encode(ref.mul(1, (ref.recover_x(0, 0), 0)))  # y = 0, an order 4 point
edge("r-order-4", pk0, msg0, sign_with_r(a0, None, pk0, msg0, Y0))
edge("r-order-4-y-plus-p", pk0, msg0, sign_with_r(a0, None, pk0, msg0, le32(ref.p)))

# points of small order: all eight
Q = None
for yy in range(2, 100):
    x = ref.recover_x(yy, 0)
    if x is not None:
        T = ref.mul(ref.L, (x, yy))
        if ref.mul(4, T) != ref.O:
            Q = T
            break
assert Q is not None and ref.mul(8, Q) == ref.O and ref.mul(4, Q) != ref.O
torsion = [ref.mul(i, Q) for i in range(8)]
assert len(set(torsion)) == 8
for i, T in enumerate(torsion):
    order = next(n for n in (1, 2, 4, 8) if ref.mul(n, T) == ref.O)
    enc = ref.encode(T)
    # a message for which [k]T is the neutral element, so that (R = O, S = 0) satisfies the cofactorless equation
    n = 0
    while True:
        m = b"small-order %d" % n
        if ref.h512(O_ENC, enc, m) % order == 0:
            break
        n += 1
    edge(f"small-order-{i}-order-{order}", enc, m, O_ENC + le32(0))
    edge(f"small-order-{i}-other-message", enc, m + b"!", O_ENC + le32(0))
# the encodings of the neutral element and of the order 4 point that RFC 8032 refuses: y + p, and the sign bit on x = 0
for name, yv, sign in (("y1-plus-p", 1 + ref.p, 0), ("y1-plus-p-sign", 1 + ref.p, 1), ("y0-plus-p", ref.p, 0), ("y0-plus-p-sign", ref.p, 1), ("y1-sign", 1, 1)):
    enc = le32(yv | (sign << 255))
    edge("pk-noncanonical-" + name, enc, b"nc", O_ENC + le32(0))
# a key of mixed order: the honest key plus a point of order 8 (or 2): the cofactorless equation holds exactly when k T = O
for label, T, order in (("order-8", Q, 8), ("order-2", torsion[4], 2)):
    assert ref.mul(order, T) == ref.O
    A = ref.mul(a0, ref.B)
    Am = ref.add(A, T)
    pkm = ref.encode(Am)
    seen = set()
    n = 0
    while len(seen) < 2:
        m = b"mixed %d" % n
        n += 1
        k = ref.h512(sig0[:32], pkm, m) % ref.L
        # R = [r]B for the honest nonce of this message under the honest key
        r = ref.h512(prefix0, m) % ref.L
        Renc = ref.encode(ref.mul(r, ref.B))
        k = ref.h512(Renc, pkm, m) % ref.L
        good = (k % order == 0)
        if good in seen:
            continue
        seen.add(good)
        edge(f"mixed-{label}-{'k-multiple' if good else 'k-not-multiple'}", pkm, m, Renc + le32((r + k * a0) % ref.L))

fast_names = set()
for name, pk, msg, sig in edges:
    exp = ref.verify(pk, msg, sig)
    ora = o_verify(pk, msg, sig)
    if exp != ora:
        divergences.append((name, exp, ora))
    # a case is cheap when it is refused before the two scalar multiplications
    early = len(pk) != 32 or len(sig) != 64
    if not early:
        A = ref.decode(pk)
        S = int.from_bytes(sig[32:], "little")
        early = S >= ref.L or A is None or ref.small_order(A)
    add(early, f'edge("{name}","{pk.hex()}","{msg.hex()}","{sig.hex()}")', [f"edge-{name} {yes(exp)}"])

allowed = {n for n, _, _ in divergences if n.startswith("small-order-") or n.startswith("pk-noncanonical-")}
unexpected = [d for d in divergences if d[0] not in allowed]
if unexpected:
    sys.exit(f"OpenSSL and the strict reference disagree where they should not: {unexpected}")

# ---------------------------------------------------------------- sweeps
def sweep(n, seed):
    r = Rng(seed)
    parts, good = [], 0
    for _ in range(n):
        s = r.bytes(32)
        m = r.bytes(r.next() % 130)
        pk, sig = o_public(s), o_sign(s, m)
        assert o_verify(pk, m, sig)
        parts += [pk, sig]
        good += 1
    return f"sweep-{n}-{seed} {hashlib.sha256(b''.join(parts)).hexdigest()} {good}"


def lengths(seed):
    r = Rng(seed)
    s = r.bytes(32)
    parts, good = [], 0
    pk = o_public(s)
    for n in [0, 1, 2, 63, 64, 65, 111, 112, 113, 127, 128, 129, 239, 240, 241, 255, 256, 257, 1000, 1023, 1024, 4096]:
        m = r.bytes(n)
        sig = o_sign(s, m)
        parts.append(sig)
        assert o_verify(pk, m, sig)
        good += 1
    return f"lengths-{seed} {hashlib.sha256(b''.join(parts)).hexdigest()} {good}"


def flips(seed, mlen):
    r = Rng(seed)
    s = r.bytes(32)
    m = r.bytes(mlen)
    pk, sig = o_public(s), o_sign(s, m)
    acc = sum(o_verify(pk, m, flip(sig, b)) for b in range(512))
    acc += sum(o_verify(flip(pk, b), m, sig) for b in range(256))
    acc += sum(o_verify(pk, flip(m, b), sig) for b in range(mlen * 8))
    return f"flips-{seed} {acc}"


def mutation(n, seed):
    r = Rng(seed)
    pool = []
    for _ in range(8):
        s = r.bytes(32)
        m = r.bytes(1 + r.next() % 40)
        pool.append((m, o_public(s), o_sign(s, m)))
    acc = 0
    for _ in range(n):
        j = r.next() % 8
        kind = r.next() % 4
        m, pk, sig = pool[j]
        if kind == 0:
            m = flip(m, r.next() % (len(m) * 8))
        elif kind == 1:
            sig = flip(sig, r.next() % 512)
        elif kind == 2:
            pk = flip(pk, r.next() % 256)
        else:
            m = r.bytes(1 + r.next() % 40)
        acc += o_verify(pk, m, sig)
    return f"mutation-{n}-{seed} {acc}"


add(True, "sweep(2,1)", [sweep(2, 1)])
add(True, "mutation(6,5)", [mutation(6, 5)])
add(False, "sweep(2000,20261213)", [sweep(2000, 20261213)])
add(False, "lengths(77)", [lengths(77)])
add(False, "flips(31,3)", [flips(31, 3)])
add(False, "flips(32,0)", [flips(32, 0)])
add(False, "mutation(100000,99)", [mutation(100000, 99)])

# ---------------------------------------------------------------- the files
head = open(os.path.join(HERE, "main_head.sq"), newline="").read()
body = []
for fast, call, _ in cases:
    body.append(call + "\n" if fast else "if full{\n" + call + "\n}\n")
main_sq = head + "".join(body) + "}\n"
full_txt = "".join(l + "\n" for _, _, ls in cases for l in ls)
fast_txt = "".join(l + "\n" for f, _, ls in cases if f for l in ls)
files = {"src/main.sq": main_sq, "expected.txt": full_txt, "expected_fast.txt": fast_txt}
if "--check" in sys.argv:
    bad = [n for n, t in files.items() if open(os.path.join(PKG, n), newline="").read() != t]
    if bad:
        sys.exit(f"differs: {bad} (run tools/gen_cases.py)")
    print("ed25519: the files are what the generator writes")
else:
    for n, t in files.items():
        open(os.path.join(PKG, n), "w", newline="").write(t)
    print(f"wrote {len(cases)} cases; divergences of OpenSSL from the strict rule (by design): {[d[0] for d in divergences]}")
