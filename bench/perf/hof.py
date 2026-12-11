"""9.93: higher-order library functions with a known closure, two compilers side by side.

    python hof.py --a path/to/siq-before --b path/to/siq-after [--runs N] [--flat] [name ...]

Programs are `hof/*.sq`. Each is built by both compilers and run interleaved (A B A B ...); the table has the
minimum wall time in milliseconds of N runs (default 15) and the ratio; the outputs must be equal.
`--flat` builds with the internal `--flat-lists`. Scratch files go to the directory of TMPDIR/TMP/TEMP.
"""
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
args = sys.argv[1:]
opts = {"--a": None, "--b": None, "--runs": "15"}
flat = "--flat" in args
if flat:
    args.remove("--flat")
for k in list(opts):
    if k in args:
        i = args.index(k)
        opts[k] = args[i + 1]
        del args[i:i + 2]
ext = ".exe" if os.name == "nt" else ""
names = args or sorted(f[:-3] for f in os.listdir(os.path.join(HERE, "hof")) if f.endswith(".sq"))
work = tempfile.mkdtemp(prefix="siqod-hof-")
print(f"{'program':14} {'A ms':>8} {'B ms':>8} {'A/B':>6}  size A / B")
for name in names:
    src = os.path.join(HERE, "hof", name + ".sq")
    exes = {}
    for label in ("a", "b"):
        exe = os.path.join(work, f"{name}_{label}{ext}")
        cmd = [opts["--" + label], "build", src, "-o", exe] + (["--flat-lists"] if flat else [])
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode:
            print(name, label, "does not compile:", (r.stdout + r.stderr).strip()[:300])
            sys.exit(1)
        exes[label] = exe
    best = {"a": 1e9, "b": 1e9}
    outs = {}
    for _ in range(int(opts["--runs"])):
        for label in ("a", "b"):
            t = time.perf_counter()
            p = subprocess.run([exes[label]], capture_output=True, text=True)
            best[label] = min(best[label], (time.perf_counter() - t) * 1000.0)
            outs[label] = p.stdout.strip()
    bad = "  OUTPUT DIFFERS" if outs["a"] != outs["b"] else ""
    print(f"{name:14} {best['a']:8.1f} {best['b']:8.1f} {best['a'] / best['b']:6.2f}  {os.path.getsize(exes['a'])} / {os.path.getsize(exes['b'])}{bad}")
shutil.rmtree(work, ignore_errors=True)
