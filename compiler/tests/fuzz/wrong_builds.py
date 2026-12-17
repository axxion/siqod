#!/usr/bin/env python3
"""Compilers with one wrong edit, kept on disk, for `race.py` and `emi_corpus.py` (docs/fuzzing.md).

    python wrong_builds.py --seed PATH --work DIR m10,m13,d01 [--jobs 3]

Builds `selfhost/` with the edit of each named mutant (the names of `compiler/tests/tools/opt_mutants.py`, `m01` to `m28`, and the
four here, `d01` to `d04`) using the seed compiler PATH and leaves `DIR/NAME.exe` (`DIR/NAME` off Windows). Nothing in the repository
changes. The two of this file are in the code that cleans up after a branch that is never taken (jump threading through an empty
block, folding of a branch with one target): they do not belong to `opt_mutants.py`, whose mutants the exhaustive checks of the
rules must catch, and these are not rules.
"""
import argparse
import concurrent.futures
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, '..', 'tools'))
import opt_mutants as O  # noqa: E402

OWN = [
    ('d01', 'jump threading through an empty block does not pass the block\'s parameters on',
     [('opt.sq', 'out.push(if pos>=0{args[pos]}else{a})', 'out.push(a)')]),
    ('d02', 'a branch with one target and different arguments folded to its first edge',
     [('opt.sq', 'if t1==t2 and a1==a2{\nnew=some(sir.Term.TJump(t1,a1))', 'if t1==t2{\nnew=some(sir.Term.TJump(t1,a1))')]),
    ('d03', 'jump threading through an empty block passes on its first parameter only',
     [('opt.sq', 'out.push(if pos>=0{args[pos]}else{a})', 'out.push(if pos==0{args[pos]}else{a})')]),
    ('d04', 'a branch with one target and a different second argument folded to its first edge',
     [('opt.sq', 'if t1==t2 and a1==a2{\nnew=some(sir.Term.TJump(t1,a1))', 'if t1==t2 and (a1==a2 or (a1.len()>1 and a1[0]==a2[0])){\nnew=some(sir.Term.TJump(t1,a1))')]),
]


def build(job):
    seed, work, (name, what, edits) = job
    dst = os.path.join(work, 'src_' + name)
    shutil.rmtree(dst, ignore_errors=True)
    shutil.copytree(os.path.join(O.ROOT, 'selfhost'), dst, ignore=shutil.ignore_patterns('target'))
    for file, old, new in edits:
        path = os.path.join(dst, 'src', file)
        text = open(path, 'rb').read().decode('utf-8')
        if text.count(old) != 1:
            return name, 'the edit of %s matches %d times' % (file, text.count(old))
        open(path, 'wb').write(text.replace(old, new).encode('utf-8'))
    exe = os.path.join(work, name + ('.exe' if os.name == 'nt' else ''))
    r = subprocess.run([seed, 'build', '-o', exe], cwd=dst, capture_output=True)
    shutil.rmtree(dst, ignore_errors=True)
    return name, 'ok' if r.returncode == 0 else 'does not build: ' + (r.stdout + r.stderr).decode('utf-8', 'replace')[-300:]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--seed', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--jobs', type=int, default=3)
    ap.add_argument('names')
    a = ap.parse_args()
    os.makedirs(a.work, exist_ok=True)
    table = {m[0]: m for m in O.MUTANTS + OWN}
    jobs = [(os.path.abspath(a.seed), os.path.abspath(a.work), table[n]) for n in a.names.split(',')]
    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        for name, res in ex.map(build, jobs):
            print(name, res, flush=True)


if __name__ == '__main__':
    main()
