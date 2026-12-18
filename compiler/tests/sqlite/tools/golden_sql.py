#!/usr/bin/env python3
"""The oracle for the SQL engine of std.sqlite (6.6f1): Python's sqlite3 makes the databases, runs the queries, and says what SQLite answers.

  golden_sql.py write DIR [SEED [N]]   writes DIR/*.db, DIR/queries.txt (the hand-written queries and N random ones) and DIR/expected.txt
  golden_sql.py fuzzdb FILE            writes the small database the fuzz block `sql_select` of examples/fuzz/parsers.sq runs its statements on, and prints it in hex (the text of `sql_db_hex` there)
  golden_sql.py supported              exits 0 when this Python's SQLite is one the answers were made with (3.45 to 3.49: 3.54 writes some reals as text differently)
  golden_sql.py check [DIR]            runs DIR/queries.txt (default: ../sql) on DIR/*.db and compares with DIR/expected.txt
  golden_sql.py run DIR                prints what Python answers for DIR/queries.txt (the format of expected.txt)

queries.txt is one query per line, tab separated: flag (o: the rows are in the order SQLite gives, u: compared as a set of rows),
the parameters (`;` between them: n: i:5 r:2.5 t:text b:hex), the database file, the SQL text.
The answer to a query: `Q index db`, `C` and the names of the columns, one `R` line per row, or `X` for an error; values as in
golden_sqlite.py: N, I<n>, R<hex of the double>, T"<text, bytes outside printable ASCII and \\ " | as \\xNN>", B<hex>.
Python 3 with sqlite3 only; nothing is downloaded.
"""
import os
import random
import struct
import sys
import sqlite3
import pathlib

HERE = pathlib.Path(__file__).resolve().parent


def esc(b):
    out = []
    for c in b:
        if 32 <= c < 127 and c not in (92, 34, 124):
            out.append(chr(c))
        else:
            out.append("\\x%02x" % c)
    return "".join(out)


def enc(v):
    if v is None:
        return "N"
    if isinstance(v, int):
        return "I%d" % v
    if isinstance(v, float):
        return "R" + struct.pack(">d", v).hex()
    if isinstance(v, str):
        return 'T"' + esc(v.encode("utf-8", "surrogatepass")) + '"'
    if isinstance(v, (bytes, bytearray, memoryview)):
        return "B" + bytes(v).hex()
    raise TypeError(v)


def dec_param(p):
    kind, _, rest = p.partition(":")
    if kind == "n":
        return None
    if kind == "i":
        return int(rest)
    if kind == "r":
        return float(rest)
    if kind == "t":
        return rest
    if kind == "b":
        return bytes.fromhex(rest)
    raise ValueError(p)


# ------------------------------------------------------------------------------------------------ the databases
NAMES = ["Ann", "bob", "CHRIS", "dave", "Eve", "frank", "Grace", "heidi", "Ivan", "judy", "Karl", "lena", "MIKE", "nina", "Oscar", "peggy", "Émile", "zoë", "al", "Bo", "ann", "BOB", "Chris"]
DEPTS = ["eng", "ops", "hr", "sales", "Eng", None]
NOTES = ["", "12abc", " 7 ", "3.5", "1e2", "a_b", "100%", "x y z", "0x10", "-4", "+5", ".5", "5.", "abc", "ABC", "Hello World", "hello", "50% off", "a\\b", "it's", None, "007", "9999999999999999999", "1.0", "  ", "ab%cd"]
TEXTS = ["5", "5.0", "abc", "0x10", " 12 ", "-3", "1e3", "", "Abc", "abd", "10", "9", "2", "+7", "3.14", ".5", "x", "é", "A", "a", "B", "b"]


def rnd_value(r, kinds):
    k = r.choice(kinds)
    if k == "n":
        return None
    if k == "i":
        return r.choice([0, 1, -1, 2, 3, 5, 7, 10, 42, 100, -100, 255, 256, 1000, 65535, 2**31, -2**31, 2**53, 2**62, 2**63 - 1, -2**63, r.randint(-50, 50), r.randint(-10**6, 10**6)])
    if k == "r":
        return r.choice([0.0, 1.5, -1.5, 0.1, 2.5, 3.0, -0.5, 1e10, 1e-5, 123456.789, 0.30000000000000004, 1e15, 1e16, 2.675, 1 / 3, 5.0, 1e300, r.uniform(-100, 100), round(r.uniform(-1000, 1000), 2)])
    if k == "t":
        return r.choice(TEXTS)
    if k == "b":
        return bytes(r.choice(b"ABCxyz019 ") for _ in range(r.randint(0, 4)))
    raise ValueError(k)


def make_dbs(d, seed):
    d = pathlib.Path(d)
    d.mkdir(parents=True, exist_ok=True)
    r = random.Random(seed)
    path = d / "a.db"
    if path.exists():
        path.unlink()
    con = sqlite3.connect(str(path))
    con.executescript(
        """
        CREATE TABLE emp(id INTEGER PRIMARY KEY, name TEXT, dept TEXT, salary INTEGER, bonus REAL, hired TEXT, boss INTEGER, note TEXT);
        CREATE TABLE dept(code TEXT PRIMARY KEY, title TEXT, budget REAL);
        CREATE TABLE proj(pid INTEGER PRIMARY KEY, owner INTEGER, title TEXT, cost NUMERIC, tag);
        CREATE TABLE mixed(id INTEGER PRIMARY KEY, a, b TEXT, c INTEGER, d NUMERIC, e REAL, f BLOB);
        CREATE TABLE nocase(id INTEGER PRIMARY KEY, name TEXT COLLATE NOCASE, v INTEGER, w TEXT COLLATE RTRIM);
        CREATE TABLE kv(k TEXT PRIMARY KEY, v) WITHOUT ROWID;
        CREATE TABLE empty(x INTEGER, y TEXT);
        CREATE TABLE wide(a INTEGER, b INTEGER, c INTEGER, s TEXT);
        CREATE INDEX emp_dept ON emp(dept);
        CREATE INDEX emp_salary ON emp(salary);
        CREATE INDEX emp_name ON emp(name);
        CREATE INDEX emp_ds ON emp(dept, salary);
        CREATE INDEX proj_owner ON proj(owner);
        CREATE INDEX mixed_a ON mixed(a);
        CREATE INDEX mixed_b ON mixed(b);
        CREATE INDEX mixed_c ON mixed(c);
        CREATE INDEX mixed_e ON mixed(e);
        CREATE INDEX nocase_name ON nocase(name);
        CREATE INDEX wide_ab ON wide(a, b);
        CREATE VIEW rich AS SELECT id, name, salary FROM emp WHERE salary > 100000;
        CREATE VIEW rich2(x, y) AS SELECT id, salary FROM emp WHERE salary > 100000;
        """
    )
    n_emp = 70
    for i in range(1, n_emp + 1):
        dept = r.choice(DEPTS)
        salary = None if r.random() < 0.1 else r.choice([30, 40, 50, 60, 80, 100, 120, 150, 200]) * 1000 + r.choice([0, 0, 500, 250])
        bonus = None if r.random() < 0.3 else r.choice([0.0, 0.5, 1.25, 100.5, 2000.0, 33.333, 0.1, 0.2, 0.3])
        hired = "%04d-%02d-%02d" % (r.randint(2001, 2024), r.randint(1, 12), r.randint(1, 28))
        boss = None if i == 1 or r.random() < 0.15 else r.randint(1, i - 1)
        con.execute("INSERT INTO emp VALUES(?,?,?,?,?,?,?,?)", (i, r.choice(NAMES), dept, salary, bonus, hired, boss, r.choice(NOTES)))
    for code, title, budget in [("eng", "Engineering", 1000000.0), ("ops", "Operations", 500000.5), ("hr", "People", 120000.0), ("sales", "Sales", 750000.0), ("legal", "Legal", None), ("Eng", "Engineering 2", 5.0)]:
        con.execute("INSERT INTO dept VALUES(?,?,?)", (code, title, budget))
    for i in range(1, 41):
        con.execute("INSERT INTO proj VALUES(?,?,?,?,?)", (i, r.choice([None, r.randint(1, n_emp), r.randint(1, 10), r.randint(1, n_emp)]), r.choice(["alpha", "beta", "Gamma", "delta", "alpha", "x%y"]), r.choice([None, 10, 20.5, "30", "abc", 1000000, 0.1, "7.50"]), rnd_value(r, "nitrb")))
    for i in range(1, 61):
        con.execute(
            "INSERT INTO mixed VALUES(?,?,?,?,?,?,?)",
            (i, rnd_value(r, "nnitrb"), rnd_value(r, "nitt"), rnd_value(r, "niit"), rnd_value(r, "nirt"), rnd_value(r, "nrrt"), rnd_value(r, "nbbt")),
        )
    for i in range(1, 25):
        con.execute("INSERT INTO nocase VALUES(?,?,?,?)", (i, r.choice(["abc", "ABC", "Abd", "b", "B", "a", "A", "aB", None, "é", "É"]), r.choice([1, 2, None, 3]), r.choice(["x", "x ", "x  ", "y", " x", None])))
    for k in ["a", "b", "c", "B", "ab", "k1", "k10", "k2"]:
        con.execute("INSERT INTO kv VALUES(?,?)", (k, rnd_value(r, "nirt")))
    for i in range(300):
        con.execute("INSERT INTO wide VALUES(?,?,?,?)", (r.randint(0, 20), r.randint(0, 10), None if r.random() < 0.1 else r.randint(0, 1000), r.choice(["x", "y", "z", None])))
    con.commit()
    con.close()
    # a UTF-16 database with plain text
    path = d / "u16.db"
    if path.exists():
        path.unlink()
    con = sqlite3.connect(str(path))
    con.execute("PRAGMA encoding='UTF-16le'")
    con.executescript(
        """
        CREATE TABLE t(id INTEGER PRIMARY KEY, s TEXT, n INTEGER);
        CREATE INDEX t_s ON t(s);
        """
    )
    for i in range(1, 41):
        con.execute("INSERT INTO t VALUES(?,?,?)", (i, r.choice(["apple", "Banana", "cherry", "date", "ünï", "x", ""]), r.choice([None, 1, 2, 3, 4])))
    con.commit()
    con.close()
    # a UTF-16 database with characters whose UTF-16 bytes order differently from their code points: used by the laws of sqlprops.sq only
    path = d / "u16b.db"
    if path.exists():
        path.unlink()
    con = sqlite3.connect(str(path))
    con.execute("PRAGMA encoding='UTF-16le'")
    con.executescript(
        """
        CREATE TABLE t(id INTEGER PRIMARY KEY, s TEXT);
        CREATE INDEX t_s ON t(s);
        """
    )
    for i, v in enumerate(["a", "z", "Ā", "日本", "é", "b", "Āa", "A", "😀", "", None, "m"] * 3):
        con.execute("INSERT INTO t VALUES(?,?)", (i + 1, v))
    con.commit()
    con.close()
    # generated columns
    path = d / "gen.db"
    if path.exists():
        path.unlink()
    con = sqlite3.connect(str(path))
    con.executescript(
        """
        CREATE TABLE g(id INTEGER PRIMARY KEY, a INTEGER, b TEXT, v INTEGER GENERATED ALWAYS AS (a*2+1) VIRTUAL, s TEXT AS (b || '-' || a) STORED, w REAL AS (a / 4.0), t AS (upper(b)));
        CREATE INDEX g_s ON g(s);
        CREATE TABLE h(id INTEGER PRIMARY KEY, a INTEGER, x INTEGER AS (y + 1), y INTEGER AS (z * 2), z INTEGER AS (a - 1));
        """
    )
    for i in range(1, 8):
        con.execute("INSERT INTO h(id,a) VALUES(?,?)", (i, r.choice([None, 1, 5, -3])))
    for i in range(1, 31):
        con.execute("INSERT INTO g(id,a,b) VALUES(?,?,?)", (i, r.choice([None, 1, 2, 3, 10, -4, 7]), r.choice(["x", "y", "Zed", "", None])))
    con.commit()
    con.close()


