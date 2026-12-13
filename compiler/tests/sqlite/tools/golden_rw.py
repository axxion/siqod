#!/usr/bin/env python3
"""The oracle of the writer API (9.240), for `src/rwcamp.sq` and `src/rwcrash.sq`. Python's `sqlite3` reads the files the writer made:

  golden_rw.py check DIR   every *.db of DIR: `integrity_check` and `quick_check` are ok, and the pairs of the table `kv` (read with ORDER BY k, which is memcmp order for blobs) and the rows of the table
                           `t` give the line `NAME kv N HASH t N HASH` that `rwcamp dump DIR` prints for the reader of std.sqlite (the two must agree line by line). Exit status 1 when a file fails.
  golden_rw.py touch DIR   SQLite itself changes every *.db of DIR (deletes every third pair of `kv`, replaces and adds pairs of every length up to a few pages, changes and deletes rows of `t`,
                           also in a transaction that it rolls back) and `integrity_check` must stay ok: the writer is then given the files again (`rwcamp resume`).
  golden_rw.py make DIR    makes files of SQLite's own in DIR (a `kv` table made by SQLite with 500 pairs of every length, at page sizes 512 to 65536) for `Kv` to read and write: `rwcamp resume` takes them.
"""
import os
import random
import sqlite3
import sys

MASK = (1 << 40) - 1


def fold(h, text):
    for c in text.encode("utf-8"):
        h = (h * 31 + c + 1) & MASK
    return h


def line(path):
    con = sqlite3.connect(path)
    try:
        res = con.execute("PRAGMA integrity_check").fetchall()
        quick = con.execute("PRAGMA quick_check").fetchall()
        good = res == [("ok",)] and quick == [("ok",)]
        kvn = 0
        h = 0
        for k, v in con.execute("SELECT k, v FROM kv ORDER BY k"):
            if isinstance(v, str):
                v = v.encode("utf-8")
            h = fold(h, "%s:%s" % (bytes(k).hex(), bytes(v).hex()))
            kvn += 1
        tn = 0
        th = 0
        have_t = con.execute("SELECT count(*) FROM sqlite_schema WHERE name = 't'").fetchone()[0]
        if have_t:
            for i, a, b in con.execute("SELECT id, a, b FROM t ORDER BY id"):
                th = fold(th, "%d:%s:%d" % (i, a, b))
                tn += 1
        return good, res, "%s kv %d %d t %d %d" % (os.path.basename(path), kvn, h, tn, th)
    finally:
        con.close()


def files(d):
    return [os.path.join(d, n) for n in sorted(os.listdir(d)) if n.endswith(".db")]


def check(d):
    ok = True
    for path in files(d):
        good, res, text = line(path)
        if not good:
            ok = False
            print("# %s: %r" % (os.path.basename(path), res))
        print(text)
    return ok


def blob(rnd, n):
    return bytes(rnd.randrange(256) for _ in range(n))


def touch(d):
    rnd = random.Random(11)
    ok = True
    for path in files(d):
        con = sqlite3.connect(path)
        try:
            rows = con.execute("SELECT k, v FROM kv ORDER BY k").fetchall()
            for i, (k, v) in enumerate(rows):
                if i % 3 == 0:
                    con.execute("DELETE FROM kv WHERE k = ?", (k,))
            for _ in range(60):
                n = rnd.choice([0, 1, 3, 12, 40, 300, 1500, 5000])
                if rows and rnd.randrange(3) == 0:
                    k = bytes(rnd.choice(rows)[0])
                else:
                    k = blob(rnd, rnd.choice([0, 1, 2, 5, 9, 40, 700]))
                con.execute("INSERT OR REPLACE INTO kv(k, v) VALUES (?, ?)", (k, blob(rnd, n)))
            con.commit()
            # a transaction that SQLite rolls back leaves nothing
            con.execute("BEGIN")
            con.execute("DELETE FROM kv")
            con.rollback()
            if con.execute("SELECT count(*) FROM sqlite_schema WHERE name = 't'").fetchone()[0]:
                ids = [r[0] for r in con.execute("SELECT id FROM t ORDER BY id")]
                for i in ids:
                    x = rnd.randrange(4)
                    if x == 0:
                        con.execute("DELETE FROM t WHERE id = ?", (i,))
                    elif x == 1:
                        con.execute("UPDATE t SET a = ?, b = ? WHERE id = ?", ("s%d" % rnd.randrange(1000), rnd.randrange(6), i))
                for _ in range(20):
                    con.execute("INSERT INTO t(a, b) VALUES (?, ?)", ("n%d" % rnd.randrange(1000), rnd.randrange(6)))
            con.commit()
            res = con.execute("PRAGMA integrity_check").fetchall()
            good = res == [("ok",)]
            ok = ok and good
            n = con.execute("SELECT count(*) FROM kv").fetchone()[0]
            print("# %s: kv %d integrity_check=%s" % (os.path.basename(path), n, "ok" if good else res))
        finally:
            con.close()
    return ok


def make(d):
    rnd = random.Random(5)
    for ps in (512, 1024, 4096, 65536):
        path = os.path.join(d, "sqlite-%d.db" % ps)
        if os.path.exists(path):
            os.remove(path)
        con = sqlite3.connect(path)
        con.execute("PRAGMA page_size = %d" % ps)
        con.execute("CREATE TABLE kv(k BLOB PRIMARY KEY, v BLOB) WITHOUT ROWID")
        con.execute("CREATE TABLE t(id INTEGER PRIMARY KEY, a TEXT, b INT)")
        con.execute("CREATE INDEX t_b ON t(b)")
        for _ in range(500):
            n = rnd.choice([0, 1, 3, 12, 40, 300, 1500])
            con.execute("INSERT OR REPLACE INTO kv(k, v) VALUES (?, ?)", (blob(rnd, rnd.choice([0, 1, 2, 5, 9, 40, 700])), blob(rnd, n)))
        for _ in range(100):
            con.execute("INSERT INTO t(a, b) VALUES (?, ?)", ("m%d" % rnd.randrange(1000), rnd.randrange(6)))
        con.commit()
        con.close()
    return True


def main():
    if len(sys.argv) != 3 or sys.argv[1] not in ("check", "touch", "make"):
        print(__doc__)
        return 2
    ok = {"check": check, "touch": touch, "make": make}[sys.argv[1]](sys.argv[2])
    return 0 if ok else 1


if __name__ == "__main__":
    sys.exit(main())
