#!/usr/bin/env python3
"""The black-box baseline for `run.py`: what `compiler/tests/fuzz.rs` does to the front end, for a fixed time.

    python blackbox.py --siq PATH --work DIR [--time 600] [--seed 1] [--jobs 4]

Makes mutants of the programs of `seeds.program_seeds()` (a port of `fuzz.rs`'s `mutate`, so a distribution, not the same bytes: the
Rust program draws from its own generator) and sends batches of 20 to `siq check --brief` and `siq fmt` as `fuzz_compiler` does
(a process, a batch of files, status other than 0 and 1 is a finding), for `--time` seconds, `--jobs` batches at a time. The inputs
are kept in DIR/inputs; `python run.py --inputs DIR/inputs --time 0` then replays them in the coverage harness, so both fuzzers are
counted with the same edge counters. Prints the number of inputs and findings.
"""
import argparse
import concurrent.futures
import os
import random
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import seeds as S  # noqa: E402


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--siq', required=True)
    ap.add_argument('--work', required=True)
    ap.add_argument('--time', type=int, default=600)
    ap.add_argument('--seed', type=int, default=1)
    ap.add_argument('--jobs', type=int, default=4)
    a = ap.parse_args()
    work = os.path.abspath(a.work)
    inputs = os.path.join(work, 'inputs')
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(inputs)
    seeds = S.program_seeds()
    rng = random.Random(a.seed)
    stop = time.time() + a.time
    counter = [0]
    findings = []

    def batch(k):
        d = os.path.join(work, 'b%d' % k)
        os.makedirs(d)
        names = []
        for j in range(20):
            data = S.mutate(rng, rng.choice(seeds), seeds)
            n = 'm%d_%d.sq' % (k, j)
            open(os.path.join(d, n), 'wb').write(data)
            open(os.path.join(inputs, n[:-3]), 'wb').write(data)      # no `.sq`: the files must not be modules of the harness package
            names.append(os.path.join(d, n))
        for cmd in (['check', '--brief'], ['fmt']):
            try:
                r = subprocess.run([a.siq] + cmd + names, capture_output=True, timeout=120, stdin=subprocess.DEVNULL)
                if r.returncode not in (0, 1):
                    for n in names:
                        r1 = subprocess.run([a.siq] + cmd + [n], capture_output=True, timeout=60, stdin=subprocess.DEVNULL)
                        if r1.returncode not in (0, 1) and not (r1.returncode == 2 and b'cannot' in r1.stderr):
                            findings.append((n, cmd[0], r1.returncode))
            except subprocess.TimeoutExpired:
                findings.append((names[0], cmd[0], 'timeout'))
        shutil.rmtree(d, ignore_errors=True)
        counter[0] += 20

    with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
        k = 0
        pending = set()
        while time.time() < stop:
            while len(pending) < a.jobs and time.time() < stop:
                pending.add(ex.submit(batch, k))
                k += 1
            done, pending = concurrent.futures.wait(pending, return_when=concurrent.futures.FIRST_COMPLETED)
        concurrent.futures.wait(pending)
    print('black box: %d inputs in %d s, %d findings' % (counter[0], a.time, len(findings)))
    for f in findings[:5]:
        print('  finding', f)
    return 0


if __name__ == '__main__':
    sys.exit(main())
