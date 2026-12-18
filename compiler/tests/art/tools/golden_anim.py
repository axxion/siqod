"""The lines `src/anim_lines.sq` (`lines`) must print for `std.anim` (5.11j), from a Python transcription of the algorithms that uses the Python
mirror of `std.math` (`proto.py`: `sin`, `cos`) and nothing of the library:

    python -I golden_anim.py > ../expected_anim.txt

Every expression is written in the order the library writes it (Python and Siqod both go left to right and have no fused multiply-add), so the
results are equal to the bit. The rigged character (skeleton and clips) is `src/rig.sq`, transcribed. The baked lines (`tiny`, `full`) are recorded
from the native run and are not here."""
import math, os, sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import proto as P
from golden import mix, H0, b64, canon

EPS = 1.0e-12
TAU = 6.283185307179586
PI = 3.141592653589793
STEP, LINEAR, SMOOTH = 0, 1, 2


def mixf(h, r): return mix(h, b64(canon(r)))


def sqrt(x): return math.sqrt(x)


# ---- vectors and quaternions: tuples
def vadd(a, b): return (a[0] + b[0], a[1] + b[1], a[2] + b[2])
def vsub(a, b): return (a[0] - b[0], a[1] - b[1], a[2] - b[2])
def vmul(a, s): return (a[0] * s, a[1] * s, a[2] * s)
def vdot(a, b): return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
def vcross(a, b): return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])
def vlen(a): return sqrt(a[0] * a[0] + a[1] * a[1] + a[2] * a[2])


def vunit(a):
    l = vlen(a)
    if l > EPS:
        return (a[0] / l, a[1] / l, a[2] / l)
    return (0.0, 0.0, 0.0)


def vlerp(a, b, u):
    s = 1.0 - u
    return (a[0] * s + b[0] * u, a[1] * s + b[1] * u, a[2] * s + b[2] * u)


def fmin(a, b): return a if a < b else b
def fmax(a, b): return a if a > b else b


def fclamp(x, lo, hi):
    if x < lo: return lo
    if x > hi: return hi
    return x


QID = (0.0, 0.0, 0.0, 1.0)


def rot_x(a):
    h = a * 0.5
    return (P.sin(h), 0.0, 0.0, P.cos(h))


def rot_y(a):
    h = a * 0.5
    return (0.0, P.sin(h), 0.0, P.cos(h))


def rot_z(a):
    h = a * 0.5
    return (0.0, 0.0, P.sin(h), P.cos(h))


def qmul(a, b):
    ax, ay, az, aw = a
    bx, by, bz, bw = b
    return (aw * bx + ax * bw + ay * bz - az * by, aw * by - ax * bz + ay * bw + az * bx,
            aw * bz + ax * by - ay * bx + az * bw, aw * bw - ax * bx - ay * by - az * bz)


def euler(x, y, z): return qmul(qmul(rot_z(z), rot_y(y)), rot_x(x))


def axis_angle(x, y, z, angle):
    u = vunit((x, y, z))
    h = angle * 0.5
    s = P.sin(h)
    return (u[0] * s, u[1] * s, u[2] * s, P.cos(h))


def conj(q): return (-q[0], -q[1], -q[2], q[3])


def qnorm(q):
    l = sqrt(q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3])
    if l > EPS:
        return (q[0] / l, q[1] / l, q[2] / l, q[3] / l)
    return QID


def qrot(q, v):
    tx = 2.0 * (q[1] * v[2] - q[2] * v[1])
    ty = 2.0 * (q[2] * v[0] - q[0] * v[2])
    tz = 2.0 * (q[0] * v[1] - q[1] * v[0])
    return (v[0] + q[3] * tx + (q[1] * tz - q[2] * ty), v[1] + q[3] * ty + (q[2] * tx - q[0] * tz),
            v[2] + q[3] * tz + (q[0] * ty - q[1] * tx))


def nlerp(a, b, u):
    d = a[0] * b[0] + a[1] * b[1] + a[2] * b[2] + a[3] * b[3]
    s = -1.0 if d < 0.0 else 1.0
    k = 1.0 - u
    return qnorm((a[0] * k + s * b[0] * u, a[1] * k + s * b[1] * u, a[2] * k + s * b[2] * u, a[3] * k + s * b[3] * u))


