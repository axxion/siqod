# Topic: math

`std.math` (floats), `std.vec` (vectors, matrices, quaternions) and `std.noise` (`siq topic noise`). Deterministic: only `+ - * /`, `sqrt` and fixed algorithms, never a C library, so every result is the same bits on the interpreter, every native target and `wasm` (a world generated from a seed is the same world everywhere). `Float`, and `F32` (below); `NaN` has no fixed sign or payload.

```siqod run
print(math.sin(1.0))
print(math.atan2(1.0, -1.0))
print(math.powf(2.0, 0.5))
print(math.cbrt(-27.0))
print(1.0.atan2(1.0) * 4.0)
print(math.fract(-0.25))
print(math.pow(2, 10))
```

```output
0.8414709848078965
2.356194490192345
1.4142135623730951
-3.0
3.141592653589793
0.75
1024
```

## `std.math`

```
consts      PI E TAU            inf() nan() is_nan(x) is_finite(x)   radians(d) degrees(r)
functions   sin cos tan asin acos atan atan2(y,x) exp log powf(x,y) cbrt sqrt floor ceil round trunc fract
Int         min max clamp abs pow(base,exp) gcd      Float: abs_float(x)
as methods  x.sin() cos() tan() asin() acos() atan() y.atan2(x) exp() ln() powf(y) sqrt() cbrt() fract() floor() ...
```

- Each is within 2 units of the last place of the correctly rounded result (measured: at most 1, for `asin` and `acos` 2); `x.ln()`, `x.exp()` and `x.powf(y)` are `math.log`, `exp` and `powf`. `sqrt`, `+ - * /` are exact (IEEE).
- An integer literal is a float where a float is wanted (`let a: Float = 3`, `x * 2`, `total += 1` on a `var total = 0` that gets floats); a value of type `Int` is not: `n.to[Float]()`.
- `log` is the natural logarithm. `math.pow(a, b)` is for `Int`s; `Float` powers are `math.powf(x, y)` or `x.powf(y)` (`x ** y` too). `exp(x)` is `inf` above 709.78; `log(0.0)` is `-inf`, `log(-1.0)` `NaN`; nothing traps except `sqrt` of a negative number (`requires x>=0.0`).
- `powf` follows C99: `powf(x, 0)` and `powf(1, y)` are 1; a negative `x` with a whole `y` has the sign of an odd power, with another `y` it is `NaN`.
- `sin`, `cos`, `tan` reduce exactly for any finite argument (`sin(1e22)` is right). `fract(x)` is `x - floor(x)`, so `fract(-0.25)` is `0.75`.
- Not here: `sinh cosh tanh hypot log2 log10 exp2 expm1`.

## `F32`

Single precision. Every `F32` is a single: `+ - * /` and `sqrt` round once to single, as the machine's single instructions do (no fused multiply-add is ever made), so the bits are the same on every target and as on a GPU. `Float` and `F32` never mix (`x.to[F32]()`, `f.to[Float]()`); a literal takes the type it meets and is rounded (`let a: F32 = 0.1`).

```siqod run
let a: F32 = 0.1
let b: F32 = 0.2
print(a + b)
print((a + b).to[Float]())
print(0.1 + 0.2)
print((16777216.0).to[F32]() + 1.0)
print(F32.from_bits(1078530011).sin())
```

```output
0.3
0.30000001192092896
0.30000000000000004
16777216.0
-8.742278e-8
```

```
methods  abs sqrt powi(n) powf(y) floor ceil round trunc fract fixed(places) sin cos tan asin acos atan atan2(x) exp ln cbrt   bits() F32.from_bits(n)   math.min max clamp
```

