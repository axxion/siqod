#!/usr/bin/env python3
"""Compacted copies of the official Unicode conformance files, as Siqod modules (6.6c5, 9.160, 5.6f10).

    python -I conformance.py UCD-16.0.0.zip UCD-18.0.0.zip [--check]

reads `auxiliary/{Line,Word,Grapheme,Sentence}BreakTest.txt` and `BidiCharacterTest.txt` from the two Unicode Character Database archives
(the maintainer's copies are private and not in the repository: only these compacted copies are) and writes

    compiler/tests/unicode/src/conformance_data.sq   the break tests of 16.0.0 and 18.0.0
    compiler/tests/bidi/src/bididata.sq               every 40th line of BidiCharacterTest.txt of 16.0.0 and the number of lines
    compiler/tests/bidi/src/biditest.sq               a sample of the data lines of BidiTest.txt of 16.0.0 (the class sequences) and the number of tests

With `--check` it writes nothing and exits 1 when a file on disk differs from what the archives give (so that the compacted copies cannot drift).

A break test is a line `hex hex hex|bits`: the code points and one digit for every boundary between two of them (1 a break, 0 none); the
boundaries at the start and the end of a test are always the same in the files (a break at the end) and are not written. A Bidi line is
`hex hex|dir|levels|order` with the fields of the official file (`x` for a level the algorithm removes). No code point and no number is changed.
"""
import os
import re
import sys
import zipfile

HERE = os.path.dirname(os.path.abspath(__file__))
SRC = os.path.normpath(os.path.join(HERE, "..", "src", "conformance_data.sq"))
BIDI = os.path.normpath(os.path.join(HERE, "..", "..", "bidi", "src", "bididata.sq"))
BIDITEST = os.path.normpath(os.path.join(HERE, "..", "..", "bidi", "src", "biditest.sq"))
# Of the data lines of BidiTest.txt (class sequences, 493,506 of them, 770,241 tests with the three paragraph directions): every line of a sequence of
# one, two, five or more classes (the file is exhaustive up to four classes and the longer ones are the few hand-picked pitfalls), every 8th of three and
# every 80th of four; the whole file is checked by `full_classes.sq` when the archive is there.
KEEP = {3: 8, 4: 80}
STRIDE = 40


def read(zf, name):
    return zf.read(name).decode("utf-8").replace("\r\n", "\n")


def break_tests(text):
    out = []
    for line in text.split("\n"):
        t = line.strip()
        if not t or t.startswith("#"):
            continue
        body = t.split("#")[0].strip().split()
        cps, bits = [], []
        for i, tok in enumerate(body):
            if tok in ("\u00f7", "\u00d7"):
                if 0 < i < len(body) - 1:
                    bits.append("1" if tok == "\u00f7" else "0")
            else:
                cps.append(tok.lstrip("0") or "0")
        assert body[-1] == "\u00f7", t
        out.append("%s|%s" % (" ".join(cps), "".join(bits)))
    return out


def bidi_tests(text):
    out = []
    n = 0
    for line in text.split("\n"):
        t = line.strip()
        if not t or t.startswith("#"):
            continue
        f = t.split(";")
        assert len(f) == 5, t
        if n % STRIDE == 0:
            cps = " ".join(c.lstrip("0") or "0" for c in f[0].split())
            out.append("%s|%s|%s|%s" % (cps, f[1], f[3], f[4]))
        n += 1
    return out, n


def biditest(text):
    """The sampled data lines as `classes|bits` after a `@levels|order` line for each group of the file, and the number of tests (a line counts once for each bit of its set)."""
    out = []
    levels = order = None
    seen = {}
    total = 0
    last = None
    for line in text.split("\n"):
        t = line.strip()
        if not t or t.startswith("#"):
            continue
        if t.startswith("@Levels:"):
            levels = " ".join(t[8:].split())
            continue
        if t.startswith("@Reorder:"):
            order = " ".join(t[9:].split())
            continue
        cls, bits = t.split(";")
        cls = " ".join(cls.split())
        bits = int(bits)
        total += bin(bits).count("1")
        n = len(cls.split())
        seen[n] = seen.get(n, 0) + 1
        if n in KEEP and (seen[n] - 1) % KEEP[n] != 0:
            continue
        if (levels, order) != last:
            out.append("@%s|%s" % (levels, order))
            last = (levels, order)
        out.append("%s|%d" % (cls, bits))
    return out, total


