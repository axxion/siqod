# Topic: shader

The shader subset of `std.gpu` (G2 of `docs/gpu-design.md`, task 5.9g2). A shader is an ordinary Siqod function marked `@shader`; `siq check` enforces the subset, each rule with an error code and a fix. Today a pipeline still takes the stages as functions that `gpu.soft` calls (`siq topic gpu`); the shader IR and SPIR-V (`siq shader`) are in, the native path is not, and the compiler refuses what it cannot lower with `E0499`. What `siq shader` writes, how loops, `match`, `return` and `discard` are lowered, and how integers and bits behave on the device and on the CPU: `siq topic spirv`.

```siqod
@shader
fn lambert(n: gpu.Vec3, l: gpu.Vec3) -> F32 {
    gpu.saturate(n.dot(l))
}

@shader(vertex)
fn vs(v: gpu.VertexIn, b: gpu.Binds) -> gpu.VertexOut {
    let m = b.mat4(0, 0, 0)
    gpu.VertexOut { pos: m.mul_vec(v.attrs[0]), v: [v.attrs[1]] }
}

@shader(fragment)
fn fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    let n = f.v[0].xyz().normalize()
    let k = lambert(n, b.vec4(0, 1, 0).xyz())
    gpu.color(gpu.v4(k, k, k, 1.0))
}
```

## Marking

- `@shader` marks one function (a helper). `@shader(vertex)`, `@shader(fragment)` and `@shader(compute)` mark an entry point and fix its signature: `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`, `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`, `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]` (a vertex or fragment stage: or the typed form below). The mark is per function, not per module; methods are marked one by one; a struct or enum a shader uses is not marked.
- A shader calls shader functions, the shader forms of the library and nothing else.

## The subset

- **Types**: `F32`, `Int` (`I32`, `U32`), `Bool`, tuples, `Array` and `List` of those, `gpu.Vec2`, `Vec3`, `Vec4`, `Mat4`, the stage types (`VertexIn`, `VertexOut`, `FragIn`, `FragOut`, `ComputeIn`, `Store`, `Binds`), structs of allowed fields without generic parameters, enums without payloads.
- **Statements**: `let`, `var`, assignment, `if`, `match`, `for i in a..b`, `while`, `break`, `continue`, `return`.
- **Calls**: other `@shader` functions (no recursion); `gpu.v2 v3 v4 saturate mix smoothstep mod pack_half2 unpack_half2 color colors color_depth colors_depth discard`; the methods of `gpu.Vec2/3/4`, `gpu.Mat4`, `gpu.Binds`, `gpu.FragIn`; `sqrt abs min max floor ceil trunc log2 exp2 powf sin cos atan2 fract to len` of numbers and lists (`log2 exp2 powf`: `siq topic spirv`; the new forms, half floats, vertex-stage textures and 16F blending: `siq topic shader2`).
- **Not allowed**: `Str`, `Char`, `Float`, `Opt`, `Res`, `Map`, any growing of a list, closures and function values, recursion, effects, `assert`, `panic`, `?`, `defer`, `with`, `unsafe`, `comptime`, `loop`, `for` over a collection, generic parameters, `mut` and `own` parameters.

## Diagnostics

| Code | Rule | Fix |
|---|---|---|
| E0490 | the function is plain: no generics, no `mut` or `own` parameter, a known stage, `@shader` on functions only | the message says which; the mark on a struct is removed |
| E0491 | a type a shader cannot hold (`Str`, `Float`, `Opt`, `Res`, `Map`, `Char`, text literals) | `Float` becomes `F32` |
| E0492 | `push`, `insert`, `remove`, `clear`, `extend`, `sort` ... grow or change a list | a list literal of fixed length, or an `Array`, written by index |
| E0493 | a closure, or a function used as a value | call the shader function, or write the operation in place |
| E0494 | recursion, direct or through other shader functions | a `for` or `while` loop |
| E0495 | a call of a function without `@shader`, or of a method outside the subset | mark it `@shader`, or write its work in place |
| E0496 | effects (`!io`), `assert`, `panic`, `?`, `defer`, `with`, `unsafe`, `comptime` | remove the effect list; a value that may be missing is a flag and a default |
| E0497 | `loop`, or a `for` over a collection | `while cond`, `for i in 0..n` and an index |
| E0498 | the signature of an entry point is not its stage's | the signature above |
| E0500 | the group, binding, texture or sampler of a `Binds` call is a value | write the call once for each binding |
| E0501 | `color_depth` or `colors_depth` in a vertex or compute stage | give the depth in a fragment stage; a vertex stage sets `pos.z` |
| E0516 | an atomic (`atomic_add` ...) on a buffer that is no `mut` parameter of a compute stage, or on anything but a parameter named directly | declare it `mut`; call the method on it (`siq topic compute`) |

`siq explain E0491` says more. The corpus (`compiler/tests/gpu/`, 39 golden scenes) is marked `@shader` throughout and passes `siq check`.

## Typed interface

A vertex or fragment stage may take a struct whose fields all carry `@location(n)` (`F32`, `Vec2/3/4`) or `@builtin(name)` (`vertex_index`, `instance_index`: `Int`; `frag_coord`, `front_facing`), and return one with `@location(n)` fields (a vertex result also `@builtin(position)`, a `Vec4`). Resources are parameters `@group(g) @binding(b) u: gpu.Uniform[T]`, read as `u.value.field`, and `gpu.Storage[T]`, read-only, read as `s.items[i]` (`i` a value); `T` is an `F32`, `Int`, `Vec2/3/4` or a struct of them (`Mat4`: four `vec4` rows). Uniform: a std140 `Block`; storage: a std430 runtime array of structs. A layout says `gpu.BindKind.UniformBlock` for the first (a real uniform buffer; `Uniform` is a storage descriptor for `Binds`), `Storage` for the second. For `gpu.soft` the compiler writes `NAME_soft` for each such stage (`siq topic compute`).
