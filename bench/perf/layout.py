"""A measurement harness that layout noise cannot fool (items 9.192 and 9.314 of docs/tasks.md).

    python layout.py [--siq A] [--siq-b B] [--suite scaled,float,gaps,beat-rust,perf | FILE.sq | DIR ...] [--only a,b]
                     [--seeds K] [--seed-base N] [--runs R] [--axes code,stack,heap,all] [--div D] [--cpu N | --no-pin]
                     [--metric auto|ms|cycles] [--per-seed] [--env-a K=V,..] [--env-b K=V,..] [--run-env K=V,..] [--args X,..]
                     [--grid F1,F2] [--md out.md] [--smoke] [--list]
    python layout.py --agree run1.md run2.md [run3.md ..]

The compiler has three hidden switches that move a program in memory without adding an executed instruction and without
changing what it prints: `SIQ_LAYOUT_SEED=N` pads before every function by 0, 16, 32 or 48 bytes (so the 32-byte and
64-byte phase of all code moves), `SIQ_STACK_SEED=N` rounds the stack pointer at the start down to a page (the system starts
a program at another place in its first page on every launch) and lowers it by 0 to 4096 bytes (a multiple of 16) and
`SIQ_HEAP_SEED=N` starts every chunk of the allocator 0 to 4080 bytes (a multiple of 16) into its pages (a block of more than 64
KiB has its own pages and does not move). With none of them set the output is byte for byte the output of a compiler that has
not got them.

For each program the harness builds K layouts (seeds base+1 .. base+K) of each compiler and runs them interleaved: round after
round, every seed in turn, A and B in alternating order, R runs per executable (default 5; the minimum is the figure of the
executable). One axis at a time (`--axes`, default `code`); `all` moves the three together.

Without `--siq-b` the table is the distribution over the seeds of one compiler: minimum, median and maximum of the per-seed
minima, the spread across seeds S = max / min - 1, the repeatability N of one executable (the minima of the odd and the even
runs differ by N, median over seeds) and a class:
    layout-bound       S >= 15% and S > 2N: the layout alone moves the program by more than a speed change is worth
    layout-sensitive   S >= 5% and S > 2N
    noisy              S >= 5% but not above 2N: the machine was too busy to say, run it again (more runs, fewer other jobs)
    too short          the median is under 25 Mcycles (8 ms): process start-up is most of it
    stable             otherwise
A program whose per-seed minima fall into two groups (largest gap above 5% and above 3N) is printed with both groups.
With `--siq-b` the same seeds are built with both compilers and the ratio B / A is formed per seed; the table has the median
ratio, a 95% bootstrap interval of that median over the seeds (2000 resamples, fixed generator), the range of the ratio across
seeds and a verdict: `B faster`, `B slower` when the interval and the range both stay on one side of 1.0, `likely faster`,
`likely slower` when only the interval does, `no change` otherwise; a layout-bound program gets no verdict.

`--env-a` and `--env-b` add environment variables to the builds of A and of B (`SIQ_LAYOUT_HDR=32` against the default with one compiler:
`--siq-b` the same compiler); `--run-env` adds environment variables to every run (`SIQ_THREADS=2` for a threaded program: the harness otherwise
starts it without one); `--args` adds arguments to the programs. `--grid F1,F2` replaces the seeds by the 4 x 4 table of the padding in
units of 16 bytes before the functions F1 and F2 (`SIQ_LAYOUT_FN`, 9.245), one program, and prints the figure of each cell: which phase of
the code each hot function needs, in the sense that the cells of a column are one phase of F2.

`--agree` reads the `--md` files of two or more runs of the same suite made with `--per-seed` and prints, per program, the spread S of
each run, the Spearman correlation of the per-seed figures between the runs (a layout effect is the same in every run: the same seeds are
the slow ones; a burst of load on the machine is not) and a verdict: `layout-bound` (S at least 15% in at least two runs and a median
correlation of at least 0.6), `layout-sensitive` (S at least 5% in at least two runs, correlation at least 0.6), `stable` (S under 5% in
at least two runs), else `unsteady` (the spread was there in some run and did not come back on the same seeds: load, not layout).

The figure is the process's cycle count where the system says it (Windows: QueryProcessCycleTime, which does not count the time
the process waited for a busy core) and the wall time elsewhere (`--metric`). Instructions retired are not available and the harness
has no path for them: Windows gives cycles only, WSL has no performance counters (wall time is used there), and `siq bench` refuses the seeds. Scratch files go to the directory of TMPDIR/TMP/TEMP and are removed.
"""
import hashlib
import importlib.util
import os
import random
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", ".."))
EXT = ".exe" if os.name == "nt" else ""
AXIS_ENV = {"code": ["SIQ_LAYOUT_SEED"], "stack": ["SIQ_STACK_SEED"], "heap": ["SIQ_HEAP_SEED"],
            "all": ["SIQ_LAYOUT_SEED", "SIQ_STACK_SEED", "SIQ_HEAP_SEED"]}
