# Topic: bits

Bit operations of the integer types `Int` (64 bits), `I8`, `I16`, `I32`, `U8`, `U16`, `U32` and `U64`. Operators: `& | ^ << >>` and the complement `~x` (a prefix operator; there is no `bit_not`). The same bits on every target (the interpreter, native code and `wasm`).

```siqod run
fn main() {
    let a: U8 = 200
    print(~a)
    print(a.popcount())
    print(a.leading_zeros())
    print(a.rotate_left(3))
    print(a.reverse_bits())
    let b: I8 = -5
    print(~b)
    print(b.rotate_left(1))
    let c: U32 = 4000000000
    print(c.byte_swap())
    print(c.trailing_zeros())
    print((-8).popcount())
    print(~0)
}
```

```output
55
3
0
70
19
4
-9
2649070
11
61
-1
```

```
methods (every integer type)   x.popcount() x.leading_zeros() x.trailing_zeros()   -> Int
                               x.rotate_left(n) x.rotate_right(n) x.byte_swap() x.reverse_bits()   -> the type of x
```

- A value is its width in bits: `~x` of a `U8` has 8 bits (`~200` is 55), of an `I8` it is `-x - 1`; `popcount` counts the ones of the two's complement (`(-8).popcount()` is 61, `(-5).to[I8]().popcount()` is 7). `leading_zeros` and `trailing_zeros` of 0 are the width (8, 16, 32, 64). `trailing_zeros`, `leading_zeros`, `popcount`, `byte_swap`, `reverse_bits` and the rotations of 32 and 64 bits are machine instructions where the target has them (x86-64: `bsf`, `bsr`, `bswap`, `ror`, and `popcnt` when the CPU has it; AArch64: `clz`, `rbit`, `rev`, `ror`, `cnt`; `wasm`: `clz`, `ctz`, `popcnt`, `rotr`) and short routines elsewhere (RISC-V, x86-64 without `popcnt`, the reversals on x86-64 and `wasm`): the results are the same on every target and on the interpreter.
- `rotate_left(n)` turns the bits `n` places toward the high end and brings the ones that leave back in at the low end; `n` is taken modulo the width, a negative `n` turns the other way (`x.rotate_left(-3)` is `x.rotate_right(3)`), `n` of 0 or of the width gives `x`. `byte_swap` reverses the bytes (the identity for 8 bits), `reverse_bits` the bits.
- `>>` of a signed type copies the sign bit, of an unsigned one (`U8`, `U16`, `U32`, `U64`) it fills with zeros; `<<` of a sized type drops the bits above its width (`a << 1` is 144 for the `U8` 200 above); an `Int` shifted by 64 or more, or by a negative count, traps. `x ^ -1` is `~x`.
- `U64` holds 0 to 2^64 - 1; `x.to[Int]()` of one above 2^63 - 1 traps, the bits are `x.popcount()`, `rotate_left`, ... on the `U64` itself. A U64 prints as its unsigned value (`{x}`, `to_str`) on every target; an `Int` prints signed, so a tag kept in an `Int` shows 2^64 - 1 as `-1`, and `x.to[U64]()` of a negative `Int` traps with the `Int`'s own number (`-5 does not fit in U64`). The 64 bits of an `Int` as an unsigned number: `fixint.Bits[fixint.Bit64, fixint.Un].wrap(x)` (prints `18446744073709551615` for -1; `.raw()` gives the `Int` back).
