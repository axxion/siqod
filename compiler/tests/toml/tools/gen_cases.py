#!/usr/bin/env python3
"""Writes `cases.json`: the TOML documents `src/main.sq` reads and writes, the same on every target.

The first part is by hand (the examples of the TOML 1.0 specification, every kind of value, every rule of tables, and
one document per kind of mistake); the second is made from the first by a seeded mutator (so a rerun gives the same
file), which is where the unusual inputs come from. Run it from anywhere: `python gen_cases.py [OUT]`.
"""
import datetime
import json
import os
import random
import sys

HAND = [
    # empty and comments
    "", "\n", "# only a comment", "# c\n# d\n", "\t \n  \n", "a=1", "a = 1\n", "a = 1 # trailing\n",
    "a=1\r\nb=2\r\n", "a=1\rb=2", "# bare \r in comment\r\n", "a = 1\n\n\n[t]\n\n",
    # keys
    "key = 'v'", "bare_key = 1\nbare-key = 2\n1234 = 3\n", "\"quoted key\" = 1\n'lit key' = 2\n", "\"\" = 1\n", "'' = 1",
    "a.b.c = 1", "a . b . c = 1", "a. \"b\" .c = 1", "3.14159 = 1", "\"a.b\" = 1\n",
    "a = 1\na = 2", "a = 1\n\"a\" = 2", "a.b = 1\na = 2", "a = 1\na.b = 2", "= 1", "a =", "a", "a b = 1", "a. = 1", ".a = 1",
    "a..b = 1", "é = 1", "\"é\" = 1", "a = 1 b = 2", "a = 1,", "[a] [b]", "[a]b = 1",
    # strings
    "s = \"hello\"", "s = \"a\\tb\\nc\\\\d\\\"e\\bf\\fg\\rh\"", "s = \"\\u00e9\\U0001F600\\u0000\"", "s = \"\\ud800\"", "s = \"\\U00110000\"",
    "s = \"\\u12\"", "s = \"\\x41\"", "s = \"\\e\"", "s = \"\\q\"", "s = \"unterminated", "s = \"line\nbreak\"", "s = \"tab\there\"",
    "s = \"\\u0041\\u00E9\\u4e2d\\U000000e9\"", "s = \"del\x7f\"", "s = \"nul\x00\"", "s = \"bell\x07\"",
    "s = 'literal \\n no escape'", "s = ''", "s = 'it''s'", "s = 'a\nb'", "s = 'tab\there'", "s = 'ctl\x01'",
    "s = \"\"\"\nRoses are red\nViolets are blue\"\"\"", "s = \"\"\"one\ntwo\"\"\"", "s = \"\"\"\n\nx\"\"\"", "s = \"\"\"a \\\n   b \\\n\n   c\"\"\"",
    "s = \"\"\"a \\   \n   b\"\"\"", "s = \"\"\"a \\  b\"\"\"", "s = \"\"\"quote\"\"\"\"", "s = \"\"\"two\"\"\"\"\"", "s = \"\"\"three\"\"\"\"\"\"",
    "s = \"\"\"a\"\"b\"\"\"", "s = \"\"\"\"\"\"", "s = \"\"\"\"\"\"\"", "s = \"\"\"unclosed", "s = \"\"\"a\\u00e9\\n\"\"\"", "s = \"\"\"a\rb\"\"\"",
    "s = \"\"\"\r\nx\r\ny\"\"\"", "s = \"\"\"tab\t\"\"\"", "s = \"\"\"ctl\x01\"\"\"", "s = \"\"\"\\q\"\"\"",
    "s = '''\nfirst\nsecond'''", "s = '''I [dw]on't need \\d{2} apples'''", "s = ''''quoted''''", "s = '''a''b'''", "s = ''''''", "s = '''x''''''",
    "s = '''unclosed", "s = '''\r\nx'''", "s = '''ctl\x01'''", "s = '''é'''", "s = \"日本語\"", "s = \"\U0001F600\"",
    "a = \"x\" b = 1", "a = \"x\"\"y\"", "a = \"x\" # c\n",
    # integers
    "i = 0", "i = +0", "i = -0", "i = 99", "i = +99", "i = -17", "i = 1_000", "i = 5_349_221", "i = 1_2_3", "i = 9223372036854775807",
    "i = -9223372036854775808", "i = 9223372036854775808", "i = -9223372036854775809", "i = 99999999999999999999999",
    "i = 0xDEADBEEF", "i = 0xdeadbeef", "i = 0xdead_beef", "i = 0x00_01", "i = 0o01234567", "i = 0o755", "i = 0b11010110", "i = 0b1_0",
    "i = 0x7FFFFFFFFFFFFFFF", "i = 0xFFFFFFFFFFFFFFFF", "i = 0x8000000000000000", "i = 0b" + "1" * 63, "i = 0b" + "1" * 64,
    "i = 0x", "i = 0xg", "i = 0o8", "i = 0b2", "i = 0b", "i = 01", "i = 00", "i = +01", "i = 1__0", "i = _1", "i = 1_", "i = 0x_1",
    "i = 0x1_", "i = +0x1", "i = -0x1", "i = 0X1", "i = 0B1", "i = 0O1", "i = 1 2", "i = 1a", "i = 0x1.5", "i = 1e", "i = --1", "i = +-1",
    "i = 0_0", "i = 0x0_0", "i = 1_000_",
    # floats
    "f = +1.0", "f = 3.1415", "f = -0.01", "f = 5e+22", "f = 1e06", "f = -2E-2", "f = 6.626e-34", "f = 224_617.445_991_228", "f = 1e1_0",
    "f = 0.0", "f = -0.0", "f = +0.0", "f = 0e0", "f = 1.0e0", "f = 123456789012345678901234567890.0", "f = 1e400", "f = -1e400", "f = 1e-400",
    "f = 2.2250738585072014e-308", "f = 5e-324", "f = 1.7976931348623157e308", "f = 0.1", "f = 0.30000000000000004", "f = 9007199254740993.0",
    "f = inf", "f = +inf", "f = -inf", "f = nan", "f = +nan", "f = -nan", "f = Inf", "f = NaN", "f = infinity", "f = nano", "f = in",
    "f = .5", "f = 5.", "f = 1.e3", "f = 1.5.5", "f = 1e5.5", "f = 1_.0", "f = 1._0", "f = 1.0_", "f = 01.5", "f = 1e+", "f = 1E5", "f = 1e5e5",
    "f = +.5", "f = -.5", "f = 0.5e", "f = 1.0e+_1", "f = 1e_1",
    # booleans
    "b = true\nc = false", "b = True", "b = TRUE", "b = tru", "b = truefalse", "b = true false", "b = falsey", "b = t",
    # dates
    "d = 1979-05-27T07:32:00Z", "d = 1979-05-27T07:32:00-08:00", "d = 1979-05-27T00:32:00.999999-07:00", "d = 1979-05-27T07:32:00",
    "d = 1979-05-27T00:32:00.999999", "d = 1979-05-27", "d = 07:32:00", "d = 00:32:00.999999", "d = 1979-05-27 07:32:00Z", "d = 1979-05-27 07:32:00",
    "d = 1979-05-27t07:32:00z", "d = 1979-05-27T07:32:00.5Z", "d = 1979-05-27T07:32:00.123456789Z", "d = 1979-05-27T07:32:00.1234567891234Z",
    "d = 1979-05-27T07:32:00+05:30", "d = 1979-05-27T07:32:00+00:00", "d = 1979-05-27T07:32:00-00:00", "d = 1979-05-27T07:32:00+23:59",
    "d = 1979-05-27T07:32:00+24:00", "d = 1979-05-27T07:32:00+05:60", "d = 1979-05-27T07:32:00+0530", "d = 1979-05-27T07:32:00+05",
    "d = 1979-05-27T07:32:00 +01:00", "d = 1979-05-27T07:32", "d = 1979-05-27T07", "d = 1979-05-27T", "d = 1979-05-27 ", "d = 1979-05-27 # c",
    "d = 1979-05-27 x", "d = 1979-05-27T07:32:00.Z", "d = 1979-05-27T07:32:00.", "d = 07:32", "d = 7:32:00", "d = 07:32:00.", "d = 07:32:00Z",
    "d = 24:00:00", "d = 23:60:00", "d = 00:00:00", "d = 23:59:59.999999999", "d = 1979-13-01", "d = 1979-00-01", "d = 1979-01-00", "d = 1979-01-32",
    "d = 1979-02-29", "d = 1980-02-29", "d = 1900-02-29", "d = 2000-02-29", "d = 1979-04-31", "d = 9999-12-31T23:59:59.999Z", "d = 0001-01-01",
    "d = 1979-5-27", "d = 79-05-27", "d = 19790-05-27", "d = 1979/05/27", "d = 1979-05-27T07:32:00ZZ", "d = 1979-05-27T07:32:00Zx",
    "d = 1979-05-27T07:32:00-08:00:00", "d = 1979-05-27T25:00:00Z", "d = 1979-05-27T07:61:00Z", "d = 2024-03-10T02:30:00-05:00",
    "d = [1979-05-27, 07:32:00, 1979-05-27T07:32:00Z]", "d = {a = 1979-05-27 }", "d = 1979-05-27T07:32:00.5-12:30", "d = 1969-12-31T23:59:59.001Z",
    "d = 1969-12-31T23:59:59.999999-00:01", "d = 0100-03-01T00:00:00Z",
    # arrays
    "a = []", "a = [ ]", "a = [1, 2, 3]", "a = [1, 2, 3,]", "a = [1,\n2,\n3\n]", "a = [\n  1, # one\n  2, # two\n]", "a = [[1, 2], [\"a\", \"b\"]]",
    "a = [1, \"two\", 3.0, true, 1979-05-27, [1], {x = 1}]", "a = [,]", "a = [1,,2]", "a = [1 2]", "a = [1", "a = [1,", "a = [\n", "a = ]", "a = [ # c\n]",
    "a = [{ x = 1 }, { x = 2 }]", "a = [[[[[[1]]]]]]", "a = [\"\"\"x\"\"\", '''y''']", "a = [1]\na = [2]", "a = [\n#c\n1\n#d\n]\n",
    "a = [1,\n\n\n 2]", "a = [\t1 ,\t2 ]", "a = [1]b", "a = [{}]", "a = [[]]", "a = [ [], [ ] ]",
    # inline tables
    "t = {}", "t = { }", "t = {a = 1}", "t = { a = 1, b = \"x\", c = [1, 2] }", "t = {a.b = 1, a.c = 2}", "t = {a = {b = {c = 1}}}", "t = {a = 1,}", "t = {,}",
    "t = {a = 1,,b = 2}", "t = {a = 1\n}", "t = {\na = 1}", "t = {a = 1, a = 2}", "t = {a.b = 1, a = 2}", "t = {a = 1, a.b = 2}", "t = {a", "t = {a =", "t = {a = 1",
    "t = {a = 1} b", "t = { a = 1 } # c", "t = {a = 1}\nt.b = 2", "t = {a = 1}\n[t]", "t = {a = 1}\n[t.b]", "t = {a = {b = 1}}\n[t.a]", "t = {a.b = 1}\n[t.a]",
    "t = {a.b = 1}\nt.a.c = 2", "t = {a = # c\n1}", "t = { \"x y\" = 1, 'z' = 2 }", "t = {a = 1}\nt = {b = 2}",
    # tables
    "[a]\nb = 1", "[a]\n[b]", "[a]\n[a]", "[a.b]\n[a]", "[a]\n[a.b]", "[a.b.c]\nd = 1\n[a]\ne = 2", "[a]\nb = 1\n[a.c]\nd = 2", "[ a . b ]\nc = 1",
    "[\"a.b\"]\nc = 1", "[a.\"b.c\".d]\ne = 1", "[a]\nb.c = 1\n[a.b.d]\ne = 2", "[a]\nb.c = 1\n[a.b]\n", "[a]\nb.c = 1\n[a.b.c]\n", "[a]\nb = 1\n[a.b]",
    "[a.b]\nc = 1\n[a]\nb.c.d = 2", "[a.b.c]\nz = 9\n[a]\nb.c.t = 1", "[a]\nb.c = 1\n[x]\n[a.b.d]\n", "[]", "[a", "[a]]", "[[a]", "a]", "[a.]", "[.a]", "[a..b]",
    "[a] # c\nb = 1", "[a]b=1", "[a]\n[b]\nc = 1\n[a.c]\n", "[ [a] ]", "[[ a ]]", "[[a]]\n[[a]]", "[[a]]\nb = 1\n[[a]]\nb = 2",
    "[[a]]\n[a.b]\nc = 1", "[[a]]\n[a.b]\nc = 1\n[[a]]\n[a.b]\nc = 2", "[[a.b]]\nc = 1\n[[a.b]]\nc = 2", "[[a]]\n[[a.b]]\n[[a.b]]\n[[a]]\n[[a.b]]",
    "[a]\n[[a]]", "[[a]]\n[a]", "a = [1]\n[[a]]", "a = 1\n[[a]]", "a = 1\n[a]", "[a]\nb = 1\n[a.b.c]", "a = {}\n[[a]]", "[[a]]\n[a.b]\n[a]",
    "[[a]]\nb.c = 1\nb.d = 2\n[[a]]\nb.c = 3", "[[a]]\nb.c = 1\n[a.b]", "[[fruits]]\nname = \"apple\"\n[fruits.physical]\ncolor = \"red\"\n[[fruits.varieties]]\nname = \"red delicious\"\n[[fruits]]\nname = \"banana\"\n",
    "x = 1\n[x.y]", "[x]\ny = 1\n[x.y.z]", "[a.b]\n[a.b.c]\n[a.d]\n", "[a]\n[b]\n[a.c]\n[b.c]\n", "[[a]]\n[[a]]\n[a.b]\n", "[a]\nb = [{c = 1}]\n[a.b.d]",
    "a.b.c = 1\n[a.b.d]\ne = 1", "a.b.c = 1\n[a.b]\n", "a.b.c = 1\n[a]\n", "a.b = 1\nc = 2\na.d = 3", "[t]\na.b = 1\n[u]\n[t.a.c]\n", "[t]\na.b = 1\n[u]\nt.a.x = 1",
    # whole documents
    "# This is a TOML document\n\ntitle = \"TOML Example\"\n\n[owner]\nname = \"Tom Preston-Werner\"\ndob = 1979-05-27T07:32:00-08:00\n\n[database]\nenabled = true\nports = [ 8000, 8001, 8002 ]\ndata = [ [\"delta\", \"phi\"], [3.14] ]\ntemp_targets = { cpu = 79.5, case = 72.0 }\n\n[servers]\n\n[servers.alpha]\nip = \"10.0.0.1\"\nrole = \"frontend\"\n\n[servers.beta]\nip = \"10.0.0.2\"\nrole = \"backend\"\n",
    "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2027\"\n\n[caps]\nallow = [\"io\", \"fs\"]\n\n[deps]\nfoo = { path = \"../foo\", caps = [\"net\"] }\n",
    "[[products]]\nname = \"Hammer\"\nsku = 738594937\n\n[[products]]  # empty table within the array\n\n[[products]]\nname = \"Nail\"\nsku = 284758393\n\ncolor = \"gray\"\n",
    "# Top-level table begins.\nname = \"Fido\"\nbreed = \"pug\"\n\n# Top-level table ends.\n[owner]\nname = \"Regina Dogman\"\nmember_since = 1999-08-04\n",
    "fruit.apple.color = \"red\"\nfruit.apple.taste.sweet = true\n\n# fruit.apple.taste = 1  # INVALID\n[fruit.apple.texture]  # you can add sub-tables\nsmooth = true\n",
    "[fruit]\napple.color = \"red\"\napple.taste.sweet = true\n\n[fruit.apple]  # INVALID\n",
    "[fruit]\napple.color = \"red\"\napple.taste.sweet = true\n\n[fruit.apple.taste]  # INVALID\n",
    "[fruit]\napple.color = \"red\"\napple.taste.sweet = true\n\n[fruit.apple.texture]  # you can add sub-tables\nsmooth = true\n",
    "[dog.\"tater.man\"]\ntype.name = \"pug\"\n", "[a.b.c]\n[a]\n[a.b]\n", "# a\n[a]\n# b\nk = 1 # c\n# d\n[b]\n",
    "a = 1\n[b]\nc = 2\n[b.d]\ne = 3\n[[f]]\ng = 4\n[[f]]\ng = 5\n[f.h]\ni = 6\n",
    "[a]\nb = \"\"\"\nx\ny\"\"\"\nc = '''\nz'''\nd = [ \"\"\"p\"\"\",\n  '''q''' ]\n",
    "\ufeffa = 1", "a = 1\u00a0", "a\u00a0= 1", "a = \u201cx\u201d",
]