ALL_VARS = AXIS_ENV["all"] + ["SIQ_LAYOUT_FN", "SIQ_LAYOUT_HDR"]
BUILT = {}  # (compiler, source, build environment) -> executable
RUN_ENV = {}  # --run-env: added to the environment of every run


# ------------------------------------------------------------------------------------------------ measuring one run
def _cycles_fn():
    if os.name != "nt":
        return None
    import ctypes
    from ctypes import wintypes
    f = ctypes.windll.kernel32.QueryProcessCycleTime
    f.argtypes = [wintypes.HANDLE, ctypes.POINTER(ctypes.c_ulonglong)]

    def cycles(p):
        c = ctypes.c_ulonglong(0)
        return float(c.value) if f(wintypes.HANDLE(int(p._handle)), ctypes.byref(c)) else 0.0
    return cycles


CYCLES = _cycles_fn()


def once(cmd, env=None):
    """One run: (milliseconds, cycles or 0, stdout, return code)."""
    t = time.perf_counter()
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=env)
    out, _ = p.communicate()
    dt = (time.perf_counter() - t) * 1000.0
    cyc = CYCLES(p) if CYCLES else 0.0
    return dt, cyc, out.strip(), p.returncode


def pin(cpu):
    """Pin this process (and so its children) to one logical CPU; the way depends on the system."""
    if os.name == "nt":
        import ctypes
        k = ctypes.windll.kernel32
        k.GetCurrentProcess.restype = ctypes.c_void_p
        k.SetProcessAffinityMask.argtypes = [ctypes.c_void_p, ctypes.c_size_t]
        return bool(k.SetProcessAffinityMask(k.GetCurrentProcess(), 1 << cpu))
    if hasattr(os, "sched_setaffinity"):
        os.sched_setaffinity(0, {cpu})
        return True
    return False


def load_note():
    """What else runs: the load average on Linux, the processor use on Windows (a figure to print beside a table)."""
    try:
        if os.name != "nt":
            return "load average %.2f %.2f %.2f" % os.getloadavg()
        r = subprocess.run(["powershell", "-NoProfile", "-Command",
                            "(Get-CimInstance Win32_PerfFormattedData_PerfOS_Processor -Filter \"Name='_Total'\").PercentProcessorTime"],
                           capture_output=True, text=True, timeout=30)
        return "total processor use %s%% when the run started" % r.stdout.strip()
    except Exception:
        return "load unknown"


# ------------------------------------------------------------------------------------------------ the program lists
def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    m = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(m)
    return m


def beat_rust():
    m = _load("beat_rust_run", os.path.join(ROOT, "bench", "beat-rust", "run.py"))
    out = []
    for num, _title, variants, _flat, _extra in m.CLASSES:
        for label, stem, vargs, env in variants:
            if num == 7 and label != "1thr":  # the thread counts are one program in several sizes of machine use
                continue
            out.append(("beat-rust/" + label, os.path.join(ROOT, "bench", "beat-rust", stem + ".sq"),
                        (vargs or [label]) + ["@div"], dict(env)))
    return out


def gaps():
    m = _load("gaps_run", os.path.join(ROOT, "bench", "perf", "gaps", "run.py"))
    return [("gaps/" + n, os.path.join(ROOT, "bench", "perf", "gaps", n + ".sq"), ["@div"], {})
            for n in m.NAMES if n != "g12_file_io"]  # g12 writes and reads 64 MiB: the disk, not the layout


def dir_programs(prefix, d):
    return [(prefix + "/" + f[:-3], os.path.join(d, f), [], {}) for f in sorted(os.listdir(d)) if f.endswith(".sq")]


