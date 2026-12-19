# Topic: lightgpu

`std.lightgpu` (5.11h1, the GPU counterpart of `std.light`, `siq topic light`): the deferred lighting of an art frame as `@shader` functions, so that it runs on the graphics card. The same functions run as closures on `gpu.soft` (any target, the reference; `siq topic gpu`) and as SPIR-V on `std.vulkan` (`siq topic vulkan`); one program, one source, two devices. Input: the G-buffer of a `sprite.Frame` (albedo, normal, depth, ao, sky openness, emissive, id), which is uploaded once; each frame only a buffer of 112 vec4 changes. Output: the lit frame as `Rgba8` in every look of the scene (`art.flat()`, the pixel look with the palette vote and the outline, gouache with the brush, the ramp, the edges and the paper), with `zoom` and `checker`.

```siqod run
// a flat ground at noon: the CPU path and the shader on gpu.soft
let cam = art.camera(50.0, 0, 8, 8.0).size(32, 24).look_at(0.0, 0.0, 0.0)
var f = sprite.Frame.new(32, 24)
let up = art.oct_encode(vec.Vec3.new(0.0, 1.0, 0.0))
for y in 0..24 {
    for x in 0..32 {
        let q = y * 32 + x
        let z = -(cam.up.y * (12.0 - (y.to[Float]() + 0.5)) / 8.0) / cam.toward.y
        f.albedo.px[q * 4] = 120.to[U8]()
        f.albedo.px[q * 4 + 1] = 100.to[U8]()
        f.albedo.px[q * 4 + 2] = 80.to[U8]()
        f.albedo.px[q * 4 + 3] = 255.to[U8]()
        f.normal.px[q * 2] = up.0.to[U8]()
        f.normal.px[q * 2 + 1] = up.1.to[U8]()
        f.depth.px[q] = (32768.0 + z * 2048.0).round().to[Int]().to[U16]()
        f.ao.px[q] = 255.to[U8]()
        f.sky.px[q] = 255.to[U8]()
    }
}
let sc = light.Scene.new(12.0).with_look(art.flat())
var lit = lightgpu.on_soft(32, 24).unwrap()
lit.upload(lightgpu.planes(f)).unwrap()
lit.render(cam, sc).unwrap()
let px = lit.read().unwrap()
let cpu = light.render_serial(f, cam, sc)
print("gpu {px[(12 * 32 + 16) * 4]} cpu {cpu[12 * 32 + 16].to[Int]() & 255}")
```

```output
gpu 125 cpu 125
```

## Use

- `lightgpu.on_soft(w, h) -> Res[Lit, gpu.Err]` and `lightgpu.on_vulkan(dev, vert, frag, w, h)` make a `Lit` for a frame of `w` by `h` (the G-buffer's size; for supersampling make the frame larger and `d.present` it, which blits bilinear). Both are `!gpu`. `lit.upload(lightgpu.planes(frame))` gives the device the planes (once per G-buffer), `lit.render(cam, scene)` lights them (the arguments of `light.render`; `mut`), `lit.read()` gives `w * zoom * h * zoom * 4` bytes (red first, rows from the top; the scene's `zoom` makes each art pixel a square, the planes stay `w` by `h`), `lit.image()` the Vulkan image (to `present`), `lit.destroy()` frees what the device holds (not the device).
- **Entry points.** `siq shader` lowers the entry points of the program itself, not the library's, so a program that wants the SPIR-V writes two lines: `@shader(vertex) fn light_vs(v: gpu.VertexIn, b: gpu.Binds) -> gpu.VertexOut { lightgpu.fullscreen(v, b) }` and `@shader(fragment) fn light_fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut { lightgpu.shade(f, b) }`; `siq shader -o DIR` writes `light_vs.spv` and `light_fs.spv` (the module prefix is the program's own), whose bytes go to `on_vulkan`. Everything else is `std.lightgpu`'s.
- **G-buffer on the card** (Vulkan): `lit.render_images(albedo, normal, depth, mat, cam, scene) -> Res[vulkan.Image, gpu.Err]` lights four images with no copy through the host: `siq topic lightgpu2`.
- **Window**: `vulkan.open_window` gives the device, `on_vulkan(d, ...)` the `Lit`, each frame `lit.render(cam, scene)` then `d.present(sc, lit.image().unwrap())`. `compiler/tests/lightgpu` runs the scenes below on `gpu.soft` and on a device and prints the milliseconds of 1280 by 720.

## What the shader does

