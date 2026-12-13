#!/usr/bin/env python3
"""Writes compiler/tests/mlkem/src/vectors.sq: a few known-answer vectors per parameter set, taken from the NIST ACVP files for ML-KEM (FIPS 203).

Usage: python compiler/tests/tools/gen_mlkem_vectors.py ACVP_DIR

ACVP_DIR holds the folders ML-KEM-keyGen-FIPS203, ML-KEM-encapDecap-FIPS203 and ML-KEM-encapDecap-FIPS203-tr1 (the `internalProjection.json` of each). The
large files stay outside the repository; the tests that read all of them find the directory in SIQ_ACVP_DIR.
"""
import hashlib
import json
import sys
from pathlib import Path

SETS = ["ML-KEM-512", "ML-KEM-768", "ML-KEM-1024"]


def load(d, name):
    return json.loads((Path(d) / name / "internalProjection.json").read_text(encoding="utf-8"))["testGroups"]


def pick(groups, param, function, pred=lambda t: True, key_format=None):
    for g in groups:
        if g["parameterSet"] == param and g.get("function") == function and (key_format is None or g.get("keyFormat") == key_format):
            for t in g["tests"]:
                if pred(t):
                    return t
    raise SystemExit("no test: %s %s" % (param, function))


def main():
    d = sys.argv[1]
    kg = load(d, "ML-KEM-keyGen-FIPS203")
    ed = load(d, "ML-KEM-encapDecap-FIPS203")
    tr = load(d, "ML-KEM-encapDecap-FIPS203-tr1")
    out = []
    out.append("// Known-answer vectors of NIST ACVP for ML-KEM (FIPS 203), a few per parameter set, written by compiler/tests/tools/gen_mlkem_vectors.py. Hexadecimal text.")
    out.append("// Each set is a list: 0 d, 1 z, 2 dk (the key of d and z: its ek is the slice from 384 k), 3 m, 4 ek, 5 c, 6 k (encapsulation of m under ek), 7 dk, 8 c, 9 k (decapsulation, a valid")
    out.append("// ciphertext), 10 dk, 11 c, 12 k (a modified ciphertext: the key of the implicit rejection), 13 d, 14 z, 15 c, 16 k (tr1: the decryption passes and the re-encryption fails),")
    out.append("// 17 ek with a coefficient of 3329 or more, 18 dk whose stored hash is wrong.")
    for param in SETS:
        k = kg and next(g for g in kg if g["parameterSet"] == param)["tests"][0]
        enc = pick(ed, param, "encapsulation")
        dv = pick(ed, param, "decapsulation", lambda t: t["reason"] == "valid decapsulation")
        dm = pick(ed, param, "decapsulation", lambda t: t["reason"] == "modified ciphertext")
        tf = pick(tr, param, "decapsulation", lambda t: t["reason"] == "decrypt pass decapsulation fail", key_format="seed")
        eb = pick(ed, param, "encapsulationKeyCheck", lambda t: not t["testPassed"])
        db = pick(ed, param, "decapsulationKeyCheck", lambda t: not t["testPassed"])
        kk = {"ML-KEM-512": 2, "ML-KEM-768": 3, "ML-KEM-1024": 4}[param]
        assert k["ek"] == k["dk"][2 * 384 * kk: 2 * (768 * kk + 32)]
        vals = [k["d"], k["z"], k["dk"], enc["m"], enc["ek"], enc["c"], enc["k"], dv["dk"], dv["c"], dv["k"], dm["dk"], dm["c"], dm["k"], tf["d"], tf["z"], tf["c"], tf["k"], eb["ek"], db["dk"]]
        name = param.replace("ML-KEM-", "")
        out.append("pub fn set_%s()->List[Str]{" % name)
        out.append("[" + ",\n".join('"%s"' % v.lower() for v in vals) + "]")
        out.append("}")
    # SHA-3 and SHAKE of FIPS 202 on messages around the block sizes (rates 136, 72, 168, 136), from hashlib: four texts a case (name, message length, output length, output in hex).
    # The message is the bytes (7 i + 3) mod 256.
    out.append("// SHA-3 and SHAKE (hashlib): name, message length, output length, output; the message is the bytes (7 i + 3) mod 256.")
    out.append("pub fn sha_cases()->List[Str]{")
    cases = []
    for name, lens, outlen in [("sha3_256", [0, 1, 135, 136, 137, 272], 32), ("sha3_512", [0, 1, 71, 72, 73, 144], 64), ("shake128", [0, 1, 167, 168, 169, 336], 200), ("shake256", [0, 1, 135, 136, 137, 272], 300)]:
        for n in lens:
            msg = bytes((7 * i + 3) & 255 for i in range(n))
            h = hashlib.new(name, msg)
            res = h.hexdigest() if name.startswith("sha3") else h.hexdigest(outlen)
            cases.append('"%s","%d","%d","%s"' % (name, n, outlen, res))
    out.append("[" + ",\n".join(cases) + "]")
    out.append("}")
    path = Path(__file__).resolve().parents[1] / "mlkem" / "src" / "vectors.sq"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(out) + "\n", encoding="utf-8", newline="\n")
    print("wrote", path, path.stat().st_size)


if __name__ == "__main__":
    main()
