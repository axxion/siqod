"""`par_map` over short parts (`short_parts.sq`): the time of the call, what its first part waits, and how many threads were awake.

    python short_parts.py [--siq a/siq[,b/siq]] [--threads 1,2,4,8,24] [--parts 8,16,32,64] [--us 20,100,500]
                          [--idle 0,1000,3000] [--runs 20] [--reps 4]

The program is built once with each compiler of `--siq` (two or more to compare libraries: the rows of one configuration follow
each other, and the runs of all of them alternate). For each configuration (threads, parts, microseconds per part, idle
milliseconds before the call; a negative idle is a busy wait of that many microseconds) it is run `--runs` times in rounds
(every configuration once per round, so that a burst of load on the machine falls on all of them), each run making `--reps`
calls (a hot call is the second and later one of a run: the first one after the threads were made is not measured; with idle
time every call is measured). The table shows, over all calls: the least time of the call in microseconds and its median (the median
shows how often a call is not the best one), the time the first part waited to start (least), the last start (least), the most
threads awake at the first start, and the scaling efficiency of the least (time with the first thread count / (threads * time)).
Run it on a quiet machine (`(Get-CimInstance Win32_Processor).LoadPercentage` on Windows): the least is the best a call can do there.
"""

import os
import subprocess
import sys
import tempfile


def opt(name, default):
    if name in sys.argv:
        return sys.argv[sys.argv.index(name) + 1]
    return default


HERE = os.path.dirname(os.path.abspath(__file__))
sirs = opt("--siq", os.path.join(HERE, "..", "..", "bin", "siq")).split(",")
if os.name == "nt":
    sirs = [s if s.endswith(".exe") else s + ".exe" for s in sirs]
threads = [int(x) for x in opt("--threads", "1,2,4,8,24").split(",")]
parts = [int(x) for x in opt("--parts", "8,16,32,64").split(",")]
micros = [int(x) for x in opt("--us", "20,100,500").split(",")]
idles = [int(x) for x in opt("--idle", "0,1000,3000").split(",")]
runs = int(opt("--runs", "20"))
reps = int(opt("--reps", "4"))

work = tempfile.mkdtemp(prefix="siqod-short-parts-")
exes = []
for k, siq in enumerate(sirs):
    exe = os.path.join(work, f"short_parts{k}" + (".exe" if os.name == "nt" else ""))
    r = subprocess.run([siq, "build", os.path.join(HERE, "short_parts.sq"), "-o", exe], capture_output=True, text=True)
    if r.returncode:
        sys.exit(f"{siq} does not compile it: " + r.stderr.strip()[:300])
    exes.append(exe)

configs = [(i, n, u, t) for i in idles for n in parts for u in micros for t in threads]
best = {}
every = {}
for _ in range(runs):
    for cfg in configs:
        i, n, u, t = cfg
        for k, exe in enumerate(exes):
            env = dict(os.environ, SIQ_THREADS=str(t))
            p = subprocess.run([exe, str(n), str(u), str(i), str(reps)], capture_output=True, text=True, env=env)
            lines = [[int(x) for x in l.split()] for l in p.stdout.strip().splitlines()]
            if i <= 0:
                lines = lines[1:]
            for total, first, _median, last, awake in lines:
                b = best.setdefault((k,) + cfg, [10**9, 10**9, 10**9, 0])
                every.setdefault((k,) + cfg, []).append(total)
                b[0] = min(b[0], total)
                b[1] = min(b[1], first)
                b[2] = min(b[2], last)
                b[3] = max(b[3], awake)

print(f"{'build':>5} {'idle ms':>7} {'parts':>5} {'us':>4} {'thr':>3} {'call us':>8} {'median':>7} {'first us':>8} {'last us':>8} {'awake':>5} {'effic':>6}")
for cfg in configs:
    i, n, u, t = cfg
    for k in range(len(exes)):
        total, first, last, awake = best[(k,) + cfg]
        med = sorted(every[(k,) + cfg])[len(every[(k,) + cfg]) // 2]
        one = best[(k, i, n, u, threads[0])][0]
        print(f"{k:5} {i:7} {n:5} {u:4} {t:3} {total:8} {med:7} {first:8} {last:8} {awake:5} {one / (t * total):6.2f}")
