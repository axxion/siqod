"""The SQLite writer of std.sqlite with the file locks of 9.242 against stock SQLite: `python rwpeer.py EXE DIR`.

EXE is the program of src/rwpeer.sq (one command a line on standard input); Python's sqlite3 module is the second process. Every scenario prints `ok NAME` or
`FAIL NAME: ...`; the exit status is 1 when one failed.
"""
import os
import sqlite3
import subprocess
import sys

exe, d = sys.argv[1], sys.argv[2]
db = os.path.join(d, "w.db")
failed = 0


class Peer:
    def __init__(self):
        self.p = subprocess.Popen([exe], stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True, bufsize=1)

    def cmd(self, line):
        self.p.stdin.write(line + "\n")
        self.p.stdin.flush()
        return self.p.stdout.readline().strip()

    def quit(self):
        try:
            self.cmd("quit")
        except Exception:
            pass
        self.p.stdin.close()
        self.p.wait(timeout=20)


def check(name, got, want):
    global failed
    if got == want:
        print("ok", name)
    else:
        failed += 1
        print("FAIL %s: got %r, want %r" % (name, got, want))


def connect():
    return sqlite3.connect(db, timeout=0, isolation_level=None)


def elsewhere(sql):
    """What a connection of another process (the connections of one process share their locks) says to `sql`."""
    code = (
        "import sqlite3,sys\n"
        "c=sqlite3.connect(sys.argv[1],timeout=0,isolation_level=None)\n"
        "try:\n r=c.execute(sys.argv[2]).fetchall();print('went through',len(r))\n"
        "except sqlite3.OperationalError as e:\n print('locked' if 'locked' in str(e) else 'error: %s' % e)\n"
    )
    o = subprocess.run([sys.executable, "-c", code, db, sql], capture_output=True, text=True, timeout=60)
    return o.stdout.strip() or o.stderr.strip()


def fresh(p):
    for suffix in ("", "-journal"):
        try:
            os.remove(db + suffix)
        except FileNotFoundError:
            pass
    check("create", p.cmd("create " + db), "ok")


p = Peer()
fresh(p)
check("begin", p.cmd("begin"), "ok")
check("insert", p.cmd("insert one"), "ok")
check("python cannot take the write lock while we hold it", elsewhere("BEGIN IMMEDIATE"), "locked")
check("python reads the old state meanwhile", elsewhere("select count(*) from t"), "went through 1")
check("commit", p.cmd("commit"), "ok")
check("python reads what we committed", elsewhere("select * from t"), "went through 1")
check("python's integrity check", elsewhere("pragma integrity_check"), "went through 1")

# a Python write transaction is the only writer: our begin is Busy, and goes through once it is over
c = connect()
c.execute("BEGIN IMMEDIATE")
check("python writes: our begin is busy", p.cmd("begin"), "busy")
check("python writes: our read is fine", p.cmd("count"), "count 1")
c.execute("insert into t(a) values ('py')")
c.execute("COMMIT")
check("python committed: our begin", p.cmd("begin"), "ok")
check("python committed: we see its row", p.cmd("count"), "count 2")
check("rollback", p.cmd("rollback"), "ok")
c.close()

# a Python reader in a transaction keeps our commit from going through, with nothing written; it goes through when the reader ends
r = connect()
r.execute("BEGIN")
r.execute("select * from t").fetchall()
check("reader: begin", p.cmd("begin"), "ok")
check("reader: insert", p.cmd("insert two"), "ok")
check("reader: commit is busy", p.cmd("commit"), "busy")
check("reader: a new reader of another process is kept out by the pending lock", elsewhere("select * from t"), "locked")
check("reader: the file is as it was", r.execute("select count(*) from t").fetchall(), [(2,)])
r.execute("COMMIT")
check("reader is gone: commit", p.cmd("commit"), "ok")
check("we see our row", p.cmd("count"), "count 3")
check("python sees it too", elsewhere("select count(*) from t"), "went through 1")
r.close()

# a call that ends its own transaction (here: its commit is busy) lets go of its locks
r = connect()
r.execute("BEGIN")
r.execute("select * from t").fetchall()
check("bare insert with a reader in: busy", p.cmd("insert bare"), "busy")
check("it let go of the reserved lock", elsewhere("BEGIN IMMEDIATE"), "went through 0")
check("and of the pending lock", elsewhere("select count(*) from t"), "went through 1")
r.execute("COMMIT")
r.close()

# a Python writer that holds the exclusive lock keeps our reads out
w = connect()
w.execute("BEGIN EXCLUSIVE")
check("python exclusive: our read is busy", p.cmd("count"), "busy")
check("python exclusive: our begin is busy", p.cmd("begin"), "busy")
w.execute("ROLLBACK")
check("python gone: our read", p.cmd("count"), "count 3")
w.close()

# Python's own check of the file we wrote, and a second writer of ours in its own process shares the file
check("close", p.cmd("close"), "ok")
check("reopen", p.cmd("open " + db), "ok")
q = Peer()
check("a second writer opens", q.cmd("open " + db), "ok")
check("first begins", p.cmd("begin"), "ok")
check("second cannot begin", q.cmd("begin"), "busy")
check("first insert and commit", p.cmd("insert three") + "/" + p.cmd("commit"), "ok/ok")
check("second begins now", q.cmd("begin"), "ok")
check("second sees the third row", q.cmd("count"), "count 4")
check("second rolls back", q.cmd("rollback"), "ok")
q.quit()
check("python's integrity check at the end", elsewhere("pragma integrity_check"), "went through 1")
p.quit()
sys.exit(1 if failed else 0)
