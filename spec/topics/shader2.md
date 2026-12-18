# Topic: shader2

More forms of the shader subset (`siq topic shader`, `siq topic spirv`): half floats, trigonometry, `fract`, `smoothstep`, `mod`, texture reads in the vertex stage, blending on a half-float target, anisotropic filtering, and what multisampling fields exist. Each is the same source on the CPU, on `gpu.soft` and on a device, and was run on a GTX 1050 Ti in `compiler/tests/vulkan` (`siq topic vulkan`).

```siqod run
let w = gpu.pack_half2(1.0, -2.0)
let u = gpu.unpack_half2(w)
print("{w.hex()} {u.x} {u.y}")
print("{gpu.pack_half2(65520.0, 0.00000003).hex()} {gpu.mod(-0.25, 3.0)} {(-0.25).fract()}")
```

```output
c0003c00 1.0 -2.0
17c00 2.75 0.75
```

## Half floats

- `gpu.pack_half2(x: F32, y: F32) -> Int`: `x` as IEEE binary16 in the low 16 bits, `y` in the high 16 (GLSL `packHalf2x16`, SPIR-V `PackHalf2x16`). `gpu.unpack_half2(w: Int) -> gpu.Vec2`: the two halves of the low 32 bits of `w` (`UnpackHalf2x16`), exact.
- Rounding is to nearest, ties to even; a value of 65520 or more (and an infinity) is `inf`; below 2^-25 (a tie) it is 0, up to the subnormals (the smallest is 2^-24), which are kept. `-0` keeps its sign. `gpu.half_bits(x)` and `gpu.half_value(h)` are the same rules for one half.
- **Word**: the CPU and `gpu.soft` give 0 to 2^32 - 1 (as `x.bits()`), a device the signed 32-bit word: use `.to[U32]()` or `& 4294967295` before comparing or shifting.
- **NaN**: the CPU and `gpu.soft` give `0x7E00` (with the sign); the GTX 1050 Ti writes `0x7FFF` (`pack_half2(NaN, NaN)`: card `7fff7fff`, CPU `7e007e00`: the 2 test words with a NaN differ only in that payload). The class and the sign agree; unpacking a NaN half gives the same float bits on the card and on the CPU. Compare NaNs by class.
- **Measured** (`tests/vulkan/src/half2.sq`): 4,096 pairs (every half exponent from 2^-26 to 2^16 with the mantissa tails that decide the rounding, the specials, then random patterns) and 4,096 words (the special halves, then random): the card equals `gpu.soft` in every word and every unpacked float; on the CPU an independent oracle checks the neighbours of each result and all 65,536 halves.

## sin, cos, atan2, fract, smoothstep, mod

