# Topic: building bytes and reading numbers from them (`std.bytebuf`)

`Bytes` is immutable and `Buf[U8]` has a fixed size, and a `List[Int]` takes eight bytes for one: to build a file, a packet or a compressed stream use `bytebuf.new()`, a growable builder with one byte a byte.

```siqod run
use std.bytebuf
fn main(){
var b=bytebuf.new()
b.put_u16_be(0xCAFE)
b.put_u32_le(7)
b.push(255)
b.put_text("hi")
let out=b.finish()
print(out.len())
print(out.u16_be(0).unwrap_or(-1))
print(out.u32_le(2).unwrap_or(-1))
print(out.u32_le(6).unwrap_or(-1))
print(out.i64_be(2).unwrap_or(-1))
}
```

```output
9
51966
7
-1
-1
```

- `bytebuf.new() -> Builder`; a value changed in place (`var b`, methods take `mut self`). `b.push(n)` (modulo 256, as `Bytes.of`), `put_u16_be`, `put_u16_le`, `put_u32_be`, `put_u32_le`, `put_i64_be`, `put_i64_le` (the low 16, 32 or all 64 bits of an `Int`; a negative number is two's complement), `put_be(v, n)` and `put_le(v, n)` for `n` of 1 to 8 bytes (another `n` is a contract failure), `put_bytes(b)`, `put_text(s)`, `len()`, `is_empty()`, and `finish() -> Bytes` (the builder is unchanged: it can go on).
- Cost: `push` is O(1) and amortized (chunks of a `Buf[U8]`, each twice the last up to 64 KiB, handed over as `Bytes` without a copy); 16 MiB of pushes peaked at 36 MB of memory (the output once while building, and once more while `finish` joins the chunks). `put_bytes` of 256 bytes or more keeps `b` itself (no copy). Do not collect output in a `List[Int]` (8 bytes a byte) or join `Bytes` with `+` in a loop (a copy each time).
- Reading: `b.u16_be(i)`, `u16_le`, `u32_be`, `u32_le`, `i64_be`, `i64_le` on `Bytes` and on `Buf[U8]` return `Opt[Int]` (`none` when the bytes are not all there; no trap); `u16` and `u32` are not negative, `i64` is the signed 64-bit number. `byte_at(i)` is one byte (a trap out of range); `b.get(i) -> Opt[Int]` is the same with `none` out of range, `!noalloc !nopanic` like `xs.get(i)` of a `Buf`, and `if i >= 0 and i < b.len() { b[i] }` is proved in such code (`siq topic bounds`). A `Buf[U8]` also writes in place: `buf.put_u16_be(i, v)`, `put_u16_le`, `put_u32_be`, `put_u32_le`, `put_i64_be`, `put_i64_le` return `false` and change nothing when they do not fit.
- `Buf.from_bytes(b)` (= `b.to_buf()`, no copy until the buffer is changed); `buf.to_bytes()` gives `Bytes` back (a `Buf[U8]` without a copy; any other element type as its little-endian image: a `Buf[Float]` of 8 bytes an element, a `Buf[F32]` of 4). `Bytes.of(list)` takes `List[Int]`; build a large result with the builder instead.
- Bytes of text: `s.to_bytes()`, `b.text()` (`Opt[Str]`, `none` when not UTF-8).

## Limits of size

- A `List`, `Buf`, `Deque`, `Heap` or `SlotMap` made for 2^40 elements or more, and a `Str` or `Bytes` of 2^40 bytes or more (`repeat`, `pad_left`, `join_all`, `+`), is `out of memory`: the same first line and status 101 on the interpreter, native code and wasm, whatever the machine has. The count is checked before it is multiplied by the element size, so no size wraps and none reaches the allocator small.
- The same holds for what is built from a count in the library, said before any loop or work: `xs * n` (`List.times`: an empty list or `n <= 0` is `[]` at once), a `bigint.Big` of 2^40 bits or more (`shl`, `pow`, `*`), and a `decimal.Dec` of a scale of 2^40 or more (`pi`, `e`, `round`, `div`, `sqrt`, `from_int`, `pow`, `*`, `rational` `to_decimal`). A count below the limit that asks for more than the machine has ends as any large request does.
- Below 2^40 the machine decides, with the same text: the native allocator refuses a block over 2^47 bytes, the system refuses what it cannot give, a wasm module has a 32-bit memory (from 2^28 elements). The interpreter makes lists lazily: a program must not depend on where a request below the limit stops.
- `Buf.new(n)` with a negative `n` is `bad buffer length`; `with_capacity` of a negative `n` is 0. `Ptr.alloc(n)` (`!unsafe`) is `out of memory` when its bytes pass 2^47. A size computed in the language (`w * h * 4`) that does not fit in `Int` is `integer overflow`, as every product; a constructor of pictures and planes keeps that as its precondition, a function that returns a `Res` (`png.encode`, `plane.from_bytes`) answers `err`, and `pad_left`, `zfill` and the like take any width (below the length: the text).
