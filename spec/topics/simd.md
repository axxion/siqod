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

- Make: `T.splat(x)`, `T.of(a,b,...)`, `U8x16.load(bytes,i)` (sixteen bytes). `v[i]` reads a lane, `v[i]=x` sets one (bounds-checked).
- Lists: `T.load(xs,i)` reads the lanes from `xs[i]` on and `v.store(mut xs,i)` writes them (`I32x4 F32x4` over a `List` of `I32`, `F32`; `I64x2 F64x2` over `Int`, `Float`); out of range traps like `xs[i]`.
- Packed `Buf[T]` (`siq topic collections`): `T.load_buf(b,i)` and `v.store_buf(mut b,i)` are one 16-byte move after the bounds check (a NaN lane is stored as the canonical NaN). A `Buf[F32]` is the fast way to keep `F32` rows: a list holds each `F32` in 8 bytes, so a list load converts four doubles.
- Lane-wise `+ - * /` (`*` and `/` for floats) and `& | ^` (integers); integer `+` and `-` trap on overflow in any lane (`wrap_add`, `wrap_sub` wrap).
- Comparisons are methods giving a mask: `cmp_eq cmp_ne cmp_lt cmp_le cmp_gt cmp_ge`; `m.select(a,b)` picks lanes; `v.mask()` is the top bit of each lane as an `Int` (lane 0 in bit 0). Also `any all min max sum min_lane max_lane to_list`; `==` compares all lanes.
- Lanes: `v.extract(i)`, `v.insert(i,x)` (a new vector), `v.shuffle(i0,i1,..)` (one index per lane, any order or repeat). Float vectors also have `abs sqrt recip` (`sqrt` of a negative lane is NaN) and `F32x4.blend(mask,a,b)` / `F64x2.blend`, which pick `a` where the mask lane of a `cmp_*` is set. `sum` adds lane 0, 1, 2, ... in that order from `0.0`: a fixed order, so it is the same bits on every target.
- `F32.fma(a,b,c)` and `F32x4.fma(a,b,c)` are the fused `a*b+c`: exact product, one rounding, the same bits on every target (software; checked on a million inputs against exact rationals). `a*b+c` written out is never fused: two roundings, as everywhere.
- An `F32x4` lane is an `F32` (`siq topic math`): `v + w` has the bits of the four scalar `F32` sums, on every target.
- A vector lives in a register: a local, parameter or result, never inside another value (a list of vectors, a field, a tuple part, an `Opt`, a closure capture: `E0456`).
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
