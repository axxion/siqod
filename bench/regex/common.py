"""Shared helpers of `bench/regex`: building and running the driver, peak memory of a child, the escape of the batch format."""
import os
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = ".exe" if os.name == "nt" else ""


def say(*a):
    """print that survives a console that cannot show every character."""
    text = " ".join(str(x) for x in a)
    sys.stdout.write(text.encode("ascii", "backslashreplace").decode("ascii") + "\n")
    sys.stdout.flush()


def escape(s):
    return s.replace("\\", "\\\\").replace("\n", "\\n").replace("\t", "\\t").replace("\r", "\\r")


def unescape(s):
    if "\\" not in s:
        return s
    out = []
    i = 0
    while i < len(s):
        c = s[i]
        if c == "\\" and i + 1 < len(s):
            e = s[i + 1]
            out.append("\n" if e == "n" else "\t" if e == "t" else "\r" if e == "r" else e)
            i += 2
        else:
            out.append(c)
            i += 1
    return "".join(out)


def find_siq(given=None):
    for cand in (given, os.environ.get("SIQ"), shutil.which("siq")):
        if cand and os.path.exists(cand):
            return cand
    sys.exit("no compiler: pass --siq PATH (or set SIQ)")


def build_driver(siq, outdir, name="driver", target=None):
    """Compiles `driver.sq` once into `outdir`; returns the path of the executable."""
    os.makedirs(outdir, exist_ok=True)
    exe = os.path.join(outdir, name + (EXT if target in (None, "windows") else ""))
    cmd = [siq, "build", os.path.join(HERE, "driver.sq"), "-o", exe]
    if target:
        cmd += ["--target", target]
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode != 0:
        sys.exit("the driver does not build:\n" + r.stdout + r.stderr)
    return exe


def peak_mib(p):
    """Peak working set of a finished child, in MiB (Windows only; on Linux `run_limited` reads ru_maxrss of the one child)."""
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


def run_limited(args, timeout, vmem_mib=None):
    """Runs a child with a wall-clock limit (and, on Linux, an address-space cap in MiB). Returns (status, seconds, peak MiB, stdout, stderr)
    where status is the exit code, or "timeout"."""
    if os.name == "nt":
        t0 = time.perf_counter()
        p = subprocess.Popen(args, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
        try:
            out, err = p.communicate(timeout=timeout)
        except subprocess.TimeoutExpired:
            p.kill()
            out, err = p.communicate()
            return "timeout", time.perf_counter() - t0, 0.0, out, err
        return p.returncode, time.perf_counter() - t0, peak_mib(p), out, err
    import threading

    # The address-space cap is set by a small program that execs the child (no `preexec_fn`: it is unsafe with threads, and a
    # newer Python refuses what the system refuses in it). Only Linux has a working `RLIMIT_AS`: macOS answers EINVAL.
    if vmem_mib and sys.platform.startswith("linux"):
        args = [sys.executable, "-I", "-c", "import os, resource, sys\nm = int(sys.argv[1]) << 20\nresource.setrlimit(resource.RLIMIT_AS, (m, m))\nos.execv(sys.argv[2], sys.argv[2:])", str(vmem_mib)] + list(args)

    with tempfile.TemporaryFile() as fo, tempfile.TemporaryFile() as fe:
        t0 = time.perf_counter()
        p = subprocess.Popen(args, stdout=fo, stderr=fe)
        timer = threading.Timer(timeout, p.kill)
        timer.start()
        _, st, ru = os.wait4(p.pid, 0)  # the resource usage of this child alone, not the largest of all children so far
        timer.cancel()
        secs = time.perf_counter() - t0
        p.returncode = 0  # the child is reaped here
        fo.seek(0)
        fe.seek(0)
        out, err = fo.read(), fe.read()
    if os.WIFSIGNALED(st) and os.WTERMSIG(st) == 9 and secs >= timeout:
        return "timeout", secs, 0.0, out, err
    code = os.WEXITSTATUS(st) if os.WIFEXITED(st) else -os.WTERMSIG(st)
    return code, secs, ru.ru_maxrss / (1048576.0 if sys.platform == "darwin" else 1024.0), out, err


BATCH_EXTRA = []  # more arguments of the driver in batch mode (fuzz.py --dfa sets ["dfa"])


def run_batch(driver, cases, workdir, timeout=300, extra=()):
    """cases: list of (pattern, text). Returns the driver's lines (one per case), or raises RuntimeError with the status."""
    path = os.path.join(workdir, "cases.txt")
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        for p, h in cases:
            f.write(escape(p) + "\t" + escape(h) + "\n")
    status, _, _, out, err = run_limited([driver, "batch", path] + list(extra) + list(BATCH_EXTRA), timeout)
    if status != 0:
        raise RuntimeError("driver status %s: %s" % (status, err.decode("utf-8", "replace")[:300]))
    lines = out.decode("utf-8").split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    lines = [x.rstrip("\r") for x in lines]
    if len(lines) != len(cases):
        raise RuntimeError("driver answered %d lines for %d cases" % (len(lines), len(cases)))
    return lines


def parse_line(line, ngroups):
    """The driver's line as None (the pattern does not compile) or the list of matches (byte start, byte end, [groups])."""
    if line == "E":
        return None
    fields = line.split("\t")
    assert fields[0] == "N", line
    out = []
    for f in fields[1:]:
        parts = f.split(",", 2 + max(ngroups - 1, 0) - 1) if ngroups > 1 else f.split(",")
        out.append((int(parts[0]), int(parts[1]), [unescape(g) for g in parts[2:]]))
    return out
