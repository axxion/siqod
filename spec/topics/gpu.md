# Topic: gpu

`std.gpu` (G1 of `docs/gpu-design.md`, task 5.9g1): WebGPU's model (device, queue, buffers, textures, samplers, bind groups, render and compute pipelines as data, command encoders, passes, timestamps, readback) over two software devices: `gpu.null()` (validates and records, draws nothing) and `gpu.soft()` (a deterministic CPU rasteriser in pure Siqod: the same bytes on every target and for any number of threads). Shaders are not compiled yet (5.9g2): a pipeline takes its vertex and fragment stages as ordinary Siqod functions or closures that `gpu.soft` calls per vertex and per fragment. All shader arithmetic is `F32`. Creating and submitting GPU work is the effect `!gpu`; `queue.submit` also says `!async` (the soft device runs its bands as tasks).

```siqod run
fn vs(v: gpu.VertexIn, b: gpu.Binds) -> gpu.VertexOut {
    gpu.VertexOut { pos: v.attrs[0], v: [v.attrs[1]] }
}
fn fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    gpu.color(f.v[0])
}
let dev = gpu.soft().unwrap()
let q = dev.queue()
let target = dev.create_texture(8, 8, gpu.Format.Rgba8, gpu.TARGET | gpu.COPY_SRC, "target").unwrap()
let vb = dev.create_buffer_with(gpu.VERTEX, gpu.f32s([-1.0, -1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, 1.0, -1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0, -1.0, 1.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0]), "triangle").unwrap()
let layout = gpu.VertexLayout { stride: 32, step: gpu.Step.PerVertex, attrs: [gpu.VertexAttr { loc: 0, offset: 0, fmt: gpu.VFormat.Float32x4 }, gpu.VertexAttr { loc: 1, offset: 16, fmt: gpu.VFormat.Float32x4 }] }
let pipeline = dev.create_render_pipeline(gpu.RenderPipelineDesc { label: "red", vertex: vs, fragment: some(fs), buffers: [layout], varyings: 1, topology: gpu.Topology.TriangleList, cull: gpu.Cull.Off, front: gpu.FrontFace.Ccw, targets: [gpu.ColorTarget.replace(gpu.Format.Rgba8)], depth: none, layouts: [] }).unwrap()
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
match dev.create_buffer(10, gpu.VERTEX, "odd") {
    ok(_) => print("made")
    err(e) => print(e.text())
}
```

```output
28 of 64 pixels are red
GPU002: buffer `odd`: size 10 must be a multiple of 4; round it up
```

## Model

- `gpu.soft()` and `gpu.null()` give a `gpu.Device` (`Res`, `!gpu`). Resources (`Buffer`, `Texture`, `Sampler`, `BindGroup`, `RenderPipeline`, `QuerySet`) are handles: copies share the object; `destroy()` makes a later submit that uses it fail (GPU040).
- Creation and queue calls give `Res[_, gpu.Err]` (`err.code` is `GPUnnn`, `err.text()` says what to change). Recording never fails at the call: `enc.finish()` and `end_pass` give the first error recorded, as in WebGPU.
- `dev.create_buffer(size, usage, label)`, `create_buffer_with(usage, bytes, label)`, `create_texture(w, h, format, usage, label)`, `create_sampler(desc)`, `create_bind_group(layout, entries)`, `create_render_pipeline(desc)`, `create_compute_pipeline(desc)`, `create_query_set(n)`. Usage bits: `VERTEX INDEX UNIFORM STORAGE COPY_SRC COPY_DST` (buffers), `SAMPLE TARGET COPY_SRC COPY_DST` (textures; one mip level, one layer, one sample).
- Bytes: `gpu.f32s`, `u32s`, `u16s` make them, `read_f32s`, `read_u64s` read them. `q = dev.queue()`: `write_buffer`, `write_texture` (tight rows), `read_buffer`, `read_texture`, `submit([command buffers])` (each once; `!gpu !async`).
- Commands: `var enc = dev.encoder()`; `var pass = enc.begin_pass(gpu.PassDesc { label, colors: [gpu.ColorAttach.clear(tex, c)], depth: some(gpu.DepthAttach.clear(tex, 1.0)) })`; `pass.set_pipeline`, `set_vertex_buffer`, `set_index_buffer`, `set_bind_group`, `set_viewport`, `set_scissor`, `set_blend_constant`, `draw`, `draw_indexed`; `enc.end_pass(own pass)`; copies (rows a multiple of 256 bytes), `write_timestamp`, `resolve_query_set`; `begin_compute_pass`, `dispatch`. `gpu.soft` timestamps count work (vertex plus fragment stage runs), `gpu.null` writes zeros.

