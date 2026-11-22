# Topic: gpu

`std.gpu` (G1 of `docs/gpu-design.md`, task 5.9g1): WebGPU's model (device, queue, buffers, textures, samplers, bind groups, render and compute pipelines as data, encoders, passes, timestamps, readback) over two software devices: `gpu.null()` (validates, records, draws nothing) and `gpu.soft()` (a deterministic CPU rasteriser in pure Siqod: the same bytes on every target and for any number of threads). Shaders are not compiled yet (5.9g2): a pipeline takes its stages as Siqod functions or closures that `gpu.soft` calls per vertex and fragment, all in `F32`. Creating and submitting GPU work is the effect `!gpu`, and nothing else (the soft device's wait for the tasks of its bands is part of it).

```siqod run
fn vs(v: gpu.VertexIn, b: gpu.Binds) -> gpu.VertexOut {
    gpu.VertexOut { pos: v.attrs[0], v: [] }
}
fn fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    gpu.color(gpu.v4(1.0, 0.0, 0.0, 1.0))
}
let dev = gpu.soft().unwrap()
let q = dev.queue()
let target = dev.create_texture(8, 8, gpu.Format.Rgba8, gpu.TARGET | gpu.COPY_SRC, "target").unwrap()
let vb = dev.create_buffer_with(gpu.VERTEX, gpu.f32s([-1.0, -1.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, -1.0, 1.0, 0.0, 1.0]), "triangle").unwrap()
let layout = gpu.VertexLayout { stride: 16, step: gpu.Step.PerVertex, attrs: [gpu.VertexAttr { loc: 0, offset: 0, fmt: gpu.VFormat.Float32x4 }] }
let pipeline = dev.create_render_pipeline(gpu.RenderPipelineDesc { label: "red", vertex: vs, fragment: some(fs), buffers: [layout], varyings: 0, topology: gpu.Topology.TriangleList, cull: gpu.Cull.Off, front: gpu.FrontFace.Ccw, targets: [gpu.ColorTarget.replace(gpu.Format.Rgba8)], depth: none, layouts: [], derivs: false }).unwrap()
var enc = dev.encoder()
var pass = enc.begin_pass(gpu.PassDesc { label: "main", colors: [gpu.ColorAttach.clear(target, gpu.v4(0.0, 0.0, 0.0, 1.0))], depth: none })
pass.set_pipeline(pipeline)
pass.set_vertex_buffer(0, vb, 0)
pass.draw(3, 1, 0, 0)
enc.end_pass(own pass)
q.submit([enc.finish().unwrap()]).unwrap()
let px = q.read_texture(target).unwrap()
var red = 0
for i in 0..64 {
    if px[i * 4] == 255 {
        red += 1
    }
}
print("{red} of 64 pixels are red")
```

```output
28 of 64 pixels are red
```

## Model

- `gpu.soft()` and `gpu.null()` give a `gpu.Device` (`Res`, `!gpu`). Resources are handles: copies share the object, which is freed with the last copy; `destroy()` makes a later submit that uses it fail (GPU040).
- Creation and queue calls give `Res[_, gpu.Err]` (`code` is `GPUnnn`). Recording never fails at the call: `enc.finish()` gives the first error, as in WebGPU.
- `dev.create_buffer(size, usage, label)`, `create_buffer_with`, `create_texture(w, h, format, usage, label)`, `create_texture_mips(.., levels, label)`, `create_sampler`, `create_bind_group`, `create_render_pipeline`, `create_compute_pipeline`, `create_query_set`. Usage bits: `VERTEX INDEX UNIFORM STORAGE COPY_SRC COPY_DST` (buffers), `SAMPLE TARGET COPY_SRC COPY_DST` (textures: one layer, one sample).
- Bytes: `gpu.f32s`, `u32s`, `u16s`, `read_f32s`, `read_u64s`. `q = dev.queue()`: `write_buffer`, `write_texture` (tight rows), `read_buffer`, `read_texture`, `write_texture_level`, `read_texture_level`, `generate_mips` (each level the mean of 2 by 2 texels of the one above), `submit([command buffers])` (each once).
- Commands: `var enc = dev.encoder()`; `var pass = enc.begin_pass(gpu.PassDesc { label, colors: [gpu.ColorAttach.clear(tex, c)], depth: some(gpu.DepthAttach.clear(tex, 1.0)) })`; `pass.set_pipeline`, `set_vertex_buffer`, `set_index_buffer`, `set_bind_group`, `set_viewport`, `set_scissor`, `set_blend_constant`, `set_stencil_reference`, `draw`, `draw_indexed`; `enc.end_pass(own pass)`; copies, timestamps; `begin_compute_pass`, `dispatch`. `gpu.soft` timestamps count work (stage runs).

## Formats and pipelines

`R8 Rg8 Rgba8` (normalised), `R16F Rg16F Rgba16F`, `R32F Rg32F Rgba32F`, `Depth16`, `Depth32F`, `Stencil8`; a texel is stored as exactly what the format holds (normalised ones are clamped and rounded), bytes are WebGPU's; 32-bit float formats are not blendable.

