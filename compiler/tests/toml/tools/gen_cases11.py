#!/usr/bin/env python3
"""Writes `cases11.json`: documents for TOML 1.1 (`toml.parse_with(text, toml.Edition.V11)`), what 1.1 added and what stays a mistake.

Hand-written cases and combinations (a value form inside each place a value can be). `python gen_cases11.py [OUT]`, the output is
ASCII JSON (defaults beside the other cases)."""
import json
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
cases = []


def add(*docs):
    for d in docs:
        if d not in cases:
            cases.append(d)


# String escapes: \xHH (U+00HH) and \e (U+001B).
add(
    'a = "\\x41"', 'a = "\\x00"', 'a = "\\x7f"', 'a = "\\x80"', 'a = "\\xff"', 'a = "\\xe9"', 'a = "\\xD8"', 'a = "\\xaB"',
    'a = "\\x41\\x42\\x43"', 'a = "\\x5c"', 'a = "\\x22"', 'a = "\\x0a"', 'a = "\\x0d\\x09"',
    'a = "\\e"', 'a = "\\e[0m"', 'a = "x\\ey"', 'a = "\\e\\e"', 'a = "\\x1b\\e"',
    'a = "\\x4"', 'a = "\\x"', 'a = "\\xZZ"', 'a = "\\x4Z"', 'a = "\\xG1"', 'a = "\\X41"', 'a = "\\E"', 'a = "\\x 41"', 'a = "\\x-1"',
    'a = "\\x41', 'a = "\\e',
    'a = """\\x41\\e"""', 'a = """\nline\\x41\n\\e"""', 'a = """\\x4"""', 'a = """\\xZZ"""', 'a = """\\\n  \\x41"""',
    "a = '\\x41'", "a = '\\e'", "a = '''\\x41\\e'''",
    '"\\x41" = 1', '"\\e" = 1', '"a\\x2eb" = 1', '"\\x41\\x41" = 1\n"AA" = 2', 'a."\\x62".c = 1', '"\\x" = 1',
    '[ "\\x41" ]\nb = 1', '[["\\e"]]\nb = 1',
    'a = ["\\x41", "\\e", \'\\x41\']', 'a = {b = "\\x41", c = "\\e"}',
)

# Times and date-times without seconds.
times = ["07:32", "00:00", "23:59", "12:00", "24:00", "23:60", "7:32", "07:3", "07:", "07:32:", "07:32:0", "07:32:5", "07:32:00", "07:32:59",
         "07:32:60", "07:32:61", "07:32.5", "07:32.", "07:32.123", "07:32:00.5", "07:32:00.", "07:32::00", "07:32,5", "07:32Z", "07:32 ", "07:32z",
         "07:32+01:00", "07:32 # c", "07:3x", "07-32", "07:32:xx", "1:2", "99:99"]
for t in times:
    add("a = " + t, "a = " + t + "\n", "a = [" + t + ", 08:00]", "a = {b = " + t + "}")
dates = ["1979-05-27"]
suffix = ["07:32", "07:32Z", "07:32z", "07:32-07:00", "07:32+05:30", "07:32:00", "07:32:00Z", "07:32:00.5", "07:32:00.123456789Z", "07:32.5", "07:32:",
          "07:3", "07", "24:00", "23:60", "00:00", "23:59-00:00", "07:32 Z", "07:32+0530", "07:32+05", "07:32+05:3", "07:32+24:00", "07:32+05:60", "07:32:60Z",
          "07:32:61"]
for sep in ["T", "t", " ", "  ", "\t"]:
    for s in suffix:
        add("a = 1979-05-27" + sep + s)
add("a = 1979-05-27T", "a = 1979-05-27 ", "a = 1979-05-27 07", "a = 1979-02-30T07:32", "a = 1979-13-01T07:32", "a = 2000-02-29T07:32", "a = 1900-02-29T07:32",
    "a = 0000-01-01T00:00", "a = 9999-12-31T23:59Z", "a = 1979-05-27T07:32\nb = 1979-05-27 07:32Z\nc = 07:32\nd = 1979-05-27",
    "a = 1979-05-27 07:32 # comment", "a = [1979-05-27T07:32, 1979-05-27T07:32Z, 07:32]")

