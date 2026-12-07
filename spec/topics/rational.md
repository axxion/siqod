# Topic: rational

`std.rational`: exact fractions, `rational.Rat` (`use std.rational`), a `bigint.Big` numerator over a positive `bigint.Big` denominator, always in lowest terms (0 is `0/1`; the sign is in the numerator). `1/3 + 1/6` is `1/2`, equal values written differently (`2/4`, `3/6`, `1/2`) are one value (`==`, `hash`, `Map` keys), and nothing is rounded unless you ask. Use it for exact cost and ratio arithmetic where `Float` drifts and `Dec` cannot hold a third. Pure Siqod, the same text on every target.

```siqod run
use std.rational
use std.bigint
use std.decimal

fn main() {
    let a = rational.parse("1/3").unwrap()
    let b = rational.parse("1/6").unwrap()
    print(a + b)
    print(a - b)
    print(a * b)
    print(a / b)
    print(a < b)
    print(rational.of(bigint.of(6), bigint.of(-8)).unwrap())
    print(rational.of(bigint.of(1), bigint.of(0)).is_err())
    print(rational.parse("0.125").unwrap())
    print(rational.parse("-7/2").unwrap().floor())
    print(rational.parse("-7/2").unwrap().ceil())
    print(rational.parse("-7/2").unwrap().trunc())
    print(rational.parse("-7/2").unwrap().round_half_even())
    print(rational.parse("5/2").unwrap().round_half_even())
    print(rational.parse("2/3").unwrap().pow(-3))
    print(a.to_decimal(5, decimal.Round.HalfEven))
    print(a.to_float())
    print(rational.from_float(0.1).unwrap())
    print(rational.parse("3141592653589793238/1000000000000000000").unwrap().limit_denominator(bigint.of(1000)))
    print(rational.mediant(a, b))
}
```

```output
1/2
1/6
1/18
2
false
-3/4
true
1/8
-4
-3
-3
-4
2
27/8
0.33333
0.3333333333333333
3602879701896397/36028797018963968
355/113
2/9
```

## API

- Making one: `rational.of(n, d) -> Res[Rat, rational.Err]` (`n`, `d` are `bigint.Big`; `Err.ZeroDenominator`, the only error; a negative `d` moves the sign to the numerator), `rational.from_int(n)`, `rational.from_big(b)`, `rational.from_dec(x)` (a `decimal.Dec`, exactly), `rational.from_float(x) -> Opt[Rat]` (the exact value of a finite `Float`: 0.1 is `3602879701896397/36028797018963968`; `none` for NaN and the infinities), `Rat.from(n)` for an `Int`.
- `rational.parse(s) -> Opt[Rat]`: `3/4`, `-3/4` (a sign only before the numerator; digits only in the denominator, not zero), or anything `decimal.parse` reads (`0.125`, `-2`, `1.5e3`, `5.`, `.5`); an exponent beyond 1000 in size, spaces and `_` are `none`.
- Arithmetic: `+ - *` and `/` (a divisor of 0 stops the program, as `/` of `Int`s does), `-x`, `==`, `<`, `<=`, `.cmp(y)`, `.abs()`, `.recip()` (0 stops the program), `.pow(e)` (`e` an `Int`, negative takes the reciprocal first), `rational.mediant(a, b)` (`(a.n + b.n) / (a.d + b.d)`).
- Parts: `.num()`, `.den()` (`bigint.Big`), `.sign()`, `.is_zero()`, `.is_neg()`, `.is_int()`.
- To a whole number: `.floor()`, `.ceil()`, `.trunc()`, `.round_half_even()` (ties to the even number), `.round(mode)` (any `decimal.Round`); all give a `bigint.Big`.
- `.to_decimal(places, mode) -> decimal.Dec`: `places` digits after the point, the rest dropped by the `decimal.Round` mode.
- `.to_float()`: the `Float` nearest to the value, a tie to the even last bit, exactly (not `n.to_float() / d.to_float()`, which rounds three times); too large is an infinity, too small `0.0` or a subnormal. The same on every target.
- `.limit_denominator(max)` (`max` a `bigint.Big`, at least 1): the closest fraction whose denominator is at most `max` (what Python's `Fraction.limit_denominator` gives: `3.14159...` with 1000 is `355/113`).
- `.show()` and `print`: `n/d`, or `n` when the denominator is 1; `rational.parse(x.show()) == some(x)`.

```siqod run
use std.rational
use std.bigint

fn main() {
    var total = rational.from_int(0)
    for i in 1..=10 {
        total = total + rational.of(bigint.of(1), bigint.of(i)).unwrap()
    }
    print(total)
    print(total.to_float())
    var seen: Map[rational.Rat, Int] = Map.new()
    seen.insert(rational.parse("2/4").unwrap(), 1)
    print(seen.get(rational.of(bigint.of(-1), bigint.of(-2)).unwrap()).unwrap())
}
```

```output
7381/2520
2.9289682539682538
1
```

Big values are fine (a numerator of 2^200 is a few limbs); the cost of an operation is that of `bigint` multiplication and one `gcd`.
