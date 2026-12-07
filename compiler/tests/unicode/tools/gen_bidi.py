#!/usr/bin/env python3
"""Sources and tables of 6.6c4 for gen_unicode.py: Bidi_Class, Bidi_Paired_Bracket (with its type) and Bidi_Mirroring_Glyph.

They come from Perl's `unicore/To` tables (Unicode 16.0.0, `SIQ_UNICORE=dir`), the same files as the line break and script tables of
gen_break.py; nothing is downloaded. Python's `unicodedata` (15.0.0) has the class and `mirrored()` and is the second reading in
`golden_bidi.py`; the Rust crate `unicode-bidi` 0.3.18 (Unicode 16.0.0) is a third, independent one (`tools/bidi_oracle`).
The functions exit with status 77 when the source is missing or is not the version above.
"""
import gen_break

MAX = gen_break.MAX
BIDI_NAMES = "L R AL EN ES ET AN CS NSM BN B S WS ON LRE LRO RLE RLO PDF LRI RLI FSI PDI".split()


def bidi_array():
    return gen_break.perl_array("Bc", "L")


def pairs():
    """{code point: the other bracket} and {code point: 'O' or 'C'} of Bidi_Paired_Bracket and its type."""
    bpb = {a: int(v, 16) for a, b, v in gen_break.perl_rows("Bpb")}
    bpt = {a: v for a, b, v in gen_break.perl_rows("Bpt")}
    assert set(bpb) == set(bpt) and set(bpt.values()) == {"O", "C"}
    return bpb, bpt


def mirrors():
    return {a: int(v, 16) for a, b, v in gen_break.perl_rows("Bmg")}


def tables(enc):
    """[(name, doc, text, count)] of the 6.6c4 tables."""
    items = []
    names = [BIDI_NAMES.index(v) for v in bidi_array()]
    rs = gen_break.ranges_of(names)
    items.append(("bidi", "Bidi_Class (Unicode 16.0.0) of UAX #9, the index into `bidi_names`: records of 5 digits (start, class); the unassigned code points have the class of their block.",
                  "".join(enc(s, 4) + enc(v, 1) for s, v in rs), len(rs)))
    bpb, bpt = pairs()
    t = "".join(enc(cp, 4) + enc(bpb[cp], 4) + enc(1 if bpt[cp] == "O" else 2, 1) for cp in sorted(bpb))
    items.append(("bidi_bracket", "Bidi_Paired_Bracket and its type (Unicode 16.0.0): records of 9 digits (code point, the other bracket, 1 for an opening and 2 for a closing one) sorted by code point.", t, len(bpb)))
    m = mirrors()
    t = "".join(enc(cp, 4) + enc(m[cp], 4) for cp in sorted(m))
    items.append(("bidi_mirror", "Bidi_Mirroring_Glyph (Unicode 16.0.0): records of 8 digits (code point, its mirror image) sorted by code point.", t, len(m)))
    return items
