"""Makes the JPEG fixtures of `compiler/tests/jpeg/data` and the lines of `compiler/tests/jpeg/expected.txt`.

Needs Pillow (built on libjpeg-turbo) and numpy:  python make_fixtures.py DIR
The images are synthetic (gradients, edges and noise from a fixed seed). Most files are encoded by Pillow, with the options
in its name, the others by the small encoder below (sampling Pillow does not write); the reference is what Pillow's decoder (libjpeg-turbo: slow integer IDCT, fancy upsampling, fixed-point
YCbCr) gives, written as RGBA, and the lines `name WxH crc` printed here are the first of `expected.txt` (the ones
`src/main.sq` prints first; `check_jpeg.py` compares them with Pillow again). `std.jpeg` is meant to give those bytes exactly.
"""
import io
import struct
import sys
import zlib
from pathlib import Path

import numpy as np
from PIL import Image


def picture(w, h, seed, gray=False):
    rng = np.random.default_rng(seed)
    y, x = np.mgrid[0:h, 0:w]
    r = (x * 255 // max(w - 1, 1) + rng.integers(0, 24, (h, w))) % 256
    g = (y * 255 // max(h - 1, 1) + (x // 3 % 2) * 90) % 256
    b = ((x + y) * 7 + rng.integers(0, 60, (h, w))) % 256
    img = np.stack([r, g, b], axis=2).astype(np.uint8)
    # a hard edge and a flat patch, so there are both busy and empty blocks
    img[h // 3 :, : w // 2] = (img[h // 3 :, : w // 2] // 2 + 128).astype(np.uint8)
    img[: h // 4, w // 2 :] = (200, 30, 30)
    im = Image.fromarray(img, "RGB")
    return im.convert("L") if gray else im


def save(im, **kw):
    out = io.BytesIO()
    im.save(out, "JPEG", **kw)
    return out.getvalue()


def adobe(transform):
    body = b"Adobe" + struct.pack(">HHHB", 100, 0, 0, transform)
    return b"\xff\xee" + struct.pack(">H", len(body) + 2) + body


ZZ = [0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20, 13, 6, 7, 14, 21, 28,
      35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59, 52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63]


def segments(data):
    """The (marker, body) pairs of a JPEG file up to its first scan."""
    out = []
    at = 2
    while data[at + 1] != 0xDA:
        n = struct.unpack(">H", data[at + 2 : at + 4])[0]
        out.append((data[at + 1], data[at + 4 : at + 2 + n]))
        at += 2 + n
    return out


def huffman_codes(body):
    counts = body[1:17]
    syms = body[17:]
    code, k, table = 0, 0, {}
    for length in range(1, 17):
        for _ in range(counts[length - 1]):
            table[syms[k]] = (code, length)
            code += 1
            k += 1
        code <<= 1
    return table


class Bits:
    def __init__(self):
        self.out = bytearray()
        self.acc = 0
        self.n = 0

    def put(self, value, length):
        self.acc = (self.acc << length) | (value & ((1 << length) - 1))
        self.n += length
        while self.n >= 8:
            b = (self.acc >> (self.n - 8)) & 255
            self.out.append(b)
            if b == 255:
                self.out.append(0)
            self.n -= 8
        self.acc &= (1 << self.n) - 1

    def flush(self):
        if self.n:
            self.put((1 << (8 - self.n)) - 1, 8 - self.n)


def category(v):
    return abs(v).bit_length()


def encode_block(bits, q, dc_t, ac_t, pred):
    """One quantised block (natural order, ints) coded with the tables; returns the new DC predictor."""
    z = [int(q[ZZ[i]]) for i in range(64)]
    diff = z[0] - pred
    s = category(diff)
    bits.put(*dc_t[s])
    if s:
        bits.put(diff if diff > 0 else diff + (1 << s) - 1, s)
    run = 0
    for i in range(1, 64):
        v = z[i]
        if v == 0:
            run += 1
            continue
        while run > 15:
            bits.put(*ac_t[0xF0])
            run -= 16
        s = category(v)
        bits.put(*ac_t[(run << 4) | s])
        bits.put(v if v > 0 else v + (1 << s) - 1, s)
        run = 0
    if run:
        bits.put(*ac_t[0])
    return z[0]


def encode(im, factors, quality=85, interleaved=True, restart=0, wide_q=False):
    """A baseline JPEG of an RGB (or L) image with the sampling factors `factors` ((h, v) per component), made without
    a library: the standard Huffman tables and the quantisation tables Pillow writes for `quality`."""
    ref = save(im.convert("RGB").resize((16, 16)), quality=quality, subsampling=0)
    segs = segments(ref)
    dqt = [b for m, b in segs if m == 0xDB]
    dht = [b for m, b in segs if m == 0xC4]
    qt = {}
    for body in dqt:
        k = 0
        while k < len(body):
            tq = body[k] & 15
            qt[tq] = np.array(list(body[k + 1 : k + 65]))
            k += 65
    qnat = {t: np.zeros(64) for t in qt}
    for t in qt:
        for i in range(64):
            qnat[t][ZZ[i]] = qt[t][i]
    tables = {}
    for body in dht:
        tables[(body[0] >> 4, body[0] & 15)] = huffman_codes(body)
    gray = im.mode == "L"
    w, h = im.size
    ncomp = 1 if gray else 3
    hmax = max(f[0] for f in factors)
    vmax = max(f[1] for f in factors)
    mw, mh = -(-w // (8 * hmax)), -(-h // (8 * vmax))
    if gray:
        planes_full = [np.asarray(im, dtype=np.float64)]
    else:
        ycc = np.asarray(im.convert("YCbCr"), dtype=np.float64)
        planes_full = [ycc[:, :, c] for c in range(3)]
    mats = np.array([[np.sqrt(1 / 8) if u == 0 else np.sqrt(2 / 8) * np.cos((2 * x + 1) * u * np.pi / 16) for x in range(8)] for u in range(8)])
    planes = []
    for c in range(ncomp):
        fh, fv = factors[c]
        big = np.pad(planes_full[c], ((0, mh * 8 * vmax - h), (0, mw * 8 * hmax - w)), mode="edge")
        sh, sv = hmax // fh, vmax // fv
        if sh > 1 or sv > 1:
            big = big.reshape(big.shape[0] // sv, sv, big.shape[1] // sh, sh).mean(axis=(1, 3))
        planes.append(big)

    def quantised(c, by, bx):
        blk = planes[c][by * 8 : by * 8 + 8, bx * 8 : bx * 8 + 8] - 128
        co = mats @ blk @ mats.T
        qq = qnat[0 if c == 0 else 1].reshape(8, 8)
        return np.rint(co / qq).astype(int).reshape(64)

    out = bytearray(b"\xff\xd8")
    for body in dqt:
        out += b"\xff\xdb" + struct.pack(">H", len(body) + 2) + body
    sof = struct.pack(">BHHB", 8, h, w, ncomp)
    for c in range(ncomp):
        sof += bytes([c + 1, (factors[c][0] << 4) | factors[c][1], 0 if c == 0 else 1])
    out += b"\xff\xc0" + struct.pack(">H", len(sof) + 2) + sof
    for body in dht:
        out += b"\xff\xc4" + struct.pack(">H", len(body) + 2) + body
    if restart:
        out += b"\xff\xdd" + struct.pack(">HH", 4, restart)

    def scan(comps, units):
        """`units`: a list of MCUs, each a list of (component, by, bx)."""
        sos = bytes([len(comps)])
        for c in comps:
            sos += bytes([c + 1, 0x00 if c == 0 else 0x11])
        sos += bytes([0, 63, 0])
        head = b"\xff\xda" + struct.pack(">H", len(sos) + 2) + sos
        bits = Bits()
        preds = {c: 0 for c in comps}
        count = 0
        rst = 0
        body = bytearray()
        for mcu in units:
            if restart and count and count % restart == 0:
                bits.flush()
                body += bits.out + bytes([0xFF, 0xD0 + rst])
                rst = (rst + 1) % 8
                bits = Bits()
                preds = {c: 0 for c in comps}
            for c, by, bx in mcu:
                t = 0 if c == 0 else 1
                preds[c] = encode_block(bits, quantised(c, by, bx), tables[(0, t)], tables[(1, t)], preds[c])
            count += 1
        bits.flush()
        body += bits.out
        return head + bytes(body)

    if interleaved:
        units = []
        for my in range(mh):
            for mx in range(mw):
                units.append([(c, my * factors[c][1] + dy, mx * factors[c][0] + dx) for c in range(ncomp) for dy in range(factors[c][1]) for dx in range(factors[c][0])])
        out += scan(list(range(ncomp)), units)
    else:
        for c in range(ncomp):
            cw = -(-w * factors[c][0] // hmax)
            ch = -(-h * factors[c][1] // vmax)
            units = [[(c, by, bx)] for by in range(-(-ch // 8)) for bx in range(-(-cw // 8))]
            out += scan([c], units)
    return bytes(out) + b"\xff\xd9"


def main(dest):
    dest = Path(dest)
    dest.mkdir(parents=True, exist_ok=True)
    files = {}
    # size, subsampling, quality, extras
    for name, (w, h), gray, kw in [
        ("gray_17x9", (17, 9), True, dict(quality=90)),
        ("gray_1x1", (1, 1), True, dict(quality=90)),
        ("gray_24x24_q100", (24, 24), True, dict(quality=100)),
        ("c444_17x9", (17, 9), False, dict(quality=85, subsampling=0)),
        ("c422_17x9", (17, 9), False, dict(quality=85, subsampling=1)),
        ("c420_17x9", (17, 9), False, dict(quality=85, subsampling=2)),
        ("c420_1x1", (1, 1), False, dict(quality=85, subsampling=2)),
        ("c420_3x3", (3, 3), False, dict(quality=85, subsampling=2)),
        ("c420_7x5", (7, 5), False, dict(quality=75, subsampling=2)),
        ("c420_33x33", (33, 33), False, dict(quality=75, subsampling=2)),
        ("c422_5x20", (5, 20), False, dict(quality=80, subsampling=1)),
        ("c420_q100", (24, 24), False, dict(quality=100, subsampling=2)),
        ("c420_q1", (24, 24), False, dict(quality=1, subsampling=2)),
        ("c444_q5_opt", (20, 12), False, dict(quality=5, subsampling=0, optimize=True)),
        ("c420_opt", (40, 24), False, dict(quality=70, subsampling=2, optimize=True)),
        ("c420_rst_blocks", (40, 24), False, dict(quality=80, subsampling=2, restart_marker_blocks=2)),
        ("c444_rst_rows", (40, 24), False, dict(quality=80, subsampling=0, restart_marker_rows=1)),
        ("gray_rst", (33, 17), True, dict(quality=80, restart_marker_blocks=3)),
        ("prog_gray", (30, 18), True, dict(quality=85, progressive=True)),
        ("prog_c444", (30, 18), False, dict(quality=85, subsampling=0, progressive=True)),
        ("prog_c422", (30, 18), False, dict(quality=85, subsampling=1, progressive=True)),
        ("prog_c420", (33, 17), False, dict(quality=85, subsampling=2, progressive=True)),
        ("prog_c420_opt", (48, 32), False, dict(quality=60, subsampling=2, progressive=True, optimize=True)),
        ("prog_c420_q100", (24, 24), False, dict(quality=100, subsampling=2, progressive=True)),
        ("prog_c420_rst", (48, 32), False, dict(quality=85, subsampling=2, progressive=True, restart_marker_blocks=2)),
        ("prog_c420_1x1", (1, 1), False, dict(quality=85, subsampling=2, progressive=True)),
    ]:
        files[name] = save(picture(w, h, sum(map(ord, name)), gray), **kw)
    # sampling PIL does not write, from the small encoder above: 4:4:0, 4:1:1, a luma of 2 by 2 over chroma of 1 by 2,
    # and the same without interleaving (one scan per component: the blocks of a scan are those of the component's own size)
    for name, (w, h), factors, kw in [
        ("c440_17x9", (17, 9), [(1, 2), (1, 1), (1, 1)], {}),
        ("c411_21x9", (21, 9), [(4, 1), (1, 1), (1, 1)], {}),
        ("c2x2_over_1x2", (19, 11), [(2, 2), (1, 2), (1, 2)], {}),
        ("c422_ni_19x11", (19, 11), [(2, 1), (1, 1), (1, 1)], dict(interleaved=False)),
        ("c420_ni_19x11", (19, 11), [(2, 2), (1, 1), (1, 1)], dict(interleaved=False)),
        ("c420_enc_rst", (35, 19), [(2, 2), (1, 1), (1, 1)], dict(restart=3)),
        ("gray_ni_9x9", (9, 9), [(1, 1)], dict(interleaved=False)),
        ("c420_enc_q16", (24, 24), [(2, 2), (1, 1), (1, 1)], dict(wide_q=True, quality=40)),
    ]:
        files[name] = encode(picture(w, h, sum(map(ord, name)), len(factors) == 1), factors, **kw)
    # an image whose three components are stored as RGB (the Adobe marker says transform 0)
    plain = files["c444_17x9"]
    assert plain[2:4] == b"\xff\xe0"
    nojfif = plain[:2] + plain[4 + struct.unpack(">H", plain[4:6])[0] :]
    files["c444_nojfif"] = nojfif
    files["rgb_adobe0_17x9"] = nojfif[:2] + adobe(0) + nojfif[2:]
    files["ycc_adobe1_17x9"] = nojfif[:2] + adobe(1) + nojfif[2:]
    # with a JFIF marker the Adobe transform is not looked at: still YCbCr
    files["c444_jfif_adobe0"] = plain[:2] + adobe(0) + plain[2:]
    # files with a comment, an ICC-like APP2 and an EXIF header ahead of the frame
    com = b"\xff\xfe" + struct.pack(">H", 2 + 5) + b"hello"
    app2 = b"\xff\xe2" + struct.pack(">H", 2 + 6) + b"ICC_PR"
    files["c420_markers"] = files["c420_17x9"][:2] + com + app2 + files["c420_17x9"][2:]
    # refused: arithmetic coding (SOF9), lossless (SOF3), 12 bits, four components, a hierarchical frame
    base = files["c444_17x9"]
    sof = base.index(b"\xff\xc0")
    files["bad_arith"] = base[:sof] + b"\xff\xc9" + base[sof + 2 :]
    files["bad_lossless"] = base[:sof] + b"\xff\xc3" + base[sof + 2 :]
    files["bad_12bit"] = base[: sof + 4] + b"\x0c" + base[sof + 5 :]
    files["bad_dhp"] = base[:sof] + b"\xff\xde" + base[sof + 2 :]
    cmyk = Image.new("CMYK", (8, 8), (10, 20, 30, 40))
    files["bad_cmyk"] = save(cmyk, quality=80)
    for name, data in files.items():
        (dest / (name + ".jpg")).write_bytes(data)
    good = [n for n in files if not n.startswith("bad_")]
    src = [
        "// The fixtures, embedded in the program (so it runs on wasm too); made by `tools/make_fixtures.py`, which writes this file.",
        "pub fn names()->List[Str]{",
        "[" + ",".join('"%s"' % n for n in good) + "]",
        "}",
        "pub fn refused()->List[Str]{",
        "[" + ",".join('"%s"' % n for n in files if n.startswith("bad_")) + "]",
        "}",
        "pub fn jpeg_file(name:Str)->Bytes{",
        "match name{",
    ]
    for n in files:
        src.append('"%s"=>comptime embed("../data/%s.jpg")' % (n, n))
    src += ["_=>Bytes.of([])", "}", "}", ""]
    (dest.parent / "src").mkdir(exist_ok=True)
    (dest.parent / "src" / "files.sq").write_bytes(("\n".join(src)).encode())
    lines = []
    for name, data in files.items():
        if name.startswith("bad_"):
            continue
        im = Image.open(io.BytesIO(data))
        im.load()
        rgba = im.convert("RGBA")
        raw = rgba.tobytes()
        lines.append(f"{name} {rgba.width}x{rgba.height} {zlib.crc32(raw):08x}")
    print("\n".join(lines))


main(sys.argv[1])
