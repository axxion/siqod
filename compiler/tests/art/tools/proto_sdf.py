"""A Python mirror of `std.sdf` (5.11c), written from the definitions of the primitives (Quilez's distance functions and
the polynomial smooth minimum) and not from the Siqod source: a tree of tuples evaluated by one function, on CPython floats.
It makes the same floating-point operations in the same order as the library (`+ - * /`, `sqrt` and the deterministic
`sin`, `cos` of `proto.py` and the Perlin noise of `proto_noise.py`), so the two agree to the bit.

A node is a tuple whose first item names it: ('sphere', r), ('ellipsoid', (a, b, c)), ('cube', (hx, hy, hz), r),
('capsule', a, b, ra, rb), ('cylinder', r, hh), ('cone', r1, r2, hh), ('torus', R, r), ('hex', r, hh),
('plane', n, offset), ('move', v, c), ('turn', m, c) (m: three columns, the matrix that takes a point to the object's
frame), ('scale', s, c), ('stretch', v, c), ('mat', id, c), ('union', a, b), ('inter', a, b), ('cut', a, b),
('sunion', a, b, k), ('sinter', a, b, k), ('scut', a, b, k), ('onion', t, c), ('round', r, c),
('noise', amp, freq, seed, c), ('repeat', s, c), ('repeatn', s, n, c), ('fold', axis, c).
"""
import math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto as P
import proto_noise as N

BIG = 1000000000.0
sqrt = math.sqrt


def mn(a, b):
    return a if a < b else b


def mx(a, b):
    return a if a > b else b


def ab(x):
    return -x if x < 0.0 else x


def cl(x, lo, hi):
    return lo if x < lo else (hi if x > hi else x)


def rt(x):
    return sqrt(x) if x >= 0.0 else math.nan


def len2(x, y):
    return rt(x * x + y * y)


def len3(x, y, z):
    return rt(x * x + y * y + z * z)


def smin(a, b, k):
    if k <= 0.0:
        return mn(a, b)
    h = cl(0.5 + 0.5 * (b - a) / k, 0.0, 1.0)
    return b + (a - b) * h - k * h * (1.0 - h)


def smax(a, b, k):
    return -smin(-a, -b, k)


def unit(v):
    l = len3(*v)
    if l > 0.0 and l - l == 0.0:
        return (v[0] / l, v[1] / l, v[2] / l)
    return (0.0, 1.0, 0.0)


def d_ellipsoid(p, r):
    k0 = len3(p[0] / r[0], p[1] / r[1], p[2] / r[2])
    k1 = len3(p[0] / (r[0] * r[0]), p[1] / (r[1] * r[1]), p[2] / (r[2] * r[2]))
    if k1 < 1e-9:
        return -mn(r[0], mn(r[1], r[2]))
    return k0 * (k0 - 1.0) / k1


def d_cube(p, h, r):
    qx = ab(p[0]) - h[0] + r
    qy = ab(p[1]) - h[1] + r
    qz = ab(p[2]) - h[2] + r
    return len3(mx(qx, 0.0), mx(qy, 0.0), mx(qz, 0.0)) + mn(mx(qx, mx(qy, qz)), 0.0) - r


def d_capsule(p, a, b, ra, rb):
    px, py, pz = p[0] - a[0], p[1] - a[1], p[2] - a[2]
    dx, dy, dz = b[0] - a[0], b[1] - a[1], b[2] - a[2]
    dd = dx * dx + dy * dy + dz * dz
    t = 0.0 if dd < 1e-18 else (px * dx + py * dy + pz * dz) / dd
    h = cl(t, 0.0, 1.0)
    return len3(px - dx * h, py - dy * h, pz - dz * h) - (ra + (rb - ra) * h)


def d_cylinder(p, r, hh):
    dx = len2(p[0], p[2]) - r
    dy = ab(p[1]) - hh
    return mn(mx(dx, dy), 0.0) + len2(mx(dx, 0.0), mx(dy, 0.0))


