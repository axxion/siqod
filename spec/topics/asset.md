# Topic: asset

`std.asset`: the `.sqa` container of baked art. It holds typed planes (`siq topic plane`: `U8`, `U16` or `F32`, each filtered and zlib-compressed when smaller), the frame table of sprites (object, clip, direction, frame, pivot, the planes of each, anchors for attachments), named text metadata and a SHA-256 of the whole file. The same bytes on every target. The reader checks everything: damaged or invented input is an `err`, never a trap. The index sits before the data, so a region of a big file loads without reading the rest.

```siqod run
var albedo: plane.Plane[U8] = plane.Plane.new(16, 16, 4)
var depth: plane.Plane[U16] = plane.Plane.new(16, 16, 1)
for y in 0..16 {
    for x in 0..16 {
        albedo.seti(x, y, 0, 40 + x * 6)
        albedo.seti(x, y, 1, 90 + y * 4)
        albedo.seti(x, y, 3, 255)
        depth.seti(x, y, 0, 32768 + x * 20 + y * 8)
    }
}
var w = asset.Writer.new()
let a = w.add("hut/albedo", albedo)
let d = w.add("hut/depth", depth)
w.add_frame(asset.Frame { object: 7, clip: 0, dir: 3, frame: 0, pivot_x: 8.0, pivot_y: 14.5, planes: [a, -1, d], anchors: [asset.Anchor { name: "door", x: 8.0, y: 12.0 }] })
w.set_meta("pitch", "50")
let bytes = w.write(asset.Opts.new()).unwrap()
print("{bytes.len()} bytes, raw {w.write(asset.Opts.raw()).unwrap().len()}")
let c = asset.load(bytes).unwrap()
let back = c.plane_u8(c.find("hut/albedo").unwrap()).unwrap()
print("{back.same(albedo)} {c.plane_u16(1).unwrap().at(3, 4, 0)} {c.meta("pitch").unwrap()}")
let f = c.region(7, 1)[0]
print("object {f.object} dir {f.dir} pivot {f.pivot_x},{f.pivot_y} planes {f.planes} anchor {f.anchors[0].name}")
print("{c.hash_hex().byte_slice(0, 16)}")
let head = asset.parse_head(bytes.slice(0, 64)).unwrap()
let r = head.index_range()
let index = asset.parse_index(head, bytes.slice(r.0, r.1)).unwrap()
let e = index.entry_range(1)
print("plane 1 at {e.0} for {e.1} bytes: {index.plane_u16(1, bytes.slice(e.0, e.0 + e.1)).unwrap().at(15, 15, 0)}")
var damaged = bytes.to_buf()
damaged[100] = (damaged[100].to[Int]() ^ 1).to[U8]()
match asset.load(damaged.to_bytes()) {
    ok(_) => print("accepted")
    err(e) => print("refused: {e}")
}
```

```output
304 bytes, raw 1790
true 32860 50
object 7 dir 3 pivot 8.0,14.5 planes [0, -1, 1] anchor door
e962d2be32e5fcdb
plane 1 at 286 for 18 bytes: 33188
refused: Checksum("index")
```

```
write     var w = asset.Writer.new()   w.add(name, plane) -> index (any Plane[U8], [U16], [F32]; names differ)   w.add_frame(asset.Frame{..})   w.set_meta(key, value)   w.write(opts) -> Res[Bytes, asset.Err]   asset_fs.write(path, w, opts) !fs
options   asset.Opts.new() (zlib where smaller, best filter, SHA-256)   .raw() (no zlib, no filter, no hash)   .with_compress(b)  .with_filter(-1 best | 0 none | 1 sub | 2 up | 3 paeth)  .with_hash(b)
frame     asset.Frame { object, clip, dir, frame, pivot_x, pivot_y (pixels; stored in 1/256), planes: [index or -1 per role], anchors: [asset.Anchor { name, x, y }] }   roles: asset.ALBEDO NORMAL DEPTH AO SKY EMISSIVE ID COVERAGE = 0..7
read      asset.load(bytes) -> Res[Asset, asset.Err] (every checksum)   asset.open(bytes) (header and index only; each plane is checked when read)   asset_fs.read(path) !fs   c.verify()
planes    c.plane_count()   c.find(name) -> Res[Int, _]   c.plane_u8(i) / plane_u16(i) / plane_f32(i) -> Res[Plane[T], _] (Type error for the wrong one)   c.load_u8(ids) / load_u16(ids) !async (on all cores)   c.raw(i) -> Res[Bytes, _] (the samples as Plane.to_bytes gives them)   c.index.entries[i] {name kind pack filter w h n off stored raw crc}
frames    c.frames()   c.region(first_object, count) -> [Frame] (objects first..first+count-1)   c.index.planes_of(frames) -> [indices]
meta      c.meta(key) -> Opt[Str]   c.meta_keys()   c.hash_hex() (64 hex digits, "" when not hashed)
stream    asset.parse_head(first 64 bytes) -> Res[Head]   head.index_range() -> (from, to)   asset.parse_index(head, bytes of the index) -> Res[Index]   index.entry_range(i) -> (offset, length)   index.plane_u8(i, bytes of that plane)
errors    asset.Err: Bad(text)  Truncated  Checksum(which)  Unsupported(text)  Type(text)  Missing(text)  Io(text)
```

