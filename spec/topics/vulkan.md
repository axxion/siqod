# Topic: vulkan

`std.vulkan` (G3 of `docs/gpu-design.md`, task 5.9g3): a Vulkan device for Windows and Linux (macOS has Metal only): headless, or presenting to a `std.window` window (Windows so far). The loader is opened at run time (`ffi.open`), every function is a pointer called through `@fnptr`, so a machine without Vulkan is an `Err`, never a failed start. Native only (`check` works everywhere). Calls are the effect `!gpu`; a package lists `gpu` in `[caps]`.

It is not a kind of `gpu.Device`: `std.gpu` pipelines hold Siqod closures for `gpu.soft`, Vulkan needs the SPIR-V of the same `@shader` functions (`siq shader -o DIR`, `siq topic shader`), so `vulkan.PipelineDesc` is `gpu.RenderPipelineDesc` over SPIR-V bytes. The types of `std.gpu` (formats, blend and depth state, vertex layouts, samplers, layout entries) are shared.

```siqod
use std.io
use std.vulkan

pub fn main() !io !gpu {
    match vulkan.open() {
        ok(d) => {
            io.print(d.describe())
            d.close()
        }
        err(e) => io.print("skip: {e.text()}")
    }
}
```

## The device

- `vulkan.open() -> Res[vulkan.Device, gpu.Err]`: loads the loader, makes an instance (API 1.1 at least), picks the best physical device with a graphics and compute queue (discrete, integrated, virtual, then CPU drivers such as lavapipe), makes a logical device with one queue and a command pool. No extension or layer is enabled. `vulkan.loader_found()` is the cheap test before it.
- Fields of `vulkan.Device`: `name kind api_version driver_version vendor_id device_id queue_family timestamp_bits timestamp_period max_image_2d max_color_attachments min_uniform_align min_storage_align buffer_image_granularity memory_flags memory_heap heap_sizes` (`kind`: 0 other, 1 integrated, 2 discrete, 3 virtual, 4 CPU; `memory_flags[t]`: 1 device local, 2 visible, 4 coherent, 8 cached). `d.describe()`, `d.driver_text()`, `d.find_memory(bits, want)`, `d.self_test()` (an empty submission), `d.close()` (once).

## Memory, buffers, images