def d_cone(p, r1, r2, hh):
    qx = len2(p[0], p[2])
    qy = p[1]
    k2x = r2 - r1
    k2y = 2.0 * hh
    cax = qx - mn(qx, r1 if qy < 0.0 else r2)
    cay = ab(qy) - hh
    kk = k2x * k2x + k2y * k2y
    t = cl(((r2 - qx) * k2x + (hh - qy) * k2y) / kk, 0.0, 1.0)
    cbx = qx - r2 + k2x * t
    cby = qy - hh + k2y * t
    s = -1.0 if (cbx < 0.0 and cay < 0.0) else 1.0
    return s * rt(mn(cax * cax + cay * cay, cbx * cbx + cby * cby))


def d_torus(p, big, small):
    q = len2(p[0], p[2]) - big
    return rt(q * q + p[1] * p[1]) - small


def d_hex(p, r, hh):
    kx, ky, kz = -0.8660254037844386, 0.5, 0.5773502691896258
    px, py, pz = ab(p[0]), ab(p[2]), ab(p[1])
    m = mn(kx * px + ky * py, 0.0)
    px = px - 2.0 * m * kx
    py = py - 2.0 * m * ky
    d1 = len2(px - cl(px, -kz * r, kz * r), py - r) * (1.0 if py > r else -1.0)
    d2 = pz - hh
    return mn(mx(d1, d2), 0.0) + len2(mx(d1, 0.0), mx(d2, 0.0))


def d_plane(p, n, o):
    return p[0] * n[0] + p[1] * n[1] + p[2] * n[2] - o


def matmul(m, p):
    # column-major columns m[0], m[1], m[2]: the Siqod product adds the three scaled columns left to right
    return (m[0][0] * p[0] + m[1][0] * p[1] + m[2][0] * p[2],
            m[0][1] * p[0] + m[1][1] * p[1] + m[2][1] * p[2],
            m[0][2] * p[0] + m[1][2] * p[1] + m[2][2] * p[2])


def transpose(m):
    return ((m[0][0], m[1][0], m[2][0]), (m[0][1], m[1][1], m[2][1]), (m[0][2], m[1][2], m[2][2]))


def cell(x, s):
    return float(math.floor(x / s + 0.5))


def rep(x, s):
    return x - s * cell(x, s) if s > 0.0 else x


def rep_n(x, s, n):
    return x - s * cl(cell(x, s), -n, n) if s > 0.0 else x


def nudge(p, a):
    if a == 0:
        return (ab(p[0]), p[1], p[2])
    if a == 1:
        return (p[0], ab(p[1]), p[2])
    return (p[0], p[1], ab(p[2]))


def dist(t, p):
    k = t[0]
    if k == 'sphere':
        return len3(*p) - t[1]
    if k == 'ellipsoid':
        return d_ellipsoid(p, t[1])
    if k == 'cube':
        return d_cube(p, t[1], t[2])
    if k == 'capsule':
        return d_capsule(p, t[1], t[2], t[3], t[4])
    if k == 'cylinder':
        return d_cylinder(p, t[1], t[2])
    if k == 'cone':
        return d_cone(p, t[1], t[2], t[3])
    if k == 'torus':
        return d_torus(p, t[1], t[2])
    if k == 'hex':
        return d_hex(p, t[1], t[2])
    if k == 'plane':
        return d_plane(p, t[1], t[2])
    if k == 'move':
        v = t[1]
        return dist(t[2], (p[0] - v[0], p[1] - v[1], p[2] - v[2]))
    if k == 'turn':
        return dist(t[2], matmul(t[1], p))
    if k == 'scale':
        s = t[1]
        return dist(t[2], (p[0] / s, p[1] / s, p[2] / s)) * s
    if k == 'stretch':
        v = t[1]
        return dist(t[2], (p[0] / v[0], p[1] / v[1], p[2] / v[2])) * mn(v[0], mn(v[1], v[2]))
    if k == 'mat':
        return dist(t[2], p)
    if k == 'union':
        return mn(dist(t[1], p), dist(t[2], p))
    if k == 'inter':
        return mx(dist(t[1], p), dist(t[2], p))
    if k == 'cut':
        return mx(dist(t[1], p), -dist(t[2], p))
    if k == 'sunion':
        return smin(dist(t[1], p), dist(t[2], p), t[3])
    if k == 'sinter':
        return smax(dist(t[1], p), dist(t[2], p), t[3])
    if k == 'scut':
        return smax(dist(t[1], p), -dist(t[2], p), t[3])
    if k == 'onion':
        return ab(dist(t[2], p)) - t[1]
    if k == 'round':
        return dist(t[2], p) - t[1]
    if k == 'noise':
        amp, freq, seed = t[1], t[2], t[3]
        return dist(t[4], p) + amp * N.perlin3(p[0] * freq, p[1] * freq, p[2] * freq, seed)
    if k == 'repeat':
        s = t[1]
        return dist(t[2], (rep(p[0], s[0]), rep(p[1], s[1]), rep(p[2], s[2])))
    if k == 'repeatn':
        s, n = t[1], t[2]
        return dist(t[3], (rep_n(p[0], s[0], n[0]), rep_n(p[1], s[1], n[1]), rep_n(p[2], s[2], n[2])))
    if k == 'fold':
        return dist(t[2], nudge(p, t[1]))
    raise ValueError(k)


