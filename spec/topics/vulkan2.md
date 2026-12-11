# Topic: vulkan2 (moving bytes between the host and the card)

More of `std.vulkan` (`siq topic vulkan`): `write_image`, `read_image`, `read_image_level`, `write_host`, `upload` and `read_buffer`.

## How a transfer runs

One staging buffer, one copy command (`vkCmdCopyBufferToImage` or `vkCmdCopyImageToBuffer`, with the barriers for the image's layout), one fence. The staging buffer is in host-cached memory (`HOST_VISIBLE | HOST_COHERENT | HOST_CACHED`) where the device has such a type, else in coherent memory: the CPU reads cached memory fast and reads write-combined memory slowly. The mapped bytes are moved eight at a time and repacked sixteen at a time (`U8x16`), never one byte to a list: a 2 MiB readback took 245 ms that way. Creating and destroying a staging buffer costs about 5 microseconds, so none is kept between calls.

Measured on a GTX 1050 Ti (Windows), 960 by 540 (2,073,600 bytes), best of 8: `write_image` 0.65 ms, `read_image` of `Rgba8` 1.4 ms and of `Depth32F` 1.2 ms (before: 3 ms to 40 ms for the write, 300 ms for the read). At 1080p (8 MiB): `read_image` 5.0 ms (`Rgba8`) and 4.6 ms (`Depth32F`), `write_image` 3.2 ms (before: 1197 ms, 1219 ms and 11 ms). Nothing in a frame needs it: keep the G-buffer in images and light it with `lightgpu` `render_images` (`siq topic lightgpu`).

## An image that was never written

It reads as zeros (colour 0, depth 0.0), and a draw that samples it sees zeros: an image in no layout yet is cleared (`vkCmdClearColorImage`, `vkCmdClearDepthStencilImage`) before its first read, copy or sampling. `VK041` is retired. A chain made by `create_image_mips` is cleared in all its levels.

## Sizes and bytes

`write_image` takes exactly `w * h * texel` bytes (`VK053` otherwise); `read_image` gives as many, rows from the top. `upload` pads to a multiple of 4 and `read_buffer` gives the padded size. `compiler/tests/vulkan/src/transfer.sq` moves a pattern through sizes that are not a multiple of 8, 16 or 1024 bytes and checks every byte.
