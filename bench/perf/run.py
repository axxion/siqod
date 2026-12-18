"""Native Siqod against Python on small workloads.

    python run.py [--siq path/to/siq]

Each workload exists as `<name>.sq` and `<name>.py` and must print the same output. The
best of three runs is reported; the Siqod program is compiled first (not timed).
"""

import os
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
siq = os.path.join(HERE, "..", "..", "compiler", "target", "release", "siq")
if "--siq" in sys.argv:
    siq = sys.argv[sys.argv.index("--siq") + 1]
if os.name == "nt" and not siq.endswith(".exe"):
    siq += ".exe"


def best(cmd):
    times, out = [], ""
    for _ in range(3):
        t = time.perf_counter()
        r = subprocess.run(cmd, capture_output=True, text=True)
        times.append(time.perf_counter() - t)
        out = r.stdout.strip()
    return min(times), out


work = tempfile.mkdtemp(prefix="siqod-perf-")
print(f"{'workload':10} {'siqod':>8} {'python':>8} {'speedup':>8}")
failed = False
for name in sorted(f[:-3] for f in os.listdir(HERE) if f.endswith(".sq")):
    exe = os.path.join(work, name + (".exe" if os.name == "nt" else ""))
    r = subprocess.run([siq, "build", os.path.join(HERE, name + ".sq"), "-o", exe], capture_output=True, text=True)
    if r.returncode:
        print(name, "does not compile:", r.stderr.strip()[:200])
        failed = True
        continue
    ts, so = best([exe])
    tp, po = best([sys.executable, os.path.join(HERE, name + ".py")])
    note = "" if so == po else "  OUTPUT DIFFERS"
    failed |= so != po
    print(f"{name:10} {ts:7.3f}s {tp:7.3f}s {tp / ts:7.1f}x{note}")
sys.exit(1 if failed else 0)
