#!/usr/bin/env python3
"""Writes compiler/std/shape_ar_data.sq, the tables of `std.shape_ar` (9.815 step 2), deterministically.

    python gen_arabic.py            write compiler/std/shape_ar_data.sq
    python gen_arabic.py --check    print it (the test compares it with the file in the tree)
    python gen_arabic.py --report   the sizes of the tables
    SIQ_UCD=dir python gen_arabic.py --cross
                                    read the Unicode Character Database files too and exit 1 unless they say the same, code point by code point

Sources (nothing is downloaded): Perl's `unicore` (Unicode 16.0.0, `SIQ_UNICORE=dir`, as gen_break.py and gen_bidi.py read it): `To/Jt.pl` and
`To/Jg.pl` (Joining_Type and Joining_Group, which Perl derives from ArabicShaping.txt and the General_Category) and `CombiningClass.pl`;
Python's `unicodedata` (Unicode 15.0.0, the version of the combining classes of `std.unicode`) for the code points whose class is not the same in
16.0.0. `--cross` reads `ArabicShaping.txt` and `UnicodeData.txt` of the Unicode Character Database 16.0.0 in `SIQ_UCD` and applies the rules of the
header of the first: a listed code point has the type and group listed; one that is not listed is Transparent (T) when its General_Category is Mn,
Me or Cf, else Non_Joining (U) with the group No_Joining_Group. The script exits with status 77 when a source is missing or is not the version above
(a test then skips what needs it).
"""
import os
import sys
import unicodedata as ud

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import gen_break

ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
OUT = os.path.join(ROOT, "compiler", "std", "shape_ar_data.sq")
MAX = 0x110000
VERSION = "16.0.0"
PY_VERSION = "15.0.0"
# Joining_Type numbers (the order `std.shape_ar` documents): U 0, T 1, R 2, L 3, D 4, C 5.
JT = "UTRLDC"
# The groups the shaper names come first, then the others in the order of their first code point.
FIRST_GROUPS = ["No_Joining_Group", "Alef", "Lam", "Alaph", "Dalath_Rish"]
ALPHA = "".join(chr(35 + d if d < 57 else 36 + d) for d in range(64))


def enc(n, w):
    assert 0 <= n < 64**w, (n, w)
    out = []
    for _ in range(w):
        out.append(ALPHA[n & 63])
        n >>= 6
    return "".join(reversed(out))


def perl_table():
    """([type letter of each code point], [group name of each code point]) from Perl's Jt.pl and Jg.pl."""
    jt = gen_break.perl_array("Jt", "U")
    jg = gen_break.perl_array("Jg", "No_Joining_Group")
    assert set(jt) <= set(JT), set(jt)
    return jt, jg


def ccc_rows():
    d = gen_break.unicore_dir()
    lines = open(os.path.join(d, "CombiningClass.pl"), encoding="latin-1").read().split("\n")
    body = lines[lines.index("return <<'END';") + 1 : lines.index("END")]
    arr = [0] * MAX
    for l in body:
        f = l.split("\t")
        a = int(f[0], 16)
        for cp in range(a, (int(f[1], 16) if f[1] else a) + 1):
            arr[cp] = int(f[2])
    return arr


def ccc_overrides():
    """[(code point, class in 16.0.0)] where `std.unicode` (Unicode 15.0.0) has another class."""
    if ud.unidata_version != PY_VERSION:
        sys.stderr.write("Python has Unicode %s, the combining classes of std.unicode are %s\n" % (ud.unidata_version, PY_VERSION))
        sys.exit(77)
    c16 = ccc_rows()
    out = []
    for cp in range(MAX):
        if 0xD800 <= cp < 0xE000:
            continue
        if c16[cp] != ud.combining(chr(cp)):
            out.append((cp, c16[cp]))
    return out