def programs(suites):
    out = []
    for s in suites:
        if s == "beat-rust":
            out += beat_rust()
        elif s == "gaps":
            out += gaps()
        elif s in ("scaled", "float", "flat", "hof"):
            d = os.path.join(ROOT, "bench", "perf", s)
            out += [p for p in dir_programs(s, d) if not p[1].endswith("_flat.sq") and not p[1].endswith("_ptr.sq")]
        elif s == "layout":
            out += dir_programs("layout", os.path.join(ROOT, "bench", "perf", "layout"))
        elif s == "perf":
            out += dir_programs("perf", os.path.join(ROOT, "bench", "perf"))
        elif os.path.isdir(s):
            out += dir_programs(os.path.basename(s.rstrip("/\\")), s)
        elif os.path.isfile(s):
            out.append((os.path.basename(s)[:-3], os.path.abspath(s), [], {}))
        else:
            raise SystemExit(f"unknown suite or file: {s}")
    return out


# ------------------------------------------------------------------------------------------------ statistics
def spread(xs):
    return max(xs) / min(xs) - 1.0


def repeatability(runs_by_seed):
    """N: how far the minimum of the odd runs and the minimum of the even runs of one executable differ (median over seeds)."""
    d = []
    for rs in runs_by_seed:
        if len(rs) >= 4:
            a, b = min(rs[0::2]), min(rs[1::2])
            if a > 0 and b > 0:
                d.append(abs(a / b - 1.0))
    return statistics.median(d) if d else 0.0


def groups(mins, noise):
    """Two groups of per-seed minima when the largest gap is above 5% and above 3N, else None: ((n, median), (n, median), gap)."""
    xs = sorted(mins)
    if len(xs) < 4:
        return None
    g, i = max((xs[j + 1] / xs[j] - 1.0, j) for j in range(len(xs) - 1))
    lo, hi = xs[:i + 1], xs[i + 1:]
    if g > 0.05 and g > 3 * noise and len(lo) >= 2 and len(hi) >= 2 and spread(lo) < g / 2 and spread(hi) < g / 2:
        return (len(lo), statistics.median(lo)), (len(hi), statistics.median(hi)), g
    return None


def klass(s, n, short=False):
    if short:
        return "too short"
    if s >= 0.15 and s > 2 * n:
        return "layout-bound"
    if s >= 0.05 and s > 2 * n:
        return "layout-sensitive"
    if s >= 0.05:
        return "noisy"
    return "stable"


def bootstrap_median(rs, rng, n=2000):
    ms = sorted(statistics.median([rs[rng.randrange(len(rs))] for _ in rs]) for _ in range(n))
    return ms[int(0.025 * n)], ms[int(0.975 * n) - 1]


def verdict(rs, lo, hi, bound):
    if bound:
        return "no verdict (layout-bound)"
    if hi < 1.0:
        return "B faster" if max(rs) < 1.0 else "likely faster"
    if lo > 1.0:
        return "B slower" if min(rs) > 1.0 else "likely slower"
    return "no change"


# ------------------------------------------------------------------------------------------------ the experiment
def build(siq, src, exe, env):
    e = dict(os.environ)
    for v in ALL_VARS:
        e.pop(v, None)
    e.update(env)
    r = subprocess.run([siq, "build", src, "-o", exe], capture_output=True, text=True, env=e)
    return (r.stdout + r.stderr).strip()[:400] if r.returncode else None


