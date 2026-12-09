#!/usr/bin/env python3
"""Generate the large text inputs of the JSON, formatting and word-count benchmarks (never committed).

  python bench/perf/gen_text_inputs.py OUTDIR [MIB]

  OUTDIR/words.txt   MIB MiB (default 50) of whitespace-separated tokens w0..w4999, 12 a line
  OUTDIR/json.json   a JSON array of 400000 objects (about 48 MB), the expected sum is printed
"""
import os, sys

VOCAB = 5000

def lcg(acc):
    acc = (acc * 1664525 + 1013904223) & 0xffffffff
    return (acc ^ (acc >> 13)) & 0xffffffff

def fnv(s):
    f = 2166136261
    for b in s.encode("utf-8"):
        f = ((f ^ b) * 16777619) & 0xffffffff
    return f

def gen_words(out, target):
    counts = {}
    total = 0
    acc = 12345
    written = 0
    with open(os.path.join(out, "words.txt"), "w", encoding="utf-8", newline="\n") as f:
        while written < target:
            ws = []
            for _ in range(12):
                acc = lcg(acc)
                w = "w" + str(acc % VOCAB)
                ws.append(w)
                counts[w] = counts.get(w, 0) + 1
                total += 1
            line = " ".join(ws) + "\n"
            f.write(line)
            written += len(line)
    h = 0
    for w, c in counts.items():
        h = (h + (fnv(w) % 1000003) * c) % 1000000007
    return total, len(counts), h

def gen_json(out, n=400000):
    with open(os.path.join(out, "json.json"), "w", encoding="utf-8", newline="\n") as f:
        f.write("[")
        for i in range(n):
            if i:
                f.write(",")
            f.write('{"id":%d,"name":"user_%d","value":%d,"active":true,"score":%d,"pad":"%s"}'
                    % (i, i, (i * 7) % 1000, i % 100, "x" * 40))
        f.write("]")
    return sum((i * 7) % 1000 for i in range(n))

if __name__ == "__main__":
    out = sys.argv[1]
    mib = int(sys.argv[2]) if len(sys.argv) > 2 else 50
    os.makedirs(out, exist_ok=True)
    print("words total=%d distinct=%d h=%d" % gen_words(out, mib * 1024 * 1024))
    print("json sum=%d" % gen_json(out))
