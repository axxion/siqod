#!/usr/bin/env python3
"""Independent check of `std.save` (compiler/tests/save). Reads the output of `src/main.sq` (a file given as the argument, else stdin)
and, for every `hex NAME VERSION HEX` line, parses the container with Python's own hashlib, hmac, zlib and `cryptography`:
the layout, the SHA-256 trailer, the ChaCha20-Poly1305 seal, the zlib stream, the payload and the version, and for the files that are
not compressed the whole file is rebuilt and compared byte for byte (the deflate stream of a compressed one is the library's own, so
its bytes are checked by decoding them). It also checks that the `NAME LEN CRC32` line of each case matches its hex, and the key of
`save.key`. Exit status 0 when everything agrees."""
import hashlib, hmac, struct, sys, zlib
from cryptography.hazmat.primitives.ciphers.aead import ChaCha20Poly1305


def lcg(n, seed):
    s, out = seed, []
    for _ in range(n):
        s = (s * 1103515245 + 12345) % 2147483648
        out.append((s >> 16) & 255)
    return bytes(out)


def hkdf(secret, app):
    prk = hmac.new(app, secret, hashlib.sha256).digest()
    t = hmac.new(prk, b"siqod save v1" + b"\x01", hashlib.sha256).digest()
    return t


FOX = b"the quick brown fox jumps over the lazy dog. " * 5
KEY = hkdf(b"secret", b"mygame")
PAYLOADS = {
    "empty": (1, b"", False, False),
    "tiny": (7, b"hello", False, False),
    "tiny_z": (7, b"hello", True, False),
    "fox": (3, FOX, False, False),
    "fox_z": (3, FOX, True, False),
    "noise_z": (2, lcg(120, 5), True, False),
    "a_z": (4294967295, b"a" * 200, True, False),
    "tiny_k": (1, b"hello", False, True),
    "a_zk": (9, b"a" * 200, True, True),
    "fox_zk": (3, FOX, True, True),
}


def parse(b):
    assert b[:4] == b"SQSV" and b[4] == 1 and b[6:8] == b"\0\0", "header"
    flags = b[5]
    version, raw, stored = struct.unpack("<III", b[8:20])
    assert len(b) == 20 + stored + 32, "length"
    assert hashlib.sha256(b[:-32]).digest() == b[-32:], "sha256"
    body = b[20:20 + stored]
    if flags & 2:
        nonce, sealed = body[:12], body[12:]
        body = ChaCha20Poly1305(KEY).decrypt(nonce, sealed, b[:20])
        assert nonce == hmac.new(KEY, b[:20] + body, hashlib.sha256).digest()[:12], "nonce"
    if flags & 1:
        body = zlib.decompress(body)
    assert len(body) == raw, "raw length"
    return flags, version, body


def build(version, payload, key):
    stored = len(payload) + (28 if key else 0)
    head = b"SQSV" + bytes([1, 2 if key else 0, 0, 0]) + struct.pack("<III", version, len(payload), stored)
    inner = payload
    if key:
        nonce = hmac.new(KEY, head + payload, hashlib.sha256).digest()[:12]
        inner = nonce + ChaCha20Poly1305(KEY).encrypt(nonce, payload, head)
    allb = head + inner
    return allb + hashlib.sha256(allb).digest()


def main():
    text = open(sys.argv[1]).read() if len(sys.argv) > 1 else sys.stdin.read()
    lines = text.splitlines()
    summary = {}
    checked = 0
    for ln in lines:
        p = ln.split(" ")
        if p[0] == "key":
            assert p[1] == KEY.hex(), "key"
            checked += 1
        elif p[0] in PAYLOADS and len(p) == 4:
            summary[p[0]] = (int(p[1]), int(p[2]))
    for ln in lines:
        p = ln.split(" ")
        if p[0] != "hex":
            continue
        name, ver, data = p[1], int(p[2]), bytes.fromhex(p[3])
        version, payload, z, k = PAYLOADS[name]
        flags, v, body = parse(data)
        assert (v, body) == (version, payload), name
        assert bool(flags & 2) == k, name
        if not (flags & 1):
            assert data == build(version, payload, k), name + ": rebuilt bytes differ"
        assert summary[name] == (len(data), zlib.crc32(data)), name + ": length or crc"
        checked += 1
    assert checked >= 11, checked
    print("ok", checked, "files checked")


main()