def from_to(a, b):
    d = vdot(a, b)
    if d < -0.999999:
        rf = (1.0, 0.0, 0.0) if (a[0] < 0.9 and a[0] > -0.9) else (0.0, 1.0, 0.0)
        ax = vunit(vcross(a, rf))
        return (ax[0], ax[1], ax[2], 0.0)
    c = vcross(a, b)
    return qnorm((c[0], c[1], c[2], 1.0 + d))


# ---- transforms: (pos, rot)
IDENT = ((0.0, 0.0, 0.0), QID)


def xmul(s, o): return (vadd(s[0], qrot(s[1], o[0])), qmul(s[1], o[1]))
def xapply(s, p): return vadd(s[0], qrot(s[1], p))


def xinv(s):
    c = conj(s[1])
    p = qrot(c, s[0])
    return ((-p[0], -p[1], -p[2]), c)


def xlist(s):
    r, p = s[1], s[0]
    xx = r[0] * r[0]; yy = r[1] * r[1]; zz = r[2] * r[2]
    xy = r[0] * r[1]; xz = r[0] * r[2]; yz = r[1] * r[2]
    wx = r[3] * r[0]; wy = r[3] * r[1]; wz = r[3] * r[2]
    return [1.0 - 2.0 * (yy + zz), 2.0 * (xy - wz), 2.0 * (xz + wy), p[0], 2.0 * (xy + wz), 1.0 - 2.0 * (xx + zz), 2.0 * (yz - wx),
            p[1], 2.0 * (xz - wy), 2.0 * (yz + wx), 1.0 - 2.0 * (xx + yy), p[2]]


# ---- the skeleton
class Skeleton:
    def __init__(self):
        self.bones = []  # (name, parent, pos, rot)
        self.rest = []
        self.inv = []

    def bone(self, name, parent, x, y, z):
        local = ((x, y, z), QID)
        world = local if parent < 0 else xmul(self.rest[parent], local)
        self.bones.append((name, parent, local[0], local[1]))
        self.rest.append(world)
        self.inv.append(xinv(world))
        return self

    def pose(self):
        return ([b[2] for b in self.bones], [b[3] for b in self.bones])

    def mask(self, bone):
        m = []
        for i in range(len(self.bones)):
            p = self.bones[i][1]
            m.append(1.0 if (i == bone or (p >= 0 and m[p] > 0.0)) else 0.0)
        return m


def fk(sk, p):
    w = []
    for i in range(len(sk.bones)):
        l = (p[0][i], p[1][i])
        par = sk.bones[i][1]
        w.append(l if par < 0 else xmul(w[par], l))
    return w


def skin_mats(sk, w): return [xmul(w[i], sk.inv[i]) for i in range(len(sk.bones))]


# ---- clips
class Clip:
    def __init__(self, name, length, looped):
        self.name, self.length, self.looped, self.root, self.tracks = name, length, looped, 0, []

    def _track(self, bone, rot):
        for t in self.tracks:
            if t['bone'] == bone and t['rot'] == rot:
                return t
        t = {'bone': bone, 'rot': rot, 'times': [], 'vals': [], 'ease': []}
        self.tracks.append(t)
        return t

    def rot_key(self, bone, t, q, ease):
        k = self._track(bone, True)
        k['times'].append(t); k['vals'].append(q); k['ease'].append(ease)
        return self

    def pos_key(self, bone, t, x, y, z, ease):
        k = self._track(bone, False)
        k['times'].append(t); k['vals'].append((x, y, z)); k['ease'].append(ease)
        return self

    def wrap(self, t):
        if self.looped and self.length > 0.0:
            return t - math.floor(t / self.length) * self.length
        return fclamp(t, 0.0, self.length)

    def sample(self, sk, t): return self.sample_at(sk, self.wrap(t))

    def sample_at(self, sk, t):
        ps, rs = sk.pose()
        ps, rs = list(ps), list(rs)
        for k in self.tracks:
            n = len(k['times'])
            if n == 0:
                continue
            i, u = locate(k['times'], t)
            if k['rot']:
                rs[k['bone']] = k['vals'][0] if n == 1 else nlerp(k['vals'][i], k['vals'][i + 1], shape(k['ease'][i], u))
            else:
                ps[k['bone']] = k['vals'][0] if n == 1 else vlerp(k['vals'][i], k['vals'][i + 1], shape(k['ease'][i], u))
        return (ps, rs)

    def root_unwrapped(self, sk, t):
        if self.looped and self.length > 0.0:
            n = math.floor(t / self.length)
            w = t - n * self.length
            a = self.sample_at(sk, w)[0][self.root]
            first = self.sample_at(sk, 0.0)[0][self.root]
            last = self.sample_at(sk, self.length)[0][self.root]
            return vadd(a, vmul(vsub(last, first), float(n)))
        return self.sample_at(sk, fclamp(t, 0.0, self.length))[0][self.root]

    def travel(self, sk, t0, t1):
        d = vsub(self.root_unwrapped(sk, t1), self.root_unwrapped(sk, t0))
        return (d[0], 0.0, d[2])


