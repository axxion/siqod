#!/usr/bin/env python3
"""Writes compiler/std/unicode_data.sq, the tables of `std.unicode` (6.6c), deterministically.

    python gen_unicode.py            write compiler/std/unicode_data.sq
    python gen_unicode.py --check    print it (the test compares it with the file in the tree)
    python gen_unicode.py --report   the sizes of the tables

Sources (no file of the Unicode Character Database is read or downloaded):
  * Python's `unicodedata` (Unicode 15.0.0): general category, canonical combining class, decompositions, `decimal`, East Asian Width,
    and, through `str.upper/lower/title/casefold` and probes of `str.lower`/`str.title`, the case mappings and the Cased and
    Case_Ignorable properties exactly as CPython uses them. Composition exclusions are measured: a canonical pair composes if
    `NFC(c) == c`.
  * node's `Intl.Segmenter` (ICU 78.3, Unicode 17.0) through probe_gcb.mjs: Grapheme_Cluster_Break, Extended_Pictographic and
    Indic_Conjunct_Break, since Python has none of them (each code point is classified by what the segmenter does with it next to
    an ordinary letter, a Hangul vowel, a virama and an emoji pair; the code points Unicode 15.0 leaves unassigned are included).
  * 6.6c4: Bidi_Class, the paired brackets and the mirroring glyphs come from Perl's `unicore` too (16.0.0): see gen_bidi.py.
  * 6.6c1: the word, sentence and line break classes, Alphabetic, Script and Numeric_Value come from files that are on the machine
    already (the cargo registry's `unicode-segmentation` 1.13.3, Unicode 17.0.0, and Perl's `unicore`, 16.0.0): see gen_break.py.
The script stops with status 77 when one of the sources is not the version above or is missing.
"""
import os
import subprocess
import sys
import unicodedata as ud

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_break
import gen_bidi

PY_VERSION = "15.0.0"
NODE_ICU = "78.3 17.0"
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, "..", "..", "..", ".."))
OUT = os.path.join(ROOT, "compiler", "std", "unicode_data.sq")
MAX = 0x110000

# Digits: 64 printable ASCII characters that are neither `"`, `\`, `{` nor `}` (35 to 91 and 93 to 99).
ALPHA = "".join(chr(35 + d if d < 57 else 36 + d) for d in range(64))


def enc(n, w):
    assert 0 <= n < 64**w, (n, w)
    out = []
    for _ in range(w):
        out.append(ALPHA[n & 63])
        n >>= 6
    return "".join(reversed(out))


def is_surrogate(cp):
    return 0xD800 <= cp < 0xE000


CATS = "Cc Cf Cn Co Cs Ll Lm Lo Lt Lu Mc Me Mn Nd Nl No Pc Pd Pe Pf Pi Po Ps Sc Sk Sm So Zl Zp Zs".split()
TAGS = "canon font noBreak initial medial final isolated circle super sub vertical wide narrow small square fraction compat".split()
DELTA = 0x800000


def ranges(value_of, hi=MAX, default=0):
    """(start, value) for each change of value_of(cp) over 0..hi, starting at 0."""
    out = []
    prev = None
    for cp in range(hi):
        v = value_of(cp)
        if v != prev:
            out.append((cp, v))
            prev = v
    return out


def t_cat():
    names = {n: i for i, n in enumerate(CATS)}
    rs = ranges(lambda cp: names["Cs" if is_surrogate(cp) else ud.category(chr(cp))])
    return "".join(enc(s, 4) + enc(v, 1) for s, v in rs), len(rs)


def t_ccc():
    rs = ranges(lambda cp: 0 if is_surrogate(cp) else ud.combining(chr(cp)))
    return "".join(enc(s, 4) + enc(v, 2) for s, v in rs), len(rs)


def map_of(f):
    out = {}
    for cp in range(MAX):
        if is_surrogate(cp):
            continue
        c = chr(cp)
        r = f(c)
        if r != c:
            out[cp] = [ord(x) for x in r]
    return out


