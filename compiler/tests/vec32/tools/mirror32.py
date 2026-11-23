"""The forms of `std.vec32` written again, from the rules of `std.vec` and with numpy's real `float32` (every `+ - * /` and `sqrt`
rounds once to single, as the machine's single instructions do), for the goldens of `tests/vec32` (5.11a1). Nothing is shared with
the library but the written rules: a vector is a tuple of `float32`, a matrix a list of nine or sixteen, column by column.
`sin cos tan acos atan2` are the functions of `std.math` (the Python mirror of the art tests, `art/tools/proto.py`, which the
`F64` goldens already check against mpmath) rounded to single, as the `F32` methods are.
"""
import os
import sys

import numpy as np

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "art", "tools"))
import proto as P

F = np.float32
np.seterr(all="ignore")
Z = F(0.0)
ONE = F(1.0)
TWO = F(2.0)
NAN = F(float("nan"))


def num(x):
    return F(x)


# ---- the functions of `std.math` rounded to single (a not-a-number or an infinity gives not-a-number)
def _fin(x):
    return x - x == Z


def sin(x):
    return F(P.sin(float(x))) if _fin(x) else NAN


def cos(x):
    return F(P.cos(float(x))) if _fin(x) else NAN


def tan(x):
    return F(P.tan(float(x))) if _fin(x) else NAN


def acos(x):
    return F(P.acos(float(x))) if x == x else NAN


def atan2(y, x):
    return F(P.atan2(float(y), float(x))) if y == y and x == x else NAN


def root(x):
    return np.sqrt(x) if x >= Z else NAN


def _trunc(x):
    x = float(x)
    if not (x < 4503599627370496.0 and x > -4503599627370496.0):
        return x
    return float(int(x))


def fl(x):
    # `F32.floor` of `core` goes through a whole number, as the `F32` goldens (`f32/tools/golden_f32.py`) say: it keeps no
    # sign of zero (`floor(-0.0)` is 0.0), unlike numpy's.
    t = _trunc(x)
    return F(t - 1.0 if t > float(x) else t)


def ab(x):
    return np.abs(x)


# ---- scalars
def step(e, x):
    return Z if x < e else ONE


def clamp(x, lo, hi):
    return lo if x < lo else (hi if x > hi else x)


def saturate(x):
    return Z if x < Z else (ONE if x > ONE else x)


def lerp(a, b, t):
    return a * (ONE - t) + b * t


def smoothstep(e0, e1, x):
    t = saturate((x - e0) / (e1 - e0))
    return t * t * (F(3.0) - TWO * t)


def smootherstep(e0, e1, x):
    t = saturate((x - e0) / (e1 - e0))
    return t * t * t * (t * (t * F(6.0) - F(15.0)) + F(10.0))


# ---- vectors: tuples of any size
def add(a, b):
    return tuple(x + y for x, y in zip(a, b))


def sub(a, b):
    return tuple(x - y for x, y in zip(a, b))


def mul(a, b):
    return tuple(x * y for x, y in zip(a, b))


def div(a, b):
    return tuple(x / y for x, y in zip(a, b))


def scale(a, s):
    return tuple(x * s for x in a)


def scale_l(s, a):
    return tuple(s * x for x in a)


def div_s(a, s):
    return tuple(x / s for x in a)


def neg(a):
    return tuple(-x for x in a)


def dot(a, b):
    s = a[0] * b[0]
    for x, y in zip(a[1:], b[1:]):
        s = s + x * y
    return s


def length_sq(a):
    return dot(a, a)


def length(a):
    return root(dot(a, a))


def distance(a, b):
    return length(sub(a, b))


def normalize(a):
    l = length(a)
    if l > Z and l - l == Z:
        return tuple(x / l for x in a)
    return tuple(Z for _ in a)


def vabs(a):
    return tuple(ab(x) for x in a)


def vfloor(a):
    return tuple(fl(x) for x in a)


def vfract(a):
    return tuple(x - fl(x) for x in a)


def vmin(a, b):
    return tuple(y if y < x else x for x, y in zip(a, b))


def vmax(a, b):
    return tuple(y if y > x else x for x, y in zip(a, b))


def vclamp(a, lo, hi):
    return tuple(clamp(x, l, h) for x, l, h in zip(a, lo, hi))


def vlerp(a, b, t):
    return tuple(lerp(x, y, t) for x, y in zip(a, b))


def reflect(v, n):
    return sub(v, scale(n, TWO * dot(v, n)))


