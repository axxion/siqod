#!/usr/bin/env python3
"""An independent mirror of `std.gpu`'s software device (5.9g1): the same rules in Python with numpy `float32` scalars, so that the lines the Siqod
programs print (`gpu NAME INDEX LENGTH CRC32`) are computed twice, by two implementations that share nothing but the specification (`docs/gpu-design.md`,
`spec/topics/gpu.md`). `python golden_gpu.py` prints the lines; `python golden_gpu.py png DIR` writes the pictures of the cube scenes as PNG files;
`python golden_gpu.py check FILE.png NAME [IDX]` compares a Siqod PNG with the mirror's picture.

The rules, in short (every arithmetic operation below is a single `float32` operation, in the order written):
- A vertex is `(clip, varyings)`. Triangles are clipped against `z >= 0` and then `w >= 2^-16` (Sutherland and Hodgman, new vertices `a + (b - a) * t` with
  `t = da / (da - db)`), fanned from the first vertex, and dropped when all of their vertices are outside one side of `x`, `y` or `z <= w` before clipping.
- Screen position: `sx = vp.x + (x / w * 0.5 + 0.5) * vp.w`, `sy = vp.y + (0.5 - y / w * 0.5) * vp.h`, snapped to 1/256 pixel as `floor(s * 256 + 0.5)`; a triangle with a
  snapped coordinate beyond 2^26 is dropped. Depth `zmin + z / w * (zmax - zmin)`.
- `cross = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0)` in integers: zero drops the triangle; counter-clockwise (y up) is `cross < 0`; culling; a triangle with
  `cross < 0` swaps its second and third vertices. A pixel is covered when each edge function at its centre `(px * 256 + 128, py * 256 + 128)` is positive, or zero on a
  top or left edge (`dy < 0`, or `dy == 0` and `dx > 0`, for an edge `a -> b`; the edge opposite vertex 0 is `v1 -> v2`).
- Weights `l_i = float32(e_i) / float32(area)`, depth `(l0 z0 + l1 z1) + l2 z2`, perspective weights `p_i = l_i * (1 / w_i)`, `s = (p0 + p1) + p2`, `q_i = p_i / s`,
  varyings `(a q0 + b q1) + c q2`.
"""
import sys, struct, zlib
import numpy as np

F = np.float32
np.seterr(all='ignore')

# ---------------------------------------------------------------- formats
CH = {'Stencil8': 1, 'R8': 1, 'Rg8': 2, 'Rgba8': 4, 'R16F': 1, 'Rg16F': 2, 'Rgba16F': 4, 'R32F': 1, 'Rg32F': 2, 'Rgba32F': 4, 'Depth16': 1, 'Depth32F': 1}
DEPTH = ('Depth16', 'Depth32F')


def unorm_q(v, n):
    v = F(v)
    c = (v if v < F(1.0) else F(1.0)) if v > F(0.0) else F(0.0)
    return int(np.floor(c * F(n) + F(0.5)))


def quantize(fmt, v):
    v = F(v)
    if fmt in ('R8', 'Rg8', 'Rgba8'):
        return F(unorm_q(v, 255)) / F(255)
    if fmt in ('R16F', 'Rg16F', 'Rgba16F'):
        return F(np.float16(v))
    if fmt == 'Depth16':
        return F(unorm_q(v, 65535)) / F(65535)
    return v


def to_bytes(fmt, arr):
    flat = arr.reshape(-1)
    if fmt == 'Stencil8':
        return bytes(int(v) & 255 for v in flat)
    if fmt in ('R8', 'Rg8', 'Rgba8'):
        return bytes(unorm_q(v, 255) for v in flat)
    if fmt in ('R16F', 'Rg16F', 'Rgba16F'):
        return flat.astype(np.float16).astype('<u2').tobytes() if False else np.array([np.float16(v) for v in flat], dtype=np.float16).view('<u2').tobytes()
    if fmt == 'Depth16':
        return b''.join(struct.pack('<H', unorm_q(v, 65535)) for v in flat)
    return flat.astype('<f4').tobytes()


class Tex:
    def __init__(self, w, h, fmt, levels=1):
        self.w, self.h, self.fmt = w, h, fmt
        self.n = CH[fmt]
        self.d = np.zeros((h, w, self.n), dtype=np.float32)
        self.levels = levels
        self.lv = [np.zeros((max(1, h >> l), max(1, w >> l), self.n), dtype=np.float32) for l in range(1, levels)]

    def level(self, l):
        return self.d if l == 0 else self.lv[l - 1]

    def generate_mips(self):
        for l in range(1, self.levels):
            src = self.level(l - 1)
            sh, sw = src.shape[0], src.shape[1]
            dh, dw = max(1, self.h >> l), max(1, self.w >> l)
            out = np.zeros((dh, dw, self.n), dtype=np.float32)
            for y in range(dh):
                y0, y1 = min(2 * y, sh - 1), min(2 * y + 1, sh - 1)
                for x in range(dw):
                    x0, x1 = min(2 * x, sw - 1), min(2 * x + 1, sw - 1)
                    for c in range(self.n):
                        a, b, cc, d = src[y0, x0, c], src[y0, x1, c], src[y1, x0, c], src[y1, x1, c]
                        out[y, x, c] = quantize(self.fmt, ((a + b) + (cc + d)) * F(0.25))
            self.lv[l - 1] = out


# ---------------------------------------------------------------- vectors
def v4(x, y, z, w):
    return (F(x), F(y), F(z), F(w))


def vadd(a, b):
    return tuple(a[i] + b[i] for i in range(4))


def vsub(a, b):
    return tuple(a[i] - b[i] for i in range(4))


def vmul(a, s):
    return tuple(a[i] * s for i in range(4))


def vmulv(a, b):
    return tuple(a[i] * b[i] for i in range(4))


# ---------------------------------------------------------------- shading and raster
W_EPS = F(0.0000152587890625)


def fetch(raw, at, fmt):
    """A vertex attribute from the bytes `raw` at `at` as 4 float32."""
    def word(i):
        if i < 0 or i + 4 > len(raw):
            return F(0)
        return F(np.frombuffer(raw[i:i + 4], dtype='<f4')[0])
    if fmt == 'Float32':
        return (word(at), F(0), F(0), F(1))
    if fmt == 'Float32x2':
        return (word(at), word(at + 4), F(0), F(1))
    if fmt == 'Float32x3':
        return (word(at), word(at + 4), word(at + 8), F(1))
    if fmt == 'Float32x4':
        return (word(at), word(at + 4), word(at + 8), word(at + 12))
    if fmt == 'Unorm8x4':
        if at < 0 or at + 4 > len(raw):
            return (F(0),) * 4
        return tuple(F(raw[at + i]) / F(255) for i in range(4))
    if fmt in ('Uint32', 'Sint32'):
        if at < 0 or at + 4 > len(raw):
            return (F(0), F(0), F(0), F(1))
        u = struct.unpack('<I' if fmt == 'Uint32' else '<i', raw[at:at + 4])[0]
        return (F(float(u)), F(0), F(0), F(1))


def clip_plane(poly, kind):
    def dist(v):
        return v[0][2] if kind == 0 else v[0][3] - W_EPS
    if all(dist(v) >= F(0) for v in poly):
        return poly
    out = []
    n = len(poly)
    for i in range(n):
        cur, nxt = poly[i], poly[(i + 1) % n]
        dc, dn = dist(cur), dist(nxt)
        if dc >= F(0):
            out.append(cur)
        if (dc >= F(0)) != (dn >= F(0)):
            t = dc / (dc - dn)
            clip = vadd(cur[0], vmul(vsub(nxt[0], cur[0]), t))
            vs = [vadd(cur[1][k], vmul(vsub(nxt[1][k], cur[1][k]), t)) for k in range(len(cur[1]))]
            out.append((clip, vs))
    return out


def snap(v):
    return int(np.floor(F(v) * F(256) + F(0.5)))


def is_tl(ax, ay, bx, by):
    dy = by - ay
    return dy < 0 or (dy == 0 and bx > ax)


def screen(dr, v):
    vp = dr['viewport']
    cl = v[0]
    return (vp[0] + (cl[0] / cl[3] * F(0.5) + F(0.5)) * vp[2], vp[1] + (F(0.5) - cl[1] / cl[3] * F(0.5)) * vp[3])


def in_guard(p):
    lim = F(67108864.0)
    return p[0] * F(256) > -lim and p[0] * F(256) < lim and p[1] * F(256) > -lim and p[1] * F(256) < lim


