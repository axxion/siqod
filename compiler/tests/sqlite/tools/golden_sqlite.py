#!/usr/bin/env python3
"""The oracle for std.sqlite (6.6f): Python's sqlite3 makes the test databases and reads them back.

  golden_sqlite.py small DIR       writes the small databases (the ones committed in ../dbs)
  golden_sqlite.py big DIR         writes the big ones (made at test time: every page size, deep trees, long overflow chains, UTF-16, auto-vacuum, WAL)
  golden_sqlite.py huge FILE MIB   writes one database of about MIB MiB (9.234 acceptance, 300; made locally, never committed)
  golden_sqlite.py dump DIR [...]  prints the dump of every *.db in the directories (sorted by name), the format tests/sqlite/src/main.sq prints
  golden_sqlite.py check           dumps ../dbs and compares it with ../expected.txt
  golden_sqlite.py check DIR       opens every *.db of DIR (a copy: a hot journal is rolled back on the copy, DIR is not touched), runs integrity_check and
                                   quick_check, prints one '# name ...' line per database and then Python's dump of it (what dump.sq prints); exit 1 when a check fails
  golden_sqlite.py touch DIR       lets SQLite insert, delete and update in the table t of every *.db of DIR (files the Siqod writer made) and prints integrity_check
  golden_sqlite.py idxtouch DIR    lets SQLite delete, insert and update in the table t of every *.db of DIR (files the index writer made: indexes, UNIQUE, WITHOUT ROWID) and prints integrity_check
  golden_sqlite.py constraints     the experiment of 9.238: a NOT NULL, a UNIQUE, a CHECK, a STRICT type, a foreign key and an affinity broken behind SQLite's back, and which of its checks report each
  golden_sqlite.py mutate          makes 20 structural faults on copies of one good database and prints which of them integrity_check reports
  golden_sqlite.py fixtures DIR    writes the journal and WAL fixtures (hot journal, PERSIST leftover, torn WALs, freelist-heavy, fragmented) and the expected files
  golden_sqlite.py rollback DIR OUT  copies every *.db of DIR with its -journal and -wal to OUT, lets Python recover each copy, and leaves only the .db files
  golden_sqlite.py replay PLAN DB  runs a plan (one SQL statement per line, BEGIN and COMMIT lines, '--' comments) on a fresh database DB and prints the dump after each commit

The dump is one line per fact, values as N (NULL), I<n>, R<the 16 hex digits of the double>, T"<text, bytes outside printable ASCII
and \\ " | as \\xNN>", B<hex>. Tables are read with NOT INDEXED, indexes with INDEXED BY: what Python prints is what SQLite itself reads.
Python 3 with sqlite3 only; nothing is downloaded.
"""
import os
import random
import re
import struct
import sys
import pathlib

try:
    import sqlite3
except ImportError:
    sys.exit("golden_sqlite.py needs a Python 3 whose standard library has the sqlite3 module (it is the oracle); none was found")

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
    if journal_state(path) == "journal":
        out.append("ERR HotJournal")
        return out
    wal = path + "-wal"
    if os.path.exists(wal) and wal_has_commit(open(wal, "rb").read()):
        # what SQLite itself makes of the two files: a copy of them (without -shm) is recovered and checkpointed
        import tempfile

        with tempfile.TemporaryDirectory(dir=os.environ.get("SIQOD_TEST_TMP") or None, ignore_cleanup_errors=True) as tmp:
            dst = os.path.join(tmp, "merged.db")
            copy_set(path, dst)
            con = sqlite3.connect(dst, isolation_level=None)
            busy = con.execute("PRAGMA wal_checkpoint(TRUNCATE)").fetchone()[0]
            con.close()
            assert busy == 0
            return dump(dst, name)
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


def make_page(path, page_size, rows, seed, extra=False):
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
    if extra:
        for base, mk in ((xt, blob_for_table_payload), (xi, text_for_index_payload)):
            for p in (base + (page_size - 4), base + (page_size - 4) + 1, base + 2 * (page_size - 4) - 1):
                n = mk(p)
                if mk is blob_for_table_payload:
                    data.append((30000000 + p, 5, "s", rnd.randbytes(n)))
                else:
                    data.append((40000000 + p, 5, "i" * n, b""))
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
        make_page(os.path.join(d, "page%d.db" % ps), ps, rows, ps, True)
    make_utf16(os.path.join(d, "utf16le_big.db"), "UTF-16le")
    make_autovac(os.path.join(d, "autovac_big.db"), 512, 4000, "INCREMENTAL")
    make_autovac(os.path.join(d, "autovac_4k.db"), 4096, 4000, "FULL")
    make_wal_checkpointed(os.path.join(d, "wal_checkpointed.db"))
    make_wal_pending(os.path.join(d, "wal_pending.db"))


def huge_row(i):
    """The row `i` of the big file: the key is a function of the id, so a reader can check a row without a second copy of the data."""
    return (i, (i * 2654435761) % 1000003, "row%d-" % i + "x" * (150 + i % 100), bytes([(i + j) & 255 for j in range(16)]))


def make_huge(path, mib):
    """A database of about `mib` MiB (page size 4096): the table t(id INTEGER PRIMARY KEY, k, s, b) and the index t_k on k. For the 9.234 acceptance, made
    locally and never committed: `golden_sqlite.py huge FILE 300`."""
    if os.path.exists(path):
        os.remove(path)
    con = sqlite3.connect(path)
    con.execute("PRAGMA page_size=4096")
    con.execute("PRAGMA journal_mode=OFF")
    con.execute("PRAGMA synchronous=OFF")
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, k INTEGER, s TEXT, b BLOB)")
    con.execute("CREATE INDEX t_k ON t(k)")
    n = 0
    target = mib * 1024 * 1024
    while True:
        con.executemany("INSERT INTO t VALUES(?,?,?,?)", (huge_row(i) for i in range(n, n + 50000)))
        n += 50000
        con.commit()
        if os.path.getsize(path) >= target:
            break
    con.execute("ANALYZE")
    con.commit()
    con.close()
    return n


