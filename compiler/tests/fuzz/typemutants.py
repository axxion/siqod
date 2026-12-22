#!/usr/bin/env python3
"""The trap-vocabulary progress test (9.26): type-level mutants of generated programs.

    python typemutants.py --siq PATH --work DIR --seeds FIRST COUNT [--jobs 4] [--per-seed 8] [--keep]
    python typemutants.py show SEED KIND N --siq PATH --work DIR     # the program of one mutant

A program of the generator (`gen.py`, and the annotated one of `contracts.py`, which has `requires` and effect lists) is damaged in one
place: two operands or arguments are swapped, a literal becomes one of another type, `mut` or `own` is dropped, a value is used again after
`own`, an effect or a `requires` is removed. The checker may refuse the mutant, and most are. A mutant it ACCEPTS must run to a value or to
one of the documented traps, on the interpreter and natively, and the two must agree: never a verifier failure, `unreachable`, an internal
message of the interpreter, a crash or a hang. A violation is kept in DIR/findings as `KIND-SEED-N.sq` with a line in `findings.jsonl`;
the exit status is 1 when there is one.
"""
import argparse
import concurrent.futures
import json
import os
import random
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)

# The first words of the documented traps (`siq topic`, design "Trap Vocabulary"). Anything else on an `error:` line of a running program is
# a finding.
TRAPS = re.compile(r'^(integer overflow|division by zero|index |slice|called `unwrap|unwrap|assertion failed|panic|requires #|ensures #|'
                   r'-?\d+ does not fit in |a float does not fit in |boom |out of memory|stack overflow|deadlock|shift by |bad buffer length|invalid character code|key not found|range |a task failed|'
                   r'invariant |decreases |attempt to|the |[a-z_]+\.[a-zA-Z_0-9.]+: )')
# A mutant may change what a loop waits for; a program that then does not end is the program's, not the compiler's.
LOOP = re.compile(r'^\s*while |^\s*w\d+ ')
BAD = re.compile(r'unreachable|verif|internal|cannot apply|not a function|panicked|segmentation|access violation|double free|use after', re.I)


def sh(cmd, cwd, timeout):
    try:
        p = subprocess.run(cmd, cwd=cwd, capture_output=True, timeout=timeout)
        return p.returncode, p.stdout.decode('utf-8', 'replace').replace('\r\n', '\n'), p.stderr.decode('utf-8', 'replace').replace('\r\n', '\n')
    except subprocess.TimeoutExpired:
        return 'timeout', '', ''


def lines_with(src, pattern):
    return [i for i, l in enumerate(src) if re.search(pattern, l)]


def edit(src, i, new):
    out = list(src)
    out[i] = new
    return '\n'.join(out)


def swap_operands(src, r):
    pat = r'\b([a-z_]\w*) (\+|-|\*|<<|>>|==|<|&|\|) ([a-z_]\w*|\d+|"[^"]*"|true|false)\b'
    names = [m for l in src for m in re.findall(r'\blet (?:mut )?([a-z]\w*)\b', l)]
    cands = lines_with(src, pat)
    if not cands or not names:
        return None
    i = r.choice(cands)
    m = r.choice(list(re.finditer(pat, src[i])))
    side = r.choice([1, 3])
    other = r.choice(names)
    l = src[i]
    return edit(src, i, l[:m.start(side)] + other + l[m.end(side):])


def swap_args(src, r):
    pat = r'\b[a-z_]\w*\(([^(),]+), ([^(),]+)\)'
    cands = [i for i in lines_with(src, pat) if not src[i].lstrip().startswith('fn ')]
    if not cands:
        return None
    i = r.choice(cands)
    m = r.choice(list(re.finditer(pat, src[i])))
    l = src[i]
    return edit(src, i, l[:m.start(1)] + m.group(2) + ', ' + m.group(1) + l[m.end(2):])


def retype_literal(src, r):
    pat = r'(?<![\w."\\{])\d+(?![\w."}])'
    cands = lines_with(src, pat)
    if not cands:
        return None
    i = r.choice(cands)
    m = r.choice(list(re.finditer(pat, src[i])))
    new = r.choice(['"7"', 'true', '1.5', "'a'", 'none', '[1]', '(1, 2)', '1.to[U8]()', '1.to[I32]()', 'some(1)', '()'])
    l = src[i]
    return edit(src, i, l[:m.start()] + new + l[m.end():])


