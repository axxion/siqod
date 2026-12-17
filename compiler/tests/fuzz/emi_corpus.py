#!/usr/bin/env python3
"""EMI over a corpus of real programs, driven by the coverage tally (Orion, Le, Afshari, Su, PLDI 2015): docs/fuzzing.md.

    python emi_corpus.py --siq PATH --work DIR [--under PATH] [--variants 300] [--seed 1] [--dir DIR ...] [--only NAME,..] [--control]

The `--emi` of `run.py` injects dead-by-construction blocks into GENERATED programs. This script does it the other way round,
on programs somebody wrote: it runs each program of the corpus (default `compiler/tests/lib`) under `siq test --coverage`
(the tally of 7.20, the interpreter, `main` called by a test block), reads from the lcov file which lines never ran and which
way of a one-branch `if` was never taken, and from `siq parse` the statements and blocks there. A *variant* deletes some of
the statements that did not run for the program's input, or the body of the arm of an `if` that was not taken, or changes a
literal, an operator or a comparison in them (mutation), or does both. The program's output cannot change: the variant is checked
against the original's output on the interpreter first (a variant that does not compile or prints something else is `spurious`: the
profile was not the whole run, or the deletion left an unbound name; it is counted, never a finding), then built and run by the
compiler under test (`--under`, default the same), on its interpreter and natively, both with the optimizer (`--backends`), and the output must equal the original's: any
difference is a wrong-code finding, kept in `DIR/findings/` with the variant. Why deleting what did not run can find a
bug that the original does not: the optimizer reasons from what is in the function (ranges, aliases, which stores are live), and
a variant has less in it than the program, with the same behaviour.

`--control` runs the programs unchanged on every backend first (a corpus program that does not agree is left out and listed).
A variant is chosen from `--seed` alone (the same seed is the same variants). Standard library only.
"""
import argparse
import json
import os
import random
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..'))
IS_WIN = os.name == 'nt'
EXE = '.exe' if IS_WIN else ''


def sh(cmd, cwd=None, timeout=120, stdin=subprocess.DEVNULL):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout, stdin=stdin)
        return p.returncode, p.stdout.decode('utf-8', 'replace').replace('\r\n', '\n'), p.stderr.decode('utf-8', 'replace').replace('\r\n', '\n')
    except subprocess.TimeoutExpired:
        return 'timeout', '', ''


# ---- the syntax tree: `siq parse` prints it in the debug format of Rust ------------------------------------------------------
TOK = re.compile(r'\s*(?:(?P<str>"(?:[^"\\]|\\.)*"|\'(?:[^\'\\]|\\.)*\')|(?P<num>-?\d[\w.]*)|(?P<id>[A-Za-z_][\w]*)|(?P<p>[{}()\[\]:,]))')


def tokens(text):
    pos = 0
    n = len(text)
    out = []
    while pos < n:
        m = TOK.match(text, pos)
        if not m:
            if text[pos:].strip() == '':
                break
            raise ValueError('syntax tree: bad text at %d: %r' % (pos, text[pos:pos + 30]))
        pos = m.end()
        out.append((m.lastgroup, m.group(m.lastgroup)))
    return out


def parse_tree(text):
    """The syntax tree as dicts (`{'_': Name, field: value}`), lists and scalars; a tuple variant `Name(a, b)` is `{'_': Name, 'args': [a, b]}`."""
    toks = tokens(text)
    i = 0

    def value():
        nonlocal i
        k, t = toks[i]
        if k == 'p' and t == '[':
            i += 1
            out = []
            while toks[i][1] != ']':
                out.append(value())
                if toks[i][1] == ',':
                    i += 1
            i += 1
            return out
        if k == 'p' and t == '(':      # a tuple
            i += 1
            out = []
            while toks[i][1] != ')':
                out.append(value())
                if toks[i][1] == ',':
                    i += 1
            i += 1
            return {'_': 'Tuple', 'args': out}
        i += 1
        if k == 'str':
            return t
        if k == 'num':
            return t
        if i < len(toks) and toks[i][1] == '{':
            i += 1
            d = {'_': t}
            while toks[i][1] != '}':
                name = toks[i][1]
                i += 2    # name and ':'
                d[name] = value()
                if toks[i][1] == ',':
                    i += 1
            i += 1
            return d
        if i < len(toks) and toks[i][1] == '(':
            i += 1
            out = []
            while toks[i][1] != ')':
                out.append(value())
                if toks[i][1] == ',':
                    i += 1
            i += 1
            return {'_': t, 'args': out}
        return t
    return value()


