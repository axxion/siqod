#!/usr/bin/env python3
"""versus: Siqod against Rust and Go on the same programs, one trustworthy table.

    python3 bench/versus/versus.py --siq PATH_TO_SIQ [--out DIR] [--rounds 9] [--div 1] [--only a,b] [--profile-why]

Programs: the ten of `bench/ai-written` (Siqod and Rust twins there, Go twins in `bench/versus/go`) and the kernels of
`bench/versus/kernels` (Siqod and Rust there, Go in `bench/versus/go`). Python 3 standard library only; nothing is downloaded.
`rustc` is resolved with `rustup which rustc` (the proxy would be measured otherwise). When `rustc` or `go` is missing the column is
skipped and the table says so; the tool never fails for that. On Linux and macOS the peak resident set of ONE process is read by
`bench/targets/probe.c` (wait4 of its own child; compiled with `cc`, falls back to Python's wait4, which counts the parent's
footprint and is flagged); on Windows it is the PeakWorkingSetSize of the process.

Per program: every language builds with its standard release command (`siq build`, `rustc -O`, `go build`), one untimed run
checks that the output is byte equal to Siqod's (a language whose output differs is INVALID on that row and is never timed), then
`--rounds` (at least 9) rounds run interleaved (siq rust go siq rust go ...). The table has min / median / spread (median over min,
in percent) per language, the ratios Siqod/Rust and Siqod/Go of the minima and of the medians, the peak memory, the compile time
(cold = the first build, warm = the median of `--warm` more) and the binary size, and one hello world for the startup. The load of
the machine is read before each program and after it; a loaded machine or a spread above 10 percent is flagged `~`, never hidden.
`--profile-why` saves `siq profile --json` and the hot SIR of every program more than 2 times slower than Rust.
"""
import argparse
import datetime
import hashlib
import importlib.util
import json
import os
import platform
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", ".."))
AIW = os.path.join(REPO, "bench", "ai-written")
TARGETS = os.path.join(REPO, "bench", "targets")
KERNELS = os.path.join(HERE, "kernels")
GODIR = os.path.join(HERE, "go")
EXT = ".exe" if os.name == "nt" else ""
LANGS = ["siq", "rust", "go"]
LABEL = {"siq": "Siqod", "rust": "Rust", "go": "Go"}
# name, default size, whether `--div` divides it
KERNEL_PROGRAMS = [
    ("sort_lcg", 200000, True), ("text_parse", 120000, True), ("matmul_int", 300, True), ("json_roundtrip", 20000, True),
    ("str_map", 250000, True), ("nested_inplace", 20000000, True), ("bump_call", 20000000, True),
]
NOISY_BUSY_PERCENT = 25.0
NOISY_SPREAD_PERCENT = 10.0
SLOW_RATIO = 2.0


def load_aiw():
    """The ten programs and their sizes come from bench/ai-written/run.py (not repeated here)."""
    spec = importlib.util.spec_from_file_location("ai_written_run", os.path.join(AIW, "run.py"))
    mod = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(mod)
    return mod


# ---------------------------------------------------------------- pure helpers (tested in tests/test_versus.py)

def normalize_output(b):
    """Output as compared: line ends are LF, trailing white space is dropped."""
    return b.replace(b"\r\n", b"\n").rstrip()


def outputs_equal(a, b):
    return normalize_output(a) == normalize_output(b)


def digest(b):
    return hashlib.sha256(normalize_output(b)).hexdigest()[:16]


def stats(samples):
    """min, median, max and spread (the median over the minimum, in percent) of a list of milliseconds."""
    s = sorted(samples)
    mn, med = s[0], statistics.median(s)
    return {"n": len(s), "min": mn, "median": med, "max": s[-1], "spread": (100.0 * (med - mn) / mn) if mn > 0 else 0.0}


def ratio(a, b):
    return (a / b) if a is not None and b else None


def fmt_ratio(r):
    return "-" if r is None else "%.2fx" % r


