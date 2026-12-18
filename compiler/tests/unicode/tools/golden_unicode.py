#!/usr/bin/env python3
"""The lines `src/main.sq` prints for what Python's unicodedata and str methods answer (the independent check of std.unicode, 6.6c).

    python golden_unicode.py [quick]

Prints the tags cat ccc flags digit width upper lower title fold upper1 lower1 title1 fold1 nfc nfd nfkc nfkd snfc snfd snfkc snfkd
supper slower stitle sfold, in the format of `expected.txt`. Exits with 77 when Python's Unicode is not 15.0.0 (the version of the tables).
`upper1`, `lower1`, `title1`, `fold1` are the simple mappings: the full one when it is one code point, else the rules of gen_unicode.py
(`simple_tables`): the title case for a longer upper case, `i` for U+0130, the lower case for a longer folding.
"""
import sys
import unicodedata as ud

if ud.unidata_version != "15.0.0":
    sys.stderr.write("Python has Unicode %s, the tables are Unicode 15.0.0\n" % ud.unidata_version)
    sys.exit(77)
quick = "quick" in sys.argv
stride = 64 if quick else 1
nseq = 1000 if quick else 20000
M64 = (1 << 64) - 1


def fnv(s):
    h = 0xCBF29CE484222325
    for b in s.encode("utf-8"):
        h = ((h ^ b) * 0x100000001B3) & M64
    return h - (1 << 64) if h >= 1 << 63 else h


class Rnd:
    def __init__(self, s):
        self.s = s & M64

    def next(self):
        self.s = (self.s * 6364136223846793005 + 1442695040888963407) & M64
        return (self.s >> 33) & 0x7FFFFFFF


def pool(spec):
    out = []
    for part in spec.split(","):
        ends = part.split("-")
        lo = int(ends[0], 16)
        hi = int(ends[1], 16) if len(ends) == 2 else lo
        out.extend(range(lo, hi + 1))
    return out


def seq_of(p, seed, mx):
    r = Rnd(seed)
    n = 1 + r.next() % mx
    return "".join(chr(p[r.next() % len(p)]) for _ in range(n))


def blocks(tag, f):
    for b in range(17):
        parts = []
        for cp in range(b * 65536, b * 65536 + 65536):
            if cp % stride == 0 and not (0xD800 <= cp <= 0xDFFF):
                parts.append(f(cp))
        print("%s %d %d" % (tag, b, fnv("".join(parts))))


def seqs(tag, count, per, make, answer):
    parts = []
    for i in range(count):
        parts.append(answer(make(i)))
        parts.append("|")
        if (i + 1) % per == 0:
            print("%s %d %d" % (tag, i // per, fnv("".join(parts))))
            parts = []


def flags(cp):
    x = chr(cp)
    cased = (x + "a").title()[-1] == "a"
    if cased:
        ci = ("aΣ" + x).lower()[1] == "ς"
    else:
        ci = ("a" + x + "Σ").lower()[-1] == "ς"
    return "%d%d" % (cased, ci)


def width(cp):
    c = chr(cp)
    cat = ud.category(c)
    if cp == 0xAD:
        return 1
    if cat in ("Cc", "Mn", "Me", "Cf") or 0x1160 <= cp <= 0x11FF or 0xD7B0 <= cp <= 0xD7FF:
        return 0
    return 2 if ud.east_asian_width(c) in ("W", "F") else 1


def simple_upper(c):
    u = c.upper()
    if len(u) == 1:
        return u
    t = c.title()
    return t if len(t) == 1 and t != c else c


def simple_lower(c):
    l = c.lower()
    if len(l) == 1:
        return l
    return "i" if c == "İ" else c


def simple_title(c):
    t = c.title()
    return t if len(t) == 1 else c


def simple_fold(c):
    f = c.casefold()
    if len(f) == 1:
        return f
    l = c.lower()
    return l if len(l) == 1 and l != c else c


blocks("cat", lambda cp: ud.category(chr(cp)))
blocks("ccc", lambda cp: "%d," % ud.combining(chr(cp)))
blocks("flags", flags)
blocks("digit", lambda cp: str(ud.decimal(chr(cp), -1)) if ud.decimal(chr(cp), -1) >= 0 else "-")
blocks("width", lambda cp: str(width(cp)))
blocks("upper", lambda cp: chr(cp).upper() + "/")
blocks("lower", lambda cp: chr(cp).lower() + "/")
blocks("title", lambda cp: chr(cp).title() + "/")
blocks("fold", lambda cp: chr(cp).casefold() + "/")
blocks("upper1", lambda cp: simple_upper(chr(cp)))
blocks("lower1", lambda cp: simple_lower(chr(cp)))
blocks("title1", lambda cp: simple_title(chr(cp)))
blocks("fold1", lambda cp: simple_fold(chr(cp)))
for form in ("NFC", "NFD", "NFKC", "NFKD"):
    blocks(form.lower(), lambda cp, form=form: ud.normalize(form, chr(cp)) + "/")
norm = pool("41-5A,61-7A,C0-17F,300-36F,483-489,591-5BD,64B-65F,93C,94D,951-954,958-95F,9BE,9C7,9CB,B3E,BCA,1100-1112,1161-1175,11A8-11C2,1B35,1DC0-1DFF,1E00-1EFF,1F00-1FFF,2126,212A,212B,2160-217F,2460-2473,3099,309A,AC00-AC03,AC1C,D7A3,F900-F92F,FB00-FB06,FB1D-FB4F,FE20-FE2F,FF21-FF3A,1D15E-1D164,2F800-2F81F")
for form in ("NFC", "NFD", "NFKC", "NFKD"):
    seqs("s" + form.lower(), nseq, nseq // 4, lambda i: seq_of(norm, 7000 + i, 8), lambda s, form=form: ud.normalize(form, s))
case = pool("27,2E,3A,41-5A,61-7A,B7,DF,130,131,1C4-1CC,1F0,2B0,345,3A3,3C2,3C3,1E9E,1F80-1F8F,1FB3,1FBC,FB00-FB06,FB13-FB17,AA,BA,300-304,307,323,2160-2170,24B6-24B7,10400-10404,20,2D")
for name, fn in (("upper", str.upper), ("lower", str.lower), ("title", str.title), ("fold", str.casefold)):
    seqs("s" + name, nseq, nseq // 4, lambda i: seq_of(case, 9000 + i, 12), fn)
