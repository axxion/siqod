#!/usr/bin/env python3
"""Sources and tables of 6.6c1 for gen_unicode.py: word, sentence and line break classes, Alphabetic, Script, Numeric_Value.

Python's unicodedata and node have none of them (node only segments), so they are read from files that are on the machine already,
nothing is downloaded:
  * the Rust crate `unicode-segmentation` 1.13.3 in the cargo registry (`SIQ_UNISEG=dir` names it): Unicode 17.0.0 Word_Break,
    Sentence_Break and Alphabetic (the same version as the grapheme tables);
  * Perl's `unicore/To` tables (`SIQ_UNICORE=dir`): Unicode 16.0.0 Line_Break, Script and Numeric_Value.
The functions exit with status 77 when a source is missing or is not the version above (a test then skips the comparison).
East Asian Width (which LB30 asks of opening and closing brackets) is Python's (15.0).
"""
import glob
import os
import re
import subprocess
import sys
import unicodedata as ud

MAX = 0x110000
HERE_ROOT = os.path.abspath(os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "..", ".."))
CRATE_VERSION = "17.0.0"
PERL_VERSION = "16.0.0"

# Word_Break values (index = value of the table), then Sentence_Break and Line_Break.
WORD_NAMES = "Any CR LF Newline Extend ZWJ Regional_Indicator Format Katakana Hebrew_Letter ALetter Single_Quote Double_Quote MidNumLet MidLetter MidNum Numeric ExtendNumLet WSegSpace".split()
SENT_NAMES = "Any CR LF Extend Sep Format Sp Lower Upper OLetter Numeric ATerm SContinue STerm Close".split()
# H2 and H3 are computed from the code point (U+AC00 to U+D7A3).
LB_NAMES = "AI AK AL AP AS B2 BA BB BK CB CJ CL CM CP CR EB EM EX GL H2 H3 HL HY ID IN IS JL JT JV LF NL NS NU OP PO PR QU RI SA SG SP SY VF VI WJ XX ZW ZWJ".split()


def enc_fn(alpha):
    def enc(n, w):
        assert 0 <= n < 64**w, (n, w)
        out = []
        for _ in range(w):
            out.append(alpha[n & 63])
            n >>= 6
        return "".join(reversed(out))

    return enc


def crate_dir():
    d = os.environ.get("SIQ_UNISEG")
    if not d:
        home = os.path.expanduser("~")
        c = sorted(glob.glob(os.path.join(os.environ.get("CARGO_HOME", os.path.join(home, ".cargo")), "registry", "src", "*", "unicode-segmentation-1.13.3")))
        d = c[0] if c else None
    if not d or not os.path.isfile(os.path.join(d, "src", "tables.rs")):
        sys.stderr.write("the crate unicode-segmentation 1.13.3 is not in the cargo registry (SIQ_UNISEG=dir names it)\n")
        sys.exit(77)
    return d


_crate_text = None


def crate_text():
    global _crate_text
    if _crate_text is None:
        _crate_text = open(os.path.join(crate_dir(), "src", "tables.rs"), encoding="utf-8").read()
        if "pub const UNICODE_VERSION: (u64, u64, u64) = (17, 0, 0);" not in _crate_text:
            sys.stderr.write("unicode-segmentation is not Unicode %s\n" % CRATE_VERSION)
            sys.exit(77)
    return _crate_text


def crate_array(name, prefix, names):
    """The value index (in `names`, `Any` is 0) of every code point, from `<name>_cat_table` of the crate."""
    m = re.search(r"const %s_cat_table: &\[\(char, char, \w+\)\] = &\[(.*?)\];" % name, crate_text(), re.S)
    arr = [0] * MAX
    n = 0
    for a, b, v in re.findall(r"\('\\u\{([0-9a-f]+)\}',\s*'\\u\{([0-9a-f]+)\}',\s*%s_(\w+)\)" % prefix, m.group(1)):
        i = names.index(v)
        for cp in range(int(a, 16), int(b, 16) + 1):
            arr[cp] = i
        n += 1
    assert n > 100, (name, n)
    return arr


def unicore_dir():
    d = os.environ.get("SIQ_UNICORE")
    if not d:
        for c in ("/usr/share/perl5/core_perl/unicore", "/usr/share/perl/5.42/unicore", "/usr/lib/perl5/core_perl/unicore", "C:/Program Files/Git/usr/share/perl5/core_perl/unicore"):
            if os.path.isdir(c):
                d = c
                break
        else:
            try:
                d = subprocess.run(["perl", "-MConfig", "-e", "print $Config{privlibexp}"], capture_output=True, text=True).stdout.strip() + "/unicore"
            except OSError:
                d = ""
    if not d or not os.path.isfile(os.path.join(d, "version")) or open(os.path.join(d, "version")).read().strip() != PERL_VERSION:
        sys.stderr.write("Perl's unicore (Unicode %s) was not found (SIQ_UNICORE=dir names it)\n" % PERL_VERSION)
        sys.exit(77)
    return d


def perl_rows(name):
    lines = open(os.path.join(unicore_dir(), "To", name + ".pl"), encoding="latin-1").read().split("\n")
    body = lines[lines.index("return <<'END';") + 1 : lines.index("END")]
    rows = []
    for l in body:
        f = l.split("\t")
        a = int(f[0], 16)
        rows.append((a, int(f[1], 16) if f[1] else a, f[2]))
    return rows