- The sub-allocator is the module's own: blocks of 16 MiB or more per memory type, first fit, ranges joined (`d.allocate`, `d.release`, `d.memory_use() -> (total, used)`). Buffers and images never share a block (`bufferImageGranularity`); host-visible blocks stay mapped.
- `d.create_buffer(size, usage, host)` (`gpu.VERTEX INDEX UNIFORM STORAGE COPY_SRC COPY_DST`; `host`: visible and coherent, for staging and readback), `d.upload(bytes, usage)` (device-local, filled through a staging buffer: copy, submit, wait), `d.write_host(buf, offset, bytes)`, `d.destroy_buffer`.
- `d.create_image(w, h, format)` (any `gpu.Format`, colour or depth), `d.create_image_mips(w, h, format, levels)` (`img.levels`; for sampling, not a pass's target), `d.write_image(img, bytes)` (level 0, staging copy, then sampled layout), `d.write_image_mips(img, bytes)` (level 0 and the others as `queue.generate_mips` makes them, made on the host: a linear blit reads other texels at odd sizes), `d.read_image(img)` / `d.read_image_level(img, l)` (rows from the top, as `queue.read_texture`), `d.destroy_image`. Layouts are tracked: after a pass an image is `TRANSFER_SRC_OPTIMAL`; one a draw samples is moved to `SHADER_READ_ONLY_OPTIMAL` before the pass, one read back to `TRANSFER_SRC_OPTIMAL`.
- `d.create_sampler(gpu.SamplerDesc)`, `d.create_bind_group(layout_entries, [vulkan.Bound.Buf(b), Tex(i), Smp(s)])`: the entries of a layout are a storage buffer (`siq shader` declares every `gpu.Binds` buffer so, uniform or storage), a sampled image and a sampler at their group and binding.

## Pipelines and passes

- `d.create_pipeline(vulkan.PipelineDesc { vertex, fragment, buffers, topology, cull, front, targets, depth, layouts })`: `vertex` and `fragment` are the `.spv` bytes (entry `main`), the rest is `std.gpu`'s. Viewport, scissor and blend constants are dynamic.
- `d.render([vulkan.ColorAtt { target, clear }], depth, [vulkan.Draw])`: one pass; `clear: none` loads. `vulkan.draw(pipeline, vertex_buffers, count)` makes a plain `Draw`; a `Draw` has the index buffer (`index32`), instance and base counts, the blend constant, the bind groups and a `scissor: Opt[(x, y, w, h)]`. A pass may have no colour (a shadow map: depth only; its size is the depth image's). One command buffer, submitted and waited for; barriers are conservative (`ALL_COMMANDS` around each pass).
- The viewport has a negative height (`std.gpu` clip space has y up), so `gpu.FrontFace.Ccw` is `COUNTER_CLOCKWISE`.

## A window

`vulkan.open_window(window.native_handle()) -> Res[vulkan.Device, gpu.Err]` makes the instance with `VK_KHR_surface` and `VK_KHR_win32_surface`, the surface of the window, and a device with `VK_KHR_swapchain` and a queue family that does graphics, compute and presentation (Windows; elsewhere `VK060`). Then:

- `d.create_swapchain(w, h, vsync) -> vulkan.Swapchain` (the window's client size; UNORM, blue first when offered; `FIFO`, or `IMMEDIATE`/`MAILBOX` with `vsync` false), `d.present(sc, image) -> Res[Bool]`, `d.destroy_swapchain(sc)`, `d.wait_idle()`, `sc.size() image_count() format_code() presented() recreated()`.
- `present` shows an image a pass drew (`TRANSFER_SRC_OPTIMAL`): it blits it, bilinear when the sizes differ, onto the next swap chain image and presents. Two frames are in flight. It follows a window resize by itself (the surface's extent is compared before the acquire) and rebuilds on `OUT_OF_DATE` or `SUBOPTIMAL`; `ok(false)` means no frame went out (minimised, or rebuilt for the next call).
- No blit: `d.create_pipeline_for(desc, sc)` makes a pipeline for the swap chain's format (one `Rgba8` target); `d.begin_frame(sc) -> Res[Opt[vulkan.Frame]]` waits for the frame two back, follows a resize and acquires (`none`: no frame now); `frame.slot` (0 or 1), `frame.width`, `frame.height`; write what the frame reads into a buffer of that slot; `d.end_frame(sc, frame, clear, depth_image, draws, capture) -> Res[vulkan.Shown { shown, picture }]` draws into the image, presents and returns at once (`capture`: waits and returns the picture in `format_code` order, 44 is blue first). The depth image (the caller's, sized `frame.width` by `frame.height`) is cleared to 1.
- Order: destroy images, the swap chain, then `d.close()`. `examples/vulkan_cube` is a lit cube in a window (`siq shader -o spv; siq build src/main.sq; cube spv`; `--auto 40` runs 40 frames with a resize and compares frames with `gpu.soft`; `--bench 300` prints frame times at 1920 by 1080, see `docs/performance.md`).

## Against `gpu.soft`

`compiler/tests/vulkan` draws each scene once as data on `gpu.soft` and on the device and compares the images (gradient, perspective, depth, culling, instances, blending, the lit cube, the crowd, then sampling, all colour formats, a shadow map, mip chains, explicit levels, levels from derivatives); tolerances: 2 of 255 for colour, 2 half-float steps, 8 steps of 2^-20 for floats, depth 16-bit 2, 32-bit 16 steps of 2^-24. The corpus's `mip_trilinear` (levels from `dpdx` on a plane in perspective) is only reported: `gpu.soft`'s derivative is the exact change to the next pixel, the hardware's is taken inside a block of 2 by 2, so the levels differ where it changes quickly; `mip_affine` has derivatives both share and is checked. Numbers: the Log of `docs/tasks.md`.

## Errors

`Res[_, gpu.Err]`, never a crash: `VK001` no loader, `VK002` instance or device listing, `VK003` a missing function, `VK004` no suitable device, `VK005` older than Vulkan 1.1, `VK006` `vkCreateDevice`, `VK007` the command pool, `VK020` a call gave a `VkResult` other than success (named), `VK030` to `VK034` memory, `VK035` images, `VK036` a shader module, `VK037` render pass, framebuffer or pipeline layout, `VK038` pipeline, `VK039` a pass without colour or depth, `VK040` more than 16 vertex buffers, `VK041` reading an image never drawn to, `VK042` no such level, `VK056` a bad level count, `VK057` an attachment with levels or of another size, `VK066` a swap pipeline that is not one `Rgba8` target, `VK067` a frame or depth image of another swap chain size, `VK050` to `VK054` descriptors, samplers, `write_image` and `write_host` misuse, `VK060` no presentation here (system or extension), `VK061` no device that can present, `VK062` the surface, `VK063` a window without area, `VK064` the surface's images cannot be a copy target, `VK065` the swap chain.

## Open, and testing

Not yet: presenting on Linux (X11/Wayland surfaces), a pipeline cache on disk, inferred (not conservative) barriers, timestamps, a `gpu.Device` kind that runs a whole `std.gpu` program, compute pipelines; no validation layer is enabled (the SDK is not installed here). `cargo test --test vulkan --test vulkan_window` builds the package and the example, writes the shaders with `siq shader` and runs them: `skip: REASON` where there is no loader or device (the window test also needs a desktop). On Linux Mesa's `lavapipe` makes it run without a GPU.
