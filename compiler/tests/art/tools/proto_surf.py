"""A second implementation of `std.surf` (5.11d) from the definitions, on the tuple trees of `proto_sdf.py`: the surfel
sampler (jittered grid, projection, de-duplication), the surface-nets mesher and the light bake, written with the same
order of floating-point operations so that the bytes agree. Not fast: it is the specification the goldens come from
(`golden_surf.py`), used on scenes of a few thousand elements.

A record is a list of 20 floats: position 0..2, normal 3..5, curvature 6, radius 7, material 8, other material 9, blend 10,
object 11, ao 12, sky 13, up 14, lights 15..18, kind 19."""
import math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto_sdf as S
import proto_noise as N

REACH = 0.75
JITTER = 0.7
SPACING = 0.6
PROJ_TOL = 0.05
MAX_MOVE = 1.2
AO_PROBES = 5
SKY_K = 6.0
MARCH_STEPS = 32


def ab(x): return -x if x < 0.0 else x
def mx(a, b): return a if a > b else b
def cl(x, lo, hi): return lo if x < lo else (hi if x > hi else x)
def rt(x): return math.sqrt(x) if x >= 0.0 else math.nan


def flo(x): return int(math.floor(x))


def unit(v):
    l = rt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2])
    if l > 1e-12:
        return (v[0] / l, v[1] / l, v[2] / l)
    return (0.0, 1.0, 0.0)


def count(lo, hi, cell):
    return int(math.ceil((hi - lo) / cell)) + 1


# ---- the scene
class Scene:
    def __init__(self):
        self.objects = []
        self.boxes = []
        self.lights = []
        self.sky = (0.0, 1.0, 0.0)
        self.reach = 0.6
        self.far = 12.0

    def add(self, t):
        self.objects.append(t)
        b = S.bounds(t)
        self.boxes.append((b[0][0], b[0][1], b[0][2], b[1][0], b[1][1], b[1][2]))
        return self

    def light(self, x, y, z, k):
        assert len(self.lights) < 4
        self.lights.append(((x, y, z), k))
        return self

    def sky_dir(self, x, y, z):
        self.sky = unit((x, y, z))
        return self

    def with_range(self, reach, far):
        self.reach = reach
        self.far = far
        return self

    def dist(self, p):
        best = 1.0e30
        for i, o in enumerate(self.objects):
            b = self.boxes[i]
            dx = mx(mx(b[0] - p[0], p[0] - b[3]), 0.0)
            dy = mx(mx(b[1] - p[1], p[1] - b[4]), 0.0)
            dz = mx(mx(b[2] - p[2], p[2] - b[5]), 0.0)
            if rt(dx * dx + dy * dy + dz * dz) < best:
                d = S.dist(o, p)
                if d < best:
                    best = d
        return best


def record(o, p, nrm, cell, obj, kind):
    h = S.hit(o, p)
    lap = S.laplacian(o, p, 0.5 * cell)
    return [p[0], p[1], p[2], nrm[0], nrm[1], nrm[2], lap * 0.5, 0.75 * cell, float(h[1]), float(h[2]), h[3], float(obj),
            1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, float(kind)]


# ---- surfels
def project(o, p, cell):
    q = p
    d = 0.0
    done = False
    i = 0
    while i < 3 and not done:
        g = S.grad(o, q)
        d = g[0]
        if ab(d) <= 0.002 * cell:
            done = True
        else:
            u = unit(g[1])
            q = (q[0] - u[0] * d, q[1] - u[1] * d, q[2] - u[2] * d)
        i += 1
    if not done:
        d = S.dist(o, q)
    dx = q[0] - p[0]
    dy = q[1] - p[1]
    dz = q[2] - p[2]
    if ab(d) <= PROJ_TOL * cell and dx * dx + dy * dy + dz * dz <= MAX_MOVE * cell * MAX_MOVE * cell:
        return q
    return None


def cand_layer(o, org, cell, nx, ny, nz, seed, bz):
    out = []
    z0 = bz * 4
    z1 = z0 + 4 if z0 + 4 < nz else nz
    by = 0
    while by * 4 < ny:
        y0 = by * 4
        y1 = y0 + 4 if y0 + 4 < ny else ny
        bx = 0
        while bx * 4 < nx:
            x0 = bx * 4
            x1 = x0 + 4 if x0 + 4 < nx else nx
            ex = float(x1 - x0)
            ey = float(y1 - y0)
            ez = float(z1 - z0)
            cx = org[0] + cell * float(x0 + x1) * 0.5
            cy = org[1] + cell * float(y0 + y1) * 0.5
            cz = org[2] + cell * float(z0 + z1) * 0.5
            dc = S.dist(o, (cx, cy, cz))
            r = 0.5 * cell * rt(ex * ex + ey * ey + ez * ez) + 0.61 * cell
            if ab(dc) <= 1.25 * (r + REACH * cell):
                for z in range(z0, z1):
                    for y in range(y0, y1):
                        for x in range(x0, x1):
                            ux = N.unit3(x, y, z, seed)
                            uy = N.unit3(x, y, z, seed + 1)
                            uz = N.unit3(x, y, z, seed + 2)
                            p = (org[0] + cell * (float(x) + 0.5 + (ux - 0.5) * JITTER),
                                 org[1] + cell * (float(y) + 0.5 + (uy - 0.5) * JITTER),
                                 org[2] + cell * (float(z) + 0.5 + (uz - 0.5) * JITTER))
                            if ab(S.dist(o, p)) <= REACH * cell:
                                q = project(o, p, cell)
                                if q is not None:
                                    out.extend(q)
            bx += 1
        by += 1
    return out


