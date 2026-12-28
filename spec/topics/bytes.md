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
- Cost: `push` is O(1) and amortized (chunks of a `Buf[U8]`, each twice the last up to 64 KiB, handed over as `Bytes` without a copy); 16 MiB of pushes peaked at 36 MB of memory (the output once while building, and once more while `finish` joins the chunks). `put_bytes` of 256 bytes or more keeps `b` itself (no copy). Do not collect output in a `List[Int]` (8 bytes a byte) or join `Bytes` in a loop (a copy each time). `Bytes` has no `+` (E0401): `a.plus(b)` joins two, `Bytes.join_all([a, b, c])` many at once, the builder when pieces keep coming.
- Reading: `b.u16_be(i)`, `u16_le`, `u32_be`, `u32_le`, `i16_be`, `i16_le`, `i32_be`, `i32_le`, `i64_be`, `i64_le` on `Bytes` and on `Buf[U8]` return `Opt[Int]` (`none` when the bytes are not all there; no trap); `u16` and `u32` are not negative, `i64` is the signed 64-bit number. `i16` and `i32` are signed too. `byte_at(i)` is one byte (a trap out of range); `b.get(i) -> Opt[Int]` is the same with `none` out of range, `!noalloc !nopanic` like `xs.get(i)` of a `Buf`, and `if i >= 0 and i < b.len() { b[i] }` is proved in such code (`siq topic bounds`). A `Buf[U8]` also writes in place: `buf.put_u16_be(i, v)`, `put_u16_le`, `put_u32_be`, `put_u32_le`, `put_i64_be`, `put_i64_le` return `false` and change nothing when they do not fit.
- In a loop whose bounds are known, `b.read_u16_be(at)`, `read_u16_le`, `read_u32_be`, `read_u32_le`, `read_u64_be`, `read_u64_le` (on `Bytes` and `Buf[U8]`) give an `Int` and trap when the bytes are not all there: one bounds test and one load, at any alignment, on every target. `read_u64_*` is the 64 bits as a signed `Int`. `buf.write_u16_be(at, v)` to `write_u64_le` store the low 16, 32 or 64 bits of `v` the same way.
- `Buf.from_bytes(b)` (= `b.to_buf()`, no copy until the buffer is changed); `buf.to_bytes()` gives `Bytes` back (a `Buf[U8]` without a copy; any other element type as its little-endian image: a `Buf[Float]` of 8 bytes an element, a `Buf[F32]` of 4). `Bytes.of(list)` takes `List[Int]`; build a large result with the builder instead.
- Bytes of text: `s.to_bytes()`, `b.text()` (`Opt[Str]`, `none` when not UTF-8), `b.text_lossy()` (U+FFFD for each bad byte, to show it).

## Limits of size

- A `List`, `Buf`, `Deque`, `Heap` or `SlotMap` made for 2^40 elements or more, and a `Str` or `Bytes` of 2^40 bytes or more (`repeat`, `pad_left`, `join_all`, `+`), is `out of memory`: the same first line and status 101 on the interpreter, native code and wasm, whatever the machine has. The count is checked before it is multiplied by the element size, so no size wraps and none reaches the allocator small.
- The same holds for what is built from a count in the library, said before any loop or work: `xs * n` (`List.times`: an empty list or `n <= 0` is `[]` at once), a `bigint.Big` of 2^40 bits or more (`shl`, `pow`, `*`), and a `decimal.Dec` of a scale of 2^40 or more (`pi`, `e`, `round`, `div`, `sqrt`, `from_int`, `pow`, `*`, `rational` `to_decimal`). A count below the limit that asks for more than the machine has ends as any large request does.
- Below 2^40 the machine decides, with the same text: the native allocator refuses a block over 2^47 bytes, the system refuses what it cannot give, a wasm module has a 32-bit memory (from 2^28 elements). The interpreter makes lists lazily: a program must not depend on where a request below the limit stops.
- A native program takes at most 4 GiB from the system (chunks of small blocks and large blocks, counted alike on Windows, Linux and macOS; a freed large block gives its bytes back): past it, `out of memory` with status 101, however much the machine has. The interpreter and wasm have the host's limits.
- `Buf.new(n)` with a negative `n` is `bad buffer length`; `with_capacity` of a negative `n` is 0. `Ptr.alloc(n)` (`!unsafe`) is `out of memory` when its bytes pass 2^47. A size computed in the language (`w * h * 4`) that does not fit in `Int` is `integer overflow`, as every product; a constructor of pictures and planes keeps that as its precondition, a function that returns a `Res` (`png.encode`, `plane.from_bytes`) answers `err`, and `pad_left`, `zfill` and the like take any width (below the length: the text).

## Memory images for chip tools (`std.memh`)

`std.memh`: the memory text files of Verilog's `$readmemh` and `$readmemb` (IEEE 1364), which simulators, Verilator and FPGA tools load into a memory: a reader and a writer. A `Mem` is the width of a word in bits and the words in file order, each with its address (`Word{addr, value: Big}`; a word of any width, so a 256-bit vector word is one token). Pure Siqod, no tool needed; the golden file of the test is read by the standard's own rules.

```siqod run
let text="// image\n@0\n0001 00_ff ABCD /* c */ fffe\n@10\n1234\n"
let m=memh.read_hex(text,16).unwrap()
print(m.words.len())
print(m.get(2).unwrap().hex())
print(m.size())
print(m.to_hex(2))
match memh.read_hex("12 xx",8){
ok(_)=>print("read")
err(e)=>print(e.text())
}
```

```output
5
abcd
17
0001 00ff
abcd fffe
@10
1234

line 1: the digit `x` (unknown or high impedance) is refused
```

### The format (what the reader accepts)

- Words are separated by white space (also CR, tab); each token is the next word, at the next address, from address 0. `@hhhh` sets the address; it is hexadecimal in the binary form too. A later word at an address replaces the earlier one (as a simulator loads the file).
- Comments: `//` to the end of the line, `/* ... */` (not nested; unclosed is an error). `_` inside a number is ignored. Digits of either case; leading zeros are free.
- `read_hex(text, width)` and `read_bin(text, width)` give `Res[Mem, Err]` (`Err.line`, `Err.msg`, `e.text()`). A number of more than `width` bits, a digit of another base, a stray `/` and an address beyond 2^62 are errors with the line; a word never gets cut down (a simulator warns and cuts).
- `x`, `z` and `?` (four-state unknown digits) are refused by default; `read_hex_x(text, width, memh.Xz.Zero)` and `read_bin_x` read them as zero bits. An address never takes them.

### Writing and the shape of the words

```
Mem.new(width)  Mem.from_words(width, base, [Big])  Mem.from_ints(width, base, [Int])  m.push(addr, value)  m.get(addr)->Opt[Big]  m.size()  m.dense(fill)->List[Big]
m.to_hex(per_line)   m.to_bin(per_line)    words of ceil(width/4) lower-case hex digits (width binary digits), per_line words a line, "@addr" where an address is not the one after the last word
memh.pack(words, width, k, little)->List[Big]   memh.unpack(words, width, k, little)    k narrow words into one wide word
```

- The file has no notion of a line of several words: every token is one word. When a memory is wider than the data (a 32-bit memory loaded with bytes), `pack` joins `k` narrow words into one: `little` puts the first of a group in the low bits (the order of a little-endian memory), otherwise in the high bits (the order a designer writes a vector, leftmost first). `unpack` is its inverse.
- `read` then `to_hex` then `read` gives the same image, and the text written is the same after a read (`compiler/tests/memh`, 2,000 random images in both forms).
