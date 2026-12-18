#!/usr/bin/env python3
"""The lines `src/main.sq` prints for the properties of 6.6c1, read from the sources of the tables on their own (the independent check of the
reader and of the lookups in `std.unicode`; the sources are those of gen_break.py: the cargo registry's unicode-segmentation 1.13.3 and Perl's
unicore).

    python golden_break.py [quick]

Prints the tags wb sb lb alpha script numeric (every code point, blocks of 65536) and wtest, stest (the official word and sentence break tests
of Unicode 17.0.0 as the crate carries them: the hash of the sizes the tests say). Exits with 77 when a source is missing or not the version.
"""
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import breaktest
import gen_break as gb

quick = "quick" in sys.argv
stride = 64 if quick else 1
M64 = (1 << 64) - 1


def fnv(s):
    h = 0xCBF29CE484222325
    for b in s.encode("utf-8"):
        h = ((h ^ b) * 0x100000001B3) & M64
    return h - (1 << 64) if h >= 1 << 63 else h


def blocks(tag, f):
    for b in range(17):
        parts = []
        for cp in range(b * 65536, b * 65536 + 65536):
            if cp % stride == 0 and not (0xD800 <= cp <= 0xDFFF):
                parts.append(f(cp))
        print("%s %d %d" % (tag, b, fnv("".join(parts))))


wb = gb.crate_array("word", "WC", gb.WORD_NAMES)
blocks("wb", lambda cp: gb.WORD_NAMES[wb[cp]] + ",")
sb = gb.crate_array("sentence", "SC", gb.SENT_NAMES)
blocks("sb", lambda cp: gb.SENT_NAMES[sb[cp]] + ",")
lb = gb.perl_array("Lb", "XX")
blocks("lb", lambda cp: lb[cp] + ",")
# Alphabetic: the ranges of the crate
import re

m = re.search(r"const Alphabetic_table: &\[\(char, char\)\] = &\[(.*?)\];", gb.crate_text(), re.S)
alpha = bytearray(gb.MAX)
for a, b in re.findall(r"\('\\u\{([0-9a-f]+)\}',\s*'\\u\{([0-9a-f]+)\}'\)", m.group(1)):
    for cp in range(int(a, 16), int(b, 16) + 1):
        alpha[cp] = 1
blocks("alpha", lambda cp: str(alpha[cp]))
sc = gb.perl_array("Sc", "Unknown")
blocks("script", lambda cp: sc[cp] + ",")
nv = {}
for a, b, v in gb.perl_rows("Nv"):
    for cp in range(a, b + 1):
        if "/" in v:
            n, d = v.split("/")
        else:
            n, d = str(int(v) + (cp - a)), "1"
        nv[cp] = "%s/%s," % (n, d)
blocks("numeric", lambda cp: nv.get(cp, "-"))
for tag, kind in (("wtest", "word"), ("stest", "sentence")):
    parts = []
    for s, sizes in breaktest.tests(kind):
        parts.append("".join("%d," % n for n in sizes) + "/")
    print("%s 0 %d" % (tag, fnv("".join(parts))))