def make_fuzz_db(path):
    path = pathlib.Path(path)
    if path.exists():
        path.unlink()
    con = sqlite3.connect(str(path))
    con.execute("PRAGMA page_size=512")
    con.executescript(
        """
        CREATE TABLE t(id INTEGER PRIMARY KEY, a, b TEXT, c INTEGER, d REAL, e BLOB);
        CREATE TABLE u(k TEXT PRIMARY KEY, v INTEGER, g INTEGER AS (v * 2));
        CREATE INDEX t_a ON t(a);
        CREATE INDEX t_b ON t(b, c);
        CREATE VIEW vt AS SELECT id, b FROM t WHERE c > 1;
        """
    )
    vals = [(1, 5, "x", 1, 1.5, b"A"), (2, "5", "y", 2, 2.5, b""), (3, None, "x", None, None, None), (4, 2.5, "Zed", -7, 0.1, bytes([0, 1])), (5, -1, "", 9223372036854775807, 1e300, b"zz"), (6, "abc", "abc", 3, -0.0, None)]
    con.executemany("INSERT INTO t VALUES(?,?,?,?,?,?)", vals)
    con.executemany("INSERT INTO u(k, v) VALUES(?,?)", [("a", 1), ("b", None), ("c", 3)])
    con.commit()
    con.close()