# ---- Random documents that are valid: a model of nested tables written in a random style.

KEYS = ["a", "b", "c", "key", "k-1", "k_2", "x", "name", "é", "a b", "", "a.b", "\"q\"", "tab\t", "日本", "1", "true", "type", "value"]


def key_text(rng, k):
    if k and all(c.isascii() and (c.isalnum() or c in "-_") for c in k) and rng.random() < 0.8:
        return k
    if "'" not in k and not any(ord(c) < 32 or ord(c) == 127 for c in k) and rng.random() < 0.4:
        return "'" + k + "'"
    return json.dumps(k, ensure_ascii=rng.random() < 0.5)


def str_text(rng, s):
    kind = rng.randrange(4)
    if kind == 1 and "'" not in s and not any((ord(c) < 32 and c not in "\t") or ord(c) == 127 for c in s):
        return "'" + s + "'"
    if kind == 2 and "\"\"\"" not in s:
        body = s.replace("\\", "\\\\").replace("\r", "\\r").replace("\b", "\\b").replace("\f", "\\f")
        body = "".join("\\u%04x" % ord(c) if (ord(c) < 32 and c not in "\t\n") or ord(c) == 127 else c for c in body)
        if body.endswith("\""):
            body = body[:-1] + "\\\""
        return "\"\"\"" + rng.choice(["", "\n"]) + body + "\"\"\""
    if kind == 3 and "'''" not in s and not s.endswith("'") and not any((ord(c) < 32 and c not in "\t\n") or ord(c) == 127 for c in s) and "\r" not in s:
        return "'''" + rng.choice(["", "\n"]) + s + "'''"
    out = []
    for c in s:
        if c == "\"":
            out.append("\\\"")
        elif c == "\\":
            out.append("\\\\")
        elif c == "\n":
            out.append("\\n")
        elif c == "\t":
            out.append("\\t" if rng.random() < 0.5 else "\t")
        elif ord(c) < 32 or ord(c) == 127:
            out.append("\\u%04X" % ord(c))
        elif ord(c) > 0xFFFF and rng.random() < 0.5:
            out.append("\\U%08x" % ord(c))
        else:
            out.append(c)
    return "\"" + "".join(out) + "\""


