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
```

## The form

- `@shader(compute, x, y, z)` is the workgroup size (1, 1, 1 without); the product is at most 256. The function has no result.
- The first parameter is `gpu.ComputeIn` or a struct whose fields are `@builtin(global_invocation_id)`, `@builtin(local_invocation_id)` or `@builtin(workgroup_id)`, each a `(Int, Int, Int)`.
- Then `@group(g) @binding(b)` parameters: `gpu.Uniform[T]` (read, std140) and `gpu.Storage[T]` (std430). `T` is an `F32`, `Int`, `Bool`, `gpu.Vec2/3/4`, `gpu.Mat4`, an `Array[T, N]` (`N` a literal) or a struct of those, nested, at most 256 scalars; an element of a storage buffer is one `T`, `s.items[i]`, `i` a value. A `Bool` is a 32-bit 0 or 1 in the buffer. The layout is std140 in a uniform block (an array has the stride 16, a struct the alignment 16) and std430 in a storage block (an array of `F32` has the stride 4; a `Vec3` element 16); `ArrayStride` and `Offset` are decorated, and `gpu.soft` reads and writes the same words. A store `s.items[k].w[j] = v` with `j` a value is one store to that element.
- **`mut` is the write.** A `gpu.Storage[T]` taken as `mut s` can be assigned (`s.items[i] = v`, `s.items[i].pos = v`, `s.items[i].n += 1`); without `mut` the assignment is `E0408` and the module marks the block `NonWritable`. `mut` on a uniform block is `E0490`. Only a compute stage writes: a vertex or fragment stage with a `mut` block is `E0499`.
- A write is a store of the changed scalars in program order; a read after it (`s.items[k]` again) sees it, inside a branch or a loop and after a `continue`; a store under a false condition does not happen, and the padding of an element is never written.
- An `Int` is 32 bits signed in the module: write it back with `gpu.i32_bits`, read it with `Binds.i32`.

## Between invocations

A device gives no order among the invocations of a dispatch and no visibility of one's writes to another: a stage whose invocations write what another reads is a race. Write the elements you own (the ones `gid` names) and read others only if no invocation writes them. Between two dispatches of a pass the writes are visible. `gpu.soft` runs every invocation on the buffers as they were before the dispatch and applies the writes in the order of the invocations when it ends: one of the results a device may give, and the result of any stage without a race.

## Workgroup memory and the barrier

```siqod
struct RIn {
    @builtin(global_invocation_id) gid: (Int, Int, Int)
    @builtin(local_invocation_id) lid: (Int, Int, Int)
    @builtin(workgroup_id) wg: (Int, Int, Int)
}

