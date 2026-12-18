import os, random, re, sys
from collections import Counter
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

VOCAB = "the of and to in a is that it was for on are as with his they at be this from have or by one had not but what all were when we there can an your which their said if do will each about how up out them then she many some so these would other into has more her two like him see time could no make than first been its who now people my made over did down only way find use may water long little very after words called just where most know".split()


def model(workers, n, texts, names):
    total = Counter()
    out = []
    ok = 0
    for name, t in zip(names, texts):
        if t is None:
            out.append("error: cannot read " + name)
        else:
            ok += 1
            total.update(re.findall(r"[a-z0-9]+", t.lower()))
    for w, c in sorted(total.items(), key=lambda e: (-e[1], e[0]))[:n]:
        out.append("%s %d" % (w, c))
    out.append("files=%d words=%d distinct=%d" % (ok, sum(total.values()), len(total)))
    return "\n".join(out)


def go(workers, n, texts, missing=()):
    with Workdir() as w:
        paths = []
        for i, t in enumerate(texts):
            paths.append(w.file("f%02d.txt" % i, t) if t is not None else w.p("nofile%d.txt" % i))
        out = run_ok([workers, n] + paths)
        names = [p for p in paths]
        return out, model(workers, n, texts, names)


def gen(seed, files, words):
    r = random.Random(seed)
    texts = []
    for _ in range(files):
        lines = []
        for _ in range(words // 8):
            lines.append(" ".join(r.choice(VOCAB) if r.random() < 0.9 else str(r.randint(0, 9)) for _ in range(8)))
        texts.append("\n".join(lines) + "\n")
    return texts


@test("small example")
def t1():
    texts = ["The cat and the dog.\nThe END", "dog dog, CAT; cat-cat! 7 7"]
    out, exp = go(2, 3, texts)
    check_eq(out, exp)
    check_eq(out, "cat 4\ndog 3\nthe 3\nfiles=2 words=14 distinct=6")


@test("ties are broken alphabetically")
def t2():
    out, exp = go(3, 4, ["pear apple fig kiwi", "kiwi fig apple pear", "zebra"])
    check_eq(out, "apple 2\nfig 2\nkiwi 2\npear 2\nfiles=3 words=9 distinct=5")


@test("40 files with 1, 4 and 100 workers give the same result")
def t3():
    texts = gen(7, 40, 40)
    outs = []
    for w in (1, 4, 100):
        out, exp = go(w, 15, texts)
        check_eq(out, exp, "output with %d workers" % w)


@test("a missing file is reported and skipped")
def t4():
    texts = ["alpha beta beta", None, "beta gamma", None]
    with Workdir() as w:
        paths = [w.file("a.txt", texts[0]), w.p("gone1.txt"), w.file("c.txt", texts[2]), w.p("gone2.txt")]
        out = run_ok([2, 5] + paths)
        check_eq(out, "error: cannot read %s\nerror: cannot read %s\nbeta 3\nalpha 1\ngamma 1\nfiles=2 words=5 distinct=3" % (paths[1], paths[3]))


@test("top N larger than the vocabulary, and N = 0")
def t5():
    out, exp = go(2, 1000, ["b a b", "c"])
    check_eq(out, "b 2\na 1\nc 1\nfiles=2 words=4 distinct=3")
    out, exp = go(2, 0, ["b a b", "c"])
    check_eq(out, "files=2 words=4 distinct=3")


@test("no files, empty files, no words")
def t6():
    with Workdir() as w:
        check_eq(run_ok([3, 5]), "files=0 words=0 distinct=0")
        e = w.file("e.txt", "")
        p = w.file("p.txt", "?! ... --\n")
        check_eq(run_ok([3, 5, e, p]), "files=2 words=0 distinct=0")


@test("a larger corpus")
def t7():
    texts = gen(99, 12, 800)
    out, exp = go(4, 10, texts)
    check_eq(out, exp)


main("d03-mapreduce")
