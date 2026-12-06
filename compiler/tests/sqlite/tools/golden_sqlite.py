#!/usr/bin/env python3
"""The oracle for std.sqlite (6.6f): Python's sqlite3 makes the test databases and reads them back.

  golden_sqlite.py small DIR       writes the small databases (the ones committed in ../dbs)
  golden_sqlite.py big DIR         writes the big ones (made at test time: every page size, deep trees, long overflow chains, UTF-16, auto-vacuum, WAL)
  golden_sqlite.py dump DIR [...]  prints the dump of every *.db in the directories (sorted by name), the format tests/sqlite/src/main.sq prints
  golden_sqlite.py check           dumps ../dbs and compares it with ../expected.txt

The dump is one line per fact, values as N (NULL), I<n>, R<the 16 hex digits of the double>, T"<text, bytes outside printable ASCII
and \\ " | as \\xNN>", B<hex>. Tables are read with NOT INDEXED, indexes with INDEXED BY: what Python prints is what SQLite itself reads.
Python 3 with sqlite3 only; nothing is downloaded.
"""
import os
import random
import re
import struct
import sys
import sqlite3
import pathlib

HERE = pathlib.Path(__file__).resolve().parent


# ------------------------------------------------------------------------------------------------ the dump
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


def q(name):
    return '"' + name.replace('"', '""') + '"'


def row_text(vals):
    return "|".join(enc(v) for v in vals)


