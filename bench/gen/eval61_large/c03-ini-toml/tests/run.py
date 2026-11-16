import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
from concurrent.futures import ThreadPoolExecutor


def parallel(fn, items):
    with ThreadPoolExecutor(6) as ex:
        return list(ex.map(fn, items))


def conf(text, *extra):
    with Workdir() as w:
        p = w.p("app.toml")
        open(p, "w", encoding="utf-8", newline="").write(text)
        return run_ok([p] + list(extra)).replace("\r\n", "\n").rstrip("\n")


@test("sections, scalars and sorted listing")
def t1():
    doc = """# server config
title = "My App"
debug = false

[server]
host = "localhost"   # the host
port = 8080
ratio = 0.75

[database]
name = 'mydb'
pool = 10
enabled = true
"""
    want = """database.enabled = bool true
database.name = str "mydb"
database.pool = int 10
debug = bool false
server.host = str "localhost"
server.port = int 8080
server.ratio = float 0.75
title = str "My App\""""
    check_eq(conf(doc), want)


@test("number forms")
def t2():
    doc = "a = 1_000_000\nb = +42\nc = -17\nd = 0\ne = 3.14\nf = -0.5\ng = 1e3\nh = 6.02E+23\ni = 5_0.25e-2\nj = +1.5\n"
    want = """a = int 1000000
b = int 42
c = int -17
d = int 0
e = float 3.14
f = float -0.5
g = float 1e3
h = float 6.02E+23
i = float 50.25e-2
j = float 1.5"""
    check_eq(conf(doc), want)


@test("strings and escapes")
def t3():
    doc = r'''a = "tab\there"
b = "quote \" and backslash \\ end"
c = 'literal \n stays'
d = "line\nbreak\rcr"
e = ""
f = "# not a comment"  # but this is
g = "café"
'''.replace(r"é", "é")
    want = r'''a = str "tab\there"
b = str "quote \" and backslash \\ end"
c = str "literal \\n stays"
d = str "line\nbreak\rcr"
e = str ""
f = str "# not a comment"
g = str "caf''' + "é" + '"'
    check_eq(conf(doc), want)


@test("arrays: nested, multi-line, comments, trailing comma")
def t4():
    doc = """a = []
b = [1, 2, 3]
c = [ "x", 'y', true, 1.5 ]
d = [[1, 2], [], ["z"]]
e = [
  1,   # one
  2,
  # a comment line

  3,
]
f = [[
  "deep"
]]
"""
    want = """a = array []
b = array [1, 2, 3]
c = array ["x", "y", true, 1.5]
d = array [[1, 2], [], ["z"]]
e = array [1, 2, 3]
f = array [["deep"]]"""
    check_eq(conf(doc), want)


@test("dotted keys and tables, ordering by full key")
def t5():
    doc = """z = 1
a.b = 2
a.c.d = 3
[x.y]
k = "v"
[x]
a-b = 1
a_b = 2
[x.y.z]
n = 0
[a.e]
f = 4
"""
    want = """a.b = int 2
a.c.d = int 3
a.e.f = int 4
x.a-b = int 1
x.a_b = int 2
x.y.k = str "v"
x.y.z.n = int 0
z = int 1"""
    check_eq(conf(doc), want)


@test("GET: value, table, missing")
def t6():
    doc = "name = \"n\"\nlist = [1, [2, 3], \"s\"]\n[db]\nport = 5432\nhost = \"h\"\n[db.pool]\nsize = 4\n"
    with Workdir() as w:
        p = w.p("c.toml")
        open(p, "w", newline="").write(doc)
        cases = [
            (["GET", "name"], '"n"'),
            (["GET", "list"], '[1, [2, 3], "s"]'),
            (["GET", "db.port"], "5432"),
            (["GET", "db"], 'db.host = str "h"\ndb.pool.size = int 4\ndb.port = int 5432'),
            (["GET", "db.pool"], "db.pool.size = int 4"),
            (["GET", "db.nope"], "error: no such key 'db.nope'"),
            (["GET", "nope"], "error: no such key 'nope'"),
        ]
        check_eq(run_ok([p, "GET"] + [a[1] for a, _ in cases]), "\n".join(w for _, w in cases))