def case_tables(name, m):
    """Runs of single code point mappings (start, count, step, delta) and the longer mappings."""
    single = sorted((cp, r[0] - cp) for cp, r in m.items() if len(r) == 1)
    multi = sorted((cp, r) for cp, r in m.items() if len(r) > 1)
    runs = []
    i = 0
    while i < len(single):
        cp, d = single[i]
        k = i
        step = 1
        while k + 1 < len(single) and single[k + 1][0] == single[k][0] + 1 and single[k + 1][1] == d:
            k += 1
        if k == i:
            while k + 1 < len(single) and single[k + 1][0] == single[k][0] + 2 and single[k + 1][1] == d:
                k += 1
            if k > i:
                step = 2
        runs.append((cp, k - i + 1, step, d))
        i = k + 1
    for (s1, n1, st1, _), (s2, _n2, _st2, _) in zip(runs, runs[1:]):
        assert s2 > s1 + (n1 - 1) * st1, (name, hex(s1))  # the lookup finds the last run that starts at or before the code point
    run_text = "".join(enc(s, 4) + enc(n, 2) + enc(st, 1) + enc(d + DELTA, 4) for s, n, st, d in runs)
    multi_text = ""
    for cp, r in multi:
        assert len(r) <= 3
        multi_text += enc(cp, 4) + enc(len(r), 1) + "".join(enc(x, 4) for x in r + [0] * (3 - len(r)))
    return run_text, len(runs), multi_text, len(multi)


def sigma_flags():
    """bit 0: Cased, bit 1: Case_Ignorable, as CPython's str.title and str.lower use them (see the docstring)."""

    def flag(cp):
        if is_surrogate(cp):
            return 0
        x = chr(cp)
        cased = (x + "a").title()[-1] == "a"
        if cased:
            ci = ("aΣ" + x).lower()[1] == "ς"
        else:
            ci = ("a" + x + "Σ").lower()[-1] == "ς"
        return (1 if cased else 0) | (2 if ci else 0)

    rs = ranges(flag)
    return "".join(enc(s, 4) + enc(v, 1) for s, v in rs), len(rs)


def decomposition():
    singles = []  # (cp, tag, target)
    multi = []  # (cp, tag, [targets])
    pairs = []
    for cp in range(MAX):
        if is_surrogate(cp):
            continue
        d = ud.decomposition(chr(cp))
        if not d:
            continue
        parts = d.split()
        tag = 0
        if parts[0].startswith("<"):
            tag = TAGS.index(parts[0][1:-1])
            parts = parts[1:]
        t = [int(p, 16) for p in parts]
        assert not 0xAC00 <= cp <= 0xD7A3
        if len(t) == 1:
            singles.append((cp, tag, t[0]))
        else:
            multi.append((cp, tag, t))
        if tag == 0 and len(t) == 2 and ud.normalize("NFC", chr(cp)) == chr(cp):
            pairs.append((t[0], t[1], cp))
    runs = []
    i = 0
    while i < len(singles):
        cp, tag, t = singles[i]
        k = i
        while k + 1 < len(singles) and singles[k + 1] == (cp + (k + 1 - i), tag, t + (k + 1 - i)):
            k += 1
        runs.append((cp, k - i + 1, tag, t))
        i = k + 1
    run_text = "".join(enc(s, 4) + enc(n, 2) + enc(tag, 1) + enc(t, 4) for s, n, tag, t in runs)
    index = ""
    pool = ""
    for cp, tag, t in multi:
        index += enc(cp, 4) + enc(len(pool), 4)
        pool += enc(tag, 1) + enc(len(t), 1) + "".join(enc(x, 4) for x in t)
    pairs.sort()
    comp = "".join(enc(a, 4) + enc(b, 4) + enc(c, 4) for a, b, c in pairs)
    return run_text, len(runs), index, len(multi), pool, comp, len(pairs)


def simple_tables(upper, lower, fold):
    su, sl, sf = {}, {}, {}
    for cp, r in upper.items():
        if len(r) > 1:
            t = chr(cp).title()
            if len(t) == 1 and t != chr(cp):
                su[cp] = ord(t)
    for cp, r in lower.items():
        if len(r) > 1:
            assert cp == 0x130
            sl[cp] = 0x69
    for cp, r in fold.items():
        if len(r) > 1:
            l = chr(cp).lower()
            if len(l) == 1 and l != chr(cp):
                sf[cp] = ord(l)
    f = lambda d: "".join(enc(k, 4) + enc(v, 4) for k, v in sorted(d.items()))
    return f(su), len(su), f(sl), len(sl), f(sf), len(sf)


