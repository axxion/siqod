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
