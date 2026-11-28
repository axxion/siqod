# Topic: shader

The shader subset of `std.gpu` (G2 of `docs/gpu-design.md`, task 5.9g2). A shader is an ordinary Siqod function marked `@shader`; `siq check` enforces the subset, each rule with an error code and a fix. Today a pipeline still takes the stages as functions that `gpu.soft` calls (`siq topic gpu`); the shader IR and SPIR-V (`siq shader`) are in, the native path is not, and the compiler refuses what it cannot lower with `E0499` (not much is left, see the end).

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

- `@shader` marks one function (a helper). `@shader(vertex)`, `@shader(fragment)` and `@shader(compute)` mark an entry point and fix its signature: `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`, `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`, `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]`. The mark is per function, not per module; methods are marked one by one; a struct or enum a shader uses is not marked.
- A shader calls shader functions, the shader forms of the library and nothing else.

## The subset

- **Types**: `F32`, `Int` (`I32`, `U32`), `Bool`, tuples, `Array` and `List` of those, `gpu.Vec2`, `Vec3`, `Vec4`, `Mat4`, the stage types (`VertexIn`, `VertexOut`, `FragIn`, `FragOut`, `ComputeIn`, `Store`, `Binds`), structs of allowed fields without generic parameters, enums without payloads.
- **Statements**: `let`, `var`, assignment, `if`, `match`, `for i in a..b`, `while`, `break`, `continue`, `return`.
- **Calls**: other `@shader` functions (no recursion); `gpu.v2 v3 v4 saturate mix color colors color_depth colors_depth discard`; the methods of `gpu.Vec2/3/4`, `gpu.Mat4`, `gpu.Binds`, `gpu.FragIn`; `sqrt abs min max floor ceil trunc to len` of numbers and lists.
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

`siq explain E0491` says more. The corpus (`compiler/tests/gpu/`, 39 golden scenes) is marked `@shader` throughout and passes `siq check`.

## SPIR-V (`siq shader`)

`siq shader [PATH] [-o DIR]` lowers every `@shader(vertex)`, `fragment` and `compute` function (with what it calls, inlined, the library's methods too) to a scalar IR with structured control flow, and writes a SPIR-V 1.3 module for each as `DIR/NAME.spv`; a compute shader's size is `@shader(compute, 8, 1, 1)`. `siq shader --validate FILE.spv` checks a module with the structural validator (ids, types, capabilities, entry points, decorations, blocks, loops and their merge and continue blocks); `spirv-val` is better where it is installed and is not part of `siq` (it has not been run on these modules yet). Every buffer of `gpu.Binds` is a read-only `StorageBuffer` of floats at its set and binding (written when the shader stores), a texture and a sampler are separate `UniformConstant` variables, `Int` is 32 bits, float operations are `NoContraction`.

## Loops, `match`, `return`, indexes, `discard`

All five are in the subset and lowered; `gpu.soft` runs the same source as plain closures and is the reference.
- **Loops**: `for i in a..b`, `a..=b` (the bounds are values, read at run time if you like), `while cond`, `break`, `continue`. The header holds a phi for each variable the body changes and tests the condition (and `not broke`); there is one exit, so `break`, `continue` and `return` set flags that guard the rest of the iteration. No unrolling.
- **`match`** on `Int`, `Bool`, enums without payloads (`Kind.Hard`) and tuples of those: literals, ranges, `a | b`, bindings, `_`, guards; it is a chain of `if`s (no `OpSwitch`). The last arm of a match with no guard is taken without a test, since the match is exhaustive.
- **`return`** before the end of a function, also inside loops and `match` arms, in helpers (each call has its own flag) and in the entry point: a flag and a value, merged where the function ends.
- **Indexes**: `xs[i]` of a list or array of literal length with a value `i` is a chain of selects. **Out of range**: `gpu.soft` traps (as any list does), the SPIR-V gives the last element; keep it in range. Writes through places work: `xs[i] = v`, `p.x = v`, `xs[i].y += v` (out of range changes nothing). The index of `f.v[k]`, `v.attrs[k]` stays a literal (an `E0499`: the locations are the pipeline's).
- **`discard`**: `return gpu.discard()` anywhere, also decided by a value that a loop computed. The fragment is discarded at the end of the stage (`OpKill`: SPIR-V 1.3 has no `OpTerminateInvocation` without an extension). On `gpu.soft` and in WebGPU a discarded fragment writes **nothing**: no colour, no blend, no depth write and no stencil operation, not even the `fail` operation of a stencil test that would have failed; the stage runs before the stencil and depth tests of a pipeline that has a stencil (a depth test alone may reject first: the stage then does not run, which cannot be seen).
- **Fragment depth** (`frag_depth`): `gpu.color_depth(c, d)` and `gpu.colors_depth(cs, d)` give the depth `d` of the fragment; the pipeline needs `frag_depth: true` and a depth state (`GPU044`). SPIR-V: a `BuiltIn FragDepth` output and `DepthReplacing`. Every path that does not discard gives a depth, or none does (a mix is `E0499`). `d` is clamped to the viewport's depth range and replaces the interpolated depth (no bias); the depth test and write use it and run after the stage, after `discard`, before the stencil operations that need them (as above). The pipeline's `frag_depth` must match the stage: with `false` `gpu.soft` ignores a depth the stage gives, while the module says `DepthReplacing` and a GPU would use it. `frag_depth` loses early depth rejection.
- **Uniformity** (not checked): an implicit-level `sample` or `dpdx`/`dpdy` after a per-pixel early `return` or `discard`, or inside a loop or `if` whose condition differs per pixel, is undefined on a GPU (WGSL refuses it; `gpu.soft` computes it). Sample before the early return, or use `sample_level` or `sample_grad`.

Left as `E0499`, no module: an index by a value into the varyings or attributes, a `Store` whose group or binding is a value, a loop that changes the length of a list, lists of different lengths on the two sides of an `if` (a `discard` against a colour is fine), the bit operators (`& | ^ ~ << >>`). The group, binding, texture and sampler of a `Binds` call are integer literals (E0500). Next: the native path for `gpu.soft`, `gpu.Uniform[T]` parameters and `@location` structs, and `spirv-val` as the oracle.