## The layout (version 1.0)

All numbers are little-endian; `u16` and `u32` are unsigned, `i32` signed. A file is a 64-byte **header**, the **index** (`index_len` bytes), then the **plane data** (each plane's stored bytes, one after the other, at the offsets the index gives). 

```
header (64 bytes)
  0   4  magic "SQAS"
  4   2  major (1)           a reader refuses a major it does not know
  6   2  minor (0)           a newer minor adds only what an older reader may skip
  8   4  flags               bit 0: the file carries a SHA-256. Bits 16..31 are "required": a reader refuses a file with one it does not know; the other bits are ignored
  12  4  header_len (64)     the index starts here (a later version may write a longer header)
  16  4  index_len
  20  4  index_crc           CRC-32 (the zlib one) of the index
  24  8  total_len           the whole file (the upper four bytes are 0)
  32  32 sha256              of the whole file with these 32 bytes taken as zeros; zeros and flag bit 0 clear: none
index: sections until index_len, each  u32 kind, u32 len, len bytes; kinds the reader does not know are skipped
  kind 1 planes:  u32 count, then count records
    record: u16 rec_len (this record's own length, at least 36: bytes after the name that a later version adds are skipped)
            u8 type (1 U8, 2 U16, 3 F32)   u8 pack (0 raw, 1 zlib)   u8 filter (0 none, 1 sub, 2 up, 3 paeth)   u8 reserved
            u32 w   u32 h   u32 n (channels, 1 to 64)   u32 offset (from the start of the file)   u32 stored_len   u32 raw_len (w * h * n * the sample's bytes)
            u32 crc (CRC-32 of the stored bytes)   u16 name_len   name (UTF-8)
  kind 2 frames:  u32 count, then count records
    record: u16 rec_len (at least 24)   u32 object   u16 clip   u16 dir   u16 frame   u16 flags (0)   i32 pivot_x   i32 pivot_y (1/256 pixel)
            u8 nplanes   u8 nanchors   nplanes x u32 plane index (4294967295: none)   nanchors x (u16 name_len, name, i32 x, i32 y)  (1/256 pixel)
  kind 3 metadata: u32 count, then count x (u16 key_len, key, u32 value_len, value), keys ascending (UTF-8)
```

- **Planes.** The raw bytes of a plane are its samples row by row, channels interleaved, each sample little-endian in its size (`F32` as its IEEE bits). A **filter** turns each sample into its difference (modulo 2^bits) from a prediction made of the sample to the left in the same channel (`a`), the one above (`b`) and the one above left (`c`), 0 outside the plane: `sub` predicts `a`, `up` `b`, `paeth` the one of `a`, `b`, `c` nearest to `a + b - c` (ties `a`, then `b`; PNG's rule). The writer picks the filter (`-1`) by the sum of the residuals read as signed numbers over the first rows (at least 2, about 16,384 samples), the lowest number winning, ties the lower code. Then, if zlib makes the bytes smaller, `pack` is 1 and the stored bytes are the zlib stream (RFC 1950), else they are the filtered bytes. Planes are stored in the order they were added.
- **Checks.** `parse_head` checks the magic, version, flags and lengths. `parse_index` checks the CRC-32 and every record: offsets and lengths inside the file and after the index, `raw_len = w * h * n * size`, `w` and `h` at most 2^24, a raw plane's stored length equal to its length, a zlib plane's length at most 1100 times its stored length plus 4096, frame planes that exist, UTF-8 names. A plane's CRC-32 is checked when it is read; `load` and `verify` check them all and the SHA-256 (about 80 MB/s). Version and flags are covered only by the SHA-256: a damaged flag can turn it off, the CRC-32s still hold.
- **Versions.** Every 1.x reader reads every 1.x file: new sections, longer records and new optional flags are skipped, and a new `type`, `pack` or `filter` leaves one plane `Unsupported`. What a reader must understand is a new major or a required flag.
- **Streaming.** Read 64 bytes, `parse_head`, read `index_range()`, `parse_index`; then each plane is `entry_range(i)` bytes of the file (a `Range` request, `seek` and read) given to `index.plane_u8(i, bytes)`. A region is `index.frames_in(first, count)` and `index.planes_of(frames)`. Small sets: `asset.load(comptime embed("s.sqa"))`; `std.web.fetch` has no binary body yet.
- **Speed** (300 objects x 8 directions of 32 x 32 planes): `open` 1 to 2 ms; the 2,400 albedo planes 27 to 37 ms raw, 130 to 250 ms zlib (49 ms on 8 cores, `load_u8`); `load` 60 to 260 ms (`docs/performance.md`).

| Wrong | Right |
|---|---|
| `asset.load(bytes)` for a region of a big file | `asset.open(bytes)`, or the streaming calls: `load` checks every plane and the SHA-256 |
| `c.plane_u8(i)` of a depth plane | `c.plane_u16(i)`: the type is checked (`Type`) |
| `w.add` twice with one name, or `planes: [5]` before `add` gave 5 | `write` refuses both: use the index `add` returns |
