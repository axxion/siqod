# Topic: compute

Typed compute stages (G2 of `docs/gpu-design.md`): a compute shader that gets its place in the dispatch as `@builtin` fields and **writes** storage buffers (the older form `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Store]`, four floats a store, stays). See `siq topic shader` for the subset, `gpu` and `vulkan` for the devices.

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
- The first parameter is `gpu.ComputeIn` or a struct of `(Int, Int, Int)` fields `@builtin(global_invocation_id)`, `@builtin(local_invocation_id)` or `@builtin(workgroup_id)`.
- Then `@group(g) @binding(b)` parameters: `gpu.Uniform[T]` (read, std140) and `gpu.Storage[T]` (std430). `T` is an `F32`, `Int`, `Bool`, `gpu.Vec2/3/4`, `gpu.Mat4`, an `Array[T, N]` (`N` a literal) or a struct of those, nested, at most 256 scalars; an element of a storage buffer is one `T`, `s.items[i]`, `i` a value. A `Bool` is a 32-bit 0 or 1 in the buffer. The layout is std140 in a uniform block (array stride 16, struct alignment 16) and std430 in a storage block (an array of `F32` has the stride 4; a `Vec3` element 16), with `Offset` and `ArrayStride` decorated; `gpu.soft` reads and writes the same words. A store `s.items[k].w[j] = v` with `j` a value is one store to that element.
- **`mut` is the write.** A `gpu.Storage[T]` taken as `mut s` can be assigned (`s.items[i] = v`, `s.items[i].pos = v`, `s.items[i].n += 1`); without `mut` the assignment is `E0408` and the module marks the block `NonWritable`. `mut` on a uniform block is `E0490`; a vertex or fragment stage with a `mut` block is `E0499` (only compute writes).
- A write is a store of the changed scalars in program order; a later read (`s.items[k]` again) sees it, in a branch, in a loop and after a `continue`; a store under a false condition does not happen and padding is never written.
- An `Int` is 32 bits signed in the module: write it back with `gpu.i32_bits`, read it with `Binds.i32`.

## Between invocations

A device gives no order among the invocations of a dispatch and no visibility of one's writes to another: a stage whose invocations write what another reads is a race: write the elements you own (the ones `gid` names), read others only if none writes them. Between two dispatches of a pass writes are visible. `gpu.soft` runs every invocation on the buffers as they were before the dispatch and applies the writes in invocation order when it ends: one of the results a device may give, and the one of any stage without a race.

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
- `tile.barrier()` makes every invocation of the workgroup wait until all have arrived (`OpControlBarrier`, scope Workgroup, semantics AcquireRelease and WorkgroupMemory): the writes before it are seen after it. All must reach it, the same number of times (a loop whose count they agree on is right). A stage that calls it says `!gpu`, the one effect a shader has.
- Memory starts undefined on a device: write a cell before reading it. Between two barriers an invocation reads only cells no other invocation writes (as for buffers). The size and the `@workgroup` counts are literals.

## Atomics

`s.atomic_add(i, v)`, `atomic_min`, `atomic_max`, `atomic_exchange` and `atomic_cmpxchg(i, cmp, v)` (writes `v` if the cell held `cmp`) of a `mut gpu.Storage[Int]` or a `gpu.Workgroup[Int]` read cell `i`, write the new value and return the old one in one step (`OpAtomicIAdd`, `SMin`, `SMax`, `Exchange`, `CompareExchange`; scope Device for a buffer, Workgroup for a cell; relaxed; `+` wraps at 32 bits). The receiver is a parameter named directly and a buffer is `mut` in a compute stage, else `E0516`; other element types have none.

- While atomics work on a word, read it with `atomic_add(i, 0)` and write it with atomics only. Counts, sums, the least and the greatest do not depend on the order; a compare-exchange loop retries with `cur = old` until `old == cur`; who gets which old value is undefined.
- `gpu.soft` runs the invocations in order and the atomics see each other; `s.items[i]` still reads the buffer as before the dispatch, and the changed words are written when it ends, after the plain writes. An index outside the buffer is `GPU102` (a cell nothing wrote, `GPU101`).

## On `gpu.soft`

**The compiler writes the adapter.** For every typed stage `f` of a module (vertex, fragment or compute) it appends `f_soft` to the module, of the form a pipeline takes: `fn(gpu.VertexIn, gpu.Binds) -> gpu.VertexOut`, `fn(gpu.FragIn, gpu.Binds) -> gpu.FragOut`, `fn(gpu.ComputeIn, gpu.Binds) -> List[gpu.Poke]`. It builds the input struct from the vertex, fragment or invocation (`@location(n)` from `attrs[n]` or `v[n]`), reads every `gpu.Uniform[T]` and `gpu.Storage[T]` from the bound words at the module's std140 and std430 offsets, calls `f`, and returns the result struct as a `VertexOut` (position and varyings by location) or a `FragOut` (colours by location); a compute stage returns the words its `mut` blocks changed (`gpu.diff_items`, never a padding word). **Workgroup memory**: the adapter of a stage with `@workgroup` parameters runs one workgroup at a time (`dev.create_workgroup_compute_pipeline(gpu.WorkgroupComputeDesc { label, shader: reduce_soft, workgroup: (64, 1, 1), layouts })`; `reduce_soft` is `!gpu`) as tasks that run in a fixed order and take turns at each barrier, so the phases between barriers run in lockstep and the result is the same on every run (also under `SIQ_THREADS=n`) and a device's for a stage without a race. A cell nothing wrote is `GPU101` when read (on a device, undefined), a barrier that some invocation never reaches `GPU100` (on a device, a hang). One source gives both devices: `siq shader` for `std.vulkan`, `f_soft` for `gpu.soft`. The stage's structs and block types must be declared in its module; a module with an `f_soft` of its own keeps it (a hand-written adapter works with `gpu.load_items`, `gpu.diff_items`, `gpu.f32_bits`, `gpu.i32_bits`; `gpu.Storage { items, at: none }`). A `Storage` is read whole on every call: use a compute stage for a large buffer.

`dev.create_typed_compute_pipeline(gpu.TypedComputeDesc { label, shader: step_soft, workgroup: (8, 1, 1), layouts })` makes the pipeline of the example above (a stage without workgroup memory runs in a workgroup pipeline too); the layout names the blocks `gpu.BindKind.UniformBlock` and `gpu.BindKind.Storage`. The element is 24 bytes (std430: `pos` at 0, `vel` at 8, `n` at 16). A compute pass is as for the older form.

## On `std.vulkan`

The module of `siq shader` is the stage; its workgroup size is in the module. `d.create_compute_pipeline(spv, [layout])` makes the pipeline (layouts by group index, visible to every stage), `d.compute([vulkan.Dispatch { pipeline, groups: [bg], x, y, z }])` records the dispatches in order in one command buffer (a barrier makes the uploads visible to the first and each dispatch's writes to the next), submits and waits, and `d.read_buffer(buf)` gives the bytes of a buffer made with `gpu.COPY_SRC`. The uniform buffer is made with `gpu.UNIFORM` (`gpu.BindKind.UniformBlock`, descriptor type 6), the storage buffer with `gpu.STORAGE | gpu.COPY_SRC` and filled with `d.upload`. On `lavapipe` and a card the words equal `gpu.soft`'s bit for bit for a stage whose operations are exact (`+`, `-`, `*` of an `F32`, integers).
