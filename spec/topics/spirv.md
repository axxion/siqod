# Topic: spirv

What `siq shader` writes for the `@shader` functions of `siq topic shader`, and how a shader's integers, bits and loops behave on a device and on the CPU (`gpu.soft` and the interpreter run the same source as ordinary code).

## Integers and bits

```siqod
@shader
fn hash(x: Int, y: Int) -> Int {
    ((x * 73856093) ^ (y * 19349663)) & 1023
}

@shader
fn mix32(a: U32, b: U32) -> U32 {
    let h = a.wrap_mul(2654435761) ^ b.wrap_mul(2246822519)
    h ^ (h >> 16)
}
```

- **Words.** Every integer is a 32-bit word on the device (`i32` in SPIR-V): `Int` and `I32` signed, `U32` unsigned. On the CPU an `Int` has 64 bits. `& | ^ ~ << >>` (no compound forms) act on the 32 bits; `>>` copies the sign of an `Int` or `I32` and fills a `U32` with zeros. `/ % < <= > >=` and `to[F32]` of a `U32` are unsigned (`f.to[U32]()` needs `0 <= f < 2^32`); a `U32` loop bound or `match` range compares signed.
- **Defined on every target** (the same bits on the device, `gpu.soft` and the interpreter, tests: `compiler/tests/gpu/src/bitops.sq`, 32 pairs of edge words by 41 operations against a model in Python, on `gpu.soft` and the GTX 1050 Ti): every operation on `I32` and `U32`; `& | ^ ~` of an `Int` whose operands fit 32 bits; `+ - * << >>` of an `Int` whose result fits 32 bits. Not defined: a result outside 32 bits (the device keeps the low 32 bits, an `Int` on the CPU all 64), `to[Int]` of a `U32` above 2^31 (a negative `Int` on the device, a positive one on the CPU: compare it as a `U32`), a NaN payload.
- **Overflow wraps on the device and traps on the CPU**, so a trap is no defined case. Write the wrap: `a.wrap_add(b)`, `wrap_sub`, `wrap_mul` of `I32` or `U32` are the same everywhere (of an `Int` only the low 32 bits agree). A hash is written on `U32`; `(w & 4294967295).to[U32]()` makes a `U32` of a word read from a `gpu.Storage[Int]`.
- **Shift counts are 0 to 31.** A constant outside is `E0499`; any other count is masked with 31 on the device (SPIR-V leaves a larger count undefined, and devices differ), and traps on the CPU for `I32` and `U32`: write `x << (n & 31)` for the same result everywhere.
- **Float bits** use the names of the CPU: `x.bits()` and `F32.from_bits(n)` (`OpBitcast`). `bits()` is an `Int` that is 0 to 2^32 - 1 on the CPU and the signed word on the device, so use `x.bits().to[U32]()`; `from_bits` takes the low 32 bits of `n` (`u.to[Int]()` of a `U32`).
- **`log2`, `exp2`, `powf`** of an `F32` have the names of the CPU (`x.log2()`, `t.exp2()`, `x.powf(y)`, no `pow`) and are GLSL.std.450 `Log2`, `Exp2`, `Pow`; scalars only (no vector forms: the shader math has none for `sqrt` either; apply them to the components). `gpu.soft` and the CPU run the same functions, a device its own, so compare within a tolerance, never bit for bit: Vulkan allows `log2` 3 ULP outside 0.5..2 and 2^-21 absolute inside, `exp2` 3 + 2|t| ULP, `powf` the error of `exp2(y * log2(x))`. Measured against the CPU on 64 triples (x 0.05 to 19.6, t -16 to 15.5, y -4 to 6): GTX 1050 Ti worst `log2` 1.2e-7 (absolute), `exp2` 6e-8 and `powf` 1.4e-6 (relative); `tests/vulkan` allows 2e-6 + 1e-5, 1e-5 and 1e-4.
- **Domain a shader promises**: `log2(x)` and `powf(x, y)` for `x > 0` (and `0.powf(y)` for `y > 0`), `exp2(t)` for any `t` of a finite result. `x <= 0` for `log2`, `x < 0` for `powf` and `0.powf(y <= 0)` are undefined in GLSL (a device may give NaN, `-inf` or any value, and the CPU gives NaN or `-inf`): clamp the argument (`x.max(0.0001).log2()`) or write `powf` of a negative base as a sign and `abs()`. A result that overflows (`t > 128`) is `inf` on the CPU and unspecified on a device.

## `siq shader [PATH] [-o DIR]`

