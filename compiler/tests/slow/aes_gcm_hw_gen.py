#!/usr/bin/env python3
"""Writes compiler/tests/slow/aes_gcm_hw.out (6.4f): the sealed texts of AES-GCM that aes_gcm_hw.sq prints (the first 16 bytes of their SHA-256), made by OpenSSL.

    python -I compiler/tests/slow/aes_gcm_hw_gen.py        (needs the `cryptography` package)
"""
import hashlib, os
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

HERE = os.path.dirname(os.path.abspath(__file__))


def pat(n, seed):
    return bytes((i * 7 + seed * 13 + i * i) & 255 for i in range(n))


lines = []
checks = 0
for ks in (16, 32):
    key, nonce = pat(ks, 3), pat(12, 5)
    for n in (0, 1, 2, 15, 16, 17, 31, 32, 33, 47, 48, 63, 64, 65, 100, 127, 128, 129, 200, 255, 256, 257, 1000, 1023, 1024, 1025, 100001):
        for an in (0, 1, 13, 16, 17, 32, 40, 64, 100, 1000):
            sealed = AESGCM(key).encrypt(nonce, pat(n, n + an), pat(an, an + 1))
            lines.append("%d %d %d %s" % (ks * 8, n, an, hashlib.sha256(sealed).hexdigest()[:32]))
            checks += 5 + (1 if n > 0 else 0)
lines.append("checks %d bad 0" % checks)
with open(os.path.join(HERE, "aes_gcm_hw.out"), "w", newline="\n") as f:
    f.write("\n".join(lines) + "\n")
