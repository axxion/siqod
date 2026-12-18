"""The ten programs of an outside run, as written (no tuning), against idiomatic std-only Rust.

    python run.py [--siq path/to/siq] [--runs N] [--div D] [--only a,b] [--no-rust] [--md out.md]

`NAME.sq` is built with `siq build`, `NAME.rs` with `rustc -O` (skipped, with a line, when `rustc` is not on the path or with `--no-rust`).
The programs run interleaved (A B A B ...), N rounds (default 5); the table has the minimum wall time in milliseconds, the peak working set in
MiB where the operating system says it (Windows, Linux), and the ratio Siqod / Rust of the minima. Output must be equal, else the row says so.
`--div D` divides the size of the programs that take a count (not `fannkuch_redux` and `binary_trees`, whose argument is a depth).
Nothing is downloaded; scratch files go to a temporary directory that is removed.
"""
import argparse
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = ".exe" if os.name == "nt" else ""
# name, size of the run, whether `--div` applies
PROGRAMS = [
    ("regex_redux", 10000000, True), ("nbody", 19000000, True), ("reverse_complement", 140000000, True),
    ("spectral_norm", 4500, True), ("k_nucleotide", 140000000, True), ("pidigits", 36000, True), ("fasta", 20000000, True),
    ("fannkuch_redux", 10, False), ("mandelbrot", 3000, True), ("binary_trees", 16, False),
]


def peak_mib(p, ru):
    if os.name != "nt":
        return ru.ru_maxrss / (1048576.0 if sys.platform == "darwin" else 1024.0)
    import ctypes
    from ctypes import wintypes

    class C(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("PageFaultCount", wintypes.DWORD), ("PeakWorkingSetSize", ctypes.c_size_t),
                    ("WorkingSetSize", ctypes.c_size_t), ("QuotaPeakPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaPagedPoolUsage", ctypes.c_size_t), ("QuotaPeakNonPagedPoolUsage", ctypes.c_size_t),
                    ("QuotaNonPagedPoolUsage", ctypes.c_size_t), ("PagefileUsage", ctypes.c_size_t),
                    ("PeakPagefileUsage", ctypes.c_size_t)]

    c = C()
    c.cb = ctypes.sizeof(C)
    ctypes.windll.psapi.GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(C), wintypes.DWORD]
    ctypes.windll.psapi.GetProcessMemoryInfo(wintypes.HANDLE(int(p._handle)), ctypes.byref(c), c.cb)
    return c.PeakWorkingSetSize / 1048576.0


def run_once(exe, arg):
    t0 = time.perf_counter()
    if os.name == "nt":
        p = subprocess.Popen([exe, arg], stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        out, _ = p.communicate()
        ms = (time.perf_counter() - t0) * 1000
        return ms, peak_mib(p, None), out
    # One child, one `wait4`: the rusage that it returns is that of this child alone. `getrusage(RUSAGE_CHILDREN)` is the largest of
    # every child waited for so far, so from the second program on it showed the peak of the biggest one before it (163.9 MiB for all ten).
    # On Linux the figure has a floor of the harness's own image (about 10 MiB), which the child holds until it executes.
    p = subprocess.Popen([exe, arg], stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
    out = p.stdout.read()
    _, status, ru = os.wait4(p.pid, 0)
    ms = (time.perf_counter() - t0) * 1000
    p.stdout.close()
    p.returncode = os.waitstatus_to_exitcode(status)
    return ms, peak_mib(p, ru), out


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", default=shutil.which("siq") or "siq")
    ap.add_argument("--runs", type=int, default=5)
    ap.add_argument("--div", type=int, default=1)
    ap.add_argument("--only", default="")
    ap.add_argument("--no-rust", action="store_true")
    ap.add_argument("--md", default="")
    a = ap.parse_args()
    only = set(x for x in a.only.split(",") if x)
    have_rust = not a.no_rust and shutil.which("rustc") is not None
    if not have_rust:
        print("rustc is not available: no Rust column")
    tmp = tempfile.mkdtemp(prefix="aiw-")
    rows = []
    try:
        for name, size, scalable in PROGRAMS:
            if only and name not in only:
                continue
            arg = str(max(1, size // a.div) if scalable else size)
            sq = os.path.join(tmp, name + "_sq" + EXT)
            r = subprocess.run([a.siq, "build", os.path.join(HERE, name + ".sq"), "-o", sq], capture_output=True, text=True)
            if r.returncode != 0:
                print(name, "siq build failed:", r.stdout[-300:], r.stderr[-300:])
                continue
            rs = None
            if have_rust:
                rs = os.path.join(tmp, name + "_rs" + EXT)
                r = subprocess.run(["rustc", "-O", "-o", rs, os.path.join(HERE, name + ".rs")], capture_output=True, text=True)
                if r.returncode != 0:
                    print(name, "rustc failed:", r.stderr[-300:])
                    rs = None
            ts, tr, ms_, mr = [], [], 0.0, 0.0
            same = True
            for _ in range(a.runs):
                t, m, o1 = run_once(sq, arg)
                ts.append(t)
                ms_ = max(ms_, m)
                if rs:
                    t2, m2, o2 = run_once(rs, arg)
                    tr.append(t2)
                    mr = max(mr, m2)
                    same = same and o1.replace(b"\r\n", b"\n").strip() == o2.replace(b"\r\n", b"\n").strip()
            rows.append((name, arg, min(ts), min(tr) if tr else None, ms_, mr, same))
            print(rows[-1], flush=True)
    finally:
        shutil.rmtree(tmp, ignore_errors=True)
    lines = ["| program | N | Siqod ms | Rust ms | Siqod/Rust | peak MiB Siqod / Rust | output |", "|---|---:|---:|---:|---:|---:|---|"]
    for name, arg, s, r, ms_, mr, same in rows:
        ratio = "%.2fx" % (s / r) if r else "-"
        lines.append("| %s | %s | %.1f | %s | %s | %.1f / %s | %s |" % (name, arg, s, "%.1f" % r if r else "-", ratio, ms_, "%.1f" % mr if r else "-", "equal" if same else "DIFFERENT"))
    text = "\n".join(lines)
    print(text)
    if a.md:
        with open(a.md, "w") as f:
            f.write(text + "\n")


if __name__ == "__main__":
    main()
