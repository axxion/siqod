"""The container `.sqa` of `std.asset` (5.11f) written again in Python from the byte layout of `spec/topics/asset.md`: the lines
`src/asset_lines.sq` (`small_lines`) must print for the small container written without compression, so the layout is
specified twice and the two agree to the byte. Nothing of the library is shared: the planes, the filters (sub, up, paeth and the
PNG heuristic that picks one), the index, the header and the SHA-256 are made here.

    python -I golden_asset.py > ../expected_asset.txt         the lines
    python -I golden_asset.py check FILE                      reads a container the library wrote (zlib planes), with Python's
                                                              own zlib and SHA-256, and compares every plane with the small one
"""
import hashlib, os, struct, sys, zlib

MAJOR, MINOR, HEAD_LEN = 1, 0, 64


def albedo():
    return dict(kind=1, w=5, h=4, n=4, v=[(x * 37 + y * 91 + c * 53 + x * y * 7) % 256 for y in range(4) for x in range(5) for c in range(4)])


def depth():
    return dict(kind=2, w=5, h=4, n=1, v=[(x * 1031 + y * 4093 + 32768 + x * y * 13) % 65536 for y in range(4) for x in range(5)])


def height():
    vals = [struct.unpack("<I", struct.pack("<f", ((x * 3 + y * 5 + c * 7) % 17 - 8) / 16.0))[0] for y in range(3) for x in range(3) for c in range(2)]
    return dict(kind=3, w=3, h=3, n=2, v=vals)


def empty():
    return dict(kind=1, w=4, h=0, n=1, v=[])


SW = {1: 1, 2: 2, 3: 4}


def raw_bytes(p):
    sw = SW[p["kind"]]
    return b"".join(v.to_bytes(sw, "little") for v in p["v"])


def paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def predict(f, a, b, c):
    return a if f == 1 else b if f == 2 else paeth(a, b, c) if f == 3 else 0


def neighbours(v, w, n, x, y, i):
    rl = w * n
    k = y * rl + i
    a = v[k - n] if i >= n else 0
    b = v[k - rl] if y > 0 else 0
    c = v[k - rl - n] if i >= n and y > 0 else 0
    return a, b, c


def filtered(p, f):
    sw = SW[p["kind"]]
    mask = (1 << (8 * sw)) - 1
    rl = p["w"] * p["n"]
    out = []
    for y in range(p["h"]):
        for i in range(rl):
            a, b, c = neighbours(p["v"], p["w"], p["n"], 0, y, i)
            out.append((p["v"][y * rl + i] - predict(f, a, b, c)) & mask)
    return out


def cost(p, f):
    sw = SW[p["kind"]]
    mask = (1 << (8 * sw)) - 1
    rl = p["w"] * p["n"]
    rows = p["h"] if rl == 0 else 16384 // rl
    rows = min(max(rows, 2), p["h"])
    q = dict(p, h=rows, v=p["v"][:rows * rl])
    return sum(min(r, mask + 1 - r) for r in filtered(q, f))


def best_filter(p, opt):
    if opt >= 0:
        return opt if opt <= 3 else 0
    if not p["v"]:
        return 0
    best, f = cost(p, 0), 0
    for g in (1, 2, 3):
        c = cost(p, g)
        if c < best:
            best, f = c, g
    return f


def u16(v): return struct.pack("<H", v)
def u32(v): return struct.pack("<I", v & 0xFFFFFFFF)


def fixed(x):
    import math
    return int(math.floor(x * 256.0 + 0.5))


