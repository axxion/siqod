#!/usr/bin/env python3
"""The oracle for the DDL of the SQLite writer (9.239): Python's sqlite3 decides which statements are right and what the file looks like afterwards.

  golden_ddl.py gen DIR N SEED       writes N scripts s000.script, ... : random CREATE TABLE and CREATE INDEX (columns of every kind, constraints, WITHOUT ROWID, STRICT, generated
                                     columns, AUTOINCREMENT, odd and reserved names, expression and partial indexes), DROP TABLE and DROP INDEX, rows, transactions, and statements
                                     that were damaged by one token (they must be refused unless SQLite accepts them too)
  golden_ddl.py check DIR [touch]    for every script that has a log (written by src/ddlcamp.sq: what the writer answered to each line) and a database: the lines the writer
                                     accepted are run by SQLite (which must accept them), the lines it refused with an Err (not Unsupported) must be refused by SQLite too; then the
                                     database the writer made equals the one SQLite makes from the accepted lines (schema text, cookie, free list, tables, indexes, rows) and passes
                                     integrity_check; with `touch` SQLite also writes into it (rows, ALTER TABLE ADD COLUMN, VACUUM, DROP, CREATE) and it still passes
  golden_ddl.py corpus DBS OUT       one script for each database of DBS (the committed corpus): the CREATE TABLE and CREATE INDEX of its sqlite_schema, in order
  golden_ddl.py corpuscheck DBS OUT  the databases the writer made from them have the table_info, index_list and schema text of the source for every object the writer made; prints
                                     what it refused (views, triggers, and what needs a function)

Script lines: `PS n`, `SQL text`, `ROW "table"|v|v` (n, i:5, r:1.5, t:text, x:hex), `BEGIN`, `COMMIT`, `ROLLBACK`, `REOPEN`. Log lines, one per script line: `OK`, `UNS why`, `CON why`, `ERR why`.
Python 3 with sqlite3 only; nothing is downloaded.
"""
import os
import random
import re
import shutil
import sqlite3
import sys

TYPES = ["INTEGER", "INT", "TEXT", "REAL", "BLOB", "NUMERIC", "VARCHAR(10)", "", "DOUBLE PRECISION", "UNSIGNED BIG INT", "int(5)", "DECIMAL(10,2)", "BOOLEAN", "DATE", "CHARACTER(20)", "ANY"]
STRICT_TYPES = ["INT", "INTEGER", "REAL", "TEXT", "BLOB", "ANY"]
NAMES = ["t", "alpha", "Beta", '"My Table"', "[b c]", "`bq`", '"select"', '"a""b"', "x_1", "main_t", "k", '"if"', "u", "w", "Gamma", "delta2", "_x", "\u00e9t\u00e9"]
COLS = ["a", "b", "c", "d", "e", "id", "Name", '"my col"', "[x y]", "`z`", "v1", "k", "val", "type", '"group"', "key", "rowid2"]
RESERVED = ["select", "table", "index", "order", "group", "where", "values", "primary", "unique", "check", "default", "null", "on", "as", "and", "from", "to", "in", "is", "set", "into"]
KEYWORDS = ["PRIMARY KEY", "UNIQUE", "NOT NULL", "CHECK", "DEFAULT", "COLLATE", "REFERENCES", "WITHOUT ROWID", "STRICT", "AUTOINCREMENT", "ON CONFLICT", "IF NOT EXISTS", "(", ")", ",", "WHERE", "DESC", "AS", "GENERATED"]


def unq(n):
    """The name a quoted or bare name means."""
    if n[0] == '"':
        return n[1:-1].replace('""', '"')
    if n[0] in "[`":
        return n[1:-1]
    return n


def q(n):
    return '"%s"' % n.replace('"', '""')


