#!/usr/bin/env python3
"""The weekly fuzz metrics line (docs/verification.md): one line to append by hand.

    python metrics.py --siq PATH --work DIR [--seeds 200] [--first 1] [--emi 100] [--backends interp-noopt,native,native-noopt]

Runs the generator for `--seeds` seeds from `--first` on every backend (`run.py`), then `--emi` seeds of EMI variants (`run.py
--emi`, each program against its equivalent variant on the same backend), and prints one line:

    DATE seeds=200 first=1 emi=100 backends=interp-noopt,native,native-noopt findings=0 generator_errors=0 seconds=412 swarm=1

`findings` are the lines of `findings.jsonl` that mean a wrong build (a backend differs from the interpreter, a build or an
EMI variant fails, a law of the program is violated); `generator_errors` the programs the generator got wrong (they do not
compile: a bug of the generator, not of the compiler). A deliberate trap of the oracle is neither. The run's own findings stay in
DIR/seeds and DIR/emi. Standard library only; `SIQ_FUZZ_SWARM=0` (the generator's fixed distribution) is shown as `swarm=0`.
"""
import argparse
import datetime
import json
import os
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
WRONG = ('mismatch', 'build-failure', 'law-violation')


def run(siq, work, first, count, backends, emi):
    cmd = [sys.executable, '-I', os.path.join(HERE, 'run.py'), '--siq', siq, '--work', work, '--seeds', str(first), str(count), '--backends', backends]
    if emi:
        cmd.append('--emi')
    subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, env=dict(os.environ, PYTHONUTF8='1'))
    found, errors = 0, 0
    f = os.path.join(work, 'findings', 'findings.jsonl')
    if os.path.exists(f):
        for line in open(f, encoding='utf8'):
            k = json.loads(line)['kind']
            if any(k.endswith(w) for w in WRONG):
                found += 1
            elif k == 'compile-error':
                errors += 1
    return found, errors


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--seeds', type=int, default=200)
    ap.add_argument('--first', type=int, default=1)
    ap.add_argument('--emi', type=int, default=100)
    ap.add_argument('--backends', default='interp-noopt,native,native-noopt')
    a = ap.parse_args()
    t0 = time.time()
    f1, e1 = run(a.siq, os.path.join(a.work, 'seeds'), a.first, a.seeds, a.backends, False)
    f2, e2 = (run(a.siq, os.path.join(a.work, 'emi'), a.first, a.emi, a.backends, True) if a.emi else (0, 0))
    print(f"{datetime.date.today().isoformat()} seeds={a.seeds} first={a.first} emi={a.emi} backends={a.backends} findings={f1 + f2} "
          f"generator_errors={e1 + e2} seconds={time.time() - t0:.0f} swarm={os.environ.get('SIQ_FUZZ_SWARM', '1')}")
    return 1 if f1 + f2 else 0


if __name__ == '__main__':
    sys.exit(main())