def setup(dr, a, b, c):
    vp = dr['viewport']
    pts = [screen(dr, v) for v in (a, b, c)]
    if not all(in_guard(p) for p in pts):
        return None
    (x0, y0), (x1, y1), (x2, y2) = [(snap(p[0]), snap(p[1])) for p in pts]
    cross = (x1 - x0) * (y2 - y0) - (y1 - y0) * (x2 - x0)
    if cross == 0:
        return None
    ccw = cross < 0
    front = ccw if dr['pl']['front'] == 'Ccw' else not ccw
    if dr['pl']['cull'] == 'Front' and front:
        return None
    if dr['pl']['cull'] == 'Back' and not front:
        return None
    dz = vp[5] - vp[4]
    zs = [vp[4] + v[0][2] / v[0][3] * dz for v in (a, b, c)]
    iws = [F(1) / v[0][3] for v in (a, b, c)]
    vs = [a[1], b[1], c[1]]
    if cross < 0:
        x1, x2 = x2, x1
        y1, y2 = y2, y1
        zs[1], zs[2] = zs[2], zs[1]
        iws[1], iws[2] = iws[2], iws[1]
        vs[1], vs[2] = vs[2], vs[1]
    sc = dr['scissor']
    minx = max(min(x0, x1, x2) // 256, sc[0])
    maxx = min(max(x0, x1, x2) // 256, sc[0] + sc[2] - 1)
    miny = max(min(y0, y1, y2) // 256, sc[1])
    maxy = min(max(y0, y1, y2) // 256, sc[1] + sc[3] - 1)
    if minx > maxx or miny > maxy:
        return None
    area = abs(cross)
    af = F(float(area))
    gx = [F(float((y1 - y2) * 256)) / af, F(float((y2 - y0) * 256)) / af, F(float((y0 - y1) * 256)) / af]
    gy = [F(float((x2 - x1) * 256)) / af, F(float((x0 - x2) * 256)) / af, F(float((x1 - x0) * 256)) / af]
    dzx = (gx[0] * zs[0] + gx[1] * zs[1]) + gx[2] * zs[2]
    dzy = (gy[0] * zs[0] + gy[1] * zs[1]) + gy[2] * zs[2]
    adx = -dzx if dzx < F(0) else dzx
    ady = -dzy if dzy < F(0) else dzy
    dzm = adx if adx > ady else ady
    return dict(kind=0, x=(x0, x1, x2), y=(y0, y1, y2), area=area, box=(minx, maxx, miny, maxy), z=zs, iw=iws, v=vs, front=front,
                tl=(is_tl(x1, y1, x2, y2), is_tl(x2, y2, x0, y0), is_tl(x0, y0, x1, y1)), dzm=dzm, gx=gx, gy=gy)


def ceil_div(a, b):
    return -((-a) // b)


def clip_line(a, b, kind):
    def dist(v):
        return v[0][2] if kind == 0 else v[0][3] - W_EPS
    da, db = dist(a), dist(b)
    if da >= F(0) and db >= F(0):
        return a, b
    if not (da >= F(0)) and not (db >= F(0)):
        return None
    t = da / (da - db)
    clip = vadd(a[0], vmul(vsub(b[0], a[0]), t))
    vs = [vadd(a[1][k], vmul(vsub(b[1][k], a[1][k]), t)) for k in range(len(a[1]))]
    p = (clip, vs)
    return (a, p) if da >= F(0) else (p, b)


def setup_line(dr, a, b):
    sa, sb = screen(dr, a), screen(dr, b)
    if not (in_guard(sa) and in_guard(sb)):
        return None
    x0, y0, x1, y1 = snap(sa[0]), snap(sa[1]), snap(sb[0]), snap(sb[1])
    if x0 == x1 and y0 == y1:
        return None
    xmaj = abs(x1 - x0) >= abs(y1 - y0)
    flip = (x1 < x0) if xmaj else (y1 < y0)
    vp = dr['viewport']
    dz = vp[5] - vp[4]
    z0 = vp[4] + a[0][2] / a[0][3] * dz
    z1 = vp[4] + b[0][2] / b[0][3] * dz
    iw0, iw1 = F(1) / a[0][3], F(1) / b[0][3]
    va, vb = a[1], b[1]
    if flip:
        x0, x1 = x1, x0
        y0, y1 = y1, y0
        z0, z1 = z1, z0
        iw0, iw1 = iw1, iw0
        va, vb = vb, va
    sc = dr['scissor']
    if xmaj:
        lo = max(ceil_div(x0 - 128, 256), sc[0])
        hi = min(ceil_div(x1 - 128, 256) - 1, sc[0] + sc[2] - 1)
        minx, maxx = lo, hi
        miny = max(min(y0, y1) // 256, sc[1])
        maxy = min(max(y0, y1) // 256, sc[1] + sc[3] - 1)
    else:
        lo = max(ceil_div(y0 - 128, 256), sc[1])
        hi = min(ceil_div(y1 - 128, 256) - 1, sc[1] + sc[3] - 1)
        miny, maxy = lo, hi
        minx = max(min(x0, x1) // 256, sc[0])
        maxx = min(max(x0, x1) // 256, sc[0] + sc[2] - 1)
    if lo > hi or minx > maxx or miny > maxy:
        return None
    major = (x1 - x0) if xmaj else (y1 - y0)
    return dict(kind=1, x=(x0, x1), y=(y0, y1), xmaj=xmaj, area=major, box=(minx, maxx, miny, maxy), lo=lo, hi=hi, z=[z0, z1, z1], iw=[iw0, iw1, iw1],
                v=[va, vb, vb], front=True, dzm=F(0), gx=[F(0)] * 3, gy=[F(0)] * 3)


def setup_point(dr, a):
    sa = screen(dr, a)
    if not in_guard(sa):
        return None
    x0, y0 = snap(sa[0]), snap(sa[1])
    px, py = x0 // 256, y0 // 256
    sc = dr['scissor']
    if px < sc[0] or px >= sc[0] + sc[2] or py < sc[1] or py >= sc[1] + sc[3]:
        return None
    vp = dr['viewport']
    z = vp[4] + a[0][2] / a[0][3] * (vp[5] - vp[4])
    iw = F(1) / a[0][3]
    return dict(kind=2, x=(x0,), y=(y0,), area=1, box=(px, px, py, py), z=[z, z, z], iw=[iw, iw, iw], v=[a[1], a[1], a[1]], front=True, dzm=F(0),
                gx=[F(0)] * 3, gy=[F(0)] * 3)


class Draw:
    """A draw: the pipeline `pl` (a dict), vertex sources `vbufs` (slot -> (bytes, offset)), `ibuf` (bytes, 'U16'|'U32', offset) or None,
    `binds` (the object the shaders read), counts, viewport and scissor."""
    def __init__(self, pl, vbufs, binds=None, ibuf=None, indexed=False, count=0, instances=1, first=0, base=0, first_instance=0, viewport=None, scissor=None, cc=None, target_wh=None, sref=0):
        self.pl, self.vbufs, self.binds, self.ibuf, self.indexed = pl, vbufs, binds, ibuf, indexed
        self.count, self.instances, self.first, self.base, self.first_instance = count, instances, first, base, first_instance
        w, h = target_wh
        self.viewport = viewport or (F(0), F(0), F(w), F(h), F(0), F(1))
        self.scissor = scissor or (0, 0, w, h)
        self.cc = cc or v4(0, 0, 0, 0)
        self.sref = sref


def index_at(d, k):
    raw, fmt, off = d.ibuf
    if fmt == 'U16':
        a = off + (d.first + k) * 2
        return 0 if a < 0 or a + 2 > len(raw) else struct.unpack('<H', raw[a:a + 2])[0]
    a = off + (d.first + k) * 4
    return 0 if a < 0 or a + 4 > len(raw) else struct.unpack('<I', raw[a:a + 4])[0]


def prepare(d):
    pl = d.pl
    nloc = 0
    for lay in pl['buffers']:
        for a in lay['attrs']:
            nloc = max(nloc, a[0] + 1)
    prims = []
    runs = 0
    topo = pl['topology']
    is_tri = topo in ('TriangleList', 'TriangleStrip')
    if topo == 'TriangleList':
        ntri = d.count // 3
    else:
        ntri = d.count - 2 if d.count >= 3 else 0
    nseg = d.count // 2 if topo == 'LineList' else (d.count - 1 if d.count >= 2 else 0)
    for inst in range(d.instances):
        instance = d.first_instance + inst
        cache = {}

        def shade(k):
            vi = index_at(d, k) + d.base if d.indexed else d.first + k
            if vi in cache:
                return cache[vi]
            attrs = [(F(0),) * 4 for _ in range(nloc)]
            for slot, lay in enumerate(pl['buffers']):
                if slot not in d.vbufs:
                    continue
                raw, off = d.vbufs[slot]
                elem = vi if lay['step'] == 'PerVertex' else instance
                base = off + lay['stride'] * elem
                for loc, aoff, afmt in lay['attrs']:
                    attrs[loc] = fetch(raw, base + aoff, afmt)
            pos, vs = pl['vs']({'vertex_index': vi, 'instance_index': instance, 'attrs': attrs}, d.binds)
            vs = list(vs)
            while len(vs) < pl['varyings']:
                vs.append((F(0),) * 4)
            cache[vi] = (pos, vs)
            return cache[vi]

        def dist(v, kind):
            return v[0][2] if kind == 0 else v[0][3] - W_EPS

        def outside(vs, axis, sign):
            return all(v[0][axis] * F(sign) > v[0][3] for v in vs)
        if topo == 'PointList':
            for k in range(d.count):
                a = shade(k)
                if any(outside((a,), ax, sg) for ax, sg in ((0, 1), (0, -1), (1, 1), (1, -1), (2, 1))):
                    continue
                if not (dist(a, 0) >= F(0) and dist(a, 1) >= F(0)):
                    continue
                p = setup_point(d.__dict__, a)
                if p:
                    prims.append(p)
        elif not is_tri:
            for t in range(nseg):
                k0, k1 = (t * 2, t * 2 + 1) if topo == 'LineList' else (t, t + 1)
                a, b = shade(k0), shade(k1)
                if any(outside((a, b), ax, sg) for ax, sg in ((0, 1), (0, -1), (1, 1), (1, -1), (2, 1))):
                    continue
                s0 = clip_line(a, b, 0)
                if not s0:
                    continue
                s1 = clip_line(s0[0], s0[1], 1)
                if not s1:
                    continue
                p = setup_line(d.__dict__, s1[0], s1[1])
                if p:
                    prims.append(p)
        else:
            for t in range(ntri):
                if topo == 'TriangleList':
                    ks = (t * 3, t * 3 + 1, t * 3 + 2)
                elif t % 2 == 0:
                    ks = (t, t + 1, t + 2)
                else:
                    ks = (t, t + 2, t + 1)
                a, b, c = shade(ks[0]), shade(ks[1]), shade(ks[2])
                if any(outside((a, b, c), ax, sg) for ax, sg in ((0, 1), (0, -1), (1, 1), (1, -1), (2, 1))):
                    continue
                poly = clip_plane([a, b, c], 0)
                poly = clip_plane(poly, 1)
                if len(poly) < 3:
                    continue
                for i in range(1, len(poly) - 1):
                    p = setup(d.__dict__, poly[0], poly[i], poly[i + 1])
                    if p:
                        prims.append(p)
        runs += len(cache)
    return prims, runs


def comp(v, i):
    return v[i]


def factor(f, ch, s, d, cc):
    one = F(1)
    if f == 'Zero':
        return F(0)
    if f == 'One':
        return one
    if f == 'Src':
        return s[ch]
    if f == 'OneMinusSrc':
        return one - s[ch]
    if f == 'SrcAlpha':
        return s[3]
    if f == 'OneMinusSrcAlpha':
        return one - s[3]
    if f == 'Dst':
        return d[ch]
    if f == 'OneMinusDst':
        return one - d[ch]
    if f == 'DstAlpha':
        return d[3]
    if f == 'OneMinusDstAlpha':
        return one - d[3]
    if f == 'SrcAlphaSaturated':
        if ch == 3:
            return one
        o = one - d[3]
        return s[3] if s[3] < o else o
    if f == 'Constant':
        return cc[ch]
    if f == 'OneMinusConstant':
        return one - cc[ch]


def blend_ch(c, ch, s, d, cc):
    sv, dv = s[ch], d[ch]
    op = c[2]
    if op == 'Add':
        return sv * factor(c[0], ch, s, d, cc) + dv * factor(c[1], ch, s, d, cc)
    if op == 'Subtract':
        return sv * factor(c[0], ch, s, d, cc) - dv * factor(c[1], ch, s, d, cc)
    if op == 'ReverseSubtract':
        return dv * factor(c[1], ch, s, d, cc) - sv * factor(c[0], ch, s, d, cc)
    if op == 'Min':
        return sv if sv < dv else dv
    return sv if sv > dv else dv


def texel(tex, x, y):
    n = tex.n
    r = tex.d[y, x]
    if n == 1:
        return (r[0], F(0), F(0), F(1))
    if n == 2:
        return (r[0], r[1], F(0), F(1))
    return (r[0], r[1], r[2], r[3])


def cmp_pass(c, a, b):
    return {'Never': False, 'Less': a < b, 'Equal': a == b, 'LessEqual': a <= b, 'Greater': a > b, 'NotEqual': a != b, 'GreaterEqual': a >= b, 'Always': True}[c]


def interp(pr, n, l0, l1, l2):
    p0, p1, p2 = l0 * pr['iw'][0], l1 * pr['iw'][1], l2 * pr['iw'][2]
    s = (p0 + p1) + p2
    q0, q1, q2 = p0 / s, p1 / s, p2 / s
    vary = []
    for k in range(n):
        a, b, c = pr['v'][0][k], pr['v'][1][k], pr['v'][2][k]
        vary.append(vadd(vadd(vmul(a, q0), vmul(b, q1)), vmul(c, q2)))
    return vary, s


def stencil_apply(op, sv, rf, wm):
    if op == 'Keep':
        nv = sv
    elif op == 'Zero':
        nv = 0
    elif op == 'Replace':
        nv = rf
    elif op == 'Invert':
        nv = 255 - sv
    elif op == 'IncClamp':
        nv = sv + 1 if sv < 255 else 255
    elif op == 'DecClamp':
        nv = sv - 1 if sv > 0 else 0
    elif op == 'IncWrap':
        nv = (sv + 1) & 255
    else:
        nv = (sv + 255) & 255
    return F(float((nv & wm) | (sv & (255 - wm))))


def depth_parts(ds):
    """(write, compare, stencil, bias, slope, clamp) of a pipeline's depth state tuple, with the defaults."""
    d = tuple(ds) + (None, 0, F(0), F(0))[len(ds) - 2:]
    return d


class Pass:
    """The state of one pass: band-less buffers (the mirror draws whole images; the result is the same because pixels do not depend on each other)."""
    pass


def frag_px(ctx, d, pr, px, py, l0, l1, l2):
    pl = d.pl
    z = (l0 * pr['z'][0] + l1 * pr['z'][1]) + l2 * pr['z'][2]
    if z < d.viewport[4] or z > d.viewport[5]:
        return 0
    zq = z
    ds = pl['depth']
    st = None
    dcmp, dwrite, has_depth = 'Always', False, False
    if ds:
        write, dcmp, st, bias, slope, clamp = depth_parts(ds)
        dwrite, has_depth = write, True
        if bias != 0 or slope != F(0):
            bsum = F(float(bias)) * ctx.zunit + slope * pr['dzm']
            if clamp > F(0):
                if bsum > clamp:
                    bsum = clamp
            elif clamp < F(0):
                if bsum < clamp:
                    bsum = clamp
            zq = z + bsum
        if ctx.dfmt == 'Depth16':
            zq = quantize('Depth16', zq)
    dbuf, sbuf = ctx.dbuf, ctx.sbuf
    fdepth = bool(pl.get('frag_depth'))
    if has_depth and st is None and not fdepth:
        if not cmp_pass(dcmp, zq, dbuf[py, px, 0]):
            return 0
    colors = []
    ran = 0
    frag = pl['fs']
    if frag is not None:
        vary, s = interp(pr, pl['varyings'], l0, l1, l2)
        dxs, dys = [], []
        if pl.get('derivs') and pr['kind'] == 0:
            # The other pixel of the 2 x 2 quad: to the right from an even column, to the left from an odd one (below or above likewise);
            # the difference is multiplied by the sign, so that it reads "next pixel minus this one" along +x and +y.
            sx = F(-1.0) if (px & 1) == 1 else F(1.0)
            sy = F(-1.0) if (py & 1) == 1 else F(1.0)
            rx = interp(pr, pl['varyings'], l0 + sx * pr['gx'][0], l1 + sx * pr['gx'][1], l2 + sx * pr['gx'][2])
            ry = interp(pr, pl['varyings'], l0 + sy * pr['gy'][0], l1 + sy * pr['gy'][1], l2 + sy * pr['gy'][2])
            zero = (F(0),) * 4
            for k in range(pl['varyings']):
                dxs.append(vmul(vsub(rx[0][k], vary[k]), sx) if rx[1] > F(0) else zero)
                dys.append(vmul(vsub(ry[0][k], vary[k]), sy) if ry[1] > F(0) else zero)
        fin = {'frag_coord': (F(px) + F(0.5), F(py) + F(0.5), z, s), 'front_facing': pr['front'], 'v': vary, 'dx': dxs, 'dy': dys}
        res = frag(fin, d.binds)
        discard, outs = res[0], res[1]
        ran = 1
        if discard:
            return 1
        colors = outs
        if fdepth and len(res) == 3:
            # `frag_depth`: the depth the stage wrote replaces the interpolated one (no bias), clamped to the viewport's range, rounded as the format holds it.
            zq = res[2]
            if zq < d.viewport[4]:
                zq = d.viewport[4]
            if zq > d.viewport[5]:
                zq = d.viewport[5]
            if ctx.dfmt == 'Depth16':
                zq = quantize('Depth16', zq)
    if st is None and fdepth and has_depth:
        if not cmp_pass(dcmp, zq, dbuf[py, px, 0]):
            return ran
    if st is not None:
        face = st[0] if pr['front'] else st[1]
        rmask, wmask = st[2], st[3]
        sv = int(sbuf[py, px, 0])
        rf = d.sref
        if not cmp_pass(face[0], F(float(rf & rmask)), F(float(sv & rmask))):
            sbuf[py, px, 0] = stencil_apply(face[1], sv, rf, wmask)
            return ran
        if not cmp_pass(dcmp, zq, dbuf[py, px, 0]):
            sbuf[py, px, 0] = stencil_apply(face[2], sv, rf, wmask)
            return ran
        sbuf[py, px, 0] = stencil_apply(face[3], sv, rf, wmask)
    if has_depth and dwrite:
        dbuf[py, px, 0] = zq
    for i, tg in enumerate(pl['targets']):
        if i >= len(colors):
            continue
        tex = ctx.colors[i][0]
        src = colors[i]
        out = src
        if tg['blend']:
            dst = texel_b(ctx.cbuf[i], tex.n, px, py)
            bl = tg['blend']
            out = (blend_ch(bl[0], 0, src, dst, d.cc), blend_ch(bl[0], 1, src, dst, d.cc), blend_ch(bl[0], 2, src, dst, d.cc), blend_ch(bl[1], 3, src, dst, d.cc))
        for c in range(tex.n):
            if (tg['mask'] >> c) & 1:
                ctx.cbuf[i][py, px, c] = quantize(tex.fmt, out[c])
    return ran


def render_pass(colors, depth, draws):
    """`colors`: list of (Tex, load, clear vec4, store); `depth`: (Tex, load, clear, store[, stencil Tex, stencil clear]) or None; `draws`: list of Draw.
    Mutates the textures."""
    w, h = (colors[0][0] if colors else depth[0]).w, (colors[0][0] if colors else depth[0]).h
    ctx = Pass()
    ctx.colors = colors
    cbuf = []
    for tex, load, clear, store in colors:
        b = tex.d.copy() if load == 'Load' else np.zeros_like(tex.d)
        if load == 'Clear':
            for c in range(tex.n):
                b[:, :, c] = quantize(tex.fmt, clear[c])
        cbuf.append(b)
    ctx.cbuf = cbuf
    ctx.dbuf = ctx.sbuf = None
    ctx.dfmt = depth[0].fmt if depth else 'Depth32F'
    ctx.zunit = F(1) / F(65535) if ctx.dfmt == 'Depth16' else F(1) / F(8388608)
    stex = depth[4] if depth and len(depth) > 4 else None
    if depth:
        ctx.dbuf = depth[0].d.copy() if depth[1] == 'Load' else np.full_like(depth[0].d, quantize(depth[0].fmt, depth[2]))
        if stex is not None:
            ctx.sbuf = stex.d.copy() if depth[1] == 'Load' else np.full_like(stex.d, F(float(depth[5])))
    frags = 0
    for d in draws:
        prims, runs = prepare(d)
        pl = d.pl
        for pr in prims:
            minx, maxx, miny, maxy = pr['box']
            if pr['kind'] == 0:
                x, y, area = pr['x'], pr['y'], pr['area']
                area_f = F(float(area))
                for py in range(miny, maxy + 1):
                    cy = py * 256 + 128
                    for px in range(minx, maxx + 1):
                        cx = px * 256 + 128
                        e0 = (x[2] - x[1]) * (cy - y[1]) - (y[2] - y[1]) * (cx - x[1])
                        if e0 < 0 or (e0 == 0 and not pr['tl'][0]):
                            continue
                        e1 = (x[0] - x[2]) * (cy - y[2]) - (y[0] - y[2]) * (cx - x[2])
                        if e1 < 0 or (e1 == 0 and not pr['tl'][1]):
                            continue
                        e2 = (x[1] - x[0]) * (cy - y[0]) - (y[1] - y[0]) * (cx - x[0])
                        if e2 < 0 or (e2 == 0 and not pr['tl'][2]):
                            continue
                        l0, l1, l2 = F(float(e0)) / area_f, F(float(e1)) / area_f, F(float(e2)) / area_f
                        frags += frag_px(ctx, d, pr, px, py, l0, l1, l2)
            elif pr['kind'] == 1:
                den = pr['area']
                den_f = F(float(den))
                (x0, x1), (y0, y1) = pr['x'], pr['y']
                for k in range(pr['lo'], pr['hi'] + 1):
                    c = k * 256 + 128
                    if pr['xmaj']:
                        px, py = k, (y0 * den + (y1 - y0) * (c - x0)) // (den * 256)
                        t = F(float(c - x0)) / den_f
                    else:
                        py, px = k, (x0 * den + (x1 - x0) * (c - y0)) // (den * 256)
                        t = F(float(c - y0)) / den_f
                    if px < minx or px > maxx or py < miny or py > maxy:
                        continue
                    frags += frag_px(ctx, d, pr, px, py, F(1) - t, t, F(0))
            else:
                frags += frag_px(ctx, d, pr, minx, miny, F(1), F(0), F(0))
    for (tex, load, clear, store), b in zip(colors, cbuf):
        if store:
            tex.d = b
    if depth and depth[3]:
        depth[0].d = ctx.dbuf
        if stex is not None:
            stex.d = ctx.sbuf
    return frags


def texel_b(buf, n, x, y):
    r = buf[y, x]
    if n == 1:
        return (r[0], F(0), F(0), F(1))
    if n == 2:
        return (r[0], r[1], F(0), F(1))
    return (r[0], r[1], r[2], r[3])


# ---------------------------------------------------------------- helpers shared by the scenes
def f32s(xs):
    return np.array([F(x) for x in xs], dtype='<f4').tobytes()


def layout(stride, step, attrs):
    return {'stride': stride, 'step': step, 'attrs': attrs}


def pipeline(vs, fs, buffers, varyings, topology='TriangleList', cull='Off', front='Ccw', targets=None, depth=None, derivs=False, frag_depth=False):
    return {'vs': vs, 'fs': fs, 'buffers': buffers, 'varyings': varyings, 'topology': topology, 'cull': cull, 'front': front,
            'targets': targets if targets is not None else [], 'depth': depth, 'derivs': derivs, 'frag_depth': frag_depth}


def replace_target():
    return {'blend': None, 'mask': 15}


POS_COLOR = layout(32, 'PerVertex', [(0, 0, 'Float32x4'), (1, 16, 'Float32x4')])


def pass_vs(v, b):
    return v['attrs'][0], [v['attrs'][1]]


def pass_fs(f, b):
    return False, [f['v'][0]]


def run(colors, depth, draws):
    return render_pass(colors, depth, draws)


def crc(b):
    return '%08x' % (zlib.crc32(b) & 0xffffffff)


def line(name, i, b):
    return 'gpu %s %d %d %s' % (name, i, len(b), crc(b))


def vattr_pc(*vs):
    out = []
    for v in vs:
        out.extend(v)
    return f32s(out)


def c4(r, g, b, a):
    return v4(r, g, b, a)


# ---------------------------------------------------------------- scenes (slice 2)
def scene_gradient():
    t = Tex(32, 32, 'Rgba8')
    vb = vattr_pc((-0.8, -0.7, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0), (0.9, -0.5, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0), (-0.1, 0.9, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0))
    pl = pipeline(pass_vs, pass_fs, [POS_COLOR], 1, targets=[replace_target()])
    run([(t, 'Clear', c4(0.1, 0.2, 0.3, 1.0), True)], None, [Draw(pl, {0: (vb, 0)}, count=3, target_wh=(32, 32))])
    return 'gradient', [to_bytes('Rgba8', t.d)]


def scene_perspective():
    t = Tex(32, 32, 'Rgba8')
    vb = vattr_pc((-0.8, -0.7, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0), (1.8, -1.0, 0.0, 2.0, 0.0, 1.0, 0.0, 1.0), (-0.05, 0.45, 0.0, 0.5, 0.0, 0.0, 1.0, 1.0))
    pl = pipeline(pass_vs, pass_fs, [POS_COLOR], 1, targets=[replace_target()])
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, [Draw(pl, {0: (vb, 0)}, count=3, target_wh=(32, 32))])
    return 'perspective', [to_bytes('Rgba8', t.d)]


def scene_depth(fmt):
    t = Tex(40, 40, 'Rgba8')
    dt = Tex(40, 40, fmt)
    vb = vattr_pc((-0.9, -0.8, 0.5, 1.0, 1.0, 0.0, 0.0, 1.0), (0.9, -0.8, 0.5, 1.0, 1.0, 0.0, 0.0, 1.0), (0.0, 0.9, 0.5, 1.0, 1.0, 0.0, 0.0, 1.0),
                  (-0.7, -0.9, 0.2, 1.0, 0.0, 1.0, 0.0, 1.0), (0.8, -0.2, 0.8, 1.0, 0.0, 1.0, 0.0, 1.0), (-0.6, 0.8, 0.6, 1.0, 0.0, 1.0, 0.0, 1.0),
                  (-0.3, -0.3, 0.9, 1.0, 0.0, 0.0, 1.0, 1.0), (0.95, -0.9, 0.9, 1.0, 0.0, 0.0, 1.0, 1.0), (0.2, 0.95, 0.9, 1.0, 0.0, 0.0, 1.0, 1.0))
    pl = pipeline(pass_vs, pass_fs, [POS_COLOR], 1, targets=[replace_target()], depth=(True, 'Less'))
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], (dt, 'Clear', F(1.0), True), [Draw(pl, {0: (vb, 0)}, count=9, target_wh=(40, 40))])
    return ('depth16' if fmt == 'Depth16' else 'depth32'), [to_bytes('Rgba8', t.d), to_bytes(fmt, dt.d)]


def facing_fs(f, b):
    return False, [v4(0, 1, 0, 1) if f['front_facing'] else v4(1, 0, 1, 1)]


def scene_culling():
    t = Tex(48, 32, 'Rgba8')
    lay = layout(16, 'PerVertex', [(0, 0, 'Float32x4')])
    strip = f32s([-0.95, 0.1, 0.0, 1.0, -0.95, 0.9, 0.0, 1.0, -0.6, 0.1, 0.0, 1.0, -0.5, 0.9, 0.0, 1.0, -0.25, 0.1, 0.0, 1.0, -0.15, 0.9, 0.0, 1.0])
    ccw = f32s([0.0, 0.1, 0.0, 1.0, 0.35, 0.1, 0.0, 1.0, 0.0, 0.9, 0.0, 1.0])
    cw = f32s([0.5, 0.1, 0.0, 1.0, 0.5, 0.9, 0.0, 1.0, 0.9, 0.1, 0.0, 1.0])
    low_ccw = f32s([-0.95, -0.9, 0.0, 1.0, -0.6, -0.9, 0.0, 1.0, -0.95, -0.2, 0.0, 1.0])
    low_cw = f32s([-0.5, -0.9, 0.0, 1.0, -0.5, -0.2, 0.0, 1.0, -0.15, -0.9, 0.0, 1.0])

    def vs(v, b):
        return v['attrs'][0], []
    tgt = [replace_target()]
    draws = [Draw(pipeline(vs, facing_fs, [lay], 0, 'TriangleStrip', 'Back', 'Cw', tgt), {0: (strip, 0)}, count=6, target_wh=(48, 32))]
    for cull, buf in (('Back', ccw), ('Front', cw), ('Off', ccw)):
        draws.append(Draw(pipeline(vs, facing_fs, [lay], 0, 'TriangleList', cull, 'Ccw', tgt), {0: (buf, 0)}, count=3, target_wh=(48, 32)))
    plcw = pipeline(vs, facing_fs, [lay], 0, 'TriangleList', 'Back', 'Cw', tgt)
    draws.append(Draw(plcw, {0: (low_ccw, 0)}, count=3, target_wh=(48, 32)))
    draws.append(Draw(plcw, {0: (low_cw, 0)}, count=3, target_wh=(48, 32)))
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, draws)
    return 'culling', [to_bytes('Rgba8', t.d)]


def scene_instances():
    t = Tex(48, 48, 'Rgba8')
    quads = f32s([-0.12, -0.12, 0.12, -0.12, -0.12, 0.12, 0.12, 0.12, -0.2, -0.2, 0.2, -0.2, -0.2, 0.2, 0.2, 0.2])
    ib = struct.pack('<6H', 0, 1, 2, 2, 1, 3)
    raw = bytearray()
    k = 0
    for yy in range(3):
        for xx in range(3):
            ox = F(-0.6) + F(0.6) * F(xx)
            oy = F(-0.6) + F(0.6) * F(yy)
            raw += f32s([ox, oy])
            raw += bytes([30 + k * 25, 255 - k * 25, 80 + (k % 3) * 60, 255])
            k += 1
    l0 = layout(8, 'PerVertex', [(0, 0, 'Float32x2')])
    l1 = layout(12, 'PerInstance', [(1, 0, 'Float32x2'), (2, 8, 'Float32x4' if False else 'Unorm8x4')])

    def vs(v, b):
        p, o = v['attrs'][0], v['attrs'][1]
        return v4(p[0] + o[0], p[1] + o[1], 0.0, 1.0), [v['attrs'][2]]
    pl = pipeline(vs, pass_fs, [l0, l1], 1, targets=[replace_target()])
    vb = {0: (quads, 0), 1: (bytes(raw), 0)}
    run([(t, 'Clear', c4(0.05, 0.05, 0.1, 1.0), True)], None,
        [Draw(pl, vb, ibuf=(ib, 'U16', 0), indexed=True, count=6, instances=9, target_wh=(48, 48)),
         Draw(pl, vb, ibuf=(ib, 'U16', 0), indexed=True, count=6, instances=2, base=4, first_instance=4, target_wh=(48, 48))])
    return 'instances', [to_bytes('Rgba8', t.d)]


# ---------------------------------------------------------------- binds and sampling (slice 3)
def addr(mode, i, n):
    if mode == 'Clamp':
        return 0 if i < 0 else (n - 1 if i >= n else i)
    if mode == 'Repeat':
        return i % n
    r = i % (2 * n)
    return 2 * n - 1 - r if r >= n else r


def ftoi(f):
    return int(f) if (f > F(-1000000000.0) and f < F(1000000000.0)) else 0


def log2_approx(x):
    x = F(x)
    if not (x > F(0)):
        return F(-1000.0)
    bits = struct.unpack('<I', struct.pack('<f', x))[0]
    e = ((bits >> 23) & 255) - 127
    m = F(struct.unpack('<f', struct.pack('<I', (bits & 8388607) | 1065353216))[0])
    t = m - F(1)
    return F(e) + t * (F(1.3465552) - F(0.3465552) * t)


class Binds:
    """`g[group][binding]` is `('tex', Tex)` or `('samp', dict(u, v, filter, compare))` or `('buf', float32 words)`."""
    def __init__(self, g):
        self.g = g

    def find(self, g, b):
        return self.g.get(g, {}).get(b)

    def f32(self, g, b, i):
        e = self.find(g, b)
        return e[1][i] if e and e[0] == 'buf' and 0 <= i < len(e[1]) else F(0)

    def vec4(self, g, b, i):
        e = self.find(g, b)
        k = i * 4
        if e and e[0] == 'buf' and i >= 0 and k + 4 <= len(e[1]):
            return tuple(e[1][k:k + 4])
        return (F(0),) * 4

    def mat4(self, g, b, i):
        e = self.find(g, b)
        k = i * 16
        if e and e[0] == 'buf' and i >= 0 and k + 16 <= len(e[1]):
            return list(e[1][k:k + 16])
        return [F(0)] * 16

    def load(self, g, b, x, y):
        e = self.find(g, b)
        if not e or e[0] != 'tex' or x < 0 or y < 0 or x >= e[1].w or y >= e[1].h:
            return (F(0),) * 4
        return texel(e[1], x, y)

    def sample(self, g, t, s, uv):
        return self.sample_level(g, t, s, uv, F(0))

    def sample_one(self, d, w, h, sd, uv, linear):
        nch = d.shape[2]
        fw, fh = F(w), F(h)

        def tx(x, y):
            r = d[y, x]
            if nch == 1:
                return (r[0], F(0), F(0), F(1))
            if nch == 2:
                return (r[0], r[1], F(0), F(1))
            return (r[0], r[1], r[2], r[3])
        if not linear:
            x = addr(sd['u'], ftoi(np.floor(uv[0] * fw)), w)
            y = addr(sd['v'], ftoi(np.floor(uv[1] * fh)), h)
            return tx(x, y)
        px, py = uv[0] * fw - F(0.5), uv[1] * fh - F(0.5)
        flx, fly = np.floor(px), np.floor(py)
        fx, fy = px - flx, py - fly
        ix, iy = ftoi(flx), ftoi(fly)
        x0, x1 = addr(sd['u'], ix, w), addr(sd['u'], ix + 1, w)
        y0, y1 = addr(sd['v'], iy, h), addr(sd['v'], iy + 1, h)
        r0 = vadd(vmul(tx(x0, y0), F(1) - fx), vmul(tx(x1, y0), fx))
        r1 = vadd(vmul(tx(x0, y1), F(1) - fx), vmul(tx(x1, y1), fx))
        return vadd(vmul(r0, F(1) - fy), vmul(r1, fy))

    def sample_level(self, g, t, s, uv, lod):
        te, se = self.find(g, t), self.find(g, s)
        if not te or not se:
            return (F(0),) * 4
        tex, sd = te[1], se[1]
        maxl = tex.levels - 1
        l = F(lod)
        lod_min, lod_max = F(sd.get('lod_min', 0.0)), F(sd.get('lod_max', 32.0))
        if l < lod_min:
            l = lod_min
        if l > lod_max:
            l = lod_max
        top = F(maxl)
        if l > top:
            l = top
        if not (l > F(0)):
            l = F(0)
        flt = sd['filter']
        mag, mn = sd.get('mag', flt), sd.get('min', flt)
        linear = (mag == 'Linear') if l <= F(0) else (mn == 'Linear')
        mip = sd.get('mip', 'Nearest')
        if tex.fmt in ('R32F', 'Rg32F', 'Rgba32F'):
            # Not filterable (WebGPU's `unfilterable-float`): the nearest texel of the nearest level.
            linear, mip = False, 'Nearest'

        def at(k):
            d = tex.level(k)
            return self.sample_one(d, d.shape[1], d.shape[0], sd, uv, linear)
        if maxl == 0:
            return at(0)
        if mip == 'Nearest':
            k = ftoi(np.floor(l + F(0.5)))
            return at(min(k, maxl))
        l0 = ftoi(np.floor(l))
        fr = l - F(l0)
        l1 = l0 + 1 if l0 + 1 < maxl else maxl
        a = at(l0)
        if fr == F(0) or l1 == l0:
            return a
        b = at(l1)
        return vadd(vmul(a, F(1) - fr), vmul(b, fr))

    def sample_grad(self, g, t, s, uv, ddx, ddy):
        te = self.find(g, t)
        if not te:
            return (F(0),) * 4
        tex = te[1]
        fw, fh = F(tex.w), F(tex.h)
        ax, ay, bx, by = ddx[0] * fw, ddx[1] * fh, ddy[0] * fw, ddy[1] * fh
        rx = np.sqrt((ax * ax) + (ay * ay))
        ry = np.sqrt((bx * bx) + (by * by))
        rho = rx if rx > ry else ry
        return self.sample_level(g, t, s, uv, log2_approx(rho))

    def sample_compare(self, g, t, s, uv, ref):
        te, se = self.find(g, t), self.find(g, s)
        if not te or not se:
            return F(0)
        tex, sd = te[1], se[1]
        c = sd['compare']
        fw, fh = F(tex.w), F(tex.h)

        def cv(x, y):
            return F(1) if cmp_pass(c, ref, tex.d[y, x, 0]) else F(0)
        if sd['filter'] == 'Nearest':
            x = addr(sd['u'], ftoi(np.floor(uv[0] * fw)), tex.w)
            y = addr(sd['v'], ftoi(np.floor(uv[1] * fh)), tex.h)
            return cv(x, y)
        px, py = uv[0] * fw - F(0.5), uv[1] * fh - F(0.5)
        flx, fly = np.floor(px), np.floor(py)
        fx, fy = px - flx, py - fly
        ix, iy = ftoi(flx), ftoi(fly)
        x0, x1 = addr(sd['u'], ix, tex.w), addr(sd['u'], ix + 1, tex.w)
        y0, y1 = addr(sd['v'], iy, tex.h), addr(sd['v'], iy + 1, tex.h)
        r0 = cv(x0, y0) * (F(1) - fx) + cv(x1, y0) * fx
        r1 = cv(x0, y1) * (F(1) - fx) + cv(x1, y1) * fx
        return r0 * (F(1) - fy) + r1 * fy


def quad(x0, y0, x1, y1, bl, br, tl, tr):
    out = []
    for (x, y), c in (((x0, y0), bl), ((x1, y0), br), ((x0, y1), tl), ((x0, y1), tl), ((x1, y0), br), ((x1, y1), tr)):
        out += [x, y, F(0), F(1), c[0], c[1], c[2], c[3]]
    return f32s(out)


def flat(x0, y0, x1, y1, c):
    return quad(x0, y0, x1, y1, c, c, c, c)


def scene_blend(fmt):
    t = Tex(60, 24, fmt)

    def bs(sc, dc, oc, sa, da, oa):
        return ((sc, dc, oc), (sa, da, oa))
    O, Z = 'One', 'Zero'
    blends = [bs('SrcAlpha', 'OneMinusSrcAlpha', 'Add', 'One', 'OneMinusSrcAlpha', 'Add'), bs(O, O, 'Add', O, O, 'Add'),
              bs(O, 'OneMinusSrcAlpha', 'Add', O, 'OneMinusSrcAlpha', 'Add'), bs(O, O, 'Min', O, O, 'Max'),
              bs(O, O, 'Subtract', O, O, 'Subtract'), bs(O, O, 'ReverseSubtract', O, O, 'ReverseSubtract'),
              bs('Constant', 'OneMinusConstant', 'Add', 'Constant', 'OneMinusConstant', 'Add'),
              bs('SrcAlphaSaturated', Z, 'Add', O, Z, 'Add'), bs('Dst', 'OneMinusDstAlpha', 'Add', 'DstAlpha', 'OneMinusSrcAlpha', 'Add')]
    targets = [{'blend': b, 'mask': 15} for b in blends] + [{'blend': None, 'mask': 5}]
    base = flat(F(-1), F(-1), F(1), F(1), v4(0.8, 0.3, 0.2, 0.6))
    draws = [Draw(pipeline(pass_vs, pass_fs, [POS_COLOR], 1, targets=[replace_target()]), {0: (base, 0)}, count=6, target_wh=(60, 24))]
    cc = v4(0.25, 0.5, 0.75, 0.5)
    for i, tg in enumerate(targets):
        x0 = F(-1) + F(2) * F(i) / F(10)
        x1 = F(-1) + F(2) * F(i + 1) / F(10)
        vb = flat(x0, F(-0.8), x1, F(0.8), v4(0.3, 0.7, 0.9, 0.5))
        draws.append(Draw(pipeline(pass_vs, pass_fs, [POS_COLOR], 1, targets=[tg]), {0: (vb, 0)}, count=6, cc=cc, target_wh=(60, 24)))
    run([(t, 'Clear', c4(0.1, 0.1, 0.1, 1.0), True)], None, draws)
    return ('blend8' if fmt == 'Rgba8' else 'blend16f'), [to_bytes(fmt, t.d)]


def unorm_tex(w, h, raw):
    t = Tex(w, h, 'Rgba8')
    for i in range(w * h):
        for c in range(4):
            t.d[i // w, i % w, c] = F(raw[i * 4 + c]) / F(255)
    return t


def scene_sampling():
    t = Tex(64, 32, 'Rgba8')
    raw = []
    for i in range(16):
        raw += [(i * 16) % 256, (255 - i * 16) % 256, (i * i * 7) % 256, 128 + (i % 2) * 127]
    tex = unorm_tex(4, 4, raw)
    tex2 = Tex(3, 2, 'Rg16F')
    vals = [0.25, -1.5, 2.0, 0.1, 0.75, 0.5, -0.25, 1.0, 0.0, 3.0, 1.5, 0.625]
    for i in range(6):
        for c in range(2):
            tex2.d[i // 3, i % 3, c] = F(np.float16(F(vals[i * 2 + c])))
    cl, rp, mr, nr, li = 'Clamp', 'Repeat', 'Mirror', 'Nearest', 'Linear'
    configs = [(cl, cl, nr), (rp, rp, nr), (mr, mr, nr), (cl, cl, li), (rp, rp, li), (mr, mr, li), (mr, rp, li), (cl, cl, nr)]

    def samp_fs(f, b):
        return False, [b.sample(0, 0, 1, (f['v'][0][0], f['v'][0][1]))]

    def load_fs(f, b):
        x = int(f['frag_coord'][0]) % 4
        y = int(f['frag_coord'][1]) % 4
        return False, [b.load(0, 0, x, y)]
    sp = pipeline(pass_vs, samp_fs, [POS_COLOR], 1, targets=[replace_target()])
    lp = pipeline(pass_vs, load_fs, [POS_COLOR], 1, targets=[replace_target()])
    draws = []
    for i, c in enumerate(configs):
        col, row = i % 4, i // 4
        x0 = F(-1) + F(0.5) * F(col)
        y0 = F(0) - F(1) * F(row)
        vb = quad(x0, y0, x0 + F(0.5), y0 + F(1), v4(-0.5, 1.5, 0, 0), v4(1.5, 1.5, 0, 0), v4(-0.5, -0.5, 0, 0), v4(1.5, -0.5, 0, 0))
        tx = tex2 if i == 6 else tex
        b = Binds({0: {0: ('tex', tx), 1: ('samp', {'u': c[0], 'v': c[1], 'filter': c[2], 'compare': None})}})
        draws.append(Draw(lp if i == 7 else sp, {0: (vb, 0)}, binds=b, count=6, target_wh=(64, 32)))
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, draws)
    return 'sampling', [to_bytes('Rgba8', t.d)]


def scene_formats():
    lists = [['R8', 'Rg8', 'Rgba8', 'R16F'], ['Rg16F', 'Rgba16F', 'R32F', 'Rgba32F'], ['Rg32F']]
    vb = quad(F(-1), F(-1), F(1), F(1), v4(0, 1, 0, 0), v4(1, 1, 0, 0), v4(0, 0, 0, 0), v4(1, 0, 0, 0))

    def fs(f, b):
        u, v = f['v'][0][0], f['v'][0][1]
        c = (u * F(1.5) - F(0.25), v * F(2.0) - F(0.5), u * v, F(1.25) - u)
        return False, [c, c, vmul(c, F(0.5)), c]
    outs = []
    texs = []
    for pi, fl in enumerate(lists):
        cs, tgs = [], []
        for i, f in enumerate(fl):
            t = Tex(12, 8, f)
            texs.append(t)
            cs.append((t, 'Clear', v4(0.5, 0.25, 0.125, 0.75), True))
            tgs.append({'blend': None, 'mask': 3 if (pi == 0 and i == 2) else 15})
        run(cs, None, [Draw(pipeline(pass_vs, fs, [POS_COLOR], 1, targets=tgs), {0: (vb, 0)}, count=6, target_wh=(12, 8))])
    return 'formats', [to_bytes(t.fmt, t.d) for t in texs]


def scene_shadow():
    sm = Tex(32, 32, 'Depth32F')
    t = Tex(48, 48, 'Rgba8')
    lay4 = layout(16, 'PerVertex', [(0, 0, 'Float32x4')])

    def zquad(x0, y0, x1, y1, z):
        return f32s([x0, y0, z, 1.0, x1, y0, z, 1.0, x0, y1, z, 1.0, x0, y1, z, 1.0, x1, y0, z, 1.0, x1, y1, z, 1.0])
    floor_ = zquad(-1.0, -1.0, 1.0, 1.0, 0.8)
    boxq = zquad(-0.4, -0.3, 0.3, 0.5, 0.4)
    dp = pipeline(lambda v, b: (v['attrs'][0], []), None, [lay4], 0, depth=(True, 'Less'))
    run([], (sm, 'Clear', F(1.0), True), [Draw(dp, {0: (floor_, 0)}, count=6, target_wh=(32, 32)), Draw(dp, {0: (boxq, 0)}, count=6, target_wh=(32, 32))])

    def vs(v, b):
        p = v['attrs'][0]
        return v4(p[0] * F(0.8) + F(0.1), p[1] * F(0.8) - F(0.1), p[2], 1.0), [v4(p[0] * F(0.5) + F(0.5), F(0.5) - p[1] * F(0.5), p[2], 0.0)]

    def fs(f, b):
        v0 = f['v'][0]
        s = b.sample_compare(0, 0, 1, (v0[0], v0[1]), v0[2] - F(0.01))
        return False, [(F(0.2) + F(0.8) * s, F(0.2) + F(0.8) * s, F(0.25) + F(0.75) * s, F(1.0))]
    pl = pipeline(vs, fs, [lay4], 1, targets=[replace_target()])
    bd = lambda lin: Binds({0: {0: ('tex', sm), 1: ('samp', {'u': 'Clamp', 'v': 'Clamp', 'filter': 'Linear' if lin else 'Nearest', 'compare': 'LessEqual'})}})
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None,
        [Draw(pl, {0: (floor_, 0)}, binds=bd(True), count=6, scissor=(0, 0, 24, 48), target_wh=(48, 48)),
         Draw(pl, {0: (floor_, 0)}, binds=bd(False), count=6, scissor=(24, 0, 24, 48), target_wh=(48, 48))])
    return 'shadow', [to_bytes('Rgba8', t.d), to_bytes('Depth32F', sm.d)]


# ---------------------------------------------------------------- the cube and the crowd (slice 4)
def mat_mul(a, b):
    out = [F(0)] * 16
    for r in range(4):
        for c in range(4):
            out[r * 4 + c] = ((a[r * 4] * b[c] + a[r * 4 + 1] * b[4 + c]) + a[r * 4 + 2] * b[8 + c]) + a[r * 4 + 3] * b[12 + c]
    return out


def mat_vec(m, v):
    return (((m[0] * v[0] + m[1] * v[1]) + m[2] * v[2]) + m[3] * v[3], ((m[4] * v[0] + m[5] * v[1]) + m[6] * v[2]) + m[7] * v[3],
            ((m[8] * v[0] + m[9] * v[1]) + m[10] * v[2]) + m[11] * v[3], ((m[12] * v[0] + m[13] * v[1]) + m[14] * v[2]) + m[15] * v[3])


def rotate_y(c, s):
    c, s = F(c), F(s)
    return [c, F(0), s, F(0), F(0), F(1), F(0), F(0), -s, F(0), c, F(0), F(0), F(0), F(0), F(1)]


def rotate_x(c, s):
    c, s = F(c), F(s)
    return [F(1), F(0), F(0), F(0), F(0), c, -s, F(0), F(0), s, c, F(0), F(0), F(0), F(0), F(1)]


def translate(x, y, z):
    return [F(1), F(0), F(0), F(x), F(0), F(1), F(0), F(y), F(0), F(0), F(1), F(z), F(0), F(0), F(0), F(1)]


def scale(x, y, z):
    return [F(x), F(0), F(0), F(0), F(0), F(y), F(0), F(0), F(0), F(0), F(z), F(0), F(0), F(0), F(0), F(1)]


def perspective(f, aspect, near, far):
    f, aspect, near, far = F(f), F(aspect), F(near), F(far)
    r = far / (near - far)
    return [f / aspect, F(0), F(0), F(0), F(0), f, F(0), F(0), F(0), F(0), r, near * r, F(0), F(0), F(-1), F(0)]


def normalize3(v):
    ln = np.sqrt((v[0] * v[0] + v[1] * v[1]) + v[2] * v[2])
    k = F(1) / ln
    return (v[0] * k, v[1] * k, v[2] * k)


def saturate(x):
    return (x if x < F(1) else F(1)) if x > F(0) else F(0)


FACES = [[1, 0, 0, 0, 0, -1, 0, 1, 0], [-1, 0, 0, 0, 0, 1, 0, 1, 0], [0, 1, 0, 1, 0, 0, 0, 0, -1], [0, -1, 0, 1, 0, 0, 0, 0, 1], [0, 0, 1, 1, 0, 0, 0, 1, 0], [0, 0, -1, -1, 0, 0, 0, 1, 0]]


def cube_vertices():
    out = []
    for f in FACES:
        for k in range(4):
            su = -1 if k % 2 == 0 else 1
            sv = -1 if k < 2 else 1
            out += [F(f[c] + su * f[3 + c] + sv * f[6 + c]) * F(0.8) for c in range(3)]
            out += [F(f[c]) for c in range(3)]
            out += [F(su + 1) * F(0.5), F(1 - sv) * F(0.5)]
    return f32s(out)


def cube_indices():
    out = []
    for f in range(6):
        out += [f * 4 + i for i in (0, 1, 2, 2, 1, 3)]
    return struct.pack('<36H', *out)


def checker_raw():
    raw = []
    for y in range(8):
        for x in range(8):
            if (x // 2 + y // 2) % 2 == 0:
                raw += [200 + x * 7, 170 + x * 5, 40]
            else:
                raw += [50, 80 + x * 6, 190 - y * 8]
            raw.append(255)
    return raw


CUBE_LAYOUT = layout(32, 'PerVertex', [(0, 0, 'Float32x3'), (1, 12, 'Float32x3'), (2, 24, 'Float32x2')])
PROJ = perspective(2.4142137, 1.0, 0.5, 10.0)


def scene_cube():
    tex = unorm_tex(8, 8, checker_raw())
    samp = {'u': 'Repeat', 'v': 'Repeat', 'filter': 'Linear', 'compare': None}
    light = normalize3((F(0.5), F(0.8), F(0.33)))

    def vs(v, b):
        p, n = v['attrs'][0], v['attrs'][1]
        mvp, model = b.mat4(0, 0, 0), b.mat4(0, 0, 1)
        return mat_vec(mvp, (p[0], p[1], p[2], F(1))), [v['attrs'][2], mat_vec(model, (n[0], n[1], n[2], F(0)))]

    def fs(f, b):
        uv, nn = f['v'][0], f['v'][1]
        t = b.sample(0, 1, 2, (uv[0], uv[1]))
        n = normalize3((nn[0], nn[1], nn[2]))
        l = b.vec4(0, 0, 8)
        k = F(0.25) + F(0.75) * saturate((n[0] * l[0] + n[1] * l[1]) + n[2] * l[2])
        tint = b.vec4(0, 0, 9)
        return False, [(t[0] * k * tint[0], t[1] * k * tint[1], t[2] * k * tint[2], F(1.0))]
    pl = pipeline(vs, fs, [CUBE_LAYOUT], 2, cull='Back', targets=[replace_target()], depth=(True, 'Less'))
    rx = rotate_x(0.9063078, 0.42261827)
    view = translate(0.0, 0.0, -3.2)
    outs = []
    for c, s in ((1.0, 0.0), (0.8660254, 0.5), (0.5, 0.8660254)):
        model = mat_mul(rotate_y(c, s), rx)
        mvp = mat_mul(PROJ, mat_mul(view, model))
        words = list(mvp) + list(model) + [light[0], light[1], light[2], F(0), F(1.0), F(0.9), F(0.8), F(1.0)]
        binds = Binds({0: {0: ('buf', np.array(words, dtype=np.float32)), 1: ('tex', tex), 2: ('samp', samp)}})
        t, dt = Tex(64, 64, 'Rgba8'), Tex(64, 64, 'Depth32F')
        run([(t, 'Clear', c4(0.05, 0.07, 0.12, 1.0), True)], (dt, 'Clear', F(1.0), True),
            [Draw(pl, {0: (cube_vertices(), 0)}, binds=binds, ibuf=(cube_indices(), 'U16', 0), indexed=True, count=36, target_wh=(64, 64))])
        outs.append(to_bytes('Rgba8', t.d))
    return 'cube', outs


def scene_crowd():
    tex = unorm_tex(8, 8, checker_raw())
    samp = {'u': 'Clamp', 'v': 'Clamp', 'filter': 'Linear', 'compare': None}
    vp = mat_mul(PROJ, mat_mul(translate(0.0, 0.0, -9.0), rotate_x(0.9659258, -0.25881904)))
    headings = [(1.0, 0.0), (0.8660254, 0.5), (0.5, 0.8660254), (0.0, 1.0)]
    mvps, models, tints = [], [], []
    for i in range(64):
        gx = F(i % 8) - F(3.5)
        gy = F(i // 8) - F(3.5)
        h = headings[i % 4]
        model = mat_mul(translate(gx * F(0.9), gy * F(0.9), 0.0), mat_mul(rotate_y(h[0], h[1]), scale(0.35, 0.35, 0.35)))
        mvps += mat_mul(vp, model)
        models += model
        tints += [F(0.6) + F(0.4) * F((i * 5) % 7) / F(6), F(0.6) + F(0.4) * F((i * 3) % 5) / F(4), F(0.6) + F(0.4) * F((i * 2) % 3) / F(2), F(1)]
    arr = lambda xs: ('buf', np.array(xs, dtype=np.float32))
    binds = Binds({0: {0: arr(mvps), 1: arr(models), 2: arr(tints), 3: ('tex', tex), 4: ('samp', samp)}})
    light = normalize3((F(0.3), F(0.8), F(0.5)))

    def vs(v, b):
        p, n = v['attrs'][0], v['attrs'][1]
        i = v['instance_index']
        return mat_vec(b.mat4(0, 0, i), (p[0], p[1], p[2], F(1))), [v['attrs'][2], mat_vec(b.mat4(0, 1, i), (n[0], n[1], n[2], F(0))), b.vec4(0, 2, i)]

    def fs(f, b):
        uv, nn, tt = f['v'][0], f['v'][1], f['v'][2]
        t = b.sample(0, 3, 4, (uv[0], uv[1]))
        n = normalize3((nn[0], nn[1], nn[2]))
        k = F(0.25) + F(0.75) * saturate((n[0] * light[0] + n[1] * light[1]) + n[2] * light[2])
        return False, [(t[0] * k * tt[0], t[1] * k * tt[1], t[2] * k * tt[2], F(1.0))]
    pl = pipeline(vs, fs, [CUBE_LAYOUT], 3, cull='Back', targets=[replace_target()], depth=(True, 'Less'))
    t, dt = Tex(96, 96, 'Rgba8'), Tex(96, 96, 'Depth32F')
    run([(t, 'Clear', c4(0.05, 0.07, 0.12, 1.0), True)], (dt, 'Clear', F(1.0), True),
        [Draw(pl, {0: (cube_vertices(), 0)}, binds=binds, ibuf=(cube_indices(), 'U16', 0), indexed=True, count=36, instances=64, target_wh=(96, 96))])
    return 'crowd', [to_bytes('Rgba8', t.d)]


# ---------------------------------------------------------------- mip levels and derivatives (5.9g1b)
def unorm_mips(w, h, raw, levels):
    t = Tex(w, h, 'Rgba8', levels)
    t.d = unorm_tex(w, h, raw).d
    t.generate_mips()
    return t


def fabs(x):
    return -x if x < F(0) else x


def scene_mip_chain():
    raw = []
    for i in range(48):
        raw += [(i * 37 + 11) % 256, (i * 91 + 5) % 256, (i * i * 3) % 256, 255 - (i * 5) % 200]
    t = unorm_mips(8, 6, raw, 4)
    return 'mip_chain', [to_bytes('Rgba8', t.level(l)) for l in range(4)]


def quad_vb():
    return quad(F(-1), F(-1), F(1), F(1), v4(0, 0, 0, 0), v4(0, 0, 0, 0), v4(0, 0, 0, 0), v4(0, 0, 0, 0))


def sdesc(u, mag, mn, mip):
    return {'u': u, 'v': u, 'filter': mag, 'mag': mag, 'min': mn, 'mip': mip, 'lod_min': 0.0, 'lod_max': 32.0, 'compare': None}


def scene_mip_explicit():
    t = Tex(64, 32, 'Rgba8')
    raw = []
    for y in range(16):
        for x in range(16):
            raw += [(x * 16) % 256, (y * 16) % 256, ((x + y) % 2) * 255, 255]
    tex = unorm_mips(16, 16, raw, 5)
    lods = np.array([F(v) for v in (0.4, 1.1, 1.6, 2.6, 0.0, 0.5, 1.25, 3.5)], dtype=np.float32)
    s1 = sdesc('Clamp', 'Nearest', 'Nearest', 'Nearest')
    s2 = sdesc('Clamp', 'Linear', 'Linear', 'Linear')
    binds = Binds({0: {0: ('tex', tex), 1: ('samp', s1), 2: ('samp', s2), 3: ('buf', lods)}})

    def fs(f, b):
        x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
        cell = x // 16 + 4 * (y // 16)
        u = (F(x % 16) + F(0.5)) * F(0.0625)
        v = (F(y % 16) + F(0.5)) * F(0.0625)
        smp = 1 if cell < 4 else 2
        return False, [b.sample_level(0, 0, smp, (u, v), b.f32(0, 3, cell))]
    pl = pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()])
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, [Draw(pl, {0: (quad_vb(), 0)}, binds=binds, count=6, target_wh=(64, 32))])
    return 'mip_explicit', [to_bytes('Rgba8', t.d)]


def ground(zfar):
    zfar = F(zfar)
    bl = [F(-1.5), F(-1.0), F(0.1), F(1.0), F(-3.0), F(2.0), F(0.0), F(0.0)]
    br = [F(1.5), F(-1.0), F(0.1), F(1.0), F(3.0), F(2.0), F(0.0), F(0.0)]
    tl = [F(-1.5), F(-1.0), F(0.1) * zfar, zfar, F(-3.0), F(2.0) * zfar, F(0.0), F(0.0)]
    tr = [F(1.5), F(-1.0), F(0.1) * zfar, zfar, F(3.0), F(2.0) * zfar, F(0.0), F(0.0)]
    return f32s(bl + br + tl + tl + br + tr)


def scene_mip_trilinear():
    t = Tex(64, 48, 'Rgba8')
    raw = []
    for y in range(32):
        for x in range(32):
            on = (x // 4 + y // 4) % 2
            raw += [30 + on * 200, x * 8, y * 8, 255]
    tex = unorm_mips(32, 32, raw, 6)
    sa = sdesc('Repeat', 'Linear', 'Linear', 'Linear')
    sb = sdesc('Repeat', 'Linear', 'Linear', 'Nearest')

    def fs(f, b):
        a, c = dpdx(f, 0), dpdy(f, 0)
        return False, [b.sample_grad(0, 0, 1, (f['v'][0][0], f['v'][0][1]), (a[0], a[1]), (c[0], c[1]))]
    pl = pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()], derivs=True)
    vb = ground(6.0)
    run([(t, 'Clear', c4(0.1, 0.1, 0.2, 1.0), True)], None,
        [Draw(pl, {0: (vb, 0)}, binds=Binds({0: {0: ('tex', tex), 1: ('samp', sa)}}), count=6, scissor=(0, 0, 32, 48), target_wh=(64, 48)),
         Draw(pl, {0: (vb, 0)}, binds=Binds({0: {0: ('tex', tex), 1: ('samp', sb)}}), count=6, scissor=(32, 0, 32, 48), target_wh=(64, 48))])
    return 'mip_trilinear', [to_bytes('Rgba8', t.d)]


def dpdx(f, k):
    return f['dx'][k] if 0 <= k < len(f['dx']) else (F(0),) * 4


def dpdy(f, k):
    return f['dy'][k] if 0 <= k < len(f['dy']) else (F(0),) * 4


def scene_deriv():
    t = Tex(48, 32, 'Rgba8')

    def fs(f, b):
        a, c = dpdx(f, 0), dpdy(f, 0)
        return False, [(fabs(a[0]) * F(40.0), fabs(c[1]) * F(40.0), fabs(a[1]) * F(40.0) + fabs(c[0]) * F(40.0), F(1.0))]
    on = pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()], derivs=True)
    off = pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()], derivs=False)
    vb = ground(4.0)
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None,
        [Draw(on, {0: (vb, 0)}, count=6, scissor=(0, 0, 24, 32), target_wh=(48, 32)), Draw(off, {0: (vb, 0)}, count=6, scissor=(24, 0, 24, 32), target_wh=(48, 32))])
    return 'deriv', [to_bytes('Rgba8', t.d)]