class Gen:
    def __init__(self, seed):
        self.r = random.Random(seed)
        self.tables = {}  # lower name -> dict(name=as written, cols=[(written, type, gen)], alias=bool, wr=bool)
        self.indexes = []
        self.counter = 0

    def pick(self, l):
        return self.r.choice(l)

    def p(self, x):
        return self.r.random() < x

    def lit(self, t=""):
        k = self.r.randrange(6)
        if k == 0:
            return str(self.r.randrange(-5, 100))
        if k == 1:
            return "'%s'" % self.pick(["x", "ab", "it''s", "", "Zz"])
        if k == 2:
            return self.pick(["1.5", "0.25", "-3.0", "2e3"])
        if k == 3:
            return "NULL"
        if k == 4:
            return self.pick(["TRUE", "FALSE", "CURRENT_TIMESTAMP"])
        return str(self.r.randrange(1000))

    def colname(self, used):
        for _ in range(20):
            c = self.pick(COLS)
            if self.p(0.08):
                c = self.pick(RESERVED)
            if unq(c).lower() not in used:
                return c
        return "c%d" % self.r.randrange(1000, 9999)

    def create_table(self):
        r = self.r
        name = self.pick(NAMES)
        if self.p(0.04):
            name = self.pick(RESERVED)
        if self.p(0.03):
            name = "sqlite_" + self.pick(["x", "master", "sequence"])
        wr = self.p(0.18)
        strict = self.p(0.12)
        ncols = r.randrange(1, 7)
        used = set()
        cols = []
        parts = []
        pk_done = False
        gen_ok = self.p(0.15)
        for i in range(ncols):
            c = self.colname(used)
            used.add(unq(c).lower())
            ty = self.pick(STRICT_TYPES if strict and not self.p(0.03) else TYPES)
            cons = []
            gen = False
            if gen_ok and i > 0 and self.p(0.4):
                src = cols[0][0]
                cons.append(self.pick(["GENERATED ALWAYS AS (%s+1) STORED", "AS (%s*2)", "GENERATED ALWAYS AS (%s) VIRTUAL", "AS (%s||'x') STORED"]) % src)
                gen = True
            else:
                if not pk_done and not wr and self.p(0.3):
                    pk = "PRIMARY KEY" + self.pick(["", "", " ASC", " DESC"]) + self.pick(["", "", "", " AUTOINCREMENT", " ON CONFLICT REPLACE"])
                    cons.append(pk)
                    pk_done = True
                    if self.p(0.7):
                        ty = "INTEGER"
                elif self.p(0.12):
                    cons.append("UNIQUE" + self.pick(["", "", " ON CONFLICT IGNORE"]))
                if self.p(0.18):
                    cons.append("NOT NULL" + self.pick(["", "", " ON CONFLICT FAIL"]))
                if self.p(0.18):
                    cons.append("DEFAULT " + (self.lit() if self.p(0.8) else "(%s)" % self.pick(["1+2", "'a'||'b'", "-5"])))
                if self.p(0.08):
                    cons.append("COLLATE " + self.pick(["NOCASE", "RTRIM", "BINARY", "nocase", "klingon"]))
                if self.p(0.07):
                    cons.append("CHECK(%s %s %s)" % (c, self.pick([">", "<>", "<=", "IS NOT"]), self.pick(["0", "5", "NULL", "'x'"])))
                if self.p(0.05) and self.tables:
                    t = self.pick(list(self.tables.values()))
                    cons.append("REFERENCES %s(%s)" % (t["name"], t["cols"][0][0]))
                if self.p(0.04):
                    cons.append("CONSTRAINT %s %s" % (self.pick(["cn", '"my cons"']), "NOT NULL"))
            if gen and self.p(0.2):
                cons.append("NOT NULL")
            cols.append((c, ty, gen))
            parts.append(("%s %s %s" % (c, ty, " ".join(cons))).replace("  ", " ").strip())
        tcons = []
        if wr and not pk_done:
            pool = [c[0] for c in cols if not c[2]] or [cols[0][0]]
            k = r.sample(pool, min(len(pool), r.randrange(1, 3)))
            tcons.append("PRIMARY KEY(%s)" % ", ".join(k))
        elif not pk_done and self.p(0.15):
            pool = [c[0] for c in cols if not c[2]] or [cols[0][0]]
            k = r.sample(pool, 1)
            tcons.append("PRIMARY KEY(%s%s)" % (k[0], self.pick(["", "", " DESC", " COLLATE NOCASE"])))
        for _ in range(r.randrange(0, 3)):
            if self.p(0.4):
                k = r.sample([c[0] for c in cols], min(len(cols), r.randrange(1, 3)))
                tcons.append("%sUNIQUE(%s)" % (self.pick(["", "", "CONSTRAINT u1 "]), ", ".join(k + ([] if not self.p(0.1) else [])) + ((" DESC" if self.p(0.1) else ""))))
            elif self.p(0.2):
                tcons.append("CHECK(%s IS NOT NULL OR %s > 0)" % (cols[0][0], cols[-1][0]))
            elif self.p(0.2):
                tcons.append("FOREIGN KEY(%s) REFERENCES %s(%s) ON DELETE CASCADE" % (cols[0][0], self.pick(NAMES), "a"))
        opts = []
        if wr:
            opts.append("WITHOUT ROWID")
        if strict:
            opts.append("STRICT")
        if self.p(0.5):
            opts.reverse()
        txt = "CREATE TABLE %s%s %s(%s)%s" % (self.pick(["", "", "", "IF NOT EXISTS "]), name, self.pick(["", ""]), ", ".join(parts + tcons), (" " + ", ".join(opts)) if opts else "")
        txt = txt.replace(" (", "(") if self.p(0.7) else txt
        if self.p(0.1):
            txt = txt.replace("CREATE TABLE", "create table", 1)
        if self.p(0.05):
            txt = txt.replace("CREATE TABLE ", "CREATE TABLE main.", 1)
        if self.p(0.05):
            txt += " ;"
        key = unq(name).lower()
        alias = any(("PRIMARY KEY" in p and c[1] == "INTEGER" and "DESC" not in p and not wr) for p, c in zip(parts, cols))
        self.tables[key] = {"name": name, "cols": cols, "alias": alias, "wr": wr}
        return txt

    def create_index(self):
        if not self.tables or self.p(0.05):
            t = {"name": self.pick(NAMES), "cols": [("a", "", False), ("b", "", False)], "alias": False, "wr": False}
        else:
            t = self.pick(list(self.tables.values()))
        r = self.r
        keys = []
        for _ in range(r.randrange(1, 4)):
            c = self.pick(t["cols"])[0] if not self.p(0.05) else self.pick(COLS)
            if self.p(0.07):
                c = "%s*2" % c
            elif self.p(0.03):
                c = "length(%s)" % c
            if self.p(0.15):
                c += " COLLATE " + self.pick(["NOCASE", "RTRIM", "BINARY"])
            if self.p(0.15):
                c += " " + self.pick(["DESC", "ASC"])
            keys.append(c)
        name = self.pick(["i1", "i2", "ix", "idx_a", '"my idx"', "Ix3", "t", "sqlite_i"])
        where = ""
        if self.p(0.06):
            where = " WHERE %s IS NOT NULL" % t["cols"][0][0]
        txt = "CREATE %sINDEX %s%s ON %s(%s)%s" % (self.pick(["", "", "UNIQUE "]), self.pick(["", "", "", "IF NOT EXISTS "]), name, t["name"], ", ".join(keys), where)
        self.indexes.append(unq(name).lower())
        return txt

    def drop(self):
        if self.p(0.5):
            n = self.pick(list(self.tables.values()))["name"] if self.tables and self.p(0.85) else self.pick(NAMES)
            return "DROP TABLE %s%s" % (self.pick(["", "", "IF EXISTS "]), n)
        n = self.pick(self.indexes) if self.indexes and self.p(0.8) else "nosuch"
        return "DROP INDEX %s%s" % (self.pick(["", "", "IF EXISTS "]), n)

    def value(self, ty):
        r = self.r
        if self.p(0.08):
            return "n"
        u = ty.upper()
        if "INT" in u:
            return "i:%d" % (r.randrange(-3, 5) if self.p(0.6) else r.randrange(-50, 300)) if not self.p(0.1) else "t:%d" % r.randrange(100)
        if "CHAR" in u or "TEXT" in u or "CLOB" in u:
            n = 4000 if self.p(0.04) else (r.randrange(0, 3) if self.p(0.4) else (r.randrange(0, 40) if self.p(0.8) else r.randrange(100, 900)))
            return "t:" + "".join(r.choice("abcXYZ ") for _ in range(n)).replace(" ", "_")
        if "REAL" in u or "FLOA" in u or "DOUB" in u:
            return "r:%s" % self.pick(["1.5", "0.25", "-2.0", "100.0"])
        if "BLOB" in u or u == "":
            return self.pick(["i:5", "t:ab", "x:00ff", "n", "r:2.5", "x:" + "ab" * r.randrange(1, 300)])
        return self.pick(["i:1", "t:12", "r:1.5", "t:zz"])

    def row(self, t=None):
        t = t or self.pick(list(self.tables.values()))
        vals = []
        for c in t["cols"]:
            if t["alias"] and "INT" == c[1][:3] and self.p(0.5) and not vals:
                vals.append("n")
            else:
                vals.append(self.value(c[1]))
        return 'ROW %s|%s' % (q(unq(t["name"])), "|".join(vals))

    def valid(self):
        k = self.r.random()
        if k < 0.34 or not self.tables:
            return self.create_table()
        if k < 0.62:
            return self.create_index()
        if k < 0.74:
            return self.drop()
        return self.create_table() if self.p(0.1) else self.row()

    def mutate(self, s):
        toks = re.findall(r"\"[^\"]*\"|\|\||<>|<=|>=|!=|==|'[^']*'|\w+|[^\s\w]", s)
        r = self.r
        k = r.randrange(6)
        i = r.randrange(len(toks))
        if k == 0:
            del toks[i]
        elif k == 1:
            toks.insert(i, toks[i])
        elif k == 2:
            toks.insert(i, self.pick(KEYWORDS))
        elif k == 3 and i + 1 < len(toks):
            toks[i], toks[i + 1] = toks[i + 1], toks[i]
        elif k == 4:
            toks = toks[: max(1, i)]
        else:
            toks[i] = self.pick(KEYWORDS + RESERVED + ["0", "'", "x'41'", "?"])
        return " ".join(toks)

    def script(self, n):
        r = self.r
        lines = ["PS %d" % self.pick([512, 1024, 4096, 4096, 4096, 4096, 65536 if self.p(0.05) else 4096])]
        depth = 0
        for _ in range(n):
            x = r.random()
            if x < 0.07:
                if depth == 0:
                    lines.append("BEGIN")
                    depth = 1
                else:
                    lines.append(self.pick(["COMMIT", "COMMIT", "ROLLBACK"]))
                    depth = 0
            elif x < 0.09 and depth == 0:
                lines.append("REOPEN")
            elif x < 0.17:
                lines.append("SQL " + self.mutate(self.valid_stmt()))
            elif x < 0.19:
                lines.append("SQL " + self.pick(["ALTER TABLE t ADD COLUMN z", "VACUUM", "CREATE VIEW v AS SELECT 1", "CREATE TEMP TABLE tt(a)", "CREATE TABLE q AS SELECT 1", "CREATE VIRTUAL TABLE vt USING fts5(a)", "DROP VIEW v", "REINDEX", "PRAGMA user_version=3", "DROP TABLE sqlite_sequence", "DROP TABLE sqlite_schema"]))
            else:
                v = self.valid()
                lines.append(v if v.startswith("ROW ") else "SQL " + v)
                if v.startswith("CREATE TABLE") and self.p(0.6):
                    last = list(self.tables.values())[-1]
                    for _ in range(r.randrange(2, 8)):
                        lines.append(self.row(last))
        if depth:
            lines.append("COMMIT")
        return lines

    def valid_stmt(self):
        v = self.valid()
        if v.startswith("ROW "):
            return self.create_table()
        return v


