import os, sys, random
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def crc(body):
    h = 0
    for b in body.encode("utf-8"):
        h = (h * 31 + b) % 65521
    return "%04x" % h


def rec(op, k, v=""):
    body = "%s\t%s\t%s" % (op, k, v)
    return (body + "\t" + crc(body) + "\n").encode("utf-8")


class Model:
    """What the file and the output must be, computed from the rules of the task."""

    def __init__(self, data=b""):
        self.db = {}
        self.data = b""
        pos = 0
        while True:
            nl = data.find(b"\n", pos)
            if nl < 0:
                break
            try:
                f = data[pos:nl].decode("utf-8").split("\t")
            except UnicodeDecodeError:
                break
            if len(f) != 4 or f[0] not in "SD" or f[0] == "" or not f[1] or crc("\t".join(f[:3])) != f[3] or len(f[0]) != 1:
                break
            if f[0] == "S":
                self.db[f[1]] = f[2]
            else:
                self.db.pop(f[1], None)
            pos = nl + 1
        self.data = data[:pos]

    def run(self, lines):
        out = []
        for ln in lines:
            if not ln:
                continue
            p = ln.split(" ")
            c, k = p[0], (p[1] if len(p) > 1 else "")
            if c == "SET" and k:
                v = " ".join(p[2:])
                self.data += rec("S", k, v)
                self.db[k] = v
                out.append("OK")
            elif c == "GET" and k and len(p) == 2:
                out.append(self.db.get(k, "(nil)"))
            elif c == "DEL" and k and len(p) == 2:
                if k in self.db:
                    self.data += rec("D", k)
                    del self.db[k]
                    out.append("1")
                else:
                    out.append("0")
            elif c == "COMPACT" and len(p) == 1:
                self.data = b"".join(rec("S", k, self.db[k]) for k in sorted(self.db))
                out.append("compacted %d" % len(self.db))
            elif c == "DUMP" and len(p) == 1:
                out += ["%s=%s" % (k, self.db[k]) for k in sorted(self.db)]
                out.append("(%d keys)" % len(self.db))
            else:
                out.append("ERR bad command")
        return "\n".join(out)


def session(w, lines, eol="\n", data=None, model=None, expect_out=None):
    """Runs one program execution on w's data file and checks output and the file bytes."""
    path = w.p("data.kv")
    if data is not None:
        with open(path, "wb") as f:
            f.write(data)
    before = open(path, "rb").read() if os.path.exists(path) else b""
    m = model or Model(before)
    exp = m.run(lines)
    script = w.file("script.txt", eol.join(lines) + eol)
    out = run_ok([path, script])
    check_eq(out, expect_out if expect_out is not None else exp, "output")
    after = open(path, "rb").read() if os.path.exists(path) else b""
    check(after == m.data, "data file bytes differ:\nexpected %r\nactual   %r" % (m.data[-300:], after[-300:]))
    return m


@test("hand-checked file bytes")
def t1():
    with Workdir() as w:
        session(w, ["SET a 1", "SET b hello world", "GET a", "DEL a", "DEL a", "GET a", "DUMP"],
                expect_out="OK\nOK\n1\n1\n0\n(nil)\nb=hello world\n(1 keys)")
        data = open(w.p("data.kv"), "rb").read()
        lines = data.decode().split("\n")
        check(len(lines) == 4 and lines[-1] == "", "expected 3 records, got %r" % data)
        check(lines[0].startswith("S\ta\t1\t") and lines[2].startswith("D\ta\t\t"), "records %r" % lines)
        h = 0
        for b in b"S\ta\t1":
            h = (h * 31 + b) % 65521
        check(lines[0].endswith("\t%04x" % h), "checksum of the first record: want %04x in %r" % (h, lines[0]))


@test("reopen: the store survives between runs")
def t2():
    with Workdir() as w:
        session(w, ["SET k1 v1", "SET k2 v2", "SET k1 v3"])
        session(w, ["GET k1", "GET k2", "DEL k2", "SET k3 x"])
        session(w, ["DUMP", "GET k2", "GET k3"])


@test("compaction")
def t3():
    with Workdir() as w:
        session(w, ["SET b 2", "SET a 1", "SET b 3", "SET c 9", "DEL c", "COMPACT", "DUMP"])
        data = open(w.p("data.kv"), "rb").read()
        check(data.count(b"\n") == 2, "after COMPACT the file must hold 2 records: %r" % data)
        session(w, ["SET d 4", "COMPACT", "COMPACT", "GET b"])
        session(w, ["DEL a", "COMPACT", "DUMP"])
        session(w, ["DEL b", "DEL d", "COMPACT", "DUMP"])
        check(open(w.p("data.kv"), "rb").read() == b"", "empty store compacts to an empty file")