# ------------------------------------------------------------------------------------------------ the log (WAL) header and frames
def wal_checksum(data, big, s0=0, s1=0):
    """The checksum of the WAL format (file format section 4.3): pairs of 32-bit words, a running pair (s0, s1)."""
    fmt = ">%dI" if big else "<%dI"
    words = struct.unpack(fmt % (len(data) // 4), data)
    for i in range(0, len(words), 2):
        s0 = (s0 + words[i] + s1) & 0xFFFFFFFF
        s1 = (s1 + words[i + 1] + s0) & 0xFFFFFFFF
    return s0, s1


def wal_scan(data):
    """(frames that are valid in a row, index (1 based) of the last commit frame or 0). A bad or short header is (0, 0)."""
    if len(data) < 32:
        return 0, 0
    magic, version, ps, _seq, salt1, salt2, c1, c2 = struct.unpack(">8I", data[:32])
    if magic not in (0x377F0682, 0x377F0683) or version != 3007000:
        return 0, 0
    if ps < 512 or ps > 65536 or ps & (ps - 1):
        return 0, 0
    big = magic & 1 == 1
    s0, s1 = wal_checksum(data[:24], big)
    if (s0, s1) != (c1, c2):
        return 0, 0
    valid = 0
    commit = 0
    pos = 32
    while pos + 24 + ps <= len(data):
        pgno, size, f1, f2, k1, k2 = struct.unpack(">6I", data[pos : pos + 24])
        if pgno == 0 or (f1, f2) != (salt1, salt2):
            break
        t0, t1 = wal_checksum(data[pos : pos + 8], big, s0, s1)
        t0, t1 = wal_checksum(data[pos + 24 : pos + 24 + ps], big, t0, t1)
        if (t0, t1) != (k1, k2):
            break
        s0, s1 = t0, t1
        valid += 1
        if size != 0:
            commit = valid
        pos += 24 + ps
    return valid, commit


def wal_has_commit(data):
    """Whether a -wal file holds at least one committed transaction: otherwise the main file alone is the database."""
    return wal_scan(data)[1] > 0


# ------------------------------------------------------------------------------------------------ the logs a reader merges
def wal_reseal(data, big=None):
    """The same log with the header and every frame checksummed again (after a change to it); `big` sets the byte order of the checksums."""
    out = bytearray(data)
    if big is not None:
        out[:4] = struct.pack(">I", 0x377F0683 if big else 0x377F0682)
    big = out[3] & 1 == 1
    ps = struct.unpack(">I", out[8:12])[0]
    s = wal_checksum(bytes(out[:24]), big)
    out[24:32] = struct.pack(">2I", *s)
    pos = 32
    while pos + 24 + ps <= len(out):
        s = wal_checksum(bytes(out[pos : pos + 8]), big, *s)
        s = wal_checksum(bytes(out[pos + 24 : pos + 24 + ps]), big, *s)
        out[pos + 16 : pos + 24] = struct.pack(">2I", *s)
        pos += 24 + ps
    return bytes(out)


def wal_live(path, page_size, setup, steps, before=()):
    """A database in WAL mode after `setup` (checkpointed) and the transactions `steps`; the two files are copied while the connection is open."""
    tmp = path + ".live"
    con = fresh(tmp, page_size, None, None, "WAL")
    con.execute("PRAGMA wal_autocheckpoint=0")
    for sql in setup:
        con.execute(sql)
    con.execute("PRAGMA wal_checkpoint(TRUNCATE)")
    for sql in before:
        con.execute(sql)
    for sql in steps:
        con.execute(sql)
    import shutil

    shutil.copyfile(tmp, path)
    shutil.copyfile(tmp + "-wal", path + "-wal")
    con.close()
    for suffix in ("", "-wal", "-shm"):
        if os.path.exists(tmp + suffix):
            os.remove(tmp + suffix)


def _rows(first, last, size):
    return "WITH RECURSIVE c(i) AS (SELECT %d UNION ALL SELECT i+1 FROM c WHERE i<%d) INSERT INTO t SELECT i, printf('%%0%dd', i) FROM c" % (first, last, size)


def wal_cases(d):
    """Databases with a log, in d; hostile ones in d/bad; in d/cuts one small log with several commits, to be cut at every byte."""
    os.makedirs(os.path.join(d, "bad"), exist_ok=True)
    os.makedirs(os.path.join(d, "cuts"), exist_ok=True)
    j = lambda n: os.path.join(d, n)
    setup = ["CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT)", _rows(1, 120, 20), "CREATE INDEX tb ON t(b)"]
    steps = [
        _rows(121, 260, 30),
        "UPDATE t SET b='changed '||a WHERE a%7=0",
        "DELETE FROM t WHERE a BETWEEN 40 AND 90",
        "CREATE TABLE u(x, y)",
        "INSERT INTO u VALUES(1, zeroblob(3000)), (2, 'second')",
        "UPDATE t SET b='again' WHERE a%11=0",
    ]
    for ps in (512, 4096, 65536):
        wal_live(j("many%d.db" % ps), ps, setup, steps)
    wal_live(j("shrunk.db"), 512, setup + [_rows(121, 600, 40)], ["DELETE FROM t WHERE a>20", "VACUUM"])
    wal_live(j("grown_from_nothing.db"), 4096, [], setup + steps)
    wal_live(j("uncommitted.db"), 512, setup, ["PRAGMA cache_size=1", "UPDATE t SET b='kept' WHERE a=1", "BEGIN", _rows(1000, 1400, 60), "UPDATE t SET b='lost'"])
    # a log that started again after a checkpoint: the frames of the older generation are still behind the new ones
    wal_live(j("restarted.db"), 512, setup, ["UPDATE t SET b='new generation' WHERE a=5"], before=[_rows(121, 400, 30), "PRAGMA wal_checkpoint(RESTART)"])
    wal = open(j("many512.db-wal"), "rb").read()
    base = open(j("many512.db"), "rb").read()
    open(j("bigendian.db"), "wb").write(base)
    open(j("bigendian.db-wal"), "wb").write(wal_reseal(wal, big=True))
    open(j("nothing.db"), "wb").write(b"")
    open(j("nothing.db-wal"), "wb").write(wal)
    ps = 512
    frames = (len(wal) - 32) // (24 + ps)
    last = max(i for i in range(frames) if struct.unpack(">I", wal[36 + i * (24 + ps) : 40 + i * (24 + ps)])[0])
    huge = bytearray(wal)
    huge[36 + last * (24 + ps) : 40 + last * (24 + ps)] = struct.pack(">I", 0xFFFFFFF0)
    open(j("bad/huge.db"), "wb").write(base)
    open(j("bad/huge.db-wal"), "wb").write(wal_reseal(bytes(huge)))
    other = bytearray(base)
    other[16:18] = struct.pack(">H", 4096)
    open(j("bad/pagesize.db"), "wb").write(bytes(other))
    open(j("bad/pagesize.db-wal"), "wb").write(wal)
    open(j("bad/short.db"), "wb").write(open(j("restarted.db"), "rb").read()[:ps])
    open(j("bad/short.db-wal"), "wb").write(open(j("restarted.db-wal"), "rb").read())
    wal_live(j("cuts/c.db"), 512, ["CREATE TABLE t(a INTEGER PRIMARY KEY, b TEXT)", _rows(1, 30, 40)], [
        "UPDATE t SET b='one' WHERE a=3",
        _rows(31, 45, 40),
        "DELETE FROM t WHERE a<10",
        "UPDATE t SET b='four' WHERE a>40",
    ])
    # the log cut after each of its commits, for Python's reading of every state
    wal = open(j("cuts/c.db-wal"), "rb").read()
    k = 0
    for i in range((len(wal) - 32) // 536):
        end = 32 + (i + 1) * 536
        if struct.unpack(">I", wal[end - 532 : end - 528])[0]:
            k += 1
            open(j("cuts/c%d.db" % k), "wb").write(open(j("cuts/c.db"), "rb").read())
            open(j("cuts/c%d.db-wal" % k), "wb").write(wal[:end])
    assert k >= 4


# ------------------------------------------------------------------------------------------------ check
def copy_set(src, dst):
    """The database src with its -journal and -wal (not -shm) copied to dst."""
    import shutil

    for suffix in ("", "-journal", "-wal"):
        if os.path.exists(src + suffix):
            shutil.copyfile(src + suffix, dst + suffix)


def journal_state(path):
    """none, leftover (a journal of 512 bytes or less, or with a zero header) or journal (the magic is there)."""
    j = path + "-journal"
    if not os.path.exists(j):
        return "none"
    data = open(j, "rb").read(8)
    if os.path.getsize(j) <= 512 or data != bytes.fromhex("d9d505f920a163d7"):
        return "leftover"
    return "journal"


def check_set(path, name):
    """(note line, dump lines, ok) for a database copy at path: integrity_check, quick_check, then the dump."""
    jstate = journal_state(path)
    wal = path + "-wal"
    walsize = os.path.getsize(wal) if os.path.exists(wal) else 0
    notes = "journal=%s wal=%d" % (jstate, walsize)
    try:
        con = sqlite3.connect(path, isolation_level=None)
        integrity = [r[0] for r in con.execute("PRAGMA integrity_check").fetchall()]
        quick = [r[0] for r in con.execute("PRAGMA quick_check").fetchall()]
        con.close()
    except sqlite3.DatabaseError as e:
        return "# %s: error=%s %s" % (name, str(e).replace("\n", " "), notes), [], False
    ok = integrity == ["ok"] and quick == ["ok"]
    line = "# %s: integrity_check=%s quick_check=%s %s" % (
        name,
        "ok" if integrity == ["ok"] else "|".join(integrity[:5]),
        "ok" if quick == ["ok"] else "|".join(quick[:5]),
        notes,
    )
    return line, dump(path, name), ok


def check_dir(d):
    import tempfile

    out = []
    allok = True
    with tempfile.TemporaryDirectory(dir=os.environ.get('SIQOD_TEST_TMP') or None, ignore_cleanup_errors=True) as tmp:
        for f in sorted(os.listdir(d)):
            if not f.endswith(".db"):
                continue
            dst = os.path.join(tmp, f)
            copy_set(os.path.join(d, f), dst)
            if os.path.getsize(dst) == 0:
                out.append("# %s: empty file (not a database yet)" % f)
                out += dump(dst, f)
                continue
            line, lines, ok = check_set(dst, f)
            allok = allok and ok
            out.append(line)
            out += lines
    return "\n".join(out) + "\n", allok


def rollback_dir(d, out):
    """Python's recovery of every database of d: the files that remain, as .db files in out."""
    import shutil
    import tempfile

    os.makedirs(out, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=os.environ.get('SIQOD_TEST_TMP') or None, ignore_cleanup_errors=True) as tmp:
        for f in sorted(os.listdir(d)):
            if not f.endswith(".db"):
                continue
            dst = os.path.join(tmp, f)
            copy_set(os.path.join(d, f), dst)
            con = sqlite3.connect(dst, isolation_level=None)
            try:
                con.execute("PRAGMA schema_version").fetchall()
            except sqlite3.DatabaseError:
                pass  # a damaged database: the journal was rolled back before the header was read
            con.close()
            shutil.copyfile(dst, os.path.join(out, f))


# ------------------------------------------------------------------------------------------------ the mutants
class Img:
    """A database file as bytes with the little a mutant needs to find pages and cells."""

    def __init__(self, data):
        self.d = bytearray(data)
        raw = struct.unpack(">H", self.d[16:18])[0]
        self.ps = 65536 if raw == 1 else raw
        self.pages = len(self.d) // self.ps

    def hdr(self, pno):
        return (pno - 1) * self.ps + (100 if pno == 1 else 0)

    def u16(self, at):
        return struct.unpack(">H", self.d[at : at + 2])[0]

    def u32(self, at):
        return struct.unpack(">I", self.d[at : at + 4])[0]

    def put16(self, at, v):
        self.d[at : at + 2] = struct.pack(">H", v)

    def put32(self, at, v):
        self.d[at : at + 4] = struct.pack(">I", v)

    def kind(self, pno):
        return self.d[self.hdr(pno)]

    def ncells(self, pno):
        return self.u16(self.hdr(pno) + 3)

    def ptr_at(self, pno, i):
        h = self.hdr(pno)
        hs = 12 if self.d[h] in (2, 5) else 8
        return h + hs + 2 * i

    def cell_at(self, pno, i):
        """The absolute offset of cell i of the page."""
        return (pno - 1) * self.ps + self.u16(self.ptr_at(pno, i))

    def children(self, pno):
        """Child page numbers of an interior page, the right-most last."""
        out = [self.u32(self.cell_at(pno, i)) for i in range(self.ncells(pno))]
        out.append(self.u32(self.hdr(pno) + 8))
        return out

    def varint(self, at):
        v = 0
        for k in range(9):
            b = self.d[at + k]
            if k == 8:
                return (v << 8) | b, 9
            v = (v << 7) | (b & 0x7F)
            if b < 0x80:
                return v, k + 1
        raise AssertionError

    def walk(self, root):
        """(page, kind) of every page of the tree, parents first."""
        out = []
        todo = [root]
        while todo:
            p = todo.pop(0)
            k = self.kind(p)
            out.append((p, k))
            if k in (2, 5):
                todo += self.children(p)
        return out


def make_mutation_base(path):
    con = fresh(path, 512)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a INTEGER NOT NULL, s TEXT)")
    rows = [(i, i * 3, "s%04d" % (i * 7919 % 10007)) for i in range(1, 301)]
    rows[149] = (150, 450, "x" * 3000)
    rows[1] = (2, 0, rows[1][2])  # a = 0 is serial type 8 (no body): the mutant turns it into NULL (type 0) and nothing else moves
    many(con, "INSERT INTO t VALUES(?,?,?)", rows)
    con.execute("CREATE INDEX t_s ON t(s)")
    con.execute("CREATE TABLE u(k INTEGER PRIMARY KEY, v TEXT, n INTEGER)")
    many(con, "INSERT INTO u VALUES(?,?,?)", [(i, "text-%d" % i, 1000 + i) for i in range(1, 30)])
    con.execute("BEGIN")
    con.execute("DELETE FROM t WHERE id BETWEEN 200 AND 280")
    con.execute("COMMIT")
    con.close()


def _first_leaf(img, root, kind):
    for p, k in img.walk(root):
        if k == kind and img.ncells(p) >= 2:
            return p
    raise AssertionError("no leaf")


def mut_freelist_count(img, roots):
    img.put32(36, img.u32(36) + 1)


def mut_trunk_outside(img, roots):
    img.put32(32, img.pages + 5)


def mut_trunk_leaf_count(img, roots):
    t = img.u32(32)
    img.put32((t - 1) * img.ps + 4, img.ps // 4)


def mut_cell_pointer_outside(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    img.put16(img.ptr_at(p, 0), img.ps + 20)


def mut_overflow_cut(img, roots):
    x = img.ps - 35
    for p, k in img.walk(roots["t"]):
        if k != 13:
            continue
        for i in range(img.ncells(p)):
            c = img.cell_at(p, i)
            n, a = img.varint(c)
            _rid, b = img.varint(c + a)
            if n > x:
                u = img.ps
                m = ((u - 12) * 32 // 255) - 23
                kk = m + ((n - m) % (u - 4))
                local = kk if kk <= x else m
                img.put32(c + a + b + local, 0)
                return
    raise AssertionError("no overflow cell")


def mut_child_out_of_range(img, roots):
    for p, k in img.walk(roots["t"]):
        if k == 5:
            img.put32(img.cell_at(p, 0), img.pages + 10)
            return


def mut_root_missing_from_schema(img, roots):
    pass  # made with SQL (writable_schema), see mutants()


def mut_index_entry_without_row(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    c = img.cell_at(p, 0)
    n, a = img.varint(c)
    rid, _b = img.varint(c + a)
    assert rid < 128
    img.d[c + a] = 0


def mut_header_size(img, roots):
    img.put32(28, img.pages - 1)


def mut_not_null_holds_null(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    c = img.cell_at(p, 1)
    n, a = img.varint(c)
    _rid, b = img.varint(c + a)
    rec = c + a + b
    # record header: size (1 byte), id (NULL, 0), a (serial type 8: the integer 0), s (text)
    assert img.d[rec] <= 8 and img.d[rec + 1] == 0 and img.d[rec + 2] == 8
    img.d[rec + 2] = 0


def mut_bit_flip_text(img, roots):
    # the table u has no index: the text of v is not compared with anything
    p = _first_leaf(img, roots["u"], 13)
    c = img.cell_at(p, 1)
    n, a = img.varint(c)
    _rid, b = img.varint(c + a)
    rec = c + a + b
    img.d[rec + img.d[rec]] ^= 0x01


def mut_bit_flip_integer(img, roots):
    p = _first_leaf(img, roots["u"], 13)
    c = img.cell_at(p, 1)
    n, a = img.varint(c)
    _rid, b = img.varint(c + a)
    img.d[c + a + b + n - 1] ^= 0x04  # the last byte of the record is the low byte of the integer n


def mut_content_area(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    img.put16(img.hdr(p) + 5, 3)


def mut_freeblock_outside(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    img.put16(img.hdr(p) + 1, img.ps + 50)


def mut_cell_count(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    img.put16(img.hdr(p) + 3, img.ncells(p) + 300)


def _swap_first_two_cells(img, p):
    a, b = img.ptr_at(p, 0), img.ptr_at(p, 1)
    x, y = img.u16(a), img.u16(b)
    img.put16(a, y)
    img.put16(b, x)


def mut_index_order(img, roots):
    _swap_first_two_cells(img, _first_leaf(img, roots["t_s"], 10))


def mut_table_order(img, roots):
    _swap_first_two_cells(img, _first_leaf(img, roots["t"], 13))


def mut_page_type(img, roots):
    p = _first_leaf(img, roots["t"], 13)
    img.d[img.hdr(p)] = 7


def mut_duplicate_child(img, roots):
    for p, k in img.walk(roots["t"]):
        if k == 5 and img.ncells(p) >= 2:
            img.put32(img.cell_at(p, 1), img.u32(img.cell_at(p, 0)))
            return


def mut_freelist_page_in_tree(img, roots):
    t = img.u32(32)
    base = (t - 1) * img.ps
    assert img.u32(base + 4) >= 1
    img.put32(base + 8, roots["u"])


MUTANTS = [
    ("freelist_count_off_by_one", mut_freelist_count),
    ("freelist_trunk_outside_file", mut_trunk_outside),
    ("freelist_trunk_leaf_count_too_big", mut_trunk_leaf_count),
    ("cell_pointer_outside_page", mut_cell_pointer_outside),
    ("overflow_chain_cut_short", mut_overflow_cut),
    ("child_page_out_of_range", mut_child_out_of_range),
    ("root_page_missing_from_schema", mut_root_missing_from_schema),
    ("index_entry_without_row", mut_index_entry_without_row),
    ("header_size_disagrees_with_file", mut_header_size),
    ("not_null_column_holds_null", mut_not_null_holds_null),
    ("bit_flip_in_text_value", mut_bit_flip_text),
    ("bit_flip_in_integer_value", mut_bit_flip_integer),
    ("cell_content_area_start_wrong", mut_content_area),
    ("freeblock_outside_page", mut_freeblock_outside),
    ("cell_count_too_big", mut_cell_count),
    ("index_entries_out_of_order", mut_index_order),
    ("table_rowids_out_of_order", mut_table_order),
    ("invalid_page_type", mut_page_type),
    ("duplicate_child_reference", mut_duplicate_child),
    ("freelist_page_also_in_a_tree", mut_freelist_page_in_tree),
]


def mutants(verbose=False):
    """Makes each fault on a copy of one good database; the lines say which ones integrity_check reports."""
    import tempfile

    out = []
    with tempfile.TemporaryDirectory(dir=os.environ.get('SIQOD_TEST_TMP') or None, ignore_cleanup_errors=True) as tmp:
        base = os.path.join(tmp, "base.db")
        make_mutation_base(base)
        con = sqlite3.connect(base)
        roots = dict(con.execute("SELECT name, rootpage FROM sqlite_schema WHERE rootpage > 0").fetchall())
        assert con.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
        assert con.execute("PRAGMA freelist_count").fetchall()[0][0] >= 2
        con.close()
        good = open(base, "rb").read()
        reported = []
        for name, fn in MUTANTS:
            path = os.path.join(tmp, name + ".db")
            if name == "root_page_missing_from_schema":
                open(path, "wb").write(good)
                con = sqlite3.connect(path, isolation_level=None)
                con.execute("PRAGMA writable_schema=ON")
                con.execute("DELETE FROM sqlite_schema WHERE name='u'")
                con.close()
            else:
                img = Img(good)
                fn(img, roots)
                if bytes(img.d) == good:
                    sys.exit("mutant %s changed nothing" % name)
                open(path, "wb").write(bytes(img.d))
            con = sqlite3.connect(path, isolation_level=None)
            try:
                res = [r[0] for r in con.execute("PRAGMA integrity_check").fetchall()]
                bad = res != ["ok"]
                msg = res[0] if bad else ""
            except sqlite3.DatabaseError as e:
                bad = True
                msg = "error: " + str(e)
            finally:
                con.close()
            if bad:
                reported.append(name)
            out.append("MUT %s %s%s" % (name, "reported" if bad else "NOT-REPORTED", (" | " + msg) if (bad and verbose) else ""))
    out.append("reported %d of %d" % (len(reported), len(MUTANTS)))
    out.append("not reported: " + (",".join(n for n, _ in MUTANTS if n not in reported) or "none"))
    return "\n".join(out) + "\n"


# ------------------------------------------------------------------------------------------------ the fixtures of the journal and the log
def _rm(path):
    for suffix in ("", "-journal", "-wal", "-shm"):
        if os.path.exists(path + suffix):
            os.remove(path + suffix)


def make_hot_journal(path, pre=None, page_size=1024):
    """The database and its -journal as they are on disk in the middle of a write transaction (cache_size=5 forces the pages out first).
    `pre` is the database as it was before the transaction: a correct rollback gives these bytes."""
    import shutil

    tmp = path + ".live"
    _rm(tmp)
    con = fresh(tmp, page_size)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "row-%d-" % i + "p" * 40) for i in range(1, 401)])
    con.execute("CREATE INDEX t_v ON t(v)")
    con.execute("PRAGMA cache_size=5")
    if pre:
        shutil.copyfile(tmp, pre)
    con.execute("BEGIN")
    con.execute("UPDATE t SET v = 'changed-' || id || '-' || v")
    con.execute("INSERT INTO t VALUES(1000,'new')")
    shutil.copyfile(tmp, path)
    shutil.copyfile(tmp + "-journal", path + "-journal")
    con.execute("ROLLBACK")
    con.close()
    _rm(tmp)
    assert os.path.getsize(path + "-journal") > 512


def make_persist_leftover(path):
    """A database whose last transaction used journal_mode=PERSIST: the -journal stays, its header zeroed."""
    _rm(path)
    con = fresh(path, 1024, None, None, "PERSIST")
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "r%d" % i) for i in range(1, 100)])
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "s%d" % i) for i in range(100, 200)])
    con.close()
    assert os.path.getsize(path + "-journal") > 512
    assert open(path + "-journal", "rb").read(8) == bytes(8)


def make_wal_pair(path):
    """The db and wal files copied while a WAL connection with two transactions (A, then B) is open and nothing is checkpointed."""
    import shutil

    tmp = path + ".live"
    _rm(tmp)
    con = fresh(tmp, 1024, None, None, "WAL")
    con.execute("PRAGMA wal_autocheckpoint=0")
    con.execute("CREATE TABLE t(a INTEGER PRIMARY KEY, b)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "A%d" % i) for i in range(30)])
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "B%d" % i) for i in range(30, 60)])
    shutil.copyfile(tmp, path)
    shutil.copyfile(tmp + "-wal", path + "-wal")
    con.close()
    _rm(tmp)
    return open(path + "-wal", "rb").read()