def sha(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()


def measure(compilers, prog, axis, seeds, runs, div, work, metric, jobs, extra=({}, {}), more_args=()):
    """Builds and runs one program on one axis: a dict of results, or a string that says why not."""
    label, src, vargs, penv = prog
    args = [str(div) if x == "@div" else x for x in vargs] + list(more_args)
    env_run = dict(os.environ)
    env_run.pop("SIQ_THREADS", None)
    env_run.update(penv)
    env_run.update(RUN_ENV)
    exes = {}
    tasks = []
    for ci, siq in enumerate(compilers):
        for s in seeds:
            benv = {**{v: str(s) for v in AXIS_ENV[axis]}, **extra[ci]}
            key = (siq, src, tuple(sorted(benv.items())))
            exe = BUILT.get(key) or os.path.join(work, f"b{len(BUILT)}{EXT}")
            exes[(ci, s)] = exe
            if key not in BUILT:  # several variants of one source (beat-rust) share their executables
                BUILT[key] = exe
                tasks.append((siq, exe, benv))
    with ThreadPoolExecutor(jobs) as ex:
        errs = list(ex.map(lambda t: build(t[0], src, t[1], t[2]), tasks))
    for e in errs:
        if e:
            return "does not build: " + e.replace("\n", " ")[:160]
    shas = {k: sha(v) for k, v in exes.items()}
    # one untimed run of every executable: the first run of a new file pays for the system's scan of it
    outs = {}
    for k, exe in exes.items():
        _ms, _cy, out, rc = once([exe] + args, env_run)
        if rc:
            return f"exit code {rc} on seed {k[1]}"
        outs[k] = out
    if len(set(outs.values())) != 1:
        return "OUTPUT DIFFERS between layouts"
    use_cycles = metric == "cycles" or (metric == "auto" and CYCLES is not None)
    samples = {k: [] for k in exes}
    for r in range(runs):
        for si, s in enumerate(seeds):
            order = list(range(len(compilers)))
            if (r + si) % 2:
                order.reverse()
            for ci in order:
                ms, cy, _out, _rc = once([exes[(ci, s)]] + args, env_run)
                samples[(ci, s)].append(cy if use_cycles and cy > 0 else ms)
    res = {"unit": "Mcycles" if use_cycles else "ms", "scale": 1e6 if use_cycles else 1.0, "distinct": []}
    for ci in range(len(compilers)):
        res[ci] = {"mins": [min(samples[(ci, s)]) for s in seeds],
                   "noise": repeatability([samples[(ci, s)] for s in seeds])}
        res["distinct"].append(len({shas[(ci, s)] for s in seeds}))
    return res


def grid(siq, prog, f1, f2, runs, div, work, metric, jobs, more_args):
    """The 4 x 4 table of the padding before f1 (rows) and f2 (columns): the least figure of each cell, interleaved runs."""
    label, src, vargs, penv = prog
    args = [str(div) if x == "@div" else x for x in vargs] + list(more_args)
    env_run = dict(os.environ)
    env_run.update(penv)
    cells = [(a, b) for a in range(4) for b in range(4)]
    exes = {c: os.path.join(work, f"grid_{c[0]}_{c[1]}{EXT}") for c in cells}
    with ThreadPoolExecutor(jobs) as ex:
        errs = list(ex.map(lambda c: build(siq, src, exes[c], {"SIQ_LAYOUT_FN": f"{f1}={c[0]},{f2}={c[1]}"}), cells))
    for e in errs:
        if e:
            return "does not build: " + e
    for c in cells:
        once([exes[c]] + args, env_run)
    use_cycles = metric == "cycles" or (metric == "auto" and CYCLES is not None)
    samples = {c: [] for c in cells}
    for r in range(runs):
        for c in (cells if r % 2 == 0 else cells[::-1]):
            ms, cy, _o, _rc = once([exes[c]] + args, env_run)
            samples[c].append(cy if use_cycles and cy > 0 else ms)
    sc = 1e6 if use_cycles else 1.0
    lines = [f"| padding before `{f1}` (rows) / `{f2}` (columns), 16-byte units | 0 | 1 | 2 | 3 |", "|---|---|---|---|---|"]
    for a in range(4):
        lines.append(f"| {a} | " + " | ".join(fmt(min(samples[(a, b)]), sc) for b in range(4)) + " |")
    mins = [min(samples[c]) for c in cells]
    g = groups(mins, 0.0)
    lines.append(f"({'Mcycles' if use_cycles else 'ms'}, minimum of {runs} runs per cell; spread of the 16 cells {spread(mins) * 100:.1f}%"
                 + (f"; two groups {g[0][0]} at {fmt(g[0][1], sc)} and {g[1][0]} at {fmt(g[1][1], sc)}" if g else "") + ")")
    return "\n".join(lines)


def ranks(xs):
    order = sorted(range(len(xs)), key=lambda i: xs[i])
    r = [0.0] * len(xs)
    i = 0
    while i < len(order):
        j = i
        while j + 1 < len(order) and xs[order[j + 1]] == xs[order[i]]:
            j += 1
        for k in range(i, j + 1):
            r[order[k]] = (i + j) / 2.0
        i = j + 1
    return r


def spearman(a, b):
    ra, rb = ranks(a), ranks(b)
    ma, mb = sum(ra) / len(ra), sum(rb) / len(rb)
    num = sum((x - ma) * (y - mb) for x, y in zip(ra, rb))
    den = (sum((x - ma) ** 2 for x in ra) * sum((y - mb) ** 2 for y in rb)) ** 0.5
    return num / den if den else 0.0


def agree(paths):
    """The verdict over several runs (the `--md` files of runs made with `--per-seed`): a layout effect comes back on the same seeds."""
    import re
    runs = []
    for path in paths:
        d = {}
        with open(path, encoding="utf-8") as f:
            for line in f:
                m = re.match(r"<!-- (\S+) per seed \((\w+)\): (.*) -->", line)
                if m and "/" not in m.group(3).split()[0].split("=")[1]:
                    d[m.group(1)] = [float(x.split("=")[1]) for x in m.group(3).split()]
        runs.append(d)
    names = []
    for r in runs:
        names += [n for n in r if n not in names and sum(1 for q in runs if n in q) >= 2]
    print("| program | S per run | correlation of the seeds between runs | verdict |")
    print("|---|---|---|---|")
    count = {}
    for n in names:
        vals = [r[n] for r in runs if n in r]
        ss = [spread(v) * 100 for v in vals]
        rhos = [spearman(vals[i], vals[j]) for i in range(len(vals)) for j in range(i + 1, len(vals))]
        rho = statistics.median(rhos)
        med = statistics.median(statistics.median(v) for v in vals)
        big = sum(1 for x in ss if x >= 15)
        mid = sum(1 for x in ss if x >= 5)
        low = sum(1 for x in ss if x < 5)
        if med < 25:
            v = "too short"
        elif big >= 2 and rho >= 0.6:
            v = "layout-bound"
        elif mid >= 2 and rho >= 0.6:
            v = "layout-sensitive"
        elif low >= 2:
            v = "stable"
        else:
            v = "unsteady"
        count[v] = count.get(v, 0) + 1
        print(f"| {n} | " + " / ".join(f"{x:.0f}%" for x in ss) + f" | {rho:+.2f} | {v} |")
    print()
    print(", ".join(f"{k}: {c}" for k, c in sorted(count.items())))


def fmt(x, scale):
    v = x / scale
    return f"{v:.1f}" if v < 1000 else f"{v:.0f}"


def main():
    a = sys.argv[1:]

    def opt(name, default=None, flag=False):
        if name in a:
            i = a.index(name)
            if flag:
                del a[i]
                return True
            v = a[i + 1]
            del a[i:i + 2]
            return v
        return False if flag else default

    if "--agree" in a:
        a.remove("--agree")
        agree(a)
        return 0
    smoke = opt("--smoke", flag=True)
    listing = opt("--list", flag=True)
    nopin = opt("--no-pin", flag=True)
    per_seed = opt("--per-seed", flag=True)
    siq_a = opt("--siq", os.environ.get("SIQ") or os.path.join(ROOT, "bin", "siq"))
    siq_b = opt("--siq-b", None)
    suites = (opt("--suite", "scaled") or "scaled").split(",")
    only = opt("--only", None)
    k = int(opt("--seeds", 3 if smoke else 12))
    base = int(opt("--seed-base", 0))
    runs = int(opt("--runs", 4 if smoke else 5))
    axes = (opt("--axes", "code") or "code").split(",")
    div = int(opt("--div", 100 if smoke else 1))
    cpu = int(opt("--cpu", 10))
    metric = opt("--metric", "auto")
    md = opt("--md", None)
    jobs = int(opt("--jobs", 4))
    env_a = dict(kv.split("=", 1) for kv in (opt("--env-a", "") or "").split(",") if kv)
    RUN_ENV.update(dict(kv.split("=", 1) for kv in (opt("--run-env", "") or "").split(",") if kv))
    env_b = dict(kv.split("=", 1) for kv in (opt("--env-b", "") or "").split(",") if kv)
    more_args = [x for x in (opt("--args", "") or "").split(",") if x]
    gridf = opt("--grid", None)
    for x in axes:
        if x not in AXIS_ENV:
            raise SystemExit("--axes takes code, stack, heap or all (comma separated)")
    if a:
        raise SystemExit("unknown arguments: " + " ".join(a))
    if os.name == "nt":
        siq_a = siq_a if siq_a.endswith(".exe") else siq_a + ".exe"
        siq_b = siq_b if (siq_b is None or siq_b.endswith(".exe")) else siq_b + ".exe"
    progs = programs(suites)
    if only:
        want = only.split(",")
        progs = [p for p in progs if any(w in p[0] for w in want)]
    if listing:
        for p in progs:
            print(p[0])
        return 0
    compilers = [siq_a] + ([siq_b] if siq_b else [])
    seeds = list(range(base + 1, base + 1 + k))
    pinned = False if nopin else pin(cpu)
    head = (f"layout harness: {len(progs)} programs, {k} seeds ({seeds[0]}..{seeds[-1]}), {runs} runs per executable, axes {','.join(axes)}, "
            f"{'A/B' if siq_b else 'one compiler'}, {'pinned to logical CPU %d' % cpu if pinned else 'not pinned'}; {load_note()}")
    print(head)
    work = tempfile.mkdtemp(prefix="siqod-layout-")
    rng = random.Random(20261211)
    lines = [head, ""]
    try:
        if gridf:
            f1, f2 = gridf.split(",")
            for prog in progs:
                text = grid(siq_a, prog, f1, f2, runs, div, work, metric, jobs, more_args)
                print(f"\n{prog[0]}\n{text}")
                lines += [prog[0], text, ""]
            progs = []
            axes = []
        for axis in axes:
            if siq_b:
                hdr = "| program | A | B | median B/A | 95% interval | seed range of B/A | spread A | spread B | verdict |"
                lines += [f"### Axis `{axis}`, A/B over the same {k} seeds", "", hdr, "|" + "---|" * 9]
            else:
                hdr = "| program | min | median | max | spread S | repeat N | class | groups |"
                lines += [f"### Axis `{axis}`, distribution over {k} seeds", "", hdr, "|" + "---|" * 8]
            print(f"\naxis {axis}")
            for prog in progs:
                res = measure(compilers, prog, axis, seeds, runs, div, work, metric, jobs, (env_a, env_b), more_args)
                if isinstance(res, str):
                    row = f"| {prog[0]} | {res} |"
                    print(row)
                    lines.append(row)
                    continue
                sc = res["scale"]
                ma = res[0]["mins"]
                sa = spread(ma)
                na = res[0]["noise"]
                short = statistics.median(ma) < (25e6 if res["unit"] == "Mcycles" else 8.0)
                if not siq_b:
                    g = groups(ma, na)
                    gtxt = ""
                    if g:
                        gtxt = f"{g[0][0]} at {fmt(g[0][1], sc)}, {g[1][0]} at {fmt(g[1][1], sc)} (+{g[2] * 100:.0f}%)"
                    row = (f"| {prog[0]} | {fmt(min(ma), sc)} | {fmt(statistics.median(ma), sc)} | {fmt(max(ma), sc)} {res['unit']} | "
                           f"{sa * 100:.1f}% | {na * 100:.1f}% | {klass(sa, na, short)} | {gtxt} |")
                else:
                    mb = res[1]["mins"]
                    rs = [b / x for b, x in zip(mb, ma)]
                    sb = spread(mb)
                    nb = res[1]["noise"]
                    lo, hi = bootstrap_median(rs, rng)
                    bound = klass(sa, na, short) == "layout-bound" or klass(sb, nb, short) == "layout-bound"
                    row = (f"| {prog[0]} | {fmt(statistics.median(ma), sc)} | {fmt(statistics.median(mb), sc)} {res['unit']} | "
                           f"{statistics.median(rs):.3f} | {lo:.3f} to {hi:.3f} | {min(rs):.3f} to {max(rs):.3f} | "
                           f"{sa * 100:.1f}% | {sb * 100:.1f}% | {verdict(rs, lo, hi, bound)} |")
                if per_seed:
                    lines.append(f"<!-- {prog[0]} per seed ({res['unit']}): " + " ".join(
                        f"s{sd}={fmt(m, sc)}" + ("/" + fmt(res[1]['mins'][i], sc) if siq_b else "") for i, (sd, m) in enumerate(zip(seeds, ma))) + " -->")
                    print(lines[-1])
                if min(res["distinct"]) < len(seeds):
                    row += f" (only {min(res['distinct'])} distinct binaries of {len(seeds)})"
                print(row)
                lines.append(row)
                sys.stdout.flush()
            lines.append("")
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if md:
        with open(md, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")
    return 0


if __name__ == "__main__":
    sys.exit(main())
