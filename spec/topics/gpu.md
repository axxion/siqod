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

- `gpu.soft()` and `gpu.null()` give a `gpu.Device` (`Res`, `!gpu`). A resource is a handle (`gpu.Buffer`, `gpu.Texture`, `gpu.Sampler`, `gpu.BindGroup`, `gpu.RenderPipeline`, `gpu.QuerySet`): copies share the object; `destroy()` on a buffer or texture makes a later submit that uses it fail with GPU040. Resources of another device are refused (GPU010).
- Every creation returns `Res[_, gpu.Err]`; `err.code` is `GPUnnn`, `err.text()` names what to change. Recording never fails at the call: `enc.finish()` (and `end_pass`) gives the first error recorded, as in WebGPU.
- `dev.create_buffer(size, usage, label)`, `create_buffer_with(usage, bytes, label)`, `create_texture(w, h, format, usage, label)`, `create_sampler(desc)`, `create_bind_group(layout, entries)`, `create_render_pipeline(desc)`, `create_compute_pipeline(desc)`, `create_query_set(n)`. Usage bits: `VERTEX INDEX UNIFORM STORAGE COPY_SRC COPY_DST` (buffers), `SAMPLE TARGET COPY_SRC COPY_DST` (textures). Textures have one mip level, one layer, one sample.
- Bytes in and out: `gpu.f32s`, `u32s`, `u16s` make `Bytes`; `gpu.read_f32s`, `read_u64s` read them. `q = dev.queue()`: `write_buffer(buf, offset, bytes)`, `write_texture(tex, bytes)` (tight rows), `read_buffer(buf, offset, size)`, `read_texture(tex)` (the bytes of the format, top row first), `submit([command buffers])` (each once: GPU041).
- Commands: `var enc = dev.encoder()`; `var pass = enc.begin_pass(gpu.PassDesc { label, colors: [gpu.ColorAttach.clear(tex, colour)], depth: some(gpu.DepthAttach.clear(tex, 1.0)) })`; `pass.set_pipeline`, `set_vertex_buffer(slot, buf, offset)`, `set_index_buffer(buf, fmt, offset)`, `set_bind_group(i, group)`, `set_viewport`, `set_scissor`, `set_blend_constant`, `draw(vertices, instances, first_vertex, first_instance)`, `draw_indexed(indices, instances, first_index, base_vertex, first_instance)`; `enc.end_pass(own pass)`; `copy_buffer_to_buffer`, `copy_texture_to_buffer` and `copy_buffer_to_texture` (rows a multiple of 256 bytes), `write_timestamp(qs, i)`, `resolve_query_set(qs, first, count, buf, offset)`; compute passes `begin_compute_pass`, `dispatch(x, y, z)`.
- `gpu.soft` timestamps count work (vertex stage runs plus fragment stage runs, cumulative), not time, so they are the same on every run; `gpu.null` writes zeros.

## Formats

`R8 Rg8 Rgba8` (unsigned normalised), `R16F Rg16F Rgba16F` (half), `R32F Rg32F Rgba32F`, and the depth formats `Depth16` (normalised) and `Depth32F`. A texel is stored as exactly what the format holds (a half is the nearest half, round to nearest even; a normalised value is `floor(clamp(v, 0, 1) * 255 + 0.5)`); the bytes of `read_texture` are WebGPU's, little endian. The 32-bit float formats are not blendable (GPU034).

## Pipelines as data

`gpu.RenderPipelineDesc { label, vertex, fragment: Opt, buffers: [gpu.VertexLayout], varyings, topology, cull, front, targets: [gpu.ColorTarget], depth: Opt[gpu.DepthState], layouts }`. A `VertexLayout { stride, step, attrs }` feeds shader locations from a buffer (`Float32`, `Float32x2/x3/x4`, `Unorm8x4`, `Uint32`, `Sint32`; per vertex or per instance). A `ColorTarget` has a format, an optional `gpu.BlendState` (`gpu.BlendState.alpha()`, `additive()`, `premultiplied()` or your own factors and operations) and a write mask. `layouts` are the bind group layouts by group index (`gpu.LayoutEntry { binding, kind }`, kinds `Uniform Storage Texture DepthTexture Sampler Comparison`); a draw needs a bind group of that layout for each. A depth-only pipeline has `fragment: none` and no targets.

## The shader subset (what 5.9g2 will compile)

A stage is a pure function (no effects, nothing mutable captured) from its input struct and `gpu.Binds` to its output struct:

