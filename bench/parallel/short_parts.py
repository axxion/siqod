"""`par_map` over short parts (`short_parts.sq`): the time of the call, what its first part waits, and how many threads were awake.

    python short_parts.py [--siq path/to/siq] [--threads 1,2,4,8,24] [--parts 8,16,32,64] [--us 20,100,500]
                          [--idle 0,1000,3000] [--runs 20] [--reps 4]

The program is built once. For each configuration (threads, parts, microseconds per part, idle milliseconds before the call) it is
run `--runs` times in rounds (every configuration once per round, so that a burst of load on the machine falls on all of them),
each run making `--reps` calls (a hot call is the second and later one of a run: the first one after the threads were
made is not measured; with idle time every call is measured). The table shows the minimum over all calls of: the time of the call (us; the median beside it shows how often a call is not the best one),
the time its first part waited to start (us), the last start (us), the most threads awake at the first start, and the scaling
efficiency (time with one thread / (threads * time)). Run it on a quiet machine: the minimum is the best a call can do there.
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
siq = opt("--siq", os.path.join(HERE, "..", "..", "bin", "siq"))
if os.name == "nt" and not siq.endswith(".exe"):
    siq += ".exe"
threads = [int(x) for x in opt("--threads", "1,2,4,8,24").split(",")]
parts = [int(x) for x in opt("--parts", "8,16,32,64").split(",")]
micros = [int(x) for x in opt("--us", "20,100,500").split(",")]
idles = [int(x) for x in opt("--idle", "0,1000,3000").split(",")]
runs = int(opt("--runs", "20"))
reps = int(opt("--reps", "4"))

work = tempfile.mkdtemp(prefix="siqod-short-parts-")
exe = os.path.join(work, "short_parts" + (".exe" if os.name == "nt" else ""))
r = subprocess.run([siq, "build", os.path.join(HERE, "short_parts.sq"), "-o", exe], capture_output=True, text=True)
if r.returncode:
    sys.exit("does not compile: " + r.stderr.strip()[:300])

configs = [(i, n, u, t) for i in idles for n in parts for u in micros for t in threads]
best = {}
every = {}
for _ in range(runs):
    for (i, n, u, t) in configs:
        env = dict(os.environ, SIQ_THREADS=str(t))
        p = subprocess.run([exe, str(n), str(u), str(i), str(reps)], capture_output=True, text=True, env=env)
        lines = [[int(x) for x in l.split()] for l in p.stdout.strip().splitlines()]
        if i <= 0:
            lines = lines[1:]
        for total, first, _median, last, awake in lines:
            b = best.setdefault((i, n, u, t), [10**9, 10**9, 10**9, 0])
            every.setdefault((i, n, u, t), []).append(total)
            b[0] = min(b[0], total)
            b[1] = min(b[1], first)
            b[2] = min(b[2], last)
            b[3] = max(b[3], awake)

print(f"{'idle ms':>7} {'parts':>5} {'us':>4} {'thr':>3} {'call us':>8} {'median':>7} {'first us':>8} {'last us':>8} {'awake':>5} {'effic':>6}")
for (i, n, u, t) in configs:
    total, first, last, awake = best[(i, n, u, t)]
    one = best[(i, n, u, threads[0])][0]
    print(f"{i:7} {n:5} {u:4} {t:3} {total:8} {sorted(every[(i, n, u, t)])[len(every[(i, n, u, t)]) // 2]:7} {first:8} {last:8} {awake:5} {one / (t * total):6.2f}")