def scene_mip_formats():
    t = Tex(32, 32, 'Rgba8')
    tex = Tex(8, 8, 'Rg16F', 4)
    for i in range(64):
        for c in range(2):
            tex.d[i // 8, i % 8, c] = F(np.float16(F(float((i * 5 + c * 3) % 13)) / F(8)))
    tex.generate_mips()
    lods = np.array([F(v) for v in (0.5, 1.5, 2.5, 1.0)], dtype=np.float32)
    s = sdesc('Repeat', 'Linear', 'Linear', 'Linear')
    binds = Binds({0: {0: ('tex', tex), 1: ('samp', s), 2: ('buf', lods)}})

    def fs(f, b):
        x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
        cell = x // 16 + 2 * (y // 16)
        u = (F(x % 16) + F(0.5)) * F(0.09375) - F(0.25)
        v = (F(y % 16) + F(0.5)) * F(0.09375) - F(0.25)
        return False, [b.sample_level(0, 0, 1, (u, v), b.f32(0, 2, cell))]
    pl = pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()])
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, [Draw(pl, {0: (quad_vb(), 0)}, binds=binds, count=6, target_wh=(32, 32))])
    return 'mip_formats', [to_bytes('Rgba8', t.d)]


def new_scenes():
    return [scene_mip_chain(), scene_mip_explicit(), scene_mip_trilinear(), scene_deriv(), scene_mip_formats(),
            scene_stencil_mask(), scene_stencil_ops(), scene_stencil_outline(), scene_depth_bias(), scene_depth_compare(), scene_lines(), scene_lines_depth(),
            scene_points(), scene_viewport_range(), scene_clipping(),
            scene_compute_buffer(), scene_compute_draw(), scene_forge(),
            scene_sh_lights(), scene_sh_blur(), scene_sh_match(), scene_sh_discard(), scene_sh_forms(),
            scene_fd_sprites(), scene_fd_clamped(), scene_hdr_accum()]


