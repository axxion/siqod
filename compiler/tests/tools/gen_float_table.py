#!/usr/bin/env python3
"""The table of `Float.to_string` and `Str.parse_float` (compiler/std/core.sq, `float_powers`): 126-bit approximations of powers of ten.

For k in -324..342 the entry is g(k) = floor(10^-k * 2^(125 - L)) + 1 with L = floor(-k * log2(10)), a number of 126 bits
(2^125 <= g < 2^126), written as two words of 63 bits (high, low) in 11 characters each of base 64 (the character with the
code 48 + digit, so `0` to `o`; a backslash is written `\\\\` in the Siqod text). These are the numbers of Raffaello
Giulietti's "The Schubfach way to render doubles" (the method behind Java's Double.toString), re-derived here with exact integers.
The formatting of a Float or F32 uses k from -324 to 292 (the decimal exponent of the digits); the parsing of a decimal of 18 digits (longer ones are cut and compared with their successor)
(Eisel-Lemire, as Lemire's "Number parsing at a gigabyte per second") uses 10^q for q from -342 to 308, that is k = -q from -308 to 342.

    python compiler/tests/tools/gen_float_table.py            print the function that goes into core.sq
    python compiler/tests/tools/gen_float_table.py --check    check core.sq (and the three index formulas) against exact arithmetic

The checks: the formulas flog10pow2, flog10threeQuartersPow2 and flog2pow10 of the library against exact integer arithmetic for
every exponent they are used with, the range of k for every binary exponent of Float and F32, and the table in core.sq.
"""
import sys, os

K_MIN, K_MAX = -324, 342


def flog2pow10_exact(e):
    """floor(e * log2(10)): the largest L with 2^L <= 10^e."""
    if e >= 0:
        return (10 ** e).bit_length() - 1
    # 2^L <= 10^-n  <=>  2^-L >= 10^n  <=>  -L >= bitlen(10^n - 1)
    return -((10 ** (-e) - 1).bit_length())


def flog10pow2_exact(q):
    """floor(q * log10(2)): the largest k with 10^k <= 2^q."""
    if q >= 0:
        return len(str(1 << q)) - 1
    d = 1 << (-q)
    # 10^k <= 1/d  <=>  10^-k >= d  <=>  -k >= number of digits of d - 1
    return -len(str(d - 1))


def flog10_three_quarters_pow2_exact(q):
    """floor(log10(3/4 * 2^q)): the largest k with 4 * 10^k <= 3 * 2^q."""
    if q >= 2:
        return len(str(3 * (1 << (q - 2)))) - 1
    d = 1 << (2 - q)
    if 3 >= d:
        return 0
    k = -1
    while 3 * 10 ** (-k) < d:
        k -= 1
    return k


def entry(k):
    """g(k) = floor(10^-k * 2^(125 - L)) + 1, L = floor(-k log2(10))."""
    sh = 125 - flog2pow10_exact(-k)
    if k <= 0:
        p = 10 ** (-k)
        g = (p << sh) if sh >= 0 else (p >> -sh)
    else:
        g = (1 << sh) // (10 ** k)
    return g + 1


def b64(x):
    s = ""
    for i in range(10, -1, -1):
        d = (x >> (6 * i)) & 63
        s += chr(48 + d)
    return s


def table_text():
    out = []
    for k in range(K_MIN, K_MAX + 1):
        g = entry(k)
        assert (1 << 125) <= g < (1 << 126), k
        hi, lo = g >> 63, g & ((1 << 63) - 1)
        out.append(b64(hi) + b64(lo))
    return "".join(out)


def siq_literal(t):
    return t.replace("\\", "\\\\")


def function_text():
    t = table_text()
    return ("/// 126-bit approximations g(k) of 10^-k for k from -324 to 342, 22 characters each: two words of 63 bits (the upper\n"
            "/// first) in base 64 (the character is 48 plus the digit). Written by compiler/tests/tools/gen_float_table.py.\n"
            "fn float_powers()->Str{\n\"" + siq_literal(t) + "\"\n}\n")


def formulas_check():
    for q in range(-1100, 1100):
        assert (q * 661971961083) >> 41 == flog10pow2_exact(q), ("flog10pow2", q)
        assert (q * 661971961083 - 274743187321) >> 41 == flog10_three_quarters_pow2_exact(q), ("flog10_3/4", q)
    for e in range(-400, 400):
        assert (e * 913124641741) >> 38 == flog2pow10_exact(e), ("flog2pow10", e)
    # the exponents of Float (q from -1074 to 971, the irregular case from -1073) and of F32 (-149 to 104)
    for q in list(range(-1074, 972)) + list(range(-149, 105)):
        for k in ((q * 661971961083) >> 41, (q * 661971961083 - 274743187321) >> 41):
            assert K_MIN <= k <= K_MAX, (q, k)
            h = q + ((-k * 913124641741) >> 38) + 2
            assert 1 <= h <= 7, (q, k, h)
    print("formulas: ok")


def main():
    if "--check" in sys.argv:
        formulas_check()
        here = os.path.dirname(os.path.abspath(__file__))
        core = os.path.join(here, "..", "..", "std", "core.sq")
        text = open(core, encoding="utf-8").read()
        want = function_text()
        assert want in text, "the table in compiler/std/core.sq differs from the generated one"
        print("table: ok (%d entries)" % (K_MAX - K_MIN + 1))
    else:
        sys.stdout.write(function_text())


main()
