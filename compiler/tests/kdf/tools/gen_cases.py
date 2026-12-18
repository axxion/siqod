#!/usr/bin/env python3
"""Writes `src/main.sq`, `expected.txt` and `expected_fast.txt` of the package `compiler/tests/kdf`, or with `--check` only compares what the
Python side computes with the committed `expected.txt` (the test `python_agrees_with_the_expected_lines` runs it).

The reference answers come from Python's hashlib (blake2b, pbkdf2_hmac, scrypt: OpenSSL) and for Argon2 from the `cryptography` package (OpenSSL's Argon2,
independent of this repository) when it is installed; without it, from `argon2_ref.py` (a second implementation in pure Python that shares nothing with
`std.crypto`, itself checked against the three vectors of RFC 9106 and, where `cryptography` exists, against it). The PHC strings are built here with
the format of the PHC string specification, not taken from `std.crypto`. Every case is flagged `fast` (cheap enough for the interpreter) or not."""
import base64
import hashlib
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
sys.path.insert(0, HERE)
import argon2_ref  # noqa: E402

try:
    from cryptography.hazmat.primitives.kdf.argon2 import Argon2d, Argon2i, Argon2id
    HAVE_OPENSSL_ARGON2 = True
except Exception:  # pragma: no cover
    HAVE_OPENSSL_ARGON2 = False


def seq(a, b, n):
    return bytes((i * a + b) % 251 for i in range(n))


def argon2(typ, pw, salt, m, t, p, n, secret=b"", ad=b""):
    if HAVE_OPENSSL_ARGON2:
        cls = [Argon2d, Argon2i, Argon2id][typ]
        return cls(salt=salt, length=n, iterations=t, lanes=p, memory_cost=m, secret=secret or None, ad=ad or None).derive(pw)
    return argon2_ref.argon2(typ, pw, salt, m, t, p, n, secret, ad)


def b64(b):
    return base64.b64encode(b).decode().rstrip("=")


class Out:
    def __init__(self):
        self.code = []
        self.lines = []  # (fast, text)

    def case(self, fast, name, expr, value):
        """`expr` is the Siqod expression of type Bytes, `value` what it must be."""
        ind = "" if fast else "if full{\n"
        end = "" if fast else "}\n"
        self.code.append(f'{ind}emit("{name}",{expr})\n{end}')
        self.lines.append((fast, f"{name} {value.hex()}"))

    def text(self, fast, name, expr, value):
        ind = "" if fast else "if full{\n"
        end = "" if fast else "}\n"
        self.code.append(f'{ind}say("{name}",{expr})\n{end}')
        self.lines.append((fast, f"{name} {value}"))


def siq_bytes(b, name):
    return b