def write(filter_opt, with_hash):
    planes = [("albedo", albedo()), ("depth", depth()), ("height", height()), ("empty", empty())]
    frames = [
        dict(object=3, clip=1, dir=2, frame=5, px=2.5, py=3.75, planes=[0, -1, 1], anchors=[("hand", 1.5, 2.25)]),
        dict(object=4, clip=0, dir=0, frame=0, px=0.0, py=0.0, planes=[], anchors=[]),
        dict(object=4, clip=0, dir=1, frame=0, px=-1.0, py=7.0, planes=[2, 3], anchors=[]),
    ]
    meta = {"name": "small", "pitch": "50", "note": "é ü"}
    stored = []
    for _, p in planes:
        f = best_filter(p, filter_opt)
        sw = SW[p["kind"]]
        data = b"".join(v.to_bytes(sw, "little") for v in filtered(p, f))
        stored.append((f, data))
    pl = u32(len(planes))
    fr = u32(len(frames))
    me = u32(len(meta))
    plane_size = 4 + sum(36 + len(n.encode()) for n, _ in planes)
    frame_size = 4
    for f in frames:
        frame_size += 24 + 4 * len(f["planes"]) + sum(2 + len(a[0].encode()) + 8 for a in f["anchors"])
    meta_size = 4 + sum(2 + len(k.encode()) + 4 + len(v.encode()) for k, v in meta.items())
    index_len = 24 + plane_size + frame_size + meta_size
    at = HEAD_LEN + index_len
    for (name, p), (f, data) in zip(planes, stored):
        nb = name.encode()
        pl += u16(36 + len(nb)) + bytes([p["kind"], 0, f, 0]) + u32(p["w"]) + u32(p["h"]) + u32(p["n"]) + u32(at) + u32(len(data)) + u32(len(raw_bytes(p))) + u32(zlib.crc32(data)) + u16(len(nb)) + nb
        at += len(data)
    for f in frames:
        rec = 24 + 4 * len(f["planes"]) + sum(2 + len(a[0].encode()) + 8 for a in f["anchors"])
        fr += u16(rec) + u32(f["object"]) + u16(f["clip"]) + u16(f["dir"]) + u16(f["frame"]) + u16(0) + u32(fixed(f["px"])) + u32(fixed(f["py"]))
        fr += bytes([len(f["planes"]), len(f["anchors"])])
        for q in f["planes"]:
            fr += u32(0xFFFFFFFF if q < 0 else q)
        for name, x, y in f["anchors"]:
            fr += u16(len(name.encode())) + name.encode() + u32(fixed(x)) + u32(fixed(y))
    for k in sorted(meta):
        me += u16(len(k.encode())) + k.encode() + u32(len(meta[k].encode())) + meta[k].encode()
    index = u32(1) + u32(len(pl)) + pl + u32(2) + u32(len(fr)) + fr + u32(3) + u32(len(me)) + me
    assert len(index) == index_len
    head = b"SQAS" + u16(MAJOR) + u16(MINOR) + u32(1 if with_hash else 0) + u32(HEAD_LEN) + u32(len(index)) + u32(zlib.crc32(index)) + u32(at) + u32(0) + bytes(32)
    whole = head + index + b"".join(d for _, d in stored)
    if with_hash:
        whole = whole[:32] + hashlib.sha256(whole).digest() + whole[64:]
    return whole


def lines():
    out = []
    for f in (0, 1, 2, 3):
        b = write(f, True)
        out.append("asset raw filter %d %d %s" % (f, len(b), hashlib.sha256(b).hexdigest()))
    b = write(-1, True)
    out.append("asset raw auto %d %s" % (len(b), hashlib.sha256(b).hexdigest()))
    b = write(0, False)
    out.append("asset raw nohash %d %s" % (len(b), hashlib.sha256(b).hexdigest()))
    return out


def unfilter(raw, p, f):
    sw = SW[p["kind"]]
    mask = (1 << (8 * sw)) - 1
    res = [int.from_bytes(raw[i:i + sw], "little") for i in range(0, len(raw), sw)]
    w, n = p["w"], p["n"]
    rl = w * n
    out = [0] * len(res)
    for y in range(p["h"]):
        for i in range(rl):
            a, b, c = neighbours(out, w, n, 0, y, i)
            out[y * rl + i] = (res[y * rl + i] + predict(f, a, b, c)) & mask
    return out


def check(path):
    """Reads a container the way a second implementation would: header, index CRC, SHA-256 of the file, plane CRCs, zlib, filters."""
    d = open(path, "rb").read()
    assert d[:4] == b"SQAS"
    major, minor, flags, hlen, ilen, icrc, total, hi = struct.unpack("<HHIIIIII", d[4:32])
    assert major == 1 and hlen == 64 and total == len(d) and hi == 0 and flags == 1, (major, hlen, total, len(d), flags)
    assert hashlib.sha256(d[:32] + bytes(32) + d[64:]).digest() == d[32:64], "sha256"
    index = d[hlen:hlen + ilen]
    assert zlib.crc32(index) == icrc, "index crc"
    pos, sections = 0, {}
    while pos < len(index):
        kind, ln = struct.unpack("<II", index[pos:pos + 8])
        sections[kind] = index[pos + 8:pos + 8 + ln]
        pos += 8 + ln
    pl = sections[1]
    count = struct.unpack("<I", pl[:4])[0]
    pos = 4
    want = [albedo(), depth(), height(), empty()]
    assert count == len(want)
    packed = 0
    for p in want:
        rec = struct.unpack("<H", pl[pos:pos + 2])[0]
        kind, pack, f, _ = pl[pos + 2:pos + 6]
        w, h, n, off, stored, raw, crc, nl = struct.unpack("<IIIIIIIH", pl[pos + 6:pos + 36])
        name = pl[pos + 36:pos + 36 + nl].decode()
        assert (kind, w, h, n) == (p["kind"], p["w"], p["h"], p["n"]), name
        data = d[off:off + stored]
        assert zlib.crc32(data) == crc, "plane crc " + name
        if pack == 1:
            packed += 1
            data = zlib.decompress(data)
        assert len(data) == raw
        assert unfilter(data, p, f) == p["v"], "plane " + name
        pos += rec
    fr = sections[2]
    assert struct.unpack("<I", fr[:4])[0] == 3
    me = sections[3]
    assert struct.unpack("<I", me[:4])[0] == 3 and "é ü".encode() in me
    print("check ok: %d planes, %d zlib" % (count, packed))


if __name__ == "__main__":
    if len(sys.argv) > 2 and sys.argv[1] == "check":
        check(sys.argv[2])
    else:
        print("\n".join(lines()))
