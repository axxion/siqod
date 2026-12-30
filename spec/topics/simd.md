# Topic: simd and asm

## SIMD vectors

Five 128-bit types: `U8x16 I32x4 I64x2 F32x4 F64x2` (lanes `U8`, `I32`, `Int`, `F32`, `Float`).

```siqod run
fn lanes()->Int{
let a=I32x4.of(1,2,3,4)
let b=I32x4.splat(10)
let c=a+b
let m=c.cmp_gt(I32x4.splat(12))
m.mask()*100+c.sum()
}
print(lanes())
let bytes="abcdefghijklmnop".to_bytes()
print(U8x16.load(bytes,0)[2])
```

```output
1250
99
```

- Make: `T.splat(x)`, `T.of(a,b,...)`, `U8x16.load(bytes,i)` (sixteen bytes; `v.store(mut bytes,i)` writes them, and `v.store_buf(mut b,i)` into a `Buf[U8]`: a shared value is copied first). `v[i]` reads a lane, `v[i]=x` sets one (bounds-checked).
- Lists: `T.load(xs,i)` reads the lanes from `xs[i]` on and `v.store(mut xs,i)` writes them (`I32x4 F32x4` over a `List` of `I32`, `F32`; `I64x2 F64x2` over `Int`, `Float`); out of range traps like `xs[i]`.
- Packed `Buf[T]` (`siq topic collections`): `T.load_buf(b,i)` and `v.store_buf(mut b,i)` are one 16-byte move after the bounds check (a NaN lane is stored as the canonical NaN). A `Buf[F32]` is the fast way to keep `F32` rows: a list holds each `F32` in 8 bytes, so a list load converts four doubles.
- Lane-wise `+ - * /` (`/` for floats only) and `& | ^` (integers); integer `+`, `-` and `*` trap on overflow in any lane (`wrap_add`, `wrap_sub`, `wrap_mul` wrap; `U8x16` lanes are unsigned).
- Integer shifts, one `Int` count for all lanes: `v<<n` and `v.shl(n)` (bits shifted out are dropped, no overflow trap), `v>>n` and `v.shr(n)` (arithmetic on `I32x4` and `I64x2`, logical on `U8x16`), `v.shr_u(n)` (logical, `I32x4` and `I64x2`). A count below 0 or at least the lane width traps, as for scalars. `v.rotate_left(n)`, `v.rotate_right(n)` take any `n` modulo the width.
- Conversions, lane by lane: `I32x4.to_f32x4()`, `I64x2.to_f64x2()` round to nearest, ties to even; `F32x4.to_i32x4()`, `F64x2.to_i64x2()` truncate toward zero and trap if any lane is NaN, infinite or out of range.
- Comparisons are methods giving a mask: `cmp_eq cmp_ne cmp_lt cmp_le cmp_gt cmp_ge`; `m.select(a,b)` picks lanes; `v.mask()` is the top bit of each lane as an `Int` (lane 0 in bit 0). Also `any all min max sum min_lane max_lane to_list`; `==` compares all lanes.
- Integer dot product: `a.dot_i8(b)` (`U8x16` by `U8x16`, the lanes read as signed bytes, -128 to 127) is an `I32x4` whose lane `k` is the exact sum of the four products at bytes `2k`, `2k+1`, `2k+8`, `2k+9` (at most 65,536 in size: nothing overflows or saturates, the same on every target: x86-64 `pmaddwd`, AArch64 `smull`/`saddlp`/`sadalp`, a loop of shifts on RISC-V); `w.sum()` of an `I32x4` is the exact `Int` of its four lanes, in registers. `std.quant` builds its `Q8_0` and `Q4_0` block sums on them (3.6x to 5.6x of the byte loop on one thread, the same bits).
- Lanes: `v.extract(i)`, `v.insert(i,x)` (a new vector), `v.shuffle(i0,i1,..)` (one index per lane, any order or repeat). Float vectors also have `abs sqrt recip` (`sqrt` of a negative lane is NaN) and `F32x4.blend(mask,a,b)` / `F64x2.blend`, which pick `a` where the mask lane of a `cmp_*` is set. `sum` adds lane 0, 1, 2, ... in that order from `0.0`: a fixed order, so it is the same bits on every target.
- `F32.fma(a,b,c)` and `F32x4.fma(a,b,c)` are the fused `a*b+c`: exact product, one rounding, the same bits on every target (software; checked on a million inputs against exact rationals). `a*b+c` written out is never fused: two roundings, as everywhere.
- An `F32x4` lane is an `F32` (`siq topic math`): `v + w` has the bits of the four scalar `F32` sums, on every target.
- A vector lives in a register: a local, parameter or result, never inside another value (a list of vectors, a field, a tuple part, an `Opt`, a closure capture: `E0456`). So it is no `mut` parameter and no `mut self` (take it by value, return the new one: `v = f(v)`), and a vector parameter is among the first 8 float or vector parameters of its function (pass more in a `Buf`): `E0456` too, on every target and also when the function would be inlined.
- Matrix product, row-major `List[Float]`: `F64x2.matmul(a,b,m,k,n)` is `a` (m x k) times `b` (k x n) as a new list; `F64x2.matmul_acc(a,b,mut c,m,k,n)` adds the product to `c` (m x n). Each `c[i*n+j]` is the sum over `q` in order (no fused multiply-add, no regrouping), so the bits are those of the plain triple loop `F64x2.matmul_scalar` on every target; a 4 x 4 tile of `F64x2` accumulators over packed panels makes it 1.9x of the Rust loop at 512 x 512 and 2.0x at 1024 where the Siqod loop is 3.2x and 3.6x. A list shorter than the shape, a side under 4 or over 2^20 run the plain loop itself, so the trap is the loop's. Native and the interpreter only: a program that names it does not build for WebAssembly (`E0218`).
- Elementwise loops need no vector code: on a native build for x86-64 or AArch64 an innermost `for i in 0..n` over `List[Float]` whose body is `+ - * /`, reads `xs[i + c]` and one store `ys[i]` per list is done two elements at a time behind one test before the loop (the lists long enough, the range proved), the last element by the scalar loop. Each lane is the scalar operation, so the bits are the same (`--opt=all,novec` builds without it; the interpreter and WebAssembly never do). A reduction (`s += x[i]`) keeps its order and is not touched.
- Opt-in fixed trees, new names: `xs.sum_tree()` and `xs.dot(ys)` (`List[Float]`; `dot` traps on different lengths) use four accumulators by place modulo 4, add the up to three elements left to the first and merge `(a0 + a1) + (a2 + a3)`, from `0.0`: the same bits on every target, not the bits of `sum` or of a `s += x[i] * y[i]` loop (no fused multiply-add anywhere). Where the answer must be right and not only repeatable: `xs.sum_exact()` is the exact sum rounded once (ties to even, any order of the elements gives the same bits, the result of CPython's `math.fsum`; `NaN` and infinities by IEEE), `xs.sum_comp()` is Neumaier's compensated sum in list order, `xs.dot_comp(ys)` is Dot2 (the dot product as if in twice the precision; elements below 2^996, no overflow of a product).
- There are no 256-bit types. The library already uses vectors in `Str.find`, `contains`, `split`, `replace` and `xs.sum()`.

## Inline asm (x86-64, native only)

```siqod
fn bump(x:Int)->Int!unsafe{
unsafe{
asm("mov rax, {x}; add rax, 1")
}
}
```

- `asm("...")` inside `unsafe { }`: Intel-order instructions separated by `;` or lines, over `rax rcx rdx` and interpolated `{x}` operands (integers, `Bool`, `Char`, `Ptr`). It gives the final `rax` as an `Int`.
- Only instructions the encoder has (moves, `lea`, arithmetic, logic, shifts, `test`, `imul`, fences, `pause`, `cli`, `sti`, `hlt`, `rdtsc`) and no control flow (`E0457`). The interpreter cannot run it.