@test("a truncated last record is dropped, whatever the cut")
def t4():
    base = b"".join([rec("S", "alpha", "café über"), rec("S", "beta", "2"), rec("D", "alpha"), rec("S", "gamma", "three")])
    for cut in [len(base) - 1, len(base) - 16, len(base) - 20]:
        with Workdir() as w:
            session(w, ["DUMP", "SET omega z", "DUMP"], data=base[:cut])
    with Workdir() as w:
        cut = base.index("é".encode()) + 1
        session(w, ["DUMP", "SET omega z"], data=base[:cut])


@test("the file is cut at once, even if the script writes nothing")
def t5():
    base = rec("S", "a", "1") + rec("S", "b", "2")
    with Workdir() as w:
        session(w, ["GET a", "GET b"], data=base + b"S\tc\t3\t00")
        check(open(w.p("data.kv"), "rb").read() == base, "garbage tail not removed")
    with Workdir() as w:
        session(w, ["GET a"], data=base + b"S\tc\t3")
        check(open(w.p("data.kv"), "rb").read() == base, "tail without newline not removed")


@test("a bad checksum or malformed record in the middle ends the replay")
def t6():
    r = [rec("S", "a", "1"), rec("S", "b", "2"), rec("S", "c", "3"), rec("S", "d", "4")]
    bad_crc = r[1][:-5] + b"0000\n" if not r[1].endswith(b"0000\n") else r[1][:-5] + b"ffff\n"
    cases = [
        b"".join([r[0], bad_crc, r[2], r[3]]),
        b"".join([r[0], b"S\tb\t2\n", r[2]]),
        b"".join([r[0], b"X\tb\t2\t0000\n", r[2]]),
        b"".join([r[0], b"S\t\t2\t0000\n", r[2]]),
        b"".join([r[0], b"S\tb\t2\t" + crc("S\tb\t2").upper().encode() + b"\n", r[2]]) if crc("S\tb\t2") != crc("S\tb\t2").upper() else b"".join([r[0], b"S\tb\t2\tzzzz\n", r[2]]),
        b"".join([r[0], b"\n", r[2]]),
        b"garbage with no newline at all",
    ]
    for data in cases:
        with Workdir() as w:
            session(w, ["DUMP", "SET e 5", "DUMP"], data=data)


@test("values: empty, spaces, unicode; keys with odd characters")
def t7():
    with Workdir() as w:
        session(w, ["SET empty", "GET empty", "SET sp  two  spaces ", "GET sp", "SET uni naïve 日本語 \U0001f600", "GET uni",
                    "SET key-with.punct_1 x=y", "GET key-with.punct_1", "DUMP"])
        session(w, ["DUMP"])


@test("bad commands print ERR and change nothing")
def t8():
    with Workdir() as w:
        session(w, ["set a 1", "SET", "GET", "DEL", "GET a b", "DEL a b", "COMPACT now", "DUMP x", "FOO bar", "SET  a 1", " SET a 1", "SET a 1", "GET a"])


@test("missing file: no file is created by reads")
def t9():
    with Workdir() as w:
        session(w, ["GET a", "DEL a", "DUMP", "COMPACT"] if False else ["GET a", "DEL a", "DUMP"])
        check(not w.exists("data.kv"), "the data file must not be created before the first record")
        session(w, ["SET a 1"])
        check(w.exists("data.kv"), "no data file after SET")


@test("CRLF script")
def t10():
    with Workdir() as w:
        session(w, ["SET a 1", "SET b two words", "GET b", "DUMP"], eol="\r\n")


@test("generated operations over several runs")
def t11():
    rnd = random.Random(61)
    keys = ["k%d" % i for i in range(12)]
    with Workdir() as w:
        for run_no in range(3):
            lines = []
            for _ in range(60):
                r = rnd.random()
                k = rnd.choice(keys)
                if r < 0.45:
                    lines.append("SET %s %s" % (k, rnd.choice(["x", "y z", "v%d" % rnd.randint(0, 99), "café", ""]) ))
                elif r < 0.65:
                    lines.append("GET " + k)
                elif r < 0.8:
                    lines.append("DEL " + k)
                elif r < 0.85:
                    lines.append("COMPACT")
                elif r < 0.9:
                    lines.append("DUMP")
                else:
                    lines.append(rnd.choice(["BOGUS", "GET", "SET"]))
            session(w, lines)


main("e04-kv-file")