def build():
    o = Out()
    # BLAKE2b: RFC 7693 appendix A and the edges of the 128-byte block, with and without a key.
    o.case(True, "blake2b-abc", 'crypto.blake2b("abc".to_bytes(),64,Bytes.of([]))', hashlib.blake2b(b"abc").digest())
    for size in [0, 1, 63, 64, 127, 128, 129, 255, 256, 257, 1000]:
        for dl in [1, 20, 32, 64]:
            for kl in [0, 1, 32, 64]:
                if (dl + kl + size) % 3 and not (dl == 64 and kl == 64):
                    continue
                d, k = seq(7, 3, size), seq(5, 1, kl)
                o.case(True, f"blake2b-{size}-{dl}-{kl}", f"crypto.blake2b(seq(7,3,{size}),{dl},seq(5,1,{kl}))", hashlib.blake2b(d, digest_size=dl, key=k).digest())
    # PBKDF2: RFC 7914 section 11 and sweeps of the lengths that matter (key longer than the block, output over one digest).
    o.case(True, "pbkdf2-rfc7914-1", 'crypto.pbkdf2(crypto.Hash.Sha256,"passwd".to_bytes(),"salt".to_bytes(),1,64)', hashlib.pbkdf2_hmac("sha256", b"passwd", b"salt", 1, 64))
    o.case(False, "pbkdf2-rfc7914-80000", 'crypto.pbkdf2(crypto.Hash.Sha256,"Password".to_bytes(),"NaCl".to_bytes(),80000,64)', hashlib.pbkdf2_hmac("sha256", b"Password", b"NaCl", 80000, 64))
    for alg, hn in [("Sha256", "sha256"), ("Sha384", "sha384"), ("Sha512", "sha512")]:
        for pl in [0, 1, 63, 64, 65, 128, 129, 200]:
            for sl in [0, 1, 16, 100]:
                for it, dk in [(1, 20), (2, 32), (3, 65), (10, 129), (1000, 1)]:
                    if (pl + sl + it + dk) % 4:
                        continue
                    pw, salt = seq(3, 9, pl), seq(11, 2, sl)
                    o.case(it < 1000, f"pbkdf2-{hn}-{pl}-{sl}-{it}-{dk}", f"crypto.pbkdf2(crypto.Hash.{alg},seq(3,9,{pl}),seq(11,2,{sl}),{it},{dk})", hashlib.pbkdf2_hmac(hn, pw, salt, it, dk))
    for alg, hn, it in [("Sha256", "sha256", 100000), ("Sha384", "sha384", 50000), ("Sha512", "sha512", 100000)]:
        o.case(False, f"pbkdf2-{hn}-{it}", f"crypto.pbkdf2(crypto.Hash.{alg},seq(3,9,20),seq(11,2,16),{it},48)", hashlib.pbkdf2_hmac(hn, seq(3, 9, 20), seq(11, 2, 16), it, 48))
    # scrypt: RFC 7914 section 12 and sweeps.
    o.case(True, "scrypt-rfc7914-1", 'crypto.scrypt(Bytes.of([]),Bytes.of([]),16,1,1,64)', hashlib.scrypt(b"", salt=b"", n=16, r=1, p=1, dklen=64))
    o.case(False, "scrypt-rfc7914-2", 'crypto.scrypt("password".to_bytes(),"NaCl".to_bytes(),1024,8,16,64)', hashlib.scrypt(b"password", salt=b"NaCl", n=1024, r=8, p=16, dklen=64, maxmem=1 << 30))
    o.case(False, "scrypt-rfc7914-3", 'crypto.scrypt("pleaseletmein".to_bytes(),"SodiumChloride".to_bytes(),16384,8,1,64)', hashlib.scrypt(b"pleaseletmein", salt=b"SodiumChloride", n=16384, r=8, p=1, dklen=64, maxmem=1 << 30))
    for n, r, p, dk, pl, sl in [(2, 1, 1, 16, 1, 1), (4, 2, 1, 40, 5, 8), (8, 1, 3, 32, 0, 4), (16, 1, 2, 32, 12, 16), (32, 3, 1, 20, 64, 9), (64, 4, 2, 48, 70, 33), (256, 1, 1, 64, 7, 16), (128, 2, 2, 100, 8, 8)]:
        pw, salt = seq(13, 5, pl), seq(17, 7, sl)
        o.case(n * r * p <= 256, f"scrypt-{n}-{r}-{p}-{dk}-{pl}-{sl}", f"crypto.scrypt(seq(13,5,{pl}),seq(17,7,{sl}),{n},{r},{p},{dk})", hashlib.scrypt(pw, salt=salt, n=n, r=r, p=p, dklen=dk, maxmem=1 << 30))
    for n, r, p in [(4096, 8, 1), (32768, 8, 1), (1024, 16, 2)]:
        o.case(False, f"scrypt-{n}-{r}-{p}", f"crypto.scrypt(seq(13,5,10),seq(17,7,16),{n},{r},{p},32)", hashlib.scrypt(seq(13, 5, 10), salt=seq(17, 7, 16), n=n, r=r, p=p, dklen=32, maxmem=1 << 30))
    # Argon2: RFC 9106 section 5 (with the secret and the associated data) and sweeps over the three variants.
    names = ["Argon2d", "Argon2i", "Argon2id"]
    for typ in range(3):
        o.case(True, f"argon2-rfc9106-{names[typ].lower()}",
               f"crypto.argon2_keyed(crypto.Argon2Type.{names[typ]},fill(1,32),fill(2,16),fill(3,8),fill(4,12),32,3,4,32)",
               argon2(typ, bytes([1]) * 32, bytes([2]) * 16, 32, 3, 4, 32, bytes([3]) * 8, bytes([4]) * 12))
    for typ in range(3):
        for m, t, p, n, pl, sl in [(8, 1, 1, 4, 0, 8), (16, 2, 2, 32, 1, 9), (24, 3, 1, 65, 10, 16), (32, 1, 4, 129, 32, 16),
                                   (40, 2, 3, 33, 9, 12), (64, 3, 2, 100, 20, 20), (100, 2, 1, 1025, 5, 8), (130, 1, 3, 64, 64, 64)]:
            pw, salt = seq(19, 4, pl), seq(23, 6, sl)
            o.case(m <= 64, f"argon2-{names[typ].lower()}-{m}-{t}-{p}-{n}-{pl}-{sl}",
                   f"crypto.argon2(crypto.Argon2Type.{names[typ]},seq(19,4,{pl}),seq(23,6,{sl}),{m},{t},{p},{n})", argon2(typ, pw, salt, m, t, p, n))
    for typ in range(3):
        for m, t, p in [(256, 3, 2), (1024, 2, 4), (2048, 1, 1), (4096, 3, 8), (19456, 2, 1)]:
            o.case(False, f"argon2-{names[typ].lower()}-{m}-{t}-{p}", f"crypto.argon2(crypto.Argon2Type.{names[typ]},seq(19,4,12),seq(23,6,16),{m},{t},{p},32)", argon2(typ, seq(19, 4, 12), seq(23, 6, 16), m, t, p, 32))
    o.case(False, "argon2id-64MiB-3-1", "crypto.argon2(crypto.Argon2Type.Argon2id,seq(19,4,12),seq(23,6,16),65536,3,1,32)", argon2(2, seq(19, 4, 12), seq(23, 6, 16), 65536, 3, 1, 32))

    # PHC strings: what password_hash_with_salt writes, what password_check says of them and of damaged ones.
    def phc_argon(typ, pw, salt, m, t, p, n=32):
        return f"${['argon2d', 'argon2i', 'argon2id'][typ]}$v=19$m={m},t={t},p={p}${b64(salt)}${b64(argon2(typ, pw, salt, m, t, p, n))}"

    def phc_scrypt(pw, salt, ln, r, p, n=32):
        return f"$scrypt$ln={ln},r={r},p={p}${b64(salt)}${b64(hashlib.scrypt(pw, salt=salt, n=1 << ln, r=r, p=p, dklen=n, maxmem=1 << 30))}"

    def phc_pbkdf2(h, pw, salt, it):
        n = 32 if h == "sha256" else 64
        return f"$pbkdf2-{h}$i={it},l={n}${b64(salt)}${b64(hashlib.pbkdf2_hmac(h, pw, salt, it, n))}"

    salt16 = seq(29, 1, 16)
    good = []
    for pw in ["", "p", "correct horse battery staple", "pässwörd é中"]:
        pwb = pw.encode()
        for name, expr, text in [
            ("argon2id-small", "crypto.PasswordParams.Argon2id{memory_kib:32,passes:2,lanes:2}", phc_argon(2, pwb, salt16, 32, 2, 2)),
            ("scrypt-small", "crypto.PasswordParams.Scrypt{log_n:4,r:2,p:1}", phc_scrypt(pwb, salt16, 4, 2, 1)),
            ("pbkdf2-256", "crypto.PasswordParams.Pbkdf2{hash:crypto.Hash.Sha256,iterations:50}", phc_pbkdf2("sha256", pwb, salt16, 50)),
            ("pbkdf2-512", "crypto.PasswordParams.Pbkdf2{hash:crypto.Hash.Sha512,iterations:50}", phc_pbkdf2("sha512", pwb, salt16, 50)),
        ]:
            tag = f"{name}-{len(pwb)}"
            lit = '"' + pw.replace("\\", "\\\\").replace('"', '\\"') + '"'
            o.text(True, f"phc-{tag}", f"crypto.password_hash_with_salt({lit},{expr},seq(29,1,16))", text)
            o.text(True, f"verify-{tag}", f"verdict(crypto.password_check({lit},\"{text}\",crypto.password_limits()))", "true")
            o.text(True, f"verify-wrong-{tag}", f"verdict(crypto.password_check({lit}+\"x\",\"{text}\",crypto.password_limits()))", "false")
            o.text(True, f"rehash-same-{tag}", f"yes(crypto.password_needs_rehash(\"{text}\",{expr}))", "false")
            good.append((text, lit))
    base = phc_argon(2, b"pw", salt16, 32, 2, 2)
    o.text(False, "phc-argon2d-i", f"crypto.password_hash_with_salt(\"pw\",crypto.PasswordParams.Argon2id{{memory_kib:32,passes:2,lanes:2}},seq(29,1,16))", base)
    for typ in (0, 1):
        t = phc_argon(typ, b"pw", salt16, 32, 2, 2)
        o.text(True, f"verify-{names[typ].lower()}", f"verdict(crypto.password_check(\"pw\",\"{t}\",crypto.password_limits()))", "true")
        o.text(True, f"rehash-{names[typ].lower()}", f"yes(crypto.password_needs_rehash(\"{t}\",crypto.PasswordParams.Argon2id{{memory_kib:32,passes:2,lanes:2}}))", "true")
    o.text(True, "rehash-cost", f"yes(crypto.password_needs_rehash(\"{base}\",crypto.PasswordParams.Argon2id{{memory_kib:64,passes:2,lanes:2}}))", "true")
    # damaged and hostile strings: every one is an answer, never a trap
    h = base.split("$")
    bad = {
        "empty": ("", "Malformed"), "dollar": ("$", "Malformed"), "plain": ("password", "Malformed"), "bcrypt": ("$2b$10$abcdefghijklmnopqrstuuabcdefghijklmnopqrstuvwxyz0123456", "Unsupported"),
        "version-16": (base.replace("v=19", "v=16"), "Unsupported"), "version-none": (base.replace("$v=19", ""), "Malformed"), "version-x": (base.replace("v=19", "x=19"), "Malformed"),
        "params-order": (base.replace("m=32,t=2,p=2", "t=2,m=32,p=2"), "Malformed"), "params-missing": (base.replace(",p=2", ""), "Malformed"),
        "params-extra": (base.replace("p=2", "p=2,x=1"), "Malformed"), "number-sign": (base.replace("t=2", "t=+2"), "Malformed"), "number-zero-lead": (base.replace("t=2", "t=02"), "Malformed"),
        "number-long": (base.replace("t=2", "t=1234567890"), "Malformed"), "number-empty": (base.replace("t=2", "t="), "Malformed"),
        "mem-too-small": (base.replace("m=32", "m=15"), "Malformed"), "passes-zero": (base.replace("t=2", "t=0"), "Malformed"), "lanes-zero": (base.replace("p=2", "p=0"), "Malformed"),
        "mem-huge": (base.replace("m=32", "m=4000000"), "TooCostly"), "passes-huge": (base.replace("t=2", "t=999999"), "TooCostly"), "lanes-huge": (base.replace("p=2$", "p=99$").replace("m=32", "m=1000"), "TooCostly"),
        "salt-short": (f"$argon2id$v=19$m=32,t=2,p=2${b64(b'1234567')}${h[5]}", "Malformed"), "salt-empty": (f"$argon2id$v=19$m=32,t=2,p=2$ ${h[5]}", "Malformed"),
        "salt-bad-char": (base.replace(h[4], "!!!!"), "Malformed"), "salt-padded": (base.replace(h[4], h[4] + "=="), "Malformed"), "salt-mod-1": (base.replace(h[4], "AAAAA"), "Malformed"),
        "hash-short": (f"$argon2id$v=19$m=32,t=2,p=2${h[4]}${b64(b'123')}", "Malformed"), "hash-missing": ("$argon2id$v=19$m=32,t=2,p=2$" + h[4], "Malformed"),
        "extra-field": (base + "$x", "Malformed"), "scrypt-ln-huge": ("$scrypt$ln=40,r=8,p=1$" + h[4] + "$" + h[5], "TooCostly"), "scrypt-ln-zero": ("$scrypt$ln=0,r=8,p=1$" + h[4] + "$" + h[5], "Malformed"),
        "scrypt-mem": ("$scrypt$ln=24,r=64,p=1$" + h[4] + "$" + h[5], "TooCostly"), "scrypt-p": ("$scrypt$ln=4,r=1,p=1000$" + h[4] + "$" + h[5], "TooCostly"),
        "pbkdf2-huge": ("$pbkdf2-sha256$i=900000000$" + h[4] + "$" + h[5], "TooCostly"), "pbkdf2-zero": ("$pbkdf2-sha256$i=0$" + h[4] + "$" + h[5], "Malformed"),
        "pbkdf2-l-mismatch": ("$pbkdf2-sha256$i=5,l=40$" + h[4] + "$" + h[5], "Malformed"), "pbkdf2-sha1": ("$pbkdf2-sha1$i=5$" + h[4] + "$" + h[5], "Unsupported"),
        "long": ("$" + "a" * 2000, "Malformed"), "crypt-sha512": ("$6$rounds=5000$saltsalt$abc", "Unsupported"),
    }
    for k, (text, want) in bad.items():
        o.text(True, f"hostile-{k}", f"verdict(crypto.password_check(\"pw\",\"{text}\",crypto.password_limits()))", want)
    # the same string with limits chosen by the caller
    o.text(True, "limits-raised", f"verdict(crypto.password_check(\"pw\",\"{bad['mem-huge'][0].replace('m=4000000', 'm=64')}\",crypto.password_limits()))", "false")
    o.text(True, "limits-lowered", f"verdict(crypto.password_check(\"pw\",\"{base}\",crypto.PasswordLimits{{max_memory_kib:16,max_passes:10,max_lanes:16,max_iterations:100}}))", "TooCostly")
    o.text(True, "verify-bool-hostile", "yes(crypto.password_verify(\"pw\",\"$argon2id$v=19$m=4000000,t=1,p=1$AAAAAAAAAAAAAAAA$AAAAAAAAAAAAAAAA\"))", "false")
    return o