def locate(times, t):
    n = len(times)
    if n == 1 or t <= times[0]:
        return 0, 0.0
    if t >= times[n - 1]:
        return n - 2, 1.0
    i = 0
    while i + 2 < n and times[i + 1] <= t:
        i += 1
    return i, (t - times[i]) / (times[i + 1] - times[i])


def shape(ease, u):
    if ease == 0:
        return 0.0 if u < 1.0 else 1.0
    if ease == 2:
        return u * u * (3.0 - 2.0 * u)
    return u


def in_place(sk, p, root):
    r = sk.bones[root][2]
    ps = list(p[0])
    q = ps[root]
    ps[root] = (r[0], q[1], r[2])
    return (ps, p[1])


# ---- blending
def blend(a, b, w):
    return ([vlerp(a[0][i], b[0][i], w) for i in range(len(a[0]))], [nlerp(a[1][i], b[1][i], w) for i in range(len(a[0]))])


def layer(base, over, mask, w):
    ps, rs = [], []
    for i in range(len(base[0])):
        u = mask[i] * w
        ps.append(vlerp(base[0][i], over[0][i], u))
        rs.append(nlerp(base[1][i], over[1][i], u))
    return (ps, rs)


def additive(base, delta, ref, w):
    ps, rs = [], []
    for i in range(len(base[0])):
        d = qmul(conj(ref[1][i]), delta[1][i])
        rs.append(qnorm(qmul(base[1][i], nlerp(QID, d, w))))
        dp = vsub(delta[0][i], ref[0][i])
        ps.append(vadd(base[0][i], vmul(dp, w)))
    return (ps, rs)


# ---- the state machine
class Machine:
    def __init__(self, sk):
        self.sk, self.states, self.cur, self.prev, self.t, self.pt, self.fade, self.el = sk, [], -1, -1, 0.0, 0.0, 0.0, 0.0

    def state(self, name, clip, speed):
        self.states.append((name, clip, speed))
        if self.cur < 0:
            self.cur = 0
        return self

    def go(self, name, fade):
        i = -1
        for k in range(len(self.states)):
            if self.states[k][0] == name:
                i = k
                break
        if i < 0 or i == self.cur:
            return
        if fade > 0.0 and self.cur >= 0:
            self.prev, self.pt, self.fade, self.el = self.cur, self.t, fade, 0.0
        else:
            self.prev = -1
        self.cur = i
        self.t = 0.0

    def update(self, dt):
        if self.cur < 0:
            return
        self.t = self.t + dt * self.states[self.cur][2]
        if self.prev >= 0:
            self.pt = self.pt + dt * self.states[self.prev][2]
            self.el = self.el + dt
            if self.el >= self.fade:
                self.prev = -1

    def pose(self):
        p = self.states[self.cur][1].sample(self.sk, self.t)
        if self.prev >= 0:
            q = self.states[self.prev][1].sample(self.sk, self.pt)
            u = self.el / self.fade
            return blend(q, p, u * u * (3.0 - 2.0 * u))
        return p

    def done(self):
        c = self.states[self.cur][1]
        return (not c.looped) and self.t >= c.length