STRINGS = ["", "plain", "with \"quotes\" and \\ backslash", "tab\there", "line\nbreak", "é日本語\U0001F600", "ctl\x01\x7f", "it's", "''' and \"\"\"", "trailing\"", "trailing'", "  spaces  ", "\r\n", "back\\n"]


def value(rng, depth=0):
    r = rng.randrange(14 if depth < 3 else 11)
    if r == 0:
        return rng.choice(STRINGS) + rng.choice(["", "", "x"])
    if r == 1:
        return rng.choice([0, 1, -1, 42, 9223372036854775807, -9223372036854775808, rng.randint(-10**6, 10**6), rng.randint(-2**63, 2**63 - 1)])
    if r == 2:
        return rng.choice([0.0, -0.0, 1.5, 3.14159, 1e22, 1e-7, 5e-324, 1.7976931348623157e308, float("inf"), float("-inf"), float("nan"), rng.uniform(-1e6, 1e6), rng.random() * 10 ** rng.randint(-30, 30)])
    if r == 3:
        return rng.random() < 0.5
    if r == 4:
        return datetime.date(rng.randint(1, 9999), rng.randint(1, 12), rng.randint(1, 28))
    if r == 5:
        return datetime.time(rng.randint(0, 23), rng.randint(0, 59), rng.randint(0, 59), rng.choice([0, 0, 500000, rng.randint(0, 999999)]))
    if r == 6:
        return datetime.datetime(rng.randint(1, 9999), rng.randint(1, 12), rng.randint(1, 28), rng.randint(0, 23), rng.randint(0, 59), rng.randint(0, 59), rng.choice([0, 120000, rng.randint(0, 999999)]))
    if r == 7:
        off = rng.choice([0, 3600, -18000, 19800, -12600, 45900, 86340 - 60, -86340 + 60])
        return datetime.datetime(rng.randint(1, 9999), rng.randint(1, 12), rng.randint(1, 28), rng.randint(0, 23), rng.randint(0, 59), rng.randint(0, 59), rng.choice([0, 120000, rng.randint(0, 999999)]), tzinfo=datetime.timezone(datetime.timedelta(seconds=off)))
    if r in (8, 9, 10):
        return rng.choice([0, 7, "s", True, 2.5, -3])
    if r in (11, 12):
        return [value(rng, depth + 1) for _ in range(rng.choice([0, 1, 2, 3, 5]))]
    return table(rng, depth + 1, 3)


