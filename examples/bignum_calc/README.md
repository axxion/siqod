# bignum_calc

An arbitrary-precision calculator: `fact N` (bigint.Big factorial), `pow BASE EXP`, `div NUM DEN DIGITS` (decimal.Dec division with six rounding modes), and `sqrt2 DIGITS` / `e DIGITS` from continued fractions whose convergents are exact `Big` ratios.
Run it with `siq run -- fact 20`, `siq run -- div 1 7 30`, `siq run -- e 50`, and so on.
Tests check known values: 20!, 100! (158 digits, 24 decimal zeros, 97 trailing zero bits), 2^100, 2^100 mod 1000, 1/7 to 30 digits, every rounding mode, the 3363/2378 convergent of sqrt(2), the 1457/536 convergent of e, and 40-digit prefixes of both constants.
