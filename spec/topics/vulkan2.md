# Topic: vulkan2 (moving bytes between the host and the card)

More of `std.vulkan` (`siq topic vulkan`): `write_image`, `read_image`, `read_image_level`, `write_host`, `upload` and `read_buffer`.

## How a transfer runs

One staging buffer, one copy command (`vkCmdCopyBufferToImage` or `vkCmdCopyImageToBuffer`, with the barriers for the image's layout), one fence. The staging buffer is in host-cached memory (`HOST_VISIBLE | HOST_COHERENT | HOST_CACHED`) where the device has such a type, else in coherent memory: the CPU reads cached memory fast and reads write-combined memory slowly. The mapped bytes are moved eight at a time and repacked sixteen at a time (`U8x16`), never one byte to a list: a 2 MiB readback took 245 ms that way. Creating and destroying a staging buffer costs about 5 microseconds, so none is kept between calls.

Measured on a GTX 1050 Ti (Windows), 960 by 540 (2,073,600 bytes), best of 8: `write_image` 0.65 ms, `read_image` of `Rgba8` 1.4 ms and of `Depth32F` 1.2 ms (before: 3 ms to 40 ms for the write, 300 ms for the read). At 1080p (8 MiB): `read_image` 5.0 ms (`Rgba8`) and 4.6 ms (`Depth32F`), `write_image` 3.2 ms (before: 1197 ms, 1219 ms and 11 ms). Nothing in a frame needs it: keep the G-buffer in images and light it with `lightgpu` `render_images` (`siq topic lightgpu`).

## An image that was never written

It reads as zeros (colour 0, depth 0.0), and a draw that samples it sees zeros: an image in no layout yet is cleared (`vkCmdClearColorImage`, `vkCmdClearDepthStencilImage`) before its first read, copy or sampling. `VK041` is retired. A chain made by `create_image_mips` is cleared in all its levels.

## Sizes and bytes

`write_image` takes exactly `w * h * texel` bytes (`VK053` otherwise); `read_image` gives as many, rows from the top. `upload` pads to a multiple of 4 and `read_buffer` gives the padded size. `compiler/tests/vulkan/src/transfer.sq` moves a pattern through sizes that are not a multiple of 8, 16 or 1024 bytes and checks every byte.

## GPU timings by pass (labelled spans and timestamp queries)

Off is the start: no query pool, no extra command in any pass. `d.set_timing(true)` asks for the times. The draws of a pass come in labelled spans, `[(label, draws), ..]`, to `d.render_labelled(colours, depth, spans)`, `d.end_frame_labelled(sc, frame, clear, depth, spans, capture)` and `d.compute_labelled(spans)`; the spans of one label add up. The old `render`, `end_frame` and `compute` take a plain list (one span labelled `""`), and `Draw` and `Dispatch` are as they were, so no existing code changes. (`std.lightgpu` labels its pass `light`.)

```text
d.set_timing(true)
d.render_labelled(colour, depth, [("gbuffer", g_draws), ("light", [lamp]), ("paint", p_draws)])?
for t in d.timings() { io.print("{t.0}: {t.1} ms") }    // this very call, labels in order of first appearance
let sh = d.end_frame_labelled(sc, fr, clear, depth, spans, false)?
io.print("{sh.timings} of {sh.gpu_ms} ms")              // the frame two back (below)
```

- `render` and `compute` wait for the queue, so `d.timings() -> List[(Str, Float)]` (milliseconds) and `d.gpu_ms()` (first to last command) are those of the call just made. `end_frame` is asynchronous: `Shown.timings` and `Shown.gpu_ms` are those of the last frame that used the same slot, the frame two back (`begin_frame` waited for its fence, so the queries are read at once, without `WAIT`); empty for the first two frames and after a frame that was not submitted.
- A timestamp (bottom of the pipe) is written at the start of the commands, at the start of the pass, after each span and at the end; `VK_QUERY_RESULT_64_BIT`, `timestampPeriod` from the limits, `timestampValidBits` masks the difference. The first span starts with the commands, so the transitions before the pass, the clears at its start and (in `end_frame`) a wait for the image are the first label's; the last span ends after the pass. The labels tile the pass: they add up to `gpu_ms` less what follows the pass (a capture copy). GTX 1050 Ti, 64 cubes at 1920x1080 in three labels: they were 99.3 percent of `gpu_ms`.
- At most 61 spans a pass (the draws of later ones count in the 61st); a span without draws is left out.
- No timestamps (`timestamp_bits` 0, or the pool cannot be made): every list is empty and nothing is recorded, never an error. `d.timing_commands()` counts the timestamp and reset commands recorded since `open` (0 while off), `d.timing_works()` says whether queries are taken, `d.simulate_no_timestamps(true)` is the test hook of that path. `d.set_timing(false)` clears the lists.
- Older calls stay: `d.enable_timing(sc)` (`VK068` where there are no timestamps) turns timing on, and `d.gpu_time_ns(sc, frame.slot) -> Res[Opt[Int]]` after `begin_frame` is the render pass of that slot's frame before, in nanoseconds.

## Background transfers (`upload_async`, `write_image_async`)

`upload` and `write_image` wait for the queue. For data that streams in while frames are drawn there are two that never do:

```text
let p = d.upload_async(mesh_bytes, gpu.VERTEX)?       // Pending[Buffer]: returns at once
let q = d.write_image_async(tex, pixels)?             // Pending[()] (`write_image_levels_async` takes the levels)
... frames: begin_frame, end_frame ...                // each frame moves the transfers on a little
if p.done() { let vb = p.take()? ... }                // done never waits; take waits for what is left
```

- The `Buffer` exists only inside the `Pending`: `take()` is the one way to get it, so it cannot be used before the data is there. An image is the caller's, so `write_image_async` makes the rule a runtime one: a draw that samples an image, `read_image` or `write_image` that meets one with a transfer on its way finishes the transfer first (it waits), `destroy_image` cancels it and `take` then says `VK083`, a second background write to it is `VK081` (an image used as a render target meanwhile is not settled: take first). A second `take` is `VK080`, a closed device `VK082`; nothing crashes.
- The queue: a family with transfer and no graphics (a copy engine) when the device has one (`d.transfer_family`, -1 if not; GTX 1050 Ti: family 1, granularity 1), else the graphics queue with a command pool and fences of its own. Never `vkQueueWaitIdle` or `vkDeviceWaitIdle`. Ownership of the data goes from the transfer family to the graphics family inside: the release is in the last chunk's commands, the acquire is a small submission on the graphics queue when the last fence has signaled (done by the step that sees it, no wait), so frames submitted later come after it. A fresh image of every level goes through the transfer queue; one that was used goes through the graphics queue (its contents would have to be released first). `d.simulate_no_transfer_queue(true)` forces the fallback.
- The cost to a frame is bounded: a transfer is cut into chunks (`set_transfer_chunk`, 2 MiB), each staged in its own host buffer; one step (`begin_frame`, `render`, `pump_transfers`) copies at most `set_transfer_budget` bytes (2 MiB) and at most `set_transfer_cap` (32 MiB) is staged in flight, so 256 MB never takes more host memory than that; finished chunks give theirs back. `done` copies only when nothing is in flight, so polling many `Pending`s in a frame costs no more than polling one. The destination buffer is made when its first chunk is due, and a step that needs a new block of memory ends there.
- A new block of memory (16 MiB or the size asked) costs a frame 2 ms to 11 ms (the system allocates it): `d.reserve_buffer_memory(bytes)`, `reserve_image_memory` and `reserve_staging` get it at load time.
- One thread: call the `async` forms, `done`, `take` and `pump_transfers` from the thread that draws (the `Device` is not locked: it is not `Send`; a `Shared` holds it, use it inside `lock` only).
- Measured (`cube spv --stream 256 60 2048 2048 reserve [fallback]` in `examples/vulkan_cube`, GTX 1050 Ti, 1280 by 720; the time is from before `begin_frame` to after `end_frame`, so the host copy is in it; 60 baseline frames, then 256 MB in 16 buffers of 16 MB): the frame call has a mean of 0.47 ms and, with the upload, 1.0 ms (+0.6, the step), the slowest 1.6 to 1.8 ms; 130 frames to land; the GPU time of the pass is the same. On the graphics queue (`fallback`) the mean is +1 ms and the slowest up to 2.8 ms. Not reserved, a frame that gets a block costs 2 to 11 ms more. All 16 buffers read back equal. `docs/performance.md`.

## Compressed images (`Bc1`, `Bc5`, `Bc7`)

Blocks are written and read as they are, a level takes `gpu.level_bytes(f, w, h)` bytes, `write_image_mips` takes the blocks of all levels, a new image reads as zero blocks (`vkCmdClearColorImage` is not allowed on one), `write_image_async` cuts them by block rows: `siq topic texc`.
