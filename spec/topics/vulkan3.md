# Topic: vulkan3 (texture arrays)

Many textures in one draw: a texture array holds `layers` images of one size, format and mip count, and the shader picks the layer with a float it may take from vertex data, so a draw that shows 16 atlases needs one bind group. (Chosen over a bind-group array of textures with `sample_at(.., index, ..)`: an array is core Vulkan 1.0 and WebGPU and Metal have it, a descriptor array needs `shaderSampledImageArrayNonUniformIndexing` and the shader would have to say the index is not uniform; both are not on every card.) `siq topic vulkan` `siq topic gpu` `siq topic shader`.

```siqod
use std.vulkan

pub fn make(d: vulkan.Device, atlases: List[Bytes]) -> Res[vulkan.Image, gpu.Err] !gpu {
    let arr = d.create_image_array(256, 256, atlases.len(), gpu.Format.Rgba8)?
    for (k, px) in atlases.enumerate() {
        d.write_image_layer(arr, k, px)?
    }
    ok(arr)
}

@shader(fragment)
fn fs(f: gpu.FragIn, b: gpu.Binds) -> gpu.FragOut {
    // the layer travels from the vertices in `f.v[0].z` (all three vertices of a triangle carry the same)
    gpu.color(b.sample_layer(0, 0, 1, f.v[0].xy(), f.v[0].z))
}
```

The layout says `gpu.LayoutEntry { binding: 0, kind: gpu.BindKind.TextureArray }` (the sampler as for a plain texture) and the bind group holds `vulkan.Bound.Tex(arr)`; on `gpu.soft` `gpu.Resource.SampledArray(tex)`. An array bound as a plain texture, or a plain one as an array, is `VK087` (`GPU114` on `gpu.soft`); the binding is the one or the other in a shader too (`sample_layer` with `sample` or `load` of the same binding is an error of `siq shader`; `b.dimensions` works on both).

## Device

- `d.create_image_array(w, h, layers, format)`, `create_image_array_mips(w, h, layers, format, levels)`: 1 to `gpu.MAX_LAYERS` (256) layers of a colour format (`Bc1`, `Bc5` and `Bc7` too: `siq topic texc`), `img.array`, `img.layers`, `img.levels`. All layers and levels read as zeros until written (the array is cleared once, when it is made). A one-layer array is an array. An array is sampled, copied and read, never drawn to (`VK087` as a colour attachment, or presented).
- `d.write_image_layer(img, layer, bytes)` fills level 0 of one layer (tight rows, or the blocks), the other layers and levels keep what they hold. `write_image_layer_mips(img, layer, bytes)` makes the levels as `write_image_mips` does, `write_image_layer_levels(img, layer, levels)` takes them. `d.read_image_layer(img, layer)` and `read_image_layer_level(img, layer, level)`. `write_image` and `read_image` refuse an array (`VK087`), the layer calls refuse a plain image (`VK087`); a layer outside the array, or a count of layers outside 1 to 256, is `VK088`; the wrong number of bytes `VK053`.
- Background: `write_image_layer_async(img, layer, bytes)`, `write_image_layer_levels_async(img, layer, levels)` and `write_image_layers_async(img, [levels of layer 0, levels of layer 1, ..])` (all layers in one transfer: an image has one transfer on its way at a time, `VK081`). Arrays go through the graphics queue. `write_image_async` and `write_image_levels_async` take block formats too: a level is cut by block rows (4 rows of texels, `((w + 3) / 4) * block_bytes` bytes a row; the last row of a level whose height is no multiple of 4 ends at the level's edge), the levels of a chain go down to 1 by 1 as one block each.

## Shader

`b.sample_layer(group, binding, sampler, uv, layer)` samples level 0 of a layer (in a fragment stage the card picks the level from the derivatives as `b.sample` does), `b.sample_layer_level(g, t, s, uv, layer, lod)` at a level. `layer` is an `F32` as in Vulkan: it is **rounded to the nearest whole number, a half to the even one, and clamped to 0 to `layers - 1`** (so -3 and NaN give layer 0 and 99 the last layer; `gpu.soft` does exactly this, `F32` infinities clamp). The value is interpolated like any varying: give all three vertices of a triangle the same layer, and avoid values at a half (the rounding of the value after interpolation is the card's). Group, binding and sampler are literals (`E0500`).

`gpu.soft`: `dev.create_texture_array(w, h, layers, format, usage, label)`, `create_texture_array_mips(.., levels, label)` (usage without `TARGET`: `GPU111`; layers 1 to 256: `GPU110`), `q.write_texture_layer(tex, layer, bytes)`, `write_texture_layer_level`, `read_texture_layer`, `read_texture_layer_level`, `q.generate_mips(tex)` for every layer, `tex.layer(k)` (a layer as a plain texture, for copies); a layer outside the array is `GPU112`, a plain texture where an array is wanted or the reverse `GPU113`. `b.sample_layer`, `sample_layer_level` and `dimensions` read it.

Measured (`compiler/tests/vulkan/src/layers.sq`): a 4 by 4 grid of cells, one draw of 96 vertices, 16 layers of 16 by 16 as `Rgba8` and as `Bc7`, layers by cell, reversed, and floats (-3, 99, 2.4, 2.6, 15.4, 100, ..): 0 of 16,384 bytes differ from the CPU's picture and from `gpu.soft` on a GTX 1050 Ti and on lavapipe with the validation layer; mip levels by layer, the array's size in a shader, background writes of layers and of block chains the same.
