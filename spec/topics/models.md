# Topic: models (`std.mmap`, `std.safetensors`, `std.gguf`)

Load model weights safely and fast: map the file (no copy), check the whole header against the file before any tensor is given out, read tensors in place. `use std.mmap`, `use std.safetensors`, `use std.gguf`; a function that reads a map says `!fs`.

```siqod run
use std.safetensors
let w=safetensors.Entry{name:"w",dtype:safetensors.Dtype.F16,shape:[2,2],data:Bytes.of([0,60,0,64,0,66,0,68])}
let file=safetensors.write([w],[("format","pt")]).unwrap()
let m=safetensors.from_bytes(file).unwrap()
let t=m.tensor("w").unwrap()
print("{t.dtype.name()} {t.shape} {t.count()} {t.byte_len()}")
print(t.float(3).unwrap())
print(m.metadata("format").unwrap())
match safetensors.from_bytes(file.slice(0,file.len()-2)){
ok(_)=>print("read")
err(e)=>print(e.text())
}
```

```output
F16 [2, 2] 4 8
4.0
pt
the tensors end at 8 but the data is 6 bytes: the file is cut
```

## `std.mmap`: a file read in place

```
let m = mmap.map(path)?                // Res[Mapped, fs.Err] !fs; with m = mmap.map(p)? { ... } closes it
m.len()  m.u8(i)  m.u16_le(i)  m.u32_le(i)  m.i64_le(i)  m.f32_le(i)  m.f64_le(i)    // Opt: none out of range, never a trap
m.bytes(lo, hi) -> Opt[Bytes] (a copy)   m.region(off, n) -> Opt[Region]   m.all()   m.close()
mmap.from_bytes(b)                     // the same type over bytes in memory (no copy): parsers and tests take either
mmap.read_copy(path)?                  // the file read whole: the same type, safe against a file that changes
```

- `Region` is a part of a map with the same reads, relative to itself and checked against its own size: the tensors of a model are regions, never copies. Copies of a `Mapped` and its regions are the same map.
- Windows: `CreateFileMapping` and `MapViewOfFile` (read-only; the file is opened with every share mode), Linux and macOS: `mmap(PROT_READ, MAP_PRIVATE)`. `map` opens a handle of its own and closes it: `fs` reads of the file do not touch the map. The pages are read when touched. A `Mapped` of an empty file is empty.
- No destructor runs when the last copy goes: `close()` it (or `with`); an unclosed map lives until the program ends. After `close` every read is `none` (also for the copies, regions and a `Mapped` over bytes); close when no task is reading.
- The interpreter and `fs.memory()` have no system file to map: the file is read into memory (at most `mmap.COPY_LIMIT`, 256 MiB, else `Other(path, "file too big ...")`); `is_os_map()` tells. Android, iOS and RISC-V Linux do the same for now. WebAssembly has no files: `map` answers `Other(path, "not supported here ...")`, kind `Unsupported`; the parsers over `Bytes` build there and for `x86_64-none`.
- A Linux program that uses this module is a dynamic executable (it binds `open`, `mmap`); other programs stay static.
- **A file that changes while mapped** is yours to prevent (measured, not promised). Windows: another handle's write shows, a truncate is refused (`system error 1224`), a delete waits for the unmap. Linux: the write shows, and a read past the end of a file another process cut short is a fault (SIGBUS) that ends the program like any wild access: `error: invalid memory access`, status 101, never wrong data nor a hang. macOS (arm64): another handle's write did not show in the private map. **Map a trusted private model file; for a file others may change or cut (shared, downloaded, untrusted) use `mmap.read_copy(path)`**: the same reads over a copy (`is_os_map()` is false, the whole file in memory, no `COPY_LIMIT`). Replace a model by writing a new file and renaming it over (`fs.write_atomic`): a map keeps the old file.

## `std.safetensors`

```
let model = safetensors.open(path)?          // map + parse_header; from_mapped(m), from_bytes(b) too; Res[Model, safetensors.Err]
model.names()  model.tensor(name) -> Opt[View]  model.header.tensors (Info: name dtype shape start end)  model.metadata(key)
v.count()  v.byte_len()  v.shape  v.dtype  v.float(i) -> Opt[Float]  v.f32(i)  v.int(i) -> Opt[Int]  v.bits(i)  v.region()  v.to_bytes()
safetensors.write(entries, meta) -> Res[Bytes, Err]       safetensors.parse_header(first_bytes, file_len)   // pure, no !fs
```

Dtypes: `BOOL U8 I8 F8_E5M2 F8_E4M3 I16 U16 F16 BF16 I32 U32 F32 F64 I64 U64` (floats decode exactly through `std.fp`; `float` is for floats, `int` for the others, a `U64` of 2^63 or more reads negative). F4, F6 and F8_E8M0 are `UnknownDtype`.

