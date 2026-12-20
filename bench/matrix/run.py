#!/usr/bin/env python3
"""Four-column Rust comparison matrix (SP.7): Siqod, Siqod unchecked (`SIQ_BENCH_UNCHECKED=both`),
Rust (`rustc -O`), and Rust with overflow checks (`rustc -O -C overflow-checks=on`).

    python bench/matrix/run.py [--siq PATH] [--runs N] [--suite gaps,beat-rust,flat,logscan]
        [--only NAME1,NAME2] [--layout-seed N] [--smoke] [--no-rust] [--no-unchecked]
        [--json OUT.json] [--md OUT.md]

Follows the interleaved measurement harness of `bench/perf/gaps/run.py`: 1 untimed warm-up round
when `runs > 1`, then `runs` interleaved rounds across all built columns, recording minimum, median,
maximum, and spread ((median - min) / min * 100), plus checksum equality across columns and
machine CPU load. Programs without a Rust twin are listed under `skipped`. Standard library only.
"""
import os
import sys

# Avoid shadowing Python's stdlib `bisect` module with `bench/matrix/bisect.py`.
HERE = os.path.dirname(os.path.abspath(__file__))
sys.path = [p for p in sys.path if os.path.abspath(p or ".") != HERE]

import importlib.util
import json
import platform
import shutil
import statistics
import subprocess
import tempfile
import time

ROOT = os.path.abspath(os.path.join(HERE, "..", ".."))
EXT = ".exe" if os.name == "nt" else ""

_spec = importlib.util.spec_from_file_location("matrix_table", os.path.join(HERE, "table.py"))
matrix_table = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(matrix_table)

GAPS_NAMES = [
    "g01_str_format", "g02_json_codec", "g03_map_str_keys", "g04_sort_strings",
    "g05_binary_trees", "g06_sieve", "g07_mandelbrot", "g08_nbody",
    "g09_spectral_norm", "g10_fannkuch", "g11_base64", "g12_file_io",
    "g13_revcomp", "g14_deque_window",
]

BEAT_RUST = [
    ("saxpy", "saxpy", [], {}),
    ("dot", "dot", [], {}),
    ("dot_tree", "dot_tree", [], {}),
    ("matmul", "matmul", [], {}),
    ("fib", "fib", [], {}),
    ("particles", "particles", [], {}),
    ("dispatch", "dispatch", ["dyn3"], {}),
    ("lookup", "lookup", ["hdr_match"], {}),
    ("pipe", "pipe", ["chain"], {}),
    ("reduce", "reduce", ["sum"], {"SIQ_THREADS": "1", "BR_THREADS": "1"}),
]

FLAT_NAMES = ["sort_structs", "rows", "particles", "nbody_flat"]


def cpu_load():
    """Best-effort CPU load reading without external tools."""
    try:
        if os.name == "nt":
            p = subprocess.run(
                ["powershell", "-NoProfile", "-Command",
                 "(Get-CimInstance Win32_Processor | Measure-Object -Property LoadPercentage -Average).Average"],
                capture_output=True, text=True, timeout=5,
            )
            if p.returncode == 0 and p.stdout.strip():
                return f"{float(p.stdout.strip()):.0f}%"
        elif hasattr(os, "getloadavg"):
            l1, l5, l15 = os.getloadavg()
            return f"{l1:.2f} {l5:.2f} {l15:.2f}"
    except Exception:
        pass
    return None


def once(cmd, env=None):
    e = dict(os.environ)
    if env:
        e.update(env)
    t = time.perf_counter()
    p = subprocess.run(cmd, capture_output=True, text=True, env=e)
    return (time.perf_counter() - t) * 1000.0, p.stdout.strip().replace("\r\n", "\n"), p.returncode


def build(cmd, what, env=None):
    e = dict(os.environ)
    if env:
        e.update(env)
    r = subprocess.run(cmd, capture_output=True, text=True, env=e)
    if r.returncode != 0:
        raise SystemExit(f"{what} failed:\n{(r.stdout + r.stderr).strip()[:2000]}")