# ---------------------------------------------------------------- stencil, depth bias, comparisons, topologies, viewport, clipping (5.9g1b)
LAY4 = layout(16, 'PerVertex', [(0, 0, 'Float32x4')])


def zflat(x0, y0, x1, y1, z, c):
    out = []
    for x, y in ((x0, y0), (x1, y0), (x0, y1), (x0, y1), (x1, y0), (x1, y1)):
        out += [x, y, z, F(1), c[0], c[1], c[2], c[3]]
    return f32s(out)


def tri3(x0, y0, x1, y1, x2, y2, c):
    out = []
    for x, y in ((x0, y0), (x1, y1), (x2, y2)):
        out += [x, y, F(0), F(1), c[0], c[1], c[2], c[3]]
    return out


def sface(c, fail, dfail, pas):
    return (c, fail, dfail, pas)


def both(f):
    return (f, f, 255, 255)


def colour_pl(topo, depth, targets=None):
    return pipeline(pass_vs, pass_fs, [POS_COLOR], 1, topo, 'Off', 'Ccw', targets if targets is not None else [replace_target()], depth)


def depth_only_vs(v, b):
    return v['attrs'][0], []


def scene_stencil_mask():
    t, dt, st = Tex(48, 48, 'Rgba8'), Tex(48, 48, 'Depth32F'), Tex(48, 48, 'Stencil8')
    w = sface('Always', 'Keep', 'Keep', 'Replace')
    eq = sface('Equal', 'Keep', 'Keep', 'Keep')
    ne = sface('NotEqual', 'Keep', 'Keep', 'Keep')
    pw = colour_pl('TriangleList', (False, 'Always', both(w)), [{'blend': None, 'mask': 0}])
    pe = colour_pl('TriangleList', (False, 'Always', both(eq)))
    pn = colour_pl('TriangleList', (False, 'Always', both(ne)))
    one = v4(1, 1, 1, 1)
    shape = f32s(tri3(F(-0.7), F(-0.7), F(0.7), F(-0.6), F(0.0), F(0.8), one)) + zflat(F(0.3), F(0.1), F(0.9), F(0.7), F(0.0), one)
    grad = quad(F(-1), F(-1), F(1), F(1), v4(1.0, 0.2, 0.1, 1.0), v4(0.1, 1.0, 0.2, 1.0), v4(0.2, 0.1, 1.0, 1.0), v4(1.0, 1.0, 0.3, 1.0))
    dark = flat(F(-1), F(-1), F(1), F(1), v4(0.35, 0.05, 0.05, 1.0))
    run([(t, 'Clear', c4(0.1, 0.1, 0.1, 1.0), True)], (dt, 'Clear', F(1.0), True, st, 0),
        [Draw(pw, {0: (shape, 0)}, count=9, target_wh=(48, 48), sref=1), Draw(pe, {0: (grad, 0)}, count=6, target_wh=(48, 48), sref=1),
         Draw(pn, {0: (dark, 0)}, count=6, target_wh=(48, 48), sref=1)])
    return 'stencil_mask', [to_bytes('Rgba8', t.d), to_bytes('Stencil8', st.d)]