# Inline tables: line ends, comments, a trailing comma.
add(
    "a = {}", "a = {\n}", "a = { }", "a = {\n\n}", "a = {\t}", "a = { # c\n}", "a = {\n# c\n}", "a = {\n\n# c\n# d\n}", "a = {,}", "a = {\n,\n}", "a = {,\n}",
    "a = {b = 1}", "a = {b = 1,}", "a = {b = 1, }", "a = {b = 1 ,}", "a = {b = 1\n}", "a = {b = 1,\n}", "a = {b = 1\n,}", "a = {b = 1\n,\n}",
    "a = {\nb = 1}", "a = {\nb = 1\n}", "a = {\nb = 1,\n}", "a = {\n  b = 1,\n  c = 2,\n}", "a = {\n  b = 1,\n  c = 2\n}", "a = {b = 1, c = 2}",
    "a = {b = 1, c = 2,}", "a = {b = 1,\n c = 2}", "a = {b = 1\n, c = 2}", "a = {b = 1,,}", "a = {b = 1,,c = 2}", "a = {b = 1,\n,c = 2}", "a = {b = 1, , }",
    "a = {,b = 1}", "a = {b = 1 c = 2}", "a = {b = 1\nc = 2}", "a = {b = 1 # c\n, c = 2}", "a = {b = 1, # c\n c = 2 # d\n}", "a = {b = 1, # c\n}",
    "a = { # first\n  b = 1, # one\n  # between\n  c = 2, # two\n} # after\nd = 3",
    "a = {b\n= 1}", "a = {b =\n1}", "a = {b\n}", "a = {b =}", "a = {b = \n}", "a = {\n b\n = 1}", "a = {b.\nc = 1}", "a = {b\n.c = 1}", "a = {b .c\n = 1}",
    "a = {b = 1, b = 2}", "a = {b = 1,\n b = 2\n}", "a = {b.c = 1,\n b.d = 2,\n}", "a = {b.c = 1,\n b = 2,\n}", "a = {b = {c = 1,\n},\n}",
    "a = {b = {\n c = 1,\n },\n d = {\n  e = {\n   f = 1,\n  },\n },\n}",
    "a = {b = [1,\n 2,\n],\n c = [\n 3,\n 4,\n ],\n}", "a = {b = [\n1\n]\n}", "a = {b = [1,2,],}",
    "a = {b = {c = 1}\n}", "a = {b = {c = 1},\n}", "a = {b = {c = 1\n}}",
    "a = {b = 1}\na.c = 2", "a = {b = 1,\n}\na.c = 2", "a = {b = 1,\n}\n[a]\nc = 2", "a = {b = 1,\n}\n[a.c]\nd = 2", "a = {b = 1,\n}\na = 2",
    "a = {b = 1,\n}\n[[a]]", "[x]\na = {\n  b = 1,\n}\n[y]\nc = 2", "[[x]]\na = {\n  b = 1,\n}\n[[x]]\na = {\n  b = 2,\n}",
    "a = {b = 1,\n", "a = {b = 1,", "a = {b = 1", "a = {\n", "a = {", "a = {# c", "a = {b = 1 # c", "a = {b = 1,\n# c",
    "a = [{b = 1,\n}, {\n c = 2,\n}]", "a = [\n{b = 1,\n},\n{\n c = 2,\n},\n]", "a = {b = [{c = 1,\n}],\n}",
    "a = {\n\"b\" = 1,\n'c' = 2,\n\"d\".e = 3,\n}", "a = {\"\\x62\" = \"\\x41\",\n}", "a = {t = 07:32,\n d = 1979-05-27T07:32,\n}",
    "a = {b = 1}}", "a = {{b = 1}}", "a = {b = 1}\n}", "a = {b = 1,\n}}",
)
add("a = {\r\n  b = 1,\r\n}\r\n", "a = {b = 1,\r\n c = 2}", "a = {\r\n# c\r\n}")
# Nesting in the new forms.
for n in (5, 50, 199, 200, 201):
    add("a = " + "{b = " * n + "1" + ",\n}" * n)
    add("a = " + "{\n" * n + "\n" * n)

# Things TOML 1.0 refused and 1.1 still refuses, and a few that did not change.
add("a = [1,\n2,]", "a = [,]", "a = [1,,2]", "a = 1,", "a = {b = 1}, c = 2", "[a]\nb = {\nc = 1,\n}\n[a.b]\nd = 1", "a = \"\\u00e9\\x41\"", "a = \"\\U0001F600\\e\"",
    "a = 07:32:00\nb = 07:32\n", "a=07:32\nb=07:33:44.5\nc=1979-05-27T07:32:00-08:00\nd=1979-05-27 07:32\n")

if __name__ == "__main__":
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "cases11.json")
    with open(out, "w", encoding="ascii", newline="\n") as f:
        f.write("[" + ",\n".join(json.dumps(c, ensure_ascii=True) for c in cases) + "\n]\n")
    sys.stderr.write("%d cases\n" % len(cases))
