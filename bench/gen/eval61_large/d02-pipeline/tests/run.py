import os, re, sys, time
from collections import Counter
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def model(text):
    errors = []
    lines, words, glob = Counter(), Counter(), Counter()
    total = 0
    for n, line in enumerate(text.split("\n"), 1):
        if not line.strip():
            continue
        total += 1
        m = re.fullmatch(r"(\w+):(.*)", line, re.ASCII)
        if not m:
            errors.append(n)
            continue
        ws = re.findall(r"[a-z0-9]+", m.group(2).lower())
        lines[m.group(1)] += 1
        words[m.group(1)] += len(ws)
        glob.update(ws)
    out = ["error: line %d" % n for n in errors]
    out += ["%s lines=%d words=%d" % (u, lines[u], words[u]) for u in sorted(lines)]
    out.append("total lines=%d words=%d errors=%d" % (total, sum(words.values()), len(errors)))
    top = sorted(glob.items(), key=lambda e: (-e[1], e[0]))[:3]
    out.append("top: " + " ".join("%s=%d" % e for e in top))
    return "\n".join(out)


def go(text, timeout=None):
    with Workdir() as w:
        return run_ok([w.file("in.txt", text)], timeout=timeout)


def same(text):
    check_eq(go(text), model(text))


@test("sample with bad lines and a blank line")
def t1():
    text = "alice: The cat sat on the mat.\nbob: A cat, a DOG!\nthis line has no user\n\nalice: the end\n:no user\n"
    check_eq(go(text), "error: line 3\nerror: line 6\nalice lines=2 words=8\nbob lines=1 words=4\ntotal lines=5 words=12 errors=2\ntop: the=3 a=2 cat=2")


@test("empty input")
def t2():
    check_eq(go(""), "total lines=0 words=0 errors=0\ntop:")
    check_eq(go("\n  \n\n"), "total lines=0 words=0 errors=0\ntop:")


@test("words are runs of ASCII letters and digits, lowercased")
def t3():
    text = "u1: It's x1-y2 HELLO_world 42!\nu_2: a:b:c\nu1: \n"
    same(text)
    check_eq(go(text).strip().split("\n")[-2], "total lines=3 words=10 errors=0")


@test("only bad lines")
def t4():
    text = "no colon\n: empty user\nbad user: text\nok: fine\n"
    same(text)


@test("top three with ties broken alphabetically")
def t5():
    text = "a: pear apple fig pear apple kiwi\nb: zed zed zed apple fig kiwi\n"
    check_eq(go(text).strip().split("\n")[-1], "top: apple=3 zed=3 fig=2")
    same(text)


@test("many users, line numbers count blank lines")
def t6():
    rows = []
    for i in range(120):
        rows.append("user%d: word%d common %s" % (i % 7, i % 5, "x" * (i % 3 + 1)))
        if i % 10 == 0:
            rows.append("")
        if i % 17 == 0:
            rows.append("broken line %d" % i)
    same("\n".join(rows) + "\n")


@test("a few thousand lines in reasonable time")
def t7():
    rows = ["u%d: the quick brown fox %d jumps over the lazy dog" % (i % 13, i % 50) for i in range(3000)]
    t = time.time()
    same("\n".join(rows) + "\n")
    check(time.time() - t < 12, "too slow")


main("d02-pipeline")