- `x ** n` is for `Int` and `Float` only: `x.powi(n)`, `x.powf(y)`. `sin`, `exp` and the rest are the `Float` function rounded to single (the same bits everywhere, not those of a GPU's own `sin`); `sqrt` is correctly rounded; `xs.sum()` rounds every partial sum.
- An `Int` above 2^53 becomes a double first, then a single. `F32x4` lanes, `Buf[F32]` and C `float` hold the same singles.

## `std.vec`

Types `vec.Vec2 Vec3 Vec4` (fields `x y z w`), `vec.Quat` (`x y z w`), `vec.Mat3`, `vec.Mat4` (column-major, field `m: Array[Float, 9]` or `Array[Float, 16]`). Right-handed (x right, y up, the camera looks down -z), angles in radians, depth 0..1 (WebGPU, Metal, Direct3D; `_gl` forms give -1..1). `use std.vec` is optional.

```siqod run
let a = vec.Vec3.new(1.0, 2.0, 3.0)
let b = vec.Vec3.new(0.0, 1.0, 0.0)
print(a + b)
print(a.cross(b))
print(a.dot(b))
print(-a * 2.0 + b)
print((a * 2.0).length())
let q = vec.Quat.from_axis_angle(vec.Vec3.new(0.0, 0.0, 1.0), math.PI / 2.0)
print(q.rotate(vec.Vec3.new(1.0, 0.0, 0.0)).approx_eq(vec.Vec3.new(0.0, 1.0, 0.0), 1e-12))
let view = vec.Mat4.look_at(vec.Vec3.new(0.0, 0.0, 5.0), vec.Vec3.zero(), vec.Vec3.new(0.0, 1.0, 0.0))
let proj = vec.Mat4.perspective(1.0, 16.0 / 9.0, 0.1, 100.0)
let clip = proj * view
print(clip.project_point(vec.Vec3.new(0.0, 0.0, 0.0)))
print((clip.inverse().unwrap() * clip).approx_eq(vec.Mat4.identity(), 1e-12))
print(vec.smoothstep(0.0, 1.0, 0.25))
```

```output
vec.Vec3 { x: 1.0, y: 3.0, z: 3.0 }
vec.Vec3 { x: -3.0, y: 0.0, z: 1.0 }
2.0
vec.Vec3 { x: -2.0, y: -3.0, z: -6.0 }
7.483314773547883
true
vec.Vec3 { x: 0.0, y: 0.0, z: 0.9809809809809809 }
true
0.15625
```

```
Vec2/3/4  new splat zero one to_list | dot length length_sq distance normalize angle_to reflect | scale neg abs floor fract
          min max clamp(lo,hi) lerp(o,t) mix | approx_eq(o,eps) is_finite | Vec2: perp cross rotate angle from_angle extend
          Vec3: cross extend xy | Vec4: xyz xy
operators + - * / between two vectors (per component), `v * 2.0` `2.0 * v` `v / 2.0` `-v` and `v += w` `v *= 2.0` (= `scale`, `neg`)
scalars   vec.step vec.clamp vec.saturate vec.lerp vec.mix vec.smoothstep vec.smootherstep   (no contract: clamp with lo > hi gives hi)
Quat      new identity from_axis_angle(axis,angle) from_to(a,b) | normalize conjugate inverse dot length | rotate(v) slerp nlerp
          to_axis_angle() -> (axis, angle) | q * p applies p first | q * v turns a Vec3 (= rotate)
Mat3      from_cols from_list identity from_quat rotation(axis,angle) | at(col,row) col row to_list transpose determinant
          inverse() -> Opt | transform(v) | m * v (Vec3) | m * m
Mat4      from_cols from_list identity translation(v) scaling(v) rotation(axis,angle) rotation_x/y/z from_quat from_mat3 from_trs(t,q,s)
          look_at(eye,target,up) perspective(fov_y,aspect,near,far) orthographic(l,r,b,t,near,far) + _gl forms
          at col row to_list to_mat3 transpose determinant inverse() -> Opt | transform(Vec4) transform_point transform_dir
          project_point (divides by w) | m * v (Vec4) | m * m applies the right one first
```

- `normalize` of a zero or non-finite vector is the zero vector; `inverse()` is `none` when the determinant is 0 or not a number. `Mat4.to_list()` is the layout a GPU uniform buffer wants.
- A vector is a plain `Float` struct: `Vec3 { x: 1.0, y: 2.0, z: 3.0 }` also works. `Float` operations run in the order written, so `dot` is `(x*x + y*y) + z*z` on every target.