# ------------------------------------------------------------------------------------------------ the queries
def hand_queries():
    q = []

    def add(sql, flag="o", params="", db="a.db"):
        q.append((flag, params, db, sql))

    # expressions, no table
    for e in [
        "1+2", "7/2", "-7/2", "7.0/2", "7%3", "-7%3", "7%-3", "7.5%2", "1/0", "1%0", "1.0/0", "5-8", "2*3.5", "1+'2'", "'3'+'4'", "'3abc'+1", "'abc'+1", "'1e2'+0", "' 12 '+1",
        "'0x10'+0", "9223372036854775807+1", "-9223372036854775807-2", "9223372036854775807*2", "-(-9223372036854775807-1)", "9223372036854775808", "-9223372036854775808", "0x7fffffffffffffff", "0xffffffffffffffff", "0x10",
        "1e3", "1.5e-3", ".5", "5.", "3 = 3.0", "'a' < 'b'", "'a' < 'B'", "1 < 'a'", "'a' < x'00'", "NULL = NULL", "NULL IS NULL", "1 IS NOT NULL", "NULL IS NOT NULL", "NULL AND 0", "NULL AND 1", "NULL OR 1", "NULL OR 0", "NOT NULL", "NOT 5", "NOT 0",
        "1 AND 2", "0 OR 0", "'a' AND 1", "5 & 3", "5 | 3", "1 << 4", "256 >> 4", "-1 >> 70", "1 << 64", "1 << -1", "~5", "~~5", "-'5'", "+'5'", "- -3",
        "'a' || 'b'", "1 || 2", "1.5 || 'x'", "NULL || 'x'", "x'41' || 'b'", "x'41' || x'42'", "typeof(x'41' || x'42')", "'abc' LIKE 'ABC'", "'abc' LIKE 'a%'", "'abc' LIKE 'a_c'", "'abc' LIKE '%B%'", "'abc' NOT LIKE 'x%'", "'a%' LIKE 'a\\%' ESCAPE '\\'",
        "'abc' GLOB 'a*'", "'abc' GLOB 'A*'", "'abc' GLOB 'a?c'", "'abc' GLOB '[a-c]*'", "'abc' GLOB '[^a]*'", "5 LIKE 5", "NULL LIKE 'a'", "'é' LIKE 'É'",
        "1 IN (1,2,3)", "4 IN (1,2,3)", "NULL IN (1,2)", "1 IN (NULL, 2)", "1 IN (1, NULL)", "1 NOT IN (2, NULL)", "1 IN ()", "NULL IN ()", "'1' IN (1,2)", "5 BETWEEN 1 AND 10", "5 NOT BETWEEN 1 AND 4", "NULL BETWEEN 1 AND 2", "'b' BETWEEN 'a' AND 'c'",
        "CASE WHEN 1 THEN 'a' ELSE 'b' END", "CASE 2 WHEN 1 THEN 'one' WHEN 2 THEN 'two' END", "CASE WHEN NULL THEN 1 ELSE 2 END", "CASE 1 WHEN 1.0 THEN 'x' END", "CASE NULL WHEN NULL THEN 1 ELSE 0 END",
        "CAST('12abc' AS INTEGER)", "CAST('abc' AS INTEGER)", "CAST(3.9 AS INTEGER)", "CAST(-3.9 AS INTEGER)", "CAST('3.9' AS INTEGER)", "CAST('1e3' AS INTEGER)", "CAST(1e30 AS INTEGER)", "CAST('99999999999999999999' AS INTEGER)", "CAST(5 AS TEXT)", "CAST(5.0 AS TEXT)", "CAST(1e20 AS TEXT)", "CAST(0.1 AS TEXT)",
        "CAST('3.5' AS REAL)", "CAST('abc' AS REAL)", "CAST(3 AS REAL)", "CAST('3.0' AS NUMERIC)", "CAST('3.5' AS NUMERIC)", "CAST('abc' AS NUMERIC)", "CAST(3.0 AS NUMERIC)", "CAST(x'4142' AS TEXT)", "CAST('AB' AS BLOB)", "CAST(5 AS BLOB)", "CAST(NULL AS INTEGER)", "CAST('1' AS VARCHAR(10))", "CAST(5 AS UNSIGNED BIG INT)",
        "abs(-5)", "abs(-5.5)", "abs('-5')", "abs(NULL)", "abs('abc')", "abs(-9223372036854775807-1)", "length('abc')", "length('é')", "length(x'0102')", "length(123)", "length(1.5)", "length(NULL)", "length('')", "lower('ABC')", "upper('abc é')", "lower(1.5)", "upper(NULL)",
        "substr('hello',2)", "substr('hello',2,3)", "substr('hello',-2)", "substr('hello',-3,2)", "substr('hello',0)", "substr('hello',0,2)", "substr('hello',1,0)", "substr('hello',2,-1)", "substr('hello',-2,-1)", "substr('hello',10)", "substr('héllo',2,2)", "substr(x'01020304',2,2)", "substr(12345,2,3)", "substr('hello',NULL)", "substr('hello',2,NULL)", "substr('hello', 1.9)", "substr('hello',-10,7)",
        "coalesce(NULL,NULL,3)", "coalesce(NULL,NULL)", "ifnull(NULL,5)", "ifnull(1,5)", "nullif(1,1)", "nullif(1,2)", "nullif('a','A')", "nullif(1,1.0)", "typeof(1)", "typeof(1.0)", "typeof('a')", "typeof(x'')", "typeof(NULL)", "typeof(1+1.0)", "typeof(1/2)", "typeof('1'+'1')",
        "min(3,1,2)", "max(3,1,2)", "min('a','B')", "max(1,'a')", "min(NULL,1)", "max(1,2.5)", "min(1,1.0)", "round(2.5)", "round(-2.5)", "round(2.4)", "round(2.567,2)", "round(2.675,2)", "round(1234.5678,-1)", "round(NULL)", "round('2.5')", "round(0.5)", "round(1.5)", "round(3)", "round(2.5,0)", "round(1e300,2)", "round(0.285,2)", "round(1.005,2)", "round(5e-324,5)",
        "hex(x'41ff')", "hex('abc')", "hex(255)", "hex(NULL)", "replace('banana','an','AN')", "replace('abc','','x')", "replace('abc','b',NULL)", "instr('hello','l')", "instr('hello','z')", "instr('hello','')", "instr(x'010203',x'0203')", "instr(12345,34)", "trim('  x  ')", "ltrim('  x  ')", "rtrim('  x  ')", "trim('xxaxx','x')", "ltrim('abcabc','ab')", "rtrim('abcabc','bc')", "trim(1.5)",
        "quote('a''b')", "quote(1.5)", "quote(0.1)", "quote(1e300)", "quote(x'ff')", "quote(NULL)", "quote(5)", "quote(1e-5)", "concat('a', 1, NULL, 2.5)", "concat(NULL)", "octet_length('é')", "octet_length(x'0102')", "octet_length(12.5)", "octet_length(NULL)", "sign(-3)", "sign(2.5)", "sign(0)", "sign('x')", "sign(NULL)", "likelihood(5, 0.5)",
        "unicode('A')", "unicode('é')", "unicode('')", "char(72,105)", "char()", "iif(1,'a','b')", "iif(NULL,'a','b')", "likely(5)", "unlikely(5)",
        "0.1+0.2", "1e15+0.5", "123456789012345678", "1.0", "100.0", "1e100", "1e-100", "123456.789e3", "0.000012345", "1/3.0", "2/3.0", "1e15", "1e16", "-1e16", "5e-324", "1.7976931348623157e308", "1e999", "-1e999", "0.1*3", "100*1.1", "1e14+0.5", "9007199254740993",
        "CAST(1e15 AS TEXT)", "CAST(1e16 AS TEXT)", "CAST(123456789.123456789 AS TEXT)", "CAST(0.000001 AS TEXT)", "CAST(0.00001 AS TEXT)", "CAST(0.0001 AS TEXT)", "CAST(-0.0 AS TEXT)", "CAST(1.5e300 AS TEXT)", "CAST(2.5e-10 AS TEXT)", "CAST(100.0 AS TEXT)", "CAST(3.0e5 AS TEXT)",
        "1 = 1.0", "'1' = 1", "'abc' = 'ABC'", "x'01' = x'01'", "1 < 2 < 3", "(1 < 2) + 1", "1 == 1", "1 != 2", "1 <> 1", "2 > 1", "2 >= 2", "NULL != 1", "1 IS 1", "1 IS NOT 2", "NULL IS NULL IS NULL", "1 IS NOT DISTINCT FROM 1", "NULL IS DISTINCT FROM 1", "1 NOTNULL", "NULL ISNULL", "1 NOT NULL",
        "TRUE", "FALSE", "TRUE AND FALSE", "-5 % 3", "5 % -3", "-5.5 % 3", "5 % 0.5", "1 + 2 * 3", "(1 + 2) * 3", "2 * 3 % 4", "1 << 2 + 1", "1 | 2 & 3", "1 + 2 || 3", "-2 || 3", "'a' || 'b' = 'ab'", "NOT 1 = 2", "NOT NULL IS NULL", "1 OR 0 AND 0", "1 BETWEEN 0 AND 2 AND 1", "'a' LIKE 'a' = 1",
    ]:
        add("SELECT %s" % e)
    add("SELECT 1 AS one, 'x' AS \"y z\", 2.5 w")
    add("SELECT 1, 2, 3", "o")
    add("SELECT (1), ((2)), (1+2)")
    add("select  1  +  2  ,   'a' ||  'b'  ")
    add("SELECT ?, ?, ?", "o", "i:5;t:abc;n:")
    add("SELECT :a, :b, :a", "o", "i:5;t:x")
    add("SELECT ? || '-' || ?", "o", "t:a;t:b")
    add("SELECT ?", "o", "r:2.5")
    add("SELECT ?, typeof(?)", "o", "b:00ff;b:00ff")
    add("SELECT x'00ff', X'', typeof(x'00')")
    add("VALUES (1,'a'),(2,'b')")
    add("VALUES (1)")
    add("SELECT * FROM (VALUES (1,2),(3,4))")
    add("SELECT 1; ")
    add("SELECT 1 /* c */ + 2")
    for bad in ["SELECT", "SELEC 1", "SELECT 1 +", "SELECT (1", "SELECT 1 FROM", "SELECT * FROM nosuch", "SELECT nosuch FROM emp", "SELECT 1 1", "SELECT foo(1)", "SELECT abs()", "SELECT abs(1,2)", "SELECT 'abc", "SELECT * ", "SELECT 1 WHERE", "SELECT count(*) FROM emp WHERE count(*) > 1",
                "INSERT INTO emp VALUES(1)", "SELECT 1 LIMIT 'a'", "SELECT 1 LIMIT 1.5", "SELECT 1 LIMIT NULL", "SELECT id FROM emp ORDER BY 99", "SELECT id FROM emp GROUP BY 99", "SELECT 1 UNION SELECT 1,2", "SELECT x FROM (SELECT 1 AS y)", "SELECT emp.nosuch FROM emp", "SELECT t.id FROM emp", "SELECT id FROM emp, proj WHERE id = 1 AND owner = 1 AND pid = 1 AND nosuch = 1", "SELECT 1 +* 2", "SELECT 0x", "SELECT 1e", "SELECT $", "SELECT ((((", "SELECT sum(1,2)", "SELECT id, name FROM emp e JOIN dept ON e.dept = code WHERE id IN (SELECT 1,2)", "SELECT (SELECT 1,2)"]:
        add(bad)
    return q


