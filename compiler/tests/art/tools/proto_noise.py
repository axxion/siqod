"""Python mirror of `compiler/std/noise.sq` (IEEE doubles, integers masked to 32 and 64 bits): the goldens of the
noise tests are computed here, independently of the library, and the library must give the same bits."""
import math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto as P

M32 = 0xFFFFFFFF
M64 = (1 << 64) - 1


def pcg(v):
    state = (v * 747796405 + 2891336453) & M32
    shift = (state >> 28) + 4
    word = (((state >> shift) ^ state) * 277803737) & M32
    return (word >> 22) ^ word


def u32(v):
    return v & M32


def hash1(x, seed):
    return pcg((pcg(u32(seed)) + u32(x)) & M32)


def hash2(x, y, seed):
    a = pcg((pcg(u32(seed)) + u32(x)) & M32)
    return pcg((a + u32(y)) & M32)


def hash3(x, y, z, seed):
    a = pcg((pcg(u32(seed)) + u32(x)) & M32)
    b = pcg((a + u32(y)) & M32)
    return pcg((b + u32(z)) & M32)


def unit2(x, y, seed):
    return float(hash2(x, y, seed)) * 2.3283064365386963e-10


def unit3(x, y, z, seed):
    return float(hash3(x, y, z, seed)) * 2.3283064365386963e-10


def cell(x):
    f = float(math.floor(x)) if x - x == 0.0 else x
    if f >= -1125899906842624.0 and f <= 1125899906842624.0:
        return int(f)
    return 0


def fade(t):
    return t * t * t * (t * (t * 6.0 - 15.0) + 10.0)


def lerp(a, b, t):
    return a + (b - a) * t


def value2(x, y, seed):
    ix = cell(x)
    iy = cell(y)
    fx = x - float(ix)
    fy = y - float(iy)
    u = fade(fx)
    v = fade(fy)
    a = unit2(ix, iy, seed)
    b = unit2(ix + 1, iy, seed)
    c = unit2(ix, iy + 1, seed)
    d = unit2(ix + 1, iy + 1, seed)
    return lerp(lerp(a, b, u), lerp(c, d, u), v)


def value3(x, y, z, seed):
    ix = cell(x)
    iy = cell(y)
    iz = cell(z)
    u = fade(x - float(ix))
    v = fade(y - float(iy))
    w = fade(z - float(iz))
    a = lerp(unit3(ix, iy, iz, seed), unit3(ix + 1, iy, iz, seed), u)
    b = lerp(unit3(ix, iy + 1, iz, seed), unit3(ix + 1, iy + 1, iz, seed), u)
    c = lerp(unit3(ix, iy, iz + 1, seed), unit3(ix + 1, iy, iz + 1, seed), u)
    d = lerp(unit3(ix, iy + 1, iz + 1, seed), unit3(ix + 1, iy + 1, iz + 1, seed), u)
    return lerp(lerp(a, b, v), lerp(c, d, v), w)


def grad2(h, x, y):
    k = h & 7
    s = 0.7071067811865476
    return [x, -x, y, -y, s * (x + y), s * (y - x), s * (x - y), -s * (x + y)][k]


def grad3(h, x, y, z):
    k = (h & 15) % 12
    return [x + y, y - x, x - y, -x - y, x + z, z - x, x - z, -x - z, y + z, z - y, y - z, -y - z][k]


def perlin2(x, y, seed):
    ix = cell(x)
    iy = cell(y)
    fx = x - float(ix)
    fy = y - float(iy)
    u = fade(fx)
    v = fade(fy)
    a = grad2(hash2(ix, iy, seed), fx, fy)
    b = grad2(hash2(ix + 1, iy, seed), fx - 1.0, fy)
    c = grad2(hash2(ix, iy + 1, seed), fx, fy - 1.0)
    d = grad2(hash2(ix + 1, iy + 1, seed), fx - 1.0, fy - 1.0)
    return 1.4142135623730951 * lerp(lerp(a, b, u), lerp(c, d, u), v)


def perlin3(x, y, z, seed):
    ix = cell(x)
    iy = cell(y)
    iz = cell(z)
    fx = x - float(ix)
    fy = y - float(iy)
    fz = z - float(iz)
    u = fade(fx)
    v = fade(fy)
    w = fade(fz)
    a = lerp(grad3(hash3(ix, iy, iz, seed), fx, fy, fz), grad3(hash3(ix + 1, iy, iz, seed), fx - 1.0, fy, fz), u)
    b = lerp(grad3(hash3(ix, iy + 1, iz, seed), fx, fy - 1.0, fz), grad3(hash3(ix + 1, iy + 1, iz, seed), fx - 1.0, fy - 1.0, fz), u)
    c = lerp(grad3(hash3(ix, iy, iz + 1, seed), fx, fy, fz - 1.0), grad3(hash3(ix + 1, iy, iz + 1, seed), fx - 1.0, fy, fz - 1.0), u)
    d = lerp(grad3(hash3(ix, iy + 1, iz + 1, seed), fx, fy - 1.0, fz - 1.0), grad3(hash3(ix + 1, iy + 1, iz + 1, seed), fx - 1.0, fy - 1.0, fz - 1.0), u)
    return lerp(lerp(a, b, v), lerp(c, d, v), w)


