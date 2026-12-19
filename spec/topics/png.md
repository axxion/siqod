# Topic: png

`std.png`: PNG files in Siqod. `png.decode(data) -> Res[png.Image, png.Err]` reads every colour type and bit depth, interlaced or not, into 8-bit RGBA (gamma and profiles are not applied); `png.encode(img) -> Res[Bytes, png.Err]` writes RGBA, `png.encode_as(img, kind)` gray, RGB or palette (`png.Kind.Gray Rgb Rgba Palette`); `png.decode_all(files)` decodes on the task threads. `jpeg.decode` gives the same `png.Image` (`siq topic jpeg`); a picture to draw with is `gfx.Image.from_rgba(w, h, img.rgba)` (`siq topic gfx`).

- `png.Image { width: Int, height: Int, rgba: Buf[U8] }`: `width * height * 4` bytes in rows from the top, red, green, blue, alpha (255 is opaque; not premultiplied), pixel (x, y) at `(y * width + x) * 4`. `png.Image.new(w, h)` is transparent black; `img.at(x, y) -> (r, g, b, a)` as `Int`s; `img.put(x, y, r, g, b, a)` (each taken modulo 256) on a `var`. A `U8` does not add as an `Int` and traps past 255: `img.rgba[i].to[Int]()` first. `img.rgba.to_bytes()` is a `Bytes`; the other way, `b.to_buf()` (`siq topic bytes`).
- `png.Err`: `Bad(why)` (not a PNG or a broken one), `Truncated`, `Checksum(chunk)`; `e.text()` is one line. A file over 67,108,864 pixels is `Bad`, as is an `encode` of an image whose `rgba` is not `width * height * 4` bytes. Both functions return `Err`, never trap on data.

```siqod run
use std.png

fn main() {
    var img = png.Image.new(2, 1)
    img.put(0, 0, 255, 128, 0, 255)
    print(img.at(0, 0))
    print(img.rgba[1].to[Int]() + img.rgba[2].to[Int]())
    match png.encode(img) {
        ok(data) => print(png.decode(data).unwrap().at(0, 0))
        err(e) => print(e.text())
    }
    print(png.decode(Bytes.of([1, 2, 3])).map(|i| i.width).show())
}
```

```output
(255, 128, 0, 255)
128
(255, 128, 0, 255)
err(Truncated)
```
- **Limits.** `math.MAX_SAMPLES` (2^30) is the most samples (bytes of a picture or texture, floats of a plane) one raster that a program builds holds: `png.Image.new`, `plane.Plane.new`, `sprite.Frame.new` and `texc.decode_bc1/5/7` trap with a message naming the call, the size and the limit for more, or for a negative size (never `integer overflow` or `out of memory`). `gpu.level_bytes` traps past 2^40 bytes and `gpu.workgroup` past `gpu.MAX_WORKGROUP` (65536) cells. A decoder is stricter and answers `err`: a header over 67,108,864 pixels is refused before anything is allocated.