# ---- inverse kinematics
def aim(sk, p, bone, child, want):
    w = fk(sk, p)
    a = w[bone][0]
    cur = vunit(vsub(w[child][0], a))
    tgt = vunit(vsub(want, a))
    if vlen(cur) == 0.0 or vlen(tgt) == 0.0:
        return p
    nw = qmul(from_to(cur, tgt), w[bone][1])
    par = sk.bones[bone][1]
    loc = nw if par < 0 else qmul(conj(w[par][1]), nw)
    rs = list(p[1])
    rs[bone] = qnorm(loc)
    return (p[0], rs)


def two_bone(sk, p, root, mid, end, target, pole):
    w = fk(sk, p)
    a, b, c = w[root][0], w[mid][0], w[end][0]
    l1 = vlen(vsub(b, a))
    l2 = vlen(vsub(c, b))
    to = vsub(target, a)
    u = vunit(to)
    if vlen(u) == 0.0:
        u = vunit(vsub(c, a))
    df = l1 - l2 if l1 > l2 else l2 - l1
    lo = df + 0.000001
    d = fclamp(vlen(to), lo, l1 + l2 - 0.000001)
    x = (d * d + l1 * l1 - l2 * l2) / (2.0 * d)
    h = sqrt(fmax(l1 * l1 - x * x, 0.0))
    pv = vsub(pole, a)
    v = vsub(pv, vmul(u, vdot(pv, u)))
    if vlen(v) < 0.000000001:
        pv = vsub(b, a)
        v = vsub(pv, vmul(u, vdot(pv, u)))
    if vlen(v) < 0.000000001:
        v = vcross(u, (1.0, 0.0, 0.0))
    vn = vunit(v)
    mid_to = vadd(vadd(a, vmul(u, x)), vmul(vn, h))
    end_to = vadd(a, vmul(u, d))
    q = aim(sk, p, root, mid, mid_to)
    return aim(sk, q, mid, end, end_to)


def fabrik(pts, target, iters, tol):
    n = len(pts) - 1
    p = list(pts)
    seg = []
    total = 0.0
    for i in range(n):
        l = vlen(vsub(pts[i + 1], pts[i]))
        seg.append(l)
        total = total + l
    base = pts[0]
    if vlen(vsub(target, base)) > total:
        for i in range(n):
            u = vunit(vsub(target, p[i]))
            p[i + 1] = vadd(p[i], vmul(u, seg[i]))
        return p
    for _ in range(iters):
        if vlen(vsub(p[n], target)) < tol:
            break
        p[n] = target
        i = n - 1
        while i >= 0:
            r = fmax(vlen(vsub(p[i + 1], p[i])), EPS)
            k = seg[i] / r
            p[i] = vadd(vmul(p[i + 1], 1.0 - k), vmul(p[i], k))
            i -= 1
        p[0] = base
        for j in range(n):
            r = fmax(vlen(vsub(p[j + 1], p[j])), EPS)
            k = seg[j] / r
            p[j + 1] = vadd(vmul(p[j], 1.0 - k), vmul(p[j + 1], k))
    return p


def ik_chain(sk, p, chain, target, iters, tol):
    w = fk(sk, p)
    pts = [w[b][0] for b in chain]
    np_ = fabrik(pts, target, iters, tol)
    q = p
    for i in range(len(chain) - 1):
        q = aim(sk, q, chain[i], chain[i + 1], np_[i + 1])
    return q


def turned(p, dofs, angles):
    rs = list(p[1])
    for i in range(len(dofs)):
        bone, axis = dofs[i][0], dofs[i][1]
        a = axis_angle(axis[0], axis[1], axis[2], angles[i])
        rs[bone] = qnorm(qmul(rs[bone], a))
    return (p[0], rs)


def miss(sk, p, dofs, angles, tip, off, target):
    q = turned(p, dofs, angles)
    w = fk(sk, q)
    d = vsub(xapply(w[tip], off), target)
    c = vdot(d, d)
    for a in angles:
        c = c + 0.0001 * a * a
    return c


