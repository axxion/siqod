import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def go(text, workers):
    with Workdir() as w:
        p = w.file("jobs.txt", text)
        t = time.time()
        out = run_ok([p, workers])
        return out, time.time() - t


_base = []


def base():
    if not _base:
        _base.append(go("", 1)[1])
    return _base[0]


def timed(text, workers, lo, hi):
    """Runs up to 3 times; returns the output, the least wall time and the least time beyond the
    start-up time of the program (measured on an empty job file). A too fast program is caught by
    the first, a serial one by the second."""
    raw = adj = None
    for _ in range(3):
        out, t = go(text, workers)
        raw = t if raw is None else min(raw, t)
        a = t - base()
        adj = a if adj is None else min(adj, a)
        if raw > lo and adj < hi:
            break
    return out, raw, adj


@test("levels and order")
def t1():
    text = "\n".join([
        "pack 1 compile,docs",
        "compile 1 parse,lex",
        "lex 1 -",
        "parse 1 lex",
        "docs 1 -",
        "test 1 compile",
    ]) + "\n"
    out, _ = go(text, 3)
    check_eq(out, "docs level=0\nlex level=0\nparse level=1\ncompile level=2\npack level=3\ntest level=3\njobs=6 levels=4")


@test("empty file, blank lines, duplicate ids")
def t2():
    out, _ = go("", 2)
    check_eq(out, "jobs=0 levels=0")
    out, _ = go("\na 1 -\n\na 99 b\nb 1 a\n", 2)
    check_eq(out, "a level=0\nb level=1\njobs=2 levels=2")


@test("unknown dependency")
def t3():
    out, _ = go("a 1 -\nb 1 a,zzz\n", 2)
    check_eq(out, "error: unknown dependency zzz for job b")


@test("cycles are detected")
def t4():
    out, _ = go("a 1 -\nb 1 a,d\nc 1 b\nd 1 c\ne 1 d\n", 2)
    check_eq(out, "error: cycle: b c d e")
    out, _ = go("x 1 x\ny 1 -\n", 2)
    check_eq(out, "error: cycle: x")


@test("independent jobs run concurrently (fan-out under one root)")
def t5():
    lines = ["root 100 -"] + ["j%d 300 root" % i for i in range(8)]
    out, raw, adj = timed("\n".join(lines) + "\n", 8, 0.4, 1.7)
    check_eq(out, "root level=0\n" + "\n".join("j%d level=1" % i for i in range(8)) + "\njobs=9 levels=2")
    check(adj < 1.7, "8 jobs of 300 ms after a 100 ms root took %.2f s beyond start-up; the serial sum is 2.5 s, the critical path 0.4 s" % adj)
    check(raw > 0.4, "finished in %.2f s: faster than the critical path of 0.4 s (dependencies not waited for?)" % raw)


@test("a job waits for all its dependencies")
def t6():
    text = "a 300 -\nb 300 a\nc 300 b\nside 50 -\n"
    out, raw, adj = timed(text, 4, 0.9, 2.0)
    check(raw > 0.9, "a chain of three 300 ms jobs finished in %.2f s (needs at least 0.9 s)" % raw)
    check(adj < 2.0, "a chain of three 300 ms jobs took %.2f s beyond start-up" % adj)
    check_eq(out, "a level=0\nside level=0\nb level=1\nc level=2\njobs=4 levels=3")


@test("no more jobs at a time than workers")
def t7():
    text = "".join("j%d 300 -\n" % i for i in range(8))
    out, raw, adj = timed(text, 2, 1.2, 3.2)
    check(raw > 1.2, "8 jobs of 300 ms on 2 workers finished in %.2f s (needs at least 1.2 s)" % raw)
    check(adj < 3.2, "too slow: %.2f s beyond start-up" % adj)


@test("diamond with several workers")
def t8():
    text = "top 200 -\nleft 300 top\nright 300 top\nbottom 100 left,right\n"
    out, raw, adj = timed(text, 4, 0.6, 2.2)
    check_eq(out, "top level=0\nleft level=1\nright level=1\nbottom level=2\njobs=4 levels=3")
    check(raw > 0.6, "diamond took %.2f s; the critical path is 0.6 s" % raw)
    check(adj < 2.2, "diamond took %.2f s beyond start-up" % adj)


main("d04-dag-scheduler")