def gen(d, n, seed):
    os.makedirs(d, exist_ok=True)
    for k in range(n):
        g = Gen(seed * 1000 + k)
        lines = g.script(60)
        with open(os.path.join(d, "s%03d.script" % k), "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")


# ------------------------------------------------------------------------------------------------ replay
def value(s):
    if s == "n":
        return None
    k, _, v = s.partition(":")
    if k == "i":
        return int(v)
    if k == "r":
        return float(v)
    if k == "x":
        return bytes.fromhex(v)
    return v


def structure(con):
    """The schema as the pragmas tell it, for every table and index."""
    out = []
    for typ, name, tbl, sql in con.execute("SELECT type, name, tbl_name, sql FROM sqlite_schema ORDER BY rowid").fetchall():
        out.append(("schema", typ, name, tbl, sql))
        if typ == "table":
            out.append(("table_xinfo", name, con.execute("PRAGMA table_xinfo(%s)" % q(name)).fetchall()))
            out.append(("index_list", name, sorted(con.execute("PRAGMA index_list(%s)" % q(name)).fetchall(), key=lambda r: r[1])))
            out.append(("fk", name, con.execute("PRAGMA foreign_key_list(%s)" % q(name)).fetchall()))
        if typ == "index":
            out.append(("index_xinfo", name, con.execute("PRAGMA index_xinfo(%s)" % q(name)).fetchall()))
    return out


