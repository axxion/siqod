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
CH = {'R8': 1, 'Rg8': 2, 'Rgba8': 4, 'R16F': 1, 'Rg16F': 2, 'Rgba16F': 4, 'R32F': 1, 'Rg32F': 2, 'Rgba32F': 4, 'Depth16': 1, 'Depth32F': 1}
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
    if fmt in ('R8', 'Rg8', 'Rgba8'):
        return bytes(unorm_q(v, 255) for v in flat)
    if fmt in ('R16F', 'Rg16F', 'Rgba16F'):
        return flat.astype(np.float16).astype('<u2').tobytes() if False else np.array([np.float16(v) for v in flat], dtype=np.float16).view('<u2').tobytes()
    if fmt == 'Depth16':
        return b''.join(struct.pack('<H', unorm_q(v, 65535)) for v in flat)
    return flat.astype('<f4').tobytes()


class Tex:
    def __init__(self, w, h, fmt):
        self.w, self.h, self.fmt = w, h, fmt
        self.n = CH[fmt]
        self.d = np.zeros((h, w, self.n), dtype=np.float32)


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


def setup(dr, a, b, c):
    vp = dr['viewport']
    pts = []
    for v in (a, b, c):
        cl = v[0]
        sx = vp[0] + (cl[0] / cl[3] * F(0.5) + F(0.5)) * vp[2]
        sy = vp[1] + (F(0.5) - cl[1] / cl[3] * F(0.5)) * vp[3]
        pts.append((sx, sy))
    lim = F(67108864.0)
    for sx, sy in pts:
        for s in (sx, sy):
            if not (s * F(256) > -lim and s * F(256) < lim):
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
    return dict(x=(x0, x1, x2), y=(y0, y1, y2), area=abs(cross), box=(minx, maxx, miny, maxy), z=zs, iw=iws, v=vs, front=front,
                tl=(is_tl(x1, y1, x2, y2), is_tl(x2, y2, x0, y0), is_tl(x0, y0, x1, y1)))


class Draw:
    """A draw: the pipeline `pl` (a dict), vertex sources `vbufs` (slot -> (bytes, offset)), `ibuf` (bytes, 'U16'|'U32', offset) or None,
    `binds` (the object the shaders read), counts, viewport and scissor."""
    def __init__(self, pl, vbufs, binds=None, ibuf=None, indexed=False, count=0, instances=1, first=0, base=0, first_instance=0, viewport=None, scissor=None, cc=None, target_wh=None):
        self.pl, self.vbufs, self.binds, self.ibuf, self.indexed = pl, vbufs, binds, ibuf, indexed
        self.count, self.instances, self.first, self.base, self.first_instance = count, instances, first, base, first_instance
        w, h = target_wh
        self.viewport = viewport or (F(0), F(0), F(w), F(h), F(0), F(1))
        self.scissor = scissor or (0, 0, w, h)
        self.cc = cc or v4(0, 0, 0, 0)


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
    if pl['topology'] == 'TriangleList':
        ntri = d.count // 3
    else:
        ntri = d.count - 2 if d.count >= 3 else 0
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
        for t in range(ntri):
            if pl['topology'] == 'TriangleList':
                ks = (t * 3, t * 3 + 1, t * 3 + 2)
            elif t % 2 == 0:
                ks = (t, t + 1, t + 2)
            else:
                ks = (t, t + 2, t + 1)
            a, b, c = shade(ks[0]), shade(ks[1]), shade(ks[2])

            def outside(axis, sign):
                return all(v[0][axis] * F(sign) > v[0][3] for v in (a, b, c))
            if outside(0, 1) or outside(0, -1) or outside(1, 1) or outside(1, -1) or outside(2, 1):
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


