"""Python mirror of the Siqod algorithms of `compiler/std/math.sq` (IEEE doubles, no fused multiply-add: CPython floats)."""
import json, math, os, struct

C = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "consts.json")))
INF = float('inf')
NAN = float('nan')


def bits(x):
    return struct.unpack('<q', struct.pack('<d', x))[0]


def fb(b):
    return struct.unpack('<d', struct.pack('<q', b))[0]


def two_sum(a, b):
    s = a + b
    bb = s - a
    return s, (a - (s - bb)) + (b - bb)


def split(a):
    c = 134217729.0 * a
    hi = c - (c - a)
    return hi, a - hi


def two_prod(a, b):
    p = a * b
    ah, al = split(a)
    bh, bl = split(b)
    return p, ((ah * bh - p) + ah * bl + al * bh) + al * bl


def horner(cs, z):
    r = cs[-1]
    for c in reversed(cs[:-1]):
        r = r * z + c
    return r


# ---------------------------------------------------------------- trig
def reduce_small(x):
    fn = math.floor(x * C['INV_PIO2'] + 0.5) * 1.0
    n = int(fn)
    t = x - fn * C['PIO2_1']
    w = fn * C['PIO2_2']
    s, e1 = two_sum(t, -w)
    w3 = fn * C['PIO2_3']
    s2, e2 = two_sum(s, -w3)
    lo = (e1 + e2) - fn * C['PIO2_4']
    hi, lo = two_sum(s2, lo)
    return n, hi, lo


def sin_k(hi, lo):
    z = hi * hi
    p = (hi * z) * horner(C['SIN'], z)
    return hi + (p + lo * (1.0 - 0.5 * z))


def cos_k(hi, lo):
    z = hi * hi
    hz = 0.5 * z
    w = 1.0 - hz
    c = (z * z) * horner(C['COS'], z) - hi * lo
    return w + (((1.0 - w) - hz) + c)


def tan_k(hi, lo, odd):
    z = hi * hi
    p = (hi * z) * horner(C['TAN'], z)
    t = hi + (p + lo * (1.0 + z))
    return -1.0 / t if odd else t


def reduce_any(x):
    ax = abs(x)
    if ax < 0.7853981633974483:
        return 0, x, 0.0
    if ax <= 1647099.0:
        return reduce_small(x)
    return reduce_huge(x)


MASK24 = (1 << 24) - 1
UF = 8  # fractional limbs kept


def reduce_huge(x):
    ax = abs(x)
    b = bits(ax)
    ex = (b >> 52) & 2047
    m = (b & ((1 << 52) - 1)) | (1 << 52)
    e = ex - 1075
    s = e % 24
    t = (e - s) // 24
    t0 = m & MASK24
    t1 = (m >> 24) & MASK24
    t2 = m >> 48
    v = t0 << s
    r0 = v & MASK24
    v = (t1 << s) + (v >> 24)
    r1 = v & MASK24
    v = (t2 << s) + (v >> 24)
    r2 = v & MASK24
    r3 = v >> 24
    rl = [r0, r1, r2, r3]
    # acc[j] is the limb of weight 2^(-24 j), j = 0 (integer part) .. UF
    acc = [0] * (UF + 1)
    for i in range(4):
        for j in range(0, UF + 1):
            k = i + t - 1 + j
            if 0 <= k < len(C['TWO_OVER_PI']):
                acc[j] += rl[i] * C['TWO_OVER_PI'][k]
    carry = 0
    j = UF
    while j >= 0:
        v = acc[j] + carry
        carry = v >> 24
        acc[j] = v & MASK24
        j -= 1
    n = acc[0] & 3
    neg = False
    if acc[1] >= (1 << 23):
        n = (n + 1) & 3
        neg = True
        # f - 1 = -(1 - f): complement the limbs
        borrow = 0
        j = UF
        while j >= 1:
            v = (0 - acc[j]) - borrow
            if v < 0:
                v += 1 << 24
                borrow = 1
            else:
                borrow = 0
            acc[j] = v
            j -= 1
    fh = 0.0
    fl = 0.0
    sc = [1.0]
    for j in range(1, UF + 1):
        sc.append(sc[-1] * 5.960464477539063e-08)
    j = UF
    while j >= 1:
        fh, fl = dd_add(fh, fl, acc[j] * sc[j], 0.0)
        j -= 1
    rh, rl_ = dd_mul(fh, fl, C['PIO2_HI'], C['PIO2_LO'])
    if neg:
        rh, rl_ = -rh, -rl_
    if x < 0.0:
        n = (-n) & 3
        rh, rl_ = -rh, -rl_
    return n, rh, rl_


