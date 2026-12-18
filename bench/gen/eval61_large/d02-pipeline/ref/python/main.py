import queue
import re
import sys
import threading
from collections import Counter

DONE = None


def reader(path, out):
    with open(path) as f:
        for n, line in enumerate(f.read().split("\n"), 1):
            if line.strip():
                out.put((n, line))
    out.put(DONE)


def parser(src, out):
    while (item := src.get()) is not DONE:
        n, line = item
        m = re.fullmatch(r"(\w+):(.*)", line, re.ASCII)
        if m:
            out.put((n, m.group(1), re.findall(r"[a-z0-9]+", m.group(2).lower())))
        else:
            out.put((n, None, []))
    out.put(DONE)


def main():
    raw, parsed = queue.Queue(), queue.Queue()
    threads = [
        threading.Thread(target=reader, args=(sys.argv[1], raw)),
        threading.Thread(target=parser, args=(raw, parsed)),
    ]
    for t in threads:
        t.start()
    errors = []
    lines = Counter()
    words = Counter()
    glob = Counter()
    total = 0
    while (item := parsed.get()) is not DONE:
        n, user, ws = item
        total += 1
        if user is None:
            errors.append(n)
        else:
            lines[user] += 1
            words[user] += len(ws)
            glob.update(ws)
    for t in threads:
        t.join()
    for n in errors:
        print("error: line %d" % n)
    for user in sorted(lines):
        print("%s lines=%d words=%d" % (user, lines[user], words[user]))
    print("total lines=%d words=%d errors=%d" % (total, sum(words.values()), len(errors)))
    top = sorted(glob.items(), key=lambda e: (-e[1], e[0]))[:3]
    print("top: " + " ".join("%s=%d" % e for e in top))


main()