`gpu.RenderPipelineDesc { label, vertex, fragment: Opt, buffers, varyings, topology, cull, front, targets, depth, layouts, derivs }`; topologies are `TriangleList TriangleStrip LineList LineStrip PointList`. A `VertexLayout { stride, step, attrs }` feeds locations (`Float32`, `Float32x2/x3/x4`, `Unorm8x4`, `Uint32`, `Sint32`; per vertex or instance). A `ColorTarget` has a format, an optional `gpu.BlendState` (`alpha()`, `additive()`, `premultiplied()`, or your own) and a write mask. `layouts`: bind group layouts (`gpu.LayoutEntry { binding, kind }`). Depth-only: `fragment: none`, no targets. `depth` is `gpu.DepthState.test(format, write, compare)` or a literal with `stencil`, `bias`, `bias_slope`, `bias_clamp`.

## The shader subset (what 5.9g2 will compile)

A stage is a pure function (no effects, no mutable captures):

- **Vertex** `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`: `VertexIn { vertex_index, instance_index, attrs }` (`attrs[l]` is location `l`, missing components 0, 0, 0, 1); `VertexOut { pos, v }` (clip space, z in 0 to w; `v` the varyings).
- **Fragment** `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`: `FragIn { frag_coord, front_facing, v, dx, dy }`; results `gpu.color(c)`, `gpu.colors([..])`, `gpu.discard()`.
- **Compute** `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]`: a `Store` writes four words of a storage buffer after the dispatch.
- **Values**: `F32`, `Int`, `Bool`, `gpu.Vec2/3/4` (`+ - *`, `dot`, `cross`, `normalize`, `mix`), `gpu.Mat4` (row-major, `m * v`, `translate scale rotate_x rotate_y perspective ortho`; cosine and sine are passed), lists of a literal length; `let var if match for while return`. Not allowed: growing heap data, `Str`, `Map`, recursion, effects.
- **Binds** `b`: `f32 vec4 mat4 u32` read uniform and storage buffers (0 outside), `sample`, `sample_compare`, `load`, `dimensions` read textures; `sample_level(g, t, s, uv, lod)` and `sample_grad(g, t, s, uv, ddx, ddy)` pick mip levels (`SamplerDesc` has `mip`, `lod_min`, `lod_max`; `sample` is level 0).
- **Derivatives**: with `derivs: true`, `f.dpdx(k)`, `f.dpdy(k)` are the change of varying `k` to the next pixel (zero otherwise). **Not done**: multisampling, workgroup memory (a compute stage returns its stores).

## What gpu.soft computes

- Screen position `x + (cx / w * 0.5 + 0.5) * width`, y flipped, snapped to 1/256 pixel; integer edge functions at pixel centres; top-left fill rule; clipping against `z >= 0` and `w >= 2^-16`.
- Weights `float32(edge) / float32(area)`, perspective-correct varyings, `FrontFace.Ccw` as seen with y up; the depth test comes before the fragment stage, the write after it.
- Blend `src * sf OP dst * df` in `F32`, then the format's rounding. Sampling: nearest `floor(u * w)`, linear along x then y with `f = fract(u * w - 0.5)`; clamp, repeat, mirror; a comparison sampler gives `reference OP depth` as 1 or 0 (2 by 2 filtered when linear).
- Lines: the pixels whose centre column (row, if steeper) lies in `[start, end)` of the major axis, the other coordinate floored where the line crosses it (exact in 1/256 pixels); a point is the pixel that contains it; both are clipped like triangles.
- Mips: `lod` is limited to the sampler's range and the last level; `<= 0` reads level 0 with `mag`, above it `min` on level `floor(lod + 0.5)` (`mip` nearest) or on `floor(lod)` and the next, blended (linear). `sample_grad`: `lod = log2(max(|ddx * size|, |ddy * size|))`, log2 as the exponent plus `t * (1.3465552 - 0.3465552 * t)`, `t` the mantissa minus 1.
- Stencil: `DepthAttach.with_stencil(depth, 1.0, stencil_tex, 0)` (`Stencil8`), `DepthState.stencil: some(gpu.StencilState)` (a `StencilFace` a side, masks; ops `Keep Zero Replace Invert IncClamp DecClamp IncWrap DecWrap`); with a stencil state the fragment stage runs before the stencil and depth tests. Depth bias adds `bias * r + bias_slope * m` (`r` 1/65535 or 2^-23, `m` the larger depth change over a pixel), limited by `bias_clamp`.
- Bands: a pass is cut into bands of 16 rows drawn by tasks (`SIQ_THREADS`), so the bytes are the same for 1, 2 or 8 threads. `compiler/tests/gpu/tools/golden_gpu.py` (numpy `float32`) draws the same scenes to the bit.

## Error codes

| Code | Meaning |
|---|---|
| GPU001 to 004 | size, usage or mip count not allowed (buffer 256 MiB, texture 8192, size a multiple of 4) |
| GPU010 | resource of another device |
| GPU020 to 022 | bind group differs from its layout or lacks a usage |
| GPU030 to 039 | pipeline: layouts, stage and target mismatch, formats, blend, mask, varyings, vertex layouts, workgroup, stencil masks |
| GPU040 to 042 | destroyed resource, command buffer submitted twice, device lost |
| GPU050 to 053 | pass attachments |
| GPU060 to 062, 070, 071 | copies, writes, mip levels, timestamps |
| GPU080 | `finish` with a pass not ended |
| GPU090 to 098 | draw: state, buffers, bind groups, viewport, counts |