def sin(x):
    if x != x or abs(x) == INF:
        return NAN
    if x == 0.0:
        return x
    n, hi, lo = reduce_any(x)
    k = n & 3
    if k == 0:
        return sin_k(hi, lo)
    if k == 1:
        return cos_k(hi, lo)
    if k == 2:
        return -sin_k(hi, lo)
    return -cos_k(hi, lo)


def cos(x):
    if x != x or abs(x) == INF:
        return NAN
    n, hi, lo = reduce_any(x)
    k = n & 3
    if k == 0:
        return cos_k(hi, lo)
    if k == 1:
        return -sin_k(hi, lo)
    if k == 2:
        return -cos_k(hi, lo)
    return sin_k(hi, lo)


def tan(x):
    if x != x or abs(x) == INF:
        return NAN
    if x == 0.0:
        return x
    n, hi, lo = reduce_any(x)
    return tan_k(hi, lo, (n & 1) == 1)


# ---------------------------------------------------------------- atan, atan2
def atan(x):
    if x != x:
        return x
    ax = abs(x)
    neg = x < 0.0 or (x == 0.0 and math.copysign(1.0, x) < 0)
    if ax >= 7.378697629483821e19:  # 2^66
        r = C['PIO2_HI'] + C['PIO2_LO']
        return -r if neg else r
    if ax < 7.450580596923828e-9:  # 2^-27
        return x
    if ax < 0.4375:
        idn = -1
        r = ax
    elif ax < 1.1875:
        if ax < 0.6875:
            idn = 0
            r = (2.0 * ax - 1.0) / (2.0 + ax)
        else:
            idn = 1
            r = (ax - 1.0) / (ax + 1.0)
    elif ax < 2.4375:
        idn = 2
        r = (ax - 1.5) / (1.0 + 1.5 * ax)
    else:
        idn = 3
        r = -1.0 / ax
    z = r * r
    q = (r * z) * horner(C['ATAN'], z)
    if idn < 0:
        res = r + q
    else:
        hi, lo = [(C['ATAN_0.5_HI'], C['ATAN_0.5_LO']), (C['ATAN_1.0_HI'], C['ATAN_1.0_LO']),
                  (C['ATAN_1.5_HI'], C['ATAN_1.5_LO']), (C['PIO2_HI'], C['PIO2_LO'])][idn]
        res = hi - (((-q) - lo) - r)
    return -res if neg else res


def expo(x):
    return (bits(x) >> 52) & 2047


def atan2(y, x):
    if x != x or y != y:
        return NAN
    if x == 1.0:
        return atan(y)
    sx = math.copysign(1.0, x) < 0
    sy = math.copysign(1.0, y) < 0
    m = 2 * int(sx) + int(sy)
    if y == 0.0:
        if m < 2:
            return y
        return C['PI_HI'] if m == 2 else -C['PI_HI']
    if x == 0.0:
        return -C['PIO2_HI'] if sy else C['PIO2_HI']
    if abs(x) == INF:
        if abs(y) == INF:
            return [C['PI_HI'] / 4, -C['PI_HI'] / 4, 3.0 * C['PI_HI'] / 4, -3.0 * C['PI_HI'] / 4][m]
        return [0.0, -0.0, C['PI_HI'], -C['PI_HI']][m]
    if abs(y) == INF:
        return -C['PIO2_HI'] if sy else C['PIO2_HI']
    k = expo(y) - expo(x)
    if k > 60:
        z = C['PIO2_HI'] + 0.5 * C['PI_LO']
        m &= 1
    elif sx and k < -60:
        z = 0.0
    else:
        z = atan(abs(y / x))
    if m == 0:
        return z
    if m == 1:
        return -z
    if m == 2:
        return C['PI_HI'] - (z - C['PI_LO'])
    return (z - C['PI_LO']) - C['PI_HI']