def dedup(layers, org, cell):
    out = []
    buckets = {}
    rd = SPACING * cell
    rd2 = rd * rd
    bsz = 2.0 * rd
    for l in layers:
        for i in range(0, len(l) - 2, 3):
            x, y, z = l[i], l[i + 1], l[i + 2]
            bx0 = flo((x - rd - org[0]) / bsz)
            bx1 = flo((x + rd - org[0]) / bsz)
            by0 = flo((y - rd - org[1]) / bsz)
            by1 = flo((y + rd - org[1]) / bsz)
            bz0 = flo((z - rd - org[2]) / bsz)
            bz1 = flo((z + rd - org[2]) / bsz)
            near = False
            for bz in range(bz0, bz1 + 1):
                for by in range(by0, by1 + 1):
                    for bx in range(bx0, bx1 + 1):
                        for j in buckets.get((bx, by, bz), ()):
                            dx = out[3 * j] - x
                            dy = out[3 * j + 1] - y
                            dz = out[3 * j + 2] - z
                            if dx * dx + dy * dy + dz * dz < rd2:
                                near = True
            if not near:
                key = (flo((x - org[0]) / bsz), flo((y - org[1]) / bsz), flo((z - org[2]) / bsz))
                buckets.setdefault(key, []).append(len(out) // 3)
                out.extend((x, y, z))
    return out


def lattice(o, cell):
    b = S.grow(S.bounds(o), cell)
    return b[0], count(b[0][0], b[1][0], cell), count(b[0][1], b[1][1], cell), count(b[0][2], b[1][2], cell)


def surfels(o, cell, seed, index=0):
    """The records of the surfels of one object, in order."""
    org, nx, ny, nz = lattice(o, cell)
    layers = [cand_layer(o, org, cell, nx, ny, nz, seed, bz) for bz in range((nz + 3) // 4)]
    pts = dedup(layers, org, cell)
    recs = []
    for i in range(len(pts) // 3):
        p = (pts[3 * i], pts[3 * i + 1], pts[3 * i + 2])
        nrm = unit(S.grad(o, p)[1])
        recs.append(record(o, p, nrm, cell, index, 0))
    return recs


def scene_surfels(sc, cell, seed):
    recs = []
    for i, o in enumerate(sc.objects):
        recs.extend(surfels(o, cell, seed + 7919 * i, i))
    return recs


# ---- surface nets
def mesh(o, cell, index=0):
    """(records, triangles) of one object."""
    org, nx, ny, nz = lattice(o, cell)
    data, _, _ = S.sample(o, org, cell, nx, ny, nz)

    def at(ix, iy, iz): return data[(iz * ny + iy) * nx + ix]

    cx, cy = nx - 1, ny - 1
    ids = [-1] * (cx * cy * (nz - 1))
    vp = []
    n = 0
    ex = [0, 2, 4, 6, 0, 1, 4, 5, 0, 1, 2, 3]
    ey = [1, 3, 5, 7, 2, 3, 6, 7, 4, 5, 6, 7]
    for iz in range(nz - 1):
        for iy in range(ny - 1):
            for ix in range(nx - 1):
                d = [at(ix + (c & 1), iy + ((c >> 1) & 1), iz + ((c >> 2) & 1)) for c in range(8)]
                inside = sum(1 for v in d if v < 0.0)
                if 0 < inside < 8:
                    sx = sy = sz = 0.0
                    m = 0
                    for e in range(12):
                        a, b = ex[e], ey[e]
                        if (d[a] < 0.0) != (d[b] < 0.0):
                            t = d[a] / (d[a] - d[b])
                            sx += float(ix + (a & 1)) + t * float((b & 1) - (a & 1))
                            sy += float(iy + ((a >> 1) & 1)) + t * float(((b >> 1) & 1) - ((a >> 1) & 1))
                            sz += float(iz + ((a >> 2) & 1)) + t * float(((b >> 2) & 1) - ((a >> 2) & 1))
                            m += 1
                    mf = float(m)
                    ids[iz * cx * cy + iy * cx + ix] = n
                    vp.extend((sx / mf, sy / mf, sz / mf))
                    n += 1
    recs = []
    for i in range(n):
        p0 = (org[0] + cell * vp[3 * i], org[1] + cell * vp[3 * i + 1], org[2] + cell * vp[3 * i + 2])
        g = S.grad(o, p0)
        u = unit(g[1])
        p1 = (p0[0] - u[0] * g[0], p0[1] - u[1] * g[0], p0[2] - u[2] * g[0])
        dx, dy, dz = p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]
        p = p1 if dx * dx + dy * dy + dz * dz <= 0.25 * cell * cell else p0
        nrm = unit(S.grad(o, p)[1])
        recs.append(record(o, p, nrm, cell, index, 1))

    def d2(a, b):
        dx = recs[a][0] - recs[b][0]
        dy = recs[a][1] - recs[b][1]
        dz = recs[a][2] - recs[b][2]
        return dx * dx + dy * dy + dz * dz

    def quad(out, a, q0, q1, q2, q3):
        r0 = q0
        r1 = q1 if a else q3
        r2 = q2
        r3 = q3 if a else q1
        if d2(r0, r2) <= d2(r1, r3):
            out.extend((r0, r1, r2, r0, r2, r3))
        else:
            out.extend((r1, r2, r3, r1, r3, r0))

    tris = []
    for iz in range(nz - 1):
        out = []
        if 1 <= iz <= nz - 2:
            for iy in range(1, ny - 1):
                for ix in range(nx - 1):
                    a = at(ix, iy, iz) < 0.0
                    if a != (at(ix + 1, iy, iz) < 0.0):
                        quad(out, a, ids[((iz - 1) * cy + iy - 1) * cx + ix], ids[((iz - 1) * cy + iy) * cx + ix],
                             ids[(iz * cy + iy) * cx + ix], ids[(iz * cy + iy - 1) * cx + ix])
            for iy in range(ny - 1):
                for ix in range(1, nx - 1):
                    a = at(ix, iy, iz) < 0.0
                    if a != (at(ix, iy + 1, iz) < 0.0):
                        quad(out, a, ids[((iz - 1) * cy + iy) * cx + ix - 1], ids[(iz * cy + iy) * cx + ix - 1],
                             ids[(iz * cy + iy) * cx + ix], ids[((iz - 1) * cy + iy) * cx + ix])
        if iz <= nz - 2:
            for iy in range(1, ny - 1):
                for ix in range(1, nx - 1):
                    a = at(ix, iy, iz) < 0.0
                    if a != (at(ix, iy, iz + 1) < 0.0):
                        quad(out, a, ids[(iz * cy + iy - 1) * cx + ix - 1], ids[(iz * cy + iy - 1) * cx + ix],
                             ids[(iz * cy + iy) * cx + ix], ids[(iz * cy + iy) * cx + ix - 1])
        tris.extend(out)
    return recs, tris


# ---- the bake
def march(sc, o, d, tmin, tmax, k, hit):
    t = tmin
    res = 1.0
    i = 0
    blocked = False
    while i < MARCH_STEPS and t < tmax and not blocked:
        dd = sc.dist((o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t))
        if dd < hit:
            res = 0.0
            blocked = True
        else:
            r = k * dd / t
            if r < res:
                res = r
            t += cl(dd, tmin, tmax * 0.25)
        i += 1
    return res


def bake(sc, recs):
    out = []
    for r in recs:
        b = list(r)
        px, py, pz = r[0], r[1], r[2]
        nx, ny, nz = r[3], r[4], r[5]
        rad = r[7]
        occ = 0.0
        for k in range(1, AO_PROBES + 1):
            h = sc.reach * float(k) / float(AO_PROBES)
            d = sc.dist((px + nx * h, py + ny * h, pz + nz * h))
            occ += cl((h - d) / h, 0.0, 1.0)
        b[12] = 1.0 - occ / float(AO_PROBES)
        q = (px + nx * 1.5 * rad, py + ny * 1.5 * rad, pz + nz * 1.5 * rad)
        hit = 0.25 * rad
        tmin = sc.far / 200.0
        b[14] = march(sc, q, (0.0, 1.0, 0.0), tmin, sc.far, SKY_K, hit)
        b[13] = march(sc, q, sc.sky, tmin, sc.far, SKY_K, hit)
        for j, (lp, lk) in enumerate(sc.lights):
            lx, ly, lz = lp[0] - q[0], lp[1] - q[1], lp[2] - q[2]
            ln = rt(lx * lx + ly * ly + lz * lz)
            b[15 + j] = march(sc, q, (lx / ln, ly / ln, lz / ln), tmin, ln * 0.97, lk, hit) if ln > tmin else 1.0
        out.append(b)
    return out
