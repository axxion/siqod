# Topic: vulkan4 (writing a range of a buffer, culling on the card, indirect draws and dispatches)

More of `std.vulkan` (`siq topic vulkan`, `vulkan2`): update part of a device-local buffer without sending all of it, and draw with a count the card wrote. `examples/vulkan_cull`, `compiler/tests/vulkan/src/ranges.sq` and `cull.sq` (the card against `gpu.soft`).

## A range of a buffer

```text
d.write_range(buf, 32 * 1048576, mb)?                    // 1 MiB in the middle of a 64 MiB buffer; the rest is untouched
let p = d.write_range_async(buf, 0, head)?               // Pending[()]: returns at once, as upload_async
p.take()?                                                // or p.done() each frame
d.copy_buffer(src, dst, src_off, dst_off, n)?            // on the card, no host copy
```

- `d.write_range(buf, offset, bytes)`: through a staging buffer (pieces of 16 MiB: copy, submit, wait). On a host buffer it is `write_host`. `offset` and `bytes.len()` are multiples of 4 and the range is inside the buffer, else `VK090`; a device-local buffer needs `gpu.COPY_DST` (`VK091`; `upload` adds it). On `gpu.soft`: `queue.write_buffer` (`GPU060`, `GPU061`).
- `d.write_range_async(buf, offset, bytes) -> Res[Pending[()], gpu.Err]`: the bytes go in chunks over the next frames (`upload_async`'s budget, cap and chunk size, `siq topic vulkan2`) on the graphics queue, and a last barrier makes them visible to later work. Do not use the buffer before `take()`: a draw, dispatch, `read_buffer`, copy or write that meets the buffer finishes the write first (it waits), `destroy_buffer` cancels it (`take` says `VK083`). A range that overlaps one still on its way is `VK089`; disjoint ranges of one buffer may be on their way together.
- `d.copy_buffer(src, dst, src_off, dst_off, n)`: `src` has `gpu.COPY_SRC`, `dst` `gpu.COPY_DST` (`VK091`), offsets and `n` are multiples of 4 and inside (`VK090`), and inside one buffer the ranges must not overlap (`VK092`; `gpu.soft` refuses it too, `GPU061`). A host destination is visible to the host after the call. On `gpu.soft`: `encoder.copy_buffer_to_buffer`.
- 1 MiB into a 64 MiB buffer on a GTX 1050 Ti (best of 8): `write_range` 0.3 ms, `write_range_async` to `take` 0.5 ms, `copy_buffer` 0.08 ms.

## Indirect draws

A draw command is `VkDrawIndirectCommand`: vertex count, instance count (and two firsts). `d.create_indirect(args, offset, indexed, max_count, max_instances) -> Res[vulkan.Indirect, gpu.Err]` makes one from the words a compute stage wrote at byte `offset` of the buffer `args` (a `gpu.Storage[Int]`: it has `gpu.STORAGE`; 16 bytes inside it, 20 if `indexed`, `offset` a multiple of 4, caps 0 to 2^31 - 1, else `VK094`). Then:

- `d.render_indirect(colors, depth, [(draw, some(ind)), (plain, none)])`, `render_indirect_labelled(.., [(label, items)])` and `end_frame_indirect(sc, frame, clear, depth, items, capture)` (also `_labelled`) draw the items in order; an item with `none` is an ordinary `Draw`. The `Draw` of an indirect item gives the pipeline, buffers, groups, scissor and blend constant; its `count`, `instances`, `first`, `base_vertex` and `first_instance` are not used. A `Draw` has no new field (literals name every field): the indirect part rides beside it, as the labels do.
- **Clamped, never trusted.** Before the pass the card runs a pass of its own (one invocation, a built-in module, `vulkan.indirect_clamp_spirv()`) that reads the first two words as unsigned numbers, replaces a count above its cap (`max_count`, `max_instances`; so 2^31 and more too) by the cap and writes the command into a small buffer of the `Indirect`: the buffer `args` is not changed and needs no indirect usage, and a count a shader got wrong draws at most the caps. The vertex buffers and the list a shader reads should be sized for the caps. The other two words are ignored: the draw starts at vertex 0 and instance 0. `VK095`: the `Indirect` was made `indexed` and its draw has no index buffer, or the reverse.
- Barriers: earlier draws that read the small buffer and earlier writes come before the clamping pass, and the pass before the indirect read; the compute pass that wrote `args` is a call of its own (`d.compute` waits), so nothing else is needed. In `end_frame_indirect` nothing waits.
- `d.destroy_indirect(ind)` frees its buffer and bind group; `close` destroys the clamping pipeline.
- `gpu.soft`: `pass.draw_indirect(args, offset, max_count, max_instances)` and `draw_indexed_indirect` (`GPU120`: no `STORAGE`, a bad offset, too few bytes); the words are read when the pass runs (not when it is recorded) and clamped the same, and the vertex buffers are checked against the caps.

## Indirect dispatches

`d.create_indirect_dispatch(args, offset, max_x, max_y, max_z) -> Res[vulkan.IndirectDispatch, gpu.Err]` (`args` has `gpu.STORAGE`, `offset` a multiple of 4 with 12 bytes inside, the caps 0 to 65,535, else `VK094`) and `d.compute_indirect(items)` / `compute_indirect_labelled(spans)` with items `(vulkan.Dispatch, Opt[IndirectDispatch])` (the `x`, `y`, `z` of an indirect item are not used). The three words are the workgroup counts of `VkDispatchIndirectCommand`; **just before the dispatch** the card clamps each (read as an unsigned number: 2^31 and more are above) to its cap with a one-invocation dispatch (`vulkan.dispatch_clamp_spirv()`) into the item's own buffer, so the dispatch that wrote the counts may come earlier in the same call and a wrong count runs at most the caps, never a device loss. `args` is not changed. `d.destroy_indirect_dispatch(i)`. `gpu.soft`: `pass.dispatch_indirect(args, offset, max_x, max_y, max_z)`, the words read when the dispatch runs (after the writes of the dispatches before it); `GPU120` (no `STORAGE`, a bad offset, too few bytes), `GPU095` (a cap outside 0 to 65,535). Tests: `tests/vulkan/src/dind.sq` (8 cases, equal to the words worked out by hand, the same as `tests/gpu/src/dind.sq` on `gpu.soft`). **Open**: `vkCmdDrawIndirectCount` and several draws in one command (`multiDrawIndirect`) for a list of meshlets: the commands would be clamped one by one, each with its own `first` fields bounded against the buffers (and `drawIndirectFirstInstance` enabled), and the count word zeroes the commands past it; not built.

## Culling with an atomic counter

```text
@shader(compute, 64, 1, 1)
fn cull(i: CIn, @group(0) @binding(0) u: gpu.Uniform[Params], @group(0) @binding(1) inst: gpu.Storage[Inst],
        @group(0) @binding(2) mut args: gpu.Storage[Int], @group(0) @binding(3) mut vis: gpu.Storage[Int]) {
    let k = i.gid.0
    if k < u.value.n and inside(inst.items[k], u.value) {
        let slot = args.atomic_add(1, 1)        // word 1 is the instance count
        if slot < u.value.cap { vis.items[slot] = k }
    }
}
// a frame, no read-back:
d.write_range(args, 0, gpu.u32s([4, 0, 0, 0]))?             // 4 vertices (a strip), 0 instances
d.compute([vulkan.Dispatch { pipeline: cpl, groups: [cbg], x: (n + 63) / 64, y: 1, z: 1 }])?
d.render_indirect(colors, depth, [(draw, some(ind))])?       // the vertex stage reads vis[instance_index]
```

Touch the counter by atomics only (a plain write and an atomic on one word race) and reset it every frame. With frames in flight (`end_frame_indirect` does not wait) keep a list, a counter and an `Indirect` for each `frame.slot`: the culling pass of the next frame would write the list the last one still reads (`examples/vulkan_cull --window` captures every frame, which waits, so one set serves). The order of the list differs between a device and `gpu.soft` (which runs the invocations in the order of their ids), so draw order-free (opaque with a depth test, as the test does) or sort. 2,000,000 instances, 199,712 visible, 1280 by 720, GTX 1050 Ti: culling pass 0.34 ms, indirect draw 0.35 ms, the frame with the counter reset 1 ms of wall time; the picture equals the plain draw of the CPU's list byte for byte.

## Errors

`VK089` overlapping background write, `VK090` range, `VK091` usage bits, `VK092` overlapping copy, `VK094` `create_indirect` and `create_indirect_dispatch`, `VK095` indexedness, `GPU120` `draw_indirect` and `dispatch_indirect` on `gpu.soft`, `VK096` anisotropy (`siq topic shader2`).