def make_wal_variants(d):
    import shutil

    full = os.path.join(d, "wal_full.db")
    wal = make_wal_pair(full)
    ps = 1024
    valid, commit = wal_scan(wal)
    assert commit == valid and valid > 3, (valid, commit)

    def put(name, data):
        base = os.path.join(d, name)
        shutil.copyfile(full, base)
        open(base + "-wal", "wb").write(data)

    put("wal_header_only.db", wal[:32])
    put("wal_one_frame.db", wal[: 32 + 24 + ps])  # no commit frame (the first transaction has several frames)
    put("wal_last_frame_cut.db", wal[: len(wal) - 100])
    flipped = bytearray(wal)
    flipped[32 + (24 + ps) + 24 + 5] ^= 0xFF  # one byte in the page of frame 2
    put("wal_flipped_frame2.db", bytes(flipped))
    # stale salts: a checkpoint with RESTART, then one more commit; the old frames behind the new ones carry the old salts
    tmp = os.path.join(d, "stale.live")
    _rm(tmp)
    con = fresh(tmp, ps, None, None, "WAL")
    con.execute("PRAGMA wal_autocheckpoint=0")
    con.execute("CREATE TABLE t(a INTEGER PRIMARY KEY, b)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "A%d" % i) for i in range(60)])
    con.execute("PRAGMA wal_checkpoint(RESTART)")
    many(con, "INSERT INTO t VALUES(?,?)", [(100, "after-restart")])
    base = os.path.join(d, "wal_stale_salts.db")
    shutil.copyfile(tmp, base)
    shutil.copyfile(tmp + "-wal", base + "-wal")
    con.close()
    _rm(tmp)


def make_freelist_heavy(path):
    con = fresh(path, 512)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "v" * 200) for i in range(1, 400)])
    con.execute("DELETE FROM t WHERE id % 5 != 0")
    con.execute("DELETE FROM t WHERE id > 300")
    con.close()