def nd_runs():
    starts = []
    cp = 0
    while cp < MAX:
        if not is_surrogate(cp) and ud.category(chr(cp)) == "Nd":
            assert ud.decimal(chr(cp)) == 0, hex(cp)
            for k in range(10):
                assert ud.category(chr(cp + k)) == "Nd" and ud.decimal(chr(cp + k)) == k, hex(cp)
            starts.append(cp)
            cp += 10
        else:
            cp += 1
    assert sum(1 for c in range(MAX) if not is_surrogate(c) and ud.category(chr(c)) == "Nd") == 10 * len(starts)
    return "".join(enc(s, 4) for s in starts), len(starts)


def width():
    def w(cp):
        if is_surrogate(cp):
            return 0
        c = chr(cp)
        cat = ud.category(c)
        if cp == 0xAD:
            return 1
        if cat in ("Cc", "Mn", "Me", "Cf") or 0x1160 <= cp <= 0x11FF or 0xD7B0 <= cp <= 0xD7FF:
            return 0
        return 2 if ud.east_asian_width(c) in ("W", "F") else 1

    rs = ranges(w)
    return "".join(enc(s, 4) + enc(v, 1) for s, v in rs), len(rs)


def gcb():
    o = subprocess.run(["node", os.path.join(HERE, "probe_gcb.mjs")], capture_output=True, text=True)
    if o.returncode != 0:
        sys.stderr.write(o.stderr)
        sys.exit(77)
    lines = o.stdout.splitlines()
    if lines[0].strip() != NODE_ICU:
        sys.stderr.write("node has ICU %s, the tables were made with %s\n" % (lines[0], NODE_ICU))
        sys.exit(77)
    rs = []
    for l in lines[1:]:
        a, b = l.split()
        rs.append((int(a, 16), int(b)))
    return "".join(enc(s, 4) + enc(v, 1) for s, v in rs), len(rs)