It lowers every entry point of the program (the functions `main` reaches) and prints `NAME STAGE WORDS words`. With **no entry point** it prints `error: 0 entry points (module src/fx.sq is not reachable from main: ...)` (or `the program has no @shader(vertex) ...` when none exists) to stderr and exits 1: a build script must not go on with no module. The fix is a `use pkg.fx` in `main`.

## SPIR-V

`siq shader [PATH] [-o DIR]` lowers every `@shader(vertex)`, `fragment` and `compute` function (with what it calls, inlined, the library's methods too) to a scalar IR with structured control flow, and writes a SPIR-V 1.3 module for each as `DIR/NAME.spv`; a compute shader's size is `@shader(compute, 8, 1, 1)`. `siq shader --validate FILE.spv` checks a module with the structural validator (ids, types, capabilities, entry points, decorations, blocks, loops and their merge and continue blocks); Khronos' `spirv-val` accepts all 50 goldens under `--target-env vulkan1.1` (not part of `siq`; the tests run it where it is installed and say `skipped` where not). Under that rule an unsigned operation has an unsigned result: `OpConvertFToU`, `OpUDiv` and `OpUMod` are `u32` and bitcast to the signed word, which the validator of `siq` refuses otherwise. Every buffer of `gpu.Binds` is a read-only `StorageBuffer` of floats at its set and binding (written when the shader stores), a texture and a sampler are separate `UniformConstant` variables, `Int` is 32 bits, float operations are `NoContraction`.

## Loops, `match`, `return`, indexes, `discard`

All five are in the subset and lowered; `gpu.soft` runs the same source as plain closures and is the reference.
- **Loops**: `for i in a..b`, `a..=b` (the bounds are values, read at run time if you like), `while cond`, `break`, `continue`. The header holds a phi for each variable the body changes and tests the condition (and `not broke`); there is one exit, so `break`, `continue` and `return` set flags that guard the rest of the iteration. No unrolling.
- **`match`** on `Int`, `Bool`, enums without payloads (`Kind.Hard`) and tuples of those: literals, ranges, `a | b`, bindings, `_`, guards; it is a chain of `if`s (no `OpSwitch`). The last arm of a match with no guard is taken without a test, since the match is exhaustive.
- **`return`** before the end of a function, also inside loops and `match` arms, in helpers (each call has its own flag) and in the entry point: a flag and a value, merged where the function ends.
- **Indexes**: `xs[i]` of a list or array of literal length with a value `i` is a chain of selects. **Out of range**: `gpu.soft` traps (as any list does), the SPIR-V gives the last element; keep it in range. Writes through places work: `xs[i] = v`, `p.x = v`, `xs[i].y += v` (out of range changes nothing). The index of `f.v[k]`, `v.attrs[k]` stays a literal (an `E0499`: the locations are the pipeline's).
- **`discard`**: `return gpu.discard()` anywhere, also decided by a value that a loop computed. The fragment is discarded at the end of the stage (`OpKill`: SPIR-V 1.3 has no `OpTerminateInvocation` without an extension). A discarded fragment writes **nothing**, as in WebGPU: no colour, blend, depth or stencil operation, not even a stencil `fail`; the stage runs before the tests of a pipeline with a stencil (`docs/gpu-design.md`, G2).
- **Fragment depth** (`frag_depth`): `gpu.color_depth(c, d)` and `gpu.colors_depth(cs, d)` give the depth `d` of the fragment; the pipeline needs `frag_depth: true` and a depth state (`GPU044`). SPIR-V: a `BuiltIn FragDepth` output and `DepthReplacing`. Every path that does not discard gives a depth, or none does (a mix is `E0499`). `d` replaces the interpolated depth for the test and the write, which run after the stage (clamping, bias and order: `siq topic gpu`). The pipeline's `frag_depth` must match the stage: with `false` `gpu.soft` ignores a depth that the module's `DepthReplacing` makes a GPU use. It loses early depth rejection.
- **Uniformity** (not checked): an implicit-level `sample` or `dpdx`/`dpdy` after a per-pixel early `return` or `discard`, or in a divergent `if` or loop, is undefined on a GPU: use `sample_level` or `sample_grad` (`docs/gpu-design.md`, G2).

Left as `E0499`, no module: an index by a value into the varyings or attributes, a `Store` whose group or binding is a value, a loop that changes the length of a list, lists of different lengths on the two sides of an `if` (a `discard` against a colour is fine), a constant shift count outside 0 to 31.