def make_fragmented(path):
    """Pages with free blocks and fragmented bytes: rows of unequal size deleted and replaced in place."""
    con = fresh(path, 1024)
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, v TEXT)")
    many(con, "INSERT INTO t VALUES(?,?)", [(i, "x" * (1 + (i * 37) % 90)) for i in range(1, 200)])
    for i in range(1, 200, 3):
        con.execute("DELETE FROM t WHERE id=?", (i,))
    for i in range(1, 200, 6):
        con.execute("INSERT INTO t VALUES(?,?)", (i, "y" * (1 + (i * 11) % 30)))
    for i in range(2, 200, 9):
        con.execute("UPDATE t SET v=? WHERE id=?", ("z" * (1 + (i * 5) % 70), i))
    con.close()


def make_fixtures(d):
    os.makedirs(d, exist_ok=True)
    make_hot_journal(os.path.join(d, "hot_journal.db"), os.path.join(d, "hot_journal_pre.db"))
    make_persist_leftover(os.path.join(d, "persist_leftover.db"))
    make_wal_variants(d)
    make_freelist_heavy(os.path.join(d, "freelist_heavy.db"))
    make_fragmented(os.path.join(d, "fragmented.db"))
    for f in os.listdir(d):
        if ".live" in f:
            os.remove(os.path.join(d, f))


