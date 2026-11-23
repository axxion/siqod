"""Writes `compiler/std/vec.sq` (then `siq fmt` lays it out): the three vector types are one template over their
components, the matrices and the quaternion are written out. Run from the repository root:

    python -I compiler/tests/art/tools/gen_vec.py > compiler/std/vec.sq && siq fmt compiler/std/vec.sq
    python -I compiler/tests/art/tools/gen_vec.py --f32 > compiler/std/vec32.sq && siq fmt compiler/std/vec32.sq
"""
import re
import sys

HEAD = '''// Vectors, matrices and quaternions of `Float` for graphics and games (5.11a), deterministic: only `+ - * /`, `sqrt` and
// the functions of `std.math`, so every target gives the same bits. Column-major matrices, right-handed axes
// (x right, y up, the camera looks down -z), angles in radians, depth 0..1 (WebGPU, Metal, Direct3D; the `_gl`
// forms are -1..1). Operators: `+ - * /` on two vectors (per component), `v * 2.0`, `2.0 * v` and `v / 2.0`, the prefix
// `-v` (and `+=`, `-=`, `*=`, `/=`), `*` on two matrices or two quaternions, `m * v` (a matrix and a vector of its
// size) and `q * v` (a quaternion turns a 3-vector); the named forms `scale`, `neg`, `transform` and `rotate` are the
// same operations.
/// 0 below `edge`, else 1.
pub fn step(edge:Float,x:Float)->Float{
if x<edge{0.0}else{1.0}
}
/// `x` limited to `lo..=hi` (no contract: `lo` above `hi` gives `hi`).
pub fn clamp(x:Float,lo:Float,hi:Float)->Float{
if x<lo{lo}else if x>hi{hi}else{x}
}
/// `x` limited to `0..=1`.
pub fn saturate(x:Float)->Float{
if x<0.0{0.0}else if x>1.0{1.0}else{x}
}
/// `a (1 - t) + b t`, exact at `t` = 0 and 1 (`mix` in shaders).
pub fn lerp(a:Float,b:Float,t:Float)->Float{
a*(1.0-t)+b*t
}
/// The same as `lerp`, under the name shaders give it.
pub fn mix(a:Float,b:Float,t:Float)->Float{
a*(1.0-t)+b*t
}
/// 0 at or below `e0`, 1 at or above `e1`, between them the smooth cubic `3t^2 - 2t^3`.
pub fn smoothstep(e0:Float,e1:Float,x:Float)->Float{
let t=vec.saturate((x-e0)/(e1-e0))
t*t*(3.0-2.0*t)
}
/// As `smoothstep` with the quintic `6t^5 - 15t^4 + 10t^3`.
pub fn smootherstep(e0:Float,e1:Float,x:Float)->Float{
let t=vec.saturate((x-e0)/(e1-e0))
t*t*t*(t*(t*6.0-15.0)+10.0)
}
// The square root, `NaN` for what has none (`math.sqrt` has a contract).
fn root(x:Float)->Float{
if x>=0.0{math.sqrt(x)}else{math.nan()}
}
'''

