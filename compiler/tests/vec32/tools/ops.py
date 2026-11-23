"""The operations of `tests/vec32`: one table, two readers. `python -I ops.py > ../src/ops.sq` writes the Siqod program that draws the
arguments of each operation and hashes its result; `golden_vec32.py` draws the same arguments (the same SplitMix64 stream, in the
same order) and computes the results with `mirror32.py`. An entry is `(name, arguments, result, Siqod expression, Python
expression)`: the arguments are written `f` (any single, some of them zeros, ones and halves), `g` (an angle), `p` (a positive
number), `t` (0 to 1), `v2 v3 v4 q m3 m4`; the expressions name them `a b c d e f`.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

S = "vec32."


def vec_ops(n):
    T = f"Vec{n}"
    v = f"v{n}"
    r = []
    r.append((f"{v}_add", f"{v} {v}", v, "a + b", "M.add(a, b)"))
    r.append((f"{v}_sub", f"{v} {v}", v, "a - b", "M.sub(a, b)"))
    r.append((f"{v}_mul", f"{v} {v}", v, "a * b", "M.mul(a, b)"))
    r.append((f"{v}_div", f"{v} {v}", v, "a / b", "M.div(a, b)"))
    r.append((f"{v}_scale", f"{v} f", v, "a * b", "M.scale(a, b)"))
    r.append((f"{v}_scale_l", f"f {v}", v, "a * b", "M.scale_l(a, b)"))
    r.append((f"{v}_div_s", f"{v} f", v, "a / b", "M.div_s(a, b)"))
    r.append((f"{v}_neg", f"{v}", v, "-a", "M.neg(a)"))
    r.append((f"{v}_dot", f"{v} {v}", "f", "a.dot(b)", "M.dot(a, b)"))
    r.append((f"{v}_length_sq", f"{v}", "f", "a.length_sq()", "M.length_sq(a)"))
    r.append((f"{v}_length", f"{v}", "f", "a.length()", "M.length(a)"))
    r.append((f"{v}_distance", f"{v} {v}", "f", "a.distance(b)", "M.distance(a, b)"))
    r.append((f"{v}_normalize", f"{v}", v, "a.normalize()", "M.normalize(a)"))
    r.append((f"{v}_abs", f"{v}", v, "a.abs()", "M.vabs(a)"))
    r.append((f"{v}_floor", f"{v}", v, "a.floor()", "M.vfloor(a)"))
    r.append((f"{v}_fract", f"{v}", v, "a.fract()", "M.vfract(a)"))
    r.append((f"{v}_min", f"{v} {v}", v, "a.min(b)", "M.vmin(a, b)"))
    r.append((f"{v}_max", f"{v} {v}", v, "a.max(b)", "M.vmax(a, b)"))
    r.append((f"{v}_clamp", f"{v} {v} {v}", v, "a.clamp(b, c)", "M.vclamp(a, b, c)"))
    r.append((f"{v}_lerp", f"{v} {v} t", v, "a.lerp(b, c)", "M.vlerp(a, b, c)"))
    r.append((f"{v}_mix", f"{v} {v} t", v, "a.mix(b, c)", "M.vlerp(a, b, c)"))
    r.append((f"{v}_reflect", f"{v} {v}", v, "a.reflect(b.normalize())", "M.reflect(a, M.normalize(b))"))
    r.append((f"{v}_angle_to", f"{v} {v}", "f", "a.angle_to(b)", "M.angle_to(a, b)"))
    r.append((f"{v}_approx_eq", f"{v} {v} p", "b", "a.approx_eq(b, c)", "M.approx_eq(a, b, c)"))
    r.append((f"{v}_approx_self", f"{v} p", "b", "a.approx_eq(a, b)", "M.approx_eq(a, a, b)"))
    r.append((f"{v}_is_finite", f"{v}", "b", "a.is_finite()", "M.is_finite(a)"))
    return r


OPS = [
    ("step", "f f", "f", "vec32.step(a, b)", "M.step(a, b)"),
    ("clamp", "f f f", "f", "vec32.clamp(a, b, c)", "M.clamp(a, b, c)"),
    ("saturate", "f", "f", "vec32.saturate(a)", "M.saturate(a)"),
    ("lerp", "f f t", "f", "vec32.lerp(a, b, c)", "M.lerp(a, b, c)"),
    ("mix", "f f f", "f", "vec32.mix(a, b, c)", "M.lerp(a, b, c)"),
    ("smoothstep", "f f f", "f", "vec32.smoothstep(a, b, c)", "M.smoothstep(a, b, c)"),
    ("smootherstep", "f f f", "f", "vec32.smootherstep(a, b, c)", "M.smootherstep(a, b, c)"),
]
for n in (2, 3, 4):
    OPS += vec_ops(n)
OPS += [
    ("v2_perp", "v2", "v2", "a.perp()", "M.perp(a)"),
    ("v2_cross", "v2 v2", "f", "a.cross(b)", "M.cross2(a, b)"),
    ("v2_rotate", "v2 g", "v2", "a.rotate(b)", "M.rotate2(a, b)"),
    ("v2_from_angle", "g", "v2", "vec32.Vec2.from_angle(a)", "M.from_angle(a)"),
    ("v2_angle", "v2", "f", "a.angle()", "M.angle2(a)"),
    ("v2_extend", "v2 f", "v3", "a.extend(b)", "(a[0], a[1], b)"),
    ("v3_cross", "v3 v3", "v3", "a.cross(b)", "M.cross3(a, b)"),
    ("v3_extend", "v3 f", "v4", "a.extend(b)", "(a[0], a[1], a[2], b)"),
    ("v3_xy", "v3", "v2", "a.xy()", "(a[0], a[1])"),
    ("v4_xyz", "v4", "v3", "a.xyz()", "(a[0], a[1], a[2])"),
    ("v4_xy", "v4", "v2", "a.xy()", "(a[0], a[1])"),
    ("q_from_axis_angle", "v3 g", "q", "vec32.Quat.from_axis_angle(a, b)", "M.q_axis_angle(a, b)"),
    ("q_to_axis_angle", "q", "va", "a.to_axis_angle()", "M.q_to_axis_angle(a)"),
    ("q_from_to", "v3 v3", "q", "vec32.Quat.from_to(a, b)", "M.q_from_to(a, b)"),
    ("q_dot", "q q", "f", "a.dot(b)", "M.dot(a, b)"),
    ("q_length", "q", "f", "a.length()", "M.root(M.dot(a, a))"),
    ("q_normalize", "q", "q", "a.normalize()", "M.q_normalize(a)"),
    ("q_conjugate", "q", "q", "a.conjugate()", "M.q_conjugate(a)"),
    ("q_inverse", "q", "q", "a.inverse()", "M.q_inverse(a)"),
    ("q_rotate", "q v3", "v3", "a.rotate(b)", "M.q_rotate(a, b)"),
    ("q_mul_v", "q v3", "v3", "a * b", "M.q_rotate(a, b)"),
    ("q_slerp", "q q t", "q", "a.slerp(b, c)", "M.q_slerp(a, b, c)"),
    ("q_nlerp", "q q t", "q", "a.nlerp(b, c)", "M.q_nlerp(a, b, c)"),
    ("q_mul", "q q", "q", "a * b", "M.q_mul(a, b)"),
    ("q_approx_eq", "q q p", "b", "a.approx_eq(b, c)", "M.approx_eq(a, b, c)"),
    ("m3_from_quat", "q", "m3", "vec32.Mat3.from_quat(a)", "M.m3_from_quat(a)"),
    ("m3_rotation", "v3 g", "m3", "vec32.Mat3.rotation(a, b)", "M.m3_from_quat(M.q_axis_angle(a, b))"),
    ("m3_transpose", "m3", "m3", "a.transpose()", "M.m3_transpose(a)"),
    ("m3_determinant", "m3", "f", "a.determinant()", "M.m3_det(a)"),
    ("m3_inverse", "m3", "o3", "a.inverse()", "M.m3_inverse(a)"),
    ("m3_transform", "m3 v3", "v3", "a.transform(b)", "M.m3_transform(a, b)"),
    ("m3_mul_v", "m3 v3", "v3", "a * b", "M.m3_transform(a, b)"),
    ("m3_mul", "m3 m3", "m3", "a * b", "M.m3_mul(a, b)"),
    ("m3_col_row", "m3", "v3", "a.col(1) + a.row(2)", "M.add((a[3], a[4], a[5]), (a[2], a[5], a[8]))"),
    ("m4_from_quat", "q", "m4", "vec32.Mat4.from_quat(a)", "M.m4_from_quat(a)"),
    ("m4_translation", "v3", "m4", "vec32.Mat4.translation(a)", "M.m4_translation(a)"),
    ("m4_scaling", "v3", "m4", "vec32.Mat4.scaling(a)", "M.m4_scaling(a)"),
    ("m4_rotation", "v3 g", "m4", "vec32.Mat4.rotation(a, b)", "M.m4_from_quat(M.q_axis_angle(a, b))"),
    ("m4_rotation_x", "g", "m4", "vec32.Mat4.rotation_x(a)", "M.m4_rotation_x(a)"),
    ("m4_rotation_y", "g", "m4", "vec32.Mat4.rotation_y(a)", "M.m4_rotation_y(a)"),
    ("m4_rotation_z", "g", "m4", "vec32.Mat4.rotation_z(a)", "M.m4_rotation_z(a)"),
    ("m4_from_mat3", "m3", "m4", "vec32.Mat4.from_mat3(a)", "M.m4_from_mat3(a)"),
    ("m4_from_trs", "v3 q v3", "m4", "vec32.Mat4.from_trs(a, b, c)", "M.m4_from_trs(a, b, c)"),
    ("m4_look_at", "v3 v3 v3", "m4", "vec32.Mat4.look_at(a, b, c)", "M.m4_look_at(a, b, c)"),
    ("m4_perspective", "g p p p", "m4", "vec32.Mat4.perspective(a, b, c, d)", "M.m4_perspective(a, b, c, d)"),
    ("m4_perspective_gl", "g p p p", "m4", "vec32.Mat4.perspective_gl(a, b, c, d)", "M.m4_perspective_gl(a, b, c, d)"),
    ("m4_orthographic", "f f f f p p", "m4", "vec32.Mat4.orthographic(a, b, c, d, e, f)", "M.m4_ortho(a, b, c, d, e, f)"),
    ("m4_orthographic_gl", "f f f f p p", "m4", "vec32.Mat4.orthographic_gl(a, b, c, d, e, f)", "M.m4_ortho_gl(a, b, c, d, e, f)"),
    ("m4_to_mat3", "m4", "m3", "a.to_mat3()", "M.m4_to_mat3(a)"),
    ("m4_transpose", "m4", "m4", "a.transpose()", "M.m4_transpose(a)"),
    ("m4_transform", "m4 v4", "v4", "a.transform(b)", "M.m4_transform(a, b)"),
    ("m4_mul_v", "m4 v4", "v4", "a * b", "M.m4_transform(a, b)"),
    ("m4_transform_point", "m4 v3", "v3", "a.transform_point(b)", "M.m4_point(a, b)"),
    ("m4_transform_dir", "m4 v3", "v3", "a.transform_dir(b)", "M.m4_dir(a, b)"),
    ("m4_project_point", "m4 v3", "v3", "a.project_point(b)", "M.m4_project(a, b)"),
    ("m4_determinant", "m4", "f", "a.determinant()", "M.m4_det(a)"),
    ("m4_inverse", "m4", "o4", "a.inverse()", "M.m4_inverse(a)"),
    ("m4_mul", "m4 m4", "m4", "a * b", "M.m4_mul(a, b)"),
    ("m4_chain", "m4 m4 m4", "m4", "a * b * c", "M.m4_mul(M.m4_mul(a, b), c)"),
    ("m4_col_row", "m4", "v4", "a.col(2) + a.row(3)", "M.add((a[8], a[9], a[10], a[11]), (a[3], a[7], a[11], a[15]))"),
    ("v2_to_f64", "v2", "v2", "vec32.Vec2.from_f64(a.to_f64())", "a"),
    ("v3_to_f64", "v3", "v3", "vec32.Vec3.from_f64(a.to_f64())", "a"),
    ("v4_to_f64", "v4", "v4", "vec32.Vec4.from_f64(a.to_f64())", "a"),
    ("q_to_f64", "q", "q", "vec32.Quat.from_f64(a.to_f64())", "a"),
    ("m3_to_f64", "m3", "m3", "vec32.Mat3.from_f64(a.to_f64())", "a"),
    ("m4_to_f64", "m4", "m4", "vec32.Mat4.from_f64(a.to_f64())", "a"),
    ("v3_from_f64", "d3", "v3", "vec32.Vec3.from_f64(a)", "a"),
    ("m4_from_f64", "d4", "m4", "vec32.Mat4.from_f64(a)", "a"),
]

LETTERS = "abcdef"
DRAW = {
    "f": "gen.fv(mut rng)", "g": "gen.ang(mut rng)", "p": "gen.pos(mut rng)", "t": "gen.unit(mut rng)",
    "v2": "gen.v2(mut rng)", "v3": "gen.v3(mut rng)", "v4": "gen.v4(mut rng)", "q": "gen.quat(mut rng)",
    "m3": "gen.mat3(mut rng)", "m4": "gen.mat4(mut rng)",
    "d3": "gen.dvec3(mut rng)", "d4": "gen.dmat4(mut rng)",
}
HASH = {
    "f": "gen.hf(h, {e})", "b": "gen.hb(h, {e})",
    "v2": "gen.hl(h, ({e}).to_list())", "v3": "gen.hl(h, ({e}).to_list())", "v4": "gen.hl(h, ({e}).to_list())",
    "m3": "gen.hl(h, ({e}).to_list())", "m4": "gen.hl(h, ({e}).to_list())",
    "q": "gen.hl(h, gen.ql({e}))",
    "va": "gen.hva(h, {e})",
    "o3": "gen.ho3(h, {e})", "o4": "gen.ho4(h, {e})",
}


def siq():
    out = "// Written by `tools/ops.py`: the operations of `tests/vec32`, each drawing its arguments from the stream and hashing its result.\n"
    out += "use std.vec\nuse std.vec32\nuse pkg.gen\n\n"
    out += "pub fn names() -> List[Str] {\n    [" + ", ".join(f'"{o[0]}"' for o in OPS) + "]\n}\n\n"
    out += "/// The hash `h` with the result of operation `fi` on the next arguments of the stream mixed in.\n"
    out += "pub fn step(fi: Int, mut rng: gen.Split, h: U64) -> U64 {\n"
    for i, (name, args, res, e, _) in enumerate(OPS):
        out += f"    if fi == {i} {{\n"
        for k, a in enumerate(args.split()):
            out += f"        let {LETTERS[k]} = {DRAW[a]}\n"
        out += f"        return {HASH[res].format(e=e)}\n    }}\n"
    out += "    h\n}\n"
    return out


if __name__ == "__main__":
    sys.stdout.reconfigure(newline="\n")
    sys.stdout.write(siq())
