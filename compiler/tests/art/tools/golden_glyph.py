"""`std.glyph` (5.6e2) written again in Python: the lines `src/glyph_lines.sq` (`text_lines`) must print, so the layout of text (advances in whole pixels, no
kerning, tabs, a missing character drawn as `?`, wrapping at spaces and at overflow, alignment, scale), the outline and the shadow passes, the clipping and
the two blends (the premultiplied one of `gfx.Canvas.blend_span` and the straight one of `draw_plane`) are specified twice and agree to the bit. What is
shared is the one thing a mirror cannot redo: the glyph bitmaps of the library's rasterizer, read from the files the library wrote
(`golden/glyph_atlas.png`, `glyph_edge.png`, `glyph_atlas.txt`).

    python -I golden_glyph.py > ../expected_glyph.txt     the lines
    python -I golden_glyph.py more > ../expected_glyph2.txt   the lines of the second half (styles, runs, kerning, the dynamic atlas; needs fontTools for the kerning)
    python -I golden_glyph.py check                       the goldens of the pictures are what this draws, and the atlas agrees with the font's tables
                                                          (fontTools, when installed: the advances, the vertical metrics, the ink of every glyph inside the
                                                          outline's box, the outline is the grown glyph, the packing has no overlap)
"""
import math, os, struct, sys, zlib

HERE = os.path.dirname(os.path.abspath(__file__))
GOLD = os.path.join(HERE, "..", "golden")
FONT = os.path.join(HERE, "..", "..", "..", "fonts", "NotoSans-Regular-subset.ttf")


