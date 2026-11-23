# Topic: vulkan

`std.vulkan` (G3 of `docs/gpu-design.md`, task 5.9g3): a Vulkan device for Windows and Linux (macOS has Metal only). The Vulkan loader is opened at run time (`ffi.open`: `vulkan-1.dll`, `libvulkan.so.1`), every function is a pointer from `vkGetInstanceProcAddr` / `vkGetDeviceProcAddr` called through `@fnptr`, so a machine without Vulkan is an `Err` and never a failed start. Native only (`check` works everywhere). Calls are the effect `!gpu` (the module stands for it, as `gpu` does); a package lists `gpu` in `[caps]`.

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

## What exists (stage 1, headless)

- `vulkan.open() -> Res[vulkan.Device, gpu.Err]`: loads the loader, makes an instance (API 1.1 at least: SPIR-V 1.3), picks the best physical device with a graphics and compute queue (a discrete GPU, then integrated, virtual, CPU: lavapipe and WARP-like drivers come last), makes a logical device with one queue and a command pool (resettable buffers). No extension is enabled; the swap chain will need `VK_KHR_swapchain`.
- `vulkan.loader_found() -> Bool`: the loader opens and has its entry point (the cheap test before `open`).
- `vulkan.Device` fields: `name kind api_version driver_version vendor_id device_id queue_family timestamp_bits timestamp_period max_image_2d max_color_attachments min_uniform_align min_storage_align buffer_image_granularity max_memory_allocations memory_flags memory_heap heap_sizes`. `kind`: 0 other, 1 integrated, 2 discrete, 3 virtual, 4 CPU. `memory_flags[t]` are the property bits of memory type `t` (1 device local, 2 host visible, 4 host coherent, 8 host cached); `d.find_memory(type_bits, want)` is the allocator's lookup.
- `d.describe()` one line; `d.driver_text()` the driver as its vendor writes it (NVIDIA `581.57`); `d.self_test()` submits an empty command buffer and waits for its fence (2 s); `d.close()` waits for the queue and destroys the pool, the device and the instance and unloads the loader. Close a device once.
- `vulkan.result_name(r)` names a `VkResult`.

## Errors

`Res[_, gpu.Err]`, never a crash. The code says what to do:

| Code | Meaning |
|---|---|
| `VK001` | no Vulkan loader (`vulkan-1.dll` / `libvulkan.so.1`) or it has no entry point: install the GPU driver |
| `VK002` | `vkCreateInstance` or the device listing failed (no driver registered) |
| `VK003` | the driver lacks a function the module needs |
| `VK004` | no physical device, or none with a graphics and compute queue |
| `VK005` | the best device is older than Vulkan 1.1 |
| `VK006` | `vkCreateDevice` failed |
| `VK007` | `vkCreateCommandPool` failed |
| `VK020` | a call gave a `VkResult` other than success (the message names it) |

A program that must run everywhere checks `open()` and falls back to `gpu.soft()`; the tests of this module print `skip: REASON` and pass where there is no device.

## The plan (what comes next, `docs/tasks.md` 5.9g3)

Buffers and textures over an own sub-allocator (large `vkAllocateMemory` blocks, `find_memory`, `buffer_image_granularity`), staging uploads, a command encoder that translates `std.gpu` passes (viewport, scissor, clear/load/store, vertex and index buffers, draws), graphics pipelines from the SPIR-V that `siq shader` writes (Vulkan's clip space has +y down: `gpu.soft` follows WebGPU, so the viewport has a negative height), barriers inferred from usage, readback through a host-visible buffer, then the swap chain in a `std.window` window. Hardware rasterisation and single-precision math differ from `gpu.soft` by a few units of 255 on edges and lit surfaces: the comparisons state a tolerance per channel, bit identity is not expected.

## Testing

`cargo test --test vulkan` builds `compiler/tests/vulkan` and runs it: `skip: ...` (stderr note) without a device, the checks of the specification's guarantees (limits at least the minimum, power-of-two alignments, a device-local and a host-visible coherent memory type) and an empty submission with one. On Linux, Mesa's `lavapipe` (`mesa-vulkan-drivers`) makes the test run on a machine without a GPU. The module enables no layer: the validation layer (the SDK's) is not installed on the development machine, so the exit "no validation-layer errors" of 5.9g3 is not yet checked.