def fmt_time(st, noisy_mark=True):
    if st is None:
        return "-"
    mark = "~" if noisy_mark and st["spread"] > NOISY_SPREAD_PERCENT else ""
    return "%.1f / %.1f / %.1f%%%s" % (st["min"], st["median"], st["spread"], mark)


def parse_markdown_table(text, heading=None):
    """The first table after `heading` (or the first of the text) as a list of dicts keyed by the header cells."""
    lines = text.splitlines()
    start = 0
    if heading is not None:
        start = next((i + 1 for i, l in enumerate(lines) if l.strip() == heading), None)
        if start is None:
            return []
    rows, header = [], None
    for l in lines[start:]:
        if not l.startswith("|"):
            if header is not None:
                break
            continue
        cells = [c.strip() for c in l.strip().strip("|").split("|")]
        if header is None:
            header = cells
        elif all(re.fullmatch(r":?-+:?", c) for c in cells):
            continue
        else:
            rows.append(dict(zip(header, cells)))
    return rows


def render_markdown(res):
    """The report of a result dict (what `run` returns), as Markdown. A pure function of the dict."""
    meta = res["meta"]
    out = ["# Siqod against Rust and Go", ""]
    out.append("- date: %s; host: %s; cpus: %s" % (meta["date"], meta["platform"], meta["cpus"]))
    for lang in LANGS:
        out.append("- %s: %s" % (LABEL[lang], meta["tools"].get(lang) or "not available: column skipped"))
    out.append("- repository commit: %s; rounds per number: %d; size divisor: %d" % (meta.get("commit", "unknown"), meta["rounds"], meta["div"]))
    out.append("- peak memory: %s" % meta["rss_method"])
    out.append("- load before the first program: %s" % meta.get("load_start", "unknown"))
    out.append("- `~` marks a number whose spread is above %d percent or that ran on a loaded machine: repeat it on a quiet one" % NOISY_SPREAD_PERCENT)
    out.append("")
    present = [l for l in LANGS if meta["tools"].get(l)]
    out.append("## Run time (ms: min / median / spread)")
    out.append("")
    head = ["program", "N"] + [LABEL[l] for l in present]
    if "rust" in present:
        head += ["Siqod/Rust min", "Siqod/Rust med"]
    if "go" in present:
        head += ["Siqod/Go min", "Siqod/Go med"]
    head += ["load", "output"]
    out.append("| " + " | ".join(head) + " |")
    out.append("|" + "|".join(["---"] + ["---:"] * (len(head) - 3) + ["---", "---"]) + "|")
    for r in res["rows"]:
        cells = [r["name"], str(r["arg"])]
        for l in present:
            if r["status"].get(l) == "invalid":
                cells.append("INVALID")
            elif r["status"].get(l) == "build-failed":
                cells.append("build failed")
            else:
                cells.append(fmt_time(r["time"].get(l)))
        if "rust" in present:
            cells += [fmt_ratio(r["ratio"].get("rust_min")), fmt_ratio(r["ratio"].get("rust_med"))]
        if "go" in present:
            cells += [fmt_ratio(r["ratio"].get("go_min")), fmt_ratio(r["ratio"].get("go_med"))]
        if r["load"]["noisy"]:
            cells.append("noisy: busy %s before, %s after" % (r["load"]["busy_before"], r["load"]["busy_after"]))
        else:
            cells.append("host load unknown (WSL)" if r["load"].get("blind") else "quiet")
        bad = [LABEL[l] for l in present if r["status"].get(l) == "invalid"]
        cells.append("equal" if not bad and r["status"].get("siq") == "ok" else ("DIFFERENT: " + ", ".join(bad) if bad else "-"))
        out.append("| " + " | ".join(cells) + " |")
    out.append("")
    out.append("## Slowest rows first (Siqod time over the other language, minima)")
    out.append("")
    for key, lang in (("rust_min", "Rust"), ("go_min", "Go")):
        if lang == "Rust" and "rust" not in present or lang == "Go" and "go" not in present:
            continue
        ranked = sorted([(r["ratio"][key], r["name"]) for r in res["rows"] if r["ratio"].get(key)], reverse=True)
        out.append("- against %s: " % lang + (", ".join("%s %.2fx" % (n, x) for x, n in ranked) if ranked else "no valid row"))
    invalid = [(r["name"], l) for r in res["rows"] for l in present if r["status"].get(l) == "invalid"]
    out.append("")
    out.append("- invalid rows (output differs from Siqod, never timed): " + (", ".join("%s (%s)" % (n, LABEL[l]) for n, l in invalid) or "none"))
    out.append("")
    out.append("## Peak memory (MiB, one process, median of the rounds)")
    out.append("")
    rl = [(l, k) for l, k in (("rust", "Siqod/Rust"), ("go", "Siqod/Go")) if l in present]
    out.append("| program | " + " | ".join(LABEL[l] for l in present) + "".join(" | " + k for _, k in rl) + " |")
    out.append("|---|" + "---:|" * (len(present) + len(rl)))
    for r in res["rows"]:
        cells = [r["name"]] + ["-" if r["mem"].get(l) is None else "%.1f" % r["mem"][l] for l in present]
        cells += [fmt_ratio(r["ratio"].get(l + "_mem")) for l, _ in rl]
        out.append("| " + " | ".join(cells) + " |")
    out.append("")
    if res.get("compile"):
        out.append("## Compile time (ms: cold / warm median) and binary size (KiB)")
        out.append("")
        out.append("| program | " + " | ".join("%s ms" % LABEL[l] for l in present) + " | " + " | ".join("%s KiB" % LABEL[l] for l in present) + " |")
        out.append("|---|" + "---:|" * (2 * len(present)))
        for c in res["compile"]:
            cells = [c["name"]]
            for l in present:
                v = c["compile"].get(l)
                cells.append("-" if not v else "%.0f / %s" % (v["cold"], "-" if v["warm"] is None else "%.0f" % v["warm"]))
            for l in present:
                v = c["size"].get(l)
                cells.append("-" if v is None else "%.1f" % (v / 1024.0))
            out.append("| " + " | ".join(cells) + " |")
        out.append("")
        out.append("(cold is the first build of this session, warm the median of the next builds; `go build` keeps a build cache, so its cold number is a cold link of a warm library unless `--fresh-go-cache` is given.)")
        out.append("")
    if res.get("startup"):
        out.append("## Startup: hello world (ms: min / median / spread), peak MiB, binary KiB")
        out.append("")
        out.append("| language | ms | peak MiB | KiB |")
        out.append("|---|---:|---:|---:|")
        for l in present:
            s = res["startup"].get(l)
            if s:
                out.append("| %s | %s | %.1f | %.1f |" % (LABEL[l], fmt_time(s["time"]), s["mem"], s["size"] / 1024.0))
        out.append("")
    if res.get("why"):
        out.append("## Why (programs more than %.0fx slower than Rust)" % SLOW_RATIO)
        out.append("")
        for w in res["why"]:
            out.append("- %s: %s" % (w["name"], w["summary"]))
        out.append("")
    return "\n".join(out) + "\n"