def angle_to(a, b):
    d = length(a) * length(b)
    if d > Z:
        return acos(clamp(dot(a, b) / d, F(-1.0), ONE))
    return Z


def approx_eq(a, b, eps):
    return all(ab(x - y) <= eps for x, y in zip(a, b))


def is_finite(a):
    return all(x - x == Z for x in a)


def perp(a):
    return (-a[1], a[0])


def cross2(a, b):
    return a[0] * b[1] - a[1] * b[0]


def rotate2(a, angle):
    c = cos(angle)
    s = sin(angle)
    return (a[0] * c - a[1] * s, a[0] * s + a[1] * c)


def from_angle(angle):
    return (cos(angle), sin(angle))


def angle2(a):
    return atan2(a[1], a[0])


def cross3(a, b):
    return (a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0])


# ---- quaternions: (x, y, z, w)
def q_axis_angle(axis, angle):
    a = normalize(axis)
    h = angle * F(0.5)
    s = sin(h)
    return (a[0] * s, a[1] * s, a[2] * s, cos(h))


def q_normalize(q):
    l = root(dot(q, q))
    if l > Z and l - l == Z:
        return tuple(x / l for x in q)
    return (Z, Z, Z, ONE)


def q_to_axis_angle(q0):
    q = q_normalize(q0)
    s = root(ONE - q[3] * q[3])
    angle = TWO * acos(clamp(q[3], F(-1.0), ONE))
    if s < F(1e-12):
        return ((ONE, Z, Z), Z)
    return ((q[0] / s, q[1] / s, q[2] / s), angle)


def q_from_to(frm, to):
    a = normalize(frm)
    b = normalize(to)
    d = dot(a, b)
    if d < F(-0.999999):
        ax = cross3(a, (ONE, Z, Z))
        if length_sq(ax) < F(1e-12):
            ax = cross3(a, (Z, ONE, Z))
        return q_axis_angle(ax, F(3.141592653589793))
    c = cross3(a, b)
    return q_normalize((c[0], c[1], c[2], ONE + d))


def q_conjugate(q):
    return (-q[0], -q[1], -q[2], q[3])


def q_inverse(q):
    d = dot(q, q)
    return (-q[0] / d, -q[1] / d, -q[2] / d, q[3] / d)


def q_rotate(q, v):
    qv = (q[0], q[1], q[2])
    t = scale(cross3(qv, v), TWO)
    return add(add(v, scale(t, q[3])), cross3(qv, t))


def q_nlerp(a, b0, t):
    b = (-b0[0], -b0[1], -b0[2], -b0[3]) if dot(a, b0) < Z else b0
    return q_normalize(tuple(lerp(x, y, t) for x, y in zip(a, b)))


def q_slerp(a, o, t):
    b = o
    d = dot(a, o)
    if d < Z:
        b = (-o[0], -o[1], -o[2], -o[3])
        d = -d
    if d > F(0.9995):
        return q_nlerp(a, b, t)
    theta = acos(d)
    s = sin(theta)
    wa = sin((ONE - t) * theta) / s
    wb = sin(t * theta) / s
    return tuple(x * wa + y * wb for x, y in zip(a, b))


def q_mul(a, o):
    return (a[3] * o[0] + a[0] * o[3] + a[1] * o[2] - a[2] * o[1],
            a[3] * o[1] - a[0] * o[2] + a[1] * o[3] + a[2] * o[0],
            a[3] * o[2] + a[0] * o[1] - a[1] * o[0] + a[2] * o[3],
            a[3] * o[3] - a[0] * o[0] - a[1] * o[1] - a[2] * o[2])


# ---- matrices: lists, column by column
def m3_from_quat(q):
    x2 = q[0] + q[0]
    y2 = q[1] + q[1]
    z2 = q[2] + q[2]
    xx = q[0] * x2
    xy = q[0] * y2
    xz = q[0] * z2
    yy = q[1] * y2
    yz = q[1] * z2
    zz = q[2] * z2
    wx = q[3] * x2
    wy = q[3] * y2
    wz = q[3] * z2
    return [ONE - (yy + zz), xy + wz, xz - wy, xy - wz, ONE - (xx + zz), yz + wx, xz + wy, yz - wx, ONE - (xx + yy)]


def m3_transpose(a):
    return [a[0], a[3], a[6], a[1], a[4], a[7], a[2], a[5], a[8]]


def m3_det(a):
    return a[0] * (a[4] * a[8] - a[7] * a[5]) - a[3] * (a[1] * a[8] - a[7] * a[2]) + a[6] * (a[1] * a[5] - a[4] * a[2])