One full-screen triangle; the fragment stage is `light.pixel` in `F32`: the octahedral normal and the world place of the pixel from the depth and the camera; snow (ragged edge, settles on what faces up under an open sky); wet ground (darker, puddles from two octaves of the lattice noise on ground ids, the sky mirrored, the sun's highlight); the sun's `N.L` with the shadow marched over the depth plane (`light.shadow`: `steps` samples closer together near the receiver, jitter per pixel, `soft`, `bias`, `thick`) and the cloud's shadow (`cloud_cover`: two octaves of value noise drifting with the wind); the sky in the shade with ao and sky openness; up to 256 points (`siq topic lightgpu2`) with flicker (`Point.level`, on the host), the first 16 with their own shadows (`point_steps`), emissive, the sparkle of snow in the sun, fog toward the horizon, rain streaks on top. Then the look, the same formulas as the CPU's: **pixel**: the vote of `light.vote` over the palette (a texture of the palette in the order of lightness; OKLab of the lit colour and of the surface from the tables of cube roots of `light`, as a texture) with the rim: a pixel with a much farther neighbour that is not ground takes the palette colour nearest `art.ink` of its pick, and the rain's streak is put on the palette again; **gouache**: the tone, the brush (`vnoise` of the lattice along the stroke's turned axes, two octaves), the five-tone ramp, the edge rules from the depth and ground of the four neighbours, the paper (noise and glints of a plane); **`zoom`**: the stage runs for each pixel of `w * zoom` by `h * zoom` on the art pixel `x / zoom`; **`checker`**: the odd square that continues its left neighbour's surface takes the colour of that pixel, as on the CPU (on a GPU it saves nothing: 3.3 ms against 2.0 at 1280 by 720, since the tests read as much as a pixel costs).

The integer hash of `std.light` (`ihash`) is not recomputed on the card (shaders have bit operators now, but this path was written without them and its tables are tested): `lightgpu` builds the numbers the CPU path would draw from it as tables and textures with the same hash, so a pixel gets the same jitter, snow edge, sparkle and paper as on the CPU. A `Lit` keeps them and writes one when its key changes: the noise plane (half floats, `noise_width(w)` by `h`: the shadow's jitter once, the ragged edge of snow per seed, the paper once, only when the look has it), the sparkle of snow as a **ring** of `3 w` columns of bits (the CPU's draw is `ihash(3 x + step, 5 y + 9)` with `step = floor(time * 3)`, so a third of a second later every pixel reads the next column: one column of `h` hashes is written, 1.4 MB uploaded), the 64 by 64 lattice, the cube-root tables and the palette (every frame of the pixel look, 32 KB), and a table of the rain's columns each frame it rains. The first frame of snow builds the ring (0.3 s at 2560 by 1440, once: render once while loading); `Lit` takes frames up to 5400 wide. The marching is in `F32` (the CPU's is integers in 1/65536), so a ray that ends on the edge of a texel can fall on the neighbour.

## How close, and how fast

A frame of 160 by 96 (a ground, two walls, ao, sky openness and emissive varying), 33 scenes: the nine of the flat look (noon with and without shadows, morning, dusk with fire and fog, night with two lamps, cloud, rain, snow, wet), the pixel look and gouache in the same weathers, `zoom`, `checker`, the snow at other thirds of a second and seeds. `gpu.soft` against `light.render_serial`: flat, every channel within 1 of 255 (`F32` against `Float`); pixel look: identical in all 6 scenes (0 channels over 3); gouache: one pixel of one scene in 7 differs (a brush stroke's band edge fell on the other side: the CPU's noise is 16.16 fixed point, the shader's `F32`: 5.11h2a). The test fails at 3 (for the two looks above 0.1% of the channels). The GTX 1050 Ti against `gpu.soft`: within 1 (0 channels over 2). Time of a frame, render and wait (the CPU path: 11 ms at 640 by 360): **1280 by 720**: flat 0.7 without shadows, 1.7 to 2.7 with; gouache 2.0 to 3.0; pixel look 3.9 to 5.1 (the vote loops over the palette, 32 colours); **2560 by 1440**: flat 2.4 and 6.4 to 11; gouache 7.5 to 11; pixel 13 to 18. Up to 2.5 times as long with other programs on the machine. Snow at 2560 by 1440: 8.3 ms a frame, 11.5 in the frame that starts a third of a second (the CPU wrote 105 ms before: 3.7 million hashes), 0.3 s for the first. `Lit.present`: a window's frame is the display's pace.

## Not yet

The height plane of a G-buffer (`sprite.Frame` has none; the depth gives the place), compute for the shadow march, a Linux window. `docs/tasks.md` 5.11h3.

## Errors

`LGP001`: `read` on a `Lit` without a device. Every other error is `gpu.Err` of the device (`GPUnnn`, `VKnnn`).
- A frame side outside 0 to `lightgpu.MAX_SIDE` (65536) traps in `buffer_size`, `noise_width`, `params`, `params_buf` and `rain_table`.