# ---------------------------------------------------------------- exp, log
def scalb(r, n):
    if n > 1023:
        return r * fb(2046 << 52) * fb((n - 1023 + 1023) << 52)
    if n < -1021:
        return r * fb((n + 1000 + 1023) << 52) * fb((-1000 + 1023) << 52)
    return r * fb((n + 1023) << 52)


def exp(x):
    if x != x:
        return x
    if x > 709.782712893384:
        return INF
    if x < -745.1332191019412:
        return 0.0
    if abs(x) < 5.551115123125783e-17:
        return 1.0 + x
    fn = math.floor(x * C['INV_LN2'] + 0.5) * 1.0
    n = int(fn)
    hi = x - fn * C['LN2_HI']
    lo = fn * C['LN2_LO']
    r = hi - lo
    corr = (hi - r) - lo
    p = r + (r * r) * horner(C['EXP'], r)
    return scalb(1.0 + (p + corr * (1.0 + p)), n)


def log(x):
    if x != x:
        return x
    if x < 0.0:
        return NAN
    if x == 0.0:
        return -INF
    if x == INF:
        return x
    k = 0
    if x < 2.2250738585072014e-308:
        x *= 18014398509481984.0
        k = -54
    b = bits(x)
    k += (b >> 52) - 1023
    m = fb((b & 0xfffffffffffff) | (1023 << 52))
    if m > 1.4142135623730951:
        m *= 0.5
        k += 1
    f = m - 1.0
    s = f / (2.0 + f)
    z = s * s
    R = z * horner(C['LOG'], z)
    hfsq = 0.5 * f * f
    if k == 0:
        return f - (hfsq - s * (hfsq + R))
    kf = float(k)
    return kf * C['LN2_HI'] - ((hfsq - (s * (hfsq + R) + kf * C['LN2_LO'])) - f)


# ---------------------------------------------------------------- double-double helpers
def fast_two_sum(a, b):  # |a| >= |b|
    s = a + b
    return s, b - (s - a)


def dd_add(ah, al, bh, bl):
    s, e = two_sum(ah, bh)
    e += al + bl
    return fast_two_sum(s, e)


def dd_mul(ah, al, bh, bl):
    p, e = two_prod(ah, bh)
    e += ah * bl + al * bh
    return fast_two_sum(p, e)


def dd_log(x):
    """ln x for x > 0 finite as (hi, lo), relative error about 2^-68."""
    k = 0
    if x < 2.2250738585072014e-308:
        x *= 18014398509481984.0
        k = -54
    b = bits(x)
    k += (b >> 52) - 1023
    m = fb((b & 0xfffffffffffff) | (1023 << 52))
    if m > 1.4142135623730951:
        m *= 0.5
        k += 1
    f = m - 1.0
    dh, dl = two_sum(2.0, f)
    q1 = f / dh
    p, e = two_prod(q1, dh)
    rem = ((f - p) - e) - q1 * dl
    q2 = rem / dh
    sh, sl = fast_two_sum(q1, q2)
    # s^2 and s^3 in double-double
    zh, zl = dd_mul(sh, sl, sh, sl)
    cubh, cubl = dd_mul(zh, zl, sh, sl)
    th, tl = dd_mul(cubh, cubl, C['TWO_THIRDS_HI'], C['TWO_THIRDS_LO'])
    tail = (sh * zh * zh) * horner(C['LOGT'], zh)
    ah, al = dd_add(2.0 * sh, 2.0 * sl, th, tl)
    ah, al = dd_add(ah, al, tail, 0.0)
    if k == 0:
        return ah, al
    kf = float(k)
    kh, kl = two_prod(kf, C['LN2_FULL_HI'])
    kl += kf * C['LN2_FULL_LO']
    return dd_add(kh, kl, ah, al)