## Formats and pipelines

`R8 Rg8 Rgba8` (normalised), `R16F Rg16F Rgba16F`, `R32F Rg32F Rgba32F`, `Depth16`, `Depth32F`; a texel is stored as exactly what the format holds (half: nearest even; normalised: `floor(clamp(v, 0, 1) * 255 + 0.5)`), bytes are WebGPU's; 32-bit float formats are not blendable.

`gpu.RenderPipelineDesc { label, vertex, fragment: Opt, buffers, varyings, topology, cull, front, targets, depth, layouts }`. A `VertexLayout { stride, step, attrs }` feeds locations (`Float32`, `Float32x2/x3/x4`, `Unorm8x4`, `Uint32`, `Sint32`; per vertex or instance). A `ColorTarget` has a format, an optional `gpu.BlendState` (`alpha()`, `additive()`, `premultiplied()` or your own) and a write mask. `layouts` are bind group layouts by group (`gpu.LayoutEntry { binding, kind }`). Depth-only: `fragment: none`, no targets.

## The shader subset (what 5.9g2 will compile)

A stage is a pure function (no effects, nothing mutable captured):

- **Vertex** `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`: `VertexIn { vertex_index, instance_index, attrs }` (`attrs[l]` is location `l`, missing components 0, 0, 0, 1); `VertexOut { pos, v }` (clip space, z in 0 to w; `v` the varyings).
- **Fragment** `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`: `FragIn { frag_coord, front_facing, v }`; results `gpu.color(c)`, `gpu.colors([..])`, `gpu.discard()`.
- **Compute** `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]`: a `Store` writes four words of a storage buffer after the dispatch.
- **Values**: `F32`, `Int`, `Bool`, `gpu.Vec2/3/4` (`+ - *`, `dot`, `cross`, `normalize`, `mix`), `gpu.Mat4` (row-major, `m * v`, `translate scale rotate_x rotate_y perspective ortho`; no trigonometry: pass cosine and sine), lists of a literal length; `let var if match for while return`. Not allowed: growing heap data, `Str`, `Map`, recursion, effects.
- **Binds** `b`: `f32 vec4 mat4 u32` read uniform and storage buffers (0 outside), `sample`, `sample_compare`, `load`, `dimensions` read textures.
- **Not in G1**: derivatives and mip levels (level 0, the `mag` filter), multisampling, stencil, depth bias, lines and points.

## What gpu.soft computes

- Screen position `x + (cx / w * 0.5 + 0.5) * width`, y flipped, snapped to 1/256 pixel; integer edge functions at pixel centres; top-left fill rule (edge `a -> b` is top or left when `dy < 0` or `dy == 0 and dx > 0` in y-down pixels); clipping against `z >= 0` and `w >= 2^-16`, a guard band of 2^26.
- Weights `float32(edge) / float32(area)`, perspective-correct varyings, `FrontFace.Ccw` as seen with y up; depth test before the fragment stage, write after it.
- Blend `src * sf OP dst * df` per channel in `F32`, then the format's rounding. Sampling: nearest `floor(u * w)`, linear along x then y with `f = fract(u * w - 0.5)`; clamp, repeat, mirror; a comparison sampler gives `reference OP depth` as 1 or 0 (2 by 2 filtered when linear).
- Bands: a pass is cut into bands of 16 rows drawn by tasks (`SIQ_THREADS`), so the bytes are the same for 1, 2 or 8 threads. `compiler/tests/gpu/tools/golden_gpu.py` (numpy `float32`) draws the same scenes and agrees to the bit on every target.

## Error codes

| Code | Meaning |
|---|---|
| GPU001 to 003 | size or usage not allowed (buffer 256 MiB, texture 8192, size a multiple of 4) |
| GPU010 | resource of another device |
| GPU020 to 022 | bind group differs from its layout or lacks a usage |
| GPU030 to 038 | pipeline: layouts, stage and target mismatch, formats, blend, mask, varyings, vertex layouts, workgroup |
| GPU040 to 042 | destroyed resource, command buffer submitted twice, device lost |
| GPU050 to 053 | pass attachments |
| GPU060 to 062, 070, 071 | copies, writes, timestamps |
| GPU080 | `finish` with a pass not ended |
| GPU090 to 098 | draw: state, buffers, bind groups, viewport, counts |
