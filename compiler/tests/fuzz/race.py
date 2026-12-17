#!/usr/bin/env python3
"""How many seeds does it take to find a wrong build? (docs/fuzzing.md, the swarm and EMI measurements)

    python race.py --siq WRONG_COMPILER --work DIR [--start 1] [--max 500] [--chunk 40] [--backends interp-noopt,native] [--emi] [--all]

Runs `run.py` on chunks of `--chunk` seeds from `--start` and stops at the first chunk that has a finding of the kinds that
mean a wrong build (`mismatch`, `emi-mismatch`, `build-failure`, `emi-build-failure`, `law-violation`): the traps of the oracle and the
programs the generator got wrong are not findings. Prints one line `first FIRST_SEED_WITH_A_FINDING seeds_run N` or
`none seeds_run N`; with `--all` it does not stop at the first one and prints `first F seeds_run N finding_seeds K` (the number of
seeds with a finding: a rate, steadier than the seed of the first). `SIQ_FUZZ_SWARM=0` in the environment runs the fixed distribution of the generator instead of the swarm.
A wrong compiler is `opt_mutants.py`'s edit built with a seed (`siq build -o m.exe` in the copy of `selfhost/`).
"""
import argparse
import json
import os
import shutil
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
WRONG = {'mismatch', 'emi-mismatch', 'build-failure', 'law-violation'}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--start', type=int, default=1)
    ap.add_argument('--max', type=int, default=500)
    ap.add_argument('--chunk', type=int, default=40)
    ap.add_argument('--backends', default='interp-noopt,native')
    ap.add_argument('--jobs', type=int, default=4)
    ap.add_argument('--emi', action='store_true')
    ap.add_argument('--all', action='store_true')
    a = ap.parse_args()
    run = 0
    firsts, hit = None, set()
    while run < a.max:
        n = min(a.chunk, a.max - run)
        work = os.path.join(a.work, f"c{a.start + run}")
        shutil.rmtree(work, ignore_errors=True)
        cmd = [sys.executable, '-I', os.path.join(HERE, 'run.py'), '--siq', a.siq, '--work', work, '--seeds', str(a.start + run), str(n),
               '--backends', a.backends, '--jobs', str(a.jobs)]
        if a.emi:
            cmd.append('--emi')
        subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=dict(os.environ, PYTHONUTF8='1'))
        first = None
        f = os.path.join(work, 'findings', 'findings.jsonl')
        if os.path.exists(f):
            for line in open(f, encoding='utf8'):
                d = json.loads(line)
                k = d['kind']
                if k in WRONG or k.endswith('mismatch') or k.endswith('build-failure'):
                    first = d['seed'] if first is None else min(first, d['seed'])
                    hit.add(d['seed'])
        shutil.rmtree(work, ignore_errors=True)
        run += n
        if first is not None and firsts is None:
            firsts = first
        if first is not None and not a.all:
            print(f"first {first} seeds_run {run}")
            return 0
    if firsts is not None:
        print(f"first {firsts} seeds_run {run} finding_seeds {len(hit)}")
        return 0
    print(f"none seeds_run {run}")
    return 0


if __name__ == '__main__':
    sys.exit(main())