# ------------------------------------------------------------------------------------------------ replay
def replay(plan, path):
    """Runs a plan on a fresh database: one statement per line; BEGIN and COMMIT lines group them; a dump after every commit
    (a statement outside a transaction is a commit of its own; a first line `-- page_size N` sets the page size)."""
    _rm(path)
    con = sqlite3.connect(path, isolation_level=None)
    con.execute("PRAGMA synchronous=OFF")
    out = []
    n = 0
    in_tx = False
    for line in open(plan, encoding="utf-8").read().split("\n"):
        line = line.strip()
        if line.startswith("-- page_size "):
            con.execute("PRAGMA page_size=%d" % int(line.split()[2]))
        if not line or line.startswith("--"):
            continue
        word = line.split()[0].upper().rstrip(";")
        con.execute(line)
        if word == "BEGIN":
            in_tx = True
            continue
        if word in ("COMMIT", "END", "ROLLBACK"):
            in_tx = False
            if word == "ROLLBACK":
                continue
        elif in_tx:
            continue
        n += 1
        out.append("== commit %d" % n)
        out += dump(path, os.path.basename(path))[1:]
    con.close()
    return "\n".join(out) + "\n"


def touch_dir(d):
    """For the writer tests (9.236): SQLite itself writes into every *.db of DIR that has the table t(id, a, b) (200 inserts of several sizes, a delete of every third row, an update, a
    vacuum of the free list with an insert of big rows), then runs `integrity_check`. A file that the Siqod writer made must take SQLite's own writes. Returns the text and whether all passed."""
    out = []
    ok = True
    for name in sorted(os.listdir(d)):
        if not name.endswith(".db"):
            continue
        path = os.path.join(d, name)
        con = sqlite3.connect(path)
        try:
            n0 = con.execute("SELECT count(*) FROM t").fetchone()[0]
            rows = [("py%d-" % i + "z" * ((i * 37) % 700), i) for i in range(200)]
            con.executemany("INSERT INTO t(a, b) VALUES(?, ?)", rows)
            con.execute("DELETE FROM t WHERE id % 3 = 0")
            con.execute("UPDATE t SET b = b + 1 WHERE id % 5 = 1")
            con.executemany("INSERT INTO t(a, b) VALUES(?, ?)", [("big" + "q" * 9000, i) for i in range(5)])
            con.commit()
            n1 = con.execute("SELECT count(*) FROM t").fetchone()[0]
            res = con.execute("PRAGMA integrity_check").fetchall()
            good = res == [("ok",)]
            ok = ok and good
            out.append("# %s: before=%d after=%d integrity_check=%s" % (name, n0, n1, "ok" if good else res))
        finally:
            con.close()
    return "\n".join(out) + "\n", ok