# ---- materials: a hit is (d, mat, other, blend)

def blend(x, y, k, is_max, neg_b):
    by = -y[0] if neg_b else y[0]
    my = y[1]
    if k <= 0.0:
        take_x = (x[0] >= by) if is_max else (x[0] <= by)
        return x if take_x else (by, my, y[2], y[3])
    d = smax(x[0], by, k) if is_max else smin(x[0], by, k)
    hx = cl(0.5 + 0.5 * (x[0] - by) / k, 0.0, 1.0) if is_max else cl(0.5 + 0.5 * (by - x[0]) / k, 0.0, 1.0)
    if hx >= 0.5:
        return (d, x[1], my, 1.0 - hx)
    return (d, my, x[1], hx)


def hit(t, p):
    k = t[0]
    if k == 'move':
        v = t[1]
        return hit(t[2], (p[0] - v[0], p[1] - v[1], p[2] - v[2]))
    if k == 'turn':
        return hit(t[2], matmul(t[1], p))
    if k == 'scale':
        s = t[1]
        h = hit(t[2], (p[0] / s, p[1] / s, p[2] / s))
        return (h[0] * s, h[1], h[2], h[3])
    if k == 'stretch':
        v = t[1]
        h = hit(t[2], (p[0] / v[0], p[1] / v[1], p[2] / v[2]))
        return (h[0] * mn(v[0], mn(v[1], v[2])), h[1], h[2], h[3])
    if k == 'mat':
        return (dist(t[2], p), t[1], t[1], 0.0)
    if k == 'union':
        x, y = hit(t[1], p), hit(t[2], p)
        return x if x[0] <= y[0] else y
    if k == 'inter':
        x, y = hit(t[1], p), hit(t[2], p)
        return x if x[0] >= y[0] else y
    if k == 'cut':
        x, y = hit(t[1], p), hit(t[2], p)
        return (-y[0], y[1], y[2], y[3]) if -y[0] > x[0] else x
    if k == 'sunion':
        return blend(hit(t[1], p), hit(t[2], p), t[3], False, False)
    if k == 'sinter':
        return blend(hit(t[1], p), hit(t[2], p), t[3], True, False)
    if k == 'scut':
        return blend(hit(t[1], p), hit(t[2], p), t[3], True, True)
    if k == 'onion':
        h = hit(t[2], p)
        return (ab(h[0]) - t[1], h[1], h[2], h[3])
    if k == 'round':
        h = hit(t[2], p)
        return (h[0] - t[1], h[1], h[2], h[3])
    if k == 'noise':
        h = hit(t[4], p)
        return (h[0] + t[1] * N.perlin3(p[0] * t[2], p[1] * t[2], p[2] * t[2], t[3]), h[1], h[2], h[3])
    if k == 'repeat':
        s = t[1]
        return hit(t[2], (rep(p[0], s[0]), rep(p[1], s[1]), rep(p[2], s[2])))
    if k == 'repeatn':
        s, n = t[1], t[2]
        return hit(t[3], (rep_n(p[0], s[0], n[0]), rep_n(p[1], s[1], n[1]), rep_n(p[2], s[2], n[2])))
    if k == 'fold':
        return hit(t[2], nudge(p, t[1]))
    return (dist(t, p), 0, 0, 0.0)


# ---- normals, gradients, curvature