A file is refused (`Err`, `e.text()`) unless: the length word is at most `HEADER_MAX` (100,000,000) and fits the file; byte 8 is `{`; the header is UTF-8 and JSON of at most 3 levels with no list over 64 items; names are distinct (also `__metadata__` and each tensor's members); every tensor has exactly `dtype`, `shape` (at most 64 whole numbers from 0) and `data_offsets`; the dtype is known; elements and bytes stay below 2^62; the tensors, in order of their bytes, start at 0 with no gap and no overlap, each of shape times element size bytes; the last one ends where the file ends (`Trailing`, `Truncated`); `__metadata__` is an object of text. Unknown members of a tensor are refused (the reference ignores them). The writer makes the canonical file: tensors by dtype in the order above, largest first, then by name; compact JSON, `__metadata__` first with its keys in byte order; spaces to a multiple of 8.

## `std.gguf`

```
let g = gguf.open(path)?             // map + header check (reads the first 64 KiB, then doubles); from_mapped, from_bytes; gguf.parse(prefix, file_len) is pure
g.header: version meta[(key, Val)] tensors[Tensor: name dims ggml offset nbytes count] alignment data_start data_len   h.get(key) h.find(name)
g.values(t, from, count) -> Res[Buf[F32], Err] !fs      g.region(t) -> Opt[Region]      t.kind() -> TypeInfo{code name block bytes}
gguf.dequantize(ggml, bytes, n)   gguf.dequant_block(...)   gguf.type_info(code)   gguf.can_dequantize(code)
```

Versions 2 and 3 (little endian). `Val` is `U8 I8 U16 I16 U32 I32 F32 Bool Str Arr(type, items) U64 I64 F64` (`as_int`, `as_float`, `as_str`, `as_items`). Limits: 1,048,576 tensors and as many pairs, 8 Mi array elements in all, arrays 4 deep, tensor names 64 bytes, 1 to 4 dimensions, `general.alignment` a power of two to 2^20, a header under 256 MiB; keys and tensor names distinct, texts UTF-8; offsets multiples of the alignment inside the data and no two tensors overlapping (gaps are allowed). A file with no tensor bytes may end where its keys do.

Layouts known (elements per block, bytes per block): F32 F16 BF16 F64 I8 I16 I32 I64 (1; 4 2 2 8 1 2 4 8), Q4_0 32/18, Q4_1 32/20, Q5_0 32/22, Q5_1 32/24, Q8_0 32/34, Q8_1 32/36, Q2_K 256/84, Q3_K 256/110, Q4_K 256/144, Q5_K 256/176, Q6_K 256/210, Q8_K 256/292, IQ2_XXS 66, IQ2_XS 74, IQ3_XXS 98, IQ1_S 50, IQ4_NL 32/18, IQ3_S 110, IQ2_S 82, IQ4_XS 136, IQ1_M 56, TQ1_0 54, TQ2_0 66, MXFP4 32/17. A tensor of another type code refuses the file (`UnknownType`: its size is unknown).

Dequantised (`values`): F32, F16, BF16 (exact), F64 and the integers (nearest `F32`), Q8_0, Q4_0, Q4_1, Q5_0, Q5_1 and Q2_K..Q8_K (codes 10-15 unverified; NaN and inf as C `float`) as ggml's `dequantize_row_*`: the scale `d` (and `m`) is an exact `F16`; Q8_0 `q * d`; Q4_0 `((qs[j] & 15) - 8) * d` for element `j` and `(qs[j] >> 4) - 8` for `j + 16`; Q4_1 `(nibble * d) + m`, the product rounded to `F32` before the sum (no fused multiply-add: ggml built with FMA contraction can differ in the last bit); Q5_x adds the bit `j` (`j + 16`) of the word `qh` as bit 4. Any other layout is `Unsupported(name, code)`. `dims[0]` varies fastest; `from` and `count` may be any range inside the tensor (only the blocks touched are read).

## Real files

Read once, outside the repository, from three small files of tools (llama.cpp's `stories260K` and `stories15M-q4_0`, a Hugging Face `tiny-random` Llama; SHA-256 prefixes 047bf464, 6151b192, 49c20f32): none was refused. Through `mmap.map` and through `fs.read_bytes` the headers are equal; GGUF tensor sizes by layout, padded to the alignment, add up to the data section exactly; the safetensors offsets run contiguously to the last byte; every element of every F32, Q4_0 and Q8_0 tensor (24,407,712 in the Q4_0 file) equals an independent Python `struct` decoder bit for bit; the safetensors file rewritten by `write` is byte-identical. Map, parse and dequantise the whole Q4_0 model (57 tensors, 24.4 M elements): 15 ms and 125 ms natively on Windows, peak 79 MiB.

## Checked against

An independent oracle of the Python 3 standard library (`compiler/tests/models/gen/make_models.py`, no Siqod code and no download) writes the test files and prints what a reader must say; the tests compare the tensor lists, the first 1,000 values of each tensor (a hash and the first six bits), the hash of the canonical file and the verdict on 80 hostile files, in the interpreter and natively. Not checked: files from real tools (no download), `numpy` or `gguf-py`.
