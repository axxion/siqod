#!/usr/bin/env python3
"""Writes decimal strings of every shape the float parser has a path for, each with the 64 bits Python's float() gives it.

    python gen_floats.py COUNT SEED OUT      one line per string: "TEXT BITS" (BITS in hex), or "TEXT none" when float() refuses it

`compiler/tests/parsefloat/cases.txt` is its output for 6000 strings (seed 1) after the named cases below; the program
`compiler/tests/parsefloat/src/check.sq` reads such a file and compares `Str.parse_float` with the bits. For a long run:
`python gen_floats.py 10000000 7 big.txt` and `siq run check.sq -- big.txt` (native: `siq build`).
"""
import random
from fractions import Fraction
import struct
import sys

NAMED = [
    "0", "-0", "+0", "0.0", "-0.0", "00012", "1", "-1", "+1", ".5", "5.", "-.5", "1e5", "1E5", "1e+5", "1e-5", "1.5e3",
    "3.141592653589793", "-0.000123456789", "123456.7890123", "6.02214076e23", "-9.80665e-1", "42.0", "0.5",
    "1.618033988749895", "9007199254740992", "9007199254740993", "9007199254740991", "9007199254740995",
    "1e22", "1e23", "1e-22", "1e-23", "123456789012345678", "0.1", "0.2", "0.3", "2.2250738585072014e-308",
    "2.2250738585072011e-308", "4.9406564584124654e-324", "2.4703282292062327e-324", "2.4703282292062328e-324",
    "1.7976931348623157e308", "1.7976931348623158e308", "1.7976931348623159e308", "1e308", "1e309", "1e400", "-1e400",
    "1e-400", "-1e-400", "1e-324", "5e-324", "1e999999999", "1e-999999999", "0e999999", "0.000000000000000000001e22",
    "inf", "-inf", "Infinity", "nan", "NaN", "infinity", "", "-", "+", ".", "e5", "1e", "1e+", "1e-", "1.2.3", "1,5", "0x10",
     "--1", "+-1", "1e5e5", "4.35", "4.349999999999999", "0.30000000000000004", "8.41e21",
    "7.038531e-26", "2e-323", "1e-323", "3e-324", "2.5e-324", "1.00000000000000011102230246251565404236316680908203125",
    "1.00000000000000011102230246251565404236316680908203124", "1.00000000000000011102230246251565404236316680908203126",
    "9007199254740993.0000000000000000000000000000001", "5e22", "5e-22", "5e23", "9.5e22", "1.4e-45", "3.4028235e38",
]


def bits(x):
    return struct.unpack("<Q", struct.pack("<d", x))[0]


def digits(rng, n):
    return "".join(rng.choice("0123456789") for _ in range(n))


def shape(rng):
    k = rng.randrange(12)
    sign = rng.choice(["", "", "-", "+"])
    if k == 0:  # short integers
        return sign + str(rng.randrange(10 ** rng.randrange(1, 19)))
    if k == 1:  # up to 15 digits with a point
        d = digits(rng, rng.randrange(1, 16))
        p = rng.randrange(len(d) + 1)
        return sign + d[:p] + "." + d[p:]
    if k == 2:  # the exact fast path: mantissa below 2^53, exponent within 22
        return sign + str(rng.randrange(2 ** 53)) + "e" + str(rng.randrange(-22, 23))
    if k == 3:  # 16 to 25 digits
        d = digits(rng, rng.randrange(16, 26))
        p = rng.randrange(len(d) + 1)
        return sign + d[:p] + "." + d[p:] + rng.choice(["", "e" + str(rng.randrange(-30, 31))])
    if k == 4:  # big and small exponents
        return sign + digits(rng, rng.randrange(1, 18)) + "." + digits(rng, rng.randrange(1, 18)) + "e" + str(rng.randrange(-340, 320))
    if k == 5:  # the neighbourhood of the subnormals
        return sign + digits(rng, rng.randrange(1, 20)) + "e-" + str(rng.randrange(300, 330))
    if k == 6:  # decimal text of a random double (round trip) and of its neighbours
        x = struct.unpack("<d", struct.pack("<Q", rng.getrandbits(64)))[0]
        if x != x or x in (float("inf"), float("-inf")):
            return "1"
        return sign + repr(abs(x))
    if k == 7:  # halfway between two doubles, with a digit more or less
        x = struct.unpack("<d", struct.pack("<Q", rng.getrandbits(63) % (0x7FE << 52)))[0]
        y = struct.unpack("<d", struct.pack("<Q", bits(x) + 1))[0]
        mid = (Fraction(x) + Fraction(y)) / 2
        num, den = mid.numerator, mid.denominator
        # the exact decimal expansion of the midpoint (den is a power of two, so n / 2^k = n * 5^k / 10^k ends)
        e10 = 0
        while den != 1:
            num *= 5
            den //= 2
            e10 -= 1
        t = str(num)
        cut = rng.choice([0, 0, 1, -1])
        if cut == 1:
            t = t + "1"
            e10 -= 1
        elif cut == -1:
            t = str(num - 1)
        return sign + t + "e" + str(e10)
    if k == 8:  # long runs of zeros and nines
        return sign + rng.choice(["9", "0", "1"]) * rng.randrange(1, 40) + "." + rng.choice(["9", "0", "1"]) * rng.randrange(1, 40) + "e" + str(rng.randrange(-20, 21))
    if k == 9:  # leading zeros, trailing zeros
        return sign + "0" * rng.randrange(1, 30) + digits(rng, rng.randrange(1, 10)) + "." + digits(rng, rng.randrange(0, 10)) + "0" * rng.randrange(0, 30)
    if k == 10:  # exponent forms
        return sign + digits(rng, rng.randrange(1, 10)) + rng.choice(["e", "E"]) + rng.choice(["", "+", "-"]) + str(rng.randrange(0, 10 ** rng.randrange(1, 12)))
    return sign + digits(rng, rng.randrange(0, 5)) + "." + digits(rng, rng.randrange(0, 5)) + rng.choice(["", "e1", "e-1"])


def line(text):
    try:
        if text.strip() != text or text == "" or "_" in text or any(c.isspace() for c in text) or not text.isascii() or text.lower().lstrip("+-") in ("inf", "infinity", "nan"):
            return text + " none"
        return "%s %016x" % (text, bits(float(text)))
    except ValueError:
        return text + " none"


def main():
    count, seed, out = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3]
    rng = random.Random(seed)
    with open(out, "w", newline="\n") as f:
        for t in NAMED:
            f.write(line(t).replace("\n", "") + "\n" if t != "" else "<empty> none\n")
        for _ in range(count):
            f.write(line(shape(rng)) + "\n")


if __name__ == "__main__":
    main()