def normal_with(t, p, e):
    gx = dist(t, (p[0] + e, p[1], p[2])) - dist(t, (p[0] - e, p[1], p[2]))
    gy = dist(t, (p[0], p[1] + e, p[2])) - dist(t, (p[0], p[1] - e, p[2]))
    gz = dist(t, (p[0], p[1], p[2] + e)) - dist(t, (p[0], p[1], p[2] - e))
    return unit((gx, gy, gz))


def laplacian(t, p, e):
    c = dist(t, p)
    s = (dist(t, (p[0] + e, p[1], p[2])) + dist(t, (p[0] - e, p[1], p[2])) + dist(t, (p[0], p[1] + e, p[2]))
         + dist(t, (p[0], p[1] - e, p[2])) + dist(t, (p[0], p[1], p[2] + e)) + dist(t, (p[0], p[1], p[2] - e)) - 6.0 * c)
    return s / (e * e)


def neg3(g):
    return (-g[0], -g[1], -g[2])


def smooth_grad(x, y, k, is_max):
    if k <= 0.0:
        take_x = (x[0] >= y[0]) if is_max else (x[0] <= y[0])
        return x if take_x else y
    d = smax(x[0], y[0], k) if is_max else smin(x[0], y[0], k)
    h = cl(0.5 + 0.5 * (x[0] - y[0]) / k, 0.0, 1.0) if is_max else cl(0.5 + 0.5 * (y[0] - x[0]) / k, 0.0, 1.0)
    return (d, (x[1][0] * h + y[1][0] * (1.0 - h), x[1][1] * h + y[1][1] * (1.0 - h), x[1][2] * h + y[1][2] * (1.0 - h)))


def box_grad(p, h, r):
    qx, qy, qz = ab(p[0]) - h[0] + r, ab(p[1]) - h[1] + r, ab(p[2]) - h[2] + r
    wx, wy, wz = mx(qx, 0.0), mx(qy, 0.0), mx(qz, 0.0)
    l = len3(wx, wy, wz)
    sx = -1.0 if p[0] < 0.0 else 1.0
    sy = -1.0 if p[1] < 0.0 else 1.0
    sz = -1.0 if p[2] < 0.0 else 1.0
    d = l + mn(mx(qx, mx(qy, qz)), 0.0) - r
    if l > 0.0:
        return (d, (sx * wx / l, sy * wy / l, sz * wz / l))
    if qx >= qy and qx >= qz:
        return (d, (sx, 0.0, 0.0))
    if qy >= qz:
        return (d, (0.0, sy, 0.0))
    return (d, (0.0, 0.0, sz))


def grad(t, p):
    k = t[0]
    if k == 'sphere':
        l = len3(*p)
        g = (p[0] / l, p[1] / l, p[2] / l) if l > 1e-12 else (0.0, 1.0, 0.0)
        return (l - t[1], g)
    if k == 'plane':
        return (d_plane(p, t[1], t[2]), t[1])
    if k == 'cube':
        return box_grad(p, t[1], t[2])
    if k == 'move':
        v = t[1]
        return grad(t[2], (p[0] - v[0], p[1] - v[1], p[2] - v[2]))
    if k == 'turn':
        q = grad(t[2], matmul(t[1], p))
        return (q[0], matmul(transpose(t[1]), q[1]))
    if k == 'scale':
        s = t[1]
        q = grad(t[2], (p[0] / s, p[1] / s, p[2] / s))
        return (q[0] * s, q[1])
    if k == 'mat':
        return grad(t[2], p)
    if k == 'union':
        x, y = grad(t[1], p), grad(t[2], p)
        return x if x[0] <= y[0] else y
    if k == 'inter':
        x, y = grad(t[1], p), grad(t[2], p)
        return x if x[0] >= y[0] else y
    if k == 'cut':
        x, y = grad(t[1], p), grad(t[2], p)
        return (-y[0], neg3(y[1])) if -y[0] > x[0] else x
    if k == 'sunion':
        return smooth_grad(grad(t[1], p), grad(t[2], p), t[3], False)
    if k == 'sinter':
        return smooth_grad(grad(t[1], p), grad(t[2], p), t[3], True)
    if k == 'scut':
        y = grad(t[2], p)
        return smooth_grad(grad(t[1], p), (-y[0], neg3(y[1])), t[3], True)
    if k == 'round':
        q = grad(t[2], p)
        return (q[0] - t[1], q[1])
    if k == 'onion':
        q = grad(t[2], p)
        if q[0] < 0.0:
            return (-q[0] - t[1], neg3(q[1]))
        return (q[0] - t[1], q[1])
    if k == 'repeat':
        s = t[1]
        return grad(t[2], (rep(p[0], s[0]), rep(p[1], s[1]), rep(p[2], s[2])))
    if k == 'repeatn':
        s, n = t[1], t[2]
        return grad(t[3], (rep_n(p[0], s[0], n[0]), rep_n(p[1], s[1], n[1]), rep_n(p[2], s[2], n[2])))
    if k == 'fold':
        q = grad(t[2], nudge(p, t[1]))
        a = t[1]
        if a == 0 and p[0] < 0.0:
            return (q[0], (-q[1][0], q[1][1], q[1][2]))
        if a == 1 and p[1] < 0.0:
            return (q[0], (q[1][0], -q[1][1], q[1][2]))
        if a == 2 and p[2] < 0.0:
            return (q[0], (q[1][0], q[1][1], -q[1][2]))
        return q
    e = 0.0001
    return (dist(t, p), ((dist(t, (p[0] + e, p[1], p[2])) - dist(t, (p[0] - e, p[1], p[2]))) / (2.0 * e),
                         (dist(t, (p[0], p[1] + e, p[2])) - dist(t, (p[0], p[1] - e, p[2]))) / (2.0 * e),
                         (dist(t, (p[0], p[1], p[2] + e)) - dist(t, (p[0], p[1], p[2] - e))) / (2.0 * e)))


