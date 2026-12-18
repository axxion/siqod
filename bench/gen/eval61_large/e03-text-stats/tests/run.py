import os, sys, random
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

ALNUM = set("abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789")


def oracle(text):
    words, cur = [], ""
    sentences, pending = 0, False
    for ch in text + "\0":
        if ch in ALNUM:
            cur += ch.lower()
            continue
        if cur:
            words.append(cur)
            cur = ""
            pending = True
        if ch in ".!?" and pending:
            sentences += 1
            pending = False
    if pending:
        sentences += 1
    n = len(words)
    counts = {}
    for w in words:
        counts[w] = counts.get(w, 0) + 1
    total = sum(len(w) for w in words)
    avg = 0 if n == 0 else (total * 200 + n) // (2 * n)
    out = ["words: %d" % n, "unique: %d" % len(counts), "sentences: %d" % sentences, "average word length: %d.%02d" % (avg // 100, avg % 100)]
    longest = sorted(counts, key=lambda w: (-len(w), w))[:3]
    out.append("longest: " + (", ".join(longest) if longest else "-"))
    out.append("TOP WORDS")
    for w, c in sorted(counts.items(), key=lambda e: (-e[1], e[0]))[:5]:
        out.append("%s %d" % (w, c))
    out.append("LETTERS")
    lc = {}
    for w in words:
        for ch in w:
            if ch.isalpha():
                lc[ch] = lc.get(ch, 0) + 1
    most = max(lc.values()) if lc else 1
    for ch in "abcdefghijklmnopqrstuvwxyz":
        k = lc.get(ch, 0)
        bar = "#" * max(1, k * 20 // most) if k else ""
        out.append(ch + " " + bar + " " * (20 - len(bar)) + " " + str(k))
    return "\n".join(out)


def go(text, expected=None):
    with Workdir() as w:
        p = w.file("in.txt", text)
        out = run_ok([p])
    check_eq(out, expected if expected is not None else oracle(text))


@test("hand-checked small text")
def t1():
    text = "The cat sat. The dog sat! Did the cat see the dog? No..."
    out_lines = oracle(text).split("\n")
    check_eq("\n".join(out_lines[:9]), """words: 13
unique: 7
sentences: 4
average word length: 2.92
longest: cat, did, dog
TOP WORDS
the 4
cat 2
dog 2""")
    go(text)


@test("sentence rules")
def t2():
    for text in ["Hello", "Hello.", "Hello!!! World?!", "...", "Wait... what?! Really. ok", "a. b. c", "3.14 is pi", ". . . hi . .", "No end here\nbut lines\n\nand more.\n"]:
        go(text)


@test("tokenisation: digits, apostrophes, hyphens, accents")
def t3():
    go("Don't stop-me now, café naïve résumé x2 2x 007 B52")
    go("UPPER lower MiXeD UPPER Upper")


@test("empty and whitespace-only files")
def t4():
    go("")
    go("  \n\t \n")
    go("?!.,;:")


@test("average word length rounding")
def t5():
    for text in ["aa b", "aaa bb c", "a bb ccc dddd eeeee ffffff", "abcdefghij a", "ab ab ab abc"]:
        go(text)


@test("longest words and top-word ties")
def t6():
    go("zebra apple mango zebra apple kiwi banana cherry date elderberry fig grape")
    go("b a c b a c d")
    go("Supercalifragilistic internationalization Supercalifragilistic internationalization extraordinarily")


@test("letter histogram scaling")
def t7():
    go("e " * 100 + "z " + "q q q")
    go("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa b")
    go("a" * 7 + " b" * 3 + " c")


@test("CRLF line endings and no final newline")
def t8():
    go("One line.\r\nTwo lines!\r\nThree")


@test("generated text of 4000 words")
def t9():
    rnd = random.Random(61)
    vocab = ["alpha", "beta", "gamma", "delta", "epsilon", "zeta", "eta", "theta", "iota", "kappa", "lambda", "mu", "nu", "xi", "omicron", "pi", "rho", "sigma", "tau", "upsilon", "phi", "chi", "psi", "omega", "x1", "42", "Q"]
    parts = []
    for i in range(4000):
        w = rnd.choice(vocab)
        if rnd.random() < 0.2:
            w = w.upper()
        parts.append(w)
        r = rnd.random()
        if r < 0.08:
            parts.append(rnd.choice([".", "!", "?", "...", ".\n"]))
        elif r < 0.15:
            parts.append(rnd.choice([",", ";", " -", ":", " —"]))
        parts.append(" ")
    go("".join(parts))


main("e03-text-stats")