def build():
    if ud.unidata_version != PY_VERSION:
        sys.stderr.write("Python has Unicode %s, the tables are Unicode %s\n" % (ud.unidata_version, PY_VERSION))
        sys.exit(77)
    upper = map_of(lambda c: c.upper())
    lower = map_of(lambda c: c.lower())
    title = map_of(lambda c: c.title())
    fold = map_of(lambda c: c.casefold())
    items = []  # (name, doc, text, count)

    def add(name, doc, text, count):
        items.append((name, doc, text, count))

    t, n = t_cat()
    add("cat", "General category: records of 5 digits (start, category index into `cat_names`), the last start at or below the code point decides.", t, n)
    t, n = t_ccc()
    add("ccc", "Canonical combining class: records of 6 digits (start, class).", t, n)
    t, n = sigma_flags()
    add("flags", "Bit 0 Cased, bit 1 Case_Ignorable: records of 5 digits (start, flags).", t, n)
    for name, m in (("upper", upper), ("lower", lower), ("title", title), ("fold", fold)):
        r, rn, mt, mn = case_tables(name, m)
        add("%s_runs" % name, "%s mapping, one code point: records of 11 digits (start, count, step, delta + 8388608)." % name, r, rn)
        add("%s_long" % name, "%s mapping, two or three code points: records of 17 digits (code point, length, three code points)." % name, mt, mn)
    su, nsu, sl, nsl, sf, nsf = simple_tables(upper, lower, fold)
    add("simple_upper", "Simple upper case where the full mapping is longer: records of 8 digits (code point, mapping).", su, nsu)
    add("simple_lower", "Simple lower case where the full mapping is longer (only U+0130).", sl, nsl)
    add("simple_fold", "Simple case folding where the full folding is longer.", sf, nsf)
    dr, drn, di, din, dp, comp, cn = decomposition()
    add("decomp_runs", "Decomposition to one code point: records of 11 digits (start, count, tag, target) for runs where both go up by one; tag 0 is canonical.", dr, drn)
    add("decomp_index", "Decomposition to several code points: records of 8 digits (code point, offset into `decomp_pool`).", di, din)
    add("decomp_pool", "Tag, length and code points of each decomposition of `decomp_index`.", dp, din)
    add("compose", "Primary composites: records of 12 digits (first, second, composite) sorted by first and second.", comp, cn)
    t, n = gcb()
    add("gcb", "Grapheme_Cluster_Break + 16 * Indic_Conjunct_Break: records of 5 digits (start, value).", t, n)
    t, n = nd_runs()
    add("digits", "Start of each run of ten decimal digits: records of 4 digits.", t, n)
    t, n = width()
    add("width", "Display width 0, 1 or 2: records of 5 digits (start, width).", t, n)
    bitems, script_names = gen_break.tables(enc)
    for name, doc, text, count in bitems:
        add(name, doc, text, count)
    for name, doc, text, count in gen_bidi.tables(enc):
        add(name, doc, text, count)

    out = []
    out.append("// The tables of `std.unicode` (6.6c), written by compiler/tests/unicode/tools/gen_unicode.py: do not edit; run the script.")
    out.append("// Unicode %s from Python's unicodedata (category, combining class, decompositions, case, width); Grapheme_Cluster_Break," % PY_VERSION)
    out.append("// Extended_Pictographic and Indic_Conjunct_Break from node's Intl.Segmenter (ICU %s). Each table is a text of fixed-size records of" % NODE_ICU)
    out.append("// digits in base 64 (the characters `#` to `[` and `]` to `c`, most significant first); a function returns it, so a program that")
    out.append("// does not call it carries nothing.")
    out.append('/// The Unicode version of the category, case, normalization and width tables.')
    out.append('pub fn version()->Str{')
    out.append('"%s"' % PY_VERSION)
    out.append('}')
    out.append('/// The Unicode version of the grapheme tables.')
    out.append('pub fn grapheme_version()->Str{')
    out.append('"%s"' % NODE_ICU.split()[1])
    out.append('}')
    out.append('/// The Unicode version of the word, sentence and alphabetic tables.')
    out.append('pub fn break_version()->Str{')
    out.append('"%s"' % gen_break.CRATE_VERSION)
    out.append('}')
    out.append('/// The Unicode version of the line break, script and numeric value tables.')
    out.append('pub fn line_version()->Str{')
    out.append('"%s"' % gen_break.PERL_VERSION)
    out.append('}')
    out.append('/// The Unicode version of the Bidi_Class, bracket and mirroring tables.')
    out.append('pub fn bidi_version()->Str{')
    out.append('"%s"' % gen_break.PERL_VERSION)
    out.append('}')
    out.append('/// The names of the bidirectional classes, in the order of the values of `bidi`.')
    out.append('pub fn bidi_names()->Str{')
    out.append('"%s"' % " ".join(gen_bidi.BIDI_NAMES))
    out.append('}')
    out.append('/// The names of the line break classes, in the order of the values of `lb`.')
    out.append('pub fn lb_names()->Str{')
    out.append('"%s"' % " ".join(gen_break.LB_NAMES))
    out.append('}')
    out.append('/// The names of the scripts, in the order of the indexes in `script`.')
    out.append('pub fn script_names()->Str{')
    out.append('"%s"' % " ".join(script_names))
    out.append('}')
    out.append('/// The two-letter names of the general categories, in the order of the indexes in `cat`.')
    out.append('pub fn cat_names()->Str{')
    out.append('"%s"' % "".join(CATS))
    out.append('}')
    for name, doc, text, count in items:
        out.append("/// %s (%d records)" % (doc, count))
        out.append("pub fn %s()->Str{" % name)
        out.append('"%s"' % text)
        out.append("}")
    return "\n".join(out) + "\n", items


def main():
    text, items = build()
    if "--report" in sys.argv:
        for name, doc, t, n in items:
            print("%-14s %6d records %7d bytes" % (name, n, len(t)))
        print("total", sum(len(t) for _, _, t, _ in items), "file", len(text))
        return
    if "--check" in sys.argv:
        sys.stdout.write(text)
        return
    with open(OUT, "w", newline="\n", encoding="ascii") as f:
        f.write(text)
    print("wrote", OUT, len(text), "bytes")


main()
