# Topic: vulkan

`std.vulkan` (G3 of `docs/gpu-design.md`, task 5.9g3): a Vulkan device for Windows and Linux (macOS has Metal only): headless, or presenting to a `std.window` window (Windows so far). The loader is opened at run time (`ffi.open`: `vulkan-1.dll`, `libvulkan.so.1`), every function is a pointer from `vkGetInstanceProcAddr` / `vkGetDeviceProcAddr` called through `@fnptr`, so a machine without Vulkan is an `Err` and never a failed start. Native only (`check` works everywhere). Calls are the effect `!gpu` (the module stands for it, as `gpu` does); a package lists `gpu` in `[caps]`.

It is a module of its own, not a kind of `gpu.Device`: `std.gpu` pipelines hold Siqod closures for `gpu.soft`, and Vulkan needs the SPIR-V of the same `@shader` functions (`siq shader -o DIR`, `siq topic shader`), so `vulkan.PipelineDesc` is `gpu.RenderPipelineDesc` over SPIR-V bytes. The types of `std.gpu` (formats, blend and depth state, vertex layouts, samplers, bind group layout entries) are shared.

```siqod
use std.io
use std.vulkan

pub fn main() !io !gpu {
    match vulkan.open() {
        ok(d) => {
            io.print(d.describe())
            match d.self_test() {
                ok(_) => io.print("queue ok")
                err(e) => io.print(e.text())
            }
            d.close()
        }
        err(e) => io.print("skip: {e.text()}")
    }
}
```

## The device

- `vulkan.open() -> Res[vulkan.Device, gpu.Err]`: loads the loader, makes an instance (API 1.1 at least: SPIR-V 1.3), picks the best physical device with a graphics and compute queue (discrete, integrated, virtual, then CPU drivers such as lavapipe), makes a logical device with one queue and a resettable command pool. No extension or layer is enabled. `vulkan.loader_found()` is the cheap test before it. Both opens first start the runtime's threads (a loaded Vulkan driver may take the thread-local slots the runtime reads directly, after which `gpu.soft` and `task.par_map` could not start a thread).
- Fields of `vulkan.Device`: `name kind api_version driver_version vendor_id device_id queue_family timestamp_bits timestamp_period max_image_2d max_color_attachments min_uniform_align min_storage_align buffer_image_granularity max_memory_allocations memory_flags memory_heap heap_sizes` (`kind`: 0 other, 1 integrated, 2 discrete, 3 virtual, 4 CPU; `memory_flags[t]`: 1 device local, 2 host visible, 4 host coherent, 8 host cached). `d.describe()`, `d.driver_text()`, `d.find_memory(type_bits, want)`, `d.self_test()` (an empty submission and its fence), `d.close()` (once).

## Memory, buffers, images

- The sub-allocator is the module's own: `vkAllocateMemory` blocks of 16 MiB or more per memory type, first fit, ranges freed and joined (`d.allocate`, `d.release`, `d.memory_use() -> (total, used)`). Buffers and optimal-tiling images never share a block, which satisfies `bufferImageGranularity` without bookkeeping; host-visible blocks stay mapped.
- `d.create_buffer(size, usage, host)` (`gpu.VERTEX INDEX UNIFORM STORAGE COPY_SRC COPY_DST`; `host`: visible and coherent, for staging and readback), `d.upload(bytes, usage)` (device-local, filled through a staging buffer: copy, submit, wait), `d.write_host(buf, offset, bytes)`, `d.destroy_buffer`.
- `d.create_image(w, h, format)` (any `gpu.Format`, colour or depth), `d.write_image(img, bytes)` (staging copy, then sampled layout), `d.read_image(img)` (rows from the top, as `queue.read_texture`), `d.destroy_image`. Layouts are tracked: after a pass an image is `TRANSFER_SRC_OPTIMAL`.
- `d.create_sampler(gpu.SamplerDesc)`, `d.create_bind_group(layout_entries, [vulkan.Bound.Buf(b), Tex(i), Smp(s)])`: the entries of a layout are a storage buffer (`siq shader` declares every `gpu.Binds` buffer so, uniform or storage), a sampled image and a sampler at their group and binding.

## Pipelines and passes

