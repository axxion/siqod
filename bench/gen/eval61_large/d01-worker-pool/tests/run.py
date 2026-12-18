import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def collatz(n):
    s = 0
    while n != 1:
        n = n // 2 if n % 2 == 0 else 3 * n + 1
        s += 1
    return s


def expect(jobs):
    out = []
    for i, kind, arg in sorted(jobs):
        if kind == "sleep":
            r = "slept %d" % arg
        elif kind == "collatz":
            r = str(collatz(arg))
        elif kind == "sumsq":
            r = str(sum(k * k for k in range(1, arg + 1)))
        else:
            r = "error: unknown kind " + kind
        out.append("%d %s" % (i, r))
    return "\n".join(out)


def go(jobs, workers, order=None):
    lines = ["%d %s %d" % j if isinstance(j[1], str) and isinstance(j[2], int) else "%d %s %s" % j for j in (order or jobs)]
    with Workdir() as w:
        p = w.file("jobs.txt", "\n".join(lines) + ("\n" if lines else ""))
        t = time.time()
        out = run_ok([p, workers])
        return out, time.time() - t


@test("mixed jobs, output sorted by numeric id")
def t1():
    jobs = [(10, "sumsq", 10), (2, "collatz", 27), (1, "sleep", 20), (33, "collatz", 1), (7, "sumsq", 1000)]
    out, _ = go(jobs, 3)
    check_eq(out, expect(jobs))


@test("bigger computations")
def t2():
    jobs = [(1, "collatz", 837799), (2, "sumsq", 100000), (3, "collatz", 97), (4, "sumsq", 0)]
    out, _ = go(jobs, 2)
    check_eq(out, expect(jobs))


@test("order of completion does not matter")
def t3():
    jobs = [(1, "sleep", 400), (2, "sleep", 10), (3, "collatz", 27), (4, "sleep", 200)]
    out, _ = go(jobs, 4)
    check_eq(out, expect(jobs))


@test("one worker and more workers than jobs")
def t4():
    jobs = [(3, "sleep", 5), (1, "collatz", 6), (2, "sumsq", 3)]
    check_eq(go(jobs, 1)[0], expect(jobs))
    check_eq(go(jobs, 50)[0], expect(jobs))


@test("jobs run concurrently: 4 workers are much faster than 1")
def t5():
    jobs = [(i, "sleep", 200) for i in range(1, 9)]
    best = None
    for _ in range(3):
        _, t1 = go(jobs, 1)
        out, t4 = go(jobs, 4)
        check_eq(out, expect(jobs))
        best = (t4, t1) if best is None or t4 / t1 < best[0] / best[1] else best
        if best[0] < 0.7 * best[1]:
            break
    t4, t1 = best
    check(t4 < 0.7 * t1, "4 workers took %.2f s, 1 worker %.2f s (serial work is 1.6 s); expected under 70%%" % (t4, t1))


@test("the pool is bounded by the worker count")
def t6():
    jobs = [(i, "sleep", 200) for i in range(1, 9)]
    out, t2 = go(jobs, 2)
    check_eq(out, expect(jobs))
    check(t2 >= 0.75, "8 jobs of 200 ms on 2 workers cannot take less than 0.8 s: took %.2f s (more than 2 at a time?)" % t2)


@test("empty file and unknown job kind")
def t7():
    out, _ = go([], 2)
    check_eq(out, "")
    jobs = [(2, "frobnicate", 5), (1, "sumsq", 4)]
    out, _ = go(jobs, 2)
    check_eq(out, "1 30\n2 error: unknown kind frobnicate")


main("d01-worker-pool")
