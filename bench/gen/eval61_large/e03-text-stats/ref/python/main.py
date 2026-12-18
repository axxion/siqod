import re
import sys
from collections import Counter


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        text = f.read()
    words = [w.lower() for w in re.findall(r"[A-Za-z0-9]+", text)]
    sentences = 0
    pending = False
    for m in re.finditer(r"[A-Za-z0-9]+|[.!?]|.", text, re.S):
        s = m.group()
        if s[0].isascii() and s[0].isalnum():
            pending = True
        elif s in ".!?" and pending:
            sentences += 1
            pending = False
    if pending:
        sentences += 1
    n = len(words)
    counts = Counter(words)
    avg = (sum(map(len, words)) * 200 + n) // (2 * n) if n else 0
    print("words: %d" % n)
    print("unique: %d" % len(counts))
    print("sentences: %d" % sentences)
    print("average word length: %d.%02d" % (avg // 100, avg % 100))
    longest = sorted(counts, key=lambda w: (-len(w), w))[:3]
    print("longest: " + (", ".join(longest) or "-"))
    print("TOP WORDS")
    for w, c in sorted(counts.items(), key=lambda e: (-e[1], e[0]))[:5]:
        print("%s %d" % (w, c))
    print("LETTERS")
    letters = Counter(c for c in "".join(words) if c.isalpha())
    most = max(letters.values(), default=1)
    for c in "abcdefghijklmnopqrstuvwxyz":
        k = letters[c]
        bar = "#" * max(1, k * 20 // most) if k else ""
        print("%s %-20s %d" % (c, bar, k))


main()