def grad2g(h, x, y):
    k = (h & 15) % 12
    return [x + y, x - y, y - x, -x - y, x, x, -x, -x, y, -y, y, -y][k]


def corner2(h, x, y):
    t = 0.5 - x * x - y * y
    if t < 0.0:
        return 0.0
    t2 = t * t
    return t2 * t2 * grad2g(h, x, y)


def simplex2(x, y, seed):
    f2 = 0.3660254037844386
    g2 = 0.21132486540518713
    s = (x + y) * f2
    i = cell(x + s)
    j = cell(y + s)
    t = float(i + j) * g2
    x0 = x - (float(i) - t)
    y0 = y - (float(j) - t)
    i1 = 1 if x0 > y0 else 0
    j1 = 1 - i1
    x1 = x0 - float(i1) + g2
    y1 = y0 - float(j1) + g2
    x2 = x0 - 1.0 + 2.0 * g2
    y2 = y0 - 1.0 + 2.0 * g2
    n0 = corner2(hash2(i, j, seed), x0, y0)
    n1 = corner2(hash2(i + i1, j + j1, seed), x1, y1)
    n2 = corner2(hash2(i + 1, j + 1, seed), x2, y2)
    return 70.0 * (n0 + n1 + n2)


def corner3(h, x, y, z):
    t = 0.6 - x * x - y * y - z * z
    if t < 0.0:
        return 0.0
    t2 = t * t
    return t2 * t2 * grad3(h, x, y, z)


def simplex3(x, y, z, seed):
    f3 = 0.3333333333333333
    g3 = 0.16666666666666666
    s = (x + y + z) * f3
    i = cell(x + s)
    j = cell(y + s)
    k = cell(z + s)
    t = float(i + j + k) * g3
    x0 = x - (float(i) - t)
    y0 = y - (float(j) - t)
    z0 = z - (float(k) - t)
    i1 = j1 = k1 = i2 = j2 = k2 = 0
    if x0 >= y0:
        if y0 >= z0:
            i1, i2, j2 = 1, 1, 1
        elif x0 >= z0:
            i1, i2, k2 = 1, 1, 1
        else:
            k1, i2, k2 = 1, 1, 1
    else:
        if y0 < z0:
            k1, j2, k2 = 1, 1, 1
        elif x0 < z0:
            j1, j2, k2 = 1, 1, 1
        else:
            j1, i2, j2 = 1, 1, 1
    x1 = x0 - float(i1) + g3
    y1 = y0 - float(j1) + g3
    z1 = z0 - float(k1) + g3
    x2 = x0 - float(i2) + 2.0 * g3
    y2 = y0 - float(j2) + 2.0 * g3
    z2 = z0 - float(k2) + 2.0 * g3
    x3 = x0 - 1.0 + 3.0 * g3
    y3 = y0 - 1.0 + 3.0 * g3
    z3 = z0 - 1.0 + 3.0 * g3
    n0 = corner3(hash3(i, j, k, seed), x0, y0, z0)
    n1 = corner3(hash3(i + i1, j + j1, k + k1, seed), x1, y1, z1)
    n2 = corner3(hash3(i + i2, j + j2, k + k2, seed), x2, y2, z2)
    n3 = corner3(hash3(i + 1, j + 1, k + 1, seed), x3, y3, z3)
    return 32.0 * (n0 + n1 + n2 + n3)


def fbm2_with(x, y, seed, octaves, lacunarity, gain):
    s = 0.0
    norm = 0.0
    amp = 1.0
    freq = 1.0
    for o in range(octaves):
        shift = float(o) * 31.41
        s += amp * perlin2(x * freq + shift, y * freq + shift, seed + o * 1013)
        norm += amp
        amp *= gain
        freq *= lacunarity
    return s / norm if norm > 0.0 else 0.0


def fbm2(x, y, seed, octaves):
    return fbm2_with(x, y, seed, octaves, 2.0, 0.5)


def fbm3_with(x, y, z, seed, octaves, lacunarity, gain):
    s = 0.0
    norm = 0.0
    amp = 1.0
    freq = 1.0
    for o in range(octaves):
        shift = float(o) * 31.41
        s += amp * perlin3(x * freq + shift, y * freq + shift, z * freq + shift, seed + o * 1013)
        norm += amp
        amp *= gain
        freq *= lacunarity
    return s / norm if norm > 0.0 else 0.0


def fbm3(x, y, z, seed, octaves):
    return fbm3_with(x, y, z, seed, octaves, 2.0, 0.5)


def point2(ix, iy, seed):
    h = hash2(ix, iy, seed + 7)
    return float(h >> 16) * 1.52587890625e-05, float(h & 65535) * 1.52587890625e-05


def point3(ix, iy, iz, seed):
    h = hash3(ix, iy, iz, seed + 7)
    h2 = pcg(u32(h))
    return (float(h >> 16) * 1.52587890625e-05, float(h & 65535) * 1.52587890625e-05,
            float(h2 >> 16) * 1.52587890625e-05)


