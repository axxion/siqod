"""Scaled workloads (0.5-3 s each): Siqod against Rust -O, Node and Python.

    python scaled.py [--siq path/to/siq] [--runs N] [name ...]

`scaled/<name>.sq` is compiled natively; `<name>.rs` (rustc -O), `<name>.js` (node) and `<name>.py` are
run when they exist and the tool is installed. `scaled/empty.*` measures the start of an empty program in each
system and its median is subtracted from the others. Medians of N runs (default 5; a slow Python run is
repeated at most 3 times) are printed in seconds, with the ratio to Rust.
"""

import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
SC = os.path.join(HERE, "scaled")
siq = os.path.join(HERE, "..", "..", "compiler", "target", "release", "siq")
runs = 5
args = sys.argv[1:]
if "--siq" in args:
    i = args.index("--siq")
    siq = args[i + 1]
    del args[i:i + 2]
if "--runs" in args:
    i = args.index("--runs")
    runs = int(args[i + 1])
    del args[i:i + 2]
if os.name == "nt" and not siq.endswith(".exe"):
    siq += ".exe"
exe_ext = ".exe" if os.name == "nt" else ""
rustc, node = shutil.which("rustc"), shutil.which("node")


def median(cmd, limit):
    times, out = [], ""
    for _ in range(limit):
        t = time.perf_counter()
        r = subprocess.run(cmd, capture_output=True, text=True)
        times.append(time.perf_counter() - t)
        out = r.stdout.strip()
        if limit > 3 and times[0] > 5:
            break
    return statistics.median(times), out


work = tempfile.mkdtemp(prefix="siqod-scaled-")


def prepare(name):
    """The commands per system for a workload; compiles Siqod and Rust."""
    cmds = {}
    exe = os.path.join(work, name + exe_ext)
    r = subprocess.run([siq, "build", os.path.join(SC, name + ".sq"), "-o", exe], capture_output=True, text=True)
    if r.returncode:
        print(name, "does not compile:", (r.stdout + r.stderr).strip()[:300])
        return None
    cmds["siqod"] = [exe]
    if rustc and os.path.exists(os.path.join(SC, name + ".rs")):
        rexe = os.path.join(work, name + "_rs" + exe_ext)
        r = subprocess.run([rustc, "-O", "-C", "opt-level=3", "-o", rexe, os.path.join(SC, name + ".rs")], capture_output=True, text=True)
        if r.returncode == 0:
            cmds["rust"] = [rexe]
    if node and os.path.exists(os.path.join(SC, name + ".js")):
        cmds["node"] = [node, os.path.join(SC, name + ".js")]
    if os.path.exists(os.path.join(SC, name + ".py")):
        cmds["python"] = [sys.executable, os.path.join(SC, name + ".py")]
    return cmds


systems = ["siqod", "rust", "node", "python"]
base = {}
cmds = prepare("empty")
for s in systems:
    if s in cmds:
        base[s] = median(cmds[s], runs)[0]
print("process start (ms): " + ", ".join(f"{s} {base[s] * 1000:.0f}" for s in base))
names = args or sorted(f[:-3] for f in os.listdir(SC) if f.endswith(".sq") and f != "empty.sq")
print(f"{'workload':8}" + "".join(f"{s:>9}" for s in systems) + f"{'siqod/rust':>12}")
failed = False
for name in names:
    cmds = prepare(name)
    if cmds is None:
        failed = True
        continue
    res, outs = {}, {}
    for s in systems:
        if s in cmds:
            t, outs[s] = median(cmds[s], runs if s != "python" else min(runs, 3))
            res[s] = max(t - base.get(s, 0), 0.0)
    bad = any(outs[s] != outs["siqod"] for s in outs)
    failed |= bad
    ratio = f"{res['siqod'] / res['rust']:.1f}x" if "rust" in res and res["rust"] > 0 else "-"
    print(f"{name:8}" + "".join(f"{res[s]:8.3f}s" if s in res else f"{'-':>9}" for s in systems) + f"{ratio:>12}" + ("  OUTPUT DIFFERS" if bad else ""))
shutil.rmtree(work, ignore_errors=True)
sys.exit(1 if failed else 0)
