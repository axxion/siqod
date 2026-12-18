import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

SETUP = """CREATE TABLE users (id int, name text, age int)
INSERT INTO users VALUES (1, 'Ann Lee', 30)
INSERT INTO users VALUES (2, 'bob', 25)
INSERT INTO users VALUES (3, 'Cy, the third', 41)
INSERT INTO users VALUES (4, 'dee', 25)
INSERT INTO users VALUES (5, '', -7)
"""


def go(text):
    with Workdir() as w:
        p = w.file("script.sql", text)
        return run_ok([p])


@test("create, insert, select star")
def t1():
    check_eq(go(SETUP + "SELECT * FROM users\n"),
             "id|name|age\n1|Ann Lee|30\n2|bob|25\n3|Cy, the third|41\n4|dee|25\n5||-7\n(5 rows)")


@test("select columns in the order given")
def t2():
    check_eq(go(SETUP + "SELECT age, name FROM users\n"),
             "age|name\n30|Ann Lee\n25|bob\n41|Cy, the third\n25|dee\n-7|\n(5 rows)")


@test("where with every operator and AND")
def t3():
    check_eq(go(SETUP + "SELECT id FROM users WHERE age = 25\nSELECT id FROM users WHERE age != 25\n"
                "SELECT id FROM users WHERE age < 25\nSELECT id FROM users WHERE age <= 25\n"
                "SELECT id FROM users WHERE age > 25\nSELECT id FROM users WHERE age >= 30 AND id < 3\n"
                "SELECT id FROM users WHERE name = 'bob' AND age = 25 AND id = 2\n"),
             "id\n2\n4\n(2 rows)\nid\n1\n3\n5\n(3 rows)\nid\n5\n(1 rows)\nid\n2\n4\n5\n(3 rows)\n"
             "id\n1\n3\n(2 rows)\nid\n1\n(1 rows)\nid\n2\n(1 rows)")


@test("text comparison is by bytes")
def t4():
    check_eq(go(SETUP + "SELECT name FROM users WHERE name > 'Z'\nSELECT name FROM users WHERE name < 'B'\n"),
             "name\nbob\ndee\n(2 rows)\nname\nAnn Lee\n\n(2 rows)")


@test("order by, descending, stable")
def t5():
    check_eq(go(SETUP + "SELECT id, age FROM users ORDER BY age\nSELECT id, age FROM users ORDER BY age DESC\n"
                "SELECT name FROM users WHERE age >= 25 ORDER BY name DESC\n"),
             "id|age\n5|-7\n2|25\n4|25\n1|30\n3|41\n(5 rows)\nid|age\n3|41\n1|30\n2|25\n4|25\n5|-7\n(5 rows)\n"
             "name\ndee\nbob\nCy, the third\nAnn Lee\n(4 rows)")


@test("count")
def t6():
    check_eq(go(SETUP + "SELECT COUNT(*) FROM users\nSELECT COUNT(*) FROM users WHERE age = 25\nSELECT COUNT(*) FROM users WHERE id > 99\n"),
             "count\n5\n(1 rows)\ncount\n2\n(1 rows)\ncount\n0\n(1 rows)")


@test("update and delete report counts")
def t7():
    check_eq(go(SETUP + "UPDATE users SET age = 26 WHERE age = 25\nUPDATE users SET name = 'x'\nDELETE FROM users WHERE id >= 4\n"
                "DELETE FROM users WHERE id = 99\nSELECT * FROM users\nDELETE FROM users\nSELECT COUNT(*) FROM users\n"),
             "updated 2\nupdated 5\ndeleted 2\ndeleted 0\nid|name|age\n1|x|30\n2|x|26\n3|x|41\n(3 rows)\ndeleted 3\ncount\n0\n(1 rows)")


@test("errors name the line and keep going")
def t8():
    script = (
        "CREATE TABLE t (a int, b text)\n"       # 1
        "CREATE TABLE t (a int)\n"               # 2
        "INSERT INTO nope VALUES (1)\n"           # 3
        "INSERT INTO t VALUES (1)\n"              # 4
        "INSERT INTO t VALUES (1, 2)\n"           # 5
        "INSERT INTO t VALUES ('x', 'y')\n"       # 6
        "INSERT INTO t VALUES (1, 'ok')\n"        # 7
        "SELECT z FROM t\n"                       # 8
        "SELECT * FROM t WHERE z = 1\n"           # 9
        "SELECT * FROM t WHERE a = 'x'\n"         # 10
        "SELECT * FROM t ORDER BY z\n"            # 11
        "UPDATE t SET b = 5\n"                    # 12
        "UPDATE t SET q = 5\n"                    # 13
        "DELETE FROM t WHERE b > 3\n"             # 14
        "SELECT * FROM t\n"                       # 15
    )
    check_eq(go(script),
             "line 2: error: table exists\nline 3: error: no such table\nline 4: error: wrong number of values\n"
             "line 5: error: type mismatch in b\nline 6: error: type mismatch in a\nline 8: error: no such column z\n"
             "line 9: error: no such column z\nline 10: error: type mismatch in a\nline 11: error: no such column z\n"
             "line 12: error: type mismatch in b\nline 13: error: no such column q\nline 14: error: type mismatch in b\n"
             "a|b\n1|ok\n(1 rows)")


@test("syntax errors")
def t9():
    bad = [
        "SELEKT * FROM t",
        "SELECT FROM t",
        "SELECT * t",
        "SELECT * FROM T",
        "SELECT * FROM t WHERE",
        "SELECT * FROM t WHERE a ~ 1",
        "SELECT * FROM t WHERE a = b",
        "SELECT * FROM t ORDER a",
        "SELECT * FROM t extra",
        "INSERT INTO t VALUES (1, 'abc)",
        "INSERT INTO t VALUES (1,)",
        "INSERT INTO t VALUES 1",
        "CREATE TABLE u (a float)",
        "CREATE TABLE u ()",
        "CREATE TABLE U (a int)",
        "DELETE t",
        "UPDATE t a = 1",
        "SELECT COUNT(a) FROM t",
        "select * from t",
        "SELECT * FROM t WHERE a = 1 OR a = 2",
        "SELECT * FROM t;",
    ]
    script = "CREATE TABLE t (a int)\n" + "\n".join(bad) + "\n"
    exp = "\n".join("line %d: error: syntax error" % (i + 2) for i in range(len(bad)))
    check_eq(go(script), exp)


@test("blank lines and comments, a second table, a bigger run")
def t10():
    lines = ["-- schema", "", "CREATE TABLE n (v int, sq int)", "CREATE TABLE s (k text)", "INSERT INTO s VALUES ('only')"]
    for i in range(60):
        v = (i * 37) % 23
        lines.append("INSERT INTO n VALUES (%d, %d)" % (v, v * v))
    lines.append("SELECT COUNT(*) FROM n WHERE v >= 10")
    lines.append("SELECT v, sq FROM n WHERE v = 22 ORDER BY sq")
    lines.append("SELECT * FROM s")
    vals = [(i * 37) % 23 for i in range(60)]
    exp = ["count", str(sum(1 for v in vals if v >= 10)), "(1 rows)"]
    n22 = sum(1 for v in vals if v == 22)
    exp += ["v|sq"] + ["22|484"] * n22 + ["(%d rows)" % n22, "k", "only", "(1 rows)"]
    check_eq(go("\n".join(lines) + "\n"), "\n".join(exp))


@test("missing file")
def t11():
    out = run_ok(["/no/such/file.sql"])
    check(out.startswith("cannot read"), "want 'cannot read ...', got %r" % out[:80])


main("a05-tinydb")
