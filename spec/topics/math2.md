# Topic: math2

The rest of the C library's `math.h` in `std.math`, all deterministic like `sin` and `exp` (fixed algorithms over `+ - * /` and `sqrt`, double-double steps, no `libm`, no fused multiply-add: the same bits on the interpreter, every native target and `wasm`). Each is a `math.` function and a method of `Float` and of `F32` (`x.tanh()`; the `F32` form is the `Float` one rounded to single, `y` of a two-argument form is `F32` too).

```siqod run
fn main() {
    print(math.tanh(0.5))
    print(math.erf(0.5))
    print(math.erfc(10.0))
    print(math.log2(8.0))
    print(math.exp2(-3.0))
    print(math.expm1(1.0e-10))
    print(math.log1p(1.0e-10))
    print(math.hypot(3.0e200, 4.0e200))
    print(math.rem(5.5, 2.0))
    print(math.fmod(-5.5, 2.0))
    print(math.round_half_even(2.5))
    print(math.copysign(3.0, -0.0))
    print(2.5.signum())
    print(math.acosh(2.0))
}
```

```output
0.46211715726000974
0.5204998778130465
2.088487583762545e-45
3.0
0.125
1.00000000005e-10
9.999999999500001e-11
4.9999999999999995e200
-0.5
-1.5
2.0
-3.0
1.0
1.3169578969248168
```

```
math.  tanh sinh cosh asinh acosh atanh erf erfc log2 log10 log1p exp2 expm1 | hypot(x,y) copysign(x,y) fmod(x,y) rem(x,y)
       signum round_half_even is_inf   (is_nan, is_finite, trunc, fract: see `siq topic math`)
```

- **Accuracy.** Within 2 units of the last place of the correctly rounded result (measured at most 1.03, `fmod` and `rem` exact), over 10^6 drawn arguments per function against mpmath at 60 digits (`compiler/tests/mathfn/tools/measure_math.py`; the table is in `docs/tasks.md`, 7.14), special values as IEEE 754 and C99: `tanh(-0.0)` is `-0.0`, `sinh(inf)` is `inf`, `acosh(0.5)` is `NaN`, `atanh(1.0)` is `inf`, `log2(0.0)` is `-inf`, `log2(-1.0)` is `NaN`, `expm1(-inf)` is `-1.0`, `erfc(inf)` is 0, `hypot(inf, NaN)` is `inf`. `log2` of a power of 2, `log10` of a power of 10 up to 10^22 and `exp2` of a whole number are exact.
- **No early overflow or loss.** `sinh` and `cosh` are finite up to 710.47 (`exp` would overflow at 709.78 for the half-sum), `tanh` is 1 from 22, `expm1` and `log1p` keep every digit for small arguments (`expm1(1e-10)` is not `exp(1e-10) - 1`), `erfc(26.0)` is `5.66e-296` (the tail is not `1 - erf`) down to the subnormals and 0 from 27.3, `hypot` squares nothing that overflows (`hypot(1e300, 1e300)`), `exp2(-1074.0)` is the smallest subnormal.
- **How.** `exp`, `log` and the double-double steps of `std.math` are reused: `expm1` is the reduced polynomial added to `2^n - 1` without rounding, `log1p`, `log2` and `log10` take the double-double logarithm of `1 + x` (the low part of the sum is kept), `exp2` reduces by whole numbers, `sinh`, `cosh` and `tanh` are `expm1` in double-double, the inverse ones are `log1p` of a double-double argument. `erf` is the Maclaurin series in double-double below 4 (the terms reach `e^16`, about 23 bits lost of 106) and `1 - erfc` above; `erfc` is `1 - erf` below 4 and, from 4 to 27.3, the continued fraction `e^(-x^2)/sqrt(pi) / (x + (1/2)/(x + 1/(x + (3/2)/(x + ...))))` (10 to 40 terms, evaluated from the tail in double-double, with `e^(-x^2)` from the double-double `x^2` and one scaling by 2^n, so that a subnormal is rounded once). `fmod` and `rem` are exact (integer shift and subtract on the mantissas); the float `x % y` is not always (it can differ from `fmod(x, y)` in the last digits).
- `fmod(x, y)` has the sign of `x`, `rem(x, y)` is the IEEE remainder `x - n*y` with `n` the nearest whole number to `x / y` (even when halfway), in `-|y|/2..=|y|/2`; both are `NaN` for an infinite `x` or `y` = 0 and `x` for an infinite `y`; a zero result has the sign of `x`.
- `signum(x)` is 1.0 or -1.0, and `0.0`, `-0.0` and `NaN` as they are. `round_half_even(2.5)` is 2.0 (`round` is away from zero, 3.0). `trunc`, `ceil` and `round` of `F32` and `Float` give `-0.0` for a negative argument that rounds to zero (`trunc(-0.5)`, `round(-0.4)`), and `floor`, `ceil`, `trunc` and `round` of `-0.0` give `-0.0`, as IEEE 754 says (like `round_half_even`).
- Not here: `gamma` and `lgamma`.