def m3_inverse(a):
    c0 = a[4] * a[8] - a[7] * a[5]
    c1 = a[7] * a[2] - a[1] * a[8]
    c2 = a[1] * a[5] - a[4] * a[2]
    det = a[0] * c0 + a[3] * c1 + a[6] * c2
    if not (det != Z) or det - det != Z:
        return None
    d = ONE / det
    return [c0 * d, c1 * d, c2 * d, (a[6] * a[5] - a[3] * a[8]) * d, (a[0] * a[8] - a[6] * a[2]) * d, (a[3] * a[2] - a[0] * a[5]) * d,
            (a[3] * a[7] - a[6] * a[4]) * d, (a[6] * a[1] - a[0] * a[7]) * d, (a[0] * a[4] - a[3] * a[1]) * d]


def m3_transform(a, v):
    return (a[0] * v[0] + a[3] * v[1] + a[6] * v[2], a[1] * v[0] + a[4] * v[1] + a[7] * v[2], a[2] * v[0] + a[5] * v[1] + a[8] * v[2])


def mat_mul(a, b, n):
    out = []
    for c in range(n):
        for r in range(n):
            s = a[r] * b[c * n]
            for k in range(1, n):
                s = s + a[k * n + r] * b[c * n + k]
            out.append(s)
    return out


def m3_mul(a, b):
    return mat_mul(a, b, 3)


def m4_mul(a, b):
    return mat_mul(a, b, 4)


def m4_identity():
    return [ONE, Z, Z, Z, Z, ONE, Z, Z, Z, Z, ONE, Z, Z, Z, Z, ONE]


def m4_translation(t):
    return [ONE, Z, Z, Z, Z, ONE, Z, Z, Z, Z, ONE, Z, t[0], t[1], t[2], ONE]


def m4_scaling(s):
    return [s[0], Z, Z, Z, Z, s[1], Z, Z, Z, Z, s[2], Z, Z, Z, Z, ONE]


def m4_from_mat3(m):
    return [m[0], m[1], m[2], Z, m[3], m[4], m[5], Z, m[6], m[7], m[8], Z, Z, Z, Z, ONE]


def m4_from_quat(q):
    return m4_from_mat3(m3_from_quat(q))


def m4_rotation_x(angle):
    c = cos(angle)
    s = sin(angle)
    return [ONE, Z, Z, Z, Z, c, s, Z, Z, -s, c, Z, Z, Z, Z, ONE]


def m4_rotation_y(angle):
    c = cos(angle)
    s = sin(angle)
    return [c, Z, -s, Z, Z, ONE, Z, Z, s, Z, c, Z, Z, Z, Z, ONE]


def m4_rotation_z(angle):
    c = cos(angle)
    s = sin(angle)
    return [c, s, Z, Z, -s, c, Z, Z, Z, Z, ONE, Z, Z, Z, Z, ONE]


def m4_from_trs(t, r, s):
    return m4_mul(m4_mul(m4_translation(t), m4_from_quat(r)), m4_scaling(s))


def m4_look_at(eye, target, up):
    f = normalize(sub(target, eye))
    s = normalize(cross3(f, up))
    u = cross3(s, f)
    return [s[0], u[0], -f[0], Z, s[1], u[1], -f[1], Z, s[2], u[2], -f[2], Z, -dot(s, eye), -dot(u, eye), dot(f, eye), ONE]


def m4_perspective(fov, aspect, near, far):
    f = ONE / tan(fov * F(0.5))
    d = near - far
    return [f / aspect, Z, Z, Z, Z, f, Z, Z, Z, Z, far / d, F(-1.0), Z, Z, near * far / d, Z]


def m4_perspective_gl(fov, aspect, near, far):
    f = ONE / tan(fov * F(0.5))
    d = near - far
    return [f / aspect, Z, Z, Z, Z, f, Z, Z, Z, Z, (far + near) / d, F(-1.0), Z, Z, TWO * far * near / d, Z]


def m4_ortho(l, r, b, t, n, f):
    w = r - l
    h = t - b
    d = n - f
    return [TWO / w, Z, Z, Z, Z, TWO / h, Z, Z, Z, Z, ONE / d, Z, -(r + l) / w, -(t + b) / h, n / d, ONE]


