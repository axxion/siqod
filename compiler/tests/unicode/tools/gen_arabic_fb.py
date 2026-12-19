#!/usr/bin/env python3
"""Prints the table of the Presentation Forms that `std.shape_ar` uses for the joining of a font that has no form features (`fb_table` in `compiler/std/shape_ar.sq`): records of five
numbers of four hexadecimal digits, the letter (U+0621 to U+06D3) and its isolated, initial, medial and final form (0 for none), from the decompositions of the code points of
U+FB50 to U+FDFF and U+FE70 to U+FEFF that name one of `<isolated> <initial> <medial> <final>` and one letter. The data is Python's `unicodedata`; with `SIQ_UCD=dir` (the Unicode
Character Database 16.0.0) the table is also compared with UnicodeData.txt and the script exits 1 when they differ. The test `the_presentation_forms_are_what_the_generator_prints`
compares the output with the file. Usage: gen_arabic_fb.py [--check]"""
import os
import sys
import unicodedata

FORMS = {"<isolated>": 0, "<initial>": 1, "<medial>": 2, "<final>": 3}


def table(decomposition):
    t = {}
    for cp in list(range(0xFB50, 0xFE00)) + list(range(0xFE70, 0xFF00)):
        d = decomposition(cp).split()
        if len(d) == 2 and d[0] in FORMS:
            b = int(d[1], 16)
            if 0x621 <= b <= 0x6D3:
                t.setdefault(b, [0, 0, 0, 0])[FORMS[d[0]]] = cp
    return "".join("%04X%04X%04X%04X%04X" % ((b,) + tuple(v)) for b, v in sorted(t.items()))


def main():
    out = table(lambda cp: unicodedata.decomposition(chr(cp)))
    ucd = os.environ.get("SIQ_UCD")
    if ucd and os.path.exists(os.path.join(ucd, "UnicodeData.txt")):
        dec = {}
        for line in open(os.path.join(ucd, "UnicodeData.txt"), encoding="utf-8"):
            x = line.split(";")
            dec[int(x[0], 16)] = x[5]
        if table(lambda cp: dec.get(cp, "")) != out:
            sys.stderr.write("the table differs from UnicodeData.txt of the given directory\n")
            sys.exit(1)
    sys.stdout.write(out + "\n")


if __name__ == "__main__":
    main()