def table(rng, depth=0, width=4):
    t = {}
    for _ in range(rng.randint(0, width)):
        t[rng.choice(KEYS)] = value(rng, depth + 1)
    return t


def scalar_text(rng, v):
    if isinstance(v, bool):
        return "true" if v else "false"
    if isinstance(v, int):
        t = str(v)
        r = rng.random()
        if r < 0.15 and v >= 0:
            return rng.choice(["0x%X", "0x%x", "0o%o", "0b%s"]) % (bin(v)[2:] if False else v) if False else (("0x%x" % v) if rng.random() < 0.5 else ("0o%o" % v))
        if r < 0.3 and abs(v) > 999:
            digits = str(abs(v))
            parts = []
            while digits:
                parts.insert(0, digits[-3:])
                digits = digits[:-3]
            return ("-" if v < 0 else rng.choice(["", "+"])) + "_".join(parts)
        return t
    if isinstance(v, float):
        if v != v:
            return rng.choice(["nan", "+nan", "-nan"])
        if v in (float("inf"), float("-inf")):
            return ("-inf" if v < 0 else rng.choice(["inf", "+inf"]))
        t = repr(v)
        if "e" in t and rng.random() < 0.3:
            t = t.replace("e", "E")
        return t
    if isinstance(v, str):
        return str_text(rng, v)
    if isinstance(v, datetime.datetime):
        sep = rng.choice(["T", "T", "t", " "])
        us = "" if v.microsecond == 0 and rng.random() < 0.7 else ".%06d" % v.microsecond
        if rng.random() < 0.3 and us:
            us = us.rstrip("0") or ".0"
        base = "%04d-%02d-%02d%s%02d:%02d:%02d%s" % (v.year, v.month, v.day, sep, v.hour, v.minute, v.second, us)
        if v.tzinfo is None:
            return base
        off = int(v.utcoffset().total_seconds())
        if off == 0 and rng.random() < 0.6:
            return base + rng.choice(["Z", "z"])
        return base + "%s%02d:%02d" % ("+" if off >= 0 else "-", abs(off) // 3600, abs(off) // 60 % 60)
    if isinstance(v, datetime.date):
        return "%04d-%02d-%02d" % (v.year, v.month, v.day)
    if isinstance(v, datetime.time):
        return "%02d:%02d:%02d" % (v.hour, v.minute, v.second) + ("" if v.microsecond == 0 else ".%06d" % v.microsecond)
    raise TypeError(v)


def inline(rng, v):
    if isinstance(v, dict):
        return "{" + rng.choice(["", " "]) + (", ".join(key_text(rng, k) + " = " + inline(rng, x) for k, x in v.items())) + rng.choice(["", " "]) + "}" if v else rng.choice(["{}", "{ }"])
    if isinstance(v, list):
        if rng.random() < 0.3 and v:
            return "[\n" + "".join("  " + inline(rng, x) + ",\n" for x in v) + "]"
        return "[" + ", ".join(inline(rng, x) for x in v) + rng.choice(["", ""]) + "]"
    return scalar_text(rng, v)


def flat_ok(v):
    """Whether a table can be written with dotted keys and inline values only (no header inside)."""
    return isinstance(v, dict) and len(v) > 0


def dotted(rng, prefix, t, out):
    for k, v in t.items():
        p = prefix + [key_text(rng, k)]
        if isinstance(v, dict) and v and rng.random() < 0.5:
            dotted(rng, p, v, out)
        else:
            out.append((" . " if rng.random() < 0.1 else ".").join(p) + " = " + inline(rng, v))


def emit(rng, t, path, out):
    heads = []
    for k, v in t.items():
        if isinstance(v, dict) and v and rng.random() < 0.3:
            dotted(rng, [key_text(rng, k)], v, out)
        elif isinstance(v, dict) and rng.random() < 0.6:
            heads.append((k, v))
        elif isinstance(v, list) and v and all(isinstance(x, dict) for x in v) and rng.random() < 0.7:
            heads.append((k, v))
        else:
            out.append(key_text(rng, k) + " = " + inline(rng, v) + rng.choice(["", "", " # note"]))
    for k, v in heads:
        p = path + [key_text(rng, k)]
        if isinstance(v, dict):
            out.append("")
            out.append("[" + ".".join(p) + "]" + rng.choice(["", " # c"]))
            emit(rng, v, path + [key_text(rng, k)], out)
        else:
            for x in v:
                out.append("")
                out.append("[[" + ".".join(p) + "]]")
                emit(rng, x, p, out)


def random_doc(rng):
    out = []
    if rng.random() < 0.2:
        out.append("# generated")
    emit(rng, table(rng, 0, 6), [], out)
    return "\n".join(out) + rng.choice(["", "\n", "\n\n"])

def mutate(rng, text, pool):
    ops = rng.randint(1, 3)
    for _ in range(ops):
        kind = rng.randrange(8)
        n = len(text)
        if kind == 0 and n:
            i = rng.randrange(n)
            text = text[:i] + text[i + 1:]
        elif kind == 1:
            i = rng.randrange(n + 1)
            text = text[:i] + rng.choice(pool) + text[i:]
        elif kind == 2 and n:
            i = rng.randrange(n)
            text = text[:i] + rng.choice(pool) + text[i + 1:]
        elif kind == 3 and n:
            lines = text.split("\n")
            i = rng.randrange(len(lines))
            lines.insert(rng.randrange(len(lines) + 1), lines[i])
            text = "\n".join(lines)
        elif kind == 4 and n:
            lines = text.split("\n")
            if len(lines) > 1:
                i = rng.randrange(len(lines))
                del lines[i]
                text = "\n".join(lines)
        elif kind == 5 and n:
            i = rng.randrange(n)
            j = min(n, i + rng.randint(1, 12))
            text = text[:i] + text[j:]
        elif kind == 6 and n:
            lines = text.split("\n")
            if len(lines) > 1:
                i, j = rng.randrange(len(lines)), rng.randrange(len(lines))
                lines[i], lines[j] = lines[j], lines[i]
                text = "\n".join(lines)
        elif kind == 7 and n:
            i = rng.randrange(n)
            j = min(n, i + rng.randint(1, 20))
            text = text[:j] + text[i:j] + text[j:]
    return text


POOL = list("[]{}=.,\"'#\n\n  \t0123456789-+_:TZeEoxb\\aAfFtrunil") + [
    "\"\"\"", "'''", "[[", "]]", "\\u", "\\n", "1979-05-27", "07:32:00", "T07:32:00Z", "inf", "nan", "true", "false", "0x", "e+", "\r\n", "\r", "\u00e9",
    "\U0001F600", "\x00", "\x7f", "\x01", "= ", " = ", "a.", ".b", "[a]", "[[a]]", "{", "}", "-00:00", ".5", "_1",
]


def main():
    out = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "cases.json")
    rng = random.Random(20261206)
    cases = list(HAND)
    seeds = [c for c in HAND if len(c) > 8]
    for _ in range(700):
        cases.append(random_doc(rng))
    for _ in range(2200):
        cases.append(mutate(rng, rng.choice(seeds), POOL))
    # Hostile shapes: deep nesting, long keys, many keys, long strings.
    cases.append("a = " + "[" * 150 + "1" + "]" * 150)
    cases.append("a = " + "[" * 250 + "]" * 250)
    cases.append("a = " + "{a = " * 150 + "1" + "}" * 150)
    cases.append("a = " + "{a = " * 250 + "1" + "}" * 250)
    cases.append("[" + ".".join(["a"] * 150) + "]\nx = 1")
    cases.append("[" + ".".join(["a"] * 250) + "]\nx = 1")
    cases.append(".".join(["a"] * 150) + " = 1")
    cases.append(".".join(["a"] * 250) + " = 1")
    cases.append("\n".join("k%d = %d" % (i, i) for i in range(400)))
    cases.append("\n".join("[[t]]\nv = %d" % i for i in range(120)))
    cases.append("s = \"" + "x" * 5000 + "\"")
    cases.append("s = \"\"\"" + "line\n" * 800 + "\"\"\"")
    cases.append("a = [" + ",".join(str(i) for i in range(1500)) + "]")
    cases.append("a = [" * 40 + "]" * 39)
    # 6.6d2: integers beyond 64 bits (a Big, up to 2^14284) and nanoseconds in date-times
    for lit in ["18446744073709551616", "-18446744073709551616", "+18446744073709551616", "340_282_366_920_938_463_463_374_607_431_768_211_456",
                "0x1_0000_0000_0000_0000", "0xFFFFFFFFFFFFFFFFFFFFFFFF", "0o2000000000000000000000", "0b1" + "0" * 64, "0b1" + "0" * 63,
                "1" + "0" * 4299, "-1" + "0" * 4299, "1" + "0" * 4300, "9" * 4300, "0x" + "f" * 3500, "0x" + "f" * 4300, "0x" + "f" * 4301,
                "0x" + "0" * 5000 + "1", "0b" + "1" * 14284, "0b1" + "0" * 14284, "0x1" + "0" * 3570, "0x1" + "0" * 3571, "0o1" + "7" * 4000,
                "9223372036854775808_0", "1_" + "0" * 30, "0xFFFFFFFFFFFFFFFF_F", "[9223372036854775808, 1, 99999999999999999999]"]:
        cases.append("i = " + lit)
    cases.append("a = {b = 99999999999999999999999}\n[c]\nd = -99999999999999999999999\n[[e]]\nf = 0xFFFFFFFFFFFFFFFFF")
    cases.append("a = 99999999999999999999999\na = 1")
    for lit in ["1979-05-27T07:32:00.123456Z", "1979-05-27T07:32:00.1234567Z", "1979-05-27T07:32:00.000000001Z", "1979-05-27T07:32:00.999999999Z",
                "1979-05-27T07:32:00.123000001+05:30", "1979-05-27T07:32:00.000999-08:00", "1979-05-27T07:32:00.123456789", "1979-05-27 07:32:00.000000001",
                "1979-05-27T07:32:00.1230000Z", "1979-05-27T07:32:00.000000000Z", "1979-05-27T07:32:60.0000009Z", "1979-05-27T07:32:00.123456789123456789Z",
                "1979-05-27T07:32:00.12345678-00:00", "1979-05-27T23:59:59.9999999+00:00", "9999-12-31T23:59:59.999999999Z", "0001-01-01T00:00:00.000000001",
                "07:32:00.000000001", "[1979-05-27T07:32:00.1234Z, 1979-05-27T07:32:00.1Z]"]:
        cases.append("d = " + lit)
    cases.append("a = 1979-05-27T07:32:00.123456789Z\n[t]\nb = 1979-05-27T07:32:00.000000001\n[[u]]\nc = 1979-05-27T07:32:00.5-01:00")
    seen = set()
    uniq = []
    for c in cases:
        if c not in seen:
            seen.add(c)
            uniq.append(c)
    with open(out, "w", encoding="ascii", newline="\n") as f:
        json.dump(uniq, f, ensure_ascii=True, separators=(",\n", ""))
        f.write("\n")
    print(len(uniq), "cases ->", out)


if __name__ == "__main__":
    main()
