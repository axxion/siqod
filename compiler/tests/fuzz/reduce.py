#!/usr/bin/env python3
"""Reducer: shrinks a generated program that shows a mismatch to a minimal one (see docs/fuzzing.md).

    python reduce.py --siq PATH --work DIR --backend native [--jobs 4] FILE.sq [-o OUT.sq]

The predicate: the program compiles (`siq check`) and its outcome (stdout, exit status, trap line) on BACKEND differs from the
interpreter's (a build failure of BACKEND counts as a difference; a run that times out never does). Steps, repeated to a fixed
point: delete runs of neighbouring units (a statement, a block with everything in it, a top-level item) in chunks of halving
size (delta debugging; the candidates of one size are tried in parallel), unwrap blocks (keep the body of an `if`/`for`/`while`),
and shrink literals (numbers to 0, 1, 2, strings to "a"). The text of `use` lines, `fn run` and `fn main` is never touched.
"""
import argparse
import concurrent.futures
import itertools
import os
import re
import shutil
import sys
import threading

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import run as R  # noqa: E402

COUNTER = itertools.count()


class Pred:
    """True for a program that compiles and whose outcome on BACKEND differs from the interpreter's."""

    def __init__(self, ctx, backend):
        self.ctx, self.backend = ctx, backend
        self.n = 0
        self.cache = {}
        self.lock = threading.Lock()

    def outcome(self, be, text, wd, tag):
        d = os.path.join(wd, tag)
        os.makedirs(d, exist_ok=True)
        src = os.path.join(d, 'prog.sq')
        with open(src, 'w', encoding='utf-8', newline='\n') as f:
            f.write(text)
        err, runner = be.prepare(self.ctx, src, d)
        if err:
            return ('build', err[:200], '')
        st, out, e = runner(first_seed(text))
        if st == 'timeout':
            return None
        return (out, st, R.trap_line(e))

    def __call__(self, text):
        with self.lock:
            if text in self.cache:
                return self.cache[text]
            self.n += 1
            wd = os.path.join(self.ctx.work, f"r{next(COUNTER)}")
        os.makedirs(wd, exist_ok=True)
        p = os.path.join(wd, 'c.sq')
        with open(p, 'w', encoding='utf-8', newline='\n') as f:
            f.write(text)
        ok = False
        st, out, err = R.sh([self.ctx.siq, 'check', p], wd, 120)
        if st == 0:
            ref = self.outcome(R.Interp('interp', []), text, wd, 'i')
            if ref is not None:
                be = R.LOCAL[self.backend]() if self.backend in R.LOCAL else R.Native(self.backend, [], target=R.TARGET.get(self.backend))
                got = self.outcome(be, text, wd, 'b')
                ok = got is not None and got != ref
        shutil.rmtree(wd, ignore_errors=True)
        with self.lock:
            self.cache[text] = ok
        return ok


def first_seed(text):
    m = re.search(r'arg\(0\)\.int_or\((\d+)\)', text)
    return int(m.group(1)) if m else 0


def ind(s):
    return len(s) - len(s.lstrip(' '))


def units(lines):
    """Line ranges (i, j) inclusive: a one-line statement, or a block from its opener to its closer (an else chain included)."""
    out = []
    n = len(lines)
    protected = set()
    for k, l in enumerate(lines):
        if l.startswith('use '):
            protected.add(k)
        if l.startswith('fn run(') or l.startswith('fn main('):
            j = k
            while j < n and lines[j] != '}':
                j += 1
            protected.update(range(k, j + 1))
    for i in range(n):
        if i in protected or not lines[i].strip():
            continue
        l = lines[i]
        if l.rstrip().endswith('{') and not l.lstrip().startswith('}'):
            j = i + 1
            d = ind(l)
            while j < n:
                if ind(lines[j]) == d and lines[j].lstrip().startswith('}'):
                    if lines[j].rstrip().endswith('{'):   # `} else {`
                        j += 1
                        continue
                    break
                j += 1
            if j < n:
                out.append((i, j))
        elif l.lstrip().startswith('}'):
            continue
        else:
            out.append((i, i))
    return out


def runs(lines):
    """Lists of neighbouring units that share an indent (the children of one block, as far as they touch)."""
    us = sorted(units(lines))
    out, cur = [], []
    for u in us:
        if cur and u[0] == cur[-1][1] + 1 and ind(lines[u[0]]) == ind(lines[cur[-1][0]]):
            cur.append(u)
        else:
            if cur:
                out.append(cur)
            cur = [u]
    if cur:
        out.append(cur)
    return out


