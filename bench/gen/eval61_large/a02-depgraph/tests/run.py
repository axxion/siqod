import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

BIG = """# a small registry
app: web db logging
web: http json logging
http: net
json:
db: net sqlite
sqlite: libc
net: libc
logging: libc
libc:
"""


def go(text, *args):
    with Workdir() as w:
        p = w.file("deps.txt", text)
        return run_ok([p] + list(args))


@test("install order: dependencies first, ties alphabetical")
def t1():
    check_eq(go(BIG, "install", "app"), "json\nlibc\nlogging\nnet\nhttp\nsqlite\ndb\nweb\napp")


@test("install only what the target needs")
def t2():
    check_eq(go(BIG, "install", "http"), "libc\nnet\nhttp")
    check_eq(go(BIG, "install", "libc"), "libc")


@test("reverse dependencies, transitive, sorted")
def t3():
    check_eq(go(BIG, "rdeps", "libc"), "app\ndb\nhttp\nlogging\nnet\nsqlite\nweb")
    check_eq(go(BIG, "rdeps", "json"), "app\nweb")
    check_eq(go(BIG, "rdeps", "app"), "")


@test("check on a good file")
def t4():
    check_eq(go(BIG, "check"), "ok 9 packages")
    check_eq(go("a: b b  b\nb:\n", "install", "a"), "b\na")


@test("cycle is reported from where it repeats")
def t5():
    t = "a: b\nb: c\nc: d\nd: b e\ne:\n"
    check_eq(go(t, "check"), "error: cycle: b -> c -> d -> b")
    check_eq(go(t, "install", "a"), "error: cycle: b -> c -> d -> b")
    check_eq(go(t, "install", "e"), "e")
    check_eq(go("x: x\n", "check"), "error: cycle: x -> x")


@test("cycle: dependencies are visited in alphabetical order")
def t6():
    t = "m: z a\na: m\nz: m\n"
    check_eq(go(t, "check"), "error: cycle: a -> m -> a")
    check_eq(go(t, "install", "z"), "error: cycle: m -> a -> m")


@test("errors: missing, duplicate, syntax, unknown")
def t7():
    check_eq(go("a: b c\nc:\n", "check"), "error: missing package b needed by a")
    check_eq(go("a: z\nb: y\n", "check"), "error: missing package z needed by a")
    check_eq(go("a:\nb:\na: b\n", "check"), "error: line 3: duplicate package a")
    check_eq(go("a:\nb c\n", "check"), "error: line 2: bad line")
    check_eq(go("a:\nB: a\n", "check"), "error: line 2: bad name B")
    check_eq(go("a: X\n", "check"), "error: line 1: bad name X")
    check_eq(go("a:\n", "install", "nope"), "error: unknown package nope")
    check_eq(go("a:\n", "frobnicate", "a"), "error: unknown command frobnicate")


@test("a wider graph with a diamond")
def t8():
    lines = ["top: l1 l2 l3 l4", "l1: base", "l2: base m", "l3: m", "l4: base m", "m: base", "base:"]
    check_eq(go("\n".join(lines) + "\n", "install", "top"), "base\nl1\nm\nl2\nl3\nl4\ntop")
    check_eq(go("\n".join(lines) + "\n", "rdeps", "m"), "l2\nl3\nl4\ntop")


@test("missing file")
def t9():
    out = run_ok(["/no/such/deps.txt", "check"])
    check(out.startswith("cannot read"), "want 'cannot read ...', got %r" % out[:80])


main("a02-depgraph")