def idxtouch_dir(d):
    """For the index writer (9.238): SQLite itself changes the table t of every *.db of DIR (a table with indexes and constraints, with or without a rowid, made by the Siqod writer): a
    delete of every third row, up to 60 rows made of the values of other rows (INSERT OR IGNORE: a key that is there is skipped), up to 40 updates that take a value of another row
    (UPDATE OR IGNORE), then `integrity_check`. The file the writer is given next (`idxcamp resume`) has pages that SQLite laid out. Returns the text and whether all passed."""
    out = []
    ok = True
    rnd = random.Random(7)
    for name in sorted(os.listdir(d)):
        if not name.endswith(".db"):
            continue
        path = os.path.join(d, name)
        con = sqlite3.connect(path)
        try:
            sql = con.execute("SELECT sql FROM sqlite_schema WHERE name = 't'").fetchone()[0]
            wr = "WITHOUT ROWID" in sql.upper()
            cols = [r[1] for r in con.execute("PRAGMA table_info(t)").fetchall()]
            alias = [r[1] for r in con.execute("PRAGMA table_info(t)").fetchall() if r[5] == 1 and r[2].upper() == "INTEGER" and not wr]
            pk = [r[1] for r in sorted(con.execute("PRAGMA table_info(t)").fetchall(), key=lambda r: r[5]) if r[5] > 0]
            sel = "SELECT %s FROM t" % ", ".join(q(c) for c in cols)
            rows = con.execute(sel if wr else "SELECT rowid, %s FROM t" % ", ".join(q(c) for c in cols)).fetchall()
            n0 = len(rows)
            where = (" AND ".join("%s = ?" % q(c) for c in pk)) if wr else "rowid = ?"
            for i, r in enumerate(rows):
                if i % 3 == 0:
                    key = [r[cols.index(c)] for c in pk] if wr else [r[0]]
                    con.execute("DELETE FROM t WHERE " + where, key)
            vals = [r if wr else r[1:] for r in rows]
            if vals:
                for k in range(60):
                    new = [rnd.choice(vals)[j] for j in range(len(cols))]
                    for a in alias:
                        new[cols.index(a)] = None
                    con.execute("INSERT OR IGNORE INTO t(%s) VALUES (%s)" % (", ".join(q(c) for c in cols), ", ".join("?" for _ in cols)), new)
                live = con.execute(sel if wr else "SELECT rowid, %s FROM t" % ", ".join(q(c) for c in cols)).fetchall()
                for k in range(40):
                    if not live:
                        break
                    r = rnd.choice(live)
                    j = rnd.randrange(len(cols))
                    if cols[j] in alias or cols[j] in pk and wr:
                        continue
                    key = [r[cols.index(c)] for c in pk] if wr else [r[0]]
                    v = rnd.choice(vals)[j]
                    con.execute("UPDATE OR IGNORE t SET %s = ? WHERE %s" % (q(cols[j]), where), [v] + key)
            con.commit()
            n1 = con.execute("SELECT count(*) FROM t").fetchone()[0]
            res = con.execute("PRAGMA integrity_check").fetchall()
            good = res == [("ok",)]
            ok = ok and good
            out.append("# %s: before=%d after=%d integrity_check=%s" % (name, n0, n1, "ok" if good else res))
        finally:
            con.close()
    return "\n".join(out) + "\n", ok


