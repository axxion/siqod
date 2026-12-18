# Topic: gpusort

`std.gpusort` (C48): a stable 32-bit radix sort of keys with values on the graphics card, written as typed compute stages of the shader subset (workgroup memory, barriers, atomics: `siq topic compute`). One source runs as SPIR-V on `std.vulkan` and as closures on `gpu.soft`; `gpusort.reference` is the CPU version. The keys are the unsigned 32-bit words (the low 32 bits of an `Int`), the values any 32-bit words; equal keys keep their order.

```siqod run
let ks = [5, 3, 4294967295, 3, 0, 256]
let r = gpusort.reference(ks, [10, 11, 12, 13, 14, 15])
print("{r.0}")
print("{r.1}")
let dev = gpu.soft().unwrap()
let s = gpusort.on_soft(dev, 16).unwrap()
let g = s.sort_words(gpu.u32s(ks), gpu.u32s([10, 11, 12, 13, 14, 15])).unwrap()
print("{gpusort.words(g.0) == r.0 and gpusort.words(g.1) == r.1}")
```

```output
[0, 3, 3, 5, 256, 4294967295]
[14, 11, 13, 10, 15, 12]
true
```

## Use on a card

```siqod
use std.gpusort
use std.vulkan

fn sort_on_card(d: vulkan.Device, dir: Str, keys: Bytes, vals: Bytes) -> Res[(Bytes, Bytes), gpu.Err] !gpu !fs {
    let m = gpusort.load_modules(dir).unwrap()
    let s = gpusort.on_vulkan(d, m, keys.len() / 4)?
    s.sort_words(keys, vals)
}
```

- `siq shader -o DIR` of a program that uses `std.gpusort` writes the five modules `DIR/gpusort.radix_count.spv`, `scan_blocks`, `scan_sums`, `scan_add`, `radix_scatter` (the program needs no entry point of its own). `gpusort.load_modules(DIR)` reads them (`!fs`); `gpusort.on_vulkan(d, modules, cap)` makes the five pipelines and the scratch buffers for up to `cap` keys (`0` to 16,776,960: a dispatch has at most 65,535 workgroups of 256).
- `s.sort(keys, vals, n)` sorts the first `n` words of two `vulkan.Buffer`s made with `gpu.STORAGE` (and `gpu.COPY_SRC` to read them back; `d.upload(bytes, usage)`): they hold the result when it returns. One submission of 20 dispatches, and it waits. `s.sort_words(keys_bytes, vals_bytes)` uploads, sorts and reads back (`gpusort.words(bytes)` is the list of words). `s.prepare(keys, vals, n)` makes a `VkJob` (the bind groups and the words of the passes), `s.run(job)` submits it, `s.release(job)` frees it: a program that sorts the same buffers every frame keeps the job and pads a smaller set with the key 4294967295. `s.destroy()` frees the sorter.
- `gpusort.on_soft(dev, cap)` and `SoftSort.sort`, `sort_words` are the same on any `gpu.Device` (`gpu.soft()`): the reference of a test for what a card gives; it runs the invocations one at a time, so keep `n` small (hundreds).
- Errors: `VK090` and `GPU090`, more keys than the sorter holds.

## The algorithm

Four passes of 8 bits from the lowest digit, the keys and values going between the caller's buffers and a scratch copy (the result is back in the caller's after the fourth). A pass is five dispatches:

1. `radix_count` (a workgroup of 256 per tile of 256 keys): the digits of the tile are counted in workgroup memory with an atomic add and written as the column `tile` of a table with a row for each digit (`table[digit * tiles + tile]`).
2. `scan_blocks`, `scan_sums`, `scan_add`: the exclusive prefix sum of the whole table, in place: 256 entries a workgroup (Hillis and Steele in workgroup memory), the sums of the blocks by one workgroup that carries the running total, the scanned sums added back. The scan makes a digit's row start after all smaller digits and, inside it, tiles in order.
3. `radix_scatter`: a key goes to `table[digit * tiles + tile] + rank`, the rank being the number of keys before it in the tile with the same digit (counted from the digits in workgroup memory). No atomic decides the order of equal keys, so the sort is **stable** and the same on every run and on every device.

The tile's rank loop is quadratic in the tile (256 by 256 in workgroup memory): the cost of the simple stable choice, which a card does in a few milliseconds.

## Measured

`compiler/tests/vulkan/src/sortcheck.sq` (the test `siq topic vulkan` runs) on the GTX 1050 Ti, random 32-bit keys with 32-bit values, a job kept and run again (best of 8, GPU time from the timestamps of the queue, `d.gpu_ms()`, wall from the clock around `s.run`): 65,536 pairs 0.36 ms (wall 0.46), 250,000 1.25 ms (1.6), **1,000,000 5.3 ms of GPU time (wall 5.6 ms)**, 4,000,000 23.2 ms (23.5): about 190 million pairs a second, the wall time following the GPU time (the 20 dispatches are one submission). The first `sort` of a program, with its preparation (four uploads of the pass words and four bind groups) and a cold queue, takes about 57 ms for a million. Every result equals `gpusort.reference` word for word, and so do thirteen shapes of keys (0, 1, 255, 256, 257, 1,000, 65,536 and 100,001 random keys, few values, one byte, all equal, reversed). `compiler/tests/gpu/src/gpusort_tests.sq` checks the reference against an ordinary sort of `(key, index)` pairs and the stages on `gpu.soft` against the reference.

## Notes

- The stages are in a library module (`std.gpusort`): the compiler gives such a module the `NAME_soft` adapters of its typed stages like a program's own (`siq topic compute`). On `gpu.soft` a stage without workgroup memory (`scan_add`) goes in a typed pipeline (`create_typed_compute_pipeline`), the others in workgroup pipelines (a stage without workgroup memory also runs in a workgroup pipeline: that pipeline calls the adapter once for a workgroup, and the adapter then runs the invocations of the workgroup one after the other).
- Workgroups are 256 invocations (the limit of `gpu.soft`; Vulkan guarantees 128, every desktop card gives 1,024). The modules use `Storage[Int]` words: a key above 2^31 is a negative `Int` on a device, and `>>` and `& 255` give the digit either way.
- Not done: keys of 64 bits, a sort by a float or a signed key (flip the sign bit, or all bits of a negative float, into the key first), and a radix of 4 bits for a smaller table.