@test("syntax errors name the line")
def t7():
    cases = [
        ("a = 1\nb 2\n", "error: line 2: expected '='"),
        ("a = 1\nb =\n", "error: line 2: invalid value"),
        ("\n\nc = nope\n", "error: line 3: invalid value"),
        ("a = 01\n", "error: line 1: invalid value"),
        ("a = 1__0\n", "error: line 1: invalid value"),
        ("a = 1.\n", "error: line 1: invalid value"),
        ("a = 1 2\n", "error: line 1: trailing characters after value"),
        ("a = \"abc\nb = 1\n", "error: line 1: unterminated string"),
        ('a = "x\\q"\n', "error: line 1: invalid escape"),
        ("a = [1, 2\nb = 3\n", "error: line 2: expected ',' or ']'"),
        ("a = [1,\n2,\n", "error: line 1: unterminated array"),
        ("a = [1 2]\n", "error: line 1: expected ',' or ']'"),
        ("[a\nb = 1\n", "error: line 1: invalid table header"),
        ("[a b]\n", "error: line 1: invalid table header"),
        ("[[a]]\n", "error: line 1: invalid table header"),
        ("x = 1\n[t] extra\n", "error: line 2: invalid table header"),
        ("a\"b = 1\n", "error: line 1: invalid key"),
        ("= 1\n", "error: line 1: invalid key"),
    ]
    parallel(lambda c: check_eq(conf(c[0]), c[1], "document %r" % c[0]), cases)


@test("structure errors: duplicates and non-tables")
def t8():
    cases = [
        ("a = 1\nb = 2\na = 3\n", "error: line 3: duplicate key 'a'"),
        ("[t]\nk = 1\n[t]\n", "error: line 3: duplicate table 't'"),
        ("[t]\nk = 1\nk = 2\n", "error: line 3: duplicate key 't.k'"),
        ("a = 1\na.b = 2\n", "error: line 2: 'a' is not a table"),
        ("a = 1\n[a]\n", "error: line 2: 'a' is not a table"),
        ("a = 1\n[a.b]\n", "error: line 2: 'a' is not a table"),
        ("a.b = 1\na = 2\n", "error: line 2: duplicate key 'a'"),
        ("[a.b]\nx = 1\n[a]\ny = 2\n", None),
    ]
    parallel(lambda c: check_eq(conf(c[0]), c[1], "document %r" % c[0]), [c for c in cases if c[1] is not None])
    check_eq(conf(cases[-1][0]), "a.b.x = int 1\na.y = int 2")


@test("CRLF line endings, tabs and spacing")
def t9():
    doc = "a=1\r\n\t[ s ]\t# c\r\n  b  =\t\"x\"  \r\nc = [\r\n 1,\r\n 2\r\n]\r\n"
    check_eq(conf(doc), 'a = int 1\ns.b = str "x"\ns.c = array [1, 2]')


@test("a larger file")
def t10():
    lines = []
    want = []
    for s in range(30):
        lines.append("[sec%02d]" % s)
        for k in range(10):
            lines.append("key%d = %d" % (k, s * 100 + k))
            lines.append("name%d = \"v%d_%d\"  # c" % (k, s, k))
            want.append(("sec%02d.key%d" % (s, k), "int %d" % (s * 100 + k)))
            want.append(("sec%02d.name%d" % (s, k), 'str "v%d_%d"' % (s, k)))
    want.sort()
    out = conf("\n".join(lines) + "\n")
    check_eq(out, "\n".join("%s = %s" % kv for kv in want))


main("c03-ini-toml")