def constraints():
    """The experiment of 9.238: which broken rule does SQLite's own check report? Each case is a table (or index) made without the rule, a row that breaks it put in, then the rule
    written into `sqlite_schema` behind SQLite's back (`writable_schema`); `integrity_check`, `quick_check` and `foreign_key_check` then say what they find. What they do not report the
    writer must keep by itself (or refuse the table): the oracle cannot see it. One line per case."""
    import tempfile
    cases = [
        ("notnull", ["CREATE TABLE t(a INT, b)"], ["INSERT INTO t VALUES(NULL, 1)"], "UPDATE sqlite_schema SET sql='CREATE TABLE t(a INT NOT NULL, b)' WHERE name='t'"),
        ("unique", ["CREATE TABLE t(a INT, b)", "CREATE INDEX i ON t(a)"], ["INSERT INTO t VALUES(1, 1)", "INSERT INTO t VALUES(1, 2)"], "UPDATE sqlite_schema SET sql='CREATE UNIQUE INDEX i ON t(a)' WHERE name='i'"),
        ("check", ["CREATE TABLE t(a INT, b)"], ["INSERT INTO t VALUES(-5, 1)"], "UPDATE sqlite_schema SET sql='CREATE TABLE t(a INT CHECK(a>0), b)' WHERE name='t'"),
        ("strict", ["CREATE TABLE t(a INT, b ANY)"], ["INSERT INTO t VALUES('abc', 1)"], "UPDATE sqlite_schema SET sql='CREATE TABLE t(a INT, b ANY) STRICT' WHERE name='t'"),
        ("foreign key", ["CREATE TABLE p(x INTEGER PRIMARY KEY)", "CREATE TABLE t(a INT, b)"], ["INSERT INTO t VALUES(7, 1)"], "UPDATE sqlite_schema SET sql='CREATE TABLE t(a INT REFERENCES p(x), b)' WHERE name='t'"),
        ("affinity", ["CREATE TABLE t(a, b)", "CREATE INDEX i ON t(a)"], ["INSERT INTO t VALUES('5', 1)", "INSERT INTO t VALUES(5, 2)"], "UPDATE sqlite_schema SET sql='CREATE TABLE t(a INTEGER, b)' WHERE name='t'"),
    ]
    out = []
    with tempfile.TemporaryDirectory(dir=os.environ.get('SIQOD_TEST_TMP') or None, ignore_cleanup_errors=True) as d:
        for name, create, rows, tweak in cases:
            path = os.path.join(d, name.replace(" ", "_") + ".db")
            con = sqlite3.connect(path, isolation_level=None)
            for c in create + rows:
                con.execute(c)
            con.execute("PRAGMA writable_schema = ON")
            con.execute(tweak)
            con.execute("PRAGMA writable_schema = OFF")
            con.close()
            con = sqlite3.connect(path)
            res = []
            for pragma in ("integrity_check", "quick_check", "foreign_key_check"):
                got = [r for r in con.execute("PRAGMA " + pragma).fetchall() if r != ("ok",)]
                res.append("reports" if got else "silent")
            con.close()
            out.append("%s: integrity_check %s, quick_check %s, foreign_key_check %s" % (name, res[0], res[1], res[2]))
    return "\n".join(out) + "\n"