# ---- bounds: ((lox, loy, loz), (hix, hiy, hiz))

def grow(b, r):
    return ((b[0][0] - r, b[0][1] - r, b[0][2] - r), (b[1][0] + r, b[1][1] + r, b[1][2] + r))


def merge(a, b):
    return ((mn(a[0][0], b[0][0]), mn(a[0][1], b[0][1]), mn(a[0][2], b[0][2])),
            (mx(a[1][0], b[1][0]), mx(a[1][1], b[1][1]), mx(a[1][2], b[1][2])))


def overlap(a, b):
    return ((mx(a[0][0], b[0][0]), mx(a[0][1], b[0][1]), mx(a[0][2], b[0][2])),
            (mn(a[1][0], b[1][0]), mn(a[1][1], b[1][1]), mn(a[1][2], b[1][2])))


def turned_bounds(m, b):
    lo = (BIG, BIG, BIG)
    hi = (-BIG, -BIG, -BIG)
    for i in range(8):
        c = matmul(m, (b[0][0] if i % 2 == 0 else b[1][0], b[0][1] if (i // 2) % 2 == 0 else b[1][1],
                       b[0][2] if i // 4 == 0 else b[1][2]))
        lo = (mn(lo[0], c[0]), mn(lo[1], c[1]), mn(lo[2], c[2]))
        hi = (mx(hi[0], c[0]), mx(hi[1], c[1]), mx(hi[2], c[2]))
    return (lo, hi)


def bounds(t):
    k = t[0]
    if k == 'sphere':
        r = t[1]
        return ((-r, -r, -r), (r, r, r))
    if k == 'ellipsoid':
        r = t[1]
        return ((-r[0], -r[1], -r[2]), r)
    if k == 'cube':
        h = t[1]
        return ((-h[0], -h[1], -h[2]), h)
    if k == 'capsule':
        a, b = t[1], t[2]
        r = mx(t[3], t[4])
        return ((mn(a[0], b[0]) - r, mn(a[1], b[1]) - r, mn(a[2], b[2]) - r),
                (mx(a[0], b[0]) + r, mx(a[1], b[1]) + r, mx(a[2], b[2]) + r))
    if k == 'cylinder':
        r, hh = t[1], t[2]
        return ((-r, -hh, -r), (r, hh, r))
    if k == 'cone':
        r = mx(t[1], t[2])
        hh = t[3]
        return ((-r, -hh, -r), (r, hh, r))
    if k == 'torus':
        r = t[1] + t[2]
        return ((-r, -t[2], -r), (r, t[2], r))
    if k == 'hex':
        c = t[1] * 1.1547005383792517
        return ((-c, -t[2], -c), (c, t[2], c))
    if k == 'plane':
        return ((-BIG, -BIG, -BIG), (BIG, BIG, BIG))
    if k == 'move':
        b, v = bounds(t[2]), t[1]
        return ((b[0][0] + v[0], b[0][1] + v[1], b[0][2] + v[2]), (b[1][0] + v[0], b[1][1] + v[1], b[1][2] + v[2]))
    if k == 'turn':
        return turned_bounds(transpose(t[1]), bounds(t[2]))
    if k == 'scale':
        b, s = bounds(t[2]), t[1]
        return ((b[0][0] * s, b[0][1] * s, b[0][2] * s), (b[1][0] * s, b[1][1] * s, b[1][2] * s))
    if k == 'stretch':
        b, v = bounds(t[2]), t[1]
        return ((b[0][0] * v[0], b[0][1] * v[1], b[0][2] * v[2]), (b[1][0] * v[0], b[1][1] * v[1], b[1][2] * v[2]))
    if k == 'mat':
        return bounds(t[2])
    if k == 'union':
        return merge(bounds(t[1]), bounds(t[2]))
    if k == 'inter':
        return overlap(bounds(t[1]), bounds(t[2]))
    if k == 'cut':
        return bounds(t[1])
    if k == 'sunion':
        return grow(merge(bounds(t[1]), bounds(t[2])), mx(t[3], 0.0) * 0.25)
    if k == 'sinter':
        return overlap(bounds(t[1]), bounds(t[2]))
    if k == 'scut':
        return bounds(t[1])
    if k == 'onion' or k == 'round':
        return grow(bounds(t[2]), t[1])
    if k == 'noise':
        return grow(bounds(t[4]), ab(t[1]))
    if k == 'repeat':
        b, s = bounds(t[2]), t[1]
        return (tuple(-BIG if s[i] > 0.0 else b[0][i] for i in range(3)), tuple(BIG if s[i] > 0.0 else b[1][i] for i in range(3)))
    if k == 'repeatn':
        b, s, n = bounds(t[3]), t[1], t[2]
        e = [s[i] * n[i] if s[i] > 0.0 else 0.0 for i in range(3)]
        return ((b[0][0] - e[0], b[0][1] - e[1], b[0][2] - e[2]), (b[1][0] + e[0], b[1][1] + e[1], b[1][2] + e[2]))
    if k == 'fold':
        b, a = bounds(t[2]), t[1]
        m = [mx(ab(b[0][i]), ab(b[1][i])) for i in range(3)]
        return (tuple(-m[i] if a == i else b[0][i] for i in range(3)), tuple(m[i] if a == i else b[1][i] for i in range(3)))
    raise ValueError(k)


# ---- the grid with blocks skipped

def count(lo, hi, cell_):
    return int(math.ceil((hi - lo) / cell_)) + 1


def sample(t, o, cell_, nx, ny, nz):
    """The data (x fastest), the blocks and the skipped blocks."""
    data = [0.0] * (nx * ny * nz)
    blocks = skipped = 0
    for bz in range((nz + 3) // 4):
        z0 = bz * 4
        z1 = z0 + 4 if z0 + 4 < nz else nz
        zl = z1 - z0
        for by in range((ny + 3) // 4):
            y0 = by * 4
            y1 = y0 + 4 if y0 + 4 < ny else ny
            for bx in range((nx + 3) // 4):
                x0 = bx * 4
                x1 = x0 + 4 if x0 + 4 < nx else nx
                blocks += 1
                cx = float(x0 + x1 - 1) * 0.5
                cy = float(y0 + y1 - 1) * 0.5
                cz = float(z0 + z1 - 1) * 0.5
                dc = dist(t, (o[0] + cell_ * cx, o[1] + cell_ * cy, o[2] + cell_ * cz))
                ex, ey, ez = float(x1 - x0 - 1), float(y1 - y0 - 1), float(zl - 1)
                r = 0.5 * cell_ * rt(ex * ex + ey * ey + ez * ez)
                skip = ab(dc) > r * 1.25
                if skip:
                    skipped += 1
                for z in range(z0, z1):
                    for y in range(y0, y1):
                        for x in range(x0, x1):
                            data[(z * ny + y) * nx + x] = dc if skip else dist(
                                t, (o[0] + cell_ * float(x), o[1] + cell_ * float(y), o[2] + cell_ * float(z)))
    return data, blocks, skipped
