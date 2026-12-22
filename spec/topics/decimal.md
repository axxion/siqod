# Topic: decimal

`std.decimal`: exact base-10 numbers, `decimal.Dec` (`use std.decimal`), a `bigint.Big` times a power of ten: `unscaled / 10^scale`. `0.1 + 0.2` is `0.3`, a price keeps its cents, nothing is rounded unless you ask for it with a `decimal.Round`. Use it for money, rates and anything a person reads in digits; use `Float` for physics and graphics. Pure Siqod, the same text on every target.

```siqod run
use std.decimal

fn main() {
    let a = decimal.parse("0.1").unwrap()
    let b = decimal.parse("0.2").unwrap()
    print(a + b)
    print(a + b == decimal.parse("0.30").unwrap())
    print(0.1 + 0.2)
    let price = decimal.parse("19.99").unwrap()
    let rate = decimal.parse("0.0825").unwrap()
    let tax = price * rate
    print(tax)
    print(tax.round(2, decimal.Round.HalfEven))
    print(price + tax.round(2, decimal.Round.HalfUp))
    let third = decimal.of(10).div(decimal.of(3), 4, decimal.Round.HalfEven)
    print(third)
    print(third * decimal.of(3))
    for m in [decimal.Round.Down, decimal.Round.Up, decimal.Round.Floor, decimal.Round.Ceiling, decimal.Round.HalfUp, decimal.Round.HalfDown, decimal.Round.HalfEven] {
        print("{m} {decimal.parse("2.5").unwrap().round(0, m)} {decimal.parse("-2.5").unwrap().round(0, m)} {decimal.parse("2.51").unwrap().round(0, m)}")
    }
    print(decimal.parse("1.500").unwrap().trim())
    print(decimal.parse("1.5e3").unwrap())
    print(decimal.parse("1,5").is_none())
    print(decimal.parse("-12.340").unwrap().scale())
    print(decimal.parse("1.10").unwrap() == decimal.parse("1.1").unwrap())
    print(decimal.parse("1.10").unwrap().pow(2))
}
```

```output
0.3
true
0.30000000000000004
1.649175
1.65
21.64
3.3333
9.9999
Down 2 -2 2
Up 3 -3 3
Floor 2 -3 2
Ceiling 3 -2 3
HalfUp 3 -3 3
HalfDown 2 -2 3
HalfEven 2 -2 3
1.5
1500
true
3
true
1.2100
```

## API

```
make     decimal.parse(s) -> Opt[Dec]   decimal.of(n)  decimal.from_int(n, scale)  decimal.from_parts(big, scale)   scale >= 0
read     d.scale()  d.unscaled() -> Big  d.sign()  is_zero()  is_neg()  abs()  trim()  to_float()  "{d}"  d.show()
exact    + - * and -d      the scale of a sum or difference is the larger scale, of a product the sum of the scales
round    d.round(scale, mode)     fewer digits drop by `mode`, more digits are zeros (exact)      d.to_big(mode) -> Big
divide   d.div(o, scale, mode)    the quotient with `scale` digits after the point, rounded once, o not zero
power    d.pow(e)   e >= 0, exact (scale times e)
compare  == != < <= > >=      by value: 1.10 == 1.1   (not Hash: the scale is part of what is shown)
```

- `decimal.Round`: `Down` (toward zero), `Up` (away from zero), `Floor`, `Ceiling`, `HalfUp` (a tie goes away from zero), `HalfDown` (toward zero), `HalfEven` (to the even digit, the banker's rule). The names and meanings are those of Python's `decimal` and Java's `BigDecimal`; the rounding of a quotient is done once, on the exact value (never twice).
- `show` writes exactly `scale` digits after the point (`1.10`, `0.00`, `-0.005`), never an exponent and never `-0`. `parse` reads `[+-]digits[.digits]` or `.digits` with an optional `e` exponent of at most six digits: the scale is the fraction digits less the exponent, at least 0 (`1.5e3` is `1500`, `25E-2` is `0.25`); spaces, `_`, `,`, `inf`, `NaN` are `none`.
- There is no `/` operator: a quotient has to say its scale and its mode. For many divisions in a row keep a few more digits than you show, then `round` once.
- A `Dec` is exact, so it also grows: `x.pow(50)` of a 10-digit number has 500 digits. Sums over a column of prices stay at the scale of the prices.
- `decimal.of_big(b)` wraps a `bigint.Big` (scale 0). `x.sqrt(scale, mode)` is the square root with `scale` digits, rounded by `mode` (a tie is possible: `2.25` at scale 0 is 1.5; `x` not negative). `decimal.pi(scale)` and `decimal.e(scale)` are correctly rounded to the nearest (20 guard digits). Checked against Python's `decimal` and an integer Chudnovsky in `compiler/tests/lib/decimal_more.sq`.
- `Float` conversion is `to_float` (the nearest double); there is no `from_float` (the digits of a double are not what a person wrote: `0.1` is 0.1000000000000000055...). Write `decimal.parse("0.1")`.
- Money: keep `unscaled` in cents with `from_int(cents, 2)` or parse the text; add and compare freely; `round(2, mode)` after a multiplication by a rate; split an amount with `div` and give the rest to the last part.
- JSON: a `Dec` (and a `Big`) is the string `show` writes, scale kept (`"-12.50"`); a JSON integer is read exactly, a JSON float is refused.

Checked against Python's `decimal` (sums, products, `quantize` in every mode) and `fractions` (quotients rounded by hand) over generated cases: `compiler/tests/bigint`.
