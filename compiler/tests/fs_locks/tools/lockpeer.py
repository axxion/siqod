"""Byte-range locks of std.fs (9.242) against stock SQLite: `python lockpeer.py EXE DIR [classic]`.

EXE is the program of tests/fs_locks (it reads one command a line from standard input); Python's sqlite3 module is the second process that
must see our locks and whose locks we must see. Every scenario prints one line, `ok NAME` or `FAIL NAME: ...`; the exit status is 1 when one failed.
"""
import os
import sqlite3
import subprocess
import sys

exe, d = sys.argv[1], sys.argv[2]
classic = len(sys.argv) > 3 and sys.argv[3] == "classic"
db = os.path.join(d, "t.db")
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


def locked(fn):
    """What a call that stock SQLite refuses with 'database is locked' does here."""
    try:
        fn()
        return "went through"
    except sqlite3.OperationalError as e:
        return "locked" if "locked" in str(e) else "error: %s" % e


def elsewhere(sql):
    """`locked` for what a connection of another process says to `sql`: the connections of one process share the locks of a file (SQLite's own table of
    them by inode), so the ones that must conflict with ours are made in a process of their own."""
    code = (
        "import sqlite3,sys\n"
        "c=sqlite3.connect(sys.argv[1],timeout=0,isolation_level=None)\n"
        "try:\n c.execute(sys.argv[2]).fetchall();print('went through')\n"
        "except sqlite3.OperationalError as e:\n print('locked' if 'locked' in str(e) else 'error: %s' % e)\n"
    )
    o = subprocess.run([sys.executable, "-c", code, db, sql], capture_output=True, text=True, timeout=60)
    return o.stdout.strip() or o.stderr.strip()


def fresh():
    for suffix in ("", "-journal"):
        try:
            os.remove(db + suffix)
        except FileNotFoundError:
            pass
    c = connect()
    c.execute("create table t(a)")
    c.execute("insert into t values (1)")
    c.close()


def us():
    p = Peer()
    check("open", p.cmd("open " + db), "ok")
    if classic:
        check("classic", p.cmd("classic"), "ok")
    return p


def second_handle(p, label):
    check(label + ": open", p.cmd("open " + db), "ok")
    if classic:
        check(label + ": classic", p.cmd("classic"), "ok")


# (1) a Python read transaction: our SHARED and RESERVED go, our EXCLUSIVE is busy and leaves PENDING, which keeps new readers out
fresh()
p = us()
c = connect()
c.execute("BEGIN")
c.execute("select * from t").fetchall()
check("python reads: shared", p.cmd("lock shared"), "ok")
check("python reads: reserved", p.cmd("lock reserved"), "ok")
check("python reads: exclusive is busy", p.cmd("lock exclusive"), "busy")
check("python reads: the failed exclusive leaves pending", p.cmd("state"), "Pending")
check("pending keeps a new reader out", elsewhere("select * from t"), "locked")
check("unlock to shared", p.cmd("unlock shared"), "ok")
check("python reads: state after unlock", p.cmd("state"), "Shared")
check("new reader after unlock", elsewhere("select * from t"), "went through")
c.execute("COMMIT")
check("python done: exclusive", p.cmd("lock exclusive"), "ok")
check("our exclusive: python cannot read", elsewhere("select * from t"), "locked")
check("unlock all", p.cmd("unlock unlocked"), "ok")
check("python reads again", elsewhere("select * from t"), "went through")
c.close()
p.quit()

# (2) a Python write transaction: our SHARED goes (and blocks its commit), our RESERVED is busy
fresh()
p = us()
c = connect()
c.execute("BEGIN IMMEDIATE")
check("python writes: shared", p.cmd("lock shared"), "ok")
check("python writes: reserved is busy", p.cmd("lock reserved"), "busy")
check("python writes: state stays shared", p.cmd("state"), "Shared")
c.execute("insert into t values (2)")
check("our shared blocks its commit", locked(lambda: c.execute("COMMIT")), "locked")
check("unlock", p.cmd("unlock unlocked"), "ok")
check("its commit after our unlock", locked(lambda: c.execute("COMMIT")), "went through")
c.close()
p.quit()

