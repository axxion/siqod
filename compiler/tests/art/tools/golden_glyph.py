"""`std.glyph` (5.6e2) written again in Python: the lines `src/glyph_lines.sq` (`text_lines`) must print, so the layout of text (advances in whole pixels, no
kerning, tabs, a missing character drawn as `?`, wrapping at spaces and at overflow, alignment, scale), the outline and the shadow passes, the clipping and
the two blends (the premultiplied one of `gfx.Canvas.blend_span` and the straight one of `draw_plane`) are specified twice and agree to the bit. What is
shared is the one thing a mirror cannot redo: the glyph bitmaps of the library's rasterizer, read from the files the library wrote
(`golden/glyph_atlas.png`, `glyph_edge.png`, `glyph_atlas.txt`).

    python -I golden_glyph.py > ../expected_glyph.txt     the lines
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
    def __init__(self):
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

    def width(self, s):
        best = cur = 0
        for ch in s:
            if ord(ch) == 10:
                best = max(best, cur)
                cur = 0
            else:
                cur += self.advance(ord(ch))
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
            for ch in line:
                code = ord(ch)
                i = -1 if code < 32 else self.find(code)
                if i >= 0:
                    g = self.glyphs[i]
                    if g.w > 0:
                        out.append((g.code, pen + g.ox * k, base + g.oy * k, g.w * k, g.h * k, g.x, g.y, g.w, g.h))
                pen += self.advance(code) * k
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
        px[i + c] = (num + den // 2) // den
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


# ---- the checks against the goldens and the font
def check():
    a = Atlas()
    for name, scene in (("glyph_canvas.png", canvas_scene), ("glyph_plane.png", plane_scene)):
        w, h, px = scene(a)
        gw, gh, ch, rows = read_png(os.path.join(GOLD, name))
        assert (gw, gh, ch) == (w, h, 4), name
        got = b"".join(bytes(r) for r in rows)
        assert got == bytes(px), "%s is not what the mirror draws" % name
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
    else:
        sys.stdout.buffer.write(("\n".join(lines()) + "\n").encode("utf-8"))