TPL = '''/// A point or direction of @N@ components.
@derive(Eq,Show,Default)
pub struct @T@{
@FIELDS@
}
impl vec.@T@{
/// The vector with these components.
pub fn new(@PARAMS@)->vec.@T@{
vec.@T@{@INIT@}
}
/// All components `s`.
pub fn splat(s:Float)->vec.@T@{
vec.@T@{@SPLAT@}
}
/// All components 0.
pub fn zero()->vec.@T@{
vec.@T@.splat(0.0)
}
/// All components 1.
pub fn one()->vec.@T@{
vec.@T@.splat(1.0)
}
/// The components as a list.
pub fn to_list(self)->List[Float]{
[@LIST@]
}
/// The sum of the products of the components.
pub fn dot(self,o:vec.@T@)->Float{
@DOT@
}
/// The square of the length.
pub fn length_sq(self)->Float{
self.dot(self)
}
/// The length (`NaN` if a component is).
pub fn length(self)->Float{
vec.root(self.dot(self))
}
/// The distance to `o`.
pub fn distance(self,o:vec.@T@)->Float{
self.sub(o).length()
}
/// The vector of length 1 in the same direction; the zero vector for one whose length is 0 or not a number.
pub fn normalize(self)->vec.@T@{
let l=self.length()
if l>0.0 and l-l==0.0{
vec.@T@{@DIVL@}
}else{
vec.@T@.zero()
}
}
/// Every component times `s`.
pub fn scale(self,s:Float)->vec.@T@{
vec.@T@{@SCALE@}
}
/// Per component absolute values.
pub fn abs(self)->vec.@T@{
vec.@T@{@ABS@}
}
/// Per component floor.
pub fn floor(self)->vec.@T@{
vec.@T@{@FLOOR@}
}
/// Per component `x - floor(x)`.
pub fn fract(self)->vec.@T@{
vec.@T@{@FRACT@}
}
/// Per component smaller.
pub fn min(self,o:vec.@T@)->vec.@T@{
vec.@T@{@MIN@}
}
/// Per component larger.
pub fn max(self,o:vec.@T@)->vec.@T@{
vec.@T@{@MAX@}
}
/// Per component limited to `lo..=hi`.
pub fn clamp(self,lo:vec.@T@,hi:vec.@T@)->vec.@T@{
vec.@T@{@CLAMP@}
}
/// `self` at `t` = 0, `o` at `t` = 1, per component.
pub fn lerp(self,o:vec.@T@,t:Float)->vec.@T@{
vec.@T@{@LERP@}
}
/// The same as `lerp`.
pub fn mix(self,o:vec.@T@,t:Float)->vec.@T@{
self.lerp(o,t)
}
/// The direction `self` bounces off a surface of normal `n` (of length 1).
pub fn reflect(self,n:vec.@T@)->vec.@T@{
self.sub(n.scale(2.0*self.dot(n)))
}
/// The angle between two vectors, in `0..=pi` (0 when one has no length).
pub fn angle_to(self,o:vec.@T@)->Float{
let d=self.length()*o.length()
if d>0.0{math.acos(vec.clamp(self.dot(o)/d,-1.0,1.0))}else{0.0}
}
/// Whether every component is within `eps` of `o`'s.
pub fn approx_eq(self,o:vec.@T@,eps:Float)->Bool{
@APPROX@
}
/// Whether no component is infinite or not a number.
pub fn is_finite(self)->Bool{
@FINITE@
}
@EXTRA@
}
impl Add for vec.@T@{
fn add(self,o:vec.@T@)->vec.@T@{
vec.@T@{@ADD@}
}
}
impl Sub for vec.@T@{
fn sub(self,o:vec.@T@)->vec.@T@{
vec.@T@{@SUB@}
}
}
impl Mul for vec.@T@{
fn mul(self,o:vec.@T@)->vec.@T@{
vec.@T@{@MUL@}
}
}
impl Div for vec.@T@{
fn div(self,o:vec.@T@)->vec.@T@{
vec.@T@{@DIV@}
}
}
// `v * 2.0`: every component times the number (the same as `scale`).
impl Mul[Float] for vec.@T@{
fn mul(self,s:Float)->vec.@T@{
vec.@T@{@SCALE@}
}
}
// `2.0 * v`.
impl Mul[vec.@T@,vec.@T@] for Float{
fn mul(self,v:vec.@T@)->vec.@T@{
vec.@T@{@SCALEL@}
}
}
// `v / 2.0`: every component divided by the number.
impl Div[Float] for vec.@T@{
fn div(self,s:Float)->vec.@T@{
vec.@T@{@DIVS@}
}
}
// `-v`: every component negated (the same as `v.neg()`).
impl Neg for vec.@T@{
fn neg(self)->vec.@T@{
vec.@T@{@NEG@}
}
}
'''

EXTRA = {
    2: '''/// The vector turned a quarter turn left (x right, y up).
pub fn perp(self)->vec.Vec2{
vec.Vec2{x:-self.y,y:self.x}
}
/// The z of the cross product of the two as 3D vectors.
pub fn cross(self,o:vec.Vec2)->Float{
self.x*o.y-self.y*o.x
}
/// The vector turned left by `angle` radians.
pub fn rotate(self,angle:Float)->vec.Vec2{
let c=math.cos(angle)
let s=math.sin(angle)
vec.Vec2{x:self.x*c-self.y*s,y:self.x*s+self.y*c}
}
/// The unit vector at `angle` radians from the x axis.
pub fn from_angle(angle:Float)->vec.Vec2{
vec.Vec2{x:math.cos(angle),y:math.sin(angle)}
}
/// The angle of the vector from the x axis, in `-pi..=pi`.
pub fn angle(self)->Float{
math.atan2(self.y,self.x)
}
/// With a z component.
pub fn extend(self,z:Float)->vec.Vec3{
vec.Vec3{x:self.x,y:self.y,z:z}
}''',
    3: '''/// The cross product (right-handed: x cross y is z).
pub fn cross(self,o:vec.Vec3)->vec.Vec3{
vec.Vec3{x:self.y*o.z-self.z*o.y,y:self.z*o.x-self.x*o.z,z:self.x*o.y-self.y*o.x}
}
/// With a w component.
pub fn extend(self,w:Float)->vec.Vec4{
vec.Vec4{x:self.x,y:self.y,z:self.z,w:w}
}
/// The x and y.
pub fn xy(self)->vec.Vec2{
vec.Vec2{x:self.x,y:self.y}
}''',
    4: '''/// The x, y and z.
pub fn xyz(self)->vec.Vec3{
vec.Vec3{x:self.x,y:self.y,z:self.z}
}
/// The x and y.
pub fn xy(self)->vec.Vec2{
vec.Vec2{x:self.x,y:self.y}
}''',
}