# ---------------------------------------------------------------- machine

def cpu_busy_percent():
    """Percent of the processor in use by anything right now (a sample of about a second), or None."""
    try:
        if os.name == "nt":
            import ctypes
            from ctypes import wintypes

            class FT(ctypes.Structure):
                _fields_ = [("lo", wintypes.DWORD), ("hi", wintypes.DWORD)]

            def sample():
                i, k, u = FT(), FT(), FT()
                ctypes.windll.kernel32.GetSystemTimes(ctypes.byref(i), ctypes.byref(k), ctypes.byref(u))
                v = lambda f: (f.hi << 32) | f.lo
                return v(i), v(k), v(u)

            a = sample()
            time.sleep(0.7)
            b = sample()
            idle, kern, user = b[0] - a[0], b[1] - a[1], b[2] - a[2]
            total = kern + user  # kernel time includes idle
            return 100.0 * (total - idle) / total if total > 0 else None
        if sys.platform == "darwin":
            r = subprocess.run(["top", "-l", "2", "-n", "0", "-s", "1"], capture_output=True, text=True, timeout=30)
            m = re.findall(r"CPU usage:.*?([\d.]+)% idle", r.stdout)
            return 100.0 - float(m[-1]) if m else None
        if os.path.exists("/proc/stat"):
            def sample():
                f = [int(x) for x in open("/proc/stat").readline().split()[1:]]
                return f[3] + (f[4] if len(f) > 4 else 0), sum(f[:8])
            a = sample()
            time.sleep(0.7)
            b = sample()
            return 100.0 * (1 - (b[0] - a[0]) / max(1, b[1] - a[1]))
    except Exception:
        return None
    return None