def emp_queries():
    q = []

    def add(sql, flag="o", params="", db="a.db"):
        q.append((flag, params, db, sql))

    add("SELECT * FROM emp ORDER BY id")
    add("SELECT * FROM emp", "u")
    add("SELECT id, name FROM emp WHERE salary > 100000 ORDER BY id")
    add("SELECT id FROM emp WHERE dept = 'eng' ORDER BY id")
    add("SELECT id FROM emp WHERE dept = 'Eng' ORDER BY id")
    add("SELECT id FROM emp WHERE dept IS NULL ORDER BY id")
    add("SELECT id FROM emp WHERE dept IS NOT NULL AND salary IS NULL ORDER BY id")
    add("SELECT id FROM emp WHERE dept IN ('eng','ops') ORDER BY id")
    add("SELECT id FROM emp WHERE dept NOT IN ('eng','ops') ORDER BY id")
    add("SELECT id FROM emp WHERE salary BETWEEN 50000 AND 100000 ORDER BY id")
    add("SELECT id FROM emp WHERE name LIKE 'a%' ORDER BY id")
    add("SELECT id FROM emp WHERE name LIKE '_o%' ORDER BY id")
    add("SELECT id FROM emp WHERE name GLOB '[A-C]*' ORDER BY id")
    add("SELECT id FROM emp WHERE note LIKE '%\\%%' ESCAPE '\\' ORDER BY id")
    add("SELECT id, salary + COALESCE(bonus, 0) AS total FROM emp ORDER BY total DESC, id")
    add("SELECT id, salary * 1.1 FROM emp ORDER BY id")
    add("SELECT id, bonus / 3 FROM emp ORDER BY id")
    add("SELECT id, salary / 7, salary % 7 FROM emp ORDER BY id")
    add("SELECT name, upper(name), lower(name), length(name) FROM emp ORDER BY id")
    add("SELECT substr(name, 1, 2), name || '!' FROM emp ORDER BY id")
    add("SELECT DISTINCT dept FROM emp", "u")
    add("SELECT DISTINCT dept, salary > 100000 FROM emp", "u")
    add("SELECT DISTINCT name FROM emp ORDER BY name")
    add("SELECT DISTINCT lower(name) FROM emp ORDER BY 1")
    add("SELECT id, name FROM emp ORDER BY name, id")
    add("SELECT id, name FROM emp ORDER BY name DESC, id DESC")
    add("SELECT id, dept FROM emp ORDER BY dept, id")
    add("SELECT id, dept FROM emp ORDER BY dept DESC, id")
    add("SELECT id, dept FROM emp ORDER BY dept NULLS LAST, id")
    add("SELECT id, dept FROM emp ORDER BY dept DESC NULLS FIRST, id")
    add("SELECT id, salary FROM emp ORDER BY salary DESC, id LIMIT 5")
    add("SELECT id FROM emp ORDER BY id LIMIT 5 OFFSET 3")
    add("SELECT id FROM emp ORDER BY id LIMIT 3, 4")
    add("SELECT id FROM emp ORDER BY id LIMIT -1 OFFSET 65")
    add("SELECT id FROM emp ORDER BY id LIMIT 0")
    add("SELECT id FROM emp ORDER BY id LIMIT 5 OFFSET -2")
    add("SELECT id FROM emp ORDER BY id LIMIT ?", "o", "i:4")
    add("SELECT id FROM emp ORDER BY id LIMIT 2 + 2")
    add("SELECT id FROM emp ORDER BY name COLLATE NOCASE, id")
    add("SELECT id, name AS n FROM emp ORDER BY n, id")
    add("SELECT id, name AS n FROM emp ORDER BY 2, 1")
    add("SELECT id, salary AS s FROM emp WHERE s > 100000 ORDER BY id")
    add("SELECT id FROM emp ORDER BY salary IS NULL, salary, id")
    add("SELECT id FROM emp ORDER BY CASE WHEN dept = 'eng' THEN 0 ELSE 1 END, id")
    add("SELECT id FROM emp ORDER BY length(name), name, id")
    add("SELECT count(*) FROM emp")
    add("SELECT count(salary), count(dept), count(DISTINCT dept), count(*) FROM emp")
    add("SELECT sum(salary), total(salary), avg(salary), min(salary), max(salary) FROM emp")
    add("SELECT sum(bonus), total(bonus), avg(bonus), min(bonus), max(bonus) FROM emp")
    add("SELECT sum(DISTINCT salary), avg(DISTINCT salary), count(DISTINCT salary) FROM emp")
    add("SELECT min(name), max(name), min(hired), max(hired) FROM emp")
    add("SELECT group_concat(name) FROM (SELECT name FROM emp ORDER BY id)")
    add("SELECT group_concat(name, '|') FROM (SELECT name FROM emp ORDER BY id LIMIT 5)")
    add("SELECT group_concat(DISTINCT dept) FROM (SELECT dept FROM emp ORDER BY id)")
    add("SELECT count(*), sum(salary), avg(salary), min(salary), max(salary), total(salary) FROM empty_t WHERE 0", "o")
    add("SELECT count(*), sum(x), avg(x), min(x), max(x), total(x), group_concat(x) FROM empty")
    add("SELECT count(*) FROM emp WHERE salary > 1000000")
    add("SELECT dept, count(*), sum(salary) FROM emp GROUP BY dept ORDER BY dept")
    add("SELECT dept, count(*), avg(salary), min(salary), max(salary) FROM emp GROUP BY dept ORDER BY dept")
    add("SELECT dept, count(*) AS c FROM emp GROUP BY dept HAVING c > 10 ORDER BY dept")
    add("SELECT dept, count(*) FROM emp GROUP BY dept HAVING count(*) > 10 AND sum(salary) > 0 ORDER BY dept")
    add("SELECT dept, sum(salary) FROM emp GROUP BY dept ORDER BY sum(salary) DESC, dept")
    add("SELECT dept, sum(salary) s FROM emp GROUP BY dept ORDER BY s DESC, dept")
    add("SELECT lower(dept), count(*) FROM emp GROUP BY lower(dept) ORDER BY 1")
    add("SELECT dept, salary > 100000 AS rich, count(*) FROM emp GROUP BY dept, rich ORDER BY dept, rich")
    add("SELECT dept, count(*) FROM emp GROUP BY 1 ORDER BY 1")
    add("SELECT dept, max(salary), name FROM emp GROUP BY dept ORDER BY dept")
    add("SELECT dept, min(salary), name FROM emp GROUP BY dept ORDER BY dept")
    add("SELECT max(bonus), id FROM emp")
    add("SELECT min(note), id FROM emp")
    add("SELECT count(*) FROM emp GROUP BY dept ORDER BY count(*), dept")
    add("SELECT dept FROM emp GROUP BY dept ORDER BY dept")
    add("SELECT substr(hired,1,4) y, count(*) FROM emp GROUP BY y ORDER BY y")
    add("SELECT count(*) + 1, sum(salary) * 2, max(salary) - min(salary) FROM emp")
    add("SELECT dept, group_concat(id) FROM (SELECT * FROM emp ORDER BY id) GROUP BY dept ORDER BY dept")
    add("SELECT dept, count(*) FROM emp WHERE salary IS NOT NULL GROUP BY dept HAVING min(salary) > 30000 ORDER BY dept")
    add("SELECT sum(salary) FROM emp WHERE dept = 'zzz'")
    add("SELECT total(salary) FROM emp WHERE dept = 'zzz'")
    add("SELECT count(*) FROM emp HAVING count(*) > 5")
    add("SELECT count(*) FROM emp HAVING count(*) > 500")
    # joins
    add("SELECT e.id, d.title FROM emp e JOIN dept d ON e.dept = d.code ORDER BY e.id")
    add("SELECT e.id, d.title FROM emp e LEFT JOIN dept d ON e.dept = d.code ORDER BY e.id")
    add("SELECT e.id, d.title FROM emp e, dept d WHERE e.dept = d.code ORDER BY e.id")
    add("SELECT e.id, d.title FROM emp e INNER JOIN dept d ON e.dept = d.code AND d.budget > 600000 ORDER BY e.id")
    add("SELECT e.id, d.title FROM emp e LEFT JOIN dept d ON e.dept = d.code AND d.budget > 600000 ORDER BY e.id")
    add("SELECT e.id, d.title FROM emp e LEFT JOIN dept d ON e.dept = d.code WHERE d.code IS NULL ORDER BY e.id")
    add("SELECT d.code, count(e.id) FROM dept d LEFT JOIN emp e ON e.dept = d.code GROUP BY d.code ORDER BY d.code")
    add("SELECT d.code, count(*) FROM dept d LEFT JOIN emp e ON e.dept = d.code GROUP BY d.code ORDER BY d.code")
    add("SELECT d.code, sum(e.salary) FROM dept d JOIN emp e ON e.dept = d.code GROUP BY d.code ORDER BY d.code")
    add("SELECT e.name, b.name FROM emp e JOIN emp b ON e.boss = b.id ORDER BY e.id")
    add("SELECT e.name, b.name FROM emp e LEFT JOIN emp b ON e.boss = b.id ORDER BY e.id")
    add("SELECT e.id, p.pid, p.title FROM emp e JOIN proj p ON p.owner = e.id ORDER BY e.id, p.pid")
    add("SELECT e.id, p.pid FROM emp e LEFT JOIN proj p ON p.owner = e.id ORDER BY e.id, p.pid")
    add("SELECT e.id, d.title, p.title FROM emp e JOIN dept d ON e.dept = d.code JOIN proj p ON p.owner = e.id ORDER BY e.id, p.pid")
    add("SELECT e.id, d.title, p.title FROM emp e LEFT JOIN dept d ON e.dept = d.code LEFT JOIN proj p ON p.owner = e.id ORDER BY e.id, p.pid")
    add("SELECT * FROM dept, empty")
    add("SELECT * FROM dept CROSS JOIN kv ORDER BY 1, 4")
    add("SELECT a.code, b.code FROM dept a, dept b WHERE a.code < b.code ORDER BY 1, 2")
    add("SELECT count(*) FROM emp a, emp b")
    add("SELECT e.id FROM emp e JOIN dept d USING (dept)", "o")
    add("SELECT * FROM dept d JOIN dept e USING (code) ORDER BY code")
    add("SELECT * FROM dept NATURAL JOIN dept d2 ORDER BY code")
    add("SELECT d.*, e.id FROM dept d JOIN emp e ON e.dept = d.code ORDER BY e.id")
    add("SELECT emp.* FROM emp JOIN dept ON emp.dept = dept.code ORDER BY emp.id")
    add("SELECT id, code FROM emp JOIN dept ON dept = code ORDER BY id")
    add("SELECT id FROM emp JOIN dept ON dept = code WHERE id = 5")
    # subqueries
    add("SELECT id FROM emp WHERE salary > (SELECT avg(salary) FROM emp) ORDER BY id")
    add("SELECT id FROM emp WHERE dept IN (SELECT code FROM dept WHERE budget > 600000) ORDER BY id")
    add("SELECT id FROM emp WHERE dept NOT IN (SELECT code FROM dept WHERE budget > 600000) ORDER BY id")
    add("SELECT id FROM emp WHERE dept IN (SELECT code FROM dept) ORDER BY id")
    add("SELECT id FROM emp WHERE boss IN (SELECT id FROM emp WHERE dept = 'eng') ORDER BY id")
    add("SELECT id FROM emp WHERE EXISTS (SELECT 1 FROM proj WHERE owner = emp.id) ORDER BY id")
    add("SELECT id FROM emp WHERE NOT EXISTS (SELECT 1 FROM proj WHERE owner = emp.id) ORDER BY id")
    add("SELECT id, (SELECT count(*) FROM proj WHERE owner = emp.id) AS n FROM emp ORDER BY id")
    add("SELECT id, (SELECT title FROM dept WHERE code = emp.dept) FROM emp ORDER BY id")
    add("SELECT id, (SELECT max(pid) FROM proj p WHERE p.owner = e.id) FROM emp e ORDER BY id")
    add("SELECT (SELECT 1), (SELECT 'a'), (SELECT NULL), (SELECT id FROM emp WHERE id = 0)")
    add("SELECT (SELECT id FROM emp ORDER BY id DESC)")
    add("SELECT name FROM (SELECT name, salary FROM emp WHERE salary > 100000) ORDER BY name")
    add("SELECT t.n, t.c FROM (SELECT dept AS n, count(*) AS c FROM emp GROUP BY dept) AS t WHERE t.c > 5 ORDER BY t.n")
    add("SELECT * FROM (SELECT id, name FROM emp ORDER BY id LIMIT 3)")
    add("SELECT a.id, b.id FROM (SELECT id FROM emp WHERE id < 4) a, (SELECT id FROM emp WHERE id < 3) b ORDER BY 1, 2")
    add("SELECT id FROM emp WHERE id IN (SELECT boss FROM emp) ORDER BY id")
    add("SELECT id FROM emp e WHERE salary = (SELECT max(salary) FROM emp WHERE dept = e.dept) ORDER BY id")
    add("SELECT id FROM emp WHERE (SELECT count(*) FROM proj WHERE owner = emp.id) > 1 ORDER BY id")
    add("SELECT id FROM emp WHERE salary > ALL_X", "o")
    add("WITH t AS (SELECT id, salary FROM emp WHERE salary > 100000) SELECT count(*), sum(salary) FROM t")
    add("WITH a AS (SELECT 1 AS x), b AS (SELECT x + 1 AS y FROM a) SELECT * FROM a, b")
    add("WITH d(c, t) AS (SELECT code, title FROM dept) SELECT c, t FROM d ORDER BY c")
    add("WITH t AS (SELECT dept, count(*) AS n FROM emp GROUP BY dept) SELECT t.dept, t.n FROM t WHERE n > 5 ORDER BY dept")
    add("SELECT id FROM rich ORDER BY id")
    add("SELECT * FROM rich2 ORDER BY x")
    add("SELECT x, y FROM rich2 WHERE y > 100000 ORDER BY x")
    add("SELECT * FROM rich WHERE salary > 150000 ORDER BY id")
    add("SELECT count(*) FROM rich")
    # compounds
    add("SELECT dept FROM emp UNION SELECT code FROM dept", "u")
    add("SELECT dept FROM emp UNION ALL SELECT code FROM dept", "u")
    add("SELECT dept FROM emp INTERSECT SELECT code FROM dept", "u")
    add("SELECT code FROM dept EXCEPT SELECT dept FROM emp", "u")
    add("SELECT id FROM emp WHERE id < 5 UNION SELECT id FROM emp WHERE id > 3 AND id < 8 ORDER BY 1")
    add("SELECT id FROM emp WHERE id < 5 UNION ALL SELECT id FROM emp WHERE id > 3 AND id < 8 ORDER BY 1 DESC")
    add("SELECT 1 UNION SELECT 2 UNION SELECT 1 ORDER BY 1")
    add("SELECT 1 AS a, 'x' AS b UNION ALL SELECT 2, 'y' ORDER BY a DESC")
    add("SELECT id FROM emp UNION SELECT id FROM emp ORDER BY id LIMIT 3")
    add("SELECT id, name FROM emp WHERE id < 3 UNION ALL SELECT pid, title FROM proj WHERE pid < 3 ORDER BY 1, 2")
    add("SELECT 1 EXCEPT SELECT 1")
    add("SELECT 1 INTERSECT SELECT 2")
    add("SELECT 1, 2 UNION SELECT 3")
    # affinity
    for col in ["a", "b", "c", "d", "e", "f"]:
        for lit in ["5", "'5'", "5.0", "'abc'", "NULL", "x'05'", "'5.0'", "' 5'", "0.5", "-1", "'10'", "'9'"]:
            add("SELECT id FROM mixed WHERE %s = %s ORDER BY id" % (col, lit))
        for lit in ["5", "'5'", "'abc'", "2.5", "'A'"]:
            add("SELECT id FROM mixed WHERE %s < %s ORDER BY id" % (col, lit))
            add("SELECT id FROM mixed WHERE %s >= %s ORDER BY id" % (col, lit))
        add("SELECT id, %s, typeof(%s) FROM mixed ORDER BY id" % (col, col))
        add("SELECT id FROM mixed WHERE %s IN (5, '5', 'abc') ORDER BY id" % col)
        add("SELECT id FROM mixed WHERE %s BETWEEN 2 AND '5' ORDER BY id" % col)
        add("SELECT id FROM mixed WHERE +%s = 5 ORDER BY id" % col)
        add("SELECT id FROM mixed WHERE CAST(%s AS TEXT) = '5' ORDER BY id" % col)
        add("SELECT id, %s FROM mixed ORDER BY %s, id" % (col, col))
        add("SELECT id, %s FROM mixed ORDER BY %s DESC, id" % (col, col))
        add("SELECT typeof(%s), count(*), min(%s), max(%s) FROM mixed GROUP BY typeof(%s) ORDER BY 1" % (col, col, col, col))
        add("SELECT sum(%s), total(%s), avg(%s), count(%s) FROM mixed" % (col, col, col, col))
    for a in ["a", "b", "c", "d", "e"]:
        for b in ["a", "b", "c", "d", "e"]:
            add("SELECT id FROM mixed WHERE %s = %s ORDER BY id" % (a, b))
            add("SELECT id FROM mixed WHERE %s < %s ORDER BY id" % (a, b))
    add("SELECT id FROM mixed WHERE a = b ORDER BY id")
    add("SELECT id FROM mixed WHERE c = '5' OR c = 5.5 ORDER BY id")
    for col in ["a", "b", "c", "d", "e"]:
        for k in ["CAST(10 AS INTEGER)", "CAST(5 AS TEXT)", "CAST('5' AS NUMERIC)", "CAST(5.5 AS REAL)", "CAST(x'35' AS BLOB)", "(SELECT 5)", "(SELECT 'abc')", "(SELECT c FROM mixed WHERE id = 2)", "(SELECT b FROM mixed WHERE id = 7)", "(SELECT a FROM mixed WHERE id = 1)"]:
            add("SELECT id FROM mixed WHERE %s = %s ORDER BY id" % (col, k))
            add("SELECT id FROM mixed WHERE %s >= %s ORDER BY id" % (col, k))
    for n in range(1, 13):
        add("SELECT id FROM mixed WHERE a = (SELECT c FROM mixed WHERE id = %d) ORDER BY id" % n)
        add("SELECT id FROM mixed WHERE b = (SELECT c FROM mixed WHERE id = %d) ORDER BY id" % n)
        add("SELECT id FROM mixed WHERE c < (SELECT b FROM mixed WHERE id = %d) ORDER BY id" % n)
        add("SELECT id FROM mixed WHERE c IN (SELECT b FROM mixed WHERE id < %d) ORDER BY id" % (n + 3))
    add("SELECT id FROM emp WHERE id = CAST('7' AS TEXT)")
    add("SELECT id FROM emp WHERE id = (SELECT '7')")
    add("SELECT id FROM emp WHERE id = '7.0'")
    add("SELECT id FROM emp WHERE id > '7' ORDER BY id LIMIT 3")
    add("SELECT id, v FROM (SELECT id, c AS v FROM mixed) WHERE v = '5' ORDER BY id")
    add("SELECT id, v FROM (SELECT id, c + 0 AS v FROM mixed) WHERE v = '5' ORDER BY id")
    add("SELECT a1.id, a2.id FROM mixed a1 JOIN mixed a2 ON a1.c = a2.b WHERE a1.id < 20 ORDER BY 1, 2")
    add("SELECT id FROM mixed WHERE a IS 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE c IS NOT NULL AND d IS NULL ORDER BY id")
    add("SELECT id FROM proj WHERE cost = 30 ORDER BY id")
    add("SELECT id FROM proj WHERE cost = '30' ORDER BY id")
    add("SELECT pid FROM proj WHERE cost > 15 ORDER BY pid")
    add("SELECT pid FROM proj WHERE tag = 5 ORDER BY pid")
    add("SELECT pid FROM proj WHERE tag = '5' ORDER BY pid")
    # collations
    add("SELECT id FROM nocase WHERE name = 'abc' ORDER BY id")
    add("SELECT id FROM nocase WHERE name = 'ABC' COLLATE BINARY ORDER BY id")
    add("SELECT id FROM nocase WHERE name < 'b' ORDER BY id")
    add("SELECT id FROM nocase WHERE name LIKE 'A%' ORDER BY id")
    add("SELECT id FROM nocase WHERE name IN ('ABC', 'b') ORDER BY id")
    add("SELECT id, name FROM nocase ORDER BY name, id")
    add("SELECT id, name FROM nocase ORDER BY name COLLATE BINARY, id")
    add("SELECT name, count(*) FROM nocase GROUP BY name ORDER BY name")
    add("SELECT DISTINCT name FROM nocase ORDER BY name")
    add("SELECT id FROM nocase WHERE w = 'x' ORDER BY id")
    add("SELECT id FROM nocase WHERE w = 'x  ' ORDER BY id")
    add("SELECT id FROM nocase WHERE name = w ORDER BY id")
    add("SELECT min(name), max(name) FROM nocase")
    add("SELECT id FROM nocase WHERE 'ABC' = name ORDER BY id")
    # kv without rowid
    add("SELECT * FROM kv ORDER BY k")
    add("SELECT * FROM kv WHERE k = 'b'")
    add("SELECT k, v FROM kv WHERE k > 'a' AND k < 'c' ORDER BY k")
    add("SELECT count(*) FROM kv")
    add("SELECT rowid FROM kv")
    # rowid
    add("SELECT rowid, id FROM emp WHERE rowid < 4 ORDER BY rowid")
    add("SELECT oid, _rowid_ FROM proj WHERE pid = 3")
    add("SELECT rowid FROM empty")
    add("SELECT e.rowid FROM emp e WHERE e.rowid = 7")
    add("SELECT * FROM sqlite_master ORDER BY name")
    add("SELECT type, name, tbl_name FROM sqlite_schema ORDER BY name")
    add("SELECT count(*) FROM sqlite_master WHERE type = 'index'")
    # wide: index-friendly
    add("SELECT count(*) FROM wide WHERE a = 5")
    add("SELECT count(*) FROM wide WHERE a = 5 AND b = 3")
    add("SELECT count(*) FROM wide WHERE a > 5")
    add("SELECT count(*) FROM wide WHERE a >= 5 AND a < 8")
    add("SELECT count(*) FROM wide WHERE a BETWEEN 3 AND 6")
    add("SELECT a, b, c FROM wide WHERE a = 5 AND b > 3 ORDER BY b, c, a, s")
    add("SELECT a, b, c FROM wide WHERE a < 2 ORDER BY a, b, c, s")
    add("SELECT a, b, c FROM wide WHERE a = 5 ORDER BY b, c, s")
    add("SELECT a, b, c FROM wide WHERE a = '5' ORDER BY b, c, s")
    add("SELECT a, b, c FROM wide WHERE a = 5.0 ORDER BY b, c, s")
    add("SELECT a, b, c FROM wide WHERE a = 5.5 ORDER BY b, c, s")
    add("SELECT a, b, c FROM wide WHERE a = NULL ORDER BY b, c, s")
    add("SELECT a, b, c FROM wide WHERE a IS NULL ORDER BY b, c, s")
    add("SELECT a, b, c FROM wide WHERE a > 18 AND a < 3")
    add("SELECT a, b, c FROM wide WHERE a = ? ORDER BY b, c, s", "o", "i:7")
    add("SELECT a, b, c FROM wide WHERE a = ? ORDER BY b, c, s", "o", "t:7")
    add("SELECT count(*) FROM wide WHERE a = 5 OR b = 3")
    add("SELECT count(*) FROM wide WHERE 5 = a")
    add("SELECT count(*) FROM wide WHERE a + 0 = 5")
    add("SELECT count(*) FROM emp WHERE dept = 'eng'")
    add("SELECT count(*) FROM emp WHERE dept = 'eng' AND salary > 100000")
    add("SELECT count(*) FROM emp WHERE dept = 'eng' AND salary = 100000")
    add("SELECT id FROM emp WHERE name = 'Ann' ORDER BY id")
    add("SELECT id FROM emp WHERE name >= 'm' ORDER BY id")
    add("SELECT id FROM emp WHERE name < 'B' ORDER BY id")
    add("SELECT id FROM emp WHERE salary >= 150000 ORDER BY id")
    add("SELECT id FROM emp WHERE salary <= 40000 ORDER BY id")
    add("SELECT id FROM emp WHERE salary = 50000.0 ORDER BY id")
    add("SELECT id FROM emp WHERE salary = '50000' ORDER BY id")
    add("SELECT id FROM emp WHERE salary < 0 ORDER BY id")
    add("SELECT id FROM mixed WHERE c > 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE c = 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE b = 'abc' ORDER BY id")
    add("SELECT id FROM mixed WHERE b > 'a' ORDER BY id")
    add("SELECT id FROM mixed WHERE b < 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE b = 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE a = 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE a = '5' ORDER BY id")
    add("SELECT id FROM mixed WHERE a >= 'a' ORDER BY id")
    add("SELECT id FROM mixed WHERE e >= 1.5 ORDER BY id")
    add("SELECT id FROM mixed WHERE e = 5 ORDER BY id")
    add("SELECT id FROM mixed WHERE e <= '3' ORDER BY id")
    add("SELECT id FROM nocase WHERE name = 'abc' ORDER BY id")
    add("SELECT id FROM nocase WHERE name >= 'b' ORDER BY id")
    # utf16
    add("SELECT * FROM t ORDER BY id", "o", "", "u16.db")
    add("SELECT s, count(*) FROM t GROUP BY s ORDER BY s", "o", "", "u16.db")
    add("SELECT id FROM t WHERE s = 'apple' ORDER BY id", "o", "", "u16.db")
    add("SELECT id FROM t WHERE s >= 'c' ORDER BY id", "o", "", "u16.db")
    add("SELECT upper(s), length(s) FROM t ORDER BY id", "o", "", "u16.db")
    # generated columns
    add("SELECT * FROM g ORDER BY id", "o", "", "gen.db")
    add("SELECT id, v, s, w, t FROM g WHERE v > 5 ORDER BY id", "o", "", "gen.db")
    add("SELECT id FROM g WHERE s = 'x-1' ORDER BY id", "o", "", "gen.db")
    add("SELECT sum(v), count(w), max(t) FROM g", "o", "", "gen.db")
    add("SELECT id, typeof(v), typeof(w), typeof(t) FROM g ORDER BY id", "o", "", "gen.db")
    add("SELECT t, count(*) FROM g GROUP BY t ORDER BY t", "o", "", "gen.db")
    add("SELECT * FROM h ORDER BY id", "o", "", "gen.db")
    add("SELECT id, x, y, z FROM h WHERE x > 0 ORDER BY id", "o", "", "gen.db")
    # empty / weird
    add("SELECT * FROM empty")
    add("SELECT x FROM empty WHERE x = 1")
    add("SELECT 1 FROM empty")
    add("SELECT count(*) FROM empty GROUP BY x")
    add("SELECT * FROM emp WHERE 0")
    add("SELECT * FROM emp WHERE NULL")
    add("SELECT * FROM emp WHERE 'abc'")
    add("SELECT id FROM emp WHERE '1abc' ORDER BY id LIMIT 3")
    add("SELECT id FROM emp WHERE id ORDER BY id LIMIT 3")
    add("SELECT id FROM emp WHERE 0.5 ORDER BY id LIMIT 3")
    add("SELECT EMP.ID, Name FROM Emp ORDER BY Id LIMIT 2")
    add('SELECT "id", "name" FROM "emp" ORDER BY "id" LIMIT 2')
    add("SELECT `id`, [name] FROM emp ORDER BY id LIMIT 2")
    add('SELECT "nosuchcol" FROM emp ORDER BY id LIMIT 2')
    add("SELECT id AS 'x y' FROM emp ORDER BY id LIMIT 2")
    add("SELECT id x, name AS n, salary + 1, upper( name ) FROM emp ORDER BY id LIMIT 2")
    add("SELECT emp.id, e2.id FROM emp, emp AS e2 WHERE emp.id = e2.id - 1 AND emp.id < 4 ORDER BY 1")
    add("SELECT id FROM emp NOT INDEXED WHERE dept = 'eng' ORDER BY id")
    add("SELECT id FROM emp INDEXED BY emp_dept WHERE dept = 'eng' ORDER BY id")
    return q


