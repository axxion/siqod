# Topic: jpeg

`std.jpeg`: JPEG photographs decoded in Siqod (`use std.jpeg`; no library, no codec in the browser). `jpeg.decode(bytes)` gives the same `png.Image` as `png.decode` (8-bit RGBA, rows from the top), so a sprite, a texture or `png.encode` takes either; `jpeg.info(bytes)` and `jpeg.size(bytes)` read the headers only.

```siqod
use std.jpeg
use std.fs

fn load(path: Str) -> Res[png.Image, Str]!fs {
    let data = fs.read_bytes(path)?
    let i = jpeg.info(data)?
    if i.width * i.height > 16000000 {
        return err("{path}: {i.width}x{i.height} is more than I want to hold")
    }
    ok(jpeg.decode(data)?)
}

fn to_png(path: Str) -> Res[Bytes, Str]!fs {
    let img = load(path)?
    ok(png.encode(img)?)
}

fn all(files: List[Bytes]) -> Int!async {
    var good = 0
    for r in jpeg.decode_all(files) {
        if r.is_ok() {
            good += 1
        }
    }
    good
}
```

```siqod run
use std.jpeg

fn main() {
    print(jpeg.decode("not an image".to_bytes()).map(|i| i.width).show())
    print(jpeg.info(Bytes.of([255, 216, 255, 217])).show())
    print(jpeg.decode(Bytes.of([255, 216, 255, 201, 0, 2])).map(|i| i.width).show())
    print(jpeg.decode(Bytes.of([255, 216])).map(|i| i.width).show())
}
```

```output
err(Bad("not a JPEG: the data does not start with `FF D8`"))
err(Bad("no frame header"))
err(Unsupported("arithmetic coding"))
err(Truncated)
```

```
decode    jpeg.decode(data) -> Res[png.Image, jpeg.Err]   jpeg.decode_all(files) -> List[Res[png.Image, jpeg.Err]]   (on the task threads, in order)
info      jpeg.info(data) -> Res[jpeg.Info, jpeg.Err]   Info {width, height, components (1 or 3), progressive, subsampling}   jpeg.size(data) -> Res[(Int, Int), jpeg.Err]
orientation   jpeg.orientation(data) -> Res[Int, jpeg.Err]   the EXIF tag 0x0112, 1 to 8 (1 when there is none), read and never applied
subsampling   "gray"  "4:4:4"  "4:2:2" (half the width)  "4:2:0"  "4:4:0" (half the height)  "4:1:1"  "other"
err       Bad(why) (not a JPEG, a broken header or table)   Truncated (the data ends early)   Unsupported(why) (a valid kind that is not read)
```

- Types: `jpeg.Info { width: Int, height: Int, components: Int, progressive: Bool, subsampling: Str }` (`components` is 1 or 3 for a file `decode` reads; the decoded image has no such field). `png.Image { width: Int, height: Int, rgba: Buf[U8] }` is what `jpeg.decode` and `png.decode` give: `width * height * 4` bytes in rows from the top, red, green, blue, alpha (255, not premultiplied), pixel (x, y) at `(y * width + x) * 4`. A `U8` does not add as an `Int` and traps past 255: widen each one first (`img.rgba[i].to[Int]()`). `img.rgba.to_bytes()` is a `Bytes`, and a `Bytes` where a `Buf[U8]` is wanted is `b.to_buf()` (`siq topic bytes`).

```siqod
use std.jpeg

fn brightness(img: png.Image, x: Int, y: Int) -> Int {
    let at = (y * img.width + x) * 4
    img.rgba[at].to[Int]() + img.rgba[at + 1].to[Int]() + img.rgba[at + 2].to[Int]()
}
```