def walk(node, f):
    if isinstance(node, dict):
        f(node)
        for k, v in node.items():
            if k != '_':
                walk(v, f)
    elif isinstance(node, list):
        for v in node:
            walk(v, f)


def span(node):
    s = node.get('span') if isinstance(node, dict) else None
    if isinstance(s, dict) and 'lo' in s:
        return int(s['lo']), int(s['hi'])
    return None


# ---- the profile -------------------------------------------------------------------------------------------------------------
def parse_lcov(text):
    da, br = {}, {}
    for l in text.split('\n'):
        if l.startswith('DA:'):
            a, b = l[3:].split(',')[:2]
            da[int(a)] = int(b)
        elif l.startswith('BRDA:'):
            ln, blk, out, cnt = l[5:].split(',')
            br.setdefault(int(ln), {}).setdefault(int(blk), {})[int(out)] = 0 if cnt == '-' else int(cnt)
    return da, br


class Program:
    """One corpus program: its text, its original output and the places that did not run."""

    def __init__(self, path, siq, work):
        self.path = path
        self.name = os.path.basename(path)
        self.data = open(path, 'rb').read()
        self.siq = siq
        self.work = work
        self.sites = []     # (kind, lo, hi, text) where kind: stmt (delete or mutate), body (delete or mutate), arm (mutate only)
        self.expected = None
        self.why = ''

    def starts(self):
        s = [0]
        for m in re.finditer(b'\n', self.data):
            s.append(m.end())
        return s

    def line_of(self, pos, starts):
        lo, hi = 0, len(starts) - 1
        while lo < hi:
            mid = (lo + hi + 1) // 2
            if starts[mid] <= pos:
                lo = mid
            else:
                hi = mid - 1
        return lo + 1

    def profile(self):
        """Control run on the interpreter, the coverage run, the sites. Sets `why` and returns False when the program cannot be used."""
        d = os.path.join(self.work, 'p_' + self.name[:-3])
        os.makedirs(d, exist_ok=True)
        src = os.path.join(d, 'a.sq')
        cov = os.path.join(d, 'b.sq')
        text = self.data.decode('utf-8')
        if not re.search(r'^(pub\s+)?fn main\(\s*\)', text, re.M):
            self.why = 'no main()'
            return False
        open(src, 'wb').write(self.data)
        exp = os.path.join(d, 'expected.txt')       # what is kept in the work directory is reused by the next run
        if os.path.exists(exp):
            self.expected = open(exp, encoding='utf-8', newline='').read()
        else:
            code, out, err = sh([self.siq, 'run', src, '--no-opt'], cwd=d, timeout=60)
            if code != 0:
                self.why = 'the original does not run (status %s)' % code
                return False
            self.expected = out
            open(exp, 'w', encoding='utf-8', newline='').write(out)
        lcov = os.path.join(d, 'out.lcov')
        if not os.path.exists(lcov):
            open(cov, 'wb').write(self.data + b'\ntest "emi-run" {\n  main()\n}\n')
            sh([self.siq, 'test', cov, '--coverage', '--lcov', lcov, '--filter', 'emi-run'], cwd=d, timeout=180)
            if not os.path.exists(lcov):
                self.why = 'no coverage'
                return False
        da, br = parse_lcov(open(lcov, encoding='utf-8').read())
        astf = os.path.join(d, 'ast.txt')
        if not os.path.exists(astf):
            code, ast, err = sh([self.siq, 'parse', src], cwd=d, timeout=60)
            if code != 0:
                self.why = 'siq parse failed'
                return False
            open(astf, 'w', encoding='utf-8', newline='').write(ast)
        try:
            tree = parse_tree(open(astf, encoding='utf-8').read())
        except (ValueError, IndexError) as e:
            self.why = 'tree: %s' % e
            return False
        self.find_sites(tree, da, br)
        if not self.sites:
            self.why = 'everything ran'
            return False
        return True

    def find_sites(self, tree, da, br):
        starts = self.starts()
        lof = lambda p: self.line_of(p, starts)
        branchy = {}    # line -> number of nodes that make a branch there

        def count(n):
            k = n.get('_')
            if k in ('If', 'While', 'For', 'Match', 'Try') or (k == 'Binary' and n.get('op') in ('And', 'Or')):
                sp = span(n)
                if sp:
                    branchy[lof(sp[0])] = branchy.get(lof(sp[0]), 0) + 1
        walk(tree, count)

        def dead_lines(lo, hi):
            a, b = lof(lo), lof(max(lo, hi - 1))
            have = [da[l] for l in range(a, b + 1) if l in da]
            return bool(have) and da.get(a) == 0 and all(c == 0 for c in have)

        def visit(n):
            k = n.get('_')
            if k == 'Block' and isinstance(n.get('stmts'), list):
                for st in n['stmts']:
                    sp = span(st)
                    kind = st.get('kind')
                    if sp and dead_lines(*sp) and isinstance(kind, dict) and kind.get('_') not in ('Item', 'Fn'):
                        self.sites.append(('stmt', sp[0], sp[1]))
            elif k == 'If':
                sp = span(n.get('cond'))
                if sp:
                    line = lof(sp[0])
                    blocks = br.get(line, {})
                    if len(blocks) == 1 and branchy.get(line) == 1:
                        outs = next(iter(blocks.values()))
                        if len(outs) == 2:
                            then = n.get('then')
                            els = n.get('else_')
                            if outs.get(1) == 0 and outs.get(0, 0) > 0 and isinstance(then, dict) and span(then):
                                self.sites.append(('body', *span(then)))
                            elif outs.get(0) == 0 and outs.get(1, 0) > 0 and isinstance(els, dict):
                                b = els['args'][0] if els.get('_') == 'Some' else None
                                if isinstance(b, dict) and b.get('kind', {}).get('_') == 'Block' and span(b):
                                    self.sites.append(('body', *span(b)))
            elif k == 'Arm':
                b = n.get('body')
                sp = span(b) if isinstance(b, dict) else None
                if sp and dead_lines(*sp):
                    self.sites.append(('arm', sp[0], sp[1]))
        walk(tree, visit)
        # keep the outermost of nested sites
        self.sites.sort(key=lambda s: (s[1], -s[2]))
        out = []
        for s in self.sites:
            if not out or s[1] >= out[-1][2]:
                out.append(s)
        self.sites = out


