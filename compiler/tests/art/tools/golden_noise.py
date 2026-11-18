"""The lines `src/main.sq` prints for `std.noise` (5.11b), from the Python mirror `proto_noise.py`:

    python -I golden_noise.py > ../expected_noise.txt
"""
import os, struct, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto_noise as N
from golden import Split, b64, mix, H0, canon, M64


def pos(u):
    return float(u >> 11) * 1.1102230246251565e-16 * 100.0 - 50.0


def mixf(h, r):
    return mix(h, b64(canon(r)))


def lines(full=True):
    ns = 2000 if full else 100
    nv = 600 if full else 30
    nm = 10000 if full else 500
    nf = 3000 if full else 150
    nw = 96 if full else 16
    nc = 20 if full else 6
    out = []
    # hashes of integer coordinates, small, negative and past 32 bits
    rng = Split(31)
    h = H0
    for i in range(ns):
        u = rng.next()
        x = (u & 0xFFFFF) - 524288
        y = ((u >> 20) & 0xFFFFF) - 524288
        z = (u >> 40) - 8388608
        s = i % 7
        h = mix(h, N.hash1(x, s))
        h = mix(h, N.hash2(x, y, s))
        h = mix(h, N.hash3(x, y, z * 20000, s))
    out.append(f"hash {h:016x}")
    one = [('value2', lambda a, b, c, s: N.value2(a, b, s)), ('value3', N.value3),
           ('perlin2', lambda a, b, c, s: N.perlin2(a, b, s)), ('perlin3', N.perlin3),
           ('simplex2', lambda a, b, c, s: N.simplex2(a, b, s)), ('simplex3', N.simplex3),
           ('fbm2', lambda a, b, c, s: N.fbm2(a, b, s, 5)), ('fbm3', lambda a, b, c, s: N.fbm3(a, b, c, s, 4))]
    for k, (name, f) in enumerate(one):
        rng = Split(100 + k)
        h = H0
        for i in range(ns):
            a = pos(rng.next())
            b = pos(rng.next())
            c = pos(rng.next())
            h = mixf(h, f(a, b, c, i % 5))
        out.append(f"{name} {h:016x}")
    for k, (name, f) in enumerate([('voronoi2', lambda a, b, c, s: N.voronoi2(a, b, s)), ('voronoi3', N.voronoi3)]):
        rng = Split(200 + k)
        h = H0
        for i in range(nv):
            a = pos(rng.next())
            b = pos(rng.next())
            c = pos(rng.next())
            cell = f(a, b, c, i % 3)
            for v in cell[:2] + cell[3:]:
                h = mixf(h, v)
            h = mix(h, cell[2])
        out.append(f"{name} {h:016x}")
    # the streams
    m = N.Mulberry32(1)
    out.append("mulberry32 " + " ".join(str(m.next_u32()) for _ in range(5)))
    m = N.Mulberry32(123456789)
    out.append("mulberry32 " + " ".join(str(m.next_u32()) for _ in range(4)))
    m = N.Mulberry32(1)
    h = H0
    for i in range(nm):
        h = mix(h, m.next_u32())
    out.append(f"mulberry32 {nm} {h:016x}")
    m = N.Mulberry32(7)
    h = H0
    for i in range(nf):
        h = mixf(h, m.next_float())
        h = mix(h, m.below(1000))
        h = mixf(h, m.gauss())
        h = mixf(h, m.range(-3.0, 5.0))
    out.append(f"mulberry32 floats {h:016x}")
    r = N.Rng64(1)
    out.append("rng64 " + " ".join(str(r.next_u64()) for _ in range(3)))
    r = N.Rng64(-1)
    h = H0
    for i in range(nm):
        h = mix(h, r.next_u64())
    out.append(f"rng64 {nm} {h:016x}")
    r = N.Rng64(42)
    h = H0
    for i in range(nf):
        h = mixf(h, r.next_float())
        h = mix(h, r.below(1000003))
        h = mixf(h, r.gauss())
        h = mix(h, r.next_int())
        h = mix(h, r.split().next_u64())
    out.append(f"rng64 floats {h:016x}")
    # the world: a 96 by 96 terrain with its biomes, and a 20 cube of rock
    h = H0
    for gy in range(nw):
        for gx in range(nw):
            wx = float(gx)
            wy = float(gy)
            ht = N.fbm2(wx * 0.037, wy * 0.037, 7, 5)
            v = N.voronoi2(wx * 0.05, wy * 0.05, 9)
            h = mixf(h, ht)
            h = mixf(h, v[0])
            h = mixf(h, v[1])
            h = mix(h, v[2])
    out.append(f"world2d {h:016x}")
    h = H0
    for gz in range(nc):
        for gy in range(nc):
            for gx in range(nc):
                a = float(gx) * 0.21
                b = float(gy) * 0.21
                c = float(gz) * 0.21
                h = mixf(h, N.simplex3(a, b, c, 3))
                v = N.voronoi3(a, b, c, 5)
                h = mixf(h, v[0])
                h = mixf(h, v[1])
                h = mix(h, v[2])
    out.append(f"world3d {h:016x}")
    return out


if __name__ == '__main__':
    print("\n".join(lines(not (len(sys.argv) > 1 and sys.argv[1] == "small"))))