def gen_vec(n):
    cs = ['x', 'y', 'z', 'w'][:n]
    T = f"Vec{n}"
    r = {
        'N': str(n), 'T': T,
        'FIELDS': "\n".join(f"pub {c}:Float" for c in cs),
        'PARAMS': ",".join(f"{c}:Float" for c in cs),
        'INIT': ",".join(f"{c}:{c}" for c in cs),
        'SPLAT': ",".join(f"{c}:s" for c in cs),
        'LIST': ",".join(f"self.{c}" for c in cs),
        'DOT': "+".join(f"self.{c}*o.{c}" for c in cs),
        'DIVL': ",".join(f"{c}:self.{c}/l" for c in cs),
        'SCALE': ",".join(f"{c}:self.{c}*s" for c in cs),
        'SCALEL': ",".join(f"{c}:self*v.{c}" for c in cs),
        'DIVS': ",".join(f"{c}:self.{c}/s" for c in cs),
        'NEG': ",".join(f"{c}:-self.{c}" for c in cs),
        'ABS': ",".join(f"{c}:self.{c}.abs()" for c in cs),
        'FLOOR': ",".join(f"{c}:self.{c}.floor()" for c in cs),
        'FRACT': ",".join(f"{c}:vec.fract1(self.{c})" for c in cs),
        'MIN': ",".join(f"{c}:if o.{c}<self.{c}{{o.{c}}}else{{self.{c}}}" for c in cs),
        'MAX': ",".join(f"{c}:if o.{c}>self.{c}{{o.{c}}}else{{self.{c}}}" for c in cs),
        'CLAMP': ",".join(f"{c}:vec.clamp(self.{c},lo.{c},hi.{c})" for c in cs),
        'LERP': ",".join(f"{c}:vec.lerp(self.{c},o.{c},t)" for c in cs),
        'APPROX': " and ".join(f"(self.{c}-o.{c}).abs()<=eps" for c in cs),
        'FINITE': " and ".join(f"self.{c}-self.{c}==0.0" for c in cs),
        'ADD': ",".join(f"{c}:self.{c}+o.{c}" for c in cs),
        'SUB': ",".join(f"{c}:self.{c}-o.{c}" for c in cs),
        'MUL': ",".join(f"{c}:self.{c}*o.{c}" for c in cs),
        'DIV': ",".join(f"{c}:self.{c}/o.{c}" for c in cs),
        'EXTRA': EXTRA[n],
    }
    t = TPL
    for k, v in r.items():
        t = t.replace(f"@{k}@", v)
    return t


MATS = open(__file__.replace("gen_vec.py", "vec_mats.sq.in")).read()
# The products of the matrices, one entry at a time in the order of the column-major list (the same operations, in the
# same order, as the loops they replace: the bits are the same).
MATS = MATS.replace("@MAT3LOADS@", chr(10).join([f"let a{i}=self.m[{i}]" for i in range(9)] + [f"let b{i}=o.m[{i}]" for i in range(9)]))
MATS = MATS.replace("@MAT3MUL@", ",".join(f"a{r}*b{c * 3}+a{3 + r}*b{c * 3 + 1}+a{6 + r}*b{c * 3 + 2}" for c in range(3) for r in range(3)))
MATS = MATS.replace("@MAT4LOADS@", chr(10).join([f"let a{i}=self.m[{i}]" for i in range(16)] + [f"let b{i}=o.m[{i}]" for i in range(16)]))
MATS = MATS.replace("@MAT4MUL@", ",".join(f"a{r}*b{c * 4}+a{4 + r}*b{c * 4 + 1}+a{8 + r}*b{c * 4 + 2}+a{12 + r}*b{c * 4 + 3}" for c in range(4) for r in range(4)))

