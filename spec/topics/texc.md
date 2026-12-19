# Topic: texc (block-compressed textures)

`gpu.Format.Bc7` (RGBA, 16 bytes for 4 by 4 texels: 1 byte a texel, a quarter of `Rgba8`), `Bc5` (two channels, x and y of a normal, 1 byte a texel) and `Bc1` (RGB and a 1-bit alpha, 8 bytes a block, half a byte a texel). A game that runs out of video memory with `Rgba8` atlases (an 8192 by 1536 atlas is 50 MB, 12.6 MB as BC7) encodes them with `std.texc` and keeps the blocks. `std.vulkan` and `gpu.soft` take the formats like any other; a shader's `b.sample` and `b.load` work unchanged (the card decodes). The format set has no sRGB variants of `Rgba8`, so there are none of these either: colours are as stored, linear.

```siqod run
let w = 16
let h = 8
var px: List[Int] = []
for y in 0..h {
    for x in 0..w {
        px = px + [x * 4, y * 8, 128, 255]
    }
}
let rgba = Bytes.of(px)
let blocks = texc.bc7(rgba, w, h, 0)
print("{blocks.len()} bytes for {rgba.len()}: a block of {gpu.block_bytes(gpu.Format.Bc7)} bytes")
print("PSNR above 40 dB: {texc.psnr(rgba, texc.decode_bc7(blocks, w, h)) > 40.0}")
let dev = gpu.soft().unwrap()
let tex = dev.create_texture(w, h, gpu.Format.Bc7, gpu.SAMPLE | gpu.COPY_DST | gpu.COPY_SRC, "atlas").unwrap()
dev.queue().write_texture(tex, blocks).unwrap()
print("read back the blocks: {dev.queue().read_texture(tex).unwrap() == blocks}")
```

```output
128 bytes for 512: a block of 16 bytes
PSNR above 40 dB: true
read back the blocks: true
```

## Encode

All take the texels as `Bytes` (rows from the top, no padding) and give the blocks (rows of `(w + 3) / 4` blocks from the top, `(w + 3) / 4 * ((h + 3) / 4)` blocks); a partial block at the edge repeats the last column and row. The encoders and the mip functions are `!async`: the work is cut by rows of blocks over the cores (`task.parallel_map_range`), so the bytes are the same for any `SIQ_THREADS`, on every target.

```
texc.bc7(rgba, w, h, quality) -> Bytes     quality 0 fast, 1 good, 2 best
texc.bc5(rg, w, h, quality) -> Bytes       rg: two bytes a texel, x then y (a tangent-space normal: rebuild z in the shader)
texc.bc1(rgba, w, h, quality) -> Bytes     a texel with alpha under 128 is transparent black (three-colour blocks), alpha is dropped otherwise; data shorter than w*h*4 and `levels` over the chain are panics
texc.mips(src, w, h, ch, levels) -> List[Bytes]            the box-filtered chain, level 0 first (`ch` bytes a texel; the rule of `generate_mips`: 2 by 2 mean, rounded)
texc.mips_bc7(rgba, w, h, levels, q) -> Bytes              the blocks of every level, level 0 first: what `write_image_mips` takes   (mips_bc5, mips_bc1 too)
texc.decode_bc7/bc5/bc1(blocks, w, h) -> Bytes             RGBA (w*h*4), two channels (w*h*2), RGBA   texc.decode_bc7_block(b, at) -> 16 texels   texc.psnr(a, b) -> Float
```

- **BC7**: quality 0 fits one line through the block's colours (mode 6: 7-bit endpoints and p-bits, 16 indices; alpha 255 stays exactly 255), by principal axis and one least-squares round. Quality 1 adds the two-subset modes 1, 3 and 7 on the two best partitions, 2 the three-subset modes 0 and 2 on eight and more rounds. Modes 4 and 5 (separate alpha, rotations) are decoded but not written.
- **BC5**: each channel a BC4 block (the 8-value and the 6-value-with-0-and-255 mode, the better), quality 1 refines the endpoints by least squares. **BC1**: principal axis, 565 endpoints, quality 1 rounds of least squares and the three-colour mode.
- Measured on a 24-thread machine, an 8192 by 1536 atlas (see `docs/performance.md`): BC7 quality 0 in 0.10 to 0.19 s, BC5 0.12 s, BC1 0.03 to 0.08 s; quality 1 0.3 to 2.6 s, quality 2 0.5 to 14 s (for a cache made offline). One thread: about 2.7 microseconds a block at quality 0.
- PSNR of the round trip (all four channels): smooth gradient 53 dB, soft noise 43 (46 at quality 2), flat shapes with hard edges 50 (64 at quality 1), sprites with alpha 52, normals in BC5 49. White noise in every channel is 15 to 19 dB: no 4:1 block format keeps it.