# ------------------------------------------------------------------------------------------------ random queries
class Gen:
    COLS = ["a", "b", "c", "d", "e", "f"]

    def __init__(self, seed):
        self.r = random.Random(seed)

    def lit(self):
        r = self.r
        return r.choice(["0", "1", "2", "5", "-3", "10", "100", "1.5", "0.5", "-2.25", "1e3", "'5'", "'abc'", "'A'", "''", "'10'", "'3.5'", "' 7'", "NULL", "x'41'", "9223372036854775807", "2.0"])

    def leaf(self):
        r = self.r
        return r.choice(self.COLS) if r.random() < 0.55 else self.lit()

    def expr(self, depth):
        r = self.r
        if depth <= 0 or r.random() < 0.2:
            return self.leaf()
        k = r.random()
        e = lambda: self.expr(depth - 1)
        if k < 0.25:
            return "(%s %s %s)" % (e(), r.choice(["+", "-", "*", "/", "%", "||", "&", "|", "<<", ">>"]), e())
        if k < 0.45:
            return "(%s %s %s)" % (e(), r.choice(["=", "<", "<=", ">", ">=", "!=", "IS", "IS NOT"]), e())
        if k < 0.52:
            return "(%s %s %s)" % (e(), r.choice(["AND", "OR"]), e())
        if k < 0.56:
            return "(NOT %s)" % e()
        if k < 0.6:
            return "(%s IS%s NULL)" % (e(), r.choice(["", " NOT"]))
        if k < 0.64:
            return "(%s%s IN (%s, %s))" % (e(), r.choice(["", " NOT"]), e(), e())
        if k < 0.68:
            return "(%s%s BETWEEN %s AND %s)" % (e(), r.choice(["", " NOT"]), e(), e())
        if k < 0.72:
            return "(CAST(%s AS TEXT)%s LIKE %s)" % (e(), r.choice(["", " NOT"]), r.choice(["'%5%'", "'a%'", "'_'", "'%'", "'1__'", "'%.%'"]))
        if k < 0.78:
            return "(CASE WHEN %s THEN %s ELSE %s END)" % (e(), e(), e())
        if k < 0.82:
            return "(CASE %s WHEN %s THEN %s WHEN %s THEN %s END)" % (e(), e(), e(), e(), e())
        if k < 0.88:
            return "CAST(%s AS %s)" % (e(), r.choice(["INTEGER", "TEXT", "REAL", "NUMERIC", "BLOB"]))
        if k < 0.9:
            return "(-%s)" % e()
        fn = r.choice(["abs", "length", "lower", "upper", "typeof", "hex", "round", "trim", "ltrim", "rtrim", "unicode"])
        if fn in ("round",) and r.random() < 0.5:
            return "round(%s, %d)" % (e(), r.randint(0, 3))
        k = r.random()
        if k < 0.1:
            return "substr(%s, %s%s)" % (e(), r.choice(["1", "2", "-2", "0", "3"]), r.choice(["", ", 2", ", 3", ", -1"]))
        if k < 0.2:
            return "coalesce(%s, %s)" % (e(), e())
        if k < 0.25:
            return "nullif(%s, %s)" % (e(), e())
        if k < 0.3:
            return "%s(%s, %s)" % (r.choice(["min", "max"]), e(), e())
        if k < 0.35:
            return "instr(%s, %s)" % (e(), e())
        if k < 0.4:
            return "replace(%s, %s, %s)" % (e(), r.choice(["'a'", "'5'", "'.'"]), e())
        if k < 0.45:
            return "ifnull(%s, %s)" % (e(), e())
        return "%s(%s)" % (fn, e())

    def mixed_query(self):
        r = self.r
        n = r.randint(1, 3)
        sel = ", ".join(self.expr(r.randint(1, 3)) for _ in range(n))
        where = ""
        if r.random() < 0.5:
            where = " WHERE " + self.expr(r.randint(1, 3))
        return "SELECT id, %s FROM mixed%s ORDER BY id" % (sel, where)

    def agg_term(self):
        r = self.r
        c = r.choice(self.COLS)
        # the order of the rows decides whether a sum of big integers overflows: only small integers go in
        safe = "CASE WHEN typeof(%s) <> 'integer' OR abs(%s) < 1000000 THEN %s END" % (c, c, c)
        t = r.choice(["count(*)", "count(%s)", "sum(%s)", "total(%s)", "avg(%s)", "min(%s)", "max(%s)", "count(DISTINCT %s)", "sum(DISTINCT %s)"])
        return t.replace("%s", safe if t.split("(")[0] in ("sum", "total", "avg") or "sum(DISTINCT" in t else c)

    def agg_query(self):
        r = self.r
        g = r.choice(["b", "typeof(a)", "typeof(c)", "id % 7", "c IS NULL", "substr(b,1,1)", "typeof(d)", "e IS NULL"])
        aggs = ", ".join(
            self.agg_term()
            for _ in range(r.randint(1, 3))
        )
        having = ""
        if r.random() < 0.3:
            having = " HAVING count(*) %s %d" % (r.choice([">", ">=", "<", "="]), r.randint(0, 6))
        return "SELECT %s, %s FROM mixed GROUP BY %s%s ORDER BY 1, 2, 3" % (g, aggs, g, having)

    def lit_any(self):
        r = self.r
        return r.choice(["5", "5.0", "5.5", "'5'", "'5.0'", "'abc'", "'A'", "''", "NULL", "-1", "0", "10", "'10'", "'9'", "3.14", "'3.14'", "1000", "x'41'", "9223372036854775807", "-9223372036854775808", "1e300", "'x'", "' 5'", "0.5", "2147483648", "'é'"])

    def idx_query(self):
        r = self.r
        if r.random() < 0.5:
            tab, cols, key = "mixed", ["a", "b", "c", "d", "e", "f"], "id"
        elif r.random() < 0.5:
            tab, cols, key = "wide", ["a", "b", "c", "s"], "a, b, c, s"
        else:
            tab, cols, key = "emp", ["dept", "salary", "name", "bonus", "boss", "id", "hired", "note"], "id"
        conds = []
        for _ in range(r.randint(1, 3)):
            c = r.choice(cols)
            op = r.choice(["=", "=", "<", "<=", ">", ">=", "!=", "IS", "IS NOT"])
            if r.random() < 0.15:
                conds.append("%s BETWEEN %s AND %s" % (c, self.lit_any(), self.lit_any()))
            elif r.random() < 0.1:
                conds.append("%s IN (%s, %s)" % (c, self.lit_any(), self.lit_any()))
            elif r.random() < 0.15:
                conds.append("%s %s %s" % (self.lit_any(), op, c))
            else:
                conds.append("%s %s %s" % (c, op, self.lit_any()))
        w = (" OR " if r.random() < 0.15 else " AND ").join(conds)
        sel = "*" if r.random() < 0.5 else "%s, %s" % (key, r.choice(cols))
        return "SELECT %s FROM %s%s WHERE %s ORDER BY %s" % (sel, tab, r.choice(["", "", " NOT INDEXED"]), w, key if tab != "emp" else "id")

    def join_query(self):
        r = self.r
        kind = r.choice(["JOIN", "LEFT JOIN", "JOIN", "LEFT JOIN"])
        on = r.choice(["e.dept = d.code", "d.code = e.dept AND d.budget > 500000", "e.dept = d.code OR d.budget IS NULL", "lower(e.dept) = lower(d.code)", "e.salary > d.budget / 10", "e.id < 6 AND d.code = 'eng'"])
        where = r.choice(["", " WHERE e.salary > 60000", " WHERE d.title IS NULL", " WHERE e.id % 3 = 0", " WHERE d.budget > 100000 AND e.bonus IS NOT NULL"])
        if r.random() < 0.3:
            return "SELECT d.code, count(e.id), sum(e.salary), max(e.name) FROM dept d %s emp e ON %s%s GROUP BY d.code ORDER BY d.code" % (kind, on.replace("e.dept = d.code", "e.dept = d.code"), where)
        proj = r.choice(["", " JOIN proj p ON p.owner = e.id", " LEFT JOIN proj p ON p.owner = e.id"])
        cols = "e.id, d.code" + (", p.pid" if proj else "")
        return "SELECT %s FROM emp e %s dept d ON %s%s%s ORDER BY e.id, d.code%s" % (cols, kind, on, proj, where, ", p.pid" if proj else "")

    def sub_query(self):
        r = self.r
        p = r.choice(["salary > 100000", "dept = 'eng'", "id < 30", "bonus IS NULL", "name LIKE '%a%'"])
        k = r.randint(0, 7)
        if k == 0:
            return "SELECT id FROM emp WHERE %s AND id IN (SELECT owner FROM proj WHERE cost %s %s) ORDER BY id" % (p, r.choice([">", "<", "="]), self.lit_any())
        if k == 1:
            return "SELECT id FROM emp e WHERE EXISTS (SELECT 1 FROM proj p WHERE p.owner = e.id AND p.pid %s %d) AND %s ORDER BY id" % (r.choice(["<", ">"]), r.randint(1, 40), p)
        if k == 2:
            return "SELECT id, (SELECT count(*) FROM proj WHERE owner = emp.id), (SELECT max(pid) FROM proj WHERE owner = emp.id) FROM emp WHERE %s ORDER BY id" % p
        if k == 3:
            return "SELECT * FROM (SELECT dept, count(*) AS n, avg(salary) AS s FROM emp WHERE %s GROUP BY dept) WHERE n > 1 ORDER BY dept" % p
        if k == 4:
            return "SELECT id, salary FROM emp WHERE salary %s (SELECT %s(salary) FROM emp WHERE %s) ORDER BY id" % (r.choice([">", "<", ">=", "="]), r.choice(["avg", "min", "max"]), p)
        if k == 5:
            return "WITH t AS (SELECT id, dept, salary FROM emp WHERE %s) SELECT dept, count(*), sum(salary) FROM t GROUP BY dept ORDER BY dept" % p
        if k == 6:
            return "SELECT id FROM emp WHERE id NOT IN (SELECT boss FROM emp WHERE boss IS NOT NULL) AND %s ORDER BY id" % p
        return "SELECT e.id, (SELECT title FROM dept WHERE code = e.dept) FROM emp e WHERE %s ORDER BY e.id" % p

    def compound_query(self):
        r = self.r
        def part():
            return r.choice(["SELECT dept FROM emp WHERE %s" % r.choice(["salary > 100000", "id < 20", "bonus IS NULL"]), "SELECT code FROM dept", "SELECT dept FROM emp WHERE id %% %d = 0" % r.randint(2, 9), "SELECT title FROM proj WHERE pid < 10", "SELECT name FROM emp WHERE id < 12"])
        k = r.randint(2, 3)
        ops = [r.choice(["UNION", "UNION ALL", "INTERSECT", "EXCEPT"]) for _ in range(k - 1)]
        text = part()
        for op in ops:
            text += " %s %s" % (op, part())
        return text + " ORDER BY 1" + r.choice(["", " DESC", " LIMIT 4", " LIMIT 3 OFFSET 2"])

    def emp_query(self):
        r = self.r
        preds = [
            "salary > %d" % r.choice([30000, 60000, 100000, 150000]), "salary <= %d" % r.choice([30000, 60000, 100000]), "dept = '%s'" % r.choice(["eng", "ops", "hr", "sales", "none"]),
            "dept IS NULL", "bonus IS NOT NULL", "bonus > %s" % r.choice(["0", "1", "100.5"]), "name LIKE '%s'" % r.choice(["a%", "%e", "_o%", "%i%"]), "boss = %d" % r.randint(1, 20),
            "id %% %d = 0" % r.randint(2, 7), "hired < '%d-06-15'" % r.randint(2005, 2020), "hired BETWEEN '2010-01-01' AND '2015-12-31'", "id IN (%s)" % ",".join(str(r.randint(1, 70)) for _ in range(5)),
            "salary + coalesce(bonus, 0) > %d" % r.choice([60000, 100000]), "length(name) > %d" % r.randint(2, 5), "note = '%s'" % r.choice(["", "abc", "7", "12abc"]), "upper(name) = 'ANN'", "id > %d" % r.randint(1, 60), "id <= %d" % r.randint(1, 60),
            "name > '%s'" % r.choice(["a", "B", "m", "Z"]), "salary BETWEEN %d AND %d" % (r.choice([30000, 50000]), r.choice([100000, 200000])),
        ]
        p = r.choice(preds)
        if r.random() < 0.5:
            p = "%s %s %s" % (p, r.choice(["AND", "OR"]), r.choice(preds))
        if r.random() < 0.1:
            p = "NOT (%s)" % p
        kind = r.random()
        if kind < 0.35:
            return "SELECT id, name, salary FROM emp WHERE %s ORDER BY id" % p
        if kind < 0.5:
            return "SELECT count(*), sum(salary), min(salary), max(salary), avg(bonus) FROM emp WHERE %s" % p
        if kind < 0.65:
            return "SELECT dept, count(*), sum(salary), min(hired), max(name) FROM emp WHERE %s GROUP BY dept ORDER BY dept" % p
        if kind < 0.75:
            return "SELECT e.id, d.title FROM emp e LEFT JOIN dept d ON d.code = e.dept WHERE %s ORDER BY e.id" % p.replace("id", "e.id").replace("e.e.id", "e.id")
        if kind < 0.85:
            return "SELECT id FROM emp WHERE %s ORDER BY %s %s, id LIMIT %d OFFSET %d" % (p, r.choice(["salary", "name", "hired", "dept", "bonus"]), r.choice(["ASC", "DESC"]), r.randint(0, 12), r.randint(0, 5))
        if kind < 0.92:
            return "SELECT DISTINCT dept, substr(hired, 1, 3) FROM emp WHERE %s ORDER BY 1, 2" % p
        return "SELECT id FROM emp WHERE %s AND id IN (SELECT owner FROM proj) ORDER BY id" % p