# ---- the `F32` forms (5.11a1): `compiler/std/vec32.sq` is the same text over `F32`, written by the same templates.
HEAD32 = """// Vectors, matrices and quaternions of `F32` for graphics and games (5.11a1, P8 of `docs/gpu-design.md`): the forms of `std.vec` over
// the single-precision type, with the same names, operators and algorithms, so code switches by changing `vec.` to `vec32.`
// and `Float` to `F32` (`use std.vec32`). Every `+ - * /` and `sqrt` rounds to single, and `sin cos tan asin acos atan2` are the
// `F32` methods (the `Float` function rounded to single): the bits are the same on every target and as on a GPU that rounds
// every operation (no fused multiply-add). Conversions: `to_f64` and `from_f64` (rounds once). Scalar code only: the SIMD types
// are not available on `--target wasm`, and a library module cannot choose by target. Column-major matrices, right-handed axes (x right, y up, the camera looks down -z), angles in radians, depth 0..1
// (WebGPU, Metal, Direct3D; the `_gl` forms are -1..1).
"""


def _args(text, i):
    """The top-level arguments of the call whose `(` is at text[i]: (list of args, index after the `)`)."""
    depth, j, start, args = 0, i, i + 1, []
    while True:
        c = text[j]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            depth -= 1
            if depth == 0:
                args.append(text[start:j])
                return args, j + 1
        elif c == "," and depth == 1:
            args.append(text[start:j])
            start = j + 1
        j += 1


def to32(text):
    """`text` of the `Float` forms as the `F32` forms: the type, the module prefix and `math.f(x, y)` as `x.f(y)`."""
    text = re.sub(r"\bFloat\b", "F32", text)
    text = re.sub(r"\bvec\.", "vec32.", text)
    while True:
        m = re.search(r"\bmath\.(sin|cos|tan|asin|acos|atan2)\(", text)
        if not m:
            break
        args, end = _args(text, m.end() - 1)
        recv = args[0] if re.fullmatch(r"[\w.]+", args[0]) else "(" + args[0] + ")"
        text = text[:m.start()] + f"{recv}.{m.group(1)}({','.join(args[1:])})" + text[end:]
    return text


def conv32():
    out = ""
    for t, fs in (("Vec2", "xy"), ("Vec3", "xyz"), ("Vec4", "xyzw"), ("Quat", "xyzw")):
        w = ",".join(f"{c}:self.{c}.to[Float]()" for c in fs)
        n = ",".join(f"{c}:v.{c}.to[F32]()" for c in fs)
        out += f"""impl vec32.{t}{{
/// The same value as a `vec.{t}` (every component widened: exact).
pub fn to_f64(self)->vec.{t}{{
vec.{t}{{{w}}}
}}
/// The `vec.{t}` as a `vec32.{t}` (every component rounded once to single).
pub fn from_f64(v:vec.{t})->vec32.{t}{{
vec32.{t}{{{n}}}
}}
}}
"""
    for t, k in (("Mat3", 9), ("Mat4", 16)):
        w = ",".join(f"self.m[{i}].to[Float]()" for i in range(k))
        n = ",".join(f"v.m[{i}].to[F32]()" for i in range(k))
        out += f"""impl vec32.{t}{{
/// The same value as a `vec.{t}` (every number widened: exact).
pub fn to_f64(self)->vec.{t}{{
vec.{t}{{m:[{w}]}}
}}
/// The `vec.{t}` as a `vec32.{t}` (every number rounded once to single).
pub fn from_f64(v:vec.{t})->vec32.{t}{{
vec32.{t}{{m:[{n}]}}
}}
}}
"""
    return out


def gen32():
    out = HEAD[HEAD.index("/// 0 below `edge`"):HEAD.index("// The square root")]
    out += "// The square root, `NaN` for what has none.\nfn root(x:Float)->Float{\nif x>=0.0{x.sqrt()}else{vec.nan()}\n}\n"
    out += "/// A quiet `NaN`.\npub fn nan()->Float{\nlet z:Float=0.0\nz/z\n}\n"
    out += "fn fract1(x:Float)->Float{\nx-x.floor()\n}\n"
    for n in (2, 3, 4):
        out += gen_vec(n)
    out += MATS
    out = to32(out)
    return HEAD32 + out + conv32()


if __name__ == '__main__':
    if "--f32" in sys.argv:
        sys.stdout.write(gen32())
        sys.exit(0)
    out = HEAD
    out += "fn fract1(x:Float)->Float{\nx-x.floor()\n}\n"
    for n in (2, 3, 4):
        out += gen_vec(n)
    out += MATS
    sys.stdout.write(out)