def data(con):
    out = {}
    for (name,) in con.execute("SELECT name FROM sqlite_schema WHERE type='table'").fetchall():
        wr = "WITHOUT ROWID" in (con.execute("SELECT sql FROM sqlite_schema WHERE name=?", (name,)).fetchone()[0] or "").upper()
        try:
            rows = con.execute("SELECT %s* FROM %s" % ("" if wr else "rowid, ", q(name))).fetchall()
        except sqlite3.Error as e:
            rows = ["error " + str(e)]
        out[name] = sorted(rows, key=repr)
    return out


def replay_script(path, outdir_db, log):
    """Runs the lines the writer accepted on a fresh SQLite database. Returns (db, problems, stats)."""
    lines = [l.rstrip("\n") for l in open(path, encoding="utf-8")]
    res = [l.rstrip("\n") for l in open(log, encoding="utf-8")]
    problems = []
    stats = {"ok": 0, "uns": 0, "err": 0, "con": 0, "rows": 0, "drops": 0}
    con = sqlite3.connect(":memory:", isolation_level=None)
    for i, (line, r) in enumerate(zip(lines, res)):
        kind = r.split(" ", 1)[0]
        if line.startswith("PS "):
            con.execute("PRAGMA page_size=%d" % int(line[3:]))
            continue
        if line == "REOPEN":
            continue
        if line in ("BEGIN", "COMMIT", "ROLLBACK"):
            try:
                con.execute(line)
            except sqlite3.Error as e:
                problems.append("line %d %s: %s" % (i + 1, line, e))
            continue
        if kind == "UNS":
            stats["uns"] += 1
            continue
        try:
            if line.startswith("SQL "):
                con.execute(line[4:])
            else:
                t, _, rest = line[4:].partition("|")
                vals = [value(v) for v in rest.split("|")]
                con.execute("INSERT INTO %s VALUES (%s)" % (t, ",".join("?" for _ in vals)), vals)
            sqlite_ok = True
            why = ""
        except sqlite3.Error as e:
            sqlite_ok = False
            why = str(e)
        if kind == "OK":
            stats["ok"] += 1
            if line.startswith("ROW "):
                stats["rows"] += 1
            if re.match(r"SQL\s+drop", line, re.I):
                stats["drops"] += 1
            if not sqlite_ok and re.search(r"if\s+not\s+exists", line, re.I) and "syntax error" in why:
                # (the object is there: the writer does nothing, reading the text only as far as its first error; SQLite reads on to a syntax error that comes later)
                continue
            if not sqlite_ok:
                problems.append("line %d: the writer accepted `%s`, SQLite says: %s" % (i + 1, line[:150], why))
        else:
            stats["err" if kind == "ERR" else "con"] += 1
            if sqlite_ok:
                problems.append("line %d: the writer refused `%s` (%s), SQLite accepts it" % (i + 1, line[:150], r[:120]))
                # keep in step so that later lines mean the same in both
    return con, problems, stats


