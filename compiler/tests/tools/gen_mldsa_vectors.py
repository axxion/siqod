#!/usr/bin/env python3
"""Writes compiler/tests/mldsa/src/vectors.sq: a few known-answer vectors per parameter set, taken from the NIST ACVP files for ML-DSA (FIPS 204).

Usage: python compiler/tests/tools/gen_mldsa_vectors.py ACVP_DIR

ACVP_DIR holds the folders ML-DSA-keyGen-FIPS204, ML-DSA-sigGen-FIPS204-tr1 and ML-DSA-sigVer-FIPS204 (the `internalProjection.json` of each). The large files stay
outside the repository; the tests that read all of them find the directory in SIQ_ACVP_DIR. Keys and signatures are kept as their SHA3-256 where the test only has to
compare them (hashlib's SHA-3 is OpenSSL's); the verification vectors carry the whole public key and signature. The shortest message of each kind is taken.
"""
import hashlib
import json
import sys
from pathlib import Path

SETS = ["ML-DSA-44", "ML-DSA-65", "ML-DSA-87"]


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
    kg = load(d, "ML-DSA-keyGen-FIPS204")
    sg = load(d, "ML-DSA-sigGen-FIPS204-tr1")
    sv = load(d, "ML-DSA-sigVer-FIPS204")
    out = []
    out.append("// Known-answer vectors of NIST ACVP for ML-DSA (FIPS 204), a few per parameter set, written by compiler/tests/tools/gen_mldsa_vectors.py. Hexadecimal text; a key or a signature that the")
    out.append("// test only compares is its SHA3-256. Each set is a list: 0 seed, 1 SHA3-256 of the public key, 2 SHA3-256 of the private key (keyGen); 3 seed, 4 message, 5 context, 6 SHA3-256 of the")
    out.append("// signature (pure, deterministic); 7 seed, 8 message, 9 context, 10 rnd, 11 SHA3-256 of the signature (pure, hedged); 12 seed, 13 hash name, 14 message, 15 context, 16 rnd, 17 SHA3-256 of the")
    out.append("// signature (pre-hash, hedged); 18 seed, 19 mu, 20 rnd, 21 SHA3-256 of the signature (external mu, hedged); 22 public key, 23 message, 24 context, 25 signature (valid, pure);")
    out.append("// 26 public key, 27 message, 28 context, 29 signature (invalid, pure); 30 public key, 31 mu, 32 signature (valid, external mu).")
    for param in SETS:
        k = next(g for g in kg if g["parameterSet"] == param)["tests"][0]
        seedfmt = lambda g, t: g.get("keyFormat") == "seed"
        _, a = pick(sg, param, lambda g, t: seedfmt(g, t) and g["deterministic"] and g["preHash"] == "pure" and g["signatureInterface"] == "external")
        _, b = pick(sg, param, lambda g, t: seedfmt(g, t) and not g["deterministic"] and g["preHash"] == "pure" and g["signatureInterface"] == "external")
        _, c = pick(sg, param, lambda g, t: seedfmt(g, t) and not g["deterministic"] and g["preHash"] == "preHash" and t["hashAlg"] in ("SHA2-256", "SHA2-384", "SHA2-512", "SHA3-256", "SHAKE-128", "SHAKE-256"))
        _, m = pick(sg, param, lambda g, t: seedfmt(g, t) and not g["deterministic"] and g["externalMu"] is True, key=lambda t: len(t["mu"]))
        _, v1 = pick(sv, param, lambda g, t: g["preHash"] == "pure" and g["signatureInterface"] == "external" and t["testPassed"] is True)
        _, v0 = pick(sv, param, lambda g, t: g["preHash"] == "pure" and g["signatureInterface"] == "external" and t["testPassed"] is False)
        _, vm = pick(sv, param, lambda g, t: g["externalMu"] is True and t["testPassed"] is True, key=lambda t: len(t["mu"]))
        vals = [k["seed"], h(k["pk"]), h(k["sk"]),
                a["seed"], a["message"], a["context"], h(a["signature"]),
                b["seed"], b["message"], b["context"], b["rnd"], h(b["signature"]),
                c["seed"], c["hashAlg"], c["message"], c["context"], c["rnd"], h(c["signature"]),
                m["seed"], m["mu"], m["rnd"], h(m["signature"]),
                v1["pk"], v1["message"], v1["context"], v1["signature"],
                v0["pk"], v0["message"], v0["context"], v0["signature"],
                vm["pk"], vm["mu"], vm["signature"]]
        name = param.replace("ML-DSA-", "")
        out.append("pub fn set_%s()->List[Str]{" % name)
        out.append("[" + ",\n".join('"%s"' % (v.lower() if all(ch in "0123456789ABCDEFabcdef" for ch in v) and v != "" and not v.startswith(("SHA", "none")) else v) for v in vals) + "]")
        out.append("}")
    # SHAKE and the samplers need no vectors of their own: they are tested against the bit-by-bit text in the test blocks.
    path = Path(__file__).resolve().parent.parent / "mldsa" / "src" / "vectors.sq"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(("\n".join(out) + "\n").encode("utf-8"))
    print("wrote", path, path.stat().st_size)


main()
