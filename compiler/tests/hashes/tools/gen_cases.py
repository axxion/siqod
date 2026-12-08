#!/usr/bin/env python3
"""Writes compiler/tests/hashes/expected.txt and expected_fast.txt (item 7.31): what `src/main.sq` must print.

The answers are Python's: hashlib (SHA-2, BLAKE2b, PBKDF2), hmac, and the `cryptography` package (OpenSSL) for ChaCha20, Poly1305,
ChaCha20-Poly1305 and AES-GCM. The cases mirror `src/main.sq` line for line, so a change to one is a change to the other.

    python compiler/tests/hashes/tools/gen_cases.py            write the two files
    python compiler/tests/hashes/tools/gen_cases.py --check    compare them with what the script computes (status 1 when they differ)
"""
import hashlib, hmac, sys
from pathlib import Path
from cryptography.hazmat.primitives.ciphers import Cipher, algorithms
from cryptography.hazmat.primitives.ciphers.aead import AESGCM, ChaCha20Poly1305
from cryptography.hazmat.primitives.poly1305 import Poly1305

HERE = Path(__file__).resolve().parent.parent
lines = []  # (text, full_only)
full_only = False


def seq(a, b, n):
    return bytes((i * a + b) % 251 for i in range(n))


def emit(name, data):
    lines.append(("%s %s" % (name, data.hex()), full_only))


def say(name, text):
    lines.append(("%s %s" % (name, text), full_only))


def emit_all(name, parts):
    emit(name, hashlib.sha256(b"".join(parts)).digest()) if False else lines.append(("%s %s" % (name, hashlib.sha256(b"".join(parts)).hexdigest()), full_only))


def sha(alg, d):
    return hashlib.new(alg, d).digest()


def hm(alg, k, d):
    return hmac.new(k, d, alg).digest()


def b2(d, n, key=b""):
    return hashlib.blake2b(d, digest_size=n, key=key).digest()


def streamed(alg, data, chunk):
    h = hashlib.new(alg)
    for at in range(0, len(data), chunk):
        h.update(data[at:at + chunk])
    return h.digest()


def chacha20(key, nonce, ctr, data):
    c = Cipher(algorithms.ChaCha20(key, ctr.to_bytes(4, "little") + nonce), mode=None).encryptor()
    return c.update(data)


def hkdf_expand(alg, prk, info, n):
    out, t, i = b"", b"", 1
    while len(out) < n:
        t = hm(alg, prk, t + info + bytes([i]))
        out += t
        i += 1
    return out[:n]