def voronoi2(x, y, seed):
    ix = cell(x)
    iy = cell(y)
    fx = x - float(ix)
    fy = y - float(iy)
    best = 1.0e30
    rx = ry = 0.0
    gx = gy = 0
    for j in range(-1, 2):
        for i in range(-1, 2):
            p = point2(ix + i, iy + j, seed)
            dx = float(i) + p[0] - fx
            dy = float(j) + p[1] - fy
            d = dx * dx + dy * dy
            if d < best:
                best = d
                rx, ry, gx, gy = dx, dy, i, j
    edge = 1.0e30
    for j in range(-2, 3):
        for i in range(-2, 3):
            ci = gx + i
            cj = gy + j
            p = point2(ix + ci, iy + cj, seed)
            dx = float(ci) + p[0] - fx
            dy = float(cj) + p[1] - fy
            ex = dx - rx
            ey = dy - ry
            ln = ex * ex + ey * ey
            if ln > 0.00001:
                e = (0.5 * (rx + dx) * ex + 0.5 * (ry + dy) * ey) / math.sqrt(ln)
                if e < edge:
                    edge = e
    nx = ix + gx
    ny = iy + gy
    p = point2(nx, ny, seed)
    return (math.sqrt(best), edge, hash2(nx, ny, seed), float(nx) + p[0], float(ny) + p[1], 0.0)


def voronoi3(x, y, z, seed):
    ix = cell(x)
    iy = cell(y)
    iz = cell(z)
    fx = x - float(ix)
    fy = y - float(iy)
    fz = z - float(iz)
    best = 1.0e30
    rx = ry = rz = 0.0
    gx = gy = gz = 0
    for k in range(-1, 2):
        for j in range(-1, 2):
            for i in range(-1, 2):
                p = point3(ix + i, iy + j, iz + k, seed)
                dx = float(i) + p[0] - fx
                dy = float(j) + p[1] - fy
                dz = float(k) + p[2] - fz
                d = dx * dx + dy * dy + dz * dz
                if d < best:
                    best = d
                    rx, ry, rz, gx, gy, gz = dx, dy, dz, i, j, k
    edge = 1.0e30
    for k in range(-2, 3):
        for j in range(-2, 3):
            for i in range(-2, 3):
                ci = gx + i
                cj = gy + j
                ck = gz + k
                p = point3(ix + ci, iy + cj, iz + ck, seed)
                dx = float(ci) + p[0] - fx
                dy = float(cj) + p[1] - fy
                dz = float(ck) + p[2] - fz
                ex = dx - rx
                ey = dy - ry
                ez = dz - rz
                ln = ex * ex + ey * ey + ez * ez
                if ln > 0.00001:
                    e = (0.5 * (rx + dx) * ex + 0.5 * (ry + dy) * ey + 0.5 * (rz + dz) * ez) / math.sqrt(ln)
                    if e < edge:
                        edge = e
    nx = ix + gx
    ny = iy + gy
    nz = iz + gz
    p = point3(nx, ny, nz, seed)
    return (math.sqrt(best), edge, hash3(nx, ny, nz, seed), float(nx) + p[0], float(ny) + p[1], float(nz) + p[2])


class Mulberry32:
    def __init__(self, seed):
        self.s = seed & M32

    def next_u32(self):
        self.s = (self.s + 1831565813) & M32
        a = self.s
        t = (((a ^ (a >> 15)) * (a | 1)) & M32)
        t = t ^ ((t + (((t ^ (t >> 7)) * (t | 61)) & M32)) & M32)
        return (t ^ (t >> 14)) & M32

    def next_float(self):
        return float(self.next_u32()) * 2.3283064365386963e-10

    def below(self, n):
        return (self.next_u32() * n) >> 32

    def range(self, lo, hi):
        return lo + (hi - lo) * self.next_float()

    def gauss(self):
        u = 1.0 - self.next_float()
        v = self.next_float()
        return math.sqrt(-2.0 * P.log(u)) * P.cos(6.283185307179586 * v)


class Rng64:
    def __init__(self, seed):
        self.s = seed & M64

    def next_u64(self):
        self.s = (self.s + 0x9E3779B97F4A7C15) & M64
        z = self.s
        z = ((z ^ (z >> 30)) * 0xBF58476D1CE4E5B9) & M64
        z = ((z ^ (z >> 27)) * 0x94D049BB133111EB) & M64
        return z ^ (z >> 31)

    def next_int(self):
        return self.next_u64() >> 2

    def next_float(self):
        return float(self.next_u64() >> 11) * 1.1102230246251565e-16

    def below(self, n):
        return (self.next_u64() >> 2) % n

    def range(self, lo, hi):
        return lo + (hi - lo) * self.next_float()

    def gauss(self):
        u = 1.0 - self.next_float()
        v = self.next_float()
        return math.sqrt(-2.0 * P.log(u)) * P.cos(6.283185307179586 * v)

    def split(self):
        return Rng64(self.next_u64())