def first_success(cands, pred, jobs):
    """The first (in order) candidate text for which pred holds, trying `jobs` at a time."""
    with concurrent.futures.ThreadPoolExecutor(jobs) as ex:
        for k in range(0, len(cands), jobs):
            chunk = cands[k:k + jobs]
            res = list(ex.map(lambda c: pred(c[1]), chunk))
            for c, ok in zip(chunk, res):
                if ok:
                    return c
    return None


def reduce_lines(lines, pred, log, jobs):
    progress = True
    while progress:
        progress = False
        rs = runs(lines)
        longest = max((len(r) for r in rs), default=0)
        size = 1
        while size * 2 <= longest:
            size *= 2
        while size >= 1:
            while True:
                cands = []
                for r in runs(lines):
                    for a in range(0, max(0, len(r) - size + 1), 1 if size == 1 else max(1, size // 2)):
                        grp = r[a:a + size]
                        if len(grp) < size:
                            continue
                        i, j = grp[0][0], grp[-1][1]
                        cands.append(((i, j), '\n'.join(lines[:i] + lines[j + 1:]) + '\n'))
                # larger deletions first
                cands.sort(key=lambda c: -(c[0][1] - c[0][0]))
                got = first_success(cands, pred, jobs)
                if not got:
                    break
                (i, j), _ = got
                lines = lines[:i] + lines[j + 1:]
                progress = True
                log(f"removed {j - i + 1} lines at {i + 1}: {len(lines)} left")
            size //= 2
        # unwrap: keep the body of a block
        cands = []
        for (i, j) in units(lines):
            if i == j:
                continue
            body = lines[i + 1:j]
            d = ind(lines[i])
            if any(ind(l) == d and l.lstrip().startswith('}') for l in body):
                continue
            cands.append(((i, j), '\n'.join(lines[:i] + body + lines[j + 1:]) + '\n'))
        got = first_success(sorted(cands, key=lambda c: c[0][0]), pred, jobs)
        if got:
            (i, j), text = got
            lines = text.rstrip('\n').split('\n')
            progress = True
            log(f"unwrapped {i + 1}..{j + 1}")
    return lines


def shrink_literals(text, pred, log):
    pats = [(r'\b\d{4,}\b', ['0', '1', '2']), (r'\b\d+\.\d+(?:e-?\d+)?\b', ['1.0', '0.5', '0.0']), (r'\b\d+e-?\d+\b', ['1.0']), (r'"[^"\n{}]*"', ['"a"', '""']),
            (r'\b\d{2,3}\b', ['0', '1', '2'])]
    for pat, subs in pats:
        k = 0
        while True:
            ms = list(re.finditer(pat, text))
            if k >= len(ms):
                break
            m = ms[k]
            done = False
            for sub in subs:
                if sub == m.group(0):
                    continue
                cand = text[:m.start()] + sub + text[m.end():]
                if pred(cand):
                    text = cand
                    log(f"literal {m.group(0)} -> {sub}")
                    done = True
                    break
            if not done:
                k += 1
    return text


def reduce_text(text, pred, log=print, jobs=4):
    assert pred(text), "the program does not show the mismatch"
    lines = text.rstrip('\n').split('\n')
    prev = None
    while prev != lines:
        prev = lines
        lines = reduce_lines(lines, pred, log, jobs)
        text = '\n'.join(lines) + '\n'
        text = shrink_literals(text, pred, log)
        lines = text.rstrip('\n').split('\n')
    return '\n'.join(lines) + '\n'


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', default=os.environ.get('SIQ', 'siq'))
    ap.add_argument('--work', required=True)
    ap.add_argument('--backend', default='native')
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('-o')
    ap.add_argument('file')
    a = ap.parse_args()
    ctx = R.Ctx()
    ctx.siq = os.path.abspath(a.siq) if os.path.exists(a.siq) else a.siq
    ctx.work = os.path.abspath(a.work)
    ctx.tests = os.path.dirname(HERE)
    os.makedirs(ctx.work, exist_ok=True)
    text = open(a.file, encoding='utf-8').read()
    R.CAP = 30
    pred = Pred(ctx, a.backend)
    out = reduce_text(text, pred, lambda m: print(m, flush=True), a.jobs)
    print(f"{pred.n} predicate runs", file=sys.stderr)
    if a.o:
        with open(a.o, 'w', encoding='utf-8', newline='\n') as f:
            f.write(out)
    else:
        sys.stdout.write(out)


if __name__ == '__main__':
    main()