def col_stats(samples):
    if not samples:
        return {"min_ms": None, "median_ms": None, "max_ms": None, "spread_pct": None, "range_ms": None}
    mn = min(samples)
    md = statistics.median(samples)
    mx = max(samples)
    spread = (md - mn) / mn * 100.0 if mn > 0 else 0.0
    return {
        "min_ms": round(mn, 3),
        "median_ms": round(md, 3),
        "max_ms": round(mx, 3),
        "spread_pct": round(spread, 2),
        "range_ms": round(mx - mn, 3),
    }


def collect_programs(suites, only, work, div, smoke):
    """Return (items, skipped) where each item is a dict describing one benchmark."""
    items = []
    skipped = []

    def keep(name):
        if only is None:
            return True
        short = name.split("_")[0]
        return name in only or short in only

    if "gaps" in suites:
        gdir = os.path.join(ROOT, "bench", "perf", "gaps")
        for n in GAPS_NAMES:
            if not keep(n):
                continue
            sq = os.path.join(gdir, n + ".sq")
            rs = os.path.join(gdir, n + ".rs")
            if not os.path.exists(rs):
                skipped.append({"suite": "gaps", "program": n, "reason": "missing .rs twin"})
                continue
            extra = [os.path.join(work, "io.bin")] if n == "g12_file_io" else []
            items.append({
                "suite": "gaps", "program": n, "sq": sq, "rs": rs,
                "args": [str(div)] + extra, "env": {},
            })

    if "beat-rust" in suites:
        bdir = os.path.join(ROOT, "bench", "beat-rust")
        for label, stem, base_args, env in BEAT_RUST:
            if not keep(label):
                continue
            sq = os.path.join(bdir, stem + ".sq")
            rs = os.path.join(bdir, stem + ".rs")
            if not os.path.exists(rs):
                skipped.append({"suite": "beat-rust", "program": label, "reason": "missing .rs twin"})
                continue
            items.append({
                "suite": "beat-rust", "program": label, "sq": sq, "rs": rs,
                "args": list(base_args) + [str(div)], "env": dict(env),
            })

    if "flat" in suites:
        fdir = os.path.join(ROOT, "bench", "perf", "flat")
        for n in FLAT_NAMES:
            if not keep(n):
                continue
            sq = os.path.join(fdir, n + ".sq")
            rs = os.path.join(fdir, n + ".rs")
            if not os.path.exists(rs):
                skipped.append({"suite": "flat", "program": n, "reason": "missing .rs twin"})
                continue
            items.append({
                "suite": "flat", "program": n, "sq": sq, "rs": rs,
                "args": [], "env": {},
            })

    if "logscan" in suites and keep("logscan"):
        ldir = os.path.join(ROOT, "bench", "logscan")
        sq = os.path.join(ldir, "logscan.sq")
        rs = os.path.join(ldir, "logscan.rs")
        if not os.path.exists(rs):
            skipped.append({"suite": "logscan", "program": "logscan", "reason": "missing .rs twin"})
        else:
            log_bytes = 500_000 if smoke else 50_000_000
            log_path = os.path.join(work, f"log-{log_bytes}.txt")
            subprocess.run(
                [sys.executable, os.path.join(ldir, "gen.py"), log_path, str(log_bytes), "1"],
                check=True, capture_output=True,
            )
            items.append({
                "suite": "logscan", "program": "logscan", "sq": sq, "rs": rs,
                "args": [log_path], "env": {},
            })

    return items, skipped