def perl_array(name, missing):
    arr = [missing] * MAX
    for a, b, v in perl_rows(name):
        for cp in range(a, b + 1):
            arr[cp] = v
    return arr


def is_surrogate(cp):
    return 0xD800 <= cp < 0xE000


def ranges_of(arr):
    out = []
    prev = None
    for cp, v in enumerate(arr):
        if v != prev:
            out.append((cp, v))
            prev = v
    return out


def tables(enc):
    """[(name, doc, text, count)] of the 6.6c1 tables."""
    items = []

    def add(name, doc, text, count):
        items.append((name, doc, text, count))

    def recs(arr, w):
        rs = ranges_of(arr)
        return "".join(enc(s, 4) + enc(v, w) for s, v in rs), len(rs)

    add("wb", "Word_Break (Unicode 17.0.0) of UAX #29: 1 CR, 2 LF, 3 Newline, 4 Extend, 5 ZWJ, 6 Regional_Indicator, 7 Format, 8 Katakana, 9 Hebrew_Letter, 10 ALetter, 11 Single_Quote, 12 Double_Quote, 13 MidNumLet, 14 MidLetter, 15 MidNum, 16 Numeric, 17 ExtendNumLet, 18 WSegSpace, 0 anything else: records of 5 digits (start, value).", *recs(crate_array("word", "WC", WORD_NAMES), 1))
    add("sb", "Sentence_Break (Unicode 17.0.0): 1 CR, 2 LF, 3 Extend, 4 Sep, 5 Format, 6 Sp, 7 Lower, 8 Upper, 9 OLetter, 10 Numeric, 11 ATerm, 12 SContinue, 13 STerm, 14 Close, 0 anything else: records of 5 digits (start, value).", *recs(crate_array("sentence", "SC", SENT_NAMES), 1))
    # Alphabetic: the starts of the ranges and of the gaps after them.
    m = re.search(r"const Alphabetic_table: &\[\(char, char\)\] = &\[(.*?)\];", crate_text(), re.S)
    pts = []
    for a, b in re.findall(r"\('\\u\{([0-9a-f]+)\}',\s*'\\u\{([0-9a-f]+)\}'\)", m.group(1)):
        pts += [int(a, 16), int(b, 16) + 1]
    out = []
    for p in pts:
        if out and out[-1] == p:
            out.pop()
        else:
            out.append(p)
    assert out == sorted(set(out))
    add("alpha", "Alphabetic (Unicode 17.0.0): the starts of the ranges that have it and of the gaps after them, records of 4 digits; the code point has it when an odd number of starts are at or below it.", "".join(enc(p, 4) for p in out), len(out))
    # Line_Break.
    lb = perl_array("Lb", "XX")
    vals = []
    for cp in range(MAX):
        v = lb[cp]
        if v in ("H2", "H3"):
            assert 0xAC00 <= cp <= 0xD7A3 and v == ("H2" if (cp - 0xAC00) % 28 == 0 else "H3"), hex(cp)
            v = "ID"  # computed by `line_class`; ID keeps the table small
        vals.append(LB_NAMES.index(v))
    add("lb", "Line_Break (Unicode 16.0.0) of UAX #14 ; the Hangul syllables are computed: records of 5 digits (start, index into `lb_names`).", *recs(vals, 1))
    # East Asian Width F, W or H (LB19a, LB21a and LB30 ask for it), Python's (Unicode 15.0.0): the starts of the ranges and of the gaps.
    ea = [0 if is_surrogate(cp) else (1 if ud.east_asian_width(chr(cp)) in ("F", "W", "H") else 0) for cp in range(MAX)]
    assert ea[0] == 0
    starts = [cp for cp, v in ranges_of(ea)][1:]
    add("eaw", "East Asian Width F, W or H (Unicode 15.0.0): the starts of the ranges that have it and of the gaps after them, records of 4 digits; the code point has it when an odd number of starts are at or below it.", "".join(enc(p, 4) for p in starts), len(starts))
    # Script: ids in the order of first appearance.
    sc = perl_array("Sc", "Unknown")
    names = []
    for v in sc:
        if v not in names:
            names.append(v)
    t, n = recs([names.index(v) for v in sc], 2)
    add("script", "Script (Unicode 16.0.0): records of 6 digits (start, index into `script_names`).", t, n)
    # Numeric_Value: runs (start, count, numerator + 1, denominator) where the values go up by one.
    nv = {}
    for a, b, v in perl_rows("Nv"):
        for cp in range(a, b + 1):
            x = v if "/" in v else v + "/1"
            num, den = x.split("/")
            if "/" not in v:
                num = str(int(num) + (cp - a))
            nv[cp] = (int(num), int(den))
    runs = []
    for cp in sorted(nv):
        num, den = nv[cp]
        if runs:
            s, n, rn, rd = runs[-1]
            if den == 1 and rd == 1 and cp == s + n and num == rn + n and n < 63:
                runs[-1] = (s, n + 1, rn, rd)
                continue
        runs.append((cp, 1, num, den))
    add("numeric", "Numeric_Value (Unicode 16.0.0): runs of consecutive integers, records of 17 digits (start, count, numerator + 1, denominator); the values of a run go up by one.", "".join(enc(s, 4) + enc(n, 2) + enc(rn + 1, 9) + enc(rd, 2) for s, n, rn, rd in runs), len(runs))
    return items, names