def random_queries(seed, n):
    g = Gen(seed)
    out = []
    for i in range(n):
        k = g.r.random()
        if k < 0.3:
            sql = g.mixed_query()
        elif k < 0.4:
            sql = g.agg_query()
        elif k < 0.55:
            sql = g.emp_query()
        elif k < 0.75:
            sql = g.idx_query()
        elif k < 0.83:
            sql = g.join_query()
        elif k < 0.92:
            sql = g.sub_query()
        else:
            sql = g.compound_query()
        out.append(("o", "", "a.db", sql))
    return out


# ------------------------------------------------------------------------------------------------ running
def run_queries(d, queries):
    d = pathlib.Path(d)
    out = []
    cons = {}
    for i, (flag, params, db, sql) in enumerate(queries):
        if db not in cons:
            cons[db] = sqlite3.connect("file:%s?mode=ro" % (d / db).as_posix(), uri=True)
        con = cons[db]
        args = [dec_param(p) for p in params.split(";")] if params else []
        out.append("Q %d %s %s" % (i, db, flag))
        try:
            if ":a" in sql or ":b" in sql:
                # named parameters: Python wants a mapping
                cur = con.execute(sql, {"a": args[0], "b": args[1]} if len(args) > 1 else {"a": args[0]})
            else:
                cur = con.execute(sql, args)
            rows = cur.fetchall()
            names = [c[0] for c in cur.description] if cur.description else []
        except Exception:
            out.append("X")
            continue
        out.append("C " + "|".join(enc(n) for n in names))
        lines = ["R " + "|".join(enc(v) for v in row) for row in rows]
        if flag == "u":
            lines.sort()
        out.extend(lines)
    for con in cons.values():
        con.close()
    return "\n".join(out) + "\n"


