# texc_atlas

A texture atlas in a block-compressed format on the card (`std.texc`, `siq topic texc`). The program makes a 1024 by 256 atlas (a gradient, soft noise, a flat disc, a sprite with a soft edge and alpha) and a normal map, encodes them on all the cores (`texc.bc7`, `texc.bc5`: a quarter of the memory of `Rgba8` for the atlas, 1 byte a texel for the normals), writes them to `std.vulkan` images of the formats `gpu.Format.Bc7` and `Bc5`, samples them with a shader on a full-screen triangle (`src/view.sq`, `b.sample`; the card decodes the blocks), and compares the picture with the source, and what `read_image` gives back (the blocks, decoded here).

```
siq shader -o spv
siq build src/main.sq -o atlas
atlas spv
```

Without a Vulkan loader or a device that samples BC (nearly every desktop card does; `d.supports_format(gpu.Format.Bc7)` asks) the program prints what it encoded and `skip: REASON`, and exits with 0. `compiler/tests/texc_atlas.rs` builds and runs it.