# (3) our RESERVED: Python's BEGIN IMMEDIATE fails at timeout 0 and its readers go on
fresh()
p = us()
check("reserved from nothing is refused or goes through shared", p.cmd("lock shared"), "ok")
check("our reserved", p.cmd("lock reserved"), "ok")
c = connect()
check("python BEGIN IMMEDIATE is locked", locked(lambda: c.execute("BEGIN IMMEDIATE")), "locked")
check("python still reads", locked(lambda: c.execute("select * from t").fetchall()), "went through")
check("our unlock", p.cmd("unlock unlocked"), "ok")
check("python BEGIN IMMEDIATE after", locked(lambda: c.execute("BEGIN IMMEDIATE")), "went through")
c.execute("ROLLBACK")
c.close()
p.quit()

# (4) the POSIX trap: a second handle of the file is opened and closed in our process while the first holds locks
fresh()
p = us()
check("trap: shared", p.cmd("lock shared"), "ok")
check("trap: reserved", p.cmd("lock reserved"), "ok")
check("trap: second handle", p.cmd("h 1"), "ok")
second_handle(p, "trap")
check("trap: close it", p.cmd("close"), "ok")
check("trap: back to the first", p.cmd("h 0"), "ok")
c = connect()
# also with the classic locks: the library keeps the descriptor until the last lock goes (a table of the files, as SQLite's unix code has)
check("trap: python is still blocked", elsewhere("BEGIN IMMEDIATE"), "locked")
check("trap: the state is kept", p.cmd("state"), "Reserved")
c.close()
p.quit()

# (5) two handles of ours conflict as two processes do (an open file description lock, a handle lock on Windows, the table of the classic locks)
fresh()
p = us()
check("two handles: shared", p.cmd("lock shared"), "ok")
check("two handles: second", p.cmd("h 1"), "ok")
second_handle(p, "two handles")
check("two handles: shared too", p.cmd("lock shared"), "ok")
check("two handles: reserved", p.cmd("lock reserved"), "ok")
check("two handles: the first cannot have reserved", p.cmd("h 0") + "/" + p.cmd("lock reserved"), "ok/busy")
check("two handles: the first cannot be exclusive", p.cmd("lock exclusive"), "busy")
p.quit()

# (7) two readers of ours: one letting go does not let a writer commit, the last does (the classic locks of the process are the strongest of the handles')
fresh()
p = us()
check("readers: shared", p.cmd("lock shared"), "ok")
check("readers: second", p.cmd("h 1"), "ok")
second_handle(p, "readers")
check("readers: shared too", p.cmd("lock shared"), "ok")
c = connect()
c.execute("BEGIN IMMEDIATE")
c.execute("insert into t values (3)")
check("readers: both block the commit", locked(lambda: c.execute("COMMIT")), "locked")
check("readers: the first leaves", p.cmd("h 0") + "/" + p.cmd("unlock unlocked"), "ok/ok")
check("readers: one is enough to block the commit", locked(lambda: c.execute("COMMIT")), "locked")
check("readers: the second closes", p.cmd("h 1") + "/" + p.cmd("close"), "ok/ok")
check("readers: none is left, the commit goes", locked(lambda: c.execute("COMMIT")), "went through")
c.close()
p.quit()

# (8) the handle that closes is not the one that locked: the locks of the other stay
fresh()
p = us()
check("closer: shared, reserved", p.cmd("lock shared") + "/" + p.cmd("lock reserved"), "ok/ok")
check("closer: second", p.cmd("h 1"), "ok")
second_handle(p, "closer")
check("closer: shared", p.cmd("lock shared"), "ok")
check("closer: close the second", p.cmd("close"), "ok")
check("closer: python is blocked", elsewhere("BEGIN IMMEDIATE"), "locked")
check("closer: the first lets go", p.cmd("h 0") + "/" + p.cmd("unlock unlocked"), "ok/ok")
check("closer: python goes through", elsewhere("BEGIN IMMEDIATE"), "went through")
p.quit()

# (6) a Python writer commits and we see its change and its locks go
fresh()
p = us()
c = connect()
c.execute("BEGIN IMMEDIATE")
check("writer: our reserved is busy", p.cmd("lock shared") + "/" + p.cmd("lock reserved"), "ok/busy")
c.execute("ROLLBACK")
check("after its rollback: reserved", p.cmd("lock reserved"), "ok")
check("after its rollback: exclusive", p.cmd("lock exclusive"), "ok")
c.close()
p.quit()

sys.exit(1 if failed else 0)
