#!/usr/bin/env python3
"""Writes compiler/tests/sha3/src/vectors.sq: the known answers for `std.sha3` (item 9.444a), all computed with Python's hashlib (OpenSSL's SHA-3).

Usage: python compiler/tests/tools/gen_sha3_vectors.py [--check]

Messages: the byte k of a message of n bytes is (7 * k + 3) mod 256, as in the ML-KEM tests, except the named FIPS 202 example messages (the empty
message, `abc`, the 448-bit and the 896-bit message of the NIST examples). `kat()` is a flat list of quadruples (algorithm, message text or
`#n` for the pattern of n bytes, output length, hex of the output). `sweep()` has, for each of the six algorithms, the SHA-256 of the concatenation of the
outputs for the pattern messages of every length from 0 to 400 bytes (a SHAKE gives `13 n mod 257` bytes for the length n); `long_outputs()` the SHA-256 of
the concatenation of `shake(b"abc", m)` for m from 0 to 700. `--check` only compares.
"""
import hashlib
import sys
from pathlib import Path

ALGS = ["sha3_224", "sha3_256", "sha3_384", "sha3_512", "shake128", "shake256"]
RATE = {"sha3_224": 144, "sha3_256": 136, "sha3_384": 104, "sha3_512": 72, "shake128": 168, "shake256": 136}
NAMED = [
    "",
    "abc",
    "abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq",
    "abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu",
]


def pattern(n):
    return bytes((7 * k + 3) % 256 for k in range(n))


def out(alg, msg, n):
    h = getattr(hashlib, alg.replace("shake", "shake_"))(msg)
    return h.digest() if not alg.startswith("shake") else h.digest(n)


def size(alg, n):
    return {"sha3_224": 28, "sha3_256": 32, "sha3_384": 48, "sha3_512": 64}.get(alg, n)


def generate():
    kat = []
    for alg in ALGS:
        r = RATE[alg]
        for text in NAMED:
            for n in ([size(alg, 0)] if not alg.startswith("shake") else [32, 200]):
                kat += [alg, text, str(n), out(alg, text.encode(), n).hex()]
        for m in sorted({0, 1, 7, 8, 9, r - 1, r, r + 1, 2 * r - 1, 2 * r, 2 * r + 1, 3 * r}):
            for n in ([size(alg, 0)] if not alg.startswith("shake") else [1, 31, r - 1, r, r + 1, 2 * r + 5]):
                kat += [alg, "#%d" % m, str(n), out(alg, pattern(m), n).hex()]
    sweep = []
    for alg in ALGS:
        acc = b""
        for m in range(401):
            acc += out(alg, pattern(m), (13 * m) % 257)
        sweep.append(hashlib.sha256(acc).hexdigest())
    longs = []
    for alg in ("shake128", "shake256"):
        acc = b""
        for m in range(701):
            acc += out(alg, b"abc", m)
        longs.append(hashlib.sha256(acc).hexdigest())
    o = ["// Known answers for `std.sha3` (9.444a), written by compiler/tests/tools/gen_sha3_vectors.py (hashlib's SHA-3): do not edit by hand."]
    o.append("/// Quadruples: algorithm, message (text, or `#n` for the pattern of n bytes: byte k is (7 k + 3) mod 256), output length, hex of the output.")
    o.append("pub fn kat()->List[Str]{")
    o.append("[" + ",\n".join('"%s"' % s for s in kat) + "]")
    o.append("}")
    o.append("/// For each of sha3_224, sha3_256, sha3_384, sha3_512, shake128, shake256: the SHA-256 of the outputs for the pattern messages of 0 to 400 bytes, one after another (a SHAKE gives 13 n mod 257 bytes).")
    o.append("pub fn sweep()->List[Str]{")
    o.append("[" + ",\n".join('"%s"' % s for s in sweep) + "]")
    o.append("}")
    o.append("/// For shake128 and shake256: the SHA-256 of `shake(\"abc\", m)` for m from 0 to 700, one after another.")
    o.append("pub fn long_outputs()->List[Str]{")
    o.append("[" + ",\n".join('"%s"' % s for s in longs) + "]")
    o.append("}")
    # the million a of the NIST examples
    ma = {a: out(a, b"a" * 1000000, size(a, 64)).hex() for a in ALGS}
    o.append("/// The outputs for a million `a` (the long message of the NIST examples; SHAKE: 64 bytes), in the order of the algorithms.")
    o.append("pub fn million_a()->List[Str]{")
    o.append("[" + ",\n".join('"%s"' % ma[a] for a in ALGS) + "]")
    o.append("}")
    return "\n".join(o) + "\n"


def main():
    path = Path(__file__).resolve().parents[1] / "sha3" / "src" / "vectors.sq"
    new = generate()
    if "--check" in sys.argv:
        sys.exit(0 if path.exists() and path.read_text(encoding="utf-8") == new else 1)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(new, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