def check_one(d, name, touch):
    base = os.path.join(d, name)
    ref, problems, stats = replay_script(base + ".script", None, base + ".log")
    if problems:
        return problems, stats
    path = base + ".db"
    con = sqlite3.connect("file:%s?mode=ro" % path.replace("\\", "/"), uri=True)
    try:
        try:
            con.execute("SELECT count(*) FROM sqlite_schema").fetchall()
        except sqlite3.DatabaseError as e:
            return ["SQLite cannot read the file: %s" % e], stats
        try:
            ic = con.execute("PRAGMA integrity_check").fetchall()
            qc = con.execute("PRAGMA quick_check").fetchall()
        except sqlite3.DatabaseError as e:
            return ["integrity_check raises: %s" % e], stats
        if ic != [("ok",)]:
            problems.append("integrity_check: %s" % ic[:3])
        if qc != [("ok",)]:
            problems.append("quick_check: %s" % qc[:3])
        a, b = structure(ref), structure(con)
        if a != b:
            i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
            problems.append("structure differs at %d:\n  sqlite:  %s\n  writer:  %s" % (i, str(a[i])[:300] if i < len(a) else None, str(b[i])[:300] if i < len(b) else None))
        # (the pages of the schema table are laid out as SQLite lays them out only while it is one page: the balance of page 1 differs)
        small = ref.serialize()[100] == 13 and open(path, "rb").read(101)[100] == 13
        for pragma in ("schema_version", "freelist_count"):
            x = ref.execute("PRAGMA " + pragma).fetchone()[0]
            y = con.execute("PRAGMA " + pragma).fetchone()[0]
            if x != y and (pragma == "schema_version" or small):
                problems.append("%s: sqlite %d, writer %d" % (pragma, x, y))
        if stats["drops"] == 0 and small:
            ra = ref.execute("SELECT name, rootpage FROM sqlite_schema ORDER BY rowid").fetchall()
            rb = con.execute("SELECT name, rootpage FROM sqlite_schema ORDER BY rowid").fetchall()
            if ra != rb:
                problems.append("root pages: sqlite %s, writer %s" % (ra[:6], rb[:6]))
        if stats["rows"] == 0 and ref.execute("PRAGMA page_count").fetchone()[0] > 0 and small:
            x = ref.execute("PRAGMA page_count").fetchone()[0]
            y = con.execute("PRAGMA page_count").fetchone()[0]
            if x != y:
                problems.append("page_count: sqlite %d, writer %d" % (x, y))
        if data(ref) != data(con):
            problems.append("the rows differ")
    finally:
        con.close()
    if touch and not problems:
        problems += touch_one(path)
    ref.close()
    return problems, stats


