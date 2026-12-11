#!/usr/bin/env python3
"""A/B self-compile timing of the Siqod compiler (9.330).

    python bench/compile/ab.py [-n RUNS] [--tree DIR] [--scratch DIR] NAME=SIQ [NAME=SIQ ...]

A name ending in "!" runs without `--time-passes` (a compiler older than 9.330). Each SIQ is a compiler executable. Every run is `SIQ build -o OUT --time-passes` in the one source tree DIR (default selfhost/ of this
repository), the compilers interleaved (A B A B ...) so that load on a shared machine hits all of them alike. Give the same executable
twice under two names (an A/A pair) to see the noise. Prints, per compiler: the minimum and median wall time, the CPU time of the minimum
run, the sha256 of the output (the outputs of one tree must be the same bytes), and the phase table of the run with the minimum wall time
(taken from `--time-passes`: compilers older than 9.330 have none, their table is empty). With `--table` it also prints the tables
side by side by stage (milliseconds of the minimum run).

Instructions retired are not counted here (Windows gives none: see `siq profile --json`, 9.65; on Linux run this under `perf stat`).
Nothing is written outside --scratch.
"""
import argparse, hashlib, os, re, statistics, subprocess, sys, time, shutil


def run(siq, tree, out, timed):
    t0 = time.perf_counter()
    p = subprocess.run([siq, "build"] + (["--time-passes"] if timed else []) + ["-o", out], cwd=tree, capture_output=True, text=True)
    wall = time.perf_counter() - t0
    if p.returncode != 0:
        sys.exit("build failed with %s:\n%s" % (siq, p.stderr[-2000:]))
    table = {}
    for line in p.stderr.splitlines():
        m = re.match(r"\s{2}(.+?)\s+([0-9.]+) ms\s+([0-9.]+) %", line)
        if m:
            table[m.group(1)] = float(m.group(2))
        m = re.match(r"\s{2}total\s+([0-9.]+) ms", line)
        if m:
            table["total"] = float(m.group(1))
        m = re.match(r"\s{2}(.+?): (\d+)$", line)
        if m:
            table[m.group(1)] = float(m.group(2))
    with open(out, "rb") as f:
        digest = hashlib.sha256(f.read()).hexdigest()
    return wall, digest, table


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("-n", type=int, default=5)
    ap.add_argument("--tree", default=os.path.join(os.path.dirname(__file__), "..", "..", "selfhost"))
    ap.add_argument("--scratch", required=True)
    ap.add_argument("--table", action="store_true")
    ap.add_argument("compilers", nargs="+")
    a = ap.parse_args()
    os.makedirs(a.scratch, exist_ok=True)
    comps = []
    for c in a.compilers:
        name, _, path = c.partition("=")
        comps.append((name, path))
    res = {name: [] for name, _ in comps}
    for i in range(a.n):
        for name, path in comps:
            out = os.path.join(a.scratch, "out-%s.exe" % name)
            res[name].append(run(path, a.tree, out, not name.endswith("!")))
            print("run %d %-10s %.2f s" % (i + 1, name, res[name][-1][0]), file=sys.stderr, flush=True)
    best = {}
    for name, _ in comps:
        runs = res[name]
        walls = [r[0] for r in runs]
        k = walls.index(min(walls))
        best[name] = runs[k]
        digests = set(r[1] for r in runs)
        print("%-10s min %.2f s  median %.2f s  runs %s  sha256 %s%s" % (
            name, min(walls), statistics.median(walls), " ".join("%.1f" % w for w in walls),
            runs[k][1][:16], "" if len(digests) == 1 else "  (OUTPUT DIFFERS BETWEEN RUNS)"))
    if a.table:
        keys = []
        for name, _ in comps:
            for k in best[name][2]:
                if k not in keys:
                    keys.append(k)
        print("%-34s" % "stage (ms, run of the minimum)" + "".join("%12s" % n for n, _ in comps))
        for k in keys:
            print("%-34s" % k + "".join("%12.1f" % best[n][2].get(k, 0.0) for n, _ in comps))


main()