def literal(lines, width=4000):
    """A Siqod expression for the lines joined by newlines, in chunks."""
    text = "\n".join(lines) + "\n"
    chunks = [text[i:i + width] for i in range(0, len(text), width)]
    esc = lambda s: s.replace("\\", "\\\\").replace('"', '\\"').replace("{", "\\{").replace("\n", "\\n")
    return "[\n" + ",\n".join('"%s"' % esc(c) for c in chunks) + "\n].join(\"\")"


def build(z16, z18):
    a, b = zipfile.ZipFile(z16), zipfile.ZipFile(z18)
    out = ["// The official break tests of Unicode 16.0.0 and 18.0.0 (UAX #14, #29), compacted by tools/conformance.py: do not edit; run the script.",
           "// A test is a line `hex hex hex|bits`: the code points and a digit for each boundary between two (1 break, 0 none)."]
    for ver, zf in (("16", a), ("18", b)):
        for kind in ("Line", "Word", "Grapheme", "Sentence"):
            if kind == "Line" and ver == "18":
                continue
            tests = break_tests(read(zf, "auxiliary/%sBreakTest.txt" % kind))
            out.append("/// The %sBreakTest.txt of Unicode %s.0.0: %d tests." % (kind, ver, len(tests)))
            out.append("pub fn %s%s()->Str{" % (kind.lower(), ver))
            out.append(literal(tests))
            out.append("}")
    bt, total = bidi_tests(read(a, "BidiCharacterTest.txt"))
    bd = ["// Every %dth test of BidiCharacterTest.txt of Unicode 16.0.0, compacted by tools/conformance.py: do not edit; run the script." % STRIDE,
          "// A line is `hex hex|dir|levels|order` (the fields 0, 1, 3 and 4 of the official file).",
          "/// The number of tests in the whole official file.",
          "pub fn total()->Int{",
          str(total),
          "}",
          "/// The sample: %d tests." % len(bt),
          "pub fn sample()->Str{",
          literal(bt),
          "}"]
    cl, ctotal = biditest(read(a, "BidiTest.txt"))
    bc = ["// A sample of BidiTest.txt of Unicode 16.0.0, compacted by tools/conformance.py: do not edit; run the script.",
          "// A line `@levels|order` gives the result of the data lines after it (`x` is a level the algorithm removes); a data line is `classes|bits`,",
          "// the bits of the paragraph directions it holds for: 1 automatic, 2 left to right, 4 right to left.",
          "/// The number of tests in the whole official file.",
          "pub fn total()->Int{",
          str(ctotal),
          "}",
          "/// The sample: %d lines." % len([x for x in cl if not x.startswith("@")]),
          "pub fn sample()->Str{",
          literal(cl),
          "}"]
    return "\n".join(out) + "\n", "\n".join(bd) + "\n", "\n".join(bc) + "\n"


def main():
    args = [x for x in sys.argv[1:] if not x.startswith("--")]
    if len(args) != 2:
        print(__doc__)
        return 2
    src, bidi, bt = build(args[0], args[1])
    if "--check" in sys.argv:
        ok = True
        for path, text in ((SRC, src), (BIDI, bidi), (BIDITEST, bt)):
            have = open(path, encoding="utf-8", newline="").read().replace("\r\n", "\n") if os.path.exists(path) else ""
            if have != text:
                print("differs:", path)
                ok = False
        return 0 if ok else 1
    for path, text in ((SRC, src), (BIDI, bidi), (BIDITEST, bt)):
        with open(path, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        print("wrote", path, len(text))
    return 0


if __name__ == "__main__":
    sys.exit(main())