def _pct(x):
    return "?" if x is None else "%.0f%%" % x


def machine_load():
    cpus = os.cpu_count() or 1
    busy = cpu_busy_percent()
    la = os.getloadavg() if hasattr(os, "getloadavg") else None
    text = "%d cpus, busy %s%s" % (cpus, "%.0f%%" % busy if busy is not None else "unknown", ", load average %.2f %.2f %.2f" % la if la else "")
    blind = "microsoft" in platform.release().lower()  # WSL: the load of the Windows host is not visible from inside
    if blind:
        text += " (WSL: the load of the Windows host is not visible here)"
    return {"busy": busy, "loadavg": la, "text": text, "blind": blind, "noisy": busy is not None and busy > NOISY_BUSY_PERCENT}


def quiet_load(retries=3):
    """Machine load; when it is high waits a little and looks again (up to `retries`); the last reading is kept and flagged."""
    ld = machine_load()
    for _ in range(retries):
        if not ld["noisy"]:
            break
        time.sleep(5)
        ld = machine_load()
    return ld


# ---------------------------------------------------------------- tools and processes

def find_tools(a):
    tools = {}
    siq = a.siq or shutil.which("siq") or os.path.join(REPO, "bin", "siq" + EXT)
    tools["siq"] = os.path.abspath(siq) if os.path.exists(siq) else shutil.which(siq)  # absolute: builds run in another directory
    rustc = a.rustc
    if not rustc and not a.no_rust:
        if shutil.which("rustup"):
            r = subprocess.run(["rustup", "which", "rustc"], capture_output=True, text=True)
            if r.returncode == 0 and r.stdout.strip():
                rustc = r.stdout.strip()
        rustc = rustc or shutil.which("rustc")
    tools["rust"] = None if a.no_rust or not rustc else (os.path.abspath(rustc) if os.path.exists(rustc) else rustc)
    go = a.go
    if not go and not a.no_go:
        go = shutil.which("go")
        for cand in ("/usr/local/go/bin/go", "/opt/homebrew/bin/go", "C:\\Program Files\\Go\\bin\\go.exe"):
            if not go and os.path.exists(cand):
                go = cand
    tools["go"] = None if a.no_go or not go else (os.path.abspath(go) if os.path.exists(go) else go)
    return tools


def tool_version(lang, exe):
    flag = {"siq": ["--version"], "rust": ["--version"], "go": ["version"]}[lang]
    try:
        r = subprocess.run([exe] + flag, capture_output=True, text=True, timeout=30)
        return (r.stdout.strip().splitlines() or ["?"])[0]
    except Exception:
        return "unknown"


def build_cmd(lang, tools, src, out):
    if lang == "siq":
        return [tools["siq"], "build", src, "-o", out]
    if lang == "rust":
        return [tools["rust"], "-O", "-o", out, src]
    return [tools["go"], "build", "-o", out, src]


def build_env(lang, work, fresh_go):
    env = dict(os.environ)
    if lang == "go":
        env["GOTOOLCHAIN"] = "local"  # never fetch a toolchain
        env["GOPROXY"] = "off"        # never fetch a module
        env["GOFLAGS"] = ""
        if fresh_go:
            env["GOCACHE"] = os.path.join(work, "gocache")
    return env