def pow_(x, y):
    if y == 0.0:
        return 1.0
    if x == 1.0:
        return 1.0
    if x != x or y != y:
        return NAN
    if abs(y) == INF:
        ax = abs(x)
        if ax == 1.0:
            return 1.0
        if (ax > 1.0) == (y > 0.0):
            return INF
        return 0.0
    yint = False
    yodd = False
    if abs(y) < 9007199254740992.0 and y == math.floor(y):
        yint = True
        yodd = (math.fmod(y, 2.0) != 0.0)
    elif abs(y) >= 9007199254740992.0:
        yint = True
    xneg = math.copysign(1.0, x) < 0
    if x == 0.0:
        if y < 0.0:
            return -INF if (xneg and yodd) else INF
        return -0.0 if (xneg and yodd) else 0.0
    if abs(x) == INF:
        if x > 0.0:
            return INF if y > 0.0 else 0.0
        if y > 0.0:
            return -INF if yodd else INF
        return -0.0 if yodd else 0.0
    if x < 0.0:
        if not yint:
            return NAN
        x = -x
    neg = xneg and yodd
    if y == 1.0:
        r = x
    elif y == 2.0:
        r = x * x
    elif y == -1.0:
        r = 1.0 / x
    elif y == 0.5:
        r = math.sqrt(x)
    elif abs(y) >= 1e300:
        r = INF if ((x > 1.0) == (y > 0.0)) else 0.0
    else:
        lh, ll = dd_log(x)
        ph, pl = two_prod(lh, y)
        pl += ll * y
        ph, pl = fast_two_sum(ph, pl)
        if ph > 709.782712893384 + 1e-9:
            r = INF
        elif ph < -745.2:
            r = 0.0
        else:
            r = exp_dd(ph, pl)
    return -r if neg else r


def exp_dd(ph, pl):
    fn = math.floor(ph * C['INV_LN2'] + 0.5) * 1.0
    n = int(fn)
    hi = ph - fn * C['LN2_HI']
    lo = fn * C['LN2_LO']
    r = hi - lo
    corr = ((hi - r) - lo) + pl
    p = r + (r * r) * horner(C['EXP'], r)
    return scalb(1.0 + (p + corr * (1.0 + p)), n)


# ---------------------------------------------------------------- cbrt
def cbrt(x):
    if x != x or x == 0.0 or abs(x) == INF:
        return x
    neg = x < 0.0
    a = -x if neg else x
    sc = 1.0
    if a < 2.2250738585072014e-308:
        a *= 18014398509481984.0
        sc = 3.814697265625e-06  # 2^-18
    elif a > 1.0715086071862673e301:  # 2^1000
        a *= 4.909093465297727e-91  # 2^-300
        sc = 1.2676506002282294e30  # 2^100
    b = bits(a)
    t = fb(b // 3 + 3071454945866678272)  # (2/3)*1023<<52 ... checked below
    for _ in range(3):
        t3 = t * t * t
        t = t * ((t3 + 2.0 * a) / (2.0 * t3 + a))
    # correction with the exact residual
    t2h, t2l = two_prod(t, t)
    p, e = two_prod(t2h, t)
    e += t2l * t
    resid = ((a - p) - e)
    t = t + resid / (3.0 * t2h)
    r = t * sc
    return -r if neg else r


def one_minus_sq(x):
    """1 - x*x for |x| <= 1, rounded once (the square is exact as a double-double)."""
    p, e = two_prod(x, x)
    u, v = two_sum(1.0, -p)
    return u + (v - e)


def asin(x):
    if not (abs(x) <= 1.0):
        return NAN
    return atan2(x, math.sqrt(one_minus_sq(x)))


def acos(x):
    if not (abs(x) <= 1.0):
        return NAN
    return atan2(math.sqrt(one_minus_sq(x)), x)