# ---- PNG: 8-bit gray and RGBA, all five filters (what the library writes, and what any encoder may)
def read_png(path):
    data = open(path, "rb").read()
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    pos, idat = 8, b""
    w = h = kind = None
    while pos < len(data):
        n, tag = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if tag == b"IHDR":
            w, h, depth, kind, _c, _f, inter = struct.unpack(">IIBBBBB", body)
            assert depth == 8 and inter == 0 and kind in (0, 6)
        elif tag == b"IDAT":
            idat += body
        pos += 12 + n
    ch = 1 if kind == 0 else 4
    raw = zlib.decompress(idat)
    rows, prev, i = [], bytearray(w * ch), 0
    for _y in range(h):
        f = raw[i]
        line = bytearray(raw[i + 1:i + 1 + w * ch])
        i += 1 + w * ch
        for x in range(w * ch):
            a = line[x - ch] if x >= ch else 0
            b = prev[x]
            c = prev[x - ch] if x >= ch else 0
            if f == 1:
                line[x] = (line[x] + a) & 255
            elif f == 2:
                line[x] = (line[x] + b) & 255
            elif f == 3:
                line[x] = (line[x] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[x] = (line[x] + pr) & 255
        rows.append(line)
        prev = line
    return w, h, ch, rows


# ---- the atlas, from the library's own files
class Glyph:
    def __init__(self, code, x, y, w, h, ox, oy, adv):
        self.code, self.x, self.y, self.w, self.h, self.ox, self.oy, self.adv = code, x, y, w, h, ox, oy, adv


class Atlas:
    def __init__(self, load=True):
        self.kern = {}
        if not load:
            self.glyphs, self.fallback = {}, -1
            return
        lines = open(os.path.join(GOLD, "glyph_atlas.txt"), encoding="utf-8").read().split("\n")
        head = [int(v) for v in lines[0].split()]
        self.size, self.ascent, self.descent, self.line, self.outline, self.w, self.h = head
        self.glyphs = {}
        for l in lines[1:]:
            if l:
                g = Glyph(*[int(v) for v in l.split()])
                self.glyphs[g.code] = g
        self.fill = read_png(os.path.join(GOLD, "glyph_atlas.png"))[3]
        self.edge = read_png(os.path.join(GOLD, "glyph_edge.png"))[3]
        self.fallback = 63 if 63 in self.glyphs else -1

    def find(self, code):
        if code in self.glyphs:
            return code
        return self.fallback

    def advance(self, code):
        if code == 9:
            return 4 * self.advance(32)
        if code < 32:
            return 0
        i = self.find(code)
        if i < 0:
            return self.glyphs[32].adv
        return self.glyphs[i].adv

    def kern_of(self, a, b):
        if a < 32 or b < 32:
            return 0
        return self.kern.get((a, b), 0)

    def width(self, s):
        best = cur = 0
        prev = -1
        for ch in s:
            code = ord(ch)
            if code == 10:
                best = max(best, cur)
                cur = 0
                prev = -1
            else:
                cur += self.kern_of(prev, code) + self.advance(code)
                prev = -1 if code < 32 else code
        return max(best, cur)

    def wrap(self, s, width):
        out = []
        for para in split_on(s, 10):
            line = ""
            for word in split_on(para, 32):
                cand = word if line == "" else line + " " + word
                if self.width(cand) <= width:
                    line = cand
                    continue
                if line != "":
                    out.append(line)
                line = word
                if self.width(line) <= width:
                    continue
                cur = ""
                for ch in line:
                    nxt = cur + ch
                    if self.width(nxt) > width and cur != "":
                        out.append(cur)
                        cur = ch
                    else:
                        cur = nxt
                line = cur
            out.append(line)
        return out

    def lines(self, s, st):
        if st["width"] > 0:
            return self.wrap(s, st["width"] // st["scale"])
        return split_on(s, 10)

    def measure(self, s, st):
        ls = self.lines(s, st)
        return max(self.width(l) for l in ls) * st["scale"], len(ls) * self.line * st["scale"]

    def quads(self, s, x, y, st):
        k = st["scale"]
        out = []
        top = y
        for line in self.lines(s, st):
            lw = self.width(line) * k
            off = 0
            if st["align"] == "center":
                off = (st["width"] - lw) >> 1
            elif st["align"] == "right":
                off = st["width"] - lw
            pen = x + off
            base = top + self.ascent * k
            prev = -1
            for ch in line:
                code = ord(ch)
                pen += self.kern_of(prev, code) * k
                i = -1 if code < 32 else self.find(code)
                if i >= 0:
                    g = self.glyphs[i]
                    if g.w > 0:
                        out.append((g.code, pen + g.ox * k, base + g.oy * k, g.w * k, g.h * k, g.x, g.y, g.w, g.h))
                pen += self.advance(code) * k
                prev = -1 if code < 32 else code
            top += self.line * k
        return out

    def passes(self, st):
        edge = st["outline"] is not None and self.outline > 0
        out = []
        if st["shadow"] is not None:
            dx, dy, c = st["shadow"]
            out.append((dx, dy, c, edge))
        if edge:
            out.append((0, 0, st["outline"], True))
        out.append((0, 0, st["color"], False))
        return out

    def coverage(self, q, k, rx, ry, use_edge):
        plane = self.edge if use_edge else self.fill
        return plane[q[6] + ry // k][q[5] + rx // k]


def split_on(s, sep):
    out, cur = [], ""
    for ch in s:
        if ord(ch) == sep:
            out.append(cur)
            cur = ""
        elif ord(ch) != 13:
            cur += ch
    out.append(cur)
    return out


# ---- styles and colours as tuples (r, g, b, a)
def hexc(v):
    return ((v >> 16) & 255, (v >> 8) & 255, v & 255, 255)


def style(color, scale=1, width=0, align="left", outline=None, shadow=None):
    return dict(color=color, scale=scale, width=width, align=align, outline=outline, shadow=shadow)


def div255(x):
    t = x + 128
    return (t + (t >> 8)) >> 8


# ---- the canvas blend: premultiplied words, `scale_px` then `over`
def premul(c):
    r, g, b, a = c
    return [div255(r * a), div255(g * a), div255(b * a), a]


def canvas_blend(px, w, x, y, src, cov):
    s = src if cov >= 255 else [div255(v * cov) for v in src]
    if cov <= 0:
        s = [0, 0, 0, 0]
    if s[3] == 0:
        return
    i = (y * w + x) * 4
    if s[3] == 255:
        px[i:i + 4] = bytes(s)
        return
    inv = 255 - s[3]
    for c in range(4):
        px[i + c] = s[c] + div255(px[i + c] * inv)


def draw_canvas(px, w, h, a, x, y, s, st):
    qs = a.quads(s, x, y, st)
    k = st["scale"]
    for dx, dy, color, edge in a.passes(st):
        src = premul(color)
        for q in qs:
            for ry in range(q[4]):
                yy = q[2] + dy + ry
                if yy < 0 or yy >= h:
                    continue
                for rx in range(q[3]):
                    xx = q[1] + dx + rx
                    if xx < 0 or xx >= w:
                        continue
                    cov = a.coverage(q, k, rx, ry, edge)
                    if cov > 0:
                        canvas_blend(px, w, xx, yy, src, cov)


# ---- the plane blend: straight RGBA
def plane_blend(px, w, x, y, color, cov):
    sa = div255(color[3] * cov)
    if sa == 0:
        return
    i = (y * w + x) * 4
    da = px[i + 3]
    oa = sa + div255(da * (255 - sa))
    den = oa * 255
    for c in range(3):
        num = color[c] * sa * 255 + px[i + c] * da * (255 - sa)
        px[i + c] = min(255, (num + den // 2) // den)
    px[i + 3] = oa


def draw_plane(px, w, h, a, x, y, s, st):
    qs = a.quads(s, x, y, st)
    k = st["scale"]
    for dx, dy, color, edge in a.passes(st):
        for q in qs:
            for ry in range(q[4]):
                yy = q[2] + dy + ry
                if yy < 0 or yy >= h:
                    continue
                for rx in range(q[3]):
                    xx = q[1] + dx + rx
                    if xx < 0 or xx >= w:
                        continue
                    cov = a.coverage(q, k, rx, ry, edge)
                    if cov > 0:
                        plane_blend(px, w, xx, yy, color, cov)


# ---- the cases of `src/glyph_lines.sq`
WIDTHS = ["", "Hello, World!", "Siqod ğüşıöçĞÜŞİÖÇ", "tab\there", "a\nlonger line\nb", "no glyph: \U0001D11E 日本", "ab\r\ncd"]
WRAPS = [
    ("The quick brown fox jumps over the lazy dog", 60),
    ("Supercalifragilisticexpialidocious word", 50),
    ("a  b\n\nc d", 20),
    ("", 10),
    ("İstanbul'da şöyle ığdır çok güzel", 70),
    ("one two three", 1000),
    ("w w w w", 5),
]
MEASURES = [("Hello", 1, 0), ("Hello", 3, 0), ("two\nlines", 2, 0), ("wrap this text please", 2, 60), ("wrap this text please", 1, 60)]
QUADS = [("Quad test ÇĞ", 3, 5, 1, "left"), ("centre\nline two", 40, 9, 2, "center"), ("right aligned text", 10, 10, 1, "right")]
WHITE = hexc(0xFFFFFF)


def canvas_scene(a):
    w, h = 168, 96
    px = bytearray(premul(hexc(0x203040)) * (w * h))
    ink = style(WHITE, outline=hexc(0x000000), shadow=(1, 1, (0, 0, 0, 128)))
    draw_canvas(px, w, h, a, 4, 3, "Siqod ğüşıöçĞÜŞİÖÇ", ink)
    draw_canvas(px, w, h, a, 4, 20, "The quick brown fox jumps over the lazy dog. İstanbul'da şöyle", style(hexc(0xFFE080), width=100))
    draw_canvas(px, w, h, a, 112, 20, "right edge\nof a box", style(hexc(0x80C0FF), width=52, align="right"))
    draw_canvas(px, w, h, a, 84, 72, "Menü", style(hexc(0x80FFA0), scale=2, align="center", outline=hexc(0x102010)))
    draw_canvas(px, w, h, a, -10, 88, "clipped text", style(WHITE))
    draw_canvas(px, w, h, a, 140, 80, "past the edge", style((255, 255, 255, 100)))
    return w, h, to_rgba(px)


def to_rgba(px):
    out = bytearray(len(px))
    for i in range(0, len(px), 4):
        a = px[i + 3]
        if a == 255:
            out[i:i + 4] = px[i:i + 4]
        elif a != 0:
            for c in range(3):
                out[i + c] = min(255, (px[i + c] * 255 + a // 2) // a)
            out[i + 3] = a
    return out


def plane_scene(a):
    w, h = 96, 48
    px = bytearray(w * h * 4)
    draw_plane(px, w, h, a, 2, 2, "Plane", style((255, 64, 64, 200), outline=(0, 0, 0, 160)))
    draw_plane(px, w, h, a, 4, 6, "Plane", style((64, 255, 64, 90), shadow=(2, 2, (0, 0, 255, 200))))
    draw_plane(px, w, h, a, 30, 20, "ab", style(WHITE, scale=3))
    draw_plane(px, w, h, a, -5, 40, "çıkış", style((255, 255, 0, 255)))
    return w, h, px


def crc_hex(b):
    return "%08x" % (zlib.crc32(bytes(b)) & 0xFFFFFFFF)


def lines():
    a = Atlas()
    out = []
    for i, s in enumerate(WIDTHS):
        out.append("glyph width %d %d" % (i, a.width(s)))
    for i, (s, w) in enumerate(WRAPS):
        ls = a.wrap(s, w)
        out.append("glyph wrap %d %d %s" % (i, len(ls), "|".join(ls)))
    for i, (s, k, w) in enumerate(MEASURES):
        mw, mh = a.measure(s, style(WHITE, scale=k, width=w))
        out.append("glyph measure %d %d %d" % (i, mw, mh))
    for i, (s, x, y, k, al) in enumerate(QUADS):
        qs = a.quads(s, x, y, style(WHITE, scale=k, align=al))
        text = "".join("%d %d %d %d %d %d %d %d %d;" % q for q in qs)
        out.append("glyph quads %d %s %d %s" % (i, al, len(qs), crc_hex(text.encode("utf-8"))))
    out.append("glyph canvas " + crc_hex(canvas_scene(a)[2]))
    out.append("glyph plane " + crc_hex(plane_scene(a)[2]))
    return out


# ---- 5.6e2, second half: synthetic styles, text in runs, kerning, the dynamic atlas (`src/glyph2_lines.sq`)
SMALL = " ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz.,-ğüşıİöç"
KERN_SET = " AVATRWYoeaiflt,.-"


def restrict(base, text):
    """The atlas of `base` (the golden one) with only the characters of `text` and the space, as `Atlas.build` with `with_chars` has them."""
    a = Atlas(False)
    a.size, a.ascent, a.descent, a.line, a.outline, a.w, a.h = base.size, base.ascent, base.descent, base.line, base.outline, base.w, base.h
    codes = {ord(c) for c in text} | {32}
    a.glyphs = {c: base.glyphs[c] for c in codes if c in base.glyphs}
    a.fill, a.edge = base.fill, base.edge
    a.fallback = 63 if 63 in a.glyphs else -1
    return a


def grow(plane, w, h, r):
    """The glyph plane grown by the disc `dx*dx + dy*dy <= r*r + r` (each sample the largest around it)."""
    offs = [(dx, dy) for dy in range(-r, r + 1) for dx in range(-r, r + 1) if dx * dx + dy * dy <= r * r + r]
    out = [bytearray(w) for _ in range(h)]
    for y in range(h):
        for x in range(w):
            m = 0
            for dx, dy in offs:
                xx, yy = x + dx, y + dy
                if 0 <= xx < w and 0 <= yy < h and plane[yy][xx] > m:
                    m = plane[yy][xx]
            out[y][x] = m
    return out


def stack(a, bitmaps):
    """Puts the glyph bitmaps `code -> (rows, w, h, ox, oy, adv)` one under the other in the planes of `a` (any layout will do: the pictures do not depend on it)."""
    r = a.outline
    width = max([b[1] for b in bitmaps.values()] + [1])
    fill, edge, y = [], [], 0
    a.glyphs = {}
    for code in sorted(bitmaps):
        rows, w, h, ox, oy, adv = bitmaps[code]
        if w == 0:
            a.glyphs[code] = Glyph(code, 0, 0, 0, 0, 0, 0, adv)
            continue
        g = grow(rows, w, h, r)
        for i in range(h):
            fill.append(bytearray(rows[i]) + bytearray(width - w))
            edge.append(bytearray(g[i]) + bytearray(width - w))
        a.glyphs[code] = Glyph(code, 0, y, w, h, ox, oy, adv)
        y += h
    a.fill, a.edge, a.w, a.h = fill, edge, width, y
    a.fallback = 63 if 63 in a.glyphs else -1


def synth(base, bold, italic):
    """The synthetic bold and italic of `std.glyph` written again: the ink of each regular glyph is put back on its canvas, smeared to the right by `(size + 11) // 12`
    pixels (the sum with the pixels to the left, at most 255) and sheared about the baseline in eighths of a pixel, and cut again."""
    size, r, asc, desc = base.size, base.outline, base.ascent, base.descent
    m = size // 2 + r + 2
    bk = (size + 11) // 12 if bold else 0
    a = Atlas(False)
    a.size, a.ascent, a.descent, a.line, a.outline = size, asc, desc, base.line, r
    bitmaps = {}
    for code, g in base.glyphs.items():
        adv = g.adv + bk
        cw, chh = adv + 2 * m, asc + desc + 2 * m
        al = [[0] * cw for _ in range(chh)]
        if g.w > 0:
            cx0, cy0 = g.ox + m + r, g.oy + m + asc + r
            for y in range(g.h - 2 * r):
                for x in range(g.w - 2 * r):
                    al[cy0 + y][cx0 + x] = base.fill[g.y + r + y][g.x + r + x]
        if bold:
            al = [[min(255, sum(row[x - i] for i in range(bk + 1) if x - i >= 0)) for x in range(cw)] for row in al]
        if italic:
            out = []
            for y in range(chh):
                e = 2 * (m + asc - y) - 1
                i = e >> 3
                f = e - (i << 3)
                row = al[y]
                out.append([((8 - f) * (row[x - i] if 0 <= x - i < cw else 0) + f * (row[x - i - 1] if 0 <= x - i - 1 < cw else 0) + 4) >> 3 for x in range(cw)])
            al = out
        xs = [x for row in al for x, v in enumerate(row) if v > 0]
        if not xs:
            bitmaps[code] = ([], 0, 0, 0, 0, adv)
            continue
        ys = [y for y, row in enumerate(al) if any(row)]
        x0, x1, y0, y1 = min(xs), max(xs), min(ys), max(ys)
        w, h = x1 - x0 + 1 + 2 * r, y1 - y0 + 1 + 2 * r
        rows = [bytearray(w) for _ in range(h)]
        for y in range(y0, y1 + 1):
            for x in range(x0, x1 + 1):
                rows[y - y0 + r][x - x0 + r] = al[y][x]
        bitmaps[code] = (rows, w, h, x0 - m - r, y0 - (m + asc) - r, adv)
    stack(a, bitmaps)
    return a


def font_kern_table():
    """The kerning of the font as fontTools reads it (the first `GPOS` PairPos subtable of the `kern` feature that has the pair), as a function of two code points."""
    from fontTools.ttLib import TTFont
    f = TTFont(FONT)
    cmap = f.getBestCmap()
    gpos = f["GPOS"].table
    lookups = sorted({i for fr in gpos.FeatureList.FeatureRecord if fr.FeatureTag == "kern" for i in fr.Feature.LookupListIndex})

    def kern(ca, cb):
        a, b = cmap.get(ca), cmap.get(cb)
        if a is None or b is None:
            return 0
        for li in lookups:
            for st in gpos.LookupList.Lookup[li].SubTable:
                if hasattr(st, "ExtSubTable"):
                    st = st.ExtSubTable
                if st.LookupType != 2 or a not in st.Coverage.glyphs:
                    continue
                if st.Format == 1:
                    ps = st.PairSet[st.Coverage.glyphs.index(a)]
                    for rec in ps.PairValueRecord:
                        if rec.SecondGlyph == b:
                            return getattr(rec.Value1, "XAdvance", 0) if rec.Value1 else 0
                else:
                    c1 = st.ClassDef1.classDefs.get(a, 0)
                    c2 = st.ClassDef2.classDefs.get(b, 0)
                    rec = st.Class1Record[c1].Class2Record[c2]
                    return getattr(rec.Value1, "XAdvance", 0) if rec.Value1 else 0
        return 0
    return kern, f["head"].unitsPerEm


def kerned_atlas(base, bold):
    a = synth(restrict(base, KERN_SET), bold, False) if bold else restrict(base, KERN_SET)
    kern, upem = font_kern_table()
    for x in a.glyphs:
        for y in a.glyphs:
            if x >= 32 and y >= 32:
                px = (2 * kern(x, y) * a.size + upem) // (2 * upem)
                if px != 0:
                    a.kern[(x, y)] = px
    return a


def kern_text(a):
    return "".join("%d %d %d\n" % (x, y, a.kern[(x, y)]) for x, y in sorted(a.kern))


# ---- text in runs: a family of atlases; a run is (text, face, colour or None), the faces 0 regular, 1 bold, 2 italic, 3 bold italic
class Family:
    def __init__(self, regular, bold=None, italic=None, bold_italic=None):
        self.atl = [regular, bold, italic, bold_italic]

    def resolve(self, face):
        if face == 1:
            return 1 if self.atl[1] else 0
        if face == 2:
            return 2 if self.atl[2] else 0
        if face == 3:
            if self.atl[3]:
                return 3
            if self.atl[1]:
                return 1
            if self.atl[2]:
                return 2
        return 0

    def present(self):
        return [a for a in self.atl if a]

    def ascent(self):
        return max(a.ascent for a in self.present())

    def line(self):
        return max(a.line for a in self.present())

    def items(self, runs):
        out = []
        for k, (text, face, _c) in enumerate(runs):
            fi = self.resolve(face)
            for ch in text:
                if ord(ch) != 13:
                    out.append((ord(ch), fi, k))
        return out

    def item_width(self, items):
        w = 0
        for k, it in enumerate(items):
            a = self.atl[it[1]]
            if k > 0 and items[k - 1][1] == it[1]:
                w += a.kern_of(items[k - 1][0], it[0])
            w += a.advance(it[0])
        return w

    def wrap_items(self, items, width):
        out = []
        for para in split_items(items, 10):
            words, seps, cur = [], [], []
            for it in para:
                if it[0] == 32:
                    words.append(cur)
                    seps.append(it)
                    cur = []
                else:
                    cur.append(it)
            words.append(cur)
            line = []
            for k, word in enumerate(words):
                cand = word if not line else line + [seps[k - 1]] + word
                if self.item_width(cand) <= width:
                    line = cand
                    continue
                if line:
                    out.append(line)
                line = word
                if self.item_width(line) <= width:
                    continue
                cur = []
                for it in line:
                    nxt = cur + [it]
                    if self.item_width(nxt) > width and cur:
                        out.append(cur)
                        cur = [it]
                    else:
                        cur = nxt
                line = cur
            out.append(line)
        return out

    def lines_of(self, runs, st):
        items = self.items(runs)
        if st["width"] > 0:
            return self.wrap_items(items, st["width"] // st["scale"])
        return split_items(items, 10)

    def width(self, runs):
        return max(self.item_width(l) for l in split_items(self.items(runs), 10))

    def lines(self, runs, st):
        return ["".join(chr(it[0]) for it in l) for l in self.lines_of(runs, st)]

    def measure(self, runs, st):
        ls = self.lines_of(runs, st)
        return max(self.item_width(l) for l in ls) * st["scale"], len(ls) * self.line() * st["scale"]

    def quads(self, runs, x, y, st):
        """(quad tuple, face index, run, colour) for each visible glyph."""
        k = st["scale"]
        asc, lh = self.ascent(), self.line()
        out, top = [], y
        for line in self.lines_of(runs, st):
            lw = self.item_width(line) * k
            off = 0
            if st["align"] == "center":
                off = (st["width"] - lw) >> 1
            elif st["align"] == "right":
                off = st["width"] - lw
            pen, base = x + off, top + asc * k
            for j, it in enumerate(line):
                a = self.atl[it[1]]
                if j > 0 and line[j - 1][1] == it[1]:
                    pen += a.kern_of(line[j - 1][0], it[0]) * k
                i = -1 if it[0] < 32 else a.find(it[0])
                if i >= 0:
                    g = a.glyphs[i]
                    if g.w > 0:
                        c = runs[it[2]][2]
                        out.append(((g.code, pen + g.ox * k, base + g.oy * k, g.w * k, g.h * k, g.x, g.y, g.w, g.h), it[1], it[2], c if c else st["color"]))
                pen += a.advance(it[0]) * k
            top += lh * k
        return out

    def ops(self, qs, st):
        out = []
        for pas in range(3):
            if (pas == 0 and st["shadow"] is None) or (pas == 1 and st["outline"] is None):
                continue
            for q, fi, _run, color in qs:
                a = self.atl[fi]
                edge = st["outline"] is not None and a.outline > 0
                if pas == 1 and not edge:
                    continue
                if pas == 0:
                    dx, dy, c = st["shadow"]
                    out.append((q, a, dx, dy, c, edge))
                elif pas == 1:
                    out.append((q, a, 0, 0, st["outline"], True))
                else:
                    out.append((q, a, 0, 0, color, False))
        return out


def split_items(items, sep):
    out, cur = [], []
    for it in items:
        if it[0] == sep:
            out.append(cur)
            cur = []
        else:
            cur.append(it)
    out.append(cur)
    return out


def draw_runs(blend, px, w, h, fam, x, y, runs, st):
    """The draw loops of `draw_runs` and `draw_runs_plane`: `blend(px, w, xx, yy, colour, coverage)`."""
    k = st["scale"]
    for q, a, dx, dy, color, edge in fam.ops(fam.quads(runs, x, y, st), st):
        for ry in range(q[4]):
            yy = q[2] + dy + ry
            if yy < 0 or yy >= h:
                continue
            for rx in range(q[3]):
                xx = q[1] + dx + rx
                if xx < 0 or xx >= w:
                    continue
                cov = a.coverage(q, k, rx, ry, edge)
                if cov > 0:
                    blend(px, w, xx, yy, color, cov)


def blend_canvas(px, w, x, y, color, cov):
    canvas_blend(px, w, x, y, premul(color), cov)


RED = (255, 64, 64, 230)


def run_cases():
    return [
        [("plain ", 0, None), ("bold", 1, None), (" and ", 0, None), ("italic", 2, None)],
        [("Hello ", 3, None), ("Wörld ğüş", 0, RED), ("\nsecond line", 2, None)],
        [("a b c d e f g h i j k ", 1, None), ("l m n o p q r s t", 2, None), (" u v w", 0, None)],
        [("Supercalifragilistic", 1, None), ("expialidocious", 2, None)],
        [("  lead and  double  ", 0, None), ("  mixed", 1, None)],
    ]


def run_styles():
    return [style(WHITE, 1, 0, "left"), style(WHITE, 1, 50, "left"), style(WHITE, 2, 90, "center"), style(WHITE, 1, 40, "right")]


def styled_family(base):
    s = restrict(base, SMALL)
    return Family(s, synth(s, True, False), synth(s, False, True), synth(s, True, True))


def runs_canvas(fam):
    w, h = 168, 96
    px = bytearray(premul(hexc(0x203040)) * (w * h))
    cases = run_cases()
    ink = style(WHITE, outline=hexc(0x000000), shadow=(1, 1, (0, 0, 0, 128)))
    draw_runs(blend_canvas, px, w, h, fam, 4, 3, cases[0], ink)
    draw_runs(blend_canvas, px, w, h, fam, 4, 22, cases[1], style(hexc(0xFFE080)))
    draw_runs(blend_canvas, px, w, h, fam, 4, 56, cases[2], style(hexc(0x80C0FF), width=70))
    draw_runs(blend_canvas, px, w, h, fam, 90, 56, cases[3], style(hexc(0x80FFA0), width=70, align="right"))
    return w, h, to_rgba(px)


def runs_plane(fam):
    w, h = 120, 60
    px = bytearray(w * h * 4)
    cases = run_cases()
    draw_runs(plane_blend, px, w, h, fam, 2, 2, cases[0], style((255, 255, 255, 220), outline=(0, 0, 0, 160)))
    draw_runs(plane_blend, px, w, h, fam, 2, 20, cases[1], style((64, 255, 64, 200), scale=2, width=110, align="center"))
    draw_runs(plane_blend, px, w, h, fam, -6, 50, cases[4], style((255, 255, 0, 255)))
    return w, h, px


def kern_canvas(k, n):
    w, h = 120, 40
    px = bytearray(premul(hexc(0x203040)) * (w * h))
    draw_canvas(px, w, h, n, 4, 4, "AVATAR Yo-Yo, Wolf.", style(WHITE))
    draw_canvas(px, w, h, k, 4, 20, "AVATAR Yo-Yo, Wolf.", style(WHITE))
    return w, h, to_rgba(px)


def quad_text(qs):
    return "".join("%d %d %d %d %d %s %d %d %d %d %d;" % (q[0], q[1], q[2], q[3], q[4], "rbi"[fi] if fi < 3 else "bi", run, c[0], c[1], c[2], c[3]) for q, fi, run, c in qs)


def plain_quad_text(qs):
    return "".join("%d %d %d %d %d;" % q[:5] for q in qs)


# ---- the dynamic atlas: cells of one size, a row added at the bottom, then the least recently used glyph gives its cell
class Dyn:
    def __init__(self, base, cols, rows, max_rows, evict):
        self.base, self.cols, self.rows, self.max_rows, self.evict = base, cols, rows, max_rows, evict
        r, size = base.outline, base.size
        self.size, self.r = size, r
        self.cw = size + size // 4 + 2 * r + 2
        self.ch = base.ascent + base.descent + 2 * r + (size + 7) // 8 + 2
        self.w, self.h = cols * self.cw, rows * self.ch
        self.fill = [bytearray(self.w) for _ in range(self.h)]
        self.edge = [bytearray(self.w) for _ in range(self.h)]
        self.owner, self.stamp, self.slot_of = [-1] * (cols * rows), [0] * (cols * rows), {}
        self.glyphs, self.tick, self.gen = {}, 0, 0
        self.prepare_codes([63, 32])

    def prepare(self, s):
        return self.prepare_codes([ord(c) for c in s])

    def prepare_codes(self, codes):
        r, cw, ch = self.r, self.cw, self.ch
        start, seen, added = self.tick, set(), 0
        for code in codes:
            if code < 32 or code in seen:
                continue
            seen.add(code)
            self.tick += 1
            if code in self.glyphs:
                if code in self.slot_of:
                    self.stamp[self.slot_of[code]] = self.tick
                continue
            g = self.base.glyphs.get(code)
            if g is None:
                continue
            if g.w == 0:
                self.glyphs[code] = Glyph(code, 0, 0, 0, 0, 0, 0, g.adv)
                added += 1
                continue
            pw, ph = min(g.w, cw - 1), min(g.h, ch - 1)
            rows = [bytearray(self.base.fill[g.y + y][g.x:g.x + pw]) for y in range(ph)]
            slot = -1
            for s in range(len(self.owner)):
                if self.owner[s] < 0:
                    slot = s
                    break
            if slot < 0 and self.rows < self.max_rows:
                nrows = min(self.max_rows, self.rows * 2)
                for _ in range((nrows - self.rows) * self.ch):
                    self.fill.append(bytearray(self.w))
                    self.edge.append(bytearray(self.w))
                slot = len(self.owner)
                self.owner += [-1] * ((nrows - self.rows) * self.cols)
                self.stamp += [0] * ((nrows - self.rows) * self.cols)
                self.rows, self.h = nrows, nrows * self.ch
            if slot < 0 and self.evict:
                best = -1
                for s in range(len(self.owner)):
                    if self.owner[s] != 63 and self.stamp[s] <= start and (best < 0 or self.stamp[s] < self.stamp[best]):
                        best = s
                if best >= 0:
                    slot = best
                    gone = self.owner[best]
                    del self.glyphs[gone]
                    del self.slot_of[gone]
            if slot < 0:
                continue
            x, y = (slot % self.cols) * cw, (slot // self.cols) * ch
            for yy in range(ch):
                for xx in range(cw):
                    self.fill[y + yy][x + xx] = 0
                    self.edge[y + yy][x + xx] = 0
            for yy in range(ph):
                self.fill[y + yy][x:x + pw] = rows[yy]
            if r > 0:
                d = grow(rows, pw, ph, r)
                for yy in range(ph):
                    self.edge[y + yy][x:x + pw] = d[yy]
            self.owner[slot], self.stamp[slot] = code, self.tick
            self.slot_of[code] = slot
            self.glyphs[code] = Glyph(code, x, y, pw, ph, g.ox, g.oy, g.adv)
            added += 1
        if added > 0:
            self.gen += 1
        return added

    def text(self):
        b = self.base
        out = "%d %d %d %d %d %d %d\n" % (self.size, b.ascent, b.descent, b.line, self.r, self.w, self.h)
        for code in sorted(self.glyphs):
            g = self.glyphs[code]
            out += "%d %d %d %d %d %d %d %d\n" % (g.code, g.x, g.y, g.w, g.h, g.ox, g.oy, g.adv)
        return out

    def atlas(self):
        a = Atlas(False)
        b = self.base
        a.size, a.ascent, a.descent, a.line, a.outline, a.w, a.h = self.size, b.ascent, b.descent, b.line, self.r, self.w, self.h
        a.glyphs, a.fill, a.edge = dict(self.glyphs), self.fill, self.edge
        a.fallback = 63 if 63 in a.glyphs else -1
        return a

    def crc(self, plane):
        return crc_hex(b"".join(bytes(r) for r in plane))


DYN_TEXTS = ["abc", "def", "ghijkl", "abc", "mnopqrstuvwxyz", "xyz", "Çağrı ÖĞÜ", "ab", "ab", ""]


def dyn_run(base, name, rows, max_rows, evict):
    d = Dyn(base, 4, rows, max_rows, evict)
    out = ["glyph dyn %s start %d %dx%d cell %dx%d gen %d fill %s table %s" % (name, len(d.glyphs), d.w, d.h, d.cw, d.ch, d.gen, d.crc(d.fill), crc_hex(d.text().encode("utf-8")))]
    for i, s in enumerate(DYN_TEXTS):
        n = d.prepare(s)
        out.append("glyph dyn %s %d new %d len %d %dx%d gen %d fill %s edge %s table %s" % (name, i, n, len(d.glyphs), d.w, d.h, d.gen, d.crc(d.fill), d.crc(d.edge), crc_hex(d.text().encode("utf-8"))))
    d.prepare("Çağrı ÖĞÜ")
    a = d.atlas()
    px = bytearray(80 * 20 * 4)
    draw_plane(px, 80, 20, a, 1, 1, "Çağrı ÖĞÜ", style(WHITE, outline=hexc(0x000000)))
    out.append("glyph dyn %s draw %d %s" % (name, a.width("Çağrı ÖĞÜ"), crc_hex(px)))
    return out, d


def more_lines():
    base = Atlas()
    out = []
    reg = restrict(base, SMALL)
    for b, it, name in ((False, True, "italic"), (True, False, "bold"), (True, True, "bolditalic")):
        a = synth(reg, b, it)
        out.append("glyph style %s %d %d %d %d %d %s %s" % (name, len(a.glyphs), a.line, a.advance(65), a.advance(105), a.width("Hello, Wörld"), digest(a, False), digest(a, True)))
    fam = styled_family(base)
    st_list = run_styles()
    for ci, rs in enumerate(run_cases()):
        out.append("glyph runs width %d %d" % (ci, fam.width(rs)))
        for si, st in enumerate(st_list):
            ls = fam.lines(rs, st)
            mw, mh = fam.measure(rs, st)
            qs = fam.quads(rs, 3, 5, st)
            out.append("glyph runs %d %d lines %d %s measure %d %d quads %d %s" % (ci, si, len(ls), "|".join(ls), mw, mh, len(qs), crc_hex(quad_text(qs).encode("utf-8"))))
    out.append("glyph runs canvas " + crc_hex(runs_canvas(fam)[2]))
    out.append("glyph runs plane " + crc_hex(runs_plane(fam)[2]))
    st1 = style(WHITE, 1, 50, "left")
    q1 = reg.quads("The quick brown fox jumps over", 3, 5, st1)
    q2 = [q for q, _f, _r, _c in fam.quads([("The quick brown fox jumps over", 0, None)], 3, 5, st1)]
    out.append("glyph runs one %d %d %s %s" % (len(q1), len(q2), crc_hex(plain_quad_text(q1).encode("utf-8")), crc_hex(plain_quad_text(q2).encode("utf-8"))))
    k = kerned_atlas(base, False)
    n = reg
    pairs = [(65, 86), (65, 84), (86, 65), (84, 111), (89, 111), (87, 111), (82, 65), (70, 111), (44, 32), (121, 111), (65, 65), (97, 118)]
    out.append("glyph kern pairs " + " ".join(str(k.kern_of(a, b)) for a, b in pairs))
    out.append("glyph kern table %s %d" % (crc_hex(kern_text(k).encode("utf-8")), len(kern_text(k))))
    for i, s in enumerate(["AVATAR", "Yo-Yo, Wolf.", "AVA\nTAR Ta", "no kerning here a", ""]):
        out.append("glyph kern width %d %d %d" % (i, k.width(s), n.width(s)))
    ws = k.wrap("AVATAR Yo-Yo Wolf Tarte at a width", 40)
    out.append("glyph kern wrap %d %s" % (len(ws), "|".join(ws)))
    kq = k.quads("AVATAR Yo, Wolf.", 2, 3, style(WHITE, scale=2))
    out.append("glyph kern quads %d %s" % (len(kq), crc_hex(plain_quad_text(kq).encode("utf-8"))))
    out.append("glyph kern canvas " + crc_hex(kern_canvas(k, n)[2]))
    kf = Family(k, kerned_atlas(base, True))
    kr = [("AVAT", 0, None), ("AVAT", 1, None), (" Yo-Yo", 0, None)]
    out.append("glyph kfam %d %s" % (kf.width(kr), crc_hex(quad_text(kf.quads(kr, 1, 1, style(WHITE))).encode("utf-8"))))
    for name, rows, mx, ev in (("evict", 1, 3, True), ("grow", 1, 2, False)):
        out += dyn_run(base, name, rows, mx, ev)[0]
    return out


def digest(a, edge):
    """The CRC of the table `glyph2_lines.digest` makes: for each glyph by code `code ox oy w h adv:` and the pixels of its rectangle in hex."""
    plane = a.edge if edge else a.fill
    text = ""
    for code in sorted(a.glyphs):
        g = a.glyphs[code]
        text += "%d %d %d %d %d %d:" % (g.code, g.ox, g.oy, g.w, g.h, g.adv)
        for y in range(g.h):
            for x in range(g.w):
                text += "%02x" % plane[g.y + y][g.x + x]
        text += ";"
    return crc_hex(text.encode("utf-8"))


# ---- the checks against the goldens and the font
def check():
    a = Atlas()
    for name, scene in (("glyph_canvas.png", canvas_scene), ("glyph_plane.png", plane_scene)):
        w, h, px = scene(a)
        gw, gh, ch, rows = read_png(os.path.join(GOLD, name))
        assert (gw, gh, ch) == (w, h, 4), name
        got = b"".join(bytes(r) for r in rows)
        assert got == bytes(px), "%s is not what the mirror draws" % name
    # the pictures of the second half: runs in four faces (the synthetic styles written again), kerning (fontTools) and the cells of the dynamic atlas
    base = a
    fam = styled_family(base)
    scenes = [("glyph_runs_canvas.png", runs_canvas(fam)), ("glyph_runs_plane.png", runs_plane(fam))]
    try:
        scenes.append(("glyph_kern_canvas.png", kern_canvas(kerned_atlas(base, False), restrict(base, SMALL))))
    except ImportError:
        print("skipped: fontTools is not installed (the kerned picture was not drawn)")
    for name, (w, h, px) in scenes:
        gw, gh, ch, rows = read_png(os.path.join(GOLD, name))
        assert (gw, gh, ch) == (w, h, 4), name
        assert b"".join(bytes(r) for r in rows) == bytes(px), "%s is not what the mirror draws" % name
    d = dyn_run(base, "evict", 1, 3, True)[1]
    gw, gh, ch, rows = read_png(os.path.join(GOLD, "glyph_dyn_atlas.png"))
    assert (gw, gh, ch) == (d.w, d.h, 1) and [bytes(r) for r in rows] == [bytes(r) for r in d.fill], "glyph_dyn_atlas.png is not the cells the mirror fills"
    # the packing: inside the atlas, no two rectangles overlap
    gs = [g for g in a.glyphs.values() if g.w > 0]
    for g in gs:
        assert g.x >= 0 and g.y >= 0 and g.x + g.w <= a.w and g.y + g.h <= a.h, g.code
    for i, g in enumerate(gs):
        for h in gs[i + 1:]:
            assert g.x + g.w <= h.x or h.x + h.w <= g.x or g.y + g.h <= h.y or h.y + h.h <= g.y, (g.code, h.code)
    # the outline is the glyph grown by a disc: dx*dx + dy*dy <= r*r + r
    r = a.outline
    offs = [(dx, dy) for dy in range(-r, r + 1) for dx in range(-r, r + 1) if dx * dx + dy * dy <= r * r + r]
    for g in gs:
        for y in range(g.h):
            for x in range(g.w):
                m = 0
                for dx, dy in offs:
                    xx, yy = x + dx, y + dy
                    if 0 <= xx < g.w and 0 <= yy < g.h:
                        m = max(m, a.fill[g.y + yy][g.x + xx])
                assert a.edge[g.y + y][g.x + x] == m, ("edge", g.code, x, y)
    # outside the glyph rectangles the planes are empty
    for y in range(a.h):
        for x in range(a.w):
            if not any(g.x <= x < g.x + g.w and g.y <= y < g.y + g.h for g in gs):
                assert a.fill[y][x] == 0 and a.edge[y][x] == 0, (x, y)
    try:
        from fontTools.ttLib import TTFont
    except ImportError:
        print("skipped: fontTools is not installed (the atlas was not compared with the font)")
        return
    f = TTFont(FONT)
    upem = f["head"].unitsPerEm
    cmap = f.getBestCmap()
    hmtx, glyf, size = f["hmtx"], f["glyf"], a.size
    hh = f["hhea"]
    assert a.ascent == math.floor(hh.ascent * size / upem + 0.5), "ascent"
    assert a.descent == math.floor(-hh.descent * size / upem + 0.5), "descent"
    assert a.line == max(math.floor((hh.ascent - hh.descent + hh.lineGap) * size / upem + 0.5), a.ascent + a.descent), "line"
    for code, g in a.glyphs.items():
        name = cmap.get(code)
        if name is None:
            assert code == 32
            continue
        adv = hmtx[name][0]
        assert g.adv == (adv * size + upem // 2) // upem, ("advance", code)
        gl = glyf[name]
        if g.w == 0:
            assert not hasattr(gl, "xMin") or gl.numberOfContours == 0 or (gl.xMax - gl.xMin) * size / upem < 0.5, ("blank", code)
            continue
        # the ink of the rendered glyph lies in the box of its outline, within a pixel
        ink_x0, ink_y0 = g.ox + r, g.oy + r
        ink_x1, ink_y1 = ink_x0 + g.w - 2 * r, ink_y0 + g.h - 2 * r
        fx0, fx1 = gl.xMin * size / upem, gl.xMax * size / upem
        fy0, fy1 = -gl.yMax * size / upem, -gl.yMin * size / upem
        assert abs(ink_x0 - int(fx0 // 1)) <= 1 and abs(ink_x1 - -(-fx1 // 1)) <= 1, ("x", code, ink_x0, ink_x1, fx0, fx1)
        assert abs(ink_y0 - int(fy0 // 1)) <= 1 and abs(ink_y1 - -(-fy1 // 1)) <= 1, ("y", code, ink_y0, ink_y1, fy0, fy1)
    print("ok: %d glyphs" % len(a.glyphs))


if __name__ == "__main__":
    if len(sys.argv) > 1 and sys.argv[1] == "check":
        check()
    elif len(sys.argv) > 1 and sys.argv[1] == "more":
        sys.stdout.buffer.write(("\n".join(more_lines()) + "\n").encode("utf-8"))
    else:
        sys.stdout.buffer.write(("\n".join(lines()) + "\n").encode("utf-8"))