def build_once(lang, tools, src, out, work, fresh_go=False):
    t0 = time.perf_counter()
    r = subprocess.run(build_cmd(lang, tools, src, out), capture_output=True, text=True, env=build_env(lang, work, fresh_go), cwd=work)
    ms = (time.perf_counter() - t0) * 1000.0
    return r.returncode == 0 and os.path.exists(out), ms, (r.stdout + r.stderr)[-400:]


class Runner:
    """One process per measurement: wall time and its own peak resident set."""

    def __init__(self, work):
        self.probe = None
        self.method = ""
        if os.name == "nt":
            self.method = "PeakWorkingSetSize of the process"
            return
        cc = shutil.which("cc") or shutil.which("gcc") or shutil.which("clang")
        if cc:
            exe = os.path.join(work, "probe")
            r = subprocess.run([cc, "-O2", "-o", exe, os.path.join(TARGETS, "probe.c")], capture_output=True, text=True)
            if r.returncode == 0:
                self.probe = exe
                self.method = "ru_maxrss of the process from wait4 in bench/targets/probe.c (its own child)"
                return
        self.method = ("ru_maxrss from Python's wait4: NO C compiler, so the parent's footprint (about 10 MiB) is included; "
                       "peak memory below that is not meaningful")

    def timed(self, exe, argv):
        """(wall ms, peak MiB, exit code); standard output goes to the null device."""
        if self.probe:
            r = subprocess.run([self.probe, exe] + argv, capture_output=True, text=True)
            ms, kib, code = r.stdout.split()
            return float(ms), int(kib) / 1024.0, int(code)
        t0 = time.perf_counter()
        p = subprocess.Popen([exe] + argv, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        if os.name == "nt":
            p.wait()
            ms = (time.perf_counter() - t0) * 1000.0
            return ms, AIW_MOD.peak_mib(p, None), p.returncode
        _, st, ru = os.wait4(p.pid, 0)
        ms = (time.perf_counter() - t0) * 1000.0
        p.returncode = os.WEXITSTATUS(st) if os.WIFEXITED(st) else 128 + os.WTERMSIG(st)
        return ms, ru.ru_maxrss / (1048576.0 if sys.platform == "darwin" else 1024.0), p.returncode

    def capture(self, exe, argv):
        r = subprocess.run([exe] + argv, capture_output=True)
        return r.returncode, r.stdout


# ---------------------------------------------------------------- the run

def sources(name, kernel):
    base = KERNELS if kernel else AIW
    return {"siq": os.path.join(base, name + ".sq"), "rust": os.path.join(base, name + ".rs"), "go": os.path.join(GODIR, name + ".go")}


def commit_id():
    try:
        r = subprocess.run(["git", "-c", "safe.directory=*", "-C", REPO, "rev-parse", "--short", "HEAD"], capture_output=True, text=True)
        return r.stdout.strip() or "unknown"
    except Exception:
        return "unknown"


def program_list(a):
    items = [(n, s, sc, False) for n, s, sc in AIW_MOD.PROGRAMS] + [(n, s, sc, True) for n, s, sc in KERNEL_PROGRAMS]
    only = set(x for x in a.only.split(",") if x)
    if only:
        items = [i for i in items if i[0] in only]
    if a.no_kernels:
        items = [i for i in items if not i[3]]
    if a.kernels_only:
        items = [i for i in items if i[3]]
    return items


def run(a, log=print):
    tools = find_tools(a)
    if not tools["siq"]:
        raise SystemExit("siq not found: pass --siq PATH")
    work = a.work or tempfile.mkdtemp(prefix="versus-")
    os.makedirs(work, exist_ok=True)
    bindir = os.path.join(work, "bin")
    os.makedirs(bindir, exist_ok=True)
    runner = Runner(work)
    present = [l for l in LANGS if tools[l]]
    for l in LANGS:
        if not tools[l]:
            log("%s is not available: the %s column is skipped" % (LABEL[l], LABEL[l]))
    ld0 = machine_load()
    res = {"meta": {"date": datetime.datetime.now().strftime("%Y-%m-%d %H:%M"), "platform": "%s %s %s" % (platform.system(), platform.release(), platform.machine()),
                    "cpus": os.cpu_count(), "tools": {l: (tool_version(l, tools[l]) if tools[l] else None) for l in LANGS}, "commit": commit_id(),
                    "rounds": a.rounds, "div": a.div, "rss_method": runner.method, "load_start": ld0["text"]},
           "rows": [], "compile": [], "startup": {}, "why": []}
    try:
        for name, size, scalable, kernel in program_list(a):
            arg = str(max(1, size // a.div) if scalable else size)
            src = sources(name, kernel)
            exes, builds, status = {}, {}, {}
            for l in present:
                if not os.path.exists(src[l]):
                    status[l] = "missing"
                    continue
                exe = os.path.join(bindir, "%s_%s%s" % (name, l, EXT))
                ok, ms, msg = build_once(l, tools, src[l], exe, work, a.fresh_go_cache)
                if not ok:
                    status[l] = "build-failed"
                    log("%s %s build failed: %s" % (name, l, msg))
                    continue
                exes[l] = exe
                builds[l] = {"cold": ms, "warm": None, "msg": ""}
            # the reference output is Siqod's; any other language must be byte equal to it
            ref = None
            digests = {}
            for l in list(exes):
                code, out = runner.capture(exes[l], [arg])
                digests[l] = digest(out)
                if l == "siq":
                    ref = out if code == 0 else None
                    status["siq"] = "ok" if code == 0 else "invalid"
                elif ref is not None:
                    status[l] = "ok" if code == 0 and outputs_equal(out, ref) else "invalid"
                else:
                    status[l] = "pending"
            for l in list(exes):
                if status.get(l) == "pending":
                    status[l] = "invalid"
            valid = [l for l in present if status.get(l) == "ok"]
            ld = quiet_load()
            samples = {l: [] for l in valid}
            mems = {l: [] for l in valid}
            for _ in range(a.rounds):
                for l in valid:
                    ms, mib, code = runner.timed(exes[l], [arg])
                    if code != 0:
                        status[l] = "invalid"
                    samples[l].append(ms)
                    mems[l].append(mib)
            ld_after = machine_load()
            row = {"name": name, "kernel": kernel, "arg": arg, "status": status, "digest": digests,
                   "time": {l: stats(samples[l]) for l in valid if status[l] == "ok"},
                   "mem": {l: statistics.median(mems[l]) for l in valid if status[l] == "ok"},
                   "load": {"before": ld["text"], "after": ld_after["text"], "noisy": ld["noisy"] or ld_after["noisy"],
                    "busy_before": _pct(ld["busy"]), "busy_after": _pct(ld_after["busy"]), "blind": ld["blind"]}, "ratio": {}}
            t, m = row["time"], row["mem"]
            if "siq" in t:
                for l in ("rust", "go"):
                    if l in t:
                        row["ratio"][l + "_min"] = ratio(t["siq"]["min"], t[l]["min"])
                        row["ratio"][l + "_med"] = ratio(t["siq"]["median"], t[l]["median"])
                    if l in m:
                        row["ratio"][l + "_mem"] = ratio(m["siq"], m[l])
            res["rows"].append(row)
            log("%s %s: %s" % (name, arg, {l: "%.1f" % t[l]["min"] for l in t} or status))
            if not a.no_compile:
                sizes = {l: os.path.getsize(exes[l]) for l in exes}
                for l in exes:
                    warm = []
                    for _ in range(a.warm):
                        ok, ms, _msg = build_once(l, tools, src[l], exes[l], work, a.fresh_go_cache)
                        if ok:
                            warm.append(ms)
                    builds[l]["warm"] = statistics.median(warm) if warm else None
                res["compile"].append({"name": name, "compile": builds, "size": sizes})
            for f in list(os.listdir(bindir)):
                if f.startswith(name + "_") and not a.keep:
                    try:
                        os.remove(os.path.join(bindir, f))
                    except OSError:
                        pass
        res["startup"] = startup(a, tools, present, runner, work, bindir)
        if a.profile_why:
            res["why"] = profile_why(a, tools, res, work)
    finally:
        if not a.keep and not a.work:
            shutil.rmtree(work, ignore_errors=True)
    return res


def startup(a, tools, present, runner, work, bindir):
    hello = {"siq": os.path.join(REPO, "examples", "hello.sq"), "rust": os.path.join(TARGETS, "hello.rs"), "go": os.path.join(TARGETS, "hello.go")}
    exes = {}
    for l in present:
        exe = os.path.join(bindir, "hello_%s%s" % (l, EXT))
        if os.path.exists(hello[l]) and build_once(l, tools, hello[l], exe, work, a.fresh_go_cache)[0]:
            exes[l] = exe
    samples = {l: [] for l in exes}
    mems = {l: [] for l in exes}
    for _ in range(max(20, a.rounds)):
        for l in exes:
            ms, mib, _c = runner.timed(exes[l], [])
            samples[l].append(ms)
            mems[l].append(mib)
    return {l: {"time": stats(samples[l]), "mem": statistics.median(mems[l]), "size": os.path.getsize(exes[l])} for l in exes}


# ---------------------------------------------------------------- --profile-why

def sir_block(sir, name):
    """The lines of `fn NAME ... { ... }` of a `siq sir` listing, or []."""
    lines = sir.splitlines()
    for i, l in enumerate(lines):
        if re.match(r"fn (const )?%s\b" % re.escape(name), l):
            for j in range(i + 1, len(lines)):
                if lines[j].startswith("}"):
                    return lines[i:j + 1]
            return lines[i:]
    return []


def op_histogram(block):
    h = {}
    for l in block:
        m = re.search(r"= (?:builtin |call |closure )?([\w.]+)", l) or re.match(r"\s+(\w+)", l)
        if m and not l.startswith("fn") and not l.startswith("b"):
            h[m.group(1)] = h.get(m.group(1), 0) + 1
    return sorted(h.items(), key=lambda kv: -kv[1])


def loop_lines(block):
    """The lines inside loops of a SIR block: from a block label to the first jump back to it (a jump to a label defined earlier)."""
    start = {}
    for i, l in enumerate(block):
        m = re.match(r"(b\d+)\(", l)
        if m:
            start[m.group(1)] = i
    first = {}  # the first jump back to each label (a later one may be a second entry from a block placed after the loop)
    for i, l in enumerate(block):
        if re.match(r"b\d+\(", l):
            continue
        for t in re.findall(r"\b(b\d+)\(", l):
            if t in start and start[t] < i and t not in first:
                first[t] = i
    keep = set()
    for t, i in first.items():
        keep.update(range(start[t], i + 1))
    return [block[i] for i in sorted(keep)]


def hot_window(block, size=40):
    """The `size` consecutive lines with the most calls, builtins, copies, drops and field moves (the costly operations), inside a loop when the function has one."""
    block = loop_lines(block) or block
    cost = [1 if re.search(r"\b(call|builtin|dup|drop|take_field|put_field|closure)\b", l) else 0 for l in block]
    best, at = -1, 0
    for i in range(0, max(1, len(block) - size + 1)):
        sc = sum(cost[i:i + size])
        if sc > best:
            best, at = sc, i
    return block[at:at + size]


def profile_why(a, tools, res, work):
    why_dir = os.path.join(a.out, "why")
    os.makedirs(why_dir, exist_ok=True)
    out = []
    for r in res["rows"]:
        x = r["ratio"].get("rust_min")
        if x is None or x <= SLOW_RATIO or r["status"].get("siq") != "ok":
            continue
        name = r["name"]
        src = sources(name, r["kernel"])["siq"]
        tmp = os.path.join(work, "why_" + name)
        os.makedirs(tmp, exist_ok=True)
        local = os.path.join(tmp, name + ".sq")
        shutil.copy(src, local)  # `siq profile` writes next to its source: never into the repository
        p = subprocess.run([tools["siq"], "profile", "--json", local, r["arg"]], capture_output=True, text=True, cwd=tmp)
        js = next((l for l in reversed(p.stdout.splitlines()) if l.startswith("{")), None)
        funcs = []
        if js:
            with open(os.path.join(why_dir, name + ".profile.json"), "w") as f:
                f.write(js + "\n")
            funcs = json.loads(js).get("functions", [])[:6]
        s = subprocess.run([tools["siq"], "sir", local], capture_output=True, text=True, cwd=tmp)
        md = ["# %s: %.2fx slower than Rust (minima), N = %s" % (name, x, r["arg"]), "", "## Top functions (siq profile --json)", "", "| function | self % | total % | line |", "|---|---:|---:|---:|"]
        for fn in funcs:
            md.append("| %s | %.1f | %.1f | %s |" % (fn["name"], fn.get("self_pct", 0), fn.get("total_pct", 0), fn.get("line", "")))
        for fn in funcs[:3]:
            block = sir_block(s.stdout, fn["name"].split(".")[-1] if fn["name"] not in s.stdout else fn["name"])
            if not block:
                continue
            md += ["", "## SIR of `%s` (%d lines): operations" % (fn["name"], len(block)), "", ", ".join("%s %d" % kv for kv in op_histogram(block)[:12]), "", "Hottest 40 lines (most calls, builtins, copies, drops, field moves; inside a loop when there is one):", "", "```"] + hot_window(block) + ["```"]
        with open(os.path.join(why_dir, name + ".md"), "w") as f:
            f.write("\n".join(md) + "\n")
        top = ", ".join("%s %.0f%%" % (fn["name"], fn.get("self_pct", 0)) for fn in funcs[:3]) or "no profile"
        out.append({"name": name, "ratio": x, "summary": "%.1fx Rust; top functions by self time: %s (see why/%s.md)" % (x, top, name)})
    return out


# ---------------------------------------------------------------- main

def parse_args(argv=None):
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--siq", default="")
    ap.add_argument("--rustc", default="")
    ap.add_argument("--go", default="")
    ap.add_argument("--no-rust", action="store_true")
    ap.add_argument("--no-go", action="store_true")
    ap.add_argument("--rounds", type=int, default=9)
    ap.add_argument("--warm", type=int, default=5, help="warm compiles per program (median)")
    ap.add_argument("--div", type=int, default=1, help="divide the size of every program that takes a count")
    ap.add_argument("--only", default="", help="comma separated program names")
    ap.add_argument("--no-kernels", action="store_true")
    ap.add_argument("--kernels-only", action="store_true")
    ap.add_argument("--no-compile", action="store_true", help="skip the compile time and size section")
    ap.add_argument("--profile-why", action="store_true")
    ap.add_argument("--fresh-go-cache", action="store_true", help="a build cache of Go in the work directory (the first go build compiles the library)")
    ap.add_argument("--out", default="versus-out")
    ap.add_argument("--work", default="", help="scratch directory (kept); default is a temporary one that is removed")
    ap.add_argument("--keep", action="store_true")
    ap.add_argument("--smoke", action="store_true", help="allow fewer than 9 rounds (a check that the tool runs, not a measurement)")
    a = ap.parse_args(argv)
    if a.rounds < 9 and not a.smoke:
        ap.error("--rounds must be at least 9 (use --smoke for a quick check)")
    return a


AIW_MOD = None


def main(argv=None):
    global AIW_MOD
    a = parse_args(argv)
    a.out = os.path.abspath(a.out)
    a.work = os.path.abspath(a.work) if a.work else ""
    AIW_MOD = load_aiw()
    os.makedirs(a.out, exist_ok=True)
    res = run(a)
    text = render_markdown(res)
    with open(os.path.join(a.out, "versus.md"), "w", newline="\n") as f:
        f.write(text)
    with open(os.path.join(a.out, "versus.json"), "w") as f:
        json.dump(res, f, indent=1)
    print(text)
    print("written: %s, %s" % (os.path.join(a.out, "versus.md"), os.path.join(a.out, "versus.json")))


if __name__ == "__main__":
    main()