def space(path, n, keep):
    """For 9.237: the same rows and deletes as `src/space.sq` (page size 4096; row i has the text "r<i>-" and (i*37)%100 times "x"; a row stays when the hash says so, KEEP percent of them;
    deleted in ascending order, in transactions of 1,000) made by SQLite, and the line `space.sq` prints, so that the pages left behind by the two can be compared."""
    if os.path.exists(path):
        os.remove(path)
    con = sqlite3.connect(path)
    con.execute("PRAGMA page_size=4096")
    con.execute("PRAGMA journal_mode=DELETE")
    con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a, b)")
    for lo in range(1, n + 1, 1000):
        con.executemany("INSERT INTO t VALUES(?,?,?)", [(i, "r%d-" % i + "x" * ((i * 37) % 100), i) for i in range(lo, min(lo + 1000, n + 1))])
        con.commit()
    full = con.execute("PRAGMA page_count").fetchone()[0]
    left = 0
    for lo in range(1, n + 1, 1000):
        gone = []
        for i in range(lo, min(lo + 1000, n + 1)):
            if (((i * 2654435761) & 4294967295) >> 16) % 100 < keep:
                left += 1
            else:
                gone.append((i,))
        con.executemany("DELETE FROM t WHERE id=?", gone)
        con.commit()
    pages = con.execute("PRAGMA page_count").fetchone()[0]
    free = con.execute("PRAGMA freelist_count").fetchone()[0]
    ok = con.execute("PRAGMA integrity_check").fetchall() == [("ok",)]
    con.close()
    return "rows %d pages %d free %d in_use %d bytes %d before_delete_pages %d%s" % (left, pages, free, pages - free, os.path.getsize(path), full, "" if ok else " INTEGRITY_CHECK_FAILED")


def main():
    cmd = sys.argv[1] if len(sys.argv) > 1 else "check"
    if cmd == "space":
        print(space(sys.argv[2], int(sys.argv[3]), int(sys.argv[4])))
        return
    if cmd == "small":
        make_small(sys.argv[2])
    elif cmd == "big":
        make_big(sys.argv[2])
    elif cmd == "huge":
        print("rows: %d" % make_huge(sys.argv[2], int(sys.argv[3]) if len(sys.argv) > 3 else 300))
    elif cmd == "dump":
        sys.stdout.buffer.write(dump_dirs(sys.argv[2:]).encode("utf-8"))
    elif cmd == "check" and len(sys.argv) > 2:
        text, ok = check_dir(sys.argv[2])
        sys.stdout.buffer.write(text.encode("utf-8"))
        sys.exit(0 if ok else 1)
    elif cmd == "touch":
        text, ok = touch_dir(sys.argv[2])
        sys.stdout.buffer.write(text.encode("utf-8"))
        sys.exit(0 if ok else 1)
    elif cmd == "constraints":
        sys.stdout.buffer.write(constraints().encode("utf-8"))
    elif cmd == "idxtouch":
        text, ok = idxtouch_dir(sys.argv[2])
        sys.stdout.buffer.write(text.encode("utf-8"))
        sys.exit(0 if ok else 1)
    elif cmd == "mutate":
        sys.stdout.buffer.write(mutants("-v" in sys.argv).encode("utf-8"))
    elif cmd == "fixtures":
        make_fixtures(sys.argv[2])
    elif cmd == "walcases":
        wal_cases(sys.argv[2])
    elif cmd == "rollback":
        rollback_dir(sys.argv[2], sys.argv[3])
    elif cmd == "replay":
        sys.stdout.buffer.write(replay(sys.argv[2], sys.argv[3]).encode("utf-8"))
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
        sys.exit("usage: golden_sqlite.py small|big|huge FILE MIB|dump|check [DIR]|mutate|fixtures DIR|rollback DIR OUT|replay PLAN DB")


if __name__ == "__main__":
    main()