def main(argv):
    a = list(argv)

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

    if "-h" in a or "--help" in a:
        print(__doc__)
        return 0

    smoke = opt("--smoke", flag=True)
    no_rust = opt("--no-rust", flag=True)
    no_unchecked = opt("--no-unchecked", flag=True)
    siq = opt("--siq", os.environ.get("SIQ") or os.path.join(ROOT, "bin", "siq"))
    runs = int(opt("--runs", 1 if smoke else 5))
    suites_raw = opt("--suite", "gaps,beat-rust,flat,logscan")
    suites = [s.strip() for s in suites_raw.split(",") if s.strip()]
    only_raw = opt("--only", None)
    only = [x.strip() for x in only_raw.split(",") if x.strip()] if only_raw else None
    layout_seed = opt("--layout-seed", None)
    json_out = opt("--json", None)
    md_out = opt("--md", None)
    div = 100 if smoke else 1

    if os.name == "nt" and not siq.endswith(".exe") and os.path.exists(siq + ".exe"):
        siq += ".exe"
    rustc = None if no_rust else shutil.which("rustc")
    can_unchecked = (not no_unchecked) and (platform.machine().lower() in ("amd64", "x86_64"))

    base_tmp = os.environ.get("SIQOD_TEST_TMP") or None
    if base_tmp:
        os.makedirs(base_tmp, exist_ok=True)
    work = tempfile.mkdtemp(prefix="siqod-matrix-", dir=base_tmp)

    load_start = cpu_load()
    results = []
    bad = 0
    try:
        items, skipped = collect_programs(suites, only, work, div, smoke)
        sq_build_env = {}
        if layout_seed is not None:
            sq_build_env["SIQ_LAYOUT_SEED"] = str(layout_seed)

        for it in items:
            key = f"{it['suite']}_{it['program']}"
            systems = []

            sx = os.path.join(work, key + "_sq" + EXT)
            build([siq, "build", it["sq"], "-o", sx], f"siq build {key}", env=sq_build_env)
            systems.append(("sq", sx))

            if can_unchecked:
                sux = os.path.join(work, key + "_sq_unchk" + EXT)
                uenv = dict(sq_build_env)
                uenv["SIQ_BENCH_UNCHECKED"] = "both"
                build([siq, "build", it["sq"], "-o", sux], f"siq build (unchecked) {key}", env=uenv)
                systems.append(("sq_unchk", sux))

            if rustc:
                for tag, flags in (("rs", []), ("rs_ovf", ["-C", "overflow-checks=on"])):
                    rx = os.path.join(work, f"{key}_{tag}{EXT}")
                    build([rustc, "-O", "--edition", "2021"] + flags + ["-o", rx, it["rs"]], f"rustc {tag} {key}")
                    systems.append((tag, rx))

            cmds = {tag: [exe] + it["args"] for tag, exe in systems}
            if runs > 1:
                for c in cmds.values():
                    once(c, env=it["env"])

            times = {t: [] for t in cmds}
            outs = {t: set() for t in cmds}
            for _ in range(runs):
                for t, c in cmds.items():
                    ms, out, rc = once(c, env=it["env"])
                    outs[t].add(out if rc == 0 else f"EXIT {rc}")
                    if rc == 0:
                        times[t].append(ms)

            ok = len(outs["sq"]) == 1 and all(outs[t] == outs["sq"] for t in outs)
            if not ok:
                bad += 1
            sample = next(iter(outs["sq"])) if outs["sq"] else ""
            row = {
                "suite": it["suite"],
                "program": it["program"],
                "ok": ok,
                "checksum": sample,
                "columns": {t: col_stats(v) for t, v in times.items()},
            }
            results.append(row)

            # Remove built binaries per program to keep scratch dir small.
            for _, exe in systems:
                try:
                    os.remove(exe)
                except OSError:
                    pass

        data = {
            "meta": {
                "runs": runs,
                "smoke": smoke,
                "div": div,
                "layout_seed": layout_seed,
                "cpu_load": load_start,
                "machine": platform.machine(),
                "os": platform.system(),
                "rustc": rustc is not None,
            },
            "results": results,
            "skipped": skipped,
        }
        if json_out:
            with open(json_out, "w", encoding="utf-8", newline="\n") as f:
                json.dump(data, f, indent=2)
                f.write("\n")
        md = matrix_table.render(data)
        if md_out:
            with open(md_out, "w", encoding="utf-8", newline="\n") as f:
                f.write(md)
        sys.stdout.write(md)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