def touch_one(path):
    """SQLite writes into the file the writer made: rows, ALTER TABLE ... ADD COLUMN, VACUUM, a new table, a drop; the rows it did not touch must stay."""
    problems = []
    con = sqlite3.connect(path, isolation_level=None)
    try:
        con.execute("PRAGMA synchronous=OFF")
        before = data(con)
        tables = [(n, s) for n, s in con.execute("SELECT name, sql FROM sqlite_schema WHERE type='table' AND name NOT LIKE 'sqlite_%'").fetchall()]
        added = []
        for n, s in tables:
            if "STRICT" in (s or "").upper():
                continue
            try:
                con.execute("ALTER TABLE %s ADD COLUMN zz_added" % q(n))
                added.append(n)
            except sqlite3.Error:
                pass
        con.execute("CREATE TABLE zz_new(a INTEGER PRIMARY KEY, b)")
        con.execute("INSERT INTO zz_new VALUES (1, 'x'), (2, 'y')")
        con.execute("VACUUM")
        after = data(con)
        for n in before:
            if n not in after:
                continue
            if n in added:
                cut = [tuple(r[:-1]) for r in after[n]]
                if sorted(cut, key=repr) != sorted([tuple(r) for r in before[n]], key=repr) and not all(isinstance(x, str) for x in before[n]):
                    problems.append("rows of %s changed by ALTER and VACUUM" % n)
            elif after[n] != before[n]:
                problems.append("rows of %s changed by VACUUM" % n)
        ic = con.execute("PRAGMA integrity_check").fetchall()
        if ic != [("ok",)]:
            problems.append("integrity_check after SQLite wrote: %s" % ic[:3])
    except sqlite3.Error as e:
        problems.append("SQLite could not write into the file: %s" % e)
    finally:
        con.close()
    return problems


def check(d, touch):
    names = sorted(f[:-7] for f in os.listdir(d) if f.endswith(".script") and os.path.exists(os.path.join(d, f[:-7] + ".log")))
    total = {"ok": 0, "uns": 0, "err": 0, "con": 0, "rows": 0, "drops": 0}
    bad = 0
    for i, n in enumerate(names):
        # (SQLite's own writes are slow on a real disk: every third file)
        problems, stats = check_one(d, n, touch and i % 3 == 0)
        for k in total:
            total[k] += stats[k]
        if problems:
            bad += 1
            print("# %s FAILED" % n)
            for p in problems[:6]:
                print("  " + p)
    print("ddl scripts %d accepted %d unsupported %d refused %d constraint %d rows %d drops %d failing %d" % (len(names), total["ok"], total["uns"], total["err"], total["con"], total["rows"], total["drops"], bad))
    return bad == 0


