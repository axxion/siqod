"""Flat storage of structs in lists (9.20, stage S0): boxed `List[Struct]`, the hand-flat bound and Rust.

    python flat.py [--siq path/to/siq] [--runs N] [name ...]

Workloads in `flat/` (and `float/nbody`): `<name>.sq` is the program as a user writes it (a `List` of structs, one heap
object per element), `<name>_flat.sq` is the same program written by hand on `Buf`s (the upper bound of a flat
layout, not what a compiler would generate), `<name>.rs` is the Rust twin (`rustc -O`). All must print the same
line (`particles` also has `<name>_ptr.sq`, the same slots through a `Ptr`, the machine bound). `lists` is `<name>.sq` built with the internal
`--flat-lists` (9.20 S1b): the same program as `boxed`, the rows of the list stored in the list. The systems are run interleaved (A B C A B C ...), N rounds (default 9); the table has the minimum and
the median of the wall time in milliseconds and the peak working set in MiB (Windows only), then the ratios
of the minima to Rust.
"""

import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
FL = os.path.join(HERE, "flat")
siq = os.path.join(HERE, "..", "..", "compiler", "target", "release", "siq")
runs = 9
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
ext = ".exe" if os.name == "nt" else ""


def peak_mib(p):
    """Peak working set of a finished child, if the platform can say."""
    if os.name != "nt":
        return 0.0
    import ctypes
    from ctypes import wintypes

    class C(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD),
                    ("PeakWorkingSetSize", ctypes.c_size_t), ("WorkingSetSize", ctypes.c_size_t),
                    ("QuotaPeakPagedPoolUsage", ctypes.c_size_t), ("QuotaPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t), ("QuotaNonPagedPoolUsage", ctypes.c_size_t),
                    ("PagefileUsage", ctypes.c_size_t), ("PeakPagefileUsage", ctypes.c_size_t)]

    c = C()
    c.cb = ctypes.sizeof(C)
    ok = ctypes.windll.psapi.GetProcessMemoryInfo(wintypes.HANDLE(int(p._handle)), ctypes.byref(c), c.cb)
    return c.PeakWorkingSetSize / 1048576.0 if ok else 0.0


def once(cmd):
    t = time.perf_counter()
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    out, _ = p.communicate()
    dt = time.perf_counter() - t
    return dt * 1000.0, peak_mib(p), out.strip()


work = tempfile.mkdtemp(prefix="siqod-flat-")
names = args or ["sort_structs", "nbody", "rows", "particles", "log_rows"]
print(f"{'workload':14} {'system':8} {'min ms':>8} {'median':>8} {'MiB':>7} {'vs Rust':>8}")
failed = False
for name in names:
    src = os.path.join(HERE, "float" if name == "nbody" else "flat")
    progs = {}
    for label, f, kind in (("boxed", name + ".sq", "siq"), ("lists", name + ".sq", "siq-flat"), ("flat", name + "_flat.sq", "siq"), ("ptr", name + "_ptr.sq", "siq"), ("rust", name + ".rs", "rs")):
        path = os.path.join(src, f)
        if name == "nbody" and label == "flat":
            path = os.path.join(FL, "nbody_flat.sq")
        if not os.path.exists(path):
            continue
        exe = os.path.join(work, name + "_" + label + ext)
        if kind == "siq":
            cmd = [siq, "build", path, "-o", exe]
        elif kind == "siq-flat":
            cmd = [siq, "build", path, "-o", exe, "--flat-lists"]
        elif shutil.which("rustc"):
            cmd = ["rustc", "-O", "-C", "opt-level=3", "-o", exe, path]
        else:
            continue
        r = subprocess.run(cmd, capture_output=True, text=True)
        if r.returncode:
            print(name, label, "does not compile:", (r.stdout + r.stderr).strip()[:300])
            failed = True
            continue
        progs[label] = exe
    res = {k: [] for k in progs}
    mem = {k: 0.0 for k in progs}
    outs = {}
    for _ in range(runs):
        for k, exe in progs.items():
            ms, mb, out = once([exe])
            res[k].append(ms)
            mem[k] = max(mem[k], mb)
            outs[k] = out
    bad = len(set(outs.values())) > 1
    failed |= bad
    base = min(res["rust"]) if "rust" in res else None
    for k in progs:
        ratio = f"{min(res[k]) / base:.2f}x" if base else "-"
        print(f"{name:14} {k:8} {min(res[k]):8.1f} {statistics.median(res[k]):8.1f} {mem[k]:7.1f} {ratio:>8}" + ("  OUTPUT DIFFERS" if bad else ""))
shutil.rmtree(work, ignore_errors=True)
sys.exit(1 if failed else 0)
