# Topic: lightgpu2 (lighting a G-buffer that is on the card)

`std.lightgpu` on Vulkan (`siq topic lightgpu`, `siq topic vulkan`): the planes need not come from the host as `Bytes`. A game that draws its G-buffer with `std.vulkan` keeps it in images and lights them in place.

```text
// albedo, normal, depth and mat are `vulkan.Image`s the G-buffer pass drew (or `write_image` filled)
let out = lit.render_images(albedo, normal, depth, mat, cam, scene).unwrap()
d.present(sc, out).unwrap()
```

- `lit.render_images(albedo, normal, depth, mat, cam, scene) -> Res[vulkan.Image, gpu.Err]`: all four are `w` by `h` (the `Lit`'s frame) in the encodings of `lightgpu.Planes`: `albedo` and `mat` (ao, sky openness, emissive, id) `Rgba8`; `normal` `Rg8` octahedral (`art.oct_encode`), or `Rgba8` of which red and green are read; `depth` `Rg8` (the two bytes of `Planes.depth`: 1/2048 metres plus 32768, 0 nothing), or a float image (`R32F`, `Depth32F`) that holds the depth in metres, nearer the camera larger, -16 or less for nothing. The alpha of `albedo` is 1 where something is drawn.
- `lit.render_images_with(.., map)` reads a float depth through `lightgpu.DepthMap.new(scale, offset)`: the code is `value * scale + offset`, a code below 0.5 is nothing. A hardware depth buffer of `1 - code / 65536` (nearer smaller) is `new(-65536.0, 65536.0)`; metres with nearer larger is `DepthMap.metres()`, the default.
- The result is the image `lit.image()` gives, `w * zoom` by `h * zoom`, in `TRANSFER_SRC_OPTIMAL`: `d.present`, a later pass or `read_image` take it. It belongs to the `Lit` (the next frame draws into it; a change of the scene's `zoom` makes another). The bind group over the four images is kept while the same images come again (`img.same(other)` is the identity of an image).
- The lit bytes are the same as those of `upload` and `render` of the same planes (the same shader reads the same texels): tested on 28 scenes, with the depth as bytes, as `R32F` and as `Depth32F`. At 1920 by 1080 a frame takes 2 to 5.5 ms, against 12 to 13.5 ms with the upload (GTX 1050 Ti). An image never written reads as zeros (`siq topic vulkan2`).
- Errors: `LGP002` the `Lit` has no Vulkan device (`on_soft`), `LGP003` an image that is not `w` by `h`, `LGP004` a format the plane cannot be. `gpu.soft` has no such call: its planes are textures made by `upload`.

## Many point lights (C40)

```text
var scene = light.Scene.new(23.0).with_ground([9])
for k in 0..64 { scene = scene.add(light.Point.torch(x[k], y[k], z[k])) }   // up to light.max_lamps() = 256
lit.render(cam, scene).unwrap()
```

- Up to 256 lights are lit (`light.max_lamps()`; before: 16, the rest were dropped without a word, a fixed 16-slot array in the scene buffer). The first 16 added keep their shadow march (`scene.point_steps`, as before); the others are shadowless, so put the lights that matter most first. The CPU path (`light.render`) does the same.
- Tiles: from 3 lights on, `params` bins the lights into 32 by 32 pixel tiles (a light goes into every tile its circle on the screen, one pixel wider, touches: a radius of 0 reaches nothing) and the shader walks the list of its pixel's tile, in the order the lights were added, so the sum is the same as the loop over all of them. A tile whose list does not fit the room (64 lights a tile) falls back to trying every light; nothing is dropped. Cost of packing at 1080p: 0.15 ms for 64 lights, 0.6 ms for 256 (`compiler/tests/lightgpu/src/lamps.sq`).
- Cost on a GTX 1050 Ti at 1920 by 1080, torches of 4 m, best of 140 frames, over the 4.0 ms of a frame with none: 16 lights +1.1 ms (before: +2.2), 64 +2.1, 256 +5.9 at 48 pixels a metre; at 72 a metre (larger circles) +1.9, +3.9, +11.3. A light costs about what its circle covers.
- GPU time of the pass: `d.set_timing(true)` (`siq topic vulkan2`), then `d.timings()` after `render` or `render_images` holds `("light", ms)`; off costs nothing.