def place(sk, p, dofs, tip, off, target, rounds):
    angles = [0.0] * len(dofs)
    best = miss(sk, p, dofs, angles, tip, off, target)
    step = 0.4
    for _ in range(rounds):
        for _ in range(8):
            before = best
            for i in range(len(dofs)):
                lo, hi = dofs[i][2], dofs[i][3]
                up = fclamp(angles[i] + step, lo, hi)
                t1 = list(angles); t1[i] = up
                c1 = miss(sk, p, dofs, t1, tip, off, target)
                dn = fclamp(angles[i] - step, lo, hi)
                t2 = list(angles); t2[i] = dn
                c2 = miss(sk, p, dofs, t2, tip, off, target)
                if c1 < best and c1 <= c2:
                    angles = t1
                    best = c1
                elif c2 < best:
                    angles = t2
                    best = c2
            if best >= before:
                break
        step = step * 0.5
    q = turned(p, dofs, angles)
    w = fk(sk, q)
    return q, vlen(vsub(xapply(w[tip], off), target))


# ---- skinning
def seg_dist(p, a, b):
    ab = vsub(b, a)
    ap = vsub(p, a)
    l2 = vdot(ab, ab)
    u = fclamp(vdot(ap, ab) / l2, 0.0, 1.0) if l2 > EPS else 0.0
    c = vadd(a, vmul(ab, u))
    return vlen(vsub(p, c))


def bind(sk, recs, falloff):
    nb = len(sk.bones)
    heads = [sk.rest[i][0] for i in range(nb)]
    tails = list(heads)
    for i in range(nb):
        par = sk.bones[i][1]
        if par >= 0 and tails[par] == heads[par]:
            tails[par] = heads[i]
    idx, wt = [], []
    for r in recs:
        p = (r[0], r[1], r[2])
        bi = [-1] * 4
        bd = [1.0e30] * 4
        for i in range(nb):
            d = seg_dist(p, heads[i], tails[i])
            k = 4
            while k > 0 and d < bd[k - 1]:
                k -= 1
            if k < 4:
                j = 3
                while j > k:
                    bi[j] = bi[j - 1]
                    bd[j] = bd[j - 1]
                    j -= 1
                bi[k] = i
                bd[k] = d
        ws = [0.0] * 4
        s = 0.0
        for k in range(4):
            if bi[k] >= 0:
                t = fclamp((bd[0] + falloff - bd[k]) / falloff, 0.0, 1.0)
                ws[k] = t * t
                s = s + t * t
        for k in range(4):
            idx.append(bi[k])
            wt.append(ws[k] / s)
    return idx, wt


def skin(recs, idx, wt, mats):
    out = []
    for e, r in enumerate(recs):
        p = (r[0], r[1], r[2])
        nr = (r[3], r[4], r[5])
        ax = ay = az = nx = ny = nz = 0.0
        for k in range(4):
            wk = wt[e * 4 + k]
            if wk > 0.0:
                m = mats[idx[e * 4 + k]]
                q = xapply(m, p)
                ax = ax + q[0] * wk; ay = ay + q[1] * wk; az = az + q[2] * wk
                t = qrot(m[1], nr)
                nx = nx + t[0] * wk; ny = ny + t[1] * wk; nz = nz + t[2] * wk
        o = list(r)
        o[0], o[1], o[2] = ax, ay, az
        l = sqrt(nx * nx + ny * ny + nz * nz)
        if l > EPS:
            o[3], o[4], o[5] = nx / l, ny / l, nz / l
        out.append(o)
    return out


# ---- the rigged character (`src/rig.sq`)
def skeleton():
    sk = Skeleton()
    for b in [("hips", -1, 0.0, 0.95, 0.0), ("spine", 0, 0.0, 0.2, 0.0), ("chest", 1, 0.0, 0.2, 0.0), ("neck", 2, 0.0, 0.2, 0.0),
              ("head", 3, 0.0, 0.1, 0.0), ("head_end", 4, 0.0, 0.2, 0.0), ("arm_l", 2, 0.27, 0.05, 0.0), ("forearm_l", 6, 0.0, -0.28, 0.0),
              ("hand_l", 7, 0.0, -0.26, 0.0), ("arm_r", 2, -0.27, 0.05, 0.0), ("forearm_r", 9, 0.0, -0.28, 0.0),
              ("hand_r", 10, 0.0, -0.26, 0.0), ("thigh_l", 0, 0.1, 0.0, 0.0), ("shin_l", 12, 0.0, -0.45, 0.0),
              ("foot_l", 13, 0.0, -0.43, 0.0), ("toe_l", 14, 0.0, -0.04, 0.14), ("thigh_r", 0, -0.1, 0.0, 0.0),
              ("shin_r", 16, 0.0, -0.45, 0.0), ("foot_r", 17, 0.0, -0.43, 0.0), ("toe_r", 18, 0.0, -0.04, 0.14)]:
        sk.bone(*b)
    return sk