def cases():
    global full_only
    full_only = False
    key20, key100 = seq(5, 1, 20), seq(5, 1, 100)
    lengths = [0, 1, 2, 3, 31, 32, 33, 54, 55, 56, 57, 63, 64, 65, 111, 112, 113, 119, 120, 127, 128, 129, 191, 192, 193, 255, 256, 257, 300]
    for n in lengths:
        d = seq(7, 3, n)
        emit("sha256-%d" % n, sha("sha256", d))
        emit("sha384-%d" % n, sha("sha384", d))
        emit("sha512-%d" % n, sha("sha512", d))
        emit("blake2b256-%d" % n, b2(d, 32))
        emit("blake2b512-%d" % n, b2(d, 64))
        emit("hmac256-%d" % n, hm("sha256", key20, d))
        emit("hmac512-%d" % n, hm("sha512", key100, d))
        emit("hash-sha256-%d" % n, sha("sha256", d))
    s256, s384, s512, b256, b512, hmc, kb = [], [], [], [], [], [], []
    for n in range(301):
        d = seq(3, n % 7, n)
        s256.append(sha("sha256", d))
        s384.append(sha("sha384", d))
        s512.append(sha("sha512", d))
        b256.append(b2(d, 1 + n % 64))
        b512.append(b2(d, 64))
        hmc.append(hm("sha256", seq(1, n, n % 90), d))
        kb.append(b2(d, 32, seq(2, n, n % 65)))
    emit_all("sweep-sha256", s256)
    emit_all("sweep-sha384", s384)
    emit_all("sweep-sha512", s512)
    emit_all("sweep-blake2b-var", b256)
    emit_all("sweep-blake2b512", b512)
    emit_all("sweep-hmac256", hmc)
    emit_all("sweep-blake2b-keyed", kb)
    emit("abc-sha256", sha("sha256", b"abc"))
    emit("abc-sha384", sha("sha384", b"abc"))
    emit("abc-sha512", sha("sha512", b"abc"))
    emit("abc-blake2b", b2(b"abc", 64))
    emit("two-block-sha256", sha("sha256", b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"))
    emit("two-block-sha512", sha("sha512", b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmnoijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"))
    stream = seq(11, 2, 1000)
    for c in [1, 3, 7, 55, 56, 63, 64, 65, 127, 128, 129, 500, 1000]:
        emit("stream-sha256-%d" % c, streamed("sha256", stream, c))
        emit("stream-sha384-%d" % c, streamed("sha384", stream, c))
        emit("stream-sha512-%d" % c, streamed("sha512", stream, c))
    emit("mid-first", sha("sha256", seq(1, 1, 100)))
    emit("mid-second", sha("sha256", seq(1, 1, 100) + seq(2, 2, 100)))
    long = seq(13, 5, 2000)
    emit("slice-sha256", sha("sha256", long[1:1500]))
    emit("slice-sha512", sha("sha512", long[3:1999]))
    emit("slice-blake2b", b2(long[5:1800], 64))
    for kl in [0, 1, 31, 32, 33, 63, 64, 65, 100, 127, 128, 129, 200]:
        k = seq(9, kl, kl)
        emit("hmac256-key%d" % kl, hm("sha256", k, seq(7, 3, 100)))
        emit("hmac384-key%d" % kl, hm("sha384", k, seq(7, 3, 100)))
        emit("hmac512-key%d" % kl, hm("sha512", k, seq(7, 3, 100)))
    for kl in [0, 1, 32, 64]:
        for dl in [1, 20, 32, 64]:
            for n in [0, 1, 127, 128, 129, 300]:
                emit("blake2b-k%d-d%d-n%d" % (kl, dl, n), b2(seq(7, 3, n), dl, seq(5, 2, kl)))
    emit("hkdf256-extract", hm("sha256", seq(1, 2, 13), seq(3, 4, 22)))
    emit("hkdf256-expand", hkdf_expand("sha256", seq(5, 6, 32), seq(7, 8, 10), 82))
    emit("hkdf512-expand", hkdf_expand("sha512", seq(5, 6, 64), seq(7, 8, 10), 200))
    for pw in [0, 5, 70, 200]:
        for it in [1, 2, 5]:
            emit("pbkdf2-256-p%d-i%d" % (pw, it), hashlib.pbkdf2_hmac("sha256", seq(2, 3, pw), seq(4, 5, 16), it, 70))
            emit("pbkdf2-512-p%d-i%d" % (pw, it), hashlib.pbkdf2_hmac("sha512", seq(2, 3, pw), seq(4, 5, 16), it, 100))
    ckey, nonce = seq(3, 1, 32), seq(9, 4, 12)
    for n in [0, 1, 3, 4, 5, 63, 64, 65, 127, 128, 129, 300]:
        for ctr in [0, 1, 7]:
            emit("chacha20-n%d-c%d" % (n, ctr), chacha20(ckey, nonce, ctr, seq(5, ctr, n)))
    for n in [0, 1, 15, 16, 17, 31, 32, 33, 64, 100, 1000]:
        emit("poly1305-%d" % n, Poly1305.generate_tag(seq(6, 2, 32), seq(8, n % 5, n)))
    chacha = ChaCha20Poly1305(ckey)
    aes128, aes256 = AESGCM(seq(4, 7, 16)), AESGCM(seq(4, 7, 32))
    for n in [0, 1, 15, 16, 17, 63, 64, 65, 300]:
        for a in [0, 5, 16, 33]:
            emit("chacha-seal-%d-%d" % (n, a), chacha.encrypt(nonce, seq(5, n, n), seq(2, a, a)))
            say("chacha-open-%d-%d" % (n, a), "true")
    for n in [0, 1, 16, 17, 100]:
        for a in [0, 13]:
            emit("aes128-seal-%d-%d" % (n, a), aes128.encrypt(nonce, seq(5, n, n), seq(2, a, a)))
            say("aes128-open-%d-%d" % (n, a), "true")
            emit("aes256-seal-%d-%d" % (n, a), aes256.encrypt(nonce, seq(5, n, n), seq(2, a, a)))
            say("aes256-open-%d-%d" % (n, a), "true")
    say("hardware and portable paths agree", "true")
    full_only = True
    a = b"a" * 1000000
    emit("million-a-sha256", sha("sha256", a))
    emit("million-a-sha384", sha("sha384", a))
    emit("million-a-sha512", sha("sha512", a))
    emit("million-a-blake2b", b2(a, 64))
    m = seq(13, 5, 1048576)
    emit("mib-sha256", sha("sha256", m))
    emit("mib-sha384", sha("sha384", m))
    emit("mib-sha512", sha("sha512", m))
    emit("mib-blake2b256", b2(m, 32))
    emit("mib-blake2b-keyed", b2(m, 64, seq(3, 3, 64)))
    emit("mib-hmac256", hm("sha256", seq(5, 1, 20), m))
    emit("mib-hmac512", hm("sha512", seq(5, 1, 100), m))
    emit("mib-stream-sha256", streamed("sha256", m, 4093))
    emit("mib-stream-sha512", streamed("sha512", m, 65537))
    emit("mib-chacha20", chacha20(ckey, nonce, 1, m)[1048000:1048576])
    emit("mib-chacha-seal-tag", chacha.encrypt(nonce, m, seq(2, 3, 3))[1048576:1048592])
    emit("mib-poly1305", Poly1305.generate_tag(seq(6, 2, 32), m))


def main():
    cases()
    full = "".join(t + "\n" for t, _ in lines)
    fast = "".join(t + "\n" for t, f in lines if not f)
    if "--check" in sys.argv:
        ok = (HERE / "expected.txt").read_bytes().decode().replace("\r\n", "\n") == full and (HERE / "expected_fast.txt").read_bytes().decode().replace("\r\n", "\n") == fast
        print("expected files %s" % ("match" if ok else "DIFFER"))
        sys.exit(0 if ok else 1)
    (HERE / "expected.txt").write_bytes(full.encode())
    (HERE / "expected_fast.txt").write_bytes(fast.encode())
    print("wrote %d lines (%d fast)" % (len(lines), sum(1 for _, f in lines if not f)))


main()