def ucd_table():
    """The same two arrays from ArabicShaping.txt and UnicodeData.txt in `SIQ_UCD` (the rules of the file header)."""
    d = os.environ.get("SIQ_UCD")
    for name in ("ArabicShaping.txt", "UnicodeData.txt"):
        if not d or not os.path.exists(os.path.join(d, name)):
            sys.stderr.write("%s of the Unicode Character Database %s was not found (SIQ_UCD=dir names the directory)\n" % (name, VERSION))
            sys.exit(77)
    text = open(os.path.join(d, "ArabicShaping.txt"), encoding="utf-8").read()
    if "ArabicShaping-%s.txt" % VERSION not in text.split("\n", 1)[0]:
        sys.stderr.write("ArabicShaping.txt is not Unicode %s\n" % VERSION)
        sys.exit(77)
    lst = {}
    for line in text.split("\n"):
        line = line.split("#")[0].strip()
        if not line:
            continue
        f = [x.strip() for x in line.split(";")]
        assert len(f) == 4 and f[2] in JT, line
        cp = int(f[0], 16)
        assert cp not in lst
        g = f[3] if "_" in f[3] else "_".join(w.capitalize() for w in f[3].split())
        lst[cp] = (f[2], g)
    cat = ["Cn"] * MAX
    first = None
    for line in open(os.path.join(d, "UnicodeData.txt"), encoding="utf-8"):
        x = line.split(";")
        cp = int(x[0], 16)
        if x[1].endswith(", First>"):
            first = cp
        elif x[1].endswith(", Last>"):
            for c in range(first, cp + 1):
                cat[c] = x[2]
        else:
            cat[cp] = x[2]
    jt = []
    jg = []
    for c in range(MAX):
        if c in lst:
            jt.append(lst[c][0])
            jg.append(lst[c][1])
        elif cat[c] in ("Mn", "Me", "Cf"):
            jt.append("T")
            jg.append("No_Joining_Group")
        else:
            jt.append("U")
            jg.append("No_Joining_Group")
    return jt, jg


def group_order(jg):
    names = list(FIRST_GROUPS)
    for c in range(MAX):
        if jg[c] not in names:
            names.append(jg[c])
    assert len(names) * 8 <= 64 * 64
    return names


def build():
    jt, jg = perl_table()
    names = group_order(jg)
    runs = [c for c in range(MAX) if c == 0 or (jt[c], jg[c]) != (jt[c - 1], jg[c - 1])]
    text = "".join(enc(s, 4) + enc(names.index(jg[s]) * 8 + JT.index(jt[s]), 2) for s in runs)
    ov = ccc_overrides()
    otext = "".join(enc(cp, 4) + enc(v, 2) for cp, v in ov)
    out = []
    out.append("// The tables of `std.shape_ar` (9.815 step 2), written by compiler/tests/unicode/tools/gen_arabic.py: do not edit; run the script.")
    out.append("// Unicode %s from Perl's unicore (Joining_Type and Joining_Group, which it derives from ArabicShaping.txt and the General_Category; the generator's" % VERSION)
    out.append("// `--cross` reads the files themselves and compares) and the combining classes of the marks Unicode %s added to `std.unicode`'s %s." % (VERSION, PY_VERSION))
    out.append("// Each table is a text of fixed-size records of digits in base 64 (the characters `#` to `[` and `]` to `c`, most significant first); a function")
    out.append("// returns it, so a program that does not call it carries nothing.")
    out.append("/// The Unicode version of the joining table.")
    out.append("pub fn version()->Str{")
    out.append('"%s"' % VERSION)
    out.append("}")
    out.append("/// The names of the joining groups, in the order of the group numbers (0 is No_Joining_Group).")
    out.append("pub fn group_names()->Str{")
    out.append('"%s"' % " ".join(names))
    out.append("}")
    out.append("/// Joining_Type and Joining_Group: records of 6 digits (start, 8 * group + type; the types U 0, T 1, R 2, L 3, D 4, C 5), the last start at or below the code point decides (%d records)." % len(runs))
    out.append("pub fn joining()->Str{")
    out.append('"%s"' % text)
    out.append("}")
    out.append("/// The combining class in Unicode %s of the code points whose class `std.unicode` (Unicode %s) does not know: records of 6 digits (code point, class), sorted (%d records)." % (VERSION, PY_VERSION, len(ov)))
    out.append("pub fn ccc_new()->Str{")
    out.append('"%s"' % otext)
    out.append("}")
    return "\n".join(out) + "\n", [("joining", len(runs), len(text)), ("ccc_new", len(ov), len(otext))]


def cross():
    pj, pg = perl_table()
    uj, ug = ucd_table()
    bad = 0
    for c in range(MAX):
        if pj[c] != uj[c] or pg[c] != ug[c]:
            bad += 1
            if bad <= 20:
                sys.stderr.write("U+%04X: perl %s %s, ArabicShaping.txt %s %s\n" % (c, pj[c], pg[c], uj[c], ug[c]))
    print("cross: %d code points differ" % bad)
    sys.exit(1 if bad else 0)


def main():
    if "--cross" in sys.argv:
        cross()
    text, sizes = build()
    if "--report" in sys.argv:
        for name, n, size in sizes:
            print("%-8s %5d records %6d bytes" % (name, n, size))
        print("file", len(text))
        return
    if "--check" in sys.argv:
        sys.stdout.write(text)
        return
    with open(OUT, "w", newline="\n", encoding="ascii") as f:
        f.write(text)
    print("wrote", OUT, len(text), "bytes")


if __name__ == "__main__":
    main()