@shader(compute, 64, 1, 1)
fn reduce(i: RIn, @group(0) @binding(0) xs: gpu.Storage[Int], @group(0) @binding(1) mut out: gpu.Storage[Int], @workgroup(64) tile: gpu.Workgroup[Int]) !gpu {
    let l = i.lid.0
    tile.set(l, if i.gid.0 < 1000 { xs.items[i.gid.0] } else { 0 })
    tile.barrier()
    var s = 32
    while s > 0 {
        if l < s {
            tile.set(l, tile.get(l) + tile.get(l + s))
        }
        tile.barrier()
        s = s / 2
    }
    if l == 0 {
        out.items[i.wg.0] = tile.get(0)
    }
}
```

- `@workgroup(n) tile: gpu.Workgroup[T]` is `n` cells (1 to 4096) of a `T` that a block can hold, shared by the invocations of one workgroup (SPIR-V: the `Workgroup` storage class, no layout, no binding). `tile.set(i, v)` writes cell `i` and `tile.get(i)` reads it, `i` a value. Compute stages only; the parameter is not `mut`.
- `tile.barrier()` makes every invocation of the workgroup wait until all have arrived (`OpControlBarrier`, scope Workgroup, semantics AcquireRelease and WorkgroupMemory): the writes before it are seen after it. It must be reached by all of them, the same number of times (a loop whose count they agree on is right). A stage that calls it says `!gpu`, the one effect a shader has.
- Memory starts undefined on a device: write a cell before reading it. Between two barriers an invocation reads only cells no other invocation writes (the same race rule as for buffers).
- The workgroup size of `@shader(compute, x, y, z)` and the `@workgroup` counts are literals; the product of the size is at most 256.

## On `gpu.soft`

**The compiler writes the adapter.** For every typed stage `f` of a module (vertex, fragment or compute) it appends `f_soft` to the module, of the form a pipeline takes: `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`, `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`, `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Poke]`. It builds the input struct from the vertex, the fragment or the invocation (`@location(n)` from `attrs[n]` or `v[n]`), reads every `gpu.Uniform[T]` and `gpu.Storage[T]` from the bound words at the std140 and std430 offsets the module uses, calls `f`, and returns its result struct as a `VertexOut` (the position and the varyings by location) or a `FragOut` (the colours by location); a compute stage returns the words its `mut` blocks changed (`gpu.diff_items`, a padding word is never written). **Workgroup memory**: the adapter of a stage with `@workgroup` parameters runs one workgroup at a time (`dev.create_workgroup_compute_pipeline(gpu.WorkgroupComputeDesc { label, shader: reduce_soft, workgroup: (64, 1, 1), layouts })`, `reduce_soft` is `!gpu`): its invocations are tasks that run in a fixed order and take turns at each barrier, so the phases between barriers run in lockstep and the result is the same on every run (`SIQ_THREADS=n` gives the same bytes for a stage without a race) and equals a device's for a stage without a race. A cell nothing wrote is `GPU101` when it is read (on a device, undefined), a barrier that some invocation of the workgroup never reaches is `GPU100` (on a device, a hang). One source gives both devices: `siq shader` the module for `std.vulkan`, `vertex: f_soft` the closure for `gpu.soft`. The stage's structs and the types of the blocks must be declared in the same module as the stage; a module that has an `f_soft` of its own keeps it (an adapter written by hand, `gpu.load_items`, `gpu.diff_items`, `gpu.f32_bits` and `gpu.i32_bits` still work). A `Storage` is read whole on every call: a large buffer wants a compute stage, not a vertex stage that reads it all.

`dev.create_typed_compute_pipeline(gpu.TypedComputeDesc { label, shader: step_soft, workgroup: (8, 1, 1), layouts })` makes the pipeline of the example above; the layout names the blocks `gpu.BindKind.UniformBlock` and `gpu.BindKind.Storage`. The element has six words (std430: `pos` at 0, `vel` at 8, `n` at 16, the stride rounded up to 24). Record `set_pipeline`, `set_bind_group` and `dispatch(x, y, z)` in a compute pass as for the older form.

## On `std.vulkan`

The module of `siq shader` is the stage; its workgroup size is in the module. `d.create_compute_pipeline(spv, [layout])` makes the pipeline (the bind group layouts by group index; every layout is visible to the vertex, fragment and compute stages), `d.compute([vulkan.Dispatch { pipeline, groups: [bg], x, y, z }])` records the dispatches in order in one command buffer (a barrier makes the uploads visible to the first and each dispatch's writes visible to the next), submits and waits, and `d.read_buffer(buf)` gives the bytes of a buffer made with `gpu.COPY_SRC`. The uniform buffer is made with `gpu.UNIFORM` (`gpu.BindKind.UniformBlock`, descriptor type 6), the storage buffer with `gpu.STORAGE | gpu.COPY_SRC` and filled with `d.upload`. On `lavapipe` and on a card the words equal `gpu.soft`'s bit for bit for a stage whose operations are exact (`+`, `-`, `*` of an `F32`, integers): `compiler/tests/vulkan/src/particles.sq` runs the example above on both and compares all 288 bytes; `shared.sq` sums 1000 integers by 16 workgroups with the stage above (199500 on `gpu.soft`, lavapipe, the GTX 1050 Ti and the CPU).