def retype_annotation(src, r):
    pat = r'(?<=[:>] )(Int|Str|Bool|Float|U8|I32|U32|I64|U64|F32|Char)\b'
    cands = lines_with(src, pat)
    if not cands:
        return None
    i = r.choice(cands)
    m = r.choice(list(re.finditer(pat, src[i])))
    new = r.choice([t for t in ['Int', 'Str', 'Bool', 'Float', 'U8', 'I32', 'U32', 'U64', 'F32', 'Char'] if t != m.group(1)])
    l = src[i]
    return edit(src, i, l[:m.start(1)] + new + l[m.end(1):])


def drop_word(word):
    def f(src, r):
        cands = lines_with(src, r'\b%s ' % word)
        if not cands:
            return None
        i = r.choice(cands)
        m = r.choice(list(re.finditer(r'\b%s ' % word, src[i])))
        l = src[i]
        return edit(src, i, l[:m.start()] + l[m.end():])
    return f


def add_own(src, r):
    # pass a variable by `own` and leave the later uses of it where they are
    cands = [i for i in lines_with(src, r'\b[a-z_]\w*\([a-z]\w*[,)]') if not src[i].lstrip().startswith('fn ')]
    if not cands:
        return None
    i = r.choice(cands)
    m = r.choice(list(re.finditer(r'(\b[a-z_]\w*\()([a-z]\w*)(?=[,)])', src[i])))
    l = src[i]
    return edit(src, i, l[:m.start(2)] + 'own ' + l[m.start(2):])


def use_twice(src, r):
    cands = [i for i in lines_with(src, r'\bown \w+') if not src[i].lstrip().startswith('fn ') and not src[i].rstrip().endswith('{')]
    if not cands:
        return None
    i = r.choice(cands)
    again = re.sub(r'^(\s*)let (?:mut )?\w+', r'\1let _again', src[i])
    return '\n'.join(src[:i + 1] + [again] + src[i + 1:])


def drop_effect(src, r):
    pat = r' !(fs|net|env|proc|time|rand|stdio|io|alloc|async|panic|unsafe|ffi)\b'
    cands = lines_with(src, pat)
    if not cands:
        return None
    i = r.choice(cands)
    m = r.choice(list(re.finditer(pat, src[i])))
    l = src[i]
    return edit(src, i, l[:m.start()] + l[m.end():])


def drop_requires(src, r):
    cands = lines_with(src, r'^\s*requires ')
    if not cands:
        return None
    i = r.choice(cands)
    return '\n'.join(src[:i] + src[i + 1:])


KINDS = [('swap_operands', swap_operands), ('swap_args', swap_args), ('retype_literal', retype_literal),
         ('retype_annotation', retype_annotation), ('drop_mut', drop_word('mut')), ('drop_own', drop_word('own')), ('add_own', add_own),
         ('use_twice', use_twice), ('drop_effect', drop_effect), ('drop_requires', drop_requires)]


def base_program(a, seed):
    """The program of a seed: the generator's, and for every third seed the annotated one (requires, ensures, effect lists)."""
    from blocks import build_file
    text = build_file(seed, 1)
    if seed % 3 == 0:
        d = os.path.join(a.work, 'contracts-%d' % seed)
        os.makedirs(d, exist_ok=True)
        sh([sys.executable, os.path.join(HERE, 'contracts.py'), '--siq', a.siq, '--work', d, str(seed), '1'], HERE, 300)
        pos = os.path.join(d, 'pos.sq')
        if os.path.exists(pos):
            with open(pos, encoding='utf-8') as f:
                text = f.read()
    return text.split('\n')


def mutant(src, seed, kind, n):
    for name, f in KINDS:
        if name == kind:
            return f(src, random.Random('%d/%s/%d' % (seed, kind, n)))
    raise SystemExit('unknown kind ' + kind)