# ---- the variants ------------------------------------------------------------------------------------------------------------
SWAPS = [(b' + ', b' - '), (b' - ', b' + '), (b' < ', b' > '), (b' <= ', b' >= '), (b' == ', b' != '), (b' * ', b' + '), (b' and ', b' or '),
         (b' & ', b' | '), (b' << ', b' >> ')]
NUMS = [b'0', b'1', b'2', b'3', b'7', b'255', b'65536', b'1000000007', b'4294967296']


def mutate(text, r):
    """A statement's text with one literal, operator or comparison changed (it never runs, so any change that still compiles will do)."""
    nums = list(re.finditer(rb'(?<![\w.])\d+(?![\w.])', text))
    ops = [(a, b) for a, b in SWAPS if a in text]
    if nums and (not ops or r.random() < 0.6):
        m = r.choice(nums)
        return text[:m.start()] + r.choice(NUMS) + text[m.end():]
    if ops:
        a, b = r.choice(ops)
        i = text.index(a)
        return text[:i] + b + text[i + len(a):]
    return text


def make_variant(prog, r):
    """(text, edits): some sites deleted, some mutated, from the stream `r`."""
    data = prog.data
    sites = prog.sites
    chosen = [s for s in sites if r.random() < 0.5] or [r.choice(sites)]
    out = []
    pos = 0
    edits = []
    for kind, lo, hi in chosen:
        body = data[lo:hi]
        op = r.choice(['delete', 'mutate', 'mutate']) if kind != 'arm' else 'mutate'
        if kind == 'stmt' and op == 'delete':
            new = b''
        elif kind == 'body' and op == 'delete':
            new = b'{ }'
        else:
            new = mutate(body, r)
            if new == body:
                continue
            op = 'mutate'
        out.append(data[pos:lo])
        out.append(new)
        pos = hi
        edits.append('%s %s at byte %d' % (op, kind, lo))
    out.append(data[pos:])
    return b''.join(out), edits


