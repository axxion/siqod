# Topic: plane

`std.plane`: typed image planes, and `std.atlas`: a rectangle packer and atlases with named regions (the pictures of `siq topic art` and the files of `siq topic asset` are made of them). A `plane.Plane[T]` is `w` by `h` pixels of `n` interleaved channels of one number type `T`: `U8`, `U16` or `F32` (the types of `trait PlaneSample`), rows from the top, in one `Buf[T]`. Only `+ - * /`, `floor` and integers: the same bytes on every target and for any number of threads.

```siqod run
var p: plane.Plane[U8] = plane.Plane.new(6, 4, 4)
p.fill_rect(1, 1, 3, 2, 200.to[U8]())
p.setf(0, 0, 3, 127.6)
let v = p.view(1, 1, 3, 2)
print("{p.w}x{p.h}x{p.n}, pixel 2,2 red {p.at(2, 2, 0)}, view red {v.at(0, 0, 0)}, alpha {p.at(0, 0, 3)}")
let c = p.crop(0, 0, 4, 3)
print("crop {c.w}x{c.h} compact {c.is_compact()}, view compact {v.is_compact()}")
print("bounds of red {p.bounds_of(0).unwrap()}")
let f = p.flip_x()
print("flipped: {f.at(4, 2, 0)} {f.at(5, 0, 3)}")
let h: plane.Plane[F32] = plane.filled(2, 2, 1, 0.5.to[F32]())
print("bilinear {h.bilinear(1.0, 1.0, 0)} nearest {h.nearest(1.9, 0.1, 0)}")
let names = ["a", "b", "c"]
var items: List[plane.Plane[U8]] = []
for i in 0..3 {
    items.push(plane.filled(4 + i, 5, 1, (50 * i + 50).to[U8]()))
}
let built = atlas.build(names, items, atlas.Opts.new().with_extrude(1)).unwrap()
let r = built.atlas.region("b").unwrap()
print("atlas {built.atlas.w}x{built.atlas.h}, b at {r.x},{r.y} {r.w}x{r.h}, pixel {built.plane.at(r.x, r.y, 0)}")
print("{built.atlas.to_text()}")
```

```output
6x4x4, pixel 2,2 red 200, view red 200, alpha 128
crop 4x3 compact true, view compact false
bounds of red (1, 1, 3, 2)
flipped: 200 128
bilinear 0.5 nearest 0.5
atlas 15x14, b at 9,1 5x5, pixel 100
15 14
a 1 8 4 5
b 9 1 5 5
c 1 1 6 5
```