def write_queries(path, queries):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        for flag, params, db, sql in queries:
            assert "\t" not in sql and "\n" not in sql
            f.write("%s\t%s\t%s\t%s\n" % (flag, params, db, sql))


def read_queries(path):
    out = []
    for line in open(path, encoding="utf-8").read().split("\n"):
        if line:
            flag, params, db, sql = line.split("\t", 3)
            out.append((flag, params, db, sql))
    return out


def main(argv):
    cmd = argv[1] if len(argv) > 1 else ""
    if cmd == "write":
        d = pathlib.Path(argv[2])
        seed = int(argv[3]) if len(argv) > 3 else 1
        n = int(argv[4]) if len(argv) > 4 else 400
        make_dbs(d, seed)
        qs = hand_queries() + emp_queries() + random_queries(seed, n)
        write_queries(d / "queries.txt", qs)
        (d / "expected.txt").write_text(run_queries(d, qs), encoding="utf-8", newline="\n")
        print("%d queries" % len(qs))
    elif cmd == "supported":
        v = tuple(int(x) for x in sqlite3.sqlite_version.split("."))
        if not ((3, 45) <= v[:2] <= (3, 49)):
            print("SQLite %s: the answers were made with 3.45 to 3.49" % sqlite3.sqlite_version)
            return 1
    elif cmd == "fuzzdb":
        make_fuzz_db(argv[2])
        print(pathlib.Path(argv[2]).read_bytes().hex())
    elif cmd == "check":
        d = pathlib.Path(argv[2]) if len(argv) > 2 else HERE.parent / "sql"
        qs = read_queries(d / "queries.txt")
        got = run_queries(d, qs)
        want = (d / "expected.txt").read_text(encoding="utf-8").replace("\r\n", "\n")
        if got != want:
            for i, (a, b) in enumerate(zip(got.split("\n"), want.split("\n"))):
                if a != b:
                    print("line %d differs:\n got: %s\nwant: %s" % (i + 1, a, b))
                    break
            return 1
        print("same: %d queries" % len(qs))
    elif cmd == "run":
        d = pathlib.Path(argv[2])
        sys.stdout.write(run_queries(d, read_queries(d / "queries.txt")))
    else:
        print(__doc__)
        return 2
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