def m4_ortho_gl(l, r, b, t, n, f):
    w = r - l
    h = t - b
    d = n - f
    return [TWO / w, Z, Z, Z, Z, TWO / h, Z, Z, Z, Z, TWO / d, Z, -(r + l) / w, -(t + b) / h, (f + n) / d, ONE]


def m4_to_mat3(a):
    return [a[0], a[1], a[2], a[4], a[5], a[6], a[8], a[9], a[10]]


def m4_transpose(a):
    return [a[0], a[4], a[8], a[12], a[1], a[5], a[9], a[13], a[2], a[6], a[10], a[14], a[3], a[7], a[11], a[15]]


def m4_transform(a, v):
    return tuple(a[r] * v[0] + a[4 + r] * v[1] + a[8 + r] * v[2] + a[12 + r] * v[3] for r in range(4))


def m4_point(a, p):
    return tuple(a[r] * p[0] + a[4 + r] * p[1] + a[8 + r] * p[2] + a[12 + r] for r in range(3))


def m4_dir(a, d):
    return tuple(a[r] * d[0] + a[4 + r] * d[1] + a[8 + r] * d[2] for r in range(3))


def m4_project(a, p):
    w = a[3] * p[0] + a[7] * p[1] + a[11] * p[2] + a[15]
    return tuple((a[r] * p[0] + a[4 + r] * p[1] + a[8 + r] * p[2] + a[12 + r]) / w for r in range(3))


def m4_det(a):
    s0 = a[0] * a[5] - a[1] * a[4]
    s1 = a[0] * a[9] - a[1] * a[8]
    s2 = a[0] * a[13] - a[1] * a[12]
    s3 = a[4] * a[9] - a[5] * a[8]
    s4 = a[4] * a[13] - a[5] * a[12]
    s5 = a[8] * a[13] - a[9] * a[12]
    c5 = a[10] * a[15] - a[11] * a[14]
    c4 = a[6] * a[15] - a[7] * a[14]
    c3 = a[6] * a[11] - a[7] * a[10]
    c2 = a[2] * a[15] - a[3] * a[14]
    c1 = a[2] * a[11] - a[3] * a[10]
    c0 = a[2] * a[7] - a[3] * a[6]
    return s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0


def m4_inverse(a):
    (m00, m10, m20, m30, m01, m11, m21, m31, m02, m12, m22, m32, m03, m13, m23, m33) = a
    s0 = m00 * m11 - m10 * m01
    s1 = m00 * m12 - m10 * m02
    s2 = m00 * m13 - m10 * m03
    s3 = m01 * m12 - m11 * m02
    s4 = m01 * m13 - m11 * m03
    s5 = m02 * m13 - m12 * m03
    c5 = m22 * m33 - m32 * m23
    c4 = m21 * m33 - m31 * m23
    c3 = m21 * m32 - m31 * m22
    c2 = m20 * m33 - m30 * m23
    c1 = m20 * m32 - m30 * m22
    c0 = m20 * m31 - m30 * m21
    det = s0 * c5 - s1 * c4 + s2 * c3 + s3 * c2 - s4 * c1 + s5 * c0
    if not (det != Z) or det - det != Z:
        return None
    d = ONE / det
    i00 = (m11 * c5 - m12 * c4 + m13 * c3) * d
    i01 = (-m01 * c5 + m02 * c4 - m03 * c3) * d
    i02 = (m31 * s5 - m32 * s4 + m33 * s3) * d
    i03 = (-m21 * s5 + m22 * s4 - m23 * s3) * d
    i10 = (-m10 * c5 + m12 * c2 - m13 * c1) * d
    i11 = (m00 * c5 - m02 * c2 + m03 * c1) * d
    i12 = (-m30 * s5 + m32 * s2 - m33 * s1) * d
    i13 = (m20 * s5 - m22 * s2 + m23 * s1) * d
    i20 = (m10 * c4 - m11 * c2 + m13 * c0) * d
    i21 = (-m00 * c4 + m01 * c2 - m03 * c0) * d
    i22 = (m30 * s4 - m31 * s2 + m33 * s0) * d
    i23 = (-m20 * s4 + m21 * s2 - m23 * s0) * d
    i30 = (-m10 * c3 + m11 * c1 - m12 * c0) * d
    i31 = (m00 * c3 - m01 * c1 + m02 * c0) * d
    i32 = (-m30 * s3 + m31 * s1 - m32 * s0) * d
    i33 = (m20 * s3 - m21 * s1 + m22 * s0) * d
    return [i00, i10, i20, i30, i01, i11, i21, i31, i02, i12, i22, i32, i03, i13, i23, i33]