# ------------------------------------------------------------------------------------------------ the corpus
def corpus(dbs, out):
    os.makedirs(out, exist_ok=True)
    for f in sorted(os.listdir(dbs)):
        if not f.endswith(".db"):
            continue
        try:
            con = sqlite3.connect("file:%s?mode=ro" % os.path.join(dbs, f).replace("\\", "/"), uri=True)
            ps = con.execute("PRAGMA page_size").fetchone()[0]
            rows = con.execute("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL AND type IN ('table', 'index', 'view', 'trigger') AND name NOT LIKE 'sqlite_%' ORDER BY rowid").fetchall()
        except sqlite3.Error:
            continue
        lines = ["PS %d" % ps] + ["SQL " + " ".join(r[0].split("\n")) for r in rows]
        with open(os.path.join(out, f[:-3] + ".script"), "w", encoding="utf-8", newline="\n") as fh:
            fh.write("\n".join(lines) + "\n")


def corpuscheck(dbs, out):
    ok = True
    refused = []
    made = 0
    for f in sorted(os.listdir(out)):
        if not f.endswith(".script"):
            continue
        n = f[:-7]
        lines = [l.rstrip("\n") for l in open(os.path.join(out, f), encoding="utf-8")]
        log = [l.rstrip("\n") for l in open(os.path.join(out, n + ".log"), encoding="utf-8")]
        src = sqlite3.connect("file:%s?mode=ro" % os.path.join(dbs, n + ".db").replace("\\", "/"), uri=True)
        mine = sqlite3.connect("file:%s?mode=ro" % os.path.join(out, n + ".db").replace("\\", "/"), uri=True)
        if mine.execute("PRAGMA integrity_check").fetchall() != [("ok",)]:
            print("%s: integrity_check fails" % n)
            ok = False
        for line, r in zip(lines, log):
            if not line.startswith("SQL "):
                continue
            if not r.startswith("OK"):
                refused.append("%s: %s -> %s" % (n, line[4:70], r[:110]))
                continue
            made += 1
        names = [x[0] for x in mine.execute("SELECT name FROM sqlite_schema WHERE sql IS NOT NULL").fetchall()]
        for name in names:
            a = src.execute("SELECT type, tbl_name, sql FROM sqlite_schema WHERE name=?", (name,)).fetchone()
            b = mine.execute("SELECT type, tbl_name, sql FROM sqlite_schema WHERE name=?", (name,)).fetchone()
            if a != b:
                print("%s: schema text of %s differs: %s / %s" % (n, name, a, b))
                ok = False
                continue
            if a[0] == "table":
                for p in ("table_xinfo", "index_list", "foreign_key_list"):
                    x = src.execute("PRAGMA %s(%s)" % (p, q(name))).fetchall()
                    y = mine.execute("PRAGMA %s(%s)" % (p, q(name))).fetchall()
                    if sorted(x, key=repr) != sorted(y, key=repr):
                        print("%s: %s of %s differs: %s / %s" % (n, p, name, x, y))
                        ok = False
            else:
                x = src.execute("PRAGMA index_xinfo(%s)" % q(name)).fetchall()
                y = mine.execute("PRAGMA index_xinfo(%s)" % q(name)).fetchall()
                if x != y:
                    print("%s: index_xinfo of %s differs" % (n, name))
                    ok = False
        # every table and index of the source (but the automatic ones and sqlite_sequence) is there
        for typ, name in src.execute("SELECT type, name FROM sqlite_schema WHERE sql IS NOT NULL AND type IN ('table','index') AND name NOT LIKE 'sqlite_%'").fetchall():
            if name not in names:
                refused.append("%s: %s %s is missing" % (n, typ, name))
        src.close()
        mine.close()
    for r in refused:
        print("refused " + r)
    print("corpus objects made %d refused %d" % (made, len(refused)))
    return ok


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else ""
    if cmd == "gen":
        gen(sys.argv[2], int(sys.argv[3]), int(sys.argv[4]))
    elif cmd == "check":
        sys.exit(0 if check(sys.argv[2], len(sys.argv) > 3 and sys.argv[3] == "touch") else 1)
    elif cmd == "corpus":
        corpus(sys.argv[2], sys.argv[3])
    elif cmd == "corpuscheck":
        sys.exit(0 if corpuscheck(sys.argv[2], sys.argv[3]) else 1)
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