HEADER = """// Generated by `tools/gen_cases.py`: the cases of `expected.txt`, one line each (`siq run src/main.sq` prints the cheap ones, `-- full` all of them).
use std.crypto
fn seq(a:Int,b:Int,n:Int)->Bytes{
Bytes.of((0..n).map(|i|(i*a+b)%251))
}
fn fill(c:Int,n:Int)->Bytes{
Bytes.of([c]*n)
}
fn emit(name:Str,b:Bytes){
print("{name} {b.hex()}")
}
fn yes(b:Bool)->Str{
if b{"true"}else{"false"}
}
fn say(name:Str,text:Str){
print("{name} {text}")
}
fn verdict(r:Res[Bool,crypto.PasswordErr])->Str{
match r{
ok(true)=>"true"
ok(false)=>"false"
err(crypto.PasswordErr.Malformed)=>"Malformed"
err(crypto.PasswordErr.Unsupported)=>"Unsupported"
err(crypto.PasswordErr.TooCostly)=>"TooCostly"
}
}
fn main(){
let full=args().contains("full")
"""


def main():
    o = build()
    full = "\n".join(t for _, t in o.lines) + "\n"
    fast = "\n".join(t for f, t in o.lines if f) + "\n"
    if "--check" in sys.argv:
        want = open(os.path.join(ROOT, "expected.txt"), encoding="utf-8", newline="").read().replace("\r\n", "\n")
        if want != full:
            for a, b in zip(want.split("\n"), full.split("\n")):
                if a != b:
                    print("first difference:\n committed:", a, "\n python   :", b)
                    break
            sys.exit(1)
        print(f"expected.txt agrees with Python ({len(o.lines)} lines, Argon2 from {'OpenSSL (cryptography)' if HAVE_OPENSSL_ARGON2 else 'argon2_ref.py'})")
        return
    os.makedirs(os.path.join(ROOT, "src"), exist_ok=True)
    open(os.path.join(ROOT, "src", "main.sq"), "w", encoding="utf-8", newline="\n").write(HEADER + "".join(o.code) + "}\n")
    open(os.path.join(ROOT, "expected.txt"), "w", encoding="utf-8", newline="\n").write(full)
    open(os.path.join(ROOT, "expected_fast.txt"), "w", encoding="utf-8", newline="\n").write(fast)
    print(f"{len(o.lines)} cases, {fast.count(chr(10))} cheap")


main()
