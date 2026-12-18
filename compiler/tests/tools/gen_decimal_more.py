#!/usr/bin/env python3
"""Writes tests/lib/decimal_more.sq: the golden data of `Dec.sqrt`, `decimal.pi` and `decimal.e` (9.539), computed independently of the library.

sqrt: Python's `decimal` square root truncated at 600 digits (toward zero), then rounded by each of the seven modes (a tie cannot arise from the
truncated root of a non-square; a square is exact).  pi: Chudnovsky's series in integers (not Machin's formula, which the library uses), rounded half
even; the scales 761 to 768 sit at the run of six 9s of the Feynman point, where a missing guard digit would show.  e: `Decimal.exp`.
Run:  python3 compiler/tests/tools/gen_decimal_more.py > compiler/tests/lib/decimal_more.sq
"""
import decimal
from decimal import Decimal, Context
from math import isqrt

MODES = {'Down': decimal.ROUND_DOWN, 'Up': decimal.ROUND_UP, 'Floor': decimal.ROUND_FLOOR, 'Ceiling': decimal.ROUND_CEILING,
         'HalfUp': decimal.ROUND_HALF_UP, 'HalfDown': decimal.ROUND_HALF_DOWN, 'HalfEven': decimal.ROUND_HALF_EVEN}
BIG = Context(prec=2000)

def sqrt(x, scale, mode):
    r = Decimal(x).sqrt(Context(prec=600, rounding=decimal.ROUND_DOWN))
    return str(r.quantize(Decimal(1).scaleb(-scale), rounding=MODES[mode], context=Context(prec=700)))

def pi_scaled(digits):
    P = digits + 30
    one = 10 ** P
    def bs(a, b):
        if b - a == 1:
            pab = qab = 1 if a == 0 else None
            if a != 0:
                pab = (6 * a - 5) * (2 * a - 1) * (6 * a - 1)
                qab = a * a * a * 10939058860032000
            tab = pab * (13591409 + 545140134 * a)
            return pab, qab, -tab if a & 1 else tab
        m = (a + b) // 2
        p1, q1, t1 = bs(a, m)
        p2, q2, t2 = bs(m, b)
        return p1 * p2, q1 * q2, q2 * t1 + p1 * t2
    n = digits // 14 + 3
    _, q, t = bs(0, n)
    return (426880 * isqrt(10005 * one * one) * q) // t, P

def round_half_even(v, P, scale):
    d = 10 ** (P - scale)
    q, r = divmod(v, d)
    if 2 * r > d or (2 * r == d and q % 2 == 1):
        q += 1
    s = str(q).rjust(scale + 1, '0')
    return s[:-scale] + '.' + s[-scale:] if scale else s

CASES = [("2", 0), ("2", 10), ("0.25", 1), ("0.25", 0), ("2.25", 0), ("2.25", 1), ("6.25", 0), ("1.5", 5), ("0", 3), ("10", 3), ("0.0001", 2),
         ("0.0001", 5), ("123456789.123456789", 6), ("1000000", 2), ("2.5", 0), ("0.5", 0), ("99.99", 1), ("7", 30), ("16.00", 1)]
pi, P = pi_scaled(900)
decimal.getcontext().prec = 1000
E = Decimal(1).exp()
roots = [f'("{x}",{sc},"{m}","{sqrt(x, sc, m)}")' for x, sc in CASES for m in MODES]
consts = []
for sc in [0, 1, 2, 5, 10, 50, 100, 760, 761, 762, 763, 766, 767, 768]:
    consts.append(f'("pi",{sc},"{round_half_even(pi, P, sc)}")')
for sc in [0, 1, 2, 5, 10, 50, 100]:
    consts.append(f'("e",{sc},"{E.quantize(Decimal(1).scaleb(-sc), rounding=decimal.ROUND_HALF_EVEN, context=Context(prec=1500))}")')
print('''use std.bigint
use std.decimal
// 9.539: `Dec.sqrt`, `decimal.pi`, `decimal.e` and `decimal.of_big` against an independent computation. The data is written by
// `compiler/tests/tools/gen_decimal_more.py` (Python's `decimal` for the roots in every mode and for e, Chudnovsky's series in integers for pi,
// including the scales 761 to 768 at the run of six 9s); do not edit it by hand.
fn round_of(name:Str)->decimal.Round{
match name{
"Down"=>decimal.Round.Down
"Up"=>decimal.Round.Up
"Floor"=>decimal.Round.Floor
"Ceiling"=>decimal.Round.Ceiling
"HalfUp"=>decimal.Round.HalfUp
"HalfDown"=>decimal.Round.HalfDown
_=>decimal.Round.HalfEven
}
}
fn roots()->List[(Str,Int,Str,Str)]{
[''')
print(',\n'.join(roots))
print(''']
}
fn constants()->List[(Str,Int,Str)]{
[''')
print(',\n'.join(consts))
print(''']
}
test"square roots in every mode"{
for c in roots(){
let got=decimal.parse(c.0).unwrap().sqrt(c.1,round_of(c.2))
assert "{got}"==c.3,"sqrt({c.0}, {c.1}, {c.2})"
}
}
test"pi and e"{
for c in constants(){
let got=if c.0=="pi"{decimal.pi(c.1)}else{decimal.e(c.1)}
assert "{got}"==c.2,"{c.0} {c.1}"
}
}
test"of_big and the scale"{
let big=bigint.of(10).pow(30)+bigint.of(7)
let d=decimal.of_big(big)
assert d.scale()==0
assert "{d}"=="1000000000000000000000000000007"
assert "{d.div(decimal.of(8),3,decimal.Round.HalfEven)}"=="125000000000000000000000000000.875"
assert decimal.pi(0)==decimal.of(3)
assert decimal.of_big(bigint.of(0)).sqrt(4,decimal.Round.Up).is_zero()
}''')