def walk():
    c = Clip("walk", 1.0, True)
    for k in range(9):
        t = k / 8.0
        ph = TAU * k / 8.0
        s = P.sin(ph)
        c.pos_key(0, t, 0.0, 0.95 + 0.03 * P.cos(2.0 * ph), 0.9 * t, LINEAR)
        thl = -0.55 * s
        thr = 0.55 * s
        knl = 0.45 * (1.0 + P.sin(ph - 1.2))
        knr = 0.45 * (1.0 + P.sin(ph + PI - 1.2))
        c.rot_key(12, t, rot_x(thl), LINEAR)
        c.rot_key(16, t, rot_x(thr), LINEAR)
        c.rot_key(13, t, rot_x(knl), LINEAR)
        c.rot_key(17, t, rot_x(knr), LINEAR)
        c.rot_key(14, t, rot_x(-0.6 * (thl + knl)), LINEAR)
        c.rot_key(18, t, rot_x(-0.6 * (thr + knr)), LINEAR)
        c.rot_key(6, t, rot_x(0.45 * s), LINEAR)
        c.rot_key(9, t, rot_x(-0.45 * s), LINEAR)
        c.rot_key(7, t, rot_x(-(0.3 + 0.15 * s)), LINEAR)
        c.rot_key(10, t, rot_x(-(0.3 - 0.15 * s)), LINEAR)
        c.rot_key(2, t, rot_y(0.1 * s), LINEAR)
        c.rot_key(4, t, rot_y(-0.06 * s), LINEAR)
    return c


def idle():
    c = Clip("idle", 2.0, True)
    for k in range(5):
        t = k * 0.5
        s = P.sin(TAU * k / 4.0)
        c.rot_key(2, t, rot_x(0.03 * s), SMOOTH)
        c.rot_key(6, t, rot_z(-0.04 * s), SMOOTH)
        c.rot_key(9, t, rot_z(0.04 * s), SMOOTH)
    return c


def strike():
    c = Clip("strike", 0.9, False)
    for bone, t, q, e in [(9, 0.0, rot_x(0.0), SMOOTH), (9, 0.35, rot_x(-2.5), STEP), (9, 0.45, rot_x(-2.5), LINEAR),
                          (9, 0.6, rot_x(-0.5), SMOOTH), (9, 0.9, rot_x(0.0), LINEAR), (10, 0.0, rot_x(-0.2), SMOOTH),
                          (10, 0.35, rot_x(-1.1), LINEAR), (10, 0.6, rot_x(-0.3), SMOOTH), (10, 0.9, rot_x(-0.2), LINEAR),
                          (2, 0.0, rot_x(0.0), SMOOTH), (2, 0.45, rot_x(-0.1), SMOOTH), (2, 0.6, rot_x(0.35), SMOOTH),
                          (2, 0.9, rot_x(0.0), LINEAR), (1, 0.0, euler(0.0, 0.0, 0.0), LINEAR), (1, 0.6, euler(0.1, 0.2, 0.05), LINEAR),
                          (1, 0.9, euler(0.0, 0.0, 0.0), LINEAR)]:
        c.rot_key(bone, t, q, e)
    return c


# ---- the lines
def hex16(h): return '%016x' % h
def bits(x): return hex16(b64(x))
def bits3(p): return '%s %s %s' % (bits(p[0]), bits(p[1]), bits(p[2]))


def hash_xfs(h, xs):
    for x in xs:
        for v in xlist(x):
            h = mixf(h, v)
    return h