```
make      plane.Plane.new(w, h, n) (zeros; the type is the annotation: var p: plane.Plane[U16] = ...)   plane.filled(w, h, n, v)   plane.from_buf(w, h, n, buf) -> Res
          plane.from_bytes(w, h, n, bytes, like) -> Res (like: any value of the type: 0.to[U16]())   p.to_bytes() (row by row, little-endian, F32 as bits)   p.crc()
read      p.get(x, y, c) -> T   p.at(x, y, c) -> Int   p.getf(x, y, c) -> Float   p.get_or(x, y, c, d)   p.get_clamped(x, y, c)   p.contains(x, y)   p.len()   p.kind() (1 U8, 2 U16, 3 F32)
write     p.set(x, y, c, v: T)   p.seti(x, y, c, int) (wraps)   p.setf(x, y, c, float) (rounds, saturates; NaN is 0)   outside the plane or a bad channel traps
fields    w h n   stride (elements per row start)   off (index of the first)   px: Buf[T]   index(x, y, c) = off + y * stride + x * n + c   is_compact()
fill      p.fill(v)   p.fill_rect(x, y, w, h, v) (cut to the plane)   p.blit(src, sx, sy, w, h, dx, dy) (cut to both; same channels)   p.paste(src, dx, dy)
shape     p.view(x, y, w, h) (shares the storage; traps outside)   p.crop(x, y, w, h) (a compact copy)   p.compact()   p.bounds_of(c) -> Opt[(x, y, w, h)] (where channel c is not zero)
turn      p.flip_x()   p.flip_y()   p.transpose()
sample    p.nearest(x, y, c) -> T   p.bilinear(x, y, c) -> Float   (pixel i centred at i + 0.5; the edge pixel outside)   p.scaled(nw, nh, smooth: Bool)
map       p.map(|v| v) -> Plane[T]   p.par_map(|v| v) !async (bands of plane.BAND_ROWS = 16 rows, put together in order: the same bytes as map for any thread count)   plane.bands(h, rows) -> [(y0, y1)]
compare   p.same(q) (size, channels, samples; strides do not matter)
png       p.to_png() -> Res[Bytes, png.Err] (U8: 1 channel gray, 2 red and green, 3 RGB, 4 RGBA)   plane.from_png(bytes, n) -> Res[Plane[U8], png.Err]   p.to_image()  plane.from_image(img, n)
packer    atlas.pack(sizes: [(w, h)], opts) -> Res[atlas.Layout, atlas.Err]   layout.w layout.h layout.placed[i] = {index, x, y, w, h}
options   atlas.Opts.new() (max 4096 x 4096, no padding)  .with_max(w, h)  .with_pad(n) (empty pixels between)  .with_extrude(n) (edge pixels repeated around each)  .with_pow2(true)
atlas     atlas.build(names, planes, opts) -> Res[atlas.Built { atlas, plane }, atlas.Err]   atlas.Atlas.new(layout, names)   a.region(name) -> Opt[Region {name, x, y, w, h}]   a.at(i)   a.len()   a.uv(name) -> (u0, v0, u1, v1)
text      a.to_text()   atlas.Atlas.parse(text) -> Res   (one line W H, then name x y w h)
errors    atlas.Err: TooBig(i) (rectangle i is empty, too large or past the maximum)   Full   Bad(text)
```

- A **view** is a plane over the same `Buf`: reading costs nothing, and the first change to either copies the buffer (as every `Buf` does), so a view is for reading and a `crop` is for keeping. `stride` and `off` say where its rows are; `is_compact()` is true for planes made by `new`, `crop`, `map` and the loaders, whose `px` is exactly `w * h * n` samples.
- The **packer** is MaxRects with best short side fit. Every tie is broken the same way (the larger side first, then the lower index; the free rectangle with the least waste on the short side, then the long side, then the topmost, then the leftmost), so the layout is the same on every target. Rectangles do not rotate. It tries bins of powers of two from the smallest that holds the total area and gives the bounding box of what was placed (rounded up to powers of two with `with_pow2`). `placed[i]` is the pixel rectangle itself: padding and extrusion lie outside it, and `extrude` pixels around each are filled with its edge pixels by `build`.
- `F32` planes keep every bit pattern (`to_bytes` and `from_bytes` use the bits; `same` compares bits).

| Wrong | Right |
|---|---|
| `let p = plane.Plane.new(4, 4, 1)` (no type) | `var p: plane.Plane[U8] = plane.Plane.new(4, 4, 1)` |
| `p.at(x, y)` | `p.at(x, y, channel)`, also for one-channel planes and `U16` depth |
| `p.get(x, y, 0) == 7` | `p.get(x, y, 0) == 7.to[U8]()` or `p.at(x, y, 0) == 7` |
| `p.set(x, y, 0, 300)` | `p.seti(x, y, 0, 300)` (wraps) or `p.setf(x, y, 0, 300.0)` (saturates) |
| `plane.Plane.filled(w, h, n, v)` | `plane.filled(w, h, n, v)` |
| `p.view(...)` then changing it to change `p` | a view is a copy once changed: `p.blit(...)` into `p` |
| `atlas.pack(sizes)` | `atlas.pack(sizes, atlas.Opts.new())` |

- A plane of more than `math.MAX_SAMPLES` samples traps with a message; `plane.bands` makes at most `plane.MAX_BANDS` (2^24) bands and traps for more.