def judge(a, text, tag):
    """(verdict, detail). verdicts: refused, ran, or a finding."""
    path = os.path.join(a.work, tag + '.sq')
    exe = os.path.join(a.work, tag + ('.exe' if os.name == 'nt' else ''))
    with open(path, 'w', encoding='utf-8', newline='\n') as f:
        f.write(text)
    try:
        st, out, err = sh([a.siq, 'check', tag + '.sq'], a.work, 120)
        if st == 'timeout':
            return 'check-hang', ''
        if st == 1:
            code = re.search(r'error\[(E\d+)\]', err)
            if code:
                return 'refused', code.group(1)
        if st != 0:
            return 'check-crash', 'status %s %s' % (st, (err or out)[:300])
        st, out, err = sh([a.siq, 'run', tag + '.sq'], a.work, 120)
        trap = [l[7:] for l in err.split('\n') if l.startswith('error: ')]
        first = trap[0] if trap else ''
        if st == 'timeout':
            return 'run-hang', ''
        if st == 1 and re.search(r'error\[E\d+\]', err):
            # found only when the program is lowered: a refusal with a code is a refusal
            return 'refused', 'late ' + re.search(r'error\[(E\d+)\]', err).group(1)
        if st not in (0, 101) or (st == 101 and (not TRAPS.match(first) or BAD.search(first))):
            return 'run-outside-vocabulary', 'status %s %s | %s' % (st, first, err[-300:])
        bst, bout, berr = sh([a.siq, 'build', tag + '.sq', '-o', os.path.basename(exe)], a.work, 600)
        if bst != 0:
            if re.search(r'error\[E\d+\]', berr):
                return 'refused', 'build ' + re.search(r'error\[(E\d+)\]', berr).group(1)
            return 'build-failed', 'status %s %s' % (bst, (berr or bout)[:400])
        nst, nout, nerr = sh([exe], a.work, 120)
        nt = [l[7:] for l in nerr.split('\n') if l.startswith('error: ')]
        nfirst = nt[0] if nt else ''
        if nst == 'timeout':
            return 'native-hang', ''
        if nst not in (0, 101) or (nst == 101 and BAD.search(nfirst)):
            return 'native-crash', 'status %s %s' % (nst, nerr[:400])
        if (nst, nout, nfirst) != (st, out, first):
            return 'differs', 'interp %s %r vs native %s %r' % (st, first, nst, nfirst)
        return 'ran', str(st)
    finally:
        if not a.keep:
            for p in (path, exe):
                if os.path.exists(p):
                    os.remove(p)


def one_seed(a, seed):
    src = base_program(a, seed)
    r = random.Random(seed)
    kinds = [k for k, _ in KINDS]
    r.shuffle(kinds)
    res = []
    done = 0
    for kind in kinds:
        text = mutant(src, seed, kind, 0)
        if text is None:
            continue
        verdict, detail = judge(a, text, 'm%d_%s' % (seed, kind))
        if verdict == 'run-hang' and any(LOOP.match(x) or LOOP.match(y) for x, y in zip(src, text.split('\n')) if x != y):
            verdict = 'loops'
        res.append((seed, kind, verdict, detail, text if verdict not in ('refused', 'ran', 'loops') else None))
        done += 1
        if done >= a.per_seed:
            break
    return res


def main():
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument('show', nargs='*')
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--seeds', nargs=2, type=int)
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--per-seed', type=int, default=8)
    ap.add_argument('--keep', action='store_true')
    a = ap.parse_args()
    a.siq = os.path.abspath(a.siq)
    a.work = os.path.abspath(a.work)
    os.makedirs(os.path.join(a.work, 'findings'), exist_ok=True)
    if a.show:
        _, seed, kind, n = a.show
        sys.stdout.buffer.write(mutant(base_program(a, int(seed)), int(seed), kind, int(n)).encode('utf-8'))
        return 0
    first, count = a.seeds
    stats, codes, found = {}, {}, 0
    by_kind = {}
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex, open(os.path.join(a.work, 'findings', 'findings.jsonl'), 'a') as log:
        for res in ex.map(lambda s: one_seed(a, s), range(first, first + count)):
            for seed, kind, verdict, detail, text in res:
                stats[verdict] = stats.get(verdict, 0) + 1
                k = by_kind.setdefault(kind, [0, 0])
                k[0] += 1
                if verdict == 'refused':
                    codes[detail] = codes.get(detail, 0) + 1
                else:
                    k[1] += 1
                if text is not None:
                    found += 1
                    with open(os.path.join(a.work, 'findings', '%s-%d.sq' % (kind, seed)), 'w', encoding='utf-8', newline='\n') as f:
                        f.write(text)
                    log.write(json.dumps({'seed': seed, 'kind': kind, 'verdict': verdict, 'detail': detail}) + '\n')
                    log.flush()
    print('mutants %d: %s' % (sum(stats.values()), ', '.join('%s %d' % kv for kv in sorted(stats.items()))))
    print('by kind (mutants, accepted): ' + ', '.join('%s %d/%d' % (k, v[0], v[1]) for k, v in sorted(by_kind.items())))
    print('refused by code: ' + ', '.join('%s %d' % kv for kv in sorted(codes.items(), key=lambda x: -x[1])))
    return 1 if found else 0


if __name__ == '__main__':
    sys.exit(main())
