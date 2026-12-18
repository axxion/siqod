#!/usr/bin/env python3
"""Buckets the findings of run.py: one line per (kind, difference), with the backends and the seeds that show it.

    python triage.py DIR/findings/findings.jsonl

A bucket is the kind of finding (`mismatch`, `emi-mismatch`, `build-failure`, `compile-error`, `oracle-trap`) and the difference
with the numbers cut out (the status and trap text, or the first differing output line). Seeds that show the same difference
on the same set of backends are one bug until a reduction says otherwise; the smallest seed is the one to reduce first.
Oracle traps (the interpreter itself ended a program with a trap) are listed last: they are not bugs, but a trap that the
generator did not mean to make is a program that tests less than it should.
"""
import collections
import json
import re
import sys


def bucket_key(f):
    d = f['detail']
    d = re.sub(r'-?\d+(\.\d+)?', 'N', d)
    return (f['kind'], d[:160])


def main(path):
    by = collections.OrderedDict()
    for line in open(path, encoding='utf-8'):
        f = json.loads(line)
        by.setdefault(bucket_key(f), []).append(f)
    order = sorted(by.items(), key=lambda kv: (kv[0][0] == 'oracle-trap', -len(kv[1])))
    for (kind, d), fs in order:
        backends = sorted({f['backend'] for f in fs})
        seeds = sorted({f['seed'] for f in fs})
        print(f"[{kind}] {len(seeds)} seed(s), backends {', '.join(backends)}; smallest seed {seeds[0]}; e.g. {seeds[:5]}")
        print(f"    {fs[0]['detail'][:240]}")


if __name__ == '__main__':
    main(sys.argv[1])
