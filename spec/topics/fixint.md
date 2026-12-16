# Topic: fixint

`std.fixint`: whole numbers of exactly 1 to 256 bits, signed or not, for bit-exact models (a 4-bit multiplier, a 24-bit accumulator, a 48-bit address). `fixint.U24` and `fixint.I4` are types of their own: the width is part of the type, so `U4 + U24` is a type error. The same value on the interpreter, every native target and `wasm`.

```siqod run
use std.fixint

fn main() {
    let a: fixint.I4 = fixint.I4.of(-3)
    let b = fixint.I4.of(7)
    let p = a.mul_wide[fixint.Bit8](b)          // the exact product, as 8 bits
    var acc = fixint.I24.zero()
    acc = acc.add_wrap(p.sext[fixint.Bit24]())  // sign-extended to 24 bits
    print("{p} {acc} {acc.hex()} {acc.bin()}")
    let lo: fixint.U4 = fixint.U12.of(0xA7).slice[fixint.Bit4](3, 0).as_unsigned()
    print("{lo.hex()} {fixint.U4.of(9).add_sat(fixint.U4.of(9))} {fixint.U4.of(9).add_checked(fixint.U4.of(9)).is_none()}")
}
```

```output
-21 -21 ffffeb 111111111111111111101011
7 15 true
```

## The types

```
fixint.U1 .. fixint.U256   fixint.I1 .. fixint.I256     (but 8, 16, 32 and 64: fixint.Bits[fixint.Bit8, fixint.Un] ...; the
                                                          built-in U8 .. I64 stay what they are)
fixint.Bits[W, S]   W = fixint.Bit1 .. fixint.Bit256 (the width)   S = fixint.Un or fixint.Sg (the sign)
generic code: fn f[W: BitWidth, S: BitSign](x: fixint.Bits[W, S])    W.bits() is the width, S.signed() the sign
```

`fixint.U24` is `fixint.Bits[fixint.Bit24, fixint.Un]`, an alias, so the associated functions are called on it (`fixint.U24.of(5)`); free generic functions do the same for a generic `W`, `S`: `fixint.of[W, S](x)`, `zero`, `ones`, `min_value`, `max_value`, `wrap`, `try_of`, `parse`, `from_le_bytes`, `from_be_bytes`.

## Limits of the built-in types

`T.min_value()` and `T.max_value()` (no arguments: `Int.min` is the two-number method) are the smallest and largest value of `Int` (`I64` is the same type), `I8 I16 I32 U8 U16 U32 U64`, and of the types above. `Float` and `F32` also have `min_positive()` (the smallest normal number), `epsilon()` (the gap above 1.0), `infinity()` and `nan()`; their `max_value()` is the largest finite one and `min_value()` is its negative. `Int.MIN`, `Int.MAX_VALUE` and `Float.INF` are E0425, and the fix names these.

```siqod run
fn main() {
    print("{Int.min_value()} {Int.max_value()}")
    print("{I8.min_value()} {I8.max_value()} {U8.max_value()} {I16.min_value()} {U16.max_value()}")
    print("{I32.min_value()} {U32.max_value()} {U64.max_value()}")
    print("{Float.max_value()} {Float.min_positive()} {Float.epsilon()} {F32.max_value()} {F32.epsilon()}")
}
```

```output
-9223372036854775808 9223372036854775807
-128 127 255 -32768 65535
-2147483648 4294967295 18446744073709551615
1.7976931348623157e308 2.2250738585072014e-308 2.220446049250313e-16 3.4028235e38 1.1920929e-7
```

## Making and reading

```
T.of(x: Int)        the number x; traps when it does not fit        T.try_of(x) -> Opt[T]
T.wrap(x: Int)      the low n bits of x (two's complement)          T.zero()  T.ones()  T.min_value()  T.max_value()
T.try_of_big(b: bigint.Big) -> Opt[T]    T.wrap_big(b)              T.parse(s) -> Opt[T]
T.from_le_bytes(b)  T.from_be_bytes(b)   ceil(n/8) bytes, the bits above n are dropped
x.width()  x.is_signed()  x.to_int() (traps if it does not fit)  x.to_int_opt()  x.to_big()  x.raw() (the low 64 bits, as an Int)
```

`parse` reads decimal digits with an optional sign (the value must fit), or `0x`, `0b`, `0o` and the digits of the bits (the bits must fit `n` bits and are read as the type's number: `fixint.I4.parse("0xF")` is -1); `_` is ignored.

## Arithmetic: a mode for each need

```
x + y   x - y   x * y   x / y   x % y   -x      trap on overflow (and on a zero divisor), as Int does
x.add_wrap(y)  sub_wrap  mul_wrap  neg_wrap  div_wrap      modulo 2^n (div_wrap: only MIN / -1 wraps)
x.add_sat(y)   sub_sat   mul_sat                            the nearest value of the type
x.add_checked(y) sub_checked mul_checked neg_checked div_checked rem_checked    -> Opt[T]  (none: overflow, or zero divisor)
x.mul_wide[R](y)    the exact product as an R-bit number of the same sign; traps if it does not fit (R = a + b always does)
x.abs_diff(y)       |x - y| as the unsigned type of the same width       x.min(y)  x.max(y)
```

Division and remainder round toward zero (the remainder has the sign of `x`); `MIN / -1` is the one overflow of division (`MIN % -1` is 0). `==`, `<` and the rest compare the numbers (a signed one by value), `Hash`, `Ord`, `Show` (decimal), `Default` (0) and `Clone` are there.

## Bits

```
x.bit_and(y) bit_or bit_xor bit_not        x.shl(k)  x.shr(k)  x.shr_logical(k)  x.rotl(k)  x.rotr(k)
x.count_ones()  leading_zeros()  trailing_zeros()        x.bit(i) -> Bool   x.with_bit(i, v)
x.slice[V](hi, lo) -> fixint.Bits[V, fixint.Un]       bits hi down to lo, both inclusive, V = hi - lo + 1
x.with_slice(hi, lo, v)                                   those bits replaced by the bits of v
x.cat[R](low) -> fixint.Bits[R, fixint.Un]            x above, low below, R = n + m
x.zext[V]()  x.sext[V]()  x.ext[V]()  x.trunc[V]()   zero-extend, sign-extend, by the type's sign, cut (V >= n, or V <= n for trunc)
x.as_signed()  x.as_unsigned()                       the same bits, the other sign
x.bin()  x.hex()  x.dec()                             bin and hex have every digit: ceil(n) bits, ceil(n/4) digits
```

A shift count is not negative (else a trap); `shl` and `shr` with `k >= n` give 0 (`shr` of a negative signed number -1), `shr` of a signed number is arithmetic (rounds toward minus infinity), `shr_logical` brings zeros in, rotates take `k` modulo `n`. The widths in `slice`, `cat`, `zext`, `sext`, `trunc` and `mul_wide` are checked when the call runs (a wrong one is a trap with the two widths): `V` is the type's own parameter, so the result has the right type everywhere, but the compiler does not yet compute `n + m` or compare two widths.

## Representation and cost

Up to 64 bits a value is one `Int` kept canonical after each operation (an unsigned one zero-extended, a signed one sign-extended, 64 bits as they are), with no `Big` and no loop: a 4-bit signed multiply into a 24-bit accumulator runs a million vectors in about a second natively. From 65 bits the exact value is a `bigint.Big` (slower, exact). `compiler/tests/fixint` checks every operation for 25 widths and both signs against Python integers.
