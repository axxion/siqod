"""The lines `src/sdf_lines.sq` must print for `std.sdf` (5.11c), from the Python mirror `proto_sdf.py`:

    python -I golden_sdf.py > ../expected_sdf.txt
    python -I golden_sdf.py small > ../expected_sdf_small.txt

The objects are built here with the same names as the library's builder methods, each a tuple tree of the mirror.
"""
import os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto as P
import proto_sdf as S
from golden import Split, b64, mix, H0, canon


def pos(u):
    return float(u >> 11) * 1.1102230246251565e-16 * 6.0 - 3.0


def mixf(h, r):
    return mix(h, b64(canon(r)))


def mixv(h, v):
    return mixf(mixf(mixf(h, v[0]), v[1]), v[2])


# ---- the builder methods
def sphere(r): return ('sphere', r)
def ellipsoid(a, b, c): return ('ellipsoid', (a, b, c))
def cube(a, b, c): return ('cube', (a, b, c), 0.0)
def round_box(a, b, c, r): return ('cube', (a, b, c), r)
def capsule2(a, b, ra, rb): return ('capsule', a, b, ra, rb)
def cylinder(r, hh): return ('cylinder', r, hh)
def cone(r, hh): return ('cone', r, 0.0, hh)
def frustum(r1, r2, hh): return ('cone', r1, r2, hh)
def torus(a, b): return ('torus', a, b)
def hex_prism(r, hh): return ('hex', r, hh)
def plane(n, o): return ('plane', S.unit(n), o)
def at(c, x, y, z): return ('move', (x, y, z), c)
def scale(c, s): return ('scale', s, c)
def scale_xyz(c, x, y, z): return ('stretch', (x, y, z), c)
def material(c, i): return ('mat', i, c)
def union(a, b): return ('union', a, b)
def intersect(a, b): return ('inter', a, b)
def subtract(a, b): return ('cut', a, b)
def smooth_union(a, b, k): return ('sunion', a, b, k)
def smooth_intersect(a, b, k): return ('sinter', a, b, k)
def smooth_subtract(a, b, k): return ('scut', a, b, k)
def onion(c, t): return ('onion', t, c)
def inflate(c, r): return ('round', r, c)
def displace(c, amp, freq, seed): return ('noise', amp, freq, seed, c)
def repeat(c, s): return ('repeat', s, c)
def repeat_n(c, s, n): return ('repeatn', s, n, c)
def mirror(c, axis): return ('fold', axis, c)


def rotate_x(c, a):
    cs, sn = P.cos(a), P.sin(a)
    return ('turn', ((1.0, 0.0, 0.0), (0.0, cs, -sn), (0.0, sn, cs)), c)


def rotate_y(c, a):
    cs, sn = P.cos(a), P.sin(a)
    return ('turn', ((cs, 0.0, sn), (0.0, 1.0, 0.0), (-sn, 0.0, cs)), c)


def rotate_z(c, a):
    cs, sn = P.cos(a), P.sin(a)
    return ('turn', ((cs, -sn, 0.0), (sn, cs, 0.0), (0.0, 0.0, 1.0)), c)


def prims():
    return [
        ('sphere', sphere(1.1)),
        ('ellipsoid', ellipsoid(1.3, 0.7, 0.9)),
        ('cube', cube(1.0, 0.6, 0.8)),
        ('round_box', round_box(1.0, 0.6, 0.8, 0.25)),
        ('capsule', capsule2((-1.0, -0.5, 0.2), (1.1, 0.9, -0.4), 0.5, 0.2)),
        ('cylinder', cylinder(0.9, 1.2)),
        ('cone', cone(1.1, 1.3)),
        ('frustum', frustum(1.2, 0.5, 1.0)),
        ('torus', torus(1.4, 0.4)),
        ('hex_prism', hex_prism(0.9, 0.7)),
        ('plane', plane((0.6, 0.8, 0.0), 0.3)),
    ]


def ops():
    a = at(sphere(1.0), -0.4, 0.0, 0.0)
    b = at(cube(0.8, 0.8, 0.8), 0.5, 0.2, 0.1)
    return [
        ('union', union(a, b)),
        ('intersect', intersect(a, b)),
        ('subtract', subtract(a, b)),
        ('smooth_union', smooth_union(a, b, 0.5)),
        ('smooth_union0', smooth_union(a, b, 0.0)),
        ('smooth_intersect', smooth_intersect(a, b, 0.5)),
        ('smooth_subtract', smooth_subtract(a, b, 0.5)),
        ('onion', onion(sphere(1.2), 0.2)),
        ('inflate', inflate(cube(0.8, 0.5, 0.7), 0.3)),
        ('scale', scale(a, 1.5)),
        ('scale_xyz', scale_xyz(a, 1.5, 0.7, 1.1)),
        ('rotate_x', rotate_x(cube(1.0, 0.4, 0.6), 0.7)),
        ('rotate_y', rotate_y(cube(1.0, 0.4, 0.6), 0.7)),
        ('rotate_z', rotate_z(cube(1.0, 0.4, 0.6), 0.7)),
        ('repeat', repeat(sphere(0.5), (1.5, 0.0, 2.0))),
        ('repeat_n', repeat_n(sphere(0.4), (1.2, 1.2, 0.0), (2.0, 1.0, 0.0))),
        ('mirror_x', mirror(at(sphere(0.5), 0.8, 0.3, 0.0), 0)),
        ('mirror_y', mirror(at(sphere(0.5), 0.8, 0.3, 0.0), 1)),
        ('mirror_z', mirror(at(sphere(0.5), 0.8, 0.3, 0.2), 2)),
        ('displace', displace(sphere(1.2), 0.15, 2.3, 11)),
        ('material', smooth_union(material(a, 4), material(b, 5), 0.3)),
    ]