- `d.create_pipeline(vulkan.PipelineDesc { vertex, fragment, buffers, topology, cull, front, targets, depth, layouts })`: `vertex` and `fragment` are the `.spv` bytes (entry `main`), the rest is `std.gpu`'s. Viewport, scissor and blend constants are dynamic.
- `d.render([vulkan.ColorAtt { target, clear }], depth, [vulkan.Draw])`: one pass; `clear: none` loads. `vulkan.draw(pipeline, vertex_buffers, count)` makes a plain `Draw`; a `Draw` has the index buffer (`index32`), instance and base counts, the blend constant and the bind groups. One command buffer, submitted and waited for: barriers are the conservative ones (an `ALL_COMMANDS` dependency before and after each pass, a transfer-to-host barrier before readback).
- The viewport has a negative height: `std.gpu` clip space has y up (WebGPU), Vulkan's has y down, and the winding the rasteriser sees is then the same, so `gpu.FrontFace.Ccw` is `COUNTER_CLOCKWISE`.

## A window

`vulkan.open_window(window.native_handle()) -> Res[vulkan.Device, gpu.Err]` makes the instance with `VK_KHR_surface` and `VK_KHR_win32_surface`, the surface of the window, and a device with `VK_KHR_swapchain` and a queue family that does graphics, compute and presentation (Windows; elsewhere `VK060`). Then:

- `d.create_swapchain(w, h, vsync) -> vulkan.Swapchain` (the size is the window's client size; UNORM format, blue first when offered; `FIFO`, or `IMMEDIATE`/`MAILBOX` with `vsync` false), `d.present(sc, image) -> Res[Bool]`, `d.destroy_swapchain(sc)`, `d.wait_idle()`, `sc.size() image_count() format_code() presented() recreated()`.
- `present` shows an image a pass drew (`TRANSFER_SRC_OPTIMAL`): it blits it, bilinear when the sizes differ, onto the next swap chain image and presents; two frames are in flight (acquire semaphore, fence and command buffer per frame, a semaphore per image). It follows a window resize by itself (the surface's current extent is compared before the acquire) and rebuilds on `OUT_OF_DATE` or `SUBOPTIMAL`; `ok(false)` means no frame went out (minimised, or rebuilt for the next call).
- Order: destroy images, the swap chain, then `d.close()`. `examples/vulkan_cube` is a lit cube spinning in a window (`siq shader -o spv; siq build src/main.sq; cube spv`, `--auto 40` runs 40 frames with a resize and checks them).

## Against `gpu.soft`

`compiler/tests/vulkan` draws each scene once as data on `gpu.soft` and on the device and compares the images; hardware rasterisation and single-precision arithmetic differ from the software rasteriser by a unit or two of 255, never in coverage (the culling scene has no difference at all). Tolerances (per channel, units of 1/255; depth in units of the format): 2 for every colour scene (the largest difference measured is 1; 2 for the blend scene with its ten blend equations); depth 16-bit 2, 32-bit float 16 units of 2^-24. Bit identity is not expected and not tested. The numbers measured are in the Log of `docs/tasks.md`.

## Errors

`Res[_, gpu.Err]`, never a crash: `VK001` no loader or entry point (install the driver), `VK002` instance or device listing failed, `VK003` the driver lacks a function, `VK004` no device with a graphics and compute queue, `VK005` older than Vulkan 1.1, `VK006` `vkCreateDevice`, `VK007` the command pool, `VK020` a call gave a `VkResult` other than success (named in the message), `VK030` to `VK034` memory (allocate, map, no type, create and bind a buffer), `VK035` images, `VK036` a shader module (not whole words), `VK037` render pass, framebuffer or pipeline layout, `VK038` pipeline, `VK039` a pass without colour, `VK040` more than 16 vertex buffers, `VK041` reading an image never drawn to, `VK050` to `VK054` descriptors, samplers, `write_image` and `write_host` misuse, `VK060` no presentation here (system or extension), `VK061` no device that can present, `VK062` the surface, `VK063` a window without area, `VK064` the surface's images cannot be a copy target, `VK065` the swap chain.

## Open, and testing

Not yet: presenting on Linux (X11/Wayland surfaces), drawing straight into the swap chain image (the picture is blitted), a pipeline cache on disk, inferred (not conservative) barriers, timestamps, a `gpu.Device` kind that runs a whole `std.gpu` program (needs the SPIR-V attached to pipelines), no validation layer is enabled (the SDK is not installed on the development machine). `cargo test --test vulkan --test vulkan_window` builds the package and the example, writes the shaders with `siq shader`, and runs them: `skip: REASON` (stderr note) where there is no loader or device, the checks of the specification's guarantees and the scene comparison where there is one (the window test also needs a desktop). On Linux Mesa's `lavapipe` (`mesa-vulkan-drivers`) makes it run without a GPU.
