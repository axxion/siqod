#!/usr/bin/env python3
"""Coverage-guided fuzzing of the compiler's front end (docs/fuzzing.md): `siq fuzz` on the blocks of `src/main.sq`.

    python run.py --siq PATH --work DIR [--blocks lexer,parser,typeck] [--time 600] [--selfhost DIR] [--seeds N] [--jobs 1]
                  [--inputs DIR]    (the inputs to replay instead of fuzzing: `--time 0`: every file of DIR once, and the edges they reach)

Copies this package to DIR, points its dependency at `--selfhost` (default `selfhost/` of this repository: give a scratch copy with a
planted fault to see whether the fuzzer finds it), puts the programs of `fuzz.rs`'s `program_seeds()` in the corpus of each block
(`typeck` gets the smallest `--typeck-seeds`, it takes seconds an input on the interpreter) and runs `siq fuzz BLOCK --time T`. Prints
the report line of each block, the crash (when there is one: the trap and the minimized input, kept in DIR/found/) and the seconds to it.
"""
import argparse
import os
import re
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import seeds as S  # noqa: E402

ROOT = os.path.abspath(os.path.join(HERE, '..', '..', '..', '..'))
CRASH = re.compile(r'fuzz "(\w+)": CRASH at exec (\d+) of (\d+) \((\d+) ms[^)]*\)')
REPORT = re.compile(r'fuzz "(\w+)": (\d+) execs, (\d+) edges, corpus (\d+).*?(no crash|CRASH.*)')


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--blocks', default='lexer,parser,typeck')
    ap.add_argument('--time', type=int, default=600)
    ap.add_argument('--selfhost', default=os.path.join(ROOT, 'selfhost'))
    ap.add_argument('--typeck-seeds', type=int, default=12)
    ap.add_argument('--jobs', type=int, default=1)
    ap.add_argument('--inputs', help='replay the files of this directory as the corpus (with --time 0)')
    ap.add_argument('--no-seeds', action='store_true')
    a = ap.parse_args()
    work = os.path.abspath(a.work)
    pkg = os.path.join(work, 'pkg')
    shutil.rmtree(pkg, ignore_errors=True)
    shutil.copytree(HERE, pkg, ignore=shutil.ignore_patterns('__pycache__', 'siq.lock', 'target', 'testdata'))
    toml = os.path.join(pkg, 'siq.toml')
    t = open(toml, encoding='utf-8').read().replace('path = "../../../../selfhost"', 'path = "%s"' % os.path.abspath(a.selfhost).replace('\\', '/'))
    open(toml, 'w', encoding='utf-8', newline='\n').write(t)
    env = dict(os.environ, SIQ_STD=os.path.join(ROOT, 'compiler', 'std'))
    r = subprocess.run([a.siq, 'lock', '--accept-caps'], cwd=pkg, capture_output=True, env=env)
    if r.returncode != 0:
        print('siq lock failed:', r.stderr.decode('utf-8', 'replace')[-400:])
        return 2
    corpus = S.program_seeds() if not a.no_seeds else []
    for block in a.blocks.split(','):
        d = os.path.join(pkg, 'src', 'testdata', 'fuzz', block)
        os.makedirs(d, exist_ok=True)
        if a.inputs:
            for f in sorted(os.listdir(a.inputs)):
                shutil.copy(os.path.join(a.inputs, f), os.path.join(d, f))
        else:
            use = sorted(corpus, key=len)[:a.typeck_seeds] if block == 'typeck' else corpus
            for i, data in enumerate(use):
                open(os.path.join(d, 'seed-%04d' % i), 'wb').write(data)
        cmd = [a.siq, 'fuzz', block, '--jobs', str(a.jobs), '--fuel', '4000000000']
        if a.time:
            cmd += ['--time', str(a.time)]
        else:
            cmd += ['--runs', '1', '--no-save']
        t0 = time.time()
        r = subprocess.run(cmd, cwd=pkg, capture_output=True, env=env)
        out = (r.stdout + r.stderr).decode('utf-8', 'replace')
        m = REPORT.search(out) or CRASH.search(out)
        print(m.group(0) if m else 'no report for %s: %s' % (block, out[-300:]), '| %.0f s' % (time.time() - t0), flush=True)
        for line in out.split('\n'):
            if line.startswith('  input:') or line.startswith('  index') or (line.startswith('  ') and 'out of bounds' in line):
                print(line, flush=True)
        crash = [f for f in os.listdir(d) if f.startswith('crash-')]
        if crash:
            found = os.path.join(work, 'found', block)
            os.makedirs(found, exist_ok=True)
            for f in crash:
                shutil.copy(os.path.join(d, f), found)
            print('  crash inputs kept in', found)
    return 0


if __name__ == '__main__':
    sys.exit(main())
