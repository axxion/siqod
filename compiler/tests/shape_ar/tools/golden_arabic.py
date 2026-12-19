#!/usr/bin/env python3
"""Prints the `joining` lines of `src/main.sq` (`quick` for `expected_quick.txt`) from ArabicShaping.txt and UnicodeData.txt of the Unicode Character
Database 16.0.0 (`SIQ_UCD=dir`), by the rules of the header of the first: a listed code point has the type and group listed; one that is not
listed is Transparent when its General_Category is Mn, Me or Cf, else Non_Joining. The groups are numbered as `gen_arabic.py` numbers them.
Exits with status 77 when the files are not there (a test then skips the comparison)."""
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", "..", "unicode", "tools"))
import gen_arabic  # noqa: E402

quick = "quick" in sys.argv
stride = 64 if quick else 1
jt, jg = gen_arabic.ucd_table()
names = gen_arabic.group_order(jg)
for b in range(17):
    h = 7
    end = 0x110000 if b == 16 else b * 65536 + 65536
    c = b * 65536
    while c < end:
        h = (h * 131 + (names.index(jg[c]) * 8 + gen_arabic.JT.index(jt[c]))) % 1000000007
        c += stride
    print("joining %d %d" % (b, h))
