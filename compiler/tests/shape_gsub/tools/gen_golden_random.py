#!/usr/bin/env python3
"""Seeded random Arabic strings (letters of U+0628 to U+064A, tatweel, marks, now and then ZWJ, ZWNJ, a space or a Latin letter) shaped by the reference shaper on the two faces, for the test `random strings` of
`src/font_cases.sq` (`SIQ_ARABIC_GOLDEN3=file`). Each string is shaped with the default features and with each of `curs`, `kern`, `mark`, `mkmk` switched off, so that the positioning stages of the two faces are
checked alone also where the supplied corpus never reaches them (the cursive lookup of the naskh face joins glyphs that no sentence of that corpus has). Lines: `font <TAB> code points <TAB> feature switched off or - <TAB>
glyph ids <TAB> clusters <TAB> x advances <TAB> y advances <TAB> x offsets <TAB> y offsets` (decimal, spaces, logical order, cluster level 0). Usage: gen_golden_random.py fontdir count seed > golden3.tsv"""
import random
import sys

import uharfbuzz as hb


def main():
    fontdir, count, seed = sys.argv[1], int(sys.argv[2]), int(sys.argv[3])
    sys.stdout.reconfigure(newline="\n")
    faces = []
    for name in ("Amiri-Regular.ttf", "NotoSansArabic-Variable.ttf"):
        faces.append((name, hb.Font(hb.Face(hb.Blob.from_file_path(fontdir + "/" + name)))))
    rnd = random.Random(seed)
    letters = list(range(0x628, 0x64B)) + [0x640]
    marks = [0x64B, 0x64C, 0x64D, 0x64E, 0x64F, 0x650, 0x651, 0x652, 0x670]
    other = [0x200C, 0x200D, 0x20, 0x41, 0x56, 0x31]
    for _ in range(count):
        t = []
        for _ in range(rnd.randint(1, 9)):
            r = rnd.random()
            t.append(rnd.choice(letters) if r < 0.8 else rnd.choice(other))
            while rnd.random() < 0.3:
                t.append(rnd.choice(marks))
        for name, font in faces:
            for off in (None, "curs", "kern", "mark", "mkmk"):
                buf = hb.Buffer()
                buf.add_str("".join(map(chr, t)))
                buf.direction = "rtl"
                buf.script = "Arab"
                buf.cluster_level = hb.BufferClusterLevel.MONOTONE_GRAPHEMES
                hb.shape(font, buf, {off: False} if off else {})
                gi, gp = buf.glyph_infos[::-1], buf.glyph_positions[::-1]
                cols = [[i.codepoint for i in gi], [i.cluster for i in gi], [p.x_advance for p in gp], [p.y_advance for p in gp], [p.x_offset for p in gp], [p.y_offset for p in gp]]
                print("\t".join([name, " ".join(map(str, t)), off or "-"] + [" ".join(map(str, c)) for c in cols]))


if __name__ == "__main__":
    main()