def zquad_p(x0, y0, x1, y1, z):
    return f32s([x0, y0, z, 1.0, x1, y0, z, 1.0, x0, y1, z, 1.0, x0, y1, z, 1.0, x1, y0, z, 1.0, x1, y1, z, 1.0])


def scene_stencil_ops():
    dt, st = Tex(40, 16, 'Depth32F'), Tex(40, 16, 'Stencil8')
    ops = ['Keep', 'Zero', 'Replace', 'Invert', 'IncClamp', 'DecClamp', 'IncWrap', 'DecWrap']

    def op_pl(op, wmask):
        f = sface('Always', 'Keep', 'Keep', op)
        return pipeline(depth_only_vs, None, [LAY4], 0, 'TriangleList', 'Off', 'Ccw', [], (False, 'Always', (f, f, 255, wmask)))
    draws = [Draw(op_pl('Replace', 255), {0: (zquad_p(F(-1), F(0), F(1), F(1), F(0)), 0)}, count=6, target_wh=(40, 16), sref=254),
             Draw(op_pl('Replace', 255), {0: (zquad_p(F(-1), F(-1), F(1), F(0), F(0)), 0)}, count=6, target_wh=(40, 16), sref=1)]
    for k, op in enumerate(ops):
        x0 = F(-1) + F(2) * F(k) / F(8)
        x1 = F(-1) + F(2) * F(k + 1) / F(8)
        vb = zquad_p(x0, F(-1), x1, F(1), F(0))
        pl = op_pl(op, 15 if k == 2 else 255)
        for _ in range(2):
            draws.append(Draw(pl, {0: (vb, 0)}, count=6, target_wh=(40, 16), sref=167 if k == 2 else 0))
    run([], (dt, 'Clear', F(1.0), True, st, 0), draws)
    return 'stencil_ops', [to_bytes('Stencil8', st.d)]


def scene_stencil_outline():
    t, dt, st = Tex(48, 48, 'Rgba8'), Tex(48, 48, 'Depth32F'), Tex(48, 48, 'Stencil8')
    w = sface('Always', 'Keep', 'Keep', 'Replace')
    ne = sface('NotEqual', 'Keep', 'Keep', 'Keep')
    pw = colour_pl('TriangleList', (False, 'Always', both(w)))
    pn = colour_pl('TriangleList', (False, 'Always', both(ne)))
    inner = f32s(tri3(F(-0.5), F(-0.5), F(0.5), F(-0.5), F(0.0), F(0.5), v4(0.2, 0.4, 1.0, 1.0)))
    outer = f32s(tri3(F(-0.65), F(-0.65), F(0.65), F(-0.65), F(0.0), F(0.65), v4(1.0, 0.6, 0.1, 1.0)))
    run([(t, 'Clear', c4(0.05, 0.05, 0.1, 1.0), True)], (dt, 'Clear', F(1.0), True, st, 0),
        [Draw(pw, {0: (inner, 0)}, count=3, target_wh=(48, 48), sref=1), Draw(pn, {0: (outer, 0)}, count=3, target_wh=(48, 48), sref=1)])
    return 'stencil_outline', [to_bytes('Rgba8', t.d)]


def ramp(y0, y1, c):
    out = []
    for x, y, z in ((F(-1), y0, F(0.3)), (F(1), y0, F(0.7)), (F(-1), y1, F(0.3)), (F(-1), y1, F(0.3)), (F(1), y0, F(0.7)), (F(1), y1, F(0.7))):
        out += [x, y, z, F(1), c[0], c[1], c[2], c[3]]
    return f32s(out)


def scene_depth_bias():
    t, dt = Tex(40, 40, 'Rgba8'), Tex(40, 40, 'Depth16')
    draws = [Draw(colour_pl('TriangleList', (True, 'Less')), {0: (ramp(F(-1), F(1), v4(0.9, 0.1, 0.1, 1.0)), 0)}, count=6, target_wh=(40, 40))]
    confs = [(0, F(0.0), F(0.0)), (-2, F(0.0), F(0.0)), (0, F(-1.0), F(0.0)), (-40000, F(-1.0), F(-0.00005))]
    for k, c in enumerate(confs):
        y1 = F(1.0) - F(0.5) * F(k)
        y0 = y1 - F(0.5)
        g = F(0.4) + F(0.2) * F(k)
        pl = colour_pl('TriangleList', (True, 'Less', None, c[0], c[1], c[2]))
        draws.append(Draw(pl, {0: (ramp(y0, y1, v4(0.1, g, 0.2, 1.0)), 0)}, count=6, target_wh=(40, 40)))
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], (dt, 'Clear', F(1.0), True), draws)
    return 'depth_bias', [to_bytes('Rgba8', t.d), to_bytes('Depth16', dt.d)]


def scene_depth_compare():
    t, dt = Tex(48, 24, 'Rgba8'), Tex(48, 24, 'Depth32F')
    cmps = ['Never', 'Less', 'Equal', 'LessEqual', 'Greater', 'NotEqual', 'GreaterEqual', 'Always']
    zs = [F(0.3), F(0.5), F(0.7), F(0.9)]
    cols = [v4(1.0, 0.1, 0.1, 1.0), v4(0.1, 1.0, 0.1, 1.0), v4(0.2, 0.3, 1.0, 1.0), v4(1.0, 1.0, 0.1, 1.0)]
    draws = [Draw(colour_pl('TriangleList', (True, 'Less')), {0: (zflat(F(-1), F(-1), F(1), F(1), F(0.5), v4(0.4, 0.4, 0.4, 1.0)), 0)}, count=6, target_wh=(48, 24))]
    for k, c in enumerate(cmps):
        pl = colour_pl('TriangleList', (False, c))
        for r in range(4):
            x0 = F(-1) + F(2) * F(k) / F(8)
            x1 = F(-1) + F(2) * F(k + 1) / F(8)
            y1 = F(1) - F(0.5) * F(r)
            draws.append(Draw(pl, {0: (zflat(x0, y1 - F(0.5), x1, y1, zs[r], cols[r]), 0)}, count=6, target_wh=(48, 24)))
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], (dt, 'Clear', F(1.0), True), draws)
    return 'depth_compare', [to_bytes('Rgba8', t.d)]


