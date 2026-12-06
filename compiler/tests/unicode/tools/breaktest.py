#!/usr/bin/env python3
"""The official word and sentence break tests (WordBreakTest.txt and SentenceBreakTest.txt of Unicode 17.0.0), as the Rust crate
`unicode-segmentation` 1.13.3 carries them in `tests/testdata/mod.rs` (it is in the cargo registry: nothing is downloaded).

    python breaktest.py [word|sentence]     print one test per line: the code points in hex, a `|`, the sizes of the segments

`tests(kind)` gives (code points, sizes of the segments in code points) for each test. Exits with 77 when the crate is missing.
"""
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import gen_break


def parse_str(lit):
    out = []
    for m in re.finditer(r"\\u\{([0-9a-fA-F]+)\}|\\n|\\r|\\t|\\\\|\\\"|\\'|\\0|([^\\])", lit):
        if m.group(1):
            out.append(int(m.group(1), 16))
        elif m.group(2):
            out.append(ord(m.group(2)))
        else:
            out.append({"\\n": 10, "\\r": 13, "\\t": 9, "\\\\": 92, '\\"': 34, "\\'": 39, "\\0": 0}[m.group(0)])
    return out


def tests(kind):
    path = os.path.join(gen_break.crate_dir(), "tests", "testdata", "mod.rs")
    text = open(path, encoding="utf-8").read()
    name = {"word": "TEST_WORD", "sentence": "TEST_SENTENCE"}[kind]
    start = text.index("pub const %s:" % name)
    end = text.index("];", start)
    body = text[start:end]
    out = []
    # ("input", &["seg", "seg"])
    for m in re.finditer(r'\(\s*"((?:[^"\\]|\\.)*)",\s*&\[((?:\s*"(?:[^"\\]|\\.)*",?)*)\s*\]\s*\)', body):
        s = parse_str(m.group(1))
        segs = [parse_str(x) for x in re.findall(r'"((?:[^"\\]|\\.)*)"', m.group(2))]
        assert [c for g in segs for c in g] == s
        out.append((s, [len(g) for g in segs]))
    return out


def sq_text(kind):
    return "\\n".join(" ".join("%X" % c for c in s) + "|" + ",".join(map(str, sizes)) for s, sizes in tests(kind)) + "\\n"


def write_data():
    """compiler/tests/unicode/src/breakdata.sq: the tests as two functions that return text."""
    out = os.path.join(gen_break.HERE_ROOT, "compiler", "tests", "unicode", "src", "breakdata.sq")
    text = [
        "// The official WordBreakTest.txt and SentenceBreakTest.txt of Unicode 17.0.0 (6.6c1), as `tools/breaktest.py --write` writes them: do not edit.",
        "// A test is a line: the code points in hex, `|`, the sizes in code points of the pieces the test says the text breaks into.",
        "pub fn word_tests()->Str{",
        '"%s"' % sq_text("word"),
        "}",
        "pub fn sentence_tests()->Str{",
        '"%s"' % sq_text("sentence"),
        "}",
    ]
    with open(out, "w", newline="\n", encoding="ascii") as f:
        f.write("\n".join(text) + "\n")
    print("wrote", out)


if __name__ == "__main__":
    if "--write" in sys.argv:
        write_data()
        sys.exit(0)
    kind = sys.argv[1] if len(sys.argv) > 1 else "word"
    for s, sizes in tests(kind):
        print(" ".join("%X" % c for c in s) + "|" + ",".join(map(str, sizes)))