def render_pass(colors, depth, draws):
    """`colors`: list of (Tex, load, clear vec4, store); `depth`: (Tex, load, clear, store) or None; `draws`: list of Draw. Mutates the textures."""
    w, h = (colors[0][0] if colors else depth[0]).w, (colors[0][0] if colors else depth[0]).h
    cbuf = []
    for tex, load, clear, store in colors:
        b = tex.d.copy() if load == 'Load' else np.zeros_like(tex.d)
        if load == 'Clear':
            for c in range(tex.n):
                b[:, :, c] = quantize(tex.fmt, clear[c])
        cbuf.append(b)
    dbuf = None
    if depth:
        dbuf = depth[0].d.copy() if depth[1] == 'Load' else np.full_like(depth[0].d, quantize(depth[0].fmt, depth[2]))
    frags = 0
    for d in draws:
        prims, runs = prepare(d)
        frags_before = frags
        pl = d.pl
        frag = pl['fs']
        for pr in prims:
            x, y, area = pr['x'], pr['y'], pr['area']
            area_f = F(float(area))
            minx, maxx, miny, maxy = pr['box']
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
                    z = (l0 * pr['z'][0] + l1 * pr['z'][1]) + l2 * pr['z'][2]
                    if z < d.viewport[4] or z > d.viewport[5]:
                        continue
                    zq = z
                    ds = pl['depth']
                    if ds:
                        if depth[0].fmt == 'Depth16':
                            zq = quantize('Depth16', z)
                        if not cmp_pass(ds[1], zq, dbuf[py, px, 0]):
                            continue
                    if frag is not None:
                        p0, p1, p2 = l0 * pr['iw'][0], l1 * pr['iw'][1], l2 * pr['iw'][2]
                        s = (p0 + p1) + p2
                        q0, q1, q2 = p0 / s, p1 / s, p2 / s
                        vary = []
                        for k in range(pl['varyings']):
                            a, b, c = pr['v'][0][k], pr['v'][1][k], pr['v'][2][k]
                            vary.append(vadd(vadd(vmul(a, q0), vmul(b, q1)), vmul(c, q2)))
                        fin = {'frag_coord': (F(px) + F(0.5), F(py) + F(0.5), z, s), 'front_facing': pr['front'], 'v': vary}
                        discard, outs = frag(fin, d.binds)
                        frags += 1
                        if discard:
                            continue
                        if ds and ds[0]:
                            dbuf[py, px, 0] = zq
                        for i, tg in enumerate(pl['targets']):
                            if i >= len(outs):
                                continue
                            tex = colors[i][0]
                            src = outs[i]
                            out = src
                            if tg['blend']:
                                dst = texel_b(cbuf[i], tex.n, px, py)
                                bl = tg['blend']
                                out = (blend_ch(bl[0], 0, src, dst, d.cc), blend_ch(bl[0], 1, src, dst, d.cc), blend_ch(bl[0], 2, src, dst, d.cc), blend_ch(bl[1], 3, src, dst, d.cc))
                            for c in range(tex.n):
                                if (tg['mask'] >> c) & 1:
                                    cbuf[i][py, px, c] = quantize(tex.fmt, out[c])
                    elif ds and ds[0]:
                        dbuf[py, px, 0] = zq
    for (tex, load, clear, store), b in zip(colors, cbuf):
        if store:
            tex.d = b
    if depth and depth[3]:
        depth[0].d = dbuf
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


def pipeline(vs, fs, buffers, varyings, topology='TriangleList', cull='Off', front='Ccw', targets=None, depth=None):
    return {'vs': vs, 'fs': fs, 'buffers': buffers, 'varyings': varyings, 'topology': topology, 'cull': cull, 'front': front,
            'targets': targets if targets is not None else [], 'depth': depth}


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
        te, se = self.find(g, t), self.find(g, s)
        if not te or not se:
            return (F(0),) * 4
        tex, sd = te[1], se[1]
        fw, fh = F(tex.w), F(tex.h)
        if sd['filter'] == 'Nearest':
            x = addr(sd['u'], ftoi(np.floor(uv[0] * fw)), tex.w)
            y = addr(sd['v'], ftoi(np.floor(uv[1] * fh)), tex.h)
            return texel(tex, x, y)
        px, py = uv[0] * fw - F(0.5), uv[1] * fh - F(0.5)
        flx, fly = np.floor(px), np.floor(py)
        fx, fy = px - flx, py - fly
        ix, iy = ftoi(flx), ftoi(fly)
        x0, x1 = addr(sd['u'], ix, tex.w), addr(sd['u'], ix + 1, tex.w)
        y0, y1 = addr(sd['v'], iy, tex.h), addr(sd['v'], iy + 1, tex.h)
        r0 = vadd(vmul(texel(tex, x0, y0), F(1) - fx), vmul(texel(tex, x1, y0), fx))
        r1 = vadd(vmul(texel(tex, x0, y1), F(1) - fx), vmul(texel(tex, x1, y1), fx))
        return vadd(vmul(r0, F(1) - fy), vmul(r1, fy))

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


def all_scenes():
    return [scene_gradient(), scene_perspective(), scene_depth('Depth32F'), scene_depth('Depth16'), scene_culling(), scene_instances(),
            scene_blend('Rgba8'), scene_blend('Rgba16F'), scene_sampling(), scene_formats(), scene_shadow(), scene_cube(), scene_crowd()]


def sheets(scenes):
    """The pictures `main.sq png` writes, as name -> (width, height, RGBA bytes): the three cube frames side by side and the crowd."""
    out = {}
    for name, outs in scenes:
        if name == 'cube':
            rows = [b''.join(o[y * 256:(y + 1) * 256] for o in outs) for y in range(64)]
            out['cube'] = (192, 64, b''.join(rows))
        elif name == 'crowd':
            out['crowd'] = (96, 96, outs[0])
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