def seg(p0, c0, p1, c1):
    return [p0[0], p0[1], p0[2], p0[3], c0[0], c0[1], c0[2], c0[3], p1[0], p1[1], p1[2], p1[3], c1[0], c1[1], c1[2], c1[3]]


def p4(x, y, z, w):
    return [F(x), F(y), F(z), F(w)]


def scene_lines():
    t = Tex(48, 32, 'Rgba8')
    red, yel, cya, mag, whi, blu, grn = v4(1.0, 0.1, 0.1, 1.0), v4(1.0, 1.0, 0.1, 1.0), v4(0.1, 1.0, 1.0, 1.0), v4(1.0, 0.1, 1.0, 1.0), v4(1, 1, 1, 1), v4(0.2, 0.3, 1.0, 1.0), v4(0.1, 1.0, 0.2, 1.0)
    lst = (seg(p4(-0.9, -0.8, 0, 1), red, p4(0.9, -0.5, 0, 1), yel) + seg(p4(-0.7, 0.9, 0, 1), cya, p4(-0.5, -0.9, 0, 1), mag) +
           seg(p4(-0.2, -0.2, 0, 1), whi, p4(0.6, 0.6, 0, 1), blu) + seg(p4(-0.9, 0.3, 0, 1), grn, p4(0.9, 0.3, 0, 1), red) +
           seg(p4(0.7, -0.9, 0, 1), yel, p4(0.7, 0.9, 0, 1), cya) + seg(p4(0, 0, 0, 1), whi, p4(0, 0, 0, 1), whi) +
           seg(p4(-0.9, 0.8, 0, 1), red, p4(1.8, 1.6, 0, 2), blu))
    pc_ = lambda x, y, c: [F(x), F(y), F(0), F(1), F(c[0]), F(c[1]), F(c[2]), F(c[3])]
    strip = (pc_(-0.95, -0.95, (1, 1, 1, 1)) + pc_(-0.6, -0.2, (1, 0.5, 0, 1)) + pc_(-0.3, -0.9, (0, 1, 0.5, 1)) + pc_(0.1, -0.1, (0.5, 0, 1, 1)) +
             pc_(0.4, -0.8, (1, 0, 0, 1)) + pc_(0.95, -0.95, (1, 1, 0, 1)))
    cut = seg(p4(0.0, 0.0, -0.5, 1), whi, p4(0.6, 0.8, 0.5, 1), red) + seg(p4(-1.6, 0.2, 0, 1), cya, p4(0.2, 1.7, 0, 1), yel)
    run([(t, 'Clear', c4(0.05, 0.05, 0.1, 1.0), True)], None,
        [Draw(colour_pl('LineList', None), {0: (f32s(lst), 0)}, count=14, target_wh=(48, 32)),
         Draw(colour_pl('LineList', None), {0: (f32s(cut), 0)}, count=4, target_wh=(48, 32)),
         Draw(colour_pl('LineStrip', None), {0: (f32s(strip), 0)}, count=6, target_wh=(48, 32))])
    return 'lines', [to_bytes('Rgba8', t.d)]


def pc8(x, y, z, w, r, g, b, a):
    return [F(x), F(y), F(z), F(w), F(r), F(g), F(b), F(a)]


def scene_lines_depth():
    t, dt = Tex(48, 32, 'Rgba8'), Tex(48, 32, 'Depth32F')
    tri = pc8(-0.9, -0.9, 0.2, 1.0, 0.8, 0.2, 0.2, 1.0) + pc8(0.9, -0.9, 0.8, 1.0, 0.8, 0.2, 0.2, 1.0) + pc8(-0.9, 0.9, 0.2, 1.0, 0.8, 0.2, 0.2, 1.0)
    g1, g2, g3 = v4(0.1, 1.0, 0.1, 1.0), v4(0.1, 0.8, 1.0, 1.0), v4(1.0, 1.0, 0.1, 1.0)
    ls = (seg(p4(-0.8, -0.6, 0.9, 1), g1, p4(0.8, -0.6, 0.1, 1), g1) + seg(p4(-0.8, -0.2, 0.9, 1), g2, p4(0.5, -0.2, 0.1, 1), g2) +
          seg(p4(-0.8, -0.8, 0.9, 1), g3, p4(0.0, 0.7, 0.1, 1), g3))
    ds = (True, 'Less')
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], (dt, 'Clear', F(1.0), True),
        [Draw(colour_pl('TriangleList', ds), {0: (f32s(tri), 0)}, count=3, target_wh=(48, 32)), Draw(colour_pl('LineList', ds), {0: (f32s(ls), 0)}, count=6, target_wh=(48, 32))])
    return 'lines_depth', [to_bytes('Rgba8', t.d), to_bytes('Depth32F', dt.d)]


def scene_points():
    t = Tex(32, 32, 'Rgba8')
    vs = []
    for i in range(24):
        x = (F(float((i * 7) % 23)) - F(11.0)) * F(0.1)
        y = (F(float((i * 11) % 19)) - F(9.0)) * F(0.11)
        vs += [x, y, F(0.5), F(1.0), F(0.3) + F(float(i % 5)) * F(0.17), F(0.9) - F(float(i % 7)) * F(0.12), F(0.2) + F(float(i % 3)) * F(0.4), F(1.0)]
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, [Draw(colour_pl('PointList', None), {0: (f32s(vs), 0)}, count=24, target_wh=(32, 32))])
    return 'points', [to_bytes('Rgba8', t.d)]


def scene_viewport_range():
    t, dt = Tex(40, 40, 'Rgba8'), Tex(40, 40, 'Depth32F')
    tri = pc8(-1.0, -1.0, 0.0, 1.0, 1.0, 0.3, 0.1, 1.0) + pc8(1.0, -1.0, 1.0, 1.0, 0.1, 1.0, 0.3, 1.0) + pc8(0.0, 1.0, 0.5, 1.0, 0.3, 0.1, 1.0, 1.0)
    pl = colour_pl('TriangleList', (True, 'Less'))
    run([(t, 'Clear', c4(0.1, 0.1, 0.1, 1.0), True)], (dt, 'Clear', F(1.0), True),
        [Draw(pl, {0: (f32s(tri), 0)}, count=3, viewport=(F(4), F(4), F(32), F(16), F(0.25), F(0.75)), target_wh=(40, 40)),
         Draw(pl, {0: (f32s(tri), 0)}, count=3, viewport=(F(4), F(20), F(32), F(16), F(0.0), F(0.5)), scissor=(10, 20, 20, 16), target_wh=(40, 40))])
    return 'viewport_range', [to_bytes('Rgba8', t.d), to_bytes('Depth32F', dt.d)]


def scene_clipping():
    t = Tex(48, 48, 'Rgba8')
    tris = (pc8(-30.0, -30.0, 0.3, 1.0, 0.0, 0.3, 0.35, 1.0) + pc8(30.0, -25.0, 0.3, 1.0, 0.0, 0.4, 0.3, 1.0) + pc8(0.0, 40.0, 0.3, 1.0, 0.1, 0.3, 0.4, 1.0) +
            pc8(-0.9, -0.9, -0.5, 1.0, 1.0, 0.1, 0.1, 1.0) + pc8(0.9, -0.9, 1.0, 1.0, 0.1, 1.0, 0.1, 1.0) + pc8(0.0, 0.9, 0.4, 1.0, 0.1, 0.1, 1.0, 1.0) +
            pc8(-0.9, 0.1, 0.2, 1.0, 1.0, 1.0, 0.1, 1.0) + pc8(-0.1, 0.1, 0.2, 1.0, 0.1, 1.0, 1.0, 1.0) + pc8(-0.5, 0.9, 0.2, -0.5, 1.0, 0.1, 1.0, 1.0) +
            pc8(1.5, -0.5, 0.2, 1.0, 1.0, 1.0, 1.0, 1.0) + pc8(1.9, -0.5, 0.2, 1.0, 1.0, 1.0, 1.0, 1.0) + pc8(1.7, 0.5, 0.2, 1.0, 1.0, 1.0, 1.0, 1.0))
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, [Draw(colour_pl('TriangleList', None), {0: (f32s(tris), 0)}, count=12, target_wh=(48, 48))])
    return 'clipping', [to_bytes('Rgba8', t.d)]


# ---------------------------------------------------------------- compute and the forge-like scene (5.9g1b)
def f32_words(arr):
    return np.array(arr, dtype=np.float32)


class Storage:
    """The storage buffers of a compute scene: `bufs[(group, binding)]` is a float32 array; a dispatch reads them as they were and then applies its stores."""
    def __init__(self, bufs):
        self.bufs = bufs

    def binds(self):
        return Binds({0: {b: ('buf', a) for (g, b), a in self.bufs.items() if g == 0}})


def dispatch(st, shader, workgroup, groups):
    binds = st.binds()
    stores = []
    for wz in range(groups[2]):
        for wy in range(groups[1]):
            for wx in range(groups[0]):
                for lz in range(workgroup[2]):
                    for ly in range(workgroup[1]):
                        for lx in range(workgroup[0]):
                            inv = {'global_id': (wx * workgroup[0] + lx, wy * workgroup[1] + ly, wz * workgroup[2] + lz), 'local_id': (lx, ly, lz), 'workgroup_id': (wx, wy, wz)}
                            stores += shader(inv, binds)
    work = {k: a.copy() for k, a in st.bufs.items()}
    for (g, b, idx, val) in stores:
        a = work.get((g, b))
        if a is None or idx < 0 or idx * 4 + 4 > len(a):
            continue
        a[idx * 4:idx * 4 + 4] = val
    st.bufs = work


def scene_compute_buffer():
    st = Storage({(0, 0): np.zeros(256, np.float32), (0, 1): np.zeros(256, np.float32), (0, 2): np.zeros(1024, np.float32)})

    def gen(inv, b):
        g = F(float(inv['global_id'][0]))
        return [(0, 0, inv['global_id'][0], (g, g * g * F(0.5), np.sqrt(g), F(float(inv['local_id'][0]))))]

    def mix(inv, b):
        i = inv['global_id'][0]
        a, c = b.vec4(0, 0, i), b.vec4(0, 0, (i + 1) % 64)
        return [(0, 1, i, (a[0] + c[0], a[1] * c[1], a[2] - c[2], a[3] + c[3] * F(0.25)))]

    def grid(inv, b):
        x, y = inv['global_id'][0], inv['global_id'][1]
        a = b.vec4(0, 0, (x + y * 16) % 64)
        return [(0, 2, x + y * 16, (F(float(x)), F(float(y)), F(float(x * y)), a[1]))]
    dispatch(st, gen, (8, 1, 1), (8, 1, 1))
    dispatch(st, mix, (8, 1, 1), (8, 1, 1))
    dispatch(st, grid, (4, 4, 1), (4, 4, 1))
    return 'compute_buffer', [st.bufs[(0, 0)].astype('<f4').tobytes(), st.bufs[(0, 1)].astype('<f4').tobytes(), st.bufs[(0, 2)].astype('<f4').tobytes()]


