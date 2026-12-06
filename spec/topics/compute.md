# Topic: compute

Typed compute stages (5.9g2d2, G2 of `docs/gpu-design.md`): a compute shader that takes its place in the dispatch as `@builtin` fields and reads and **writes** storage buffers. The older form (`fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]`, four floats a store) stays. For the shader subset see `siq topic shader`, for the devices `siq topic gpu` and `siq topic vulkan`.

```siqod
struct Params {
    dt: F32
    count: Int
}
struct Particle {
    pos: gpu.Vec2
    vel: gpu.Vec2
    n: Int
}
struct CIn {
    @builtin(global_invocation_id) gid: (Int, Int, Int)
}

@shader(compute, 8, 1, 1)
fn step(i: CIn, @group(0) @binding(0) u: gpu.Uniform[Params], @group(0) @binding(1) mut s: gpu.Storage[Particle]) {
    let k = i.gid.0
    if k < u.value.count {
        let p = s.items[k]
        s.items[k].pos = gpu.v2(p.pos.x + p.vel.x * u.value.dt, p.pos.y + p.vel.y * u.value.dt)
        s.items[k].n += 1
    }
}

// What `gpu.soft` runs: an adapter that reads the buffers from `Binds`, calls `step` with a `mut` copy and returns the words that changed.
fn read_particle(b: gpu.Binds, i: Int) -> Particle {
    let w = i * 6
    Particle { pos: gpu.v2(b.f32(0, 1, w), b.f32(0, 1, w + 1)), vel: gpu.v2(b.f32(0, 1, w + 2), b.f32(0, 1, w + 3)), n: b.i32(0, 1, w + 4) }
}
fn particle_words(p: Particle) -> List[Int] {
    [gpu.f32_bits(p.pos.x), gpu.f32_bits(p.pos.y), gpu.f32_bits(p.vel.x), gpu.f32_bits(p.vel.y), gpu.i32_bits(p.n), -1]
}
pub fn step_soft(inv: gpu.ComputeIn, b: gpu.Binds) -> List[gpu.Poke] {
    let before = gpu.load_items(b.words(0, 1) / 6, b, read_particle)
    var s = gpu.Storage { items: before }
    step(CIn { gid: inv.global_id }, gpu.Uniform { value: Params { dt: b.f32(0, 0, 0), count: b.i32(0, 0, 1) } }, mut s)
    gpu.diff_items(0, 1, 6, before, s.items, particle_words)
}
```

## The form

- `@shader(compute, x, y, z)` is the workgroup size (1, 1, 1 without); the product is at most 256. The function has no result.
- The first parameter is `gpu.ComputeIn` or a struct whose fields are `@builtin(global_invocation_id)`, `@builtin(local_invocation_id)` or `@builtin(workgroup_id)`, each a `(Int, Int, Int)`.
- Then `@group(g) @binding(b)` parameters: `gpu.Uniform[T]` (read, std140) and `gpu.Storage[T]` (std430). `T` is an `F32`, `Int`, `gpu.Vec2/3/4`, `gpu.Mat4` or a struct of those; an element of a storage buffer is one `T`, `s.items[i]`, `i` a value.
- **`mut` is the write.** A `gpu.Storage[T]` taken as `mut s` can be assigned (`s.items[i] = v`, `s.items[i].pos = v`, `s.items[i].n += 1`); without `mut` the assignment is `E0408` and the module marks the block `NonWritable`. `mut` on a uniform block is `E0490`. Only a compute stage writes: a vertex or fragment stage with a `mut` block is `E0499`.
- A write is a store of the changed scalars in program order; a read after it (`s.items[k]` again) sees it, inside a branch or a loop and after a `continue`; a store under a false condition does not happen, and the padding of an element is never written.
- An `Int` is 32 bits signed in the module: write it back with `gpu.i32_bits`, read it with `Binds.i32`.

## Between invocations

A device gives no order among the invocations of a dispatch and no visibility of one's writes to another: a stage whose invocations write what another reads is a race. Write the elements you own (the ones `gid` names) and read others only if no invocation writes them. Between two dispatches of a pass the writes are visible. `gpu.soft` runs every invocation on the buffers as they were before the dispatch and applies the writes in the order of the invocations when it ends: one of the results a device may give, and the result of any stage without a race.

## On `gpu.soft`

A pipeline still takes the stage as a closure, so `step` is called from the adapter above (a compiler-made one is open). `gpu.diff_items(group, binding, stride, before, after, words)` turns the changed words into `gpu.Poke`s (a `-1` word is padding, never written); the element has six words (std430: `pos` at 0, `vel` at 8, `n` at 16, the stride rounded up to 24). `dev.create_typed_compute_pipeline(gpu.TypedComputeDesc { label, shader: step_soft, workgroup: (8, 1, 1), layouts })` makes the pipeline; the layout names the blocks `gpu.BindKind.UniformBlock` and `gpu.BindKind.Storage`. Record `set_pipeline`, `set_bind_group` and `dispatch(x, y, z)` in a compute pass as for the older form.

## On `std.vulkan`

The module of `siq shader` is the stage; its workgroup size is in the module. `d.create_compute_pipeline(spv, [layout])` makes the pipeline (the bind group layouts by group index; every layout is visible to the vertex, fragment and compute stages), `d.compute([vulkan.Dispatch { pipeline, groups: [bg], x, y, z }])` records the dispatches in order in one command buffer (a barrier makes the uploads visible to the first and each dispatch's writes visible to the next), submits and waits, and `d.read_buffer(buf)` gives the bytes of a buffer made with `gpu.COPY_SRC`. The uniform buffer is made with `gpu.UNIFORM` (`gpu.BindKind.UniformBlock`, descriptor type 6), the storage buffer with `gpu.STORAGE | gpu.COPY_SRC` and filled with `d.upload`. On `lavapipe` and on a card the words equal `gpu.soft`'s bit for bit for a stage whose operations are exact (`+`, `-`, `*` of an `F32`, integers): `compiler/tests/vulkan/src/particles.sq` runs the example above on both and compares all 288 bytes.
