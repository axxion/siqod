import os, sys, time
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def go(text, workers):
    with Workdir() as w:
        p = w.file("jobs.txt", text)
        t0 = time.time()
        out = run_ok([p, workers])
        return out, time.time() - t0


@test("every kind of job, one worker")
def t_kinds():
    out, _ = go(
        """1 sum 10
2 fib 10
3 upper hello  big world
4 fail disk full
5 nope x
6 sum x
7 fib 91
8 sleep
9 sleep 20
10 fib 90
11 sum 100000
12 upper
""",
        1,
    )
    check_eq(
        out,
        """1 ok 55
2 ok 55
3 ok HELLO BIG WORLD
4 error disk full
5 error unknown job kind nope
6 error bad argument
7 error bad argument
8 error bad argument
9 ok slept 20
10 ok 2880067194370816120
11 ok 5000050000
12 ok
done: 7 ok, 5 failed""",
    )


@test("results are sorted by numeric id, whatever the file order")
def t_order():
    out, _ = go("10 sum 4\n2 sum 3\n33 sum 2\n1 sum 1\n7 sum 5\n", 2)
    check_eq(out, "1 ok 1\n2 ok 6\n7 ok 15\n10 ok 10\n33 ok 3\ndone: 5 ok, 0 failed")


@test("no job is lost for any number of workers")
def t_counts():
    lines = "".join("%d sum %d\n" % (i, i) for i in range(1, 11))
    expected = "\n".join("%d ok %d" % (i, i * (i + 1) // 2) for i in range(1, 11)) + "\ndone: 10 ok, 0 failed"
    for w in [1, 2, 3, 4, 7, 10, 20]:
        out, _ = go(lines, w)
        check_eq(out, expected, "output with %d workers" % w)


@test("fewer jobs than workers, and no jobs")
def t_few():
    out, _ = go("5 sum 3\n6 sum 4\n", 8)
    check_eq(out, "5 ok 6\n6 ok 10\ndone: 2 ok, 0 failed")
    out, _ = go("# nothing\n\n", 3)
    check_eq(out, "done: 0 ok, 0 failed")


@test("jobs that finish in another order still print by id")
def t_completion():
    out, _ = go("1 sleep 400\n2 sleep 300\n3 sleep 200\n4 sleep 100\n", 4)
    check_eq(out, "1 ok slept 400\n2 ok slept 300\n3 ok slept 200\n4 ok slept 100\ndone: 4 ok, 0 failed")


@test("workers run jobs at the same time")
def t_parallel():
    out, dt = go("".join("%d sleep 400\n" % i for i in range(1, 9)), 4)
    check_eq(out.splitlines()[-1], "done: 8 ok, 0 failed")
    check(dt < 2.4, "8 jobs of 0.4 s with 4 workers took %.1f s; one at a time would be 3.2 s" % dt)


@test("no more jobs run at once than there are workers")
def t_limit():
    out, dt = go("".join("%d sleep 300\n" % i for i in range(1, 5)), 2)
    check_eq(out.splitlines()[-1], "done: 4 ok, 0 failed")
    check(dt >= 0.55, "4 jobs of 0.3 s with 2 workers took only %.2f s" % dt)
    out, dt = go("".join("%d sleep 200\n" % i for i in range(1, 4)), 1)
    check(dt >= 0.55, "3 jobs of 0.2 s with 1 worker took only %.2f s" % dt)


@test("blank, comment and malformed lines are ignored")
def t_ignored():
    out, _ = go("# header\n\nx sum 3\n7\n  4   sum   3  \n\t5 fib 6\n", 2)
    check_eq(out, "4 ok 6\n5 ok 8\ndone: 2 ok, 0 failed")


@test("a bad worker count means one worker; a missing file is reported")
def t_args():
    for bad in ["0", "x", "-3"]:
        out, _ = go("1 sum 2\n2 sum 3\n3 sum 4\n", bad)
        check_eq(out, "1 ok 3\n2 ok 6\n3 ok 10\ndone: 3 ok, 0 failed", "output with workers %r" % bad)
    with Workdir() as w:
        out = run_ok([w.p("nope.txt"), 2])
        check(out.strip().startswith("error: cannot read"), "want 'error: cannot read ...', got %r" % out)


main("f05-job-runner")