# ---- running -----------------------------------------------------------------------------------------------------------------
def native(siq, path, d, name='v'):
    exe = os.path.join(d, name + EXE)
    code, out, err = sh([siq, 'build', path, '-o', exe], cwd=d, timeout=240)
    if code != 0:
        return 'build', (out + err)[-300:]
    code, out, err = sh([exe], cwd=d, timeout=60)
    return code, out


def control(progs, siq, under, work):
    """Every program unchanged on the interpreter (optimizer on and off) and native code: the ones that agree."""
    ok = []
    tmp = os.path.join(work, 'ctl_%d' % os.getpid())      # not the program's own directory: another run may share the profiles
    for p in progs:
        d = os.path.join(tmp, p.name[:-3])
        os.makedirs(d, exist_ok=True)
        src = os.path.join(d, 'a.sq')
        open(src, 'wb').write(p.data)
        c1, o1, _ = sh([under, 'run', src], cwd=d, timeout=90)
        c2, o2 = native(under, src, d, 'ctl')
        shutil.rmtree(d, ignore_errors=True)
        if c1 == 0 and c2 == 0 and o1 == p.expected and o2 == p.expected:
            ok.append(p)
        else:
            print('control: %s DISAGREES (interp-opt %s %s, native %s %s)' % (p.name, c1, o1 == p.expected, c2, o2 == p.expected), flush=True)
    return ok


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True, help='the compiler that profiles and is the oracle')
    ap.add_argument('--under', help='the compiler under test (default: --siq)')
    ap.add_argument('--work', required=True)
    ap.add_argument('--variants', type=int, default=300)
    ap.add_argument('--seed', type=int, default=1)
    ap.add_argument('--dir', action='append', help='a directory of programs (default compiler/tests/lib)')
    ap.add_argument('--gen', nargs=2, type=int, metavar=('FIRST', 'COUNT'), help='also the programs of these generator seeds (one file each)')
    ap.add_argument('--no-lib', action='store_true', help='only the generated programs')
    ap.add_argument('--only', help='names of programs, comma separated')
    ap.add_argument('--control', action='store_true', help='run the programs unchanged on the compiler under test and drop those that disagree')
    ap.add_argument('--max-programs', type=int, default=0)
    ap.add_argument('--keep', action='store_true', help='keep the work directory')
    ap.add_argument('--stop', action='store_true', help='stop at the first finding')
    ap.add_argument('--jobs', type=int, default=4, help='variants run at a time')
    ap.add_argument('--backends', default='interp,native', help='what the compiler under test runs a variant on: interp (optimizer on), native (optimizer on)')
    a = ap.parse_args()
    siq = os.path.abspath(a.siq)
    under = os.path.abspath(a.under or a.siq)
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    dirs = a.dir or [os.path.join(ROOT, 'compiler', 'tests', 'lib')]
    files = []
    for d in [] if a.no_lib else dirs:
        files += sorted(os.path.join(d, f) for f in os.listdir(d) if f.endswith('.sq'))
    if a.gen:
        sys.path.insert(0, HERE)
        import blocks
        gd = os.path.join(work, 'gen')
        os.makedirs(gd, exist_ok=True)
        for s in range(a.gen[0], a.gen[0] + a.gen[1]):
            path = os.path.join(gd, 'g%d.sq' % s)
            open(path, 'w', encoding='utf-8', newline='\n').write(blocks.build_file(s, 1))
            files.append(path)
    if a.only:
        want = set(a.only.split(','))
        files = [f for f in files if os.path.basename(f)[:-3] in want or os.path.basename(f) in want]
    if a.max_programs:
        files = files[:a.max_programs]
    t0 = time.time()
    progs, left = [], {}
    for f in files:
        p = Program(f, siq, work)
        if p.profile():
            progs.append(p)
        else:
            left[p.why] = left.get(p.why, 0) + 1
    print('programs: %d with something that did not run, of %d; left out: %s (%.0f s)' % (
        len(progs), len(files), ', '.join('%s %d' % kv for kv in sorted(left.items())), time.time() - t0), flush=True)
    if a.control:
        progs = control(progs, siq if not a.under else under, under, work)
        print('control: %d programs agree on every backend' % len(progs), flush=True)
    if not progs:
        return 1
    r = random.Random(a.seed)
    findings = os.path.join(work, 'findings')
    stats = {'variants': 0, 'spurious': 0, 'found': 0, 'sites': sum(len(p.sites) for p in progs)}
    first = None
    vd = os.path.join(work, 'v_%d' % os.getpid())
    os.makedirs(vd, exist_ok=True)

    def evaluate(job):
        """(program, edits, bytes, verdict): verdict `spurious`, `ok`, or the finding's (status, detail)."""
        k, p, text, edits = job
        d = os.path.join(vd, 'w%d' % k)
        os.makedirs(d, exist_ok=True)
        path = os.path.join(d, 'v.sq')
        open(path, 'wb').write(text)
        bad = None
        for backend in a.backends.split(','):
            if backend == 'interp':      # the interpreter of the compiler under test, optimizer on
                code, out, _ = sh([under, 'run', path], cwd=d, timeout=60)
            else:
                code, out = native(under, path, d)
            if code != 0 or out != p.expected:
                bad = (backend + ' ' + str(code), (out if code == 'build' else '')[:200])
                break
        if bad is not None:
            # a difference: is the variant itself equivalent? the oracle (the good compiler, no optimizer) must print the original's output
            c, o, _ = sh([siq, 'run', path, '--no-opt'], cwd=d, timeout=60)
            if c != 0 or o != p.expected:
                bad = 'spurious'
        shutil.rmtree(d, ignore_errors=True)
        return p, edits, text, bad or 'ok'

    made = 0
    import concurrent.futures
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        while stats['variants'] < a.variants and made < a.variants * 8:
            jobs = []
            for _ in range(a.jobs):
                p = r.choice(progs)
                text, edits = make_variant(p, r)
                made += 1
                if edits:
                    jobs.append((made, p, text, edits))
            for p, edits, text, verdict in ex.map(evaluate, jobs):
                if verdict == 'spurious':
                    stats['spurious'] += 1
                    continue
                if stats['variants'] >= a.variants:
                    break
                stats['variants'] += 1
                if verdict != 'ok':
                    stats['found'] += 1
                    if first is None:
                        first = stats['variants']
                    name = 'variant-%d-%s' % (stats['variants'], p.name)
                    os.makedirs(findings, exist_ok=True)
                    open(os.path.join(findings, name), 'wb').write(text)
                    with open(os.path.join(findings, 'findings.jsonl'), 'a', encoding='utf-8') as fh:
                        fh.write(json.dumps({'program': p.name, 'variant': stats['variants'], 'edits': edits, 'status': verdict[0],
                                             'detail': verdict[1]}) + '\n')
                    print('FINDING variant %d of %s: %s' % (stats['variants'], p.name, '; '.join(edits[:3]) + (' (+%d more)' % (len(edits) - 3) if len(edits) > 3 else '')), flush=True)
                    if a.stop:
                        stats['variants'] = a.variants
    print('variants %(variants)d spurious %(spurious)d findings %(found)d sites %(sites)d first_finding_at %(first)s seconds %(sec).0f' % dict(
        stats, first=first, sec=time.time() - t0), flush=True)
    if not a.keep:
        shutil.rmtree(vd, ignore_errors=True)
    return 0


if __name__ == '__main__':
    sys.exit(main())