def yurt():
    wall = material(subtract(cylinder(3.0, 1.2), cylinder(2.8, 1.3)), 1)
    roof = material(subtract(at(cone(3.6, 0.9), 0.0, 2.1, 0.0), at(cone(3.4, 0.85), 0.0, 2.05, 0.0)), 2)
    door = at(cube(0.6, 0.95, 0.8), 0.0, -0.25, 3.0)
    return smooth_subtract(union(wall, roof), door, 0.05)


def anvil():
    base = material(at(round_box(1.0, 0.35, 0.6, 0.08), 0.0, -1.0, 0.0), 1)
    waist = material(at(round_box(0.55, 0.5, 0.4, 0.05), 0.0, -0.2, 0.0), 1)
    top = material(at(round_box(1.3, 0.25, 0.65, 0.05), 0.0, 0.55, 0.0), 1)
    horn = material(at(rotate_z(cone(0.6, 0.9), -1.5707963267948966), 2.0, 0.55, 0.0), 2)
    return smooth_union(smooth_union(smooth_union(base, waist, 0.15), top, 0.12), horn, 0.1)


def bellows():
    board_t = material(at(round_box(0.8, 0.06, 0.5, 0.03), 0.0, 0.9, 0.0), 1)
    board_b = material(at(round_box(0.8, 0.06, 0.5, 0.03), 0.0, -0.9, 0.0), 1)
    folds = material(repeat_n(ellipsoid(0.7, 0.14, 0.45), (0.0, 0.3, 0.0), (0.0, 2.0, 0.0)), 2)
    nozzle = material(capsule2((0.6, 0.0, 0.0), (1.7, 0.0, 0.0), 0.2, 0.07), 3)
    return smooth_union(smooth_union(union(board_t, board_b), folds, 0.08), nozzle, 0.1)


def head():
    skull = material(ellipsoid(0.9, 1.1, 0.95), 1)
    jaw = material(at(ellipsoid(0.6, 0.5, 0.7), 0.0, -0.7, 0.25), 1)
    nose = material(at(ellipsoid(0.15, 0.3, 0.2), 0.0, -0.1, 0.95), 1)
    ears = material(mirror(at(ellipsoid(0.12, 0.3, 0.2), 0.95, 0.0, 0.0), 0), 3)
    sockets = mirror(at(sphere(0.2), 0.38, 0.2, 0.85), 0)
    h = smooth_subtract(smooth_union(smooth_union(smooth_union(skull, jaw, 0.3), nose, 0.15), ears, 0.1), sockets, 0.08)
    return displace(h, 0.03, 3.0, 7)


def silhouette(data, nx, ny, nz, axis):
    h = H0
    nu = ny if axis == 0 else nx
    nv = ny if axis == 2 else nz
    nw = nx if axis == 0 else (ny if axis == 1 else nz)
    for v in range(nv):
        for u in range(nu):
            on = 0
            for w in range(nw):
                if axis == 0:
                    d = data[(v * ny + u) * nx + w]
                elif axis == 1:
                    d = data[(v * ny + w) * nx + u]
                else:
                    d = data[(w * ny + v) * nx + u]
                if d < 0.0:
                    on = 1
            h = mix(h, on)
    return h


def lines(full=True):
    n = 400 if full else 40
    cell = 0.25 if full else 0.5
    rng = Split(77)
    pts = []
    for _ in range(n):
        a = pos(rng.next())
        b = pos(rng.next())
        c = pos(rng.next())
        pts.append((a, b, c))

    def dist_hash(t):
        h = H0
        for p in pts:
            h = mixf(h, S.dist(t, p))
        return h

    out = []
    for name, t in prims():
        out.append(f"sdf prim {name} {dist_hash(t):016x}")
    for name, t in ops():
        out.append(f"sdf op {name} {dist_hash(t):016x}")
    for name, t in [('yurt', yurt()), ('anvil', anvil()), ('bellows', bellows()), ('head', head())]:
        out.append(f"sdf {name} probes {dist_hash(t):016x}")
        h = H0
        for p in pts:
            r = S.hit(t, p)
            h = mixf(h, r[0])
            h = mix(h, r[1])
            h = mix(h, r[2])
            h = mixf(h, r[3])
        out.append(f"sdf {name} hits {h:016x}")
        h = H0
        for p in pts:
            h = mixv(h, S.normal_with(t, p, 0.001))
            g = S.grad(t, p)
            h = mixf(h, g[0])
            h = mixv(h, g[1])
            h = mixf(h, S.laplacian(t, p, 0.01))
        out.append(f"sdf {name} deriv {h:016x}")
        b = S.bounds(t)
        out.append(f"sdf {name} bounds {mixv(mixv(H0, b[0]), b[1]):016x}")
        b = S.grow(b, 0.2)
        nx = S.count(b[0][0], b[1][0], cell)
        ny = S.count(b[0][1], b[1][1], cell)
        nz = S.count(b[0][2], b[1][2], cell)
        data, blocks, skipped = S.sample(t, b[0], cell, nx, ny, nz)
        h = H0
        for d in data:
            h = mixf(h, d)
        inside = sum(1 for d in data if d < 0.0)
        out.append(f"sdf {name} field {nx}x{ny}x{nz} {h:016x} {blocks} {skipped} {inside}")
        out.append(f"sdf {name} parallel same")
        out.append(f"sdf {name} silhouette " + " ".join(f"{silhouette(data, nx, ny, nz, a):016x}" for a in range(3)))
    return out


if __name__ == '__main__':
    sys.stdout.reconfigure(newline="\n")
    print("\n".join(lines(not (len(sys.argv) > 1 and sys.argv[1] == "small"))))
