#!/usr/bin/env python3
"""Writes compiler/tests/slhdsa/src/vectors.sq: a few known-answer vectors per parameter set, taken from the NIST ACVP files for SLH-DSA (FIPS 205), the six SHAKE sets.

Usage: python compiler/tests/tools/gen_slhdsa_vectors.py ACVP_DIR

ACVP_DIR holds the folders SLH-DSA-keyGen-FIPS205, SLH-DSA-sigGen-FIPS205 and SLH-DSA-sigVer-FIPS205 (the `internalProjection.json` of each). The large files stay outside the repository;
the tests that read all of them find the directory in SIQ_ACVP_DIR. Signatures that a test only compares are their SHA3-256; the verification vector carries the whole signature for the three
sets whose signature is below 17 KB or that are the smallest of their size (128s, 128f, 192s: 7,856, 17,088 and 16,224 bytes), so that the interpreter and wasm builds check a verification too
(they cannot sign: a signature of the `s` sets is millions of hashes). The shortest message of each kind is taken.
"""
import hashlib
import json
import sys
from pathlib import Path

SETS = ["128s", "128f", "192s", "192f", "256s", "256f"]
FULL = ("128s", "128f", "192s")


def load(d, name):
    return json.loads((Path(d) / name / "internalProjection.json").read_text(encoding="utf-8"))["testGroups"]


def h(x):
    return hashlib.sha3_256(bytes.fromhex(x)).hexdigest()


def pick(groups, param, pred, key=lambda t: len(t.get("message", ""))):
    best = None
    for g in groups:
        if g["parameterSet"] != param:
            continue
        for t in g["tests"]:
            if pred(g, t) and (best is None or key(t) < key(best[1])):
                best = (g, t)
    if best is None:
        raise SystemExit("no test for %s" % param)
    return best


def main():
    d = sys.argv[1]
    kg = load(d, "SLH-DSA-keyGen-FIPS205")
    sg = load(d, "SLH-DSA-sigGen-FIPS205")
    sv = load(d, "SLH-DSA-sigVer-FIPS205")
    out = []
    out.append("// Known-answer vectors of NIST ACVP for SLH-DSA (FIPS 205), the SHAKE sets, written by compiler/tests/tools/gen_slhdsa_vectors.py. Hexadecimal text; a signature that the test only compares is its")
    out.append("// SHA3-256. Each set is a list: 0 SK.seed, 1 SK.prf, 2 PK.seed, 3 public key, 4 private key (keyGen); 5 private key, 6 message, 7 context, 8 SHA3-256 of the signature (pure, deterministic);")
    out.append("// 9 private key, 10 message, 11 context, 12 additional randomness, 13 SHA3-256 of the signature (pure, hedged); 14 private key, 15 hash name, 16 message, 17 context, 18 additional randomness,")
    out.append("// 19 SHA3-256 of the signature (pre-hash, hedged); 20 public key, 21 message, 22 context, 23 signature (valid, pure; empty for the sets whose signature is long).")
    for s in SETS:
        param = "SLH-DSA-SHAKE-" + s
        k = next(g for g in kg if g["parameterSet"] == param)["tests"][0]
        _, a = pick(sg, param, lambda g, t: g["deterministic"] and g["preHash"] == "pure" and g["signatureInterface"] == "external")
        _, b = pick(sg, param, lambda g, t: not g["deterministic"] and g["preHash"] == "pure" and g["signatureInterface"] == "external")
        _, c = pick(sg, param, lambda g, t: not g["deterministic"] and g["preHash"] == "preHash" and t["hashAlg"] in ("SHA2-256", "SHA2-384", "SHA2-512", "SHA3-256", "SHAKE-128", "SHAKE-256"))
        _, v = pick(sv, param, lambda g, t: g["preHash"] == "pure" and g["signatureInterface"] == "external" and t["testPassed"] is True)
        vals = [k["skSeed"], k["skPrf"], k["pkSeed"], k["pk"], k["sk"],
                a["sk"], a["message"], a["context"], h(a["signature"]),
                b["sk"], b["message"], b["context"], b["additionalRandomness"], h(b["signature"]),
                c["sk"], c["hashAlg"], c["message"], c["context"], c["additionalRandomness"], h(c["signature"]),
                v["pk"], v["message"], v["context"], v["signature"] if s in FULL else ""]
        out.append("pub fn set_%s()->List[Str]{" % s)
        out.append("[" + ",\n".join('"%s"' % (x.lower() if x != c["hashAlg"] else x) for x in vals) + "]")
        out.append("}")
    path = Path(__file__).resolve().parent.parent / "slhdsa" / "src" / "vectors.sq"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(("\n".join(out) + "\n").encode("utf-8"))
    print("wrote", path, path.stat().st_size)


main()