| Form | Meaning | Device |
|---|---|---|
| `x.sin()`, `x.cos()` | radians | GLSL.std.450 `Sin`, `Cos` |
| `y.atan2(x)` | the angle of the point `(x, y)` (`y` is the receiver, as on the CPU) | `Atan2` |
| `x.fract()` | `x - x.floor()` (0 to 1; of a negative number above the floor) | the same `floor` and subtraction: the CPU's bits |
| `gpu.smoothstep(e0, e1, x)` | `t = saturate((x - e0) / (e1 - e0))`, `t * t * (3 - 2 t)`; `e0 < e1` | plain arithmetic |
| `gpu.mod(x, y)` | `x - y * floor(x / y)`: the sign of `y` (GLSL `mod`; C's `fmod` truncates) | plain arithmetic |

- `gpu.soft` and the CPU run `sin`, `cos`, `atan2` as `math.sin` and the like rounded to single (the same bits on every target); a device has its own precision, so compare within a tolerance. Vulkan states 2^-11 absolute for `sin` and `cos` **inside -pi to pi** only, and a large 4096 ULP for `atan2`: reduce a large argument (`x - 6.2831855 * (x / 6.2831855).floor()`) before `sin`. Measured on the GTX 1050 Ti against the CPU (`trigfn.sq`, 256 pairs): inside -pi to pi `sin` 2.7e-7 and `cos` 3.0e-7 absolute, for `x` up to 100 3.3e-6 and 3.5e-6, `atan2` 2.4e-7, `smoothstep` 1.2e-7; `fract` and `mod` equal to the bit (where `x / y` is not within 1e-2 of a whole number: a division that rounds differently on a device decides a `floor` there).
- `tan`, `asin`, `acos`, `atan`, `sinh` and the rest of the methods of `F32` are not shader forms (`E0495`); write them from these, or as a `@shader` helper.
- `gpu.saturate`, `gpu.mix`, `abs min max floor ceil trunc sqrt log2 exp2 powf` are as before.

## Texture reads in the vertex stage

`b.sample_level(g, tex, sampler, uv, lod)` and `b.load(g, tex, x, y)` work in a `@shader(vertex)` stage (the implicit-level `sample` and derivatives are fragment-only: a vertex stage has no pixel neighbours). The test `vertex_texture` draws a grid of 8 by 8 cells whose vertices read an 8 by 8 texture (alpha is a flag: a flagged cell moves out of the picture, the others take the texel's colour) at level 0 and at level 1 of the chain: the card equals `gpu.soft` in all 16,384 channels. Texture bindings are visible to the vertex, fragment and compute stages.

## Blending on `Rgba16F`

A `ColorTarget.blended(gpu.Format.Rgba16F, state)` works with every blend state (`alpha`, `additive`, `premultiplied`, your own with `Min`, `Max`, `Subtract`, `ReverseSubtract` and the factors; the constant factors too on `gpu.soft`; `R32F`, `Rg32F` and `Rgba32F` stay unblendable, `GPU034`). Premultiplied is `src * 1 + dst * (1 - src alpha)`; the test `blend_16f` draws a backdrop with red above 1 and nine states and a write mask over it: with colours that are halves (sums of powers of two) the card equals `gpu.soft` bit for bit. With other colours the card rounds a float that is no half to a neighbour (the specification leaves the rule open; the GTX 1050 Ti rounds toward zero, `gpu.soft` to nearest even) and a subtraction that nearly cancels shows the step many times over (8 steps at 0.1): `blend_16f_rounded` reports it.

## Anisotropic filtering (C49)

`dev.create_sampler_aniso(desc, n)` (`gpu.Device` and `vulkan.Device`; `n` 1 to 16, else `GPU121` or `VK096`; 1 is `create_sampler`) makes a sampler that filters anisotropically. `gpu.SamplerDesc` has no new field (a literal naming every field stays valid), `gpu.Sampler.aniso` holds the number. It applies where the gradients are given (`b.sample_grad(g, tex, sampler, uv, dx, dy)`), not to `sample_level` or `sample`. On `gpu.soft` it is the rule of the Vulkan specification: `N = min(ceil(Pmax / Pmin), n)` (`Pmax` and `Pmin` the long and the short axis of the footprint in texels), the level of detail `log2(Pmax / N)`, `N` lookups at `uv + major * (i / (N + 1) - 1/2)`, i = 1 to N, equal weights; a round footprint is the isotropic lookup. On a card the number is cut to `d.max_anisotropy` (`maxSamplerAnisotropy` where the device has `samplerAnisotropy`, which is enabled then; else 1 and the sampler is isotropic). A card's filter is its own: on the GTX 1050 Ti the scene `mip_aniso` (stripes one texel high, a footprint of 2 texels by 1) equals `gpu.soft` to the bit (0 of 12,288 channels differ; isotropic and anisotropic halves differ in 201,984), on a receding ground with ratios up to 20 it differs from the rule (a channel sum of 16,703 over 6,144 channels, 2.7 of 255 on average, against 3,115 for the isotropic lookups), so only a flat footprint is checked; lavapipe's llvmpipe (limit 16) filters isotropically whatever the sampler says (the test reports it). `siq topic vulkan` for the test.

## Multisampling (not there)

A texture has one sample and one layer set (`create_image_array`); a pipeline, an attachment and an image are created with 1 sample, there is no `samples` field and no resolve (C50). It would need, in each of the four rasterisers of `gpu.soft` (`frag_px` and `ref_frag_px`, the plain and the fast one) and the Python mirror, a coverage mask and a sample position table, a per-sample depth and colour store and the resolve; on `std.vulkan` a sample count in images, attachments and pipelines, a resolve attachment (depth cannot be resolved in a Vulkan 1.1 render pass) and the swap chain path. Antialiasing is done in the shader (`sample_grad`, supersampling by drawing larger and `d.present` with its bilinear blit).
