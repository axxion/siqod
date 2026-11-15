"""The expectations of `suite.sq`: every file of `suite/` (PngSuite, Willem van Schaik) decoded to 8-bit RGBA by
an independent decoder (Python's zlib, the rules of `std.png`: the high byte of a 16-bit sample, a shallower
gray sample scaled to 0..255, no gamma), as `name WIDTHxHEIGHT crc32 adler32` of the RGBA bytes, or `name error`
for the files that are broken on purpose (`x*.png`).

    python reference.py            writes expected.txt
    python reference.py --pillow   also compares every image of 8 bits or less with Pillow's decoding
"""
import os
import struct
import sys
import zlib

HERE = os.path.dirname(os.path.abspath(__file__))


class Bad(Exception):
    pass


def paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    return b if pb <= pc else c


def sample(row, depth, k):
    if depth == 8:
        return row[k]
    if depth == 16:
        return row[2 * k] * 256 + row[2 * k + 1]
    bit = k * depth
    return (row[bit // 8] >> (8 - depth - bit % 8)) & ((1 << depth) - 1)


def byte_of(v, depth):
    if depth == 8:
        return v
    if depth == 16:
        return v >> 8
    return v * 255 // ((1 << depth) - 1)


def decode(data):
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise Bad("signature")
    at = 8
    header = None
    palette = b""
    alphas = b""
    idat = []
    idat_done = False
    while True:
        if at + 12 > len(data):
            raise Bad("truncated")
        (length,) = struct.unpack(">I", data[at:at + 4])
        if at + 12 + length > len(data):
            raise Bad("truncated")
        tag = data[at + 4:at + 8]
        body = data[at + 8:at + 8 + length]
        (crc,) = struct.unpack(">I", data[at + 8 + length:at + 12 + length])
        if zlib.crc32(tag + body) != crc:
            raise Bad("crc")
        at += 12 + length
        if header is None and tag != b"IHDR":
            raise Bad("first chunk")
        if tag == b"IHDR":
            if header is not None or length != 13:
                raise Bad("IHDR")
            header = struct.unpack(">IIBBBBB", body)
        elif tag == b"PLTE":
            if length == 0 or length % 3 or length > 768:
                raise Bad("PLTE")
            palette = body
        elif tag == b"tRNS":
            alphas = body
        elif tag == b"IDAT":
            if idat_done:
                raise Bad("IDAT order")
            idat.append(body)
        elif tag == b"IEND":
            break
        elif not tag[0] & 32:
            raise Bad("critical chunk")
        if tag != b"IDAT" and idat:
            idat_done = True
    width, height, depth, kind, comp, filt, lace = header
    if width == 0 or height == 0:
        raise Bad("size")
    depths = {0: [1, 2, 4, 8, 16], 2: [8, 16], 3: [1, 2, 4, 8], 4: [8, 16], 6: [8, 16]}
    if depth not in depths.get(kind, []) or comp or filt or lace > 1:
        raise Bad("header")
    if not idat:
        raise Bad("no IDAT")
    if kind == 3 and not palette:
        raise Bad("no palette")
    try:
        raw = zlib.decompress(b"".join(idat))
    except zlib.error:
        raise Bad("zlib")
    chans = {0: 1, 2: 3, 3: 1, 4: 2, 6: 4}[kind]
    bits = chans * depth
    unit = max(1, bits // 8)
    passes = [(0, 0, 1, 1)]
    if lace:
        passes = [(0, 0, 8, 8), (4, 0, 8, 8), (0, 4, 4, 8), (2, 0, 4, 4), (0, 2, 2, 4), (1, 0, 2, 2), (0, 1, 1, 2)]
    out = bytearray(width * height * 4)
    pos = 0
    for x0, y0, dx, dy in passes:
        pw = (width - x0 + dx - 1) // dx
        ph = (height - y0 + dy - 1) // dy
        if pw <= 0 or ph <= 0:
            continue
        rowlen = (pw * bits + 7) // 8
        prev = bytearray(rowlen)
        for r in range(ph):
            if pos + 1 + rowlen > len(raw):
                raise Bad("short data")
            ft = raw[pos]
            if ft > 4:
                raise Bad("filter")
            cur = bytearray(rowlen)
            for i in range(rowlen):
                x = raw[pos + 1 + i]
                a = cur[i - unit] if i >= unit else 0
                b = prev[i]
                c = prev[i - unit] if i >= unit else 0
                cur[i] = (x + [0, a, b, (a + b) // 2, paeth(a, b, c)][ft]) & 255
            pos += 1 + rowlen
            for k in range(pw):
                alpha = 255
                if kind == 0:
                    g = sample(cur, depth, k)
                    red = green = blue = byte_of(g, depth)
                    if len(alphas) >= 2 and g == alphas[0] * 256 + alphas[1]:
                        alpha = 0
                elif kind == 2:
                    s = [sample(cur, depth, 3 * k + j) for j in range(3)]
                    red, green, blue = (byte_of(v, depth) for v in s)
                    if len(alphas) >= 6 and s == [alphas[2 * j] * 256 + alphas[2 * j + 1] for j in range(3)]:
                        alpha = 0
                elif kind == 3:
                    ix = sample(cur, depth, k)
                    if ix * 3 + 2 >= len(palette):
                        raise Bad("palette index")
                    red, green, blue = palette[ix * 3:ix * 3 + 3]
                    if ix < len(alphas):
                        alpha = alphas[ix]
                elif kind == 4:
                    red = green = blue = byte_of(sample(cur, depth, 2 * k), depth)
                    alpha = byte_of(sample(cur, depth, 2 * k + 1), depth)
                else:
                    red, green, blue, alpha = (byte_of(sample(cur, depth, 4 * k + j), depth) for j in range(4))
                o = ((y0 + r * dy) * width + x0 + k * dx) * 4
                out[o:o + 4] = bytes([red, green, blue, alpha])
            prev = cur
    return width, height, depth, bytes(out)


def main():
    suite = os.path.join(HERE, "suite")
    lines = []
    for name in sorted(os.listdir(suite)):
        if not name.endswith(".png"):
            continue
        data = open(os.path.join(suite, name), "rb").read()
        try:
            width, height, depth, rgba = decode(data)
        except Bad:
            lines.append(f"{name} error")
            continue
        lines.append(f"{name} {width}x{height} {zlib.crc32(rgba):08x} {zlib.adler32(rgba):08x}")
        if "--pillow" in sys.argv and depth <= 8:
            from PIL import Image
            im = Image.open(os.path.join(suite, name))
            theirs = im.convert("RGBA").tobytes()
            if theirs != rgba:
                print(f"{name}: differs from Pillow")
    with open(os.path.join(HERE, "expected.txt"), "w", newline="\n") as f:
        f.write("\n".join(lines) + "\n")
    print(f"{len(lines)} files, {sum(1 for l in lines if l.endswith(' error'))} refused")


if __name__ == "__main__":
    main()
