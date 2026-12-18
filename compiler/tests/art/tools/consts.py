import os
import sys, json
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from fit import *
mp.mp.prec = 400


def trunc_bits(x, nb):
    """x cut to nb significant bits (toward zero)."""
    x = mp.mpf(x)
    if x == 0:
        return x
    e = int(mp.floor(mp.log(abs(x), 2))) + 1
    s = mp.mpf(2) ** (nb - e)
    return mp.floor(x * s) / s if x > 0 else mp.ceil(x * s) / s


def d(x):
    return float(mp.mpf(x))


C = {}
# --- pi/2 in pieces
pio2 = mp.pi / 2
p1 = trunc_bits(pio2, 33)
r = pio2 - p1
p2 = trunc_bits(r, 33)
r = r - p2
p3 = trunc_bits(r, 33)
r = r - p3
p4 = r
C['PIO2_1'] = d(p1)
C['PIO2_2'] = d(p2)
C['PIO2_3'] = d(p3)
C['PIO2_4'] = d(p4)
C['INV_PIO2'] = d(2 / mp.pi)
C['PIO2_HI'] = d(pio2)
C['PIO2_LO'] = d(pio2 - d(pio2))
C['PI_HI'] = d(mp.pi)
C['PI_LO'] = d(mp.pi - d(mp.pi))
# --- polynomials in z = r^2 on [0, (pi/4+0.002)^2]
b = (mp.pi / 4 + mp.mpf('0.002')) ** 2


def Ps(z):
    if z == 0:
        return mp.mpf(-1) / 6
    r = mp.sqrt(z)
    return (mp.sin(r) / r - 1) / z


def Pc(z):
    if z == 0:
        return mp.mpf(1) / 24
    r = mp.sqrt(z)
    return (mp.cos(r) - 1 + z / 2) / (z * z)


def Pt(z):
    if z == 0:
        return mp.mpf(1) / 3
    r = mp.sqrt(z)
    return (mp.tan(r) / r - 1) / z


C['SIN'] = [d(c) for c in fit(Ps, mp.mpf(0), b, 7)]
C['COS'] = [d(c) for c in fit(Pc, mp.mpf(0), b, 7)]
C['TAN'] = [d(c) for c in fit(Pt, mp.mpf(0), b, 17)]

# --- atan: reduce to |r| <= 7/16 ; A(z) = (atan(r)/r - 1)/z on [0, (7/16)^2]
bz = mp.mpf(7) / 16
bz = bz * bz * mp.mpf('1.002')


def Pa(z):
    if z == 0:
        return mp.mpf(-1) / 3
    r = mp.sqrt(z)
    return (mp.atan(r) / r - 1) / z


for dg in range(8, 16):
    c = fit(Pa, mp.mpf(0), bz, dg)
    e = err(Pa, c, mp.mpf(0), bz, 200)
    print('atan', dg, mp.nstr(e, 3))
C['ATAN'] = [d(c) for c in fit(Pa, mp.mpf(0), bz, 12)]
# atan(0.5), atan(1.5): hi (53 bit) + lo
for name, v in (('0.5', mp.mpf(1) / 2), ('1.5', mp.mpf(3) / 2), ('1.0', mp.mpf(1))):
    a = mp.atan(v)
    C['ATAN_' + name + '_HI'] = d(a)
    C['ATAN_' + name + '_LO'] = d(a - d(a))

# --- exp: e^r = 1 + r + r^2 E(r) on |r| <= 0.35 (ln2/2 + eps)
rb = mp.log(2) / 2 + mp.mpf('0.001')


def Ee(r):
    if abs(r) < mp.mpf(10) ** -20:
        return mp.mpf(1) / 2 + r / 6 + r * r / 24
    return (mp.exp(r) - 1 - r) / (r * r)


for dg in range(8, 16):
    c = fit(Ee, -rb, rb, dg)
    e = err(Ee, c, -rb, rb, 200)
    print('exp', dg, mp.nstr(e, 3))
C['EXP'] = [d(c) for c in fit(Ee, -rb, rb, 12)]
l2 = mp.log(2)
lh = trunc_bits(l2, 42)
C['LN2_HI'] = d(lh)
C['LN2_LO'] = d(l2 - lh)
C['INV_LN2'] = d(1 / l2)
# --- log: R(z)/z, ln(m) = f - hfsq + s*(hfsq + z*R(z)),  z = s^2 <= (0.1716)^2 ; zR = sum 2 z^i/(2i+1)
sb = ((mp.sqrt(2) - 1) / (mp.sqrt(2) + 1)) ** 2 * mp.mpf('1.01')


def Rl(z):
    if z == 0:
        return mp.mpf(2) / 3
    s = mp.sqrt(z)
    return (2 * mp.atanh(s) - 2 * s) / (s * z)  # sum_{i>=1} 2 z^(i-1)/(2i+1)


for dg in range(4, 12):
    c = fit(Rl, mp.mpf(0), sb, dg)
    e = err(Rl, c, mp.mpf(0), sb, 200)
    print('log', dg, mp.nstr(e, 3))
C['LOG'] = [d(c) for c in fit(Rl, mp.mpf(0), sb, 8)]
C['LN2'] = d(l2)
C['LN2_LO_FULL'] = d(l2 - d(l2))

# --- pow: ln m = 2s + (2/3) s^3 + s^5 T(z), T = (2 atanh(s) - 2s - 2 s^3/3)/s^5
def Tl(z):
    if z < mp.mpf(10) ** -30:
        return mp.mpf(2) / 5
    s = mp.sqrt(z)
    return (2 * mp.atanh(s) - 2 * s - 2 * s ** 3 / 3) / s ** 5


for dg in range(4, 10):
    c = fit(Tl, mp.mpf(0), sb, dg)
    e = err(Tl, c, mp.mpf(0), sb, 200)
    print('logT', dg, mp.nstr(e, 3))
C['LOGT'] = [d(c) for c in fit(Tl, mp.mpf(0), sb, 7)]
t23 = mp.mpf(2) / 3
C['TWO_THIRDS_HI'] = d(t23)
C['TWO_THIRDS_LO'] = d(t23 - d(t23))
C['LN2_FULL_HI'] = d(l2)
C['LN2_FULL_LO'] = d(l2 - d(l2))
C['LN2_FULL_LO2'] = d(l2 - d(l2) - d(l2 - d(l2)))
C['INV_LN2_HI'] = d(1 / l2)
C['INV_LN2_LO'] = d(1 / l2 - d(1 / l2))
C['LN10_INV_HI'] = d(1 / mp.log(10))
C['LN10_INV_LO'] = d(1 / mp.log(10) - d(1 / mp.log(10)))

# --- 2/pi in 24-bit limbs
n = 56
mp.mp.prec = 1700
x = 2 / mp.pi
limbs = []
for k in range(n):
    x = x * 2 ** 24
    q = int(mp.floor(x))
    limbs.append(q)
    x = x - q
C['TWO_OVER_PI'] = limbs
json.dump(C, open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "consts.json"), 'w'))
for k, v in C.items():
    print(k, v if not isinstance(v, list) else len(v))