## On the device

`d.create_image(w, h, gpu.Format.Bc7)` and `create_image_mips`; `d.supports_format(f)` says whether the card can (`VK080` when it cannot: no `textureCompressionBC` or the format lacks sampling, linear filtering or copies; BC is on nearly every desktop card, phones have ETC2 and ASTC). `write_image(img, blocks)` takes exactly `level_bytes` (`gpu.level_bytes(f, w, h)`: `((w + 3) / 4) * ((h + 3) / 4)` blocks of `gpu.block_bytes(f)`, `VK053` otherwise); `write_image_mips(img, chain)` takes all the levels' blocks, level 0 first, down to 1 by 1 (each level at least one block), which `texc.mips_bc7` makes. `read_image` and `read_image_level` give the blocks, not texels. `write_image_async` and `write_image_levels_async` take blocks too (a level is cut by block rows, 4 rows of texels; `siq topic vulkan3`), and an array of a block format holds layers of blocks. An image never written is zero blocks (BC7 and BC5 decode to zeros, BC1 to opaque black). A compressed image is sampled, never a target (`VK085` for a pipeline target, `GPU085` on `gpu.soft` for TARGET, `generate_mips` and a copy to a buffer).

A BC5 sample is `(x, y, 0, 1)` (the rule of Vulkan); BC1 `(r, g, b, 1)` or alpha 0 for the transparent colour; the card filters the decoded texels (linear and mips as for `Rgba8`).

## The decoders and gpu.soft

`gpu.soft` decodes a block texture when it is written (the stored texels are what the decoder gives) and keeps the blocks for `read_texture`, so a shader samples the same texels on both devices. BC7 matches a card bit for bit on every mode and every partition (1,152 random blocks in `compiler/tests/vulkan`, run on a GTX 1050 Ti); BC1 and BC5 come out within 5 and 7 of 255 of a GTX 1050 Ti on random blocks (1 and 2 of Mesa's llvmpipe), where cards differ in the rounding of the interpolated colours (the decoder rounds). The partition tables of BC7 were read off a conforming decoder with probe blocks. A block of the reserved BC7 mode (first byte 0) is zeros; too few blocks decode as zeros; no decoder traps on any bytes (fuzzed).

## Errors

`VK080` the device cannot use the format, `VK085` a compressed format as a colour target, `VK053` the wrong number of bytes, `GPU085` on `gpu.soft`: a compressed texture as a TARGET, with `generate_mips`, or copied to a buffer; `GPU061` the wrong number of bytes.

## Shrinking an image

`cv.draw_image` reads one point of the source, which aliases above about 2x. `cv.draw_image_box(img, x, y, w, h, alpha)` (also on `gfx.Scene`) averages the covered area first (`img.box_down(w, h)`, exact integers, the same everywhere); `img.mips()` and `img.level_for(w, h)` keep a chain for a picture drawn small and often. `img.resize(nw, nh, filter)` makes any size (up or down) with `gfx.Filter.Nearest`, `Bilinear`, `Bicubic` (Catmull-Rom), `Lanczos` (3 lobes) or `Area` (the exact box average; as a shrink it is `box_down`): premultiplied channels, integer weights in 1/65536, the same bits on every target; the shrinking filters widen with the shrink, so nothing aliases. 4000 by 3000 to 160 by 160 takes about 35 ms with `Area` and 190 ms with `Lanczos`; the rounding rule is in the doc comment of `resize`.
- `texc.decode_bc1`, `decode_bc5` and `decode_bc7` trap, with a message, for texels of more than `math.MAX_SAMPLES` bytes; the encoders and `mips` refuse an image that does not have its bytes and a chain of more levels than `gpu.mip_count(w, h)` by their contracts.
