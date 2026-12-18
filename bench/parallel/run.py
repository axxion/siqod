"""Speed-up of the data-parallel helpers of `std.task` with the number of threads.

    python run.py [--siq path/to/siq] [--threads 1,2,4,8] [--runs 5]

Each workload is compiled once, then run with SIQ_THREADS set to each count (`d` stands for the variable unset:
what a program does by default, where only the data-parallel helpers use the cores); the median of the runs is
reported with the speed-up against one thread. Every run must print the same output.
"""

import os
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
siq = os.path.join(HERE, "..", "..", "bin", "siq")
if "--siq" in sys.argv:
    siq = sys.argv[sys.argv.index("--siq") + 1]
if os.name == "nt" and not siq.endswith(".exe"):
    siq += ".exe"
counts = [1, 2, 4, 8]
if "--threads" in sys.argv:
    counts = [x if x == "d" else int(x) for x in sys.argv[sys.argv.index("--threads") + 1].split(",")]
runs = 5
if "--runs" in sys.argv:
    runs = int(sys.argv[sys.argv.index("--runs") + 1])

work = tempfile.mkdtemp(prefix="siqod-parallel-")
print(f"{'workload':10}" + "".join(f" {str(n) + ' thr':>16}" for n in counts))
failed = False
for name in sorted(f[:-3] for f in os.listdir(HERE) if f.endswith(".sq") and f != "short_parts.sq"):  # that one prints times: short_parts.py
    exe = os.path.join(work, name + (".exe" if os.name == "nt" else ""))
    r = subprocess.run([siq, "build", os.path.join(HERE, name + ".sq"), "-o", exe], capture_output=True, text=True)
    if r.returncode:
        print(name, "does not compile:", r.stderr.strip()[:200])
        failed = True
        continue
    medians, outs = [], set()
    for n in counts:
        env = dict(os.environ, SIQ_THREADS=str(n))
        if n == "d":
            env.pop("SIQ_THREADS", None)
        times = []
        for _ in range(runs):
            t = time.perf_counter()
            p = subprocess.run([exe], capture_output=True, text=True, env=env)
            times.append(time.perf_counter() - t)
            outs.add(p.stdout.strip())
            failed |= p.returncode != 0
        medians.append(statistics.median(times))
    cells = "".join(f" {m:7.3f}s {medians[0] / m:5.2f}x" for m in medians)
    note = "" if len(outs) == 1 else "  OUTPUT DIFFERS"
    failed |= len(outs) != 1
    print(f"{name:10}{cells}{note}", flush=True)
sys.exit(1 if failed else 0)
