#!/usr/bin/env python3
"""Writes compiler/tests/slow/tls_hybrid_vectors.sq.in: the ML-KEM-768 known answers of NIST ACVP that the hybrid group test of `std.tls` (item 9.445) puts into
a ClientHello and a ServerHello, taken from compiler/tests/mlkem/src/vectors.sq (which gen_mlkem_vectors.py wrote from the ACVP files), and the RFC 7748 section 6.1 X25519 vectors.

Usage: python compiler/tests/tools/gen_tls_hybrid_vectors.py [--check]
"""
import re
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[3]


def set_768():
    text = (ROOT / "compiler/tests/mlkem/src/vectors.sq").read_text(encoding="utf-8")
    body = text[text.index("pub fn set_768()"):]
    body = body[:body.index("\n}\n")]
    return re.findall(r'"([0-9a-f]*)"', body)


def generate():
    v = set_768()
    dk = v[2]
    ek_keygen = dk[2 * 1152: 2 * (1152 + 1184)]
    assert len(ek_keygen) == 2368 and len(v[4]) == 2368 and len(v[5]) == 2176 and len(v[7]) == 4800 and len(v[8]) == 2176
    o = ["// Written by compiler/tests/tools/gen_tls_hybrid_vectors.py: ML-KEM-768 vectors of NIST ACVP (keyGen: d, z and the encapsulation key; encapsulation: m, ek, ciphertext, secret;",
         "// decapsulation: dk, ciphertext, secret) and the X25519 vectors of RFC 7748 6.1. Do not edit by hand."]
    def fn(name, value):
        o.append("fn %s()->Str{\n\"%s\"\n}" % (name, value))
    fn("hy_d", v[0])
    fn("hy_z", v[1])
    fn("hy_keygen_ek", ek_keygen)
    fn("hy_m", v[3])
    fn("hy_enc_ek", v[4])
    fn("hy_enc_ct", v[5])
    fn("hy_enc_k", v[6])
    fn("hy_dec_dk", v[7])
    fn("hy_dec_ct", v[8])
    fn("hy_dec_k", v[9])
    fn("hy_alice_priv", "77076d0a7318a57d3c16c17251b26645df4c2f87ebc0992ab177fba51db92c2a")
    fn("hy_alice_pub", "8520f0098930a754748b7ddcb43ef75a0dbf3a0d26381af4eba4a98eaa9b4e6a")
    fn("hy_bob_priv", "5dab087e624a8a4b79e17f8b83800ee66f3bb1292618b6fd1c2f8b27ff88e0eb")
    fn("hy_bob_pub", "de9edb7d7b7dc1b4d35b61c2ece435373f8343c85b78674dadfc7e146f882b4f")
    fn("hy_x_shared", "4a5d9d5ba4ce2de1728e3bf480350f25e07e21c947d19e3376f09b3c1e161742")
    return "\n".join(o) + "\n"


def main():
    path = ROOT / "compiler/tests/slow/tls_hybrid_vectors.sq.in"
    new = generate()
    if "--check" in sys.argv:
        sys.exit(0 if path.exists() and path.read_text(encoding="utf-8") == new else 1)
    path.write_text(new, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    main()
