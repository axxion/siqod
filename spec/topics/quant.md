# Topic: quant (`std.quant`)

The arithmetic of a quantised model as a contract of bits: a weight row in the `Q8_0` or `Q4_0` blocks of `std.gguf` is dotted with an activation vector quantised to `Q8_0`, with no weight ever made a float, and the result is the same bit for bit on the interpreter, every native target (x86-64, AArch64), wasm and any number of threads. `use std.quant`.

```siqod run
use std.quant
// one Q8_0 row of 32 elements: scale 1.0 (F16 0x3C00), values 1..32; the activation: scale 0.5 (0x3800), values all 1
var wb=[0x00,0x3C]
var ab=[0x00,0x38]
for j in 1..33{
wb.push(j)
ab.push(1)
}
let a=quant.act_from_q8(Bytes.of(ab),32).unwrap()
let y=quant.matvec(8,Bytes.of(wb),1,32,a).unwrap()
print(y[0])
print(quant.exp(1.0))
print(quant.softmax(Buf.of([1.0,2.0,3.0])).to_list())
print(quant.digest(y))
```

```output
264.0
2.7182817
[0.09003057, 0.24472848, 0.66524094]
ba1bc34ba35edda38119347de094ed62c60271812122a62b405fb601cb4cfdfc
```

## The calls

```
quant.quantize_q8(x: Buf[F32]) -> Act          // n a multiple of 32; Act{n, d: Buf[F32] scales, q: Buf[I8]}
quant.act_from_q8(bytes, n) -> Opt[Act]        // from raw Q8_0 blocks (34 bytes each)
quant.dot_q8(w, at, a, blocks) -> F32          quant.dot_q4(...)     // one row at byte `at` of `w`
quant.matvec(ggml, w, rows, cols, a) -> Res[Buf[F32], Str] !async     // ggml: 8 = Q8_0, 2 = Q4_0
quant.matvec_seq(...)                          // the same on one thread, no !async
quant.rmsnorm(x, w, eps)  quant.softmax(x)  quant.exp(x)  quant.silu(x)  quant.gelu(x)
quant.digest(xs: Buf[F32]) -> Str              // SHA-256 of the f32 bit patterns, for a replay log
quant.row_bytes(ggml, cols)  quant.half_to_f32(code)  quant.BLOCK  quant.ROW_CHUNK
```

## The contract (the head of `compiler/std/quant.sq` has it in full)

- Per block of 32: `isum` is the exact integer sum of `w * a`; `t = F32(isum) * (wd * ad)` (the two `F16` scales, one product, one more); a row is `acc = acc + t` over the blocks in index order from 0.0. Q4_0: element `j` is the low nibble of byte `j` minus 8, element `j + 16` the high one minus 8. No fused multiply-add is ever made.
- `quantize_q8`: per block `d = amax / 127`, `q = round(x / d)` (halves away from zero), the scale stored as `F16` and used as stored (as ggml does). A block above `127 * 65504` has the scale infinity, and a dot product with it is `inf` or NaN.
- Rows are independent, so `matvec` (parts of 32 rows by `task.par_map`) cannot change a bit with the threads. `softmax`, `rmsnorm` sums run in index order.
- `exp` is an own series (`Float` range reduction by `ln 2` in two parts, Taylor degree 13, one rounding to `F32`), not the platform's: 0.0 below -103.97, `inf` above 88.73; measured against 60-digit decimals every result is the correctly rounded `F32`. `silu` and `gelu` (tanh form) use it.
- The block sum is made by `U8x16.dot_i8` (two products of 16 bytes and one `I32x4.sum` per `Q8_0` block; `Q4_0`: the nibbles by `&` and `wrap_sub`, the high ones as `16 * (hi - 8)`, whose sum is 16 times the true one and is shifted down once) wherever the target has vectors (`dot_q8_scalar` and `dot_q4_scalar` are the loops of the contract, what WebAssembly runs and the test's oracle): the bits are the loops'. Measured (4096 x 4096, one thread): x86-64 `Q8_0` 18.3 to 4.7 ms (3.9x), `Q4_0` 16.5 to 4.6 ms (3.6x), 24 threads 0.4 ms; AArch64 (a Mac) 27.6 to 5.0 ms and 22.0 to 5.4 ms; the same matrix as unpacked `Float` lists (134 MiB against 9 MiB) takes 26 ms on one thread and 9.7 ms on all, 16 and 3.0 ms on AArch64.

## K-quant rows (`Q4_K` 144 bytes and `Q6_K` 210 bytes per 256 elements, `K_BLOCK`)

`quant.dot_q4_k(w, at, x, blocks)` and `quant.dot_q6_k(...)` dot a row of the file's bytes with an `F32` activation `Buf` without making a float weight list; `quant.matvec_q4_k(w, rows, blocks, x, out)` and `quant.matvec_q6_k(...)` fill `out: mut Buf[F32]` (two rows at a time, bit-equal to the row dot). The weights are those of `gguf.dequant_block` and the sum is `acc = acc + w[i] * x[i]` in index order from 0.0, no fused multiply-add, so the bits are the dequantise-then-dot loop's. A short buffer, a negative offset or count or an overflowing size gives `Err`, never a trap (`!nopanic`). Constants: `Q4_K` = 12, `Q6_K` = 14, `Q4_K_BYTES`, `Q6_K_BYTES`.