- Read: baseline and extended sequential (SOF0, SOF1) and progressive (SOF2) images of 8-bit samples, Huffman coding; gray, YCbCr and RGB (see below); sampling factors 1 to 4 whose ratios are whole numbers (4:4:4, 4:2:2, 4:2:0, 4:4:0, 4:1:1, a luma of 2 by 2 over chroma of 1 by 2, ...); interleaved and one-component scans; restart intervals; 8-bit and 16-bit quantization tables; JFIF, EXIF, ICC and comment segments (skipped).
- Refused as `Unsupported(why)`: arithmetic coding (SOF9 to SOF15, DAC), lossless (SOF3), hierarchical (SOF5 to SOF7, DHP), 12-bit samples, two or four components (CMYK and YCCK photographs from some scanners and Photoshop files), a height given by a DNL marker. `info` reads two and four components (`components`), `decode` refuses them.
- Colour: a JFIF file is YCbCr. Else an Adobe marker says it (transform 0 is RGB, 1 YCbCr); else the component numbers `R`, `G`, `B` mean RGB; else YCbCr. This is libjpeg's rule. Gray gives equal red, green and blue. Alpha is always 255.
- The pixels are exact, not near: the same bytes as libjpeg-turbo gives with its defaults, the algorithms of libjpeg 6b (the slow integer IDCT with 13 fraction bits, "fancy" triangle upsampling of chroma for a doubling of the width, the height or both, plain copies for other ratios, fixed-point YCbCr to RGB with 16 fraction bits, rounding as they do), and the same on the interpreter, natively (any thread count) and on wasm: only integers are used, no floats. A viewer that uses another IDCT or "nearest" upsampling differs by a few levels; this is what Pillow (libjpeg-turbo) shows. Nothing is applied from the file but the samples: not the EXIF orientation (`jpeg.orientation` reads it: 1 as stored, 2 mirrored left to right, 3 turned 180, 4 mirrored top to bottom, 5 transposed, 6 turn 90 clockwise to show it upright, 7 transversed, 8 turn 90 counterclockwise; a missing tag, a value outside 1 to 8 or a damaged EXIF segment gives 1, and only the first EXIF segment counts: a later one is never looked at, another APP1 such as XMP is skipped; every length is checked), not an ICC profile, not gamma.
- A corrupt file is an `Err`, never a trap, and nothing is made for a size the data cannot fill (a 30-byte file that claims 60,000 by 60,000 pixels, or 8,000 by 8,000 with a few bytes of data, is refused before any buffer). More than 64 megapixels (as `std.png`) or more than 256 scans is `Bad`. `info` has no pixel limit.
- A scan that ends early (a cut file, an early marker) is `Truncated`, and no part of the image is given. A baseline file that lacks only its end-of-image marker is read; a progressive file that lacks it is `Truncated`. Decoding of a bad Huffman code, a restart marker out of order, a table that was not defined, a run of zeros past the end of a block or a band (a run of 16 included) is `Bad`.
- Speed: natively about 25 million pixels a second for baseline 4:2:0 and 12 for progressive 4:4:4 (Windows x64, one thread; a 2000 by 1500 photograph takes 0.1 to 0.25 s), and the interpreter runs the tests of small files in a fraction of a second. For a game decode at load on a task (`jpeg.decode_all` or `std.task`), not in a frame.
- Memory: baseline decoding holds the samples of every component (one byte each, whole blocks), then a plane per component as large as the image, then the RGBA (4 bytes a pixel); progressive adds two bytes per coefficient.
- Not done: an encoder (a small one for tests lives in `compiler/tests/jpeg_enc/src/enc.sq`), decoding at a reduced size (`1/2`, `1/4`, `1/8`), the smoothing of a progressive file that is not complete, cropping, arithmetic coding, 12 bits, CMYK.
- Tested against Pillow (libjpeg-turbo) on 39 files made by Pillow and by a small encoder with the sampling Pillow does not write (`compiler/tests/jpeg`, `tools/make_fixtures.py`): every pixel the same, for baseline, progressive (with refinement scans), optimized tables, restarts, 4:4:4 to 4:1:1, non-interleaved scans, sizes from 1 by 1 to 48 by 32 that are not multiples of the block; also cut and changed files (no trap), and the fuzz block `jpeg` in `examples/fuzz/parsers.sq` (2 million inputs on native code).
- Also tested with files this repository makes itself (`compiler/tests/jpeg_enc`; no JPEG from outside was used there): a test-only encoder writes baseline and progressive files (spectral selection, successive approximation, restart intervals, gray, 4:4:4, 4:2:2, 4:4:0, 4:1:1, 4:2:0) from known pixels, and the pixels are within 1 of an independent float DCT in a gray sample and within 2 in a colour sample (libjpeg's integer IDCT and fixed-point colour are not the float ones; flat chroma where the upsampling is not the float's), the baseline and the progressive file of the same coefficients give the same bytes, a cut at every byte and a seeded fuzz loop never trap.
- Speed (1024 by 768, Windows x64, one thread, files of that encoder, which are about twice as large as a photograph's): gray baseline 43 to 45, 4:4:4 baseline 15, 4:2:0 baseline 22, 4:4:4 progressive 12 to 14, 4:2:0 progressive 15 to 16 million pixels a second (`docs/performance.md`).
- More: `siq topic testing` for fuzz blocks, `siq topic sprite` and `siq topic surf` for the pictures a game makes, `siq topic tasks` for threads.
