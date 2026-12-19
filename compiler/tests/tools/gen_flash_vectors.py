#!/usr/bin/env python3
"""Known answers for std.flash, made by a second implementation written from the format descriptions (not from the Siqod code).

Run with `python -I gen_flash_vectors.py > compiler/tests/flash/src/vectors.sq` and then `siq fmt compiler/tests/flash/src/vectors.sq` (the tracked file is the formatted text). Standard library only (zlib for CRC-32, hashlib for SHA-256).
"""
import hashlib
import struct
import zlib


def pat(n, k):
    return bytes(((i * 7 + k) & 255) for i in range(n))


def crc_mpeg2(d):
    c = 0xFFFFFFFF
    for x in d:
        c ^= x << 24
        for _ in range(8):
            c = ((c << 1) ^ 0x04C11DB7) & 0xFFFFFFFF if c & 0x80000000 else (c << 1) & 0xFFFFFFFF
    return c


def slip(p):
    out = bytearray([0xC0])
    for b in p:
        out += b"\xdb\xdc" if b == 0xC0 else b"\xdb\xdd" if b == 0xDB else bytes([b])
    out.append(0xC0)
    return bytes(out)


def xor_sum(d, seed=0xEF):
    c = seed
    for b in d:
        c ^= b
    return c


def req(op, words=(), data=b"", checksum=0):
    body = b"".join(struct.pack("<I", w) for w in words) + data
    return struct.pack("<BBHI", 0, op, len(body), checksum) + body


def data_req(op, seq, data):
    return req(op, (len(data), seq, 0, 0), data, xor_sum(data))


def uf2_block(flags, addr, no, num, fam, payload, tags=b""):
    d = payload + tags
    d += bytes(476 - len(d))
    return struct.pack("<8I", 0x0A324655, 0x9E5D5157, flags, addr, len(payload), no, num, fam) + d + struct.pack("<I", 0x0AB16F30)


def uf2(segs, fam, payload, sector):
    unit = sector or payload
    padded = []
    for addr, data in segs:
        up = -(-len(data) // unit) * unit
        padded.append((addr, data + bytes(up - len(data))))
    total = sum(len(d) // payload for _, d in padded)
    out = b""
    no = 0
    for addr, d in padded:
        for at in range(0, len(d), payload):
            out += uf2_block(0x2000, addr + at, no, total, fam, d[at:at + payload])
            no += 1
    return out


def esp_image(segs, hash_appended, magic=0xE9, chip=5, seed=0xEF):
    h = struct.pack("<BBBBIB3BHBHH4BB", magic, len(segs), 2, 0x20, 0x40380000, 0xEE, 0, 0, 0, chip, 0, 0, 99, 0, 0, 0, 0, hash_appended)
    assert len(h) == 24
    b = h
    cs = seed
    for addr, d in segs:
        b += struct.pack("<II", addr, len(d)) + d
        for x in d:
            cs ^= x
    n = (len(b) + 1 + 15) // 16 * 16
    b += bytes(n - 1 - len(b)) + bytes([cs & 255])
    if hash_appended:
        b += hashlib.sha256(b).digest()
    return b


def hx(b):
    return b.hex()


def lit(name, items):
    print("pub fn %s()->List[Str]{" % name)
    print("[" + ",".join('"%s"' % i for i in items) + "]")
    print("}")


print("// Made by compiler/tests/tools/gen_flash_vectors.py: known answers from a second implementation, written from the format descriptions. Do not edit.")
# SLIP: payload then frame
slips = [b"\x01\x02\x03", b"\xc0", b"\xdb", b"\xc0\xdb\x01\x02", b"\xdb\xdc\xdb\xdd\xc0\xc0", pat(40, 3), bytes(range(256))]
lit("slip_cases", [x for p in slips for x in (hx(p), hx(slip(p)))])
# CRC: data, ieee, mpeg2
crcs = [b"", b"a", b"123456789", pat(100, 5), bytes(252), bytes(range(256)) * 4]
lit("crc_cases", [x for d in crcs for x in (hx(d), "%08x" % zlib.crc32(d), "%08x" % crc_mpeg2(d))])
# requests: expected raw packet of each builder
sync = req(8, (), bytes([7, 7, 0x12, 0x20]) + b"\x55" * 32)
lit("request_cases", [
    hx(sync),
    hx(req(0x0A, (0x40001000,))),
    hx(req(0x09, (0x60000014, 0xDEADBEEF, 0xFFFFFFFF, 100))),
    hx(req(0x0D, (0, 0))),
    hx(req(0x0D, (0,))),
    hx(req(0x0B, (0, 0x400000, 0x10000, 0x1000, 0x100, 0xFFFF))),
    hx(req(0x02, (0x4000, 4, 0x1000, 0x10000, 0))),
    hx(req(0x02, (0x4000, 4, 0x1000, 0x10000))),
    hx(req(0x10, (0x4000, 4, 0x1000, 0x10000, 0))),
    hx(data_req(3, 5, pat(33, 9))),
    hx(data_req(7, 0, b"\xc0\xdb\x01\x02")),
    hx(data_req(0x11, 2, b"")),
    hx(req(0x04, (1,))),
    hx(req(0x12, (0,))),
    hx(req(0x05, (0x100, 1, 0x100, 0x40380000))),
    hx(req(0x06, (0, 0x40380000))),
    hx(req(0x0F, (921600, 0))),
    hx(req(0x0F, (921600, 115200))),
    hx(req(0x13, (0x10000, 0x20000, 0, 0))),
    hx(req(0x14)),
])
# UF2 files by their SHA-256 and length
f1 = uf2([(0x10000100, pat(300, 3))], 0xE48BFF56, 256, 0)
f2 = uf2([(0x10000000, pat(5000, 1))], 0xE48BFF56, 256, 4096)
f3 = uf2([(0x10000000, pat(256, 2)), (0x10001000, pat(700, 4))], 0xE48BFF56, 256, 0)
lit("uf2_cases", [hx(f1[:512]), hashlib.sha256(f1).hexdigest(), "%d" % len(f1),
                  hx(f2[:512]), hashlib.sha256(f2).hexdigest(), "%d" % len(f2),
                  hashlib.sha256(f3).hexdigest(), "%d" % len(f3)])
# ESP images (rules: magic 0xE9, chip 5, seed 0xEF; these are test values, not facts of the chip)
segs = [(0x3FC80000, pat(10, 1)), (0x42000000, pat(33, 6))]
lit("esp_cases", [hx(esp_image(segs, 0)), hx(esp_image(segs, 1)), hx(esp_image([], 0)), hx(esp_image([(0x40000000, pat(7, 2))], 1))])