def hash_pose(h, p):
    for i in range(len(p[0])):
        ps, r = p[0][i], p[1][i]
        h = mixf(mixf(mixf(h, ps[0]), ps[1]), ps[2])
        h = mixf(mixf(mixf(mixf(h, r[0]), r[1]), r[2]), r[3])
    return h


def clip_lines(name, c, sk, ts):
    out = []
    for i, t in enumerate(ts):
        p = c.sample(sk, t)
        w = fk(sk, p)
        m = skin_mats(sk, w)
        out.append('anim %s %d %s %s %s' % (name, i, hex16(hash_pose(H0, p)), hex16(hash_xfs(H0, w)), hex16(hash_xfs(H0, m))))
    return out


def synthetic():
    recs = []
    for e in range(40):
        r = [0.0] * 20
        r[0] = -0.5 + float(e % 5) * 0.25
        r[1] = 0.1 + float(e // 5) * 0.22
        r[2] = 0.08 * float((e * 7) % 5 - 2)
        r[3] = 0.6
        r[5] = 0.8
        r[7] = 0.05
        r[8] = 1.0
        r[12] = 0.5
        recs.append(r)
    return recs


def hash_data(recs):
    h = H0
    for r in recs:
        for v in r:
            h = mixf(h, v)
    return h


def main():
    out = []
    sk = skeleton()
    out.append('anim rest %s %s' % (hex16(hash_xfs(H0, sk.rest)), hex16(hash_xfs(H0, sk.inv))))
    wk, st, idl = walk(), strike(), idle()
    out += clip_lines('walk', wk, sk, [0.0, 0.05, 0.125, 0.3, 0.5, 0.77, 0.999, 1.0, 1.25, 7.3, -0.3])
    out += clip_lines('strike', st, sk, [-0.1, 0.0, 0.1, 0.35, 0.4, 0.45, 0.5, 0.6, 0.75, 0.9, 1.5])
    out += clip_lines('idle', idl, sk, [0.0, 0.3, 0.5, 1.7, 2.0, 2.6])
    wf = fk(sk, wk.sample(sk, 0.3))
    out.append('anim walk foot_l 0.3 %s' % ' '.join(bits(v) for v in xlist(wf[14])))
    out.append('anim walk hips 0.3 %s %s' % (bits3(wf[0][0]), bits3(wf[19][0])))
    pa, pb = wk.sample(sk, 0.3), st.sample(sk, 0.4)
    mask = sk.mask(9)
    out.append('anim mask %s' % ''.join(str(int(m)) for m in mask))
    out.append('anim blend %s %s %s' % tuple(hex16(hash_pose(H0, blend(pa, pb, w))) for w in (0.35, 0.0, 1.0)))
    out.append('anim layer %s %s' % tuple(hex16(hash_pose(H0, layer(pa, pb, mask, w))) for w in (0.8, 1.0)))
    out.append('anim additive %s %s' % (hex16(hash_pose(H0, additive(pa, pb, st.sample(sk, 0.0), 0.6))),
                                        hex16(hash_pose(H0, additive(pa, pb, pb, 0.9)))))
    out.append('anim travel %s %s %s %s %s' % (bits3(wk.travel(sk, 0.3, 2.9)), bits3(wk.travel(sk, 0.0, 1.0)), bits3(wk.travel(sk, 0.7, 0.7)),
                                              bits3(wk.travel(sk, 2.3, 5.1)), bits3(st.travel(sk, 0.0, 0.9))))
    out.append('anim in_place %s' % hex16(hash_pose(H0, in_place(sk, wk.sample(sk, 1.3), 0))))
    base = wk.sample(sk, 0.3)
    leg = two_bone(sk, base, 12, 13, 14, (0.15, 0.2, 0.3), (0.1, 0.6, 1.5))
    lw = fk(sk, leg)
    out.append('anim ik2 leg %s %s %s' % (hex16(hash_pose(H0, leg)), bits3(lw[14][0]), bits3(lw[13][0])))
    far = two_bone(sk, base, 12, 13, 14, (0.1, 0.0, 1.4), (0.1, 0.6, 1.5))
    out.append('anim ik2 far %s %s' % (hex16(hash_pose(H0, far)), bits3(fk(sk, far)[14][0])))
    flip = two_bone(sk, base, 12, 13, 14, (0.15, 0.2, 0.3), (0.1, 0.6, -1.5))
    out.append('anim ik2 flip %s %s' % (hex16(hash_pose(H0, flip)), bits3(fk(sk, flip)[13][0])))
    arm = two_bone(sk, base, 9, 10, 11, (-0.3, 1.1, 0.5), (-0.6, 1.0, -0.5))
    aw = fk(sk, arm)
    out.append('anim ik2 arm %s %s %s' % (hex16(hash_pose(H0, arm)), bits3(aw[11][0]), bits3(aw[10][0])))
    pts = [(0.0, 0.0, 0.0), (0.0, 0.5, 0.0), (0.1, 1.0, 0.0), (0.1, 1.4, 0.1), (0.0, 1.9, 0.0)]
    out.append('anim fabrik reach %s' % ' '.join(bits3(p) for p in fabrik(pts, (0.6, 1.2, 0.5), 12, 0.0001)))
    out.append('anim fabrik far %s' % ' '.join(bits3(p) for p in fabrik(pts, (3.0, 3.0, 0.0), 12, 0.0001)))
    out.append('anim fabrik none %s' % ' '.join(bits3(p) for p in fabrik(pts, (0.6, 1.2, 0.5), 0, 0.0001)))
    sp = ik_chain(sk, base, [1, 2, 3, 4, 5], (0.3, 1.7, 0.5), 10, 0.00001)
    out.append('anim ik chain %s %s' % (hex16(hash_pose(H0, sp)), bits3(fk(sk, sp)[5][0])))
    dofs = [(9, (1.0, 0.0, 0.0), -1.0, 2.5), (10, (1.0, 0.0, 0.0), -1.5, 1.0), (2, (0.0, 1.0, 0.0), -0.5, 0.5), (9, (0.0, 0.0, 1.0), -0.6, 0.6)]
    raised = st.sample(sk, 0.45)
    placed = place(sk, raised, dofs, 11, (0.0, -0.1, 0.06), (-0.25, 1.2, 0.4), 10)
    tip = xapply(fk(sk, placed[0])[11], (0.0, -0.1, 0.06))
    out.append('anim place %s %s %s' % (hex16(hash_pose(H0, placed[0])), bits(placed[1]), bits3(tip)))
    unmoved = place(sk, raised, dofs, 11, (0.0, -0.1, 0.06), (-0.25, 1.2, 0.4), 0)
    out.append('anim place unmoved %s' % bits(unmoved[1]))
    m = Machine(sk).state('idle', idl, 1.0).state('walk', wk, 1.2).state('strike', st, 1.0)
    h = H0
    names = ''
    for step in range(40):
        if step == 3: m.go('walk', 0.3)
        if step == 4: m.go('walk', 0.3)
        if step == 10: m.go('strike', 0.2)
        if step == 34: m.go('idle', 0.0)
        if step == 37: m.go('nothing', 0.5)
        m.update(0.05)
        h = hash_pose(h, m.pose())
        names += m.states[m.cur][0][0:1] + ('~' if m.prev >= 0 else '') + ('!' if m.done() else '')
    out.append('anim machine %s %s' % (hex16(h), names))
    recs = synthetic()
    idx, wt = bind(sk, recs, 0.08)
    hb = H0
    for i in idx:
        hb = mix(hb, i + 1)
    for w in wt:
        hb = mixf(hb, w)
    out.append('anim bind %s %s %s %s' % (hex16(hb), ''.join('%d,' % i for i in idx[:8]), bits(wt[0]), bits(wt[1])))
    mats = skin_mats(sk, fk(sk, wk.sample(sk, 0.3)))
    k = skin(recs, idx, wt, mats)
    out.append('anim skin %s %s %s %s' % (hex16(hash_data(k)), bits3(k[17][0:3]), bits3(k[17][3:6]), bits(k[17][12])))
    k0 = skin(recs, idx, wt, skin_mats(sk, fk(sk, sk.pose())))
    out.append('anim skin rest %s %s' % (hex16(hash_data(k0)), hex16(hash_data(recs))))
    print('\n'.join(out))


if __name__ == '__main__':
    main()