def scene_compute_draw():
    t = Tex(48, 48, 'Rgba8')
    st = Storage({(0, 0): np.zeros(128, np.float32)})

    def inst(inv, b):
        i = inv['global_id'][0]
        x = (F(float(i % 4)) - F(1.5)) * F(0.4)
        y = (F(float(i // 4)) - F(1.5)) * F(0.4)
        f = F(float(i)) / F(15.0)
        return [(0, 0, 2 * i, (x, y, F(0.05) + F(0.12) * f, F(0.0))), (0, 0, 2 * i + 1, (np.sqrt(f), F(1.0) - f, F(0.3) + F(0.5) * f * f, F(1.0)))]
    dispatch(st, inst, (4, 1, 1), (4, 1, 1))
    corners = f32s([-1.0, -1.0, 1.0, -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, 1.0, 1.0])
    l2 = layout(8, 'PerVertex', [(0, 0, 'Float32x2')])

    def vs(v, b):
        p = v['attrs'][0]
        d = b.vec4(0, 0, 2 * v['instance_index'])
        c = b.vec4(0, 0, 2 * v['instance_index'] + 1)
        return (p[0] * d[2] + d[0], p[1] * d[2] + d[1], F(0.0), F(1.0)), [c]
    pl = pipeline(vs, pass_fs, [l2], 1, targets=[replace_target()])
    run([(t, 'Clear', c4(0.05, 0.05, 0.1, 1.0), True)], None, [Draw(pl, {0: (corners, 0)}, binds=st.binds(), count=6, instances=16, target_wh=(48, 48))])
    return 'compute_draw', [to_bytes('Rgba8', t.d), st.bufs[(0, 0)].astype('<f4').tobytes()]


def len2(x, y):
    return np.sqrt(x * x + y * y)


def len3(x, y, z):
    return np.sqrt((x * x + y * y) + z * z)


def fmax(a, b):
    return a if a > b else b


def fmin(a, b):
    return a if a < b else b


def fneg_abs(x):
    return -x if x < F(0) else x


# kind, cx, cy, cz, a, b, c, r, g, bl
OBJECTS = [(0, -5.2, 0.9, -1.0, 0.9, 0.0, 0.0, 0.85, 0.35, 0.30), (1, -3.4, 0.7, -2.2, 0.7, 0.7, 0.7, 0.30, 0.55, 0.85), (2, -1.6, 0.5, -0.6, 0.7, 0.3, 0.0, 0.90, 0.80, 0.30),
           (3, 0.0, 0.9, -2.4, 0.5, 0.4, 0.0, 0.35, 0.80, 0.45), (0, 1.6, 0.6, -0.7, 0.6, 0.0, 0.0, 0.80, 0.50, 0.85), (1, 3.2, 0.5, -2.0, 0.5, 0.5, 0.9, 0.85, 0.65, 0.40),
           (2, 5.0, 0.45, -0.8, 0.6, 0.25, 0.0, 0.40, 0.75, 0.80), (3, -4.4, 0.8, 1.2, 0.4, 0.4, 0.0, 0.75, 0.75, 0.40), (0, -2.2, 0.45, 1.6, 0.45, 0.0, 0.0, 0.55, 0.60, 0.90),
           (1, -0.2, 0.4, 1.4, 0.6, 0.4, 0.4, 0.90, 0.45, 0.55), (3, 2.0, 0.7, 1.5, 0.3, 0.4, 0.0, 0.45, 0.85, 0.60), (0, 4.0, 1.0, 1.4, 1.0, 0.0, 0.0, 0.85, 0.85, 0.85)]


def sdf(o, px, py, pz):
    kind = o[0]
    cx, cy, cz, a, b, c = [F(v) for v in o[1:7]]
    if kind == 0:
        return len3(px - cx, py - cy, pz - cz) - a
    if kind == 1:
        qx, qy, qz = fneg_abs(px - cx) - a, fneg_abs(py - cy) - b, fneg_abs(pz - cz) - c
        outer = len3(fmax(qx, F(0)), fmax(qy, F(0)), fmax(qz, F(0)))
        inner = fmin(fmax(fmax(qx, qy), qz), F(0))
        return outer + inner
    if kind == 2:
        qx = len2(px - cx, pz - cz) - a
        qy = py - cy
        return len2(qx, qy) - b
    dy = py - cy
    cl = -a if dy < -a else (a if dy > a else dy)
    return len3(px - cx, dy - cl, pz - cz) - b


def bake(o):
    kind = o[0]
    cx, cy, cz, a, b, c = [F(v) for v in o[1:7]]
    ex = ey = ez = a
    if kind == 1:
        ey, ez = b, c
    elif kind == 2:
        ex, ey, ez = a + b, b, a + b
    elif kind == 3:
        ex, ey, ez = b, a + b, b
    ex, ey, ez = ex + F(0.15), ey + F(0.15), ez + F(0.15)
    cmax = (F(2.0) * fmax(fmax(ex, ey), ez)) / F(10.0)
    out = []
    for i in range(10):
        px = cx + (((F(float(i)) + F(0.5)) * F(2.0)) / F(10.0) - F(1.0)) * ex
        for j in range(10):
            py = cy + (((F(float(j)) + F(0.5)) * F(2.0)) / F(10.0) - F(1.0)) * ey
            for k in range(10):
                pz = cz + (((F(float(k)) + F(0.5)) * F(2.0)) / F(10.0) - F(1.0)) * ez
                d = sdf(o, px, py, pz)
                if fneg_abs(d) < F(0.6) * cmax:
                    e = F(0.01)
                    gx = sdf(o, px + e, py, pz) - sdf(o, px - e, py, pz)
                    gy = sdf(o, px, py + e, pz) - sdf(o, px, py - e, pz)
                    gz = sdf(o, px, py, pz + e) - sdf(o, px, py, pz - e)
                    kk = F(1.0) / len3(gx, gy, gz)
                    nx, ny, nz = gx * kk, gy * kk, gz * kk
                    out += [px - d * nx, py - d * ny, pz - d * nz, F(0.65) * cmax, nx, ny, nz, F(0.0), F(o[7]), F(o[8]), F(o[9]), F(1.0)]
    return out


def surfels():
    out = []
    for i in range(40):
        for j in range(28):
            x = F(-7.0) + F(0.35) * (F(float(i)) + F(0.5))
            z = F(-5.0) + F(0.4) * (F(float(j)) + F(0.5))
            s = F(1.0) if ((i // 4) + (j // 4)) % 2 == 0 else F(0.8)
            out += [x, F(0.0), z, F(0.3), F(0.0), F(1.0), F(0.0), F(0.0), F(0.55) * s, F(0.52) * s, F(0.45) * s, F(1.0)]
    for o in OBJECTS:
        out += bake(o)
    return out


def cross3(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


def characters():
    models, tints = [], []
    headings = [(1.0, 0.0), (0.8660254, 0.5), (0.5, 0.8660254), (0.0, 1.0)]
    for i in range(64):
        gx = F(-6.0) + F(0.8) * F(float(i % 16))
        gz = F(2.6) + F(0.9) * F(float(i // 16))
        h = headings[i % 4]
        model = mat_mul(translate(gx, 0.36, gz), mat_mul(rotate_y(h[0], h[1]), scale(0.22, 0.45, 0.22)))
        models += model
        tints += [F(0.6) + F(0.4) * F(float((i * 5) % 7)) / F(6.0), F(0.6) + F(0.4) * F(float((i * 3) % 5)) / F(4.0), F(0.6) + F(0.4) * F(float((i * 2) % 3)) / F(2.0), F(1.0)]
    return models, tints


def uniforms():
    proj = perspective(2.4142137, F(320.0) / F(180.0), 0.5, 60.0)
    view = mat_mul(translate(0.0, -0.5, -13.0), rotate_x(0.8660254, 0.5))
    cam = mat_mul(proj, view)
    l = normalize3((F(0.5), F(0.8), F(0.33)))
    right = normalize3(cross3((F(0.0), F(1.0), F(0.0)), l))
    up = cross3(l, right)
    lv = [right[0], right[1], right[2], F(0.0), up[0], up[1], up[2], F(0.0), l[0], l[1], l[2], F(0.0), F(0.0), F(0.0), F(0.0), F(1.0)]
    lo = [F(0.1), F(0.0), F(0.0), F(0.0), F(0.0), F(0.1), F(0.0), F(0.0), F(0.0), F(0.0), F(-0.05), F(0.5), F(0.0), F(0.0), F(0.0), F(1.0)]
    lvp = mat_mul(lo, lv)
    return list(cam) + list(lvp) + [l[0], l[1], l[2], F(0.0)]


def scene_forge():
    sf = surfels()
    nsurf = len(sf) // 12
    models, tints = characters()
    un = f32_words(uniforms())
    arr = lambda xs: np.array(xs, dtype=np.float32)
    # the group 0 bindings: 0 storage (surfels or models), 1 the shadow map, 2 its comparison sampler, 3 the matrices, 4 the tints
    sm = Tex(128, 128, 'Depth32F')
    t, dt = Tex(320, 180, 'Rgba8'), Tex(320, 180, 'Depth32F')
    samp = {'u': 'Clamp', 'v': 'Clamp', 'filter': 'Linear', 'compare': 'LessEqual'}

    def corner(v, b):
        i = v['instance_index']
        d0, d1 = b.vec4(0, 0, 3 * i), b.vec4(0, 0, 3 * i + 1)
        n = (d1[0], d1[1], d1[2])
        up = (F(0.0), F(1.0), F(0.0)) if fneg_abs(n[1]) < F(0.9) else (F(1.0), F(0.0), F(0.0))
        t_ = normalize3(cross3(up, n))
        bb = cross3(n, t_)
        sx = F(float((v['vertex_index'] % 2) * 2 - 1))
        sy = F(float((v['vertex_index'] // 2) * 2 - 1))
        r = d0[3]
        return tuple(d0[c] + (t_[c] * sx + bb[c] * sy) * r for c in range(3))

    def surfel_shadow_vs(v, b):
        w = corner(v, b)
        return mat_vec(b.mat4(0, 3, 1), (w[0], w[1], w[2], F(1.0))), []

    def shade_vs(w, n, c, b):
        lp = mat_vec(b.mat4(0, 3, 1), (w[0], w[1], w[2], F(1.0)))
        return mat_vec(b.mat4(0, 3, 0), (w[0], w[1], w[2], F(1.0))), [n, c, (lp[0] * F(0.5) + F(0.5), F(0.5) - lp[1] * F(0.5), lp[2], F(0.0))]

    def surfel_vs(v, b):
        w = corner(v, b)
        i = v['instance_index']
        return shade_vs(w, b.vec4(0, 0, 3 * i + 1), b.vec4(0, 0, 3 * i + 2), b)

    def char_world(v, b):
        p = v['attrs'][0]
        return mat_vec(b.mat4(0, 0, v['instance_index']), (p[0], p[1], p[2], F(1.0)))

    def char_shadow_vs(v, b):
        return mat_vec(b.mat4(0, 3, 1), char_world(v, b)), []

    def char_vs(v, b):
        n = v['attrs'][1]
        w = char_world(v, b)
        return shade_vs(w, mat_vec(b.mat4(0, 0, v['instance_index']), (n[0], n[1], n[2], F(0.0))), b.vec4(0, 4, v['instance_index']), b)

    def main_fs(f, b):
        nn = f['v'][0]
        n = normalize3((nn[0], nn[1], nn[2]))
        lv = b.vec4(0, 3, 8)
        ndl = saturate((n[0] * lv[0] + n[1] * lv[1]) + n[2] * lv[2])
        sc = f['v'][2]
        sh = b.sample_compare(0, 1, 2, (sc[0], sc[1]), sc[2] - F(0.004))
        k = (F(0.25) + F(0.15) * n[1]) + F(0.75) * ndl * sh
        c = f['v'][1]
        return False, [(c[0] * k, c[1] * k, c[2] * k, F(1.0))]
    ds = (True, 'Less')
    tg = [replace_target()]
    p_ss = pipeline(surfel_shadow_vs, None, [], 0, 'TriangleStrip', 'Off', 'Ccw', [], ds)
    p_cs = pipeline(char_shadow_vs, None, [CUBE_LAYOUT], 0, 'TriangleList', 'Off', 'Ccw', [], ds)
    p_sm = pipeline(surfel_vs, main_fs, [], 3, 'TriangleStrip', 'Off', 'Ccw', tg, ds)
    p_cm = pipeline(char_vs, main_fs, [CUBE_LAYOUT], 3, 'TriangleList', 'Back', 'Ccw', tg, ds)
    b_ss = Binds({0: {0: ('buf', arr(sf)), 3: ('buf', un)}})
    b_cs = Binds({0: {0: ('buf', arr(models)), 3: ('buf', un)}})
    b_sm = Binds({0: {0: ('buf', arr(sf)), 1: ('tex', sm), 2: ('samp', samp), 3: ('buf', un)}})
    b_cm = Binds({0: {0: ('buf', arr(models)), 1: ('tex', sm), 2: ('samp', samp), 3: ('buf', un), 4: ('buf', arr(tints))}})
    cv, ci = cube_vertices(), cube_indices()
    run([], (sm, 'Clear', F(1.0), True),
        [Draw(p_ss, {}, binds=b_ss, count=4, instances=nsurf, target_wh=(128, 128)),
         Draw(p_cs, {0: (cv, 0)}, binds=b_cs, ibuf=(ci, 'U16', 0), indexed=True, count=36, instances=64, target_wh=(128, 128))])
    run([(t, 'Clear', c4(0.45, 0.6, 0.8, 1.0), True)], (dt, 'Clear', F(1.0), True),
        [Draw(p_sm, {}, binds=b_sm, count=4, instances=nsurf, target_wh=(320, 180)),
         Draw(p_cm, {0: (cv, 0)}, binds=b_cm, ibuf=(ci, 'U16', 0), indexed=True, count=36, instances=64, target_wh=(320, 180))])
    return 'forge', [to_bytes('Rgba8', t.d), to_bytes('Depth32F', sm.d)]


# ---------------------------------------------------------------- shader forms lowered last (5.9g2d): loops, match, return, dynamic indexes, discard
def falloff(d2, r):
    t = F(1.0) - d2 / (r * r)
    if t <= F(0.0):
        return F(0.0)
    return t * t


def lights_fs(f, b):
    n = int(b.f32(0, 0, 0))
    px, py = f['frag_coord'][0], f['frag_coord'][1]
    acc = [F(0.0), F(0.0), F(0.0)]
    for i in range(n):
        o = 1 + i * 6
        dx = px - b.f32(0, 0, o)
        dy = py - b.f32(0, 0, o + 1)
        w = falloff(dx * dx + dy * dy, b.f32(0, 0, o + 2))
        for c in range(3):
            acc[c] = acc[c] + w * b.f32(0, 0, o + 3 + c)
        if acc[0] >= F(1.0) and acc[1] >= F(1.0) and acc[2] >= F(1.0):
            break
    return False, [(saturate(acc[0]), saturate(acc[1]), saturate(acc[2]), F(1.0))]


LIGHTS = [5.0, 8.0, 8.0, 14.0, 1.0, 0.2, 0.1, 24.0, 10.0, 12.0, 0.1, 0.9, 0.3, 16.0, 24.0, 16.0, 0.2, 0.3, 1.0, 28.0, 28.0, 9.0, 1.0, 1.0, 0.2, 4.0, 26.0, 10.0, 0.9, 0.1, 0.9]


def blur_fs(f, b):
    x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
    s, cnt = F(0.0), F(0.0)
    for dy in range(-1, 2):
        for dx in range(-1, 2):
            sx, sy = x + dx, y + dy
            if sx < 0 or sx >= 16 or sy < 0 or sy >= 16:
                continue
            s = s + b.f32(0, 0, sy * 16 + sx)
            cnt = cnt + F(1.0)
    v = s / cnt
    return False, [(v, v * F(0.5) + F(0.25), F(1.0) - v, F(1.0))]


def blur_field():
    return [F(float((i * 5) % 11)) / F(10.0) for i in range(256)]


def material(i):
    if i == 0:
        return 'Stone'
    if i == 1 or i == 2:
        return 'Metal'
    if 3 <= i <= 5:
        return 'Glass'
    return 'Wood'


def tint(m, k):
    if m == 'Glass' and k == 0:
        return (F(0.2), F(0.6), F(0.9))
    if m == 'Metal' and k == 1:
        return (F(0.8), F(0.8), F(0.7))
    if m == 'Metal':
        return (F(0.55), F(0.55), F(0.6))
    if m == 'Stone':
        return (F(0.45), F(0.4), F(0.35))
    if m == 'Glass':
        return (F(0.1), F(0.3), F(0.5))
    w = F(0.3) + F(0.1) * F(k)
    return (w, w * F(0.6), F(0.1))


def match_fs(f, b):
    x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
    i = (x // 8 + 4 * (y // 8)) % 7
    t = tint(material(i), (x // 2) % 2)
    pal = [F(0.0), F(0.35), F(0.7), F(1.0)]
    g = F(0.5) + F(0.5) * pal[(x + y) % 4]
    return False, [(t[0] * g, t[1] * g, t[2] * g, F(1.0))]


def splat_fs(f, b):
    dx = f['frag_coord'][0] - b.f32(0, 0, 0)
    dy = f['frag_coord'][1] - b.f32(0, 0, 1)
    r = b.f32(0, 0, 2)
    a = F(1.0) - (dx * dx + dy * dy) / (r * r)
    if a < F(0.3):
        return True, []
    return False, [(b.f32(0, 0, 3) * a, b.f32(0, 0, 4) * a, b.f32(0, 0, 5) * a, F(1.0))]


SPLATS = [(18.0, 20.0, 16.0, 0.7, (1.0, 0.3, 0.2)), (30.0, 22.0, 14.0, 0.5, (0.2, 1.0, 0.3)), (24.0, 32.0, 12.0, 0.3, (0.3, 0.4, 1.0))]


def splat_quad(cx, cy, r, z):
    cx, cy, r, z = F(cx), F(cy), F(r), F(z)
    x0 = cx / F(24.0) - F(1.0) - r / F(24.0)
    x1 = cx / F(24.0) - F(1.0) + r / F(24.0)
    y0 = F(1.0) - cy / F(24.0) - r / F(24.0)
    y1 = F(1.0) - cy / F(24.0) + r / F(24.0)
    out = []
    for x, y in ((x0, y0), (x1, y0), (x0, y1), (x0, y1), (x1, y0), (x1, y1)):
        out += [x, y, z, F(1.0), F(0.0), F(0.0), F(0.0), F(0.0)]
    return f32s(out)


def splat_binds(sp):
    return Binds({0: {0: ('buf', np.array([F(sp[0]), F(sp[1]), F(sp[2]), F(sp[4][0]), F(sp[4][1]), F(sp[4][2])], dtype=np.float32))}})


def full_pass(name, w, h, fs, binds):
    t = Tex(w, h, 'Rgba8')
    pl = pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()])
    run([(t, 'Clear', c4(0, 0, 0, 1), True)], None, [Draw(pl, {0: (flat(F(-1), F(-1), F(1), F(1), v4(0, 0, 0, 0)), 0)}, binds=binds, count=6, target_wh=(w, h))])
    return name, [to_bytes('Rgba8', t.d)]


def lights_binds():
    return Binds({0: {0: ('buf', np.array([F(x) for x in LIGHTS], dtype=np.float32))}})


def blur_binds():
    return Binds({0: {0: ('buf', np.array(blur_field(), dtype=np.float32))}})


def scene_sh_lights():
    return full_pass('sh_lights', 32, 32, lights_fs, lights_binds())


def scene_sh_blur():
    return full_pass('sh_blur', 16, 16, blur_fs, blur_binds())


def scene_sh_match():
    return full_pass('sh_match', 32, 32, match_fs, Binds({}))


def scene_sh_discard():
    t, dt, st = Tex(48, 48, 'Rgba8'), Tex(48, 48, 'Depth32F'), Tex(48, 48, 'Stencil8')
    draw_pl = pipeline(pass_vs, splat_fs, [POS_COLOR], 1, targets=[replace_target()], depth=(True, 'Less'))
    never = sface('Never', 'Replace', 'Keep', 'Keep')
    mark_pl = pipeline(pass_vs, splat_fs, [POS_COLOR], 1, targets=[{'blend': None, 'mask': 0}], depth=(False, 'Always', both(never)))
    draws = []
    for pl in (draw_pl, mark_pl):
        for sp in SPLATS:
            draws.append(Draw(pl, {0: (splat_quad(sp[0], sp[1], sp[2], sp[3]), 0)}, binds=splat_binds(sp), count=6, target_wh=(48, 48), sref=9))
    run([(t, 'Clear', c4(0.05, 0.05, 0.1, 1.0), True)], (dt, 'Clear', F(1.0), True, st, 0), draws)
    return 'sh_discard', [to_bytes('Rgba8', t.d), to_bytes('Depth32F', dt.d), to_bytes('Stencil8', st.d)]


def first_square_over(n):
    for k in range(1, 64):
        if k * k > n:
            return k
    return 0


def nested(x, y):
    total = 0
    for i in range(6):
        if i == x % 3:
            continue
        j = 0
        while j < 6:
            if j > y % 5:
                break
            total += i * j + 1
            j += 1
    return total


def classify(v):
    for i in range(4):
        d = v - i
        if d == 0:
            return 100 + i
        if d == 1 or d == 2:
            continue
    return -1


def last_index(n):
    k = 0
    for i in range(n):
        k = i
    return k


def nearest(x):
    best, bd = 0, 1000
    for i in range(5):
        d = (x * 3 + i * 7) % 11
        if d < bd:
            bd = d
            best = i
    return best


def nearest_else(x):
    best, bd = 0, 1000
    for i in range(5):
        d = (x * 3 + i * 7) % 11
        if d >= bd:
            pass
        else:
            bd = d
            best = i
    return best


def bump(k):
    pts = [[F(1.0), F(2.0)], [F(3.0), F(4.0)], [F(5.0), F(6.0)]]
    pts[k % 3][0] = pts[(k + 1) % 3][1] * F(0.5)
    pts[2][1] = pts[2][1] + F(1.0)
    s = F(0.0)
    for i in range(0, k % 3 + 1):
        s = s + pts[i][0]
    p = pts[(k + 2) % 3]
    return (p[0] + p[1]) + s


def forms_fs(f, b):
    x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
    a = first_square_over(x * x + y) % 7
    n = nested(x, y)
    c = classify((x + y) % 6)
    m = c + 1 + last_index((x + y) % 7) + nearest(x + y) + 2 * nearest_else(x * y)
    return False, [(F(a) / F(6.0), F(n % 16) / F(15.0), F(m) / F(128.0), bump(x + y) / F(16.0))]


def scene_sh_forms():
    return full_pass('sh_forms', 32, 32, forms_fs, Binds({}))


# ---------------------------------------------------------------- frag_depth and float render targets (5.12j and 5.12k, game ids C19 and C20)
def ball_fs(f, b):
    dx = f['frag_coord'][0] - b.f32(0, 0, 0)
    dy = f['frag_coord'][1] - b.f32(0, 0, 1)
    r = b.f32(0, 0, 2)
    q = F(1.0) - (dx * dx + dy * dy) / (r * r)
    if q <= F(0.0):
        return True, []
    h = np.sqrt(q)
    k = F(0.25) + F(0.75) * h
    return False, [(b.f32(0, 0, 5) * k, b.f32(0, 0, 6) * k, b.f32(0, 0, 7) * k, F(1.0))], b.f32(0, 0, 3) - h * b.f32(0, 0, 4)


def ramp_fs(f, b):
    return False, [(F(0.5), F(0.5), F(0.5), F(1.0))], f['frag_coord'][0] / F(16.0) * F(1.5) - F(0.25)


# Centre, radius, depth of the centre, relief and colour of the sprites.
BALLS = [(16.0, 18.0, 13.0, 0.55, 0.3, (1.0, 0.3, 0.2)), (30.0, 24.0, 13.0, 0.45, 0.3, (0.2, 1.0, 0.3)), (22.0, 34.0, 10.0, 0.6, 0.4, (0.3, 0.4, 1.0))]


def ball_binds(sp, dz=0.0):
    return Binds({0: {0: ('buf', np.array([F(sp[0]), F(sp[1]), F(sp[2]), F(sp[3]) - F(dz) if dz else F(sp[3]), F(sp[4]), F(sp[5][0]), F(sp[5][1]), F(sp[5][2])], dtype=np.float32))}})


def scene_fd_sprites():
    t, dt, st = Tex(48, 48, 'Rgba8'), Tex(48, 48, 'Depth32F'), Tex(48, 48, 'Stencil8')
    wall_pl = pipeline(pass_vs, pass_fs, [POS_COLOR], 1, targets=[replace_target()], depth=(True, 'Less'))
    ball_pl = pipeline(pass_vs, ball_fs, [POS_COLOR], 1, targets=[replace_target()], depth=(True, 'Less'), frag_depth=True)
    face = sface('Always', 'Keep', 'Replace', 'IncClamp')
    mark_pl = pipeline(pass_vs, ball_fs, [POS_COLOR], 1, targets=[{'blend': None, 'mask': 0}], depth=(False, 'Less', both(face)), frag_depth=True)
    wall = (pc8(-1.0, -1.0, 0.2, 1.0, 0.3, 0.3, 0.35, 1.0) + pc8(1.0, -1.0, 0.9, 1.0, 0.8, 0.8, 0.7, 1.0) + pc8(-1.0, 1.0, 0.2, 1.0, 0.3, 0.3, 0.35, 1.0) +
            pc8(-1.0, 1.0, 0.2, 1.0, 0.3, 0.3, 0.35, 1.0) + pc8(1.0, -1.0, 0.9, 1.0, 0.8, 0.8, 0.7, 1.0) + pc8(1.0, 1.0, 0.9, 1.0, 0.8, 0.8, 0.7, 1.0))
    draws = [Draw(wall_pl, {0: (f32s(wall), 0)}, count=6, target_wh=(48, 48), sref=3)]
    for sp in BALLS:
        draws.append(Draw(ball_pl, {0: (splat_quad(sp[0], sp[1], sp[2], sp[3]), 0)}, binds=ball_binds(sp), count=6, target_wh=(48, 48), sref=3))
    for sp in BALLS:
        draws.append(Draw(mark_pl, {0: (splat_quad(sp[0], sp[1], sp[2], F(sp[3]) - F(0.06)), 0)}, binds=ball_binds(sp, 0.06), count=6, target_wh=(48, 48), sref=3))
    run([(t, 'Clear', c4(0.05, 0.05, 0.1, 1.0), True)], (dt, 'Clear', F(1.0), True, st, 0), draws)
    return 'fd_sprites', [to_bytes('Rgba8', t.d), to_bytes('Depth32F', dt.d), to_bytes('Stencil8', st.d)]


def scene_fd_clamped():
    outs = []
    for i, fmt in enumerate(['Depth32F', 'Depth16', 'Depth32F']):
        t, dt = Tex(16, 4, 'Rgba8'), Tex(16, 4, fmt)
        pl = pipeline(pass_vs, ramp_fs, [POS_COLOR], 1, targets=[replace_target()], depth=(True, 'Always'), frag_depth=True)
        vp = (F(0), F(0), F(16), F(4), F(0.25), F(0.75)) if i == 2 else None
        run([(t, 'Clear', c4(0, 0, 0, 1), True)], (dt, 'Clear', F(1.0), True),
            [Draw(pl, {0: (flat(F(-1), F(-1), F(1), F(1), v4(0, 0, 0, 0)), 0)}, count=6, target_wh=(16, 4), viewport=vp)])
        outs.append(to_bytes(fmt, dt.d))
    return 'fd_clamped', outs


def dist_fs(f, b):
    dx = f['frag_coord'][0] - F(8.0)
    dy = f['frag_coord'][1] - F(8.0)
    return False, [((dx * dx + dy * dy) * F(123.456) + F(0.0009765625), F(0.0), F(0.0), F(1.0))]


def accum_fs(f, b):
    x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
    prev = b.load(0, 1, x, y)
    dx = f['frag_coord'][0] - b.f32(0, 0, 0)
    dy = f['frag_coord'][1] - b.f32(0, 0, 1)
    d2 = dx * dx + dy * dy
    occ = b.sample(0, 2, 3, ((F(x) + F(0.75)) / F(16.0), (F(y) + F(0.75)) / F(16.0)))[0]
    e = b.f32(0, 0, 2) / (F(1.0) + d2 / b.f32(0, 0, 3))
    k = e / (F(1.0) + occ * F(0.001))
    return False, [(prev[0] + k * b.f32(0, 0, 4), prev[1] + k * b.f32(0, 0, 5), prev[2] + k * b.f32(0, 0, 6), prev[3] + F(1.0))]


def at_least_zero(x):
    return x if x > F(0.0) else F(0.0)


def tone_fs(f, b):
    x, y = int(f['frag_coord'][0]), int(f['frag_coord'][1])
    c = b.sample(0, 1, 3, ((F(x) + F(0.75)) / F(16.0), (F(y) + F(0.75)) / F(16.0)))
    r, g, bl = at_least_zero(c[0]), at_least_zero(c[1]), at_least_zero(c[2])
    return False, [(r / (F(1.0) + r), g / (F(1.0) + g), bl / (F(1.0) + bl), F(1.0))]


HDR_LIGHTS = [[4.0, 4.0, 300.0, 9.0, 1.0, 0.9, 0.7], [11.0, 5.0, 800.5, 4.0, 0.2, 0.4, 1.0], [8.0, 12.0, 5000.0, 2.0, 1.0, 1.0, 1.0], [2.0, 13.0, -20000.0, 6.0, 1.0, 0.5, 0.5]]


def scene_hdr_accum():
    acc = [Tex(16, 16, 'Rgba32F'), Tex(16, 16, 'Rgba32F')]
    dist, out = Tex(16, 16, 'R32F'), Tex(16, 16, 'Rgba8')
    samp = ('samp', {'u': 'Clamp', 'v': 'Clamp', 'filter': 'Linear', 'compare': None})
    vb = flat(F(-1), F(-1), F(1), F(1), v4(0, 0, 0, 0))

    def pl(fs, fmt):
        return pipeline(pass_vs, fs, [POS_COLOR], 1, targets=[replace_target()])

    def draw(fs, binds):
        return [Draw(pl(fs, None), {0: (vb, 0)}, binds=binds, count=6, target_wh=(16, 16))]
    run([(acc[0], 'Clear', v4(0, 0, 0, 0), True)], None, [])
    run([(dist, 'Clear', v4(0, 0, 0, 0), True)], None, draw(dist_fs, Binds({})))
    for k in range(4):
        src, dst = acc[k % 2], acc[(k + 1) % 2]
        buf = np.array([F(x) for x in HDR_LIGHTS[k]], dtype=np.float32)
        run([(dst, 'Clear', v4(0, 0, 0, 0), True)], None, draw(accum_fs, Binds({0: {0: ('buf', buf), 1: ('tex', src), 2: ('tex', dist), 3: samp}})))
    run([(out, 'Clear', c4(0, 0, 0, 1), True)], None, draw(tone_fs, Binds({0: {0: ('buf', np.array([F(0.0)], dtype=np.float32)), 1: ('tex', acc[0]), 2: ('tex', dist), 3: samp}})))
    return 'hdr_accum', [to_bytes('Rgba32F', acc[0].d), to_bytes('R32F', dist.d), to_bytes('Rgba8', out.d)]


# ---------------------------------------------------------------- the compiled shaders against the mirror's (5.9g2d)
def spv_cases():
    """(module name, the mirror's fragment function, the binds it reads, width, height) for every fragment shader the compiler lowers with loops, `match`,
    early `return`, dynamic indexes or `discard`."""
    cases = [('gpu_tests.scenes8.lights_fs', lights_fs, lights_binds(), 32, 32), ('gpu_tests.scenes8.blur_fs', blur_fs, blur_binds(), 16, 16),
             ('gpu_tests.scenes8.match_fs', match_fs, Binds({}), 32, 32), ('gpu_tests.scenes8.forms_fs', forms_fs, Binds({}), 32, 32)]
    for sp in SPLATS:
        cases.append(('gpu_tests.scenes8.splat_fs', splat_fs, splat_binds(sp), 48, 48))
    for sp in BALLS:
        cases.append(('gpu_tests.scenes9.ball_fs', ball_fs, ball_binds(sp), 48, 48))
    cases.append(('gpu_tests.scenes9.ramp_fs', ramp_fs, Binds({}), 16, 4))
    return cases


def spv_check(dirpath):
    """Runs every case's SPIR-V module (`DIRPATH/NAME.spv`, written by `siq shader`) at the centre of every pixel with `spv_run.py` and compares it with the
    mirror's function: the same discard decision and the same colour, bit for bit. Prints one line per case; returns the number of pixels that differ."""
    import importlib.util, os
    spec = importlib.util.spec_from_file_location('spv_run', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'spv_run.py'))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    bad = 0
    for name, fs, binds, w, h in spv_cases():
        m = mod.Module(open(os.path.join(dirpath, name + '.spv'), 'rb').read())
        bufs = {(g, b): e[1] for g, d in binds.g.items() for b, e in d.items() if e[0] == 'buf'}
        diff = killed = 0
        for y in range(h):
            for x in range(w):
                fc = (F(x) + F(0.5), F(y) + F(0.5), F(0.0), F(1.0))
                res = fs({'frag_coord': fc, 'front_facing': True, 'v': [], 'dx': [], 'dy': []}, binds)
                want_discard, want = res[0], res[1]
                got_killed, got = m.run(fc, bufs)
                if want_discard:
                    killed += 1
                    same = got_killed
                else:
                    same = (not got_killed) and tuple(got.get(0, ())) == tuple(F(c) for c in want[0])
                    if len(res) == 3:
                        # `frag_depth`: the module writes FragDepth, and the same float.
                        same = same and 'depth' in got and got['depth'] == F(res[2])
                    else:
                        same = same and 'depth' not in got
                if not same:
                    diff += 1
        bad += diff
        print('spv %s %dx%d: %d pixels, %d discarded, %d differ' % (name, w, h, w * h, killed, diff))
    return bad


def all_scenes():
    return [scene_gradient(), scene_perspective(), scene_depth('Depth32F'), scene_depth('Depth16'), scene_culling(), scene_instances(),
            scene_blend('Rgba8'), scene_blend('Rgba16F'), scene_sampling(), scene_formats(), scene_shadow(), scene_cube(), scene_crowd()] + new_scenes()


def sheets(scenes):
    """The pictures `main.sq png` writes, as name -> (width, height, RGBA bytes): the three cube frames side by side and the crowd."""
    out = {}
    for name, outs in scenes:
        if name == 'cube':
            rows = [b''.join(o[y * 256:(y + 1) * 256] for o in outs) for y in range(64)]
            out['cube'] = (192, 64, b''.join(rows))
        elif name == 'crowd':
            out['crowd'] = (96, 96, outs[0])
        elif name == 'forge':
            out['forge'] = (320, 180, outs[0])
    return out


def png_bytes(w, h, rgba):
    """A PNG of 8-bit RGBA pixels (rows from the top), filter 0, one IDAT."""
    def chunk(tag, data):
        c = struct.pack('>I', len(data)) + tag + data
        return c + struct.pack('>I', zlib.crc32(tag + data) & 0xffffffff)
    raw = b''.join(b'\x00' + rgba[y * w * 4:(y + 1) * w * 4] for y in range(h))
    return b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 6, 0, 0, 0)) + chunk(b'IDAT', zlib.compress(raw, 9)) + chunk(b'IEND', b'')


def png_decode(data):
    """The (width, height, RGBA bytes) of a non-interlaced 8-bit RGB or RGBA PNG (what `std.png` writes)."""
    assert data[:8] == b'\x89PNG\r\n\x1a\n'
    pos, idat, w, h, ctype = 8, b'', 0, 0, 6
    while pos < len(data):
        n, tag = struct.unpack('>I4s', data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + n]
        if tag == b'IHDR':
            w, h, depth, ctype, _, _, il = struct.unpack('>IIBBBBB', body)
            assert depth == 8 and il == 0 and ctype in (2, 6)
        elif tag == b'IDAT':
            idat += body
        pos += 12 + n
    bpp = 4 if ctype == 6 else 3
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev = [], bytearray(stride)
    for y in range(h):
        ft = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if ft == 1:
                line[i] = (line[i] + a) & 255
            elif ft == 2:
                line[i] = (line[i] + b) & 255
            elif ft == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif ft == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        rows.append(bytes(line))
        prev = line
    rgba = b''.join(rows) if bpp == 4 else b''.join(bytes(v for p in range(w) for v in (r[p * 3], r[p * 3 + 1], r[p * 3 + 2], 255)) for r in rows)
    return w, h, rgba


def main():
    args = sys.argv[1:]
    if args[:1] == ['png']:
        import os
        for name, (w, h, rgba) in sheets(all_scenes()).items():
            open(os.path.join(args[1], name + '.png'), 'wb').write(png_bytes(w, h, rgba))
        return
    if args[:1] == ['spv']:
        sys.exit(1 if spv_check(args[1]) else 0)
    if args[:1] == ['verify']:
        import os
        bad = 0
        for name, (w, h, rgba) in sheets(all_scenes()).items():
            gw, gh, grgba = png_decode(open(os.path.join(args[1], name + '.png'), 'rb').read())
            same = (gw, gh) == (w, h) and grgba == rgba
            print('golden %s %dx%d %s' % (name, w, h, 'matches the mirror' if same else 'DIFFERS from the mirror'))
            bad += 0 if same else 1
        sys.exit(1 if bad else 0)
    for name, outs in all_scenes():
        for i, b in enumerate(outs):
            print(line(name, i, b))


if __name__ == '__main__':
    main()