- **Vertex**: `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`. `VertexIn { vertex_index, instance_index, attrs: List[Vec4] }` (`attrs[l]` is location `l`; missing components are 0, 0, 0, 1); `VertexOut { pos: Vec4, v: List[Vec4] }` (clip space: x and y in `-w` to `w`, z in `0` to `w`; `v` the varyings).
- **Fragment**: `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`. `FragIn { frag_coord: Vec4 (pixel centre x, y, depth, 1/w), front_facing, v }` (perspective-correct varyings); results `gpu.color(c)`, `gpu.colors([c0, c1, ..])` (one per target) or `gpu.discard()`.
- **Compute**: `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]`; a `Store { group, binding, index, value }` writes four words of a storage buffer after the dispatch (the stage reads the buffers as they were when it started).
- **Values**: `F32`, `Int` (shader `I32`/`U32`), `Bool`, `gpu.Vec2/Vec3/Vec4` (`F32` fields, `+ - *`, `dot`, `cross`, `normalize`, `mix`, `xyz`), `gpu.Mat4` (row-major, `m * v`, `m * n`, `translate scale rotate_x rotate_y perspective ortho`; trigonometry is not in the subset, pass cosine and sine). Lists of a fixed literal length for varyings and colours. Control flow: `let`, `var`, `if`, `match` on enums without payloads, `for` over ranges, `while`, `return`. Not allowed: heap data that grows, `Str`, `Map`, recursion, effects, unbounded loops on data.
- **Binds** (`b`): `b.f32(group, binding, word)`, `b.vec4(group, binding, i)`, `b.mat4(group, binding, i)`, `b.u32(...)` read uniform and storage buffers (0 outside); `b.sample(group, tex, sampler, uv)`, `b.sample_compare(group, tex, sampler, uv, reference)`, `b.load(group, tex, x, y)`, `b.dimensions(group, tex)` read textures.
- **Limits in G1**: no derivatives (`dpdx`), so no mip levels (a sampler uses its `mag` filter and level 0); no multisampling; no stencil; no depth bias; no line or point topology; a triangle with a snapped coordinate beyond 2^26 (in 1/256 pixels) is dropped (guard band); triangles are clipped against `z >= 0` and `w >= 2^-16`, the far plane is a per-pixel depth range test.

## What gpu.soft computes (the reference)

- Screen position `sx = x + (cx / w * 0.5 + 0.5) * width`, `sy = y + (0.5 - cy / w * 0.5) * height`, snapped to 1/256 pixel; edge functions in integers at pixel centres; **top-left fill rule** (a pixel centre on a shared edge belongs to exactly one triangle: the edge `a -> b` is top or left when `dy < 0` or `dy == 0 and dx > 0` in y-down pixels, with the triangle ordered so that its area is positive).
- Weights `float32(edge) / float32(area)`, depth `(l0 z0 + l1 z1) + l2 z2`, varyings `(q0 a + q1 b) + q2 c` with `q_i = p_i / (p0 + p1 + p2)`, `p_i = l_i / w_i`. Front face: counter-clockwise as seen with y up (`FrontFace.Ccw`). The depth test happens before the fragment stage, the depth write after it (a `discard` writes nothing).
- Blend: per channel `src * sf OP dst * df` with the factors of WebGPU, in `F32`, then the format's rounding; `Min` and `Max` ignore the factors.
- Sampling: pixel `i` covers `[i / n, (i + 1) / n)`; nearest takes `floor(u * w)`, linear `a * (1 - f) + b * f` along x then y with `f = fract(u * w - 0.5)`; address modes clamp, repeat, mirror. A comparison sampler (`gpu.SamplerDesc.comparison(cmp, linear)`) gives `reference OP stored depth` as 1 or 0, filtered over 2 by 2 texels when linear.
- Bands: a pass is cut into bands of 16 rows, each drawn by a task of `std.task` over all the draws in order (`SIQ_THREADS`); a pixel's value does not depend on other pixels, so the bytes are the same for 1, 2 or 8 threads. The Python mirror `compiler/tests/gpu/tools/golden_gpu.py` draws the same scenes with `numpy.float32` and agrees to the bit with the interpreter, native code (1, 2, 8 threads) and wasm.

## Error codes

| Code | Meaning |
|---|---|
| GPU001 to GPU003 | size outside the limits (buffer up to 256 MiB, texture up to 8192, queries 1 to 64), size not a multiple of 4, usage bits not allowed |
| GPU010 | a resource of another device (null is 1, soft is 2) |
| GPU020 to GPU022 | bind group: kind differs from the layout, entry missing or extra, resource lacks the usage |
| GPU030 to GPU038 | pipeline: layouts (too many groups, a binding twice), stage and target mismatch, too many targets, wrong format kind, not blendable, mask, depth state, varyings, vertex layouts, compute workgroup |
| GPU040, GPU041, GPU042 | a destroyed resource used, a command buffer submitted twice, the device is lost |
| GPU050 to GPU053 | pass: no attachment or too many, attachment lacks TARGET or has the wrong format kind, a texture twice, sizes differ |
| GPU060 to GPU062 | copy and write: usage, range, row bytes |
| GPU070, GPU071 | timestamp slot or resolve range |
| GPU080 | `finish` with a pass not ended |
| GPU090 to GPU098 | draw: pipeline and attachments differ, vertex or index buffer usage or range, bind group index, viewport or scissor, counts, vertex buffer too small, bind group missing or not of the layout, no pipeline, no index buffer |
