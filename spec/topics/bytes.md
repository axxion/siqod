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