def dump(path, name):
    out = ["== " + name]
    size = os.path.getsize(path)
    if size == 0:
        out.append("EMPTY")
        return out
    wal = path + "-wal"
    if os.path.exists(wal) and os.path.getsize(wal) > 0:
        out.append("ERR Wal")
        return out
    raw = open(path, "rb").read(100)
    uri = pathlib.Path(path).resolve().as_uri() + "?mode=ro&immutable=1"
    con = sqlite3.connect(uri, uri=True)
    con.text_factory = lambda b: b.decode("utf-8", "surrogatepass")

    def pragma(p):
        return con.execute("PRAGMA " + p).fetchall()

    out.append(
        "H page_size=%d pages=%d encoding=%s user_version=%d application_id=%d schema_cookie=%d freelist=%d reserved=%d wal=%d"
        % (
            pragma("page_size")[0][0],
            pragma("page_count")[0][0],
            pragma("encoding")[0][0],
            pragma("user_version")[0][0],
            pragma("application_id")[0][0],
            pragma("schema_version")[0][0],
            pragma("freelist_count")[0][0],
            raw[20],
            1 if raw[19] == 2 else 0,
        )
    )
    schema = con.execute("SELECT rowid,type,name,tbl_name,rootpage,sql FROM sqlite_schema ORDER BY rowid").fetchall()
    for r in schema:
        out.append("S " + row_text(r))
    table_list = {r[1]: r for r in pragma("table_list")}
    for (_rid, typ, tname, _tbl, _root, sql) in schema:
        if typ != "table":
            continue
        if sql and sql.upper().startswith("CREATE VIRTUAL"):
            continue
        wr = table_list[tname][4]
        cols = pragma("table_xinfo(%s)" % q(tname))
        out.append("T %s|%d|%d" % (enc(tname), wr, len(cols)))
        for (_cid, cname, ctype, notnull, _dflt, pk, hidden) in cols:
            out.append("C %s|%s|%d|%d|%d" % (enc(cname), enc(ctype), pk, notnull, hidden))
        if any(c[6] == 2 for c in cols):
            out.append("E %s|Unsupported" % enc(tname))
            continue
        if wr:
            # the b-tree of the primary key is the table: ORDER BY its columns (a covering index could be scanned otherwise)
            pkcols = sorted((c for c in cols if c[5] > 0), key=lambda c: c[5])
            descs = set()
            m = re.search(r"PRIMARY\s+KEY\s*\(([^)]*)\)", sql or "", re.I)
            if m:
                for item in m.group(1).split(","):
                    if re.search(r"\bDESC\b", item, re.I):
                        descs.add(item.strip().split()[0].strip('"').lower())
            order_pk = ",".join(q(c[1]) + (" DESC" if c[1].lower() in descs else "") for c in pkcols)
            rows = con.execute("SELECT * FROM %s NOT INDEXED ORDER BY %s" % (q(tname), order_pk)).fetchall()
            for r in rows:
                out.append("R %s|-|%s" % (enc(tname), row_text(r)))
        else:
            rows = con.execute("SELECT rowid,* FROM %s NOT INDEXED ORDER BY rowid" % q(tname)).fetchall()
            for r in rows:
                out.append("R %s|%d|%s" % (enc(tname), r[0], row_text(r[1:])))
        # lookups
        if rows:
            n = len(rows)
            if wr:
                pkcols = sorted((c for c in cols if c[5] > 0), key=lambda c: c[5])
                for at in sorted({0, n // 2, n - 1}):
                    key = [rows[at][c[0]] for c in pkcols]
                    where = " AND ".join("%s=?" % q(c[1]) for c in pkcols)
                    got = con.execute("SELECT * FROM %s WHERE %s" % (q(tname), where), key).fetchall()
                    out.append("K %s|%s|%s" % (enc(tname), row_text(key), row_text(got[0]) if got else "none"))
            else:
                ids = [r[0] for r in rows]
                for rid in [r for r in [ids[0], ids[n // 3], ids[n // 2], ids[-1], ids[0] - 1, ids[-1] + 1, 4611686018427387904] if -2**63 <= r < 2**63]:
                    got = con.execute("SELECT * FROM %s WHERE rowid=?" % q(tname), [rid]).fetchall()
                    out.append("L %s|%d|%s" % (enc(tname), rid, row_text(got[0]) if got else "none"))
    for (_rid, typ, iname, tbl, _root, sql) in schema:
        if typ != "index":
            continue
        ilist = {r[1]: r for r in pragma("index_list(%s)" % q(tbl))}[iname]
        xinfo = pragma("index_xinfo(%s)" % q(iname))
        keys = [x for x in xinfo if x[5] == 1]
        unique = ilist[2]
        auto = 0 if ilist[3] == "c" else 1
        partial = ilist[4]
        plain = int(
            not partial and all(x[2] is not None and x[3] == 0 and x[4] == "BINARY" for x in keys)
        )
        out.append(
            "I %s|%s|%s|%d|%d|%d"
            % (enc(iname), enc(tbl), ",".join((x[2] or "").lower() for x in keys), unique, auto, plain)
        )
        if not plain:
            continue
        sel = []
        for x in xinfo:
            sel.append("rowid" if x[1] == -1 else q(x[2]))
        base = "SELECT %s FROM %s INDEXED BY %s" % (",".join(sel), q(tbl), q(iname))
        order = " ORDER BY " + ",".join(sel)
        ent = con.execute(base + order).fetchall()
        for e in ent:
            out.append("X %s|%s" % (enc(iname), row_text(e)))
        nk = len(keys)
        n = len(ent)
        if n >= 4:
            c1 = q(keys[0][2])

            def probe(label, lo, hi, cond, args):
                if any(v is None for v in (lo or []) + (hi or [])):
                    return
                got = con.execute(base + " WHERE " + cond + order, args).fetchall()
                if label == "upto":
                    # an index puts NULL first: a search up to a key finds the NULLs too (SQL's <= skips them)
                    got = con.execute(base + " WHERE %s IS NULL" % c1 + order).fetchall() + got
                out.append(
                    "P %s|%s|lo=%s|hi=%s|n=%d|first=%s|last=%s"
                    % (
                        enc(iname),
                        label,
                        row_text(lo) if lo else "-",
                        row_text(hi) if hi else "-",
                        len(got),
                        row_text(got[0]) if got else "-",
                        row_text(got[-1]) if got else "-",
                    )
                )

            lo = list(ent[n // 4][:1])
            hi = list(ent[n // 2][:1])
            probe("range", lo, hi, "%s>=? AND %s<=?" % (c1, c1), lo + hi)
            mid = list(ent[n // 3][:1])
            probe("eq", mid, mid, "%s=?" % c1, mid)
            probe("upto", None, hi, "%s<=?" % c1, hi)
            probe("from", hi, None, "%s>=?" % c1, hi)
            if nk >= 2:
                two = list(ent[n // 5][:2])
                c2 = q(keys[1][2])
                probe("eq2", two, two, "%s=? AND %s=?" % (c1, c2), two)
    con.close()
    return out


def dump_dirs(dirs):
    lines = []
    for d in dirs:
        for f in sorted(os.listdir(d)):
            if f.endswith(".db"):
                lines += dump(os.path.join(d, f), f)
    return "\n".join(lines) + "\n"


# ------------------------------------------------------------------------------------------------ the databases
def fresh(path, page_size=4096, encoding=None, auto_vacuum=None, journal=None):
    for suffix in ("", "-wal", "-shm", "-journal"):
        if os.path.exists(path + suffix):
            os.remove(path + suffix)
    con = sqlite3.connect(path, isolation_level=None)
    con.execute("PRAGMA page_size=%d" % page_size)
    if encoding:
        con.execute("PRAGMA encoding='%s'" % encoding)
    if auto_vacuum is not None:
        con.execute("PRAGMA auto_vacuum=%s" % auto_vacuum)
    if journal:
        con.execute("PRAGMA journal_mode=%s" % journal)
    return con


def many(con, sql, rows):
    con.execute("BEGIN")
    con.executemany(sql, rows)
    con.execute("COMMIT")


def make_basic(path):
    con = fresh(path, 1024)
    con.execute("PRAGMA application_id=1234")
    con.execute("PRAGMA user_version=42")
    con.execute("CREATE TABLE ints(id INTEGER PRIMARY KEY, v INTEGER, note TEXT)")
    edge = [0, 1, -1, 2, 127, 128, 255, 256, 32767, 32768, -32768, -32769, 8388607, 8388608, -8388608, -8388609,
            2147483647, 2147483648, -2147483648, -2147483649, 2**47 - 1, 2**47, -2**47, -2**47 - 1, 2**63 - 1, -2**63,
            281474976710655, 281474976710656]
    many(con, "INSERT INTO ints(v,note) VALUES(?,?)", [(v, "v=%d" % v) for v in edge] + [(None, None)])
    con.execute("CREATE TABLE reals(id INTEGER PRIMARY KEY, r REAL, f FLOAT, n NUMERIC, u)")
    rv = [0.0, 1.0, -1.0, 0.5, 1e300, -1e-300, 5e-324, 3.0, 1e16, 1.7976931348623157e308, float("inf"), float("-inf"),
          123456.789, -0.0, 2.5, 4503599627370496.0, 9007199254740993.0]
    many(con, "INSERT INTO reals(r,f,n,u) VALUES(?,?,?,?)", [(x, x, x, x) for x in rv] + [(7, 7, 7, 7), (None, None, None, None)])
    con.execute("CREATE TABLE texts(id INTEGER PRIMARY KEY, t TEXT, b BLOB, c VARCHAR(10), d DOUBLE  PRECISION)")
    texts = ["", "a", "h\u00e9llo", "\u65e5\u672c\u8a9e", "\U0001f600", "x" * 300, "a\x00b", "tab\there", "quote\"pipe|back\\slash", "z", "Z", "\u00e9", "\u0101", "\u0100", "\uff5e", "ab", "abc", "b"]
    many(con, "INSERT INTO texts(t,b,c,d) VALUES(?,?,?,?)", [(t, t.encode("utf-8"), t[:10], len(t)) for t in texts] + [(None, bytes(range(256)), None, None), ("last", b"", "", 1.5)])
    con.execute("CREATE TABLE misc(a, b, c)")
    many(con, "INSERT INTO misc VALUES(?,?,?)", [
        (1, "x", b"\x01"), (1.5, "y", None), ("s", 2, 3.25), (b"bb", None, "t"), (None, None, None), (2, "x", 1), (2.0, "w", 2),
        (-7, "", b""), ("", 0, 0.0), (3, "x", "z"), (b"", 5, 5), (1, "x", "dup"), (1, "x", "dup2"), (0.1, "a", "b"), ("S", "s", "S"),
    ])
    con.execute('CREATE TABLE ".odd name"("col ""q""" TEXT, [x] INT, `y`, \'z\' REAL)')
    many(con, 'INSERT INTO ".odd name" VALUES(?,?,?,?)', [("a", 1, 2, 3.5), ("b", None, None, None)])
    con.execute("CREATE TABLE defaults(a INTEGER, b TEXT DEFAULT 'x')")
    many(con, "INSERT INTO defaults(a) VALUES(?)", [(1,), (2,)])
    for add in ("c INTEGER DEFAULT 7", "d REAL DEFAULT 2", "e TEXT DEFAULT 'zz''q'", "f DEFAULT -5", "g NUMERIC DEFAULT 1.5", "h TEXT"):
        con.execute("ALTER TABLE defaults ADD COLUMN " + add)
    many(con, "INSERT INTO defaults(a,c,h) VALUES(?,?,?)", [(3, 30, "h3"), (4, None, None)])
    con.execute("CREATE TABLE pk_text(name TEXT PRIMARY KEY, v)")
    many(con, "INSERT INTO pk_text VALUES(?,?)", [(n, i) for i, n in enumerate(["pear", "apple", "fig", "kiwi", "Banana", "cherry", "date"])])
    con.execute("CREATE TABLE multi(a TEXT UNIQUE, b INT, c TEXT COLLATE NOCASE, UNIQUE(b,c))")
    many(con, "INSERT INTO multi VALUES(?,?,?)", [("k%02d" % i, i % 5, "V%d" % (i // 5)) for i in range(15)])
    con.execute("CREATE TABLE auto(id INTEGER PRIMARY KEY AUTOINCREMENT, v)")
    many(con, "INSERT INTO auto(v) VALUES(?)", [(i,) for i in range(5)])
    con.execute("DELETE FROM auto WHERE id=3")
    con.execute("CREATE TABLE negid(id INTEGER PRIMARY KEY, v)")
    many(con, "INSERT INTO negid VALUES(?,?)", [(i, "r%d" % i) for i in (-5, -1, 0, 1, 2**40, 2**62, 2**63 - 1, -2**63, -2**40)])
    con.execute("CREATE TABLE pkdesc(a INTEGER PRIMARY KEY DESC, b)")
    many(con, "INSERT INTO pkdesc VALUES(?,?)", [(i, i * i) for i in (5, 3, 9, 1)])
    con.execute("CREATE TABLE intpk2(a INTEGER, b INTEGER, PRIMARY KEY(a))")
    many(con, "INSERT INTO intpk2 VALUES(?,?)", [(i, -i) for i in (4, 2, 8)])
    con.execute("CREATE TABLE \"if\"(\"a b\" INTEGER, c)")
    con.execute("CREATE INDEX i_ints_v ON ints(v)")
    con.execute("CREATE UNIQUE INDEX i_ints_note ON ints(note)")
    con.execute("CREATE INDEX i_texts_t ON texts(t)")
    con.execute("CREATE INDEX i_texts_desc ON texts(t DESC)")
    con.execute("CREATE INDEX i_texts_nocase ON texts(c COLLATE NOCASE)")
    con.execute("CREATE INDEX i_ints_expr ON ints(v*2)")
    con.execute("CREATE INDEX i_ints_part ON ints(v) WHERE v>0")
    con.execute("CREATE INDEX i_misc_ab ON misc(a,b)")
    con.execute("CREATE INDEX i_misc_c ON misc(c)")
    con.execute("CREATE INDEX i_texts_b ON texts(b, id)")
    con.execute("CREATE VIEW v_ints AS SELECT id, v FROM ints WHERE v>0")
    con.execute("CREATE TRIGGER trg AFTER INSERT ON auto BEGIN UPDATE auto SET v=v WHERE id=new.id; END")
    con.execute("DELETE FROM ints WHERE id IN (3,4,5)")
    con.execute("DELETE FROM misc WHERE rowid=4")
    con.close()


def vlen(n):
    k = 1
    while n >= 128:
        n >>= 7
        k += 1
    return k


def rec_len(types_and_sizes):
    """The payload length of a record whose columns have these (serial type, data size)."""
    hdr = 1 + sum(vlen(t) for t, _ in types_and_sizes)
    return hdr + sum(n for _, n in types_and_sizes)


def blob_for_table_payload(target):
    """The blob length n that makes the row (NULL, 5, 's', blob(n)) of t(id INTEGER PRIMARY KEY, a, s, b) have a payload of exactly `target` bytes."""
    for n in range(target + 1):
        if rec_len([(0, 0), (1, 1), (15, 1), (12 + 2 * n, n)]) == target:
            return n
    raise ValueError(target)


def text_for_index_payload(target):
    """The length of a text that makes the entry (text, rowid of 4 bytes) of an index have a payload of exactly `target` bytes."""
    for n in range(target + 1):
        if rec_len([(13 + 2 * n, n), (4, 4)]) == target:
            return n
    raise ValueError(target)


def leaf_payloads(path):
    """The payload sizes of all leaf cells of the table b-trees (kind 13) and of the index b-trees (kind 10), by walking from the roots of the schema."""
    d = open(path, "rb").read()
    ps = struct.unpack(">H", d[16:18])[0]
    ps = 65536 if ps == 1 else ps
    con = sqlite3.connect(path)
    roots = [r[0] for r in con.execute("select rootpage from sqlite_schema where rootpage>0")] + [1]
    con.close()
    out = {13: set(), 10: set()}

    def varint(at):
        v = 0
        for i in range(8):
            c = d[at + i]
            if c < 128:
                return (v << 7) | c, at + i + 1
            v = (v << 7) | (c & 127)
        return (v << 8) | d[at + 8], at + 9

    stack = list(roots)
    while stack:
        pno = stack.pop()
        off = (pno - 1) * ps
        h = off + (100 if pno == 1 else 0)
        kind = d[h]
        n = struct.unpack(">H", d[h + 3:h + 5])[0]
        interior = kind in (2, 5)
        ptrs = h + (12 if interior else 8)
        if interior:
            stack.append(struct.unpack(">I", d[h + 8:h + 12])[0])
        for i in range(n):
            c = off + struct.unpack(">H", d[ptrs + 2 * i:ptrs + 2 * i + 2])[0]
            if kind == 5:
                stack.append(struct.unpack(">I", d[c:c + 4])[0])
            elif kind == 2:
                stack.append(struct.unpack(">I", d[c:c + 4])[0])
                out.setdefault(2, set()).add(varint(c + 4)[0])
            else:
                out[kind].add(varint(c)[0])
    return out


def make_page(path, page_size, rows, seed):
    rnd = random.Random(seed)
    con = fresh(path, page_size)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a INTEGER, s TEXT, b BLOB)")
    # payloads of exactly X-3 .. X+3 for a table leaf (X = U-35) and for an index cell (X = (U-12)*64/255-23): the limit of each
    xt = page_size - 35
    xi = (page_size - 12) * 64 // 255 - 23
    data = []
    for k, delta in enumerate(range(-3, 4)):
        n = blob_for_table_payload(xt + delta)
        data.append((10000000 + k * 7 + 3, 5, "s", rnd.randbytes(n)))
        m = text_for_index_payload(xi + delta)
        data.append((20000000 + k * 7 + 3, 5, "i" * m, b""))
    big = [2 * xt, 3 * page_size]
    for i in range(rows):
        if i % 17 == 0:
            ln = big[(i // 17) % len(big)]
            data.append((i * 3 + 1, rnd.randrange(-1000, 1000), "s%d" % i + "q" * 5, rnd.randbytes(min(ln, 3 * page_size))))
        elif i % 11 == 0:
            data.append((i * 3 + 1, rnd.randrange(-10**12, 10**12), "k" * (xi - 4 + i % 9) + "%06d" % i, None))
        else:
            data.append((i * 3 + 1, rnd.randrange(-100, 100), "row %d %s" % (i, "x" * (i % 40)), bytes([i % 256]) * (i % 5)))
    many(con, "INSERT INTO t VALUES(?,?,?,?)", data)
    con.execute("CREATE INDEX t_a ON t(a)")
    con.execute("CREATE INDEX t_s ON t(s)")
    con.execute("CREATE TABLE w(k TEXT, n INTEGER, v BLOB, PRIMARY KEY(n,k)) WITHOUT ROWID")
    many(con, "INSERT INTO w VALUES(?,?,?)", [("key%d" % (i % 37), i, bytes([i % 251]) * (i % 90)) for i in range(rows // 2)])
    con.execute("CREATE INDEX w_k ON w(k)")
    con.execute("CREATE INDEX w_n ON w(n)")
    # delete rows: fragmentation and free pages
    con.execute("DELETE FROM t WHERE id % 7 = 1")
    con.close()
    got = leaf_payloads(path)
    for delta in range(-3, 4):
        assert xt + delta in got[13], (path, "table leaf payload", xt + delta)
        assert xi + delta in (got[10] | got.get(2, set())), (path, "index cell payload", xi + delta)


def make_utf16(path, enc):
    con = fresh(path, 1024, enc)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, s TEXT, n INTEGER, b BLOB)")
    words = ["a", "b", "z", "\u00e9", "\u0101", "\u0100", "\u65e5\u672c", "\U0001f600", "\uff5e", "ab", "", "\u00fc\u00df", "caf\u00e9", "\u0430\u0431", "\U00010400x", "\ud7ff", "\ue000", "\uffff"]
    many(con, "INSERT INTO t(s,n,b) VALUES(?,?,?)", [(w + str(i % 7), i, w.encode("utf-8")) for i in range(60) for w in words[i % 5:i % 5 + 3]] + [("long " * 200, 1, b"")])
    con.execute("CREATE INDEX t_s ON t(s)")
    con.execute("CREATE TABLE w(k TEXT PRIMARY KEY, v) WITHOUT ROWID")
    many(con, "INSERT OR IGNORE INTO w VALUES(?,?)", [(words[i % len(words)] + str(i % 11), i) for i in range(80)])
    con.close()


def make_without_rowid(path):
    con = fresh(path, 512)
    con.execute("CREATE TABLE w1(a INTEGER, b TEXT, c REAL, PRIMARY KEY(b,a)) WITHOUT ROWID")
    rnd = random.Random(11)
    many(con, "INSERT INTO w1 VALUES(?,?,?)", [(i, "g%d" % (i % 13), rnd.random() * 100) for i in range(300)])
    con.execute("CREATE TABLE w2(k TEXT PRIMARY KEY, v BLOB, n) WITHOUT ROWID")
    many(con, "INSERT INTO w2 VALUES(?,?,?)", [("key-%04d" % i, bytes([i % 256]) * (i % 70), i if i % 3 else None) for i in range(90)] + [("long" * 40 + str(i), b"", 1) for i in range(10)])
    con.execute("CREATE TABLE w3(x INT PRIMARY KEY, y) WITHOUT ROWID")
    many(con, "INSERT INTO w3 VALUES(?,?)", [(i * 1000003 % 997, "y%d" % i) for i in range(40)])
    con.execute("CREATE TABLE w4(a, b, c, d, PRIMARY KEY(c DESC, a))WITHOUT ROWID")
    many(con, "INSERT INTO w4 VALUES(?,?,?,?)", [(i % 6, "b%d" % i, i % 4, i) for i in range(12)])
    con.execute("CREATE INDEX w1_c ON w1(c)")
    con.execute("CREATE INDEX w1_a ON w1(a)")
    con.execute("CREATE INDEX w2_n ON w2(n, v)")
    con.execute("CREATE INDEX w3_y ON w3(y)")
    con.close()


def make_overflow(path):
    con = fresh(path, 1024)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a TEXT, b BLOB)")
    rnd = random.Random(5)
    rows = []
    for i, n in enumerate([0, 1, 100, 900, 989, 990, 991, 992, 993, 1000, 1020, 1024, 2000, 3000, 5000]):
        rows.append((i + 1, "t%d" % i * (n // 4 + 1), bytes(rnd.randrange(256) for _ in range(n))))
    many(con, "INSERT INTO t VALUES(?,?,?)", rows)
    con.execute("CREATE INDEX t_a ON t(a)")
    con.execute("CREATE INDEX t_ab ON t(a, b)")
    con.close()


def make_freed(path):
    con = fresh(path, 1024)
    con.execute("CREATE TABLE keep(id INTEGER PRIMARY KEY, v)")
    con.execute("CREATE TABLE gone(id INTEGER PRIMARY KEY, v)")
    many(con, "INSERT INTO gone VALUES(?,?)", [(i, "x" * 100) for i in range(120)])
    many(con, "INSERT INTO keep VALUES(?,?)", [(i, "y" * 50) for i in range(150)])
    con.execute("CREATE INDEX gone_v ON gone(v)")
    con.execute("DROP TABLE gone")
    con.execute("DELETE FROM keep WHERE id % 3 <> 0")
    con.close()


def make_wide(path):
    con = fresh(path, 4096)
    cols = ",".join("c%d" % i for i in range(300))
    con.execute("CREATE TABLE wide(%s)" % cols)
    row = [(i if i % 3 else ("s%d" % i if i % 2 else (b"b%d" % i if i % 5 else None))) for i in range(300)]
    con.execute("INSERT INTO wide VALUES(%s)" % ",".join("?" * 300), row)
    con.execute("CREATE TABLE big(id INTEGER PRIMARY KEY, t TEXT, b BLOB)")
    many(con, "INSERT INTO big VALUES(?,?,?)", [
        (2**62 + 5, "x" * 9000, bytes(range(256)) * 20),
        (-2**63, "y" * 5000, b""),
        (2**63 - 1, "", b"\x00" * 70000),
        (2**56, "z" * 70, None),
        (2**56 - 1, "w", None),
        (2**49, "v", None),
        (2**42, "u", None),
        (2**35 - 1, "t", None),
        (-1, "s", None),
        (127, "r", None), (128, "q", None), (16383, "p", None), (16384, "o", None),
    ])
    con.close()


def make_autovac(path, page_size=512, rows=1500, mode="FULL"):
    con = fresh(path, page_size, None, mode)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, s TEXT, b BLOB)")
    rnd = random.Random(3)
    many(con, "INSERT INTO t VALUES(?,?,?)", [(i, "s%d" % i, bytes(rnd.randrange(256) for _ in range(i % 120))) for i in range(rows)])
    con.execute("CREATE INDEX t_s ON t(s)")
    con.execute("DELETE FROM t WHERE id % 4 = 0")
    con.close()


def make_strict(path):
    con = fresh(path, 4096)
    con.execute("CREATE TABLE s1(a INT, b INTEGER, c REAL, d TEXT, e BLOB, f ANY, g INT GENERATED ALWAYS AS (a*2) STORED, h INT AS (a+1)) STRICT")
    many(con, "INSERT INTO s1(a,b,c,d,e,f) VALUES(?,?,?,?,?,?)", [(1, 2, 3.5, "x", b"\x00\x01", 7), (2, 3, 4.0, "y", b"", "any"), (3, None, None, None, None, None)])
    con.execute("CREATE TABLE s2(k INT PRIMARY KEY, v TEXT) WITHOUT ROWID, STRICT")
    many(con, "INSERT INTO s2 VALUES(?,?)", [(i, "v%d" % i) for i in (5, 3, 9)])
    con.execute("CREATE TABLE s3(id INTEGER PRIMARY KEY, a INT, b INT GENERATED ALWAYS AS (a*a) VIRTUAL)")
    many(con, "INSERT INTO s3(a) VALUES(?)", [(2,), (3,)])
    con.execute("CREATE TABLE s4(id INTEGER PRIMARY KEY, a INT, b INT GENERATED ALWAYS AS (a*a) STORED)")
    many(con, "INSERT INTO s4(a) VALUES(?)", [(2,), (3,)])
    con.execute("CREATE VIEW vw AS SELECT a FROM s1")
    con.close()


def make_schema_only(path):
    con = fresh(path, 4096)
    con.execute("PRAGMA user_version=7")
    con.execute("CREATE TABLE e(a, b)")
    con.execute("CREATE INDEX e_a ON e(a)")
    con.close()


def make_wal_checkpointed(path):
    con = fresh(path, 4096, None, None, "WAL")
    con.execute("CREATE TABLE t(a INTEGER PRIMARY KEY, b)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "w%d" % i) for i in range(50)])
    con.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    con.close()
    for suffix in ("-wal", "-shm"):
        if os.path.exists(path + suffix):
            os.remove(path + suffix)


def make_wal_pending(path):
    """A database whose rows are in the -wal file: the files are copied while the connection is open."""
    tmp = path + ".live"
    con = fresh(tmp, 4096, None, None, "WAL")
    con.execute("PRAGMA wal_autocheckpoint=0")
    con.execute("CREATE TABLE t(a INTEGER PRIMARY KEY, b)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "w%d" % i) for i in range(50)])
    import shutil
    shutil.copyfile(tmp, path)
    shutil.copyfile(tmp + "-wal", path + "-wal")
    con.close()
    for suffix in ("", "-wal", "-shm"):
        if os.path.exists(tmp + suffix):
            os.remove(tmp + suffix)


def make_tiny(path):
    """A database of a few 512-byte pages with every kind of page: the seed of the fuzz block and of the damage sweep."""
    con = fresh(path, 512)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a INTEGER, s TEXT, b BLOB)")
    rows = [(i, i * 7 - 20, "s%02d" % (i * 3 % 17), bytes([i]) * (i % 4)) for i in range(1, 41)]
    rows.append((100, 1.5, "x" * 1500, bytes(range(256)) * 3))
    many(con, "INSERT INTO t VALUES(?,?,?,?)", rows)
    con.execute("CREATE INDEX t_s ON t(s)")
    con.execute("CREATE INDEX t_a ON t(a)")
    con.execute("CREATE TABLE w(k TEXT, n INTEGER, PRIMARY KEY(k,n)) WITHOUT ROWID")
    many(con, "INSERT INTO w VALUES(?,?)", [("k%d" % (i % 5), i) for i in range(40)])
    con.close()


def make_small(d):
    os.makedirs(d, exist_ok=True)
    make_tiny(os.path.join(d, "tiny.db"))
    make_basic(os.path.join(d, "basic.db"))
    make_page(os.path.join(d, "p512.db"), 512, 260, 1)
    make_utf16(os.path.join(d, "utf16le.db"), "UTF-16le")
    make_utf16(os.path.join(d, "utf16be.db"), "UTF-16be")
    make_without_rowid(os.path.join(d, "without_rowid.db"))
    make_overflow(os.path.join(d, "overflow.db"))
    make_freed(os.path.join(d, "freed.db"))
    make_wide(os.path.join(d, "wide.db"))
    make_autovac(os.path.join(d, "autovac.db"), 512, 450)
    make_strict(os.path.join(d, "strict.db"))
    make_schema_only(os.path.join(d, "schema_only.db"))
    open(os.path.join(d, "empty.db"), "wb").close()
    make_wal_checkpointed(os.path.join(d, "wal_checkpointed.db"))


def make_deep(path):
    """A tree of many levels: 512-byte pages and keys of about 100 bytes, so that an interior page holds 4 or 5 children."""
    con = fresh(path, 512)
    con.execute("CREATE TABLE d(k TEXT PRIMARY KEY, n INTEGER) WITHOUT ROWID")
    many(con, "INSERT INTO d VALUES(?,?)", [("%05d-" % ((i * 7919) % 100003) + "k" * 90, i) for i in range(5000)])
    con.execute("CREATE TABLE r(id INTEGER PRIMARY KEY, s TEXT)")
    many(con, "INSERT INTO r VALUES(?,?)", [(i * 5, "%05d-" % ((i * 104729) % 100003) + "s" * 95) for i in range(3000)])
    con.execute("CREATE INDEX r_s ON r(s)")
    con.close()


def make_big(d):
    os.makedirs(d, exist_ok=True)
    make_deep(os.path.join(d, "deep512.db"))
    for ps, rows in [(512, 9000), (1024, 3000), (2048, 1500), (4096, 800), (8192, 600), (16384, 500), (32768, 400), (65536, 400)]:
        make_page(os.path.join(d, "page%d.db" % ps), ps, rows, ps)
    make_utf16(os.path.join(d, "utf16le_big.db"), "UTF-16le")
    make_autovac(os.path.join(d, "autovac_big.db"), 512, 4000, "INCREMENTAL")
    make_autovac(os.path.join(d, "autovac_4k.db"), 4096, 4000, "FULL")
    make_wal_checkpointed(os.path.join(d, "wal_checkpointed.db"))
    make_wal_pending(os.path.join(d, "wal_pending.db"))


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "check"
    if cmd == "small":
        make_small(sys.argv[2])
    elif cmd == "big":
        make_big(sys.argv[2])
    elif cmd == "dump":
        sys.stdout.buffer.write(dump_dirs(sys.argv[2:]).encode("utf-8"))
    elif cmd == "check":
        want = (HERE.parent / "expected.txt").read_text(encoding="utf-8").replace("\r\n", "\n")
        got = dump_dirs([str(HERE.parent / "dbs")])
        if got != want:
            a = got.split("\n")
            b = want.split("\n")
            i = next((k for k in range(min(len(a), len(b))) if a[k] != b[k]), min(len(a), len(b)))
            print("expected.txt differs from Python's dump of dbs/ at line %d:\n python: %s\n file:   %s" % (i + 1, a[i] if i < len(a) else "(none)", b[i] if i < len(b) else "(none)"))
            sys.exit(1)
        print("ok: %d lines" % got.count("\n"))
    else:
        sys.exit("usage: golden_sqlite.py small|big|dump|check")


if __name__ == "__main__":
    main()
