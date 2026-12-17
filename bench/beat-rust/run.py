"""9.183: the beat-rust suite. Siqod against two Rust twins on eight classes of workload.

    python run.py [--siq path/to/siq] [--runs N] [--div D] [--classes 1,3,8] [--md out.md] [--no-rust]
                  [--list] [--smoke] [--bench-unchecked MODE]

Every workload `STEM` is `STEM.sq` (a program written as a user would write it), `STEM.rs` (idiomatic std-only Rust),
`STEM_tuned.rs` (hand-tuned std-only Rust) and, for a few, extra twins (`STEM_collect.rs`, `STEM_partials.rs`). Programs take
the variant as the first argument and a divisor of their size as the second (`--div`; the smoke runs use it).
All forms of a variant must print the same line (extra twins marked `info` are the exception: they are shown, not compared).
Siqod is built with `siq build`, Rust with `rustc -O` (skipped, with a line in the output, when `rustc` is not on the
path or with `--no-rust`). The systems are run interleaved (A B C A B C ...), N rounds (default 15); the table has the minimum and
the median of the wall time in milliseconds, the spread ((median - min) / min), the peak working set in MiB where the
operating system says it (Windows, Linux), and the ratio Siqod / better Rust twin (minima). `A/A` is a copy of the Siqod
executable run in the same rounds: its minimum must be within 2 percent of the Siqod minimum, else the table of that row is
noise and the row says so. Nothing is downloaded; scratch files go to the directory of TMPDIR/TMP/TEMP and are removed.
`--bench-unchecked MODE` (9.184) builds Siqod with SIQ_BENCH_UNCHECKED=MODE and adds the columns of the checked build.
"""
import os
import shutil
import statistics
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = ".exe" if os.name == "nt" else ""

# class number, title, [(label, stem, args, env)], flat (also build Siqod with --flat-lists), extra twins [(suffix, info)]
THREADS = (1, 2, 4, 8, 24)
# Variants whose stem has a `STEM_x.rs` (a Rust twin tuned further, std only) or a `STEM_x.sq` (Siqod written the way the
# tuned Rust is: fused loops, structure of arrays, packed keys, a hand-cut task scope). Both must print the same line.
EXPERT_RS = {"lookup": {"hdr_phash", "tick_phash"}, "text": {"lines", "keys"}, "dispatch": {"dyn3", "dyn12"},
             "tree": {"bst", "ast"}, "pipe": {"chain", "maps", "flat"}, "particles": {"particles"},
             "reduce": {f"{t}thr" for t in (1, 2, 4, 8, 24)}}
EXPERT_SQ = {"text": {"lines", "keys"}, "tree": {"bst"}, "pipe": {"chain", "maps", "flat"}, "rows": {"rows"},
             "reduce": {f"{t}thr" for t in (1, 2, 4, 8, 24)}}
UNCHECKED_NAMES = {"bounds": "no-bounds", "overflow": "no-overflow", "both": "no-checks"}
CLASSES = [
    (1, "static lookup (header names, tickers)",
     [(f"{k}_{m}", "lookup", [f"{k}_{m}"], {}) for k in ("hdr", "tick") for m in ("match", "map", "phash")], False, []),
    (2, "short texts (43-byte lines, short keys)",
     [("lines", "text", ["lines"], {}), ("keys", "text", ["keys"], {})], False, []),
    (3, "dyn and closure dispatch",
     [(m, "dispatch", [m], {}) for m in ("dyn3", "dyn12", "clos3")], False, []),
    (4, "persistent tree and AST rewrite",
     [("bst", "tree", ["bst"], {}), ("ast", "tree", ["ast"], {})], False, []),
    (5, "multi-pass pipelines (1M elements)",
     [(m, "pipe", [m], {}) for m in ("chain", "maps", "flat")], False, [("collect", False)]),
    (6, "cache-bound records",
     [("rows", "rows", [], {}), ("particles", "particles", [], {})], True, []),
    (7, "deterministic parallel float reduction (10^7)",
     [(f"{t}thr", "reduce", ["sum"], {"SIQ_THREADS": str(t), "BR_THREADS": str(t)}) for t in THREADS], False,
     [("partials", True)]),
    (8, "control: dense float loops, fib, SHA-256 (Siqod should lose)",
     [("matmul_f64", "matmul", [], {}), ("matmul_f64_lib", "matmul", [], {}), ("saxpy", "saxpy", [], {}), ("dot_f64", "dot", [], {}),
      ("dot_f64_tree", "dot_tree", [], {}), ("dot_i64", "idot", [], {}), ("fib", "fib", [], {}), ("sha256", "sha256", [], {})], False, []),
]


def peak_mib(p, ru=None):
    """Peak working set of a finished child in MiB, if the platform can say (else 0)."""
    if os.name != "nt":
        # ru_maxrss is in kilobytes on Linux and in bytes on macOS; a forked child inherits the harness's own image, so
        # the figure has a floor of about 14 MiB.
        return (ru.ru_maxrss / (1048576.0 if sys.platform == "darwin" else 1024.0)) if ru is not None else 0.0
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
    GetProcessMemoryInfo = ctypes.windll.psapi.GetProcessMemoryInfo
    GetProcessMemoryInfo.argtypes = [wintypes.HANDLE, ctypes.POINTER(C), wintypes.DWORD]
    ok = GetProcessMemoryInfo(wintypes.HANDLE(int(p._handle)), ctypes.byref(c), c.cb)
    return c.PeakWorkingSetSize / 1048576.0 if ok else 0.0


def once(cmd, env):
    """One run: (milliseconds, peak MiB, stdout, return code)."""
    e = dict(os.environ)
    e.pop("SIQ_THREADS", None)
    e.update(env)
    t = time.perf_counter()
    p = subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True, env=e)
    if os.name == "nt":
        out, _ = p.communicate()
        dt = time.perf_counter() - t
        return dt * 1000.0, peak_mib(p), out.strip(), p.returncode
    out = p.stdout.read()
    p.stderr.read()
    _, status, ru = os.wait4(p.pid, 0)
    dt = time.perf_counter() - t
    p.returncode = 0 if os.WIFEXITED(status) and os.WEXITSTATUS(status) == 0 else 1
    return dt * 1000.0, peak_mib(p, ru), out.strip(), p.returncode


def build_siq(siq, src, exe, flags, envx):
    e = dict(os.environ)
    e.update(envx)
    r = subprocess.run([siq, "build", src, "-o", exe] + flags, capture_output=True, text=True, env=e)
    if r.returncode:
        raise SystemExit(f"siq build {os.path.basename(src)} failed:\n{(r.stdout + r.stderr).strip()[:2000]}")


def build_rust(rustc, src, exe):
    r = subprocess.run([rustc, "-O", "--edition", "2021", "-o", exe, src], capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"rustc {os.path.basename(src)} failed:\n{(r.stdout + r.stderr).strip()[:2000]}")


def main():
    args = sys.argv[1:]

    def opt(name, default=None, flag=False):
        if name in args:
            i = args.index(name)
            if flag:
                del args[i]
                return True
            v = args[i + 1]
            del args[i:i + 2]
            return v
        return False if flag else default

    smoke = opt("--smoke", flag=True)
    no_rust = opt("--no-rust", flag=True)
    listing = opt("--list", flag=True)
    siq = opt("--siq", os.environ.get("SIQ") or os.path.join(HERE, "..", "..", "bin", "siq"))
    runs = int(opt("--runs", 1 if smoke else 15))
    div = int(opt("--div", 100 if smoke else 1))
    classes = opt("--classes", None)
    md = opt("--md", None)
    unchecked = [m for m in (opt("--bench-unchecked", "") or "").split(",") if m]
    for m in unchecked:
        if m not in UNCHECKED_NAMES:
            raise SystemExit(f"--bench-unchecked takes bounds, overflow or both (comma separated), not {m}")
    want = {int(x) for x in classes.split(",")} if classes else None
    if listing:
        for num, title, variants, flat, extra in CLASSES:
            print(num, title, [v[0] for v in variants])
        return 0
    if os.name == "nt" and not siq.endswith(".exe"):
        siq += ".exe"
    rustc = None if (no_rust or unchecked) else shutil.which("rustc")
    notes = []
    if rustc is None:
        notes.append("rustc not found or disabled: Siqod only, no ratios")
        print(notes[-1])
    work = tempfile.mkdtemp(prefix="siqod-beatrust-")
    lines = []
    bad = 0
    built = {}
    try:
        for num, title, variants, flat, extra in CLASSES:
            if want is not None and num not in want:
                continue
            print(f"\nclass {num}: {title}")
            lines.append(f"\n### Class {num}: {title}\n")
            if unchecked:
                hdr = ("| variant | checked ms | " + " | ".join(UNCHECKED_NAMES[m] + " ms" for m in unchecked)
                       + " | checked / no-checks | checksum |")
                lines.append(hdr)
                lines.append("|" + "---|" * (4 + len(unchecked)))
            else:
                hdr = ("| variant | Siqod ms (min / med) | spread | A/A | Rust ms | Rust tuned ms | MiB Siqod / Rust | "
                       "Siqod / better Rust | checksum |")
                lines.append(hdr)
                lines.append("|" + "---|" * 9)
            for label, stem, vargs, env in variants:
                if stem not in built:
                    systems = []
                    sx = os.path.join(work, stem + "_siq" + EXT)
                    build_siq(siq, os.path.join(HERE, stem + ".sq"), sx, [], {})
                    systems.append(["siq", sx, False])
                    for mode in unchecked:
                        ux = os.path.join(work, stem + "_" + mode + EXT)
                        build_siq(siq, os.path.join(HERE, stem + ".sq"), ux, [], {"SIQ_BENCH_UNCHECKED": mode})
                        systems.append([UNCHECKED_NAMES[mode], ux, False])
                    if flat:
                        fx = os.path.join(work, stem + "_flat" + EXT)
                        build_siq(siq, os.path.join(HERE, stem + ".sq"), fx, ["--flat-lists"], {})
                        systems.append(["siq-flat", fx, False])
                    aa = os.path.join(work, stem + "_aa" + EXT)
                    shutil.copyfile(sx, aa)
                    shutil.copymode(sx, aa)
                    systems.append(["A/A", aa, False])
                    xs = os.path.join(HERE, stem + "_x.sq")
                    if os.path.exists(xs) and stem in EXPERT_SQ:
                        xx = os.path.join(work, stem + "_xsq" + EXT)
                        build_siq(siq, xs, xx, [], {})
                        systems.append(["siq-x", xx, False])
                    if rustc:
                        twins = [("rust", stem + ".rs", False), ("tuned", stem + "_tuned.rs", False)]
                        twins += [(sfx, f"{stem}_{sfx}.rs", info) for sfx, info in extra]
                        for name, f, info in twins:
                            src = os.path.join(HERE, f)
                            if not os.path.exists(src):
                                continue
                            rx = os.path.join(work, f[:-3] + "_rs" + EXT)
                            build_rust(rustc, src, rx)
                            systems.append([name, rx, info])
                        xr = os.path.join(HERE, stem + "_x.rs")
                        if os.path.exists(xr) and stem in EXPERT_RS:
                            rx = os.path.join(work, stem + "_xrs" + EXT)
                            build_rust(rustc, xr, rx)
                            systems.append(["rust-x", rx, False])
                    built[stem] = systems
                systems = [s for s in built[stem]
                           if (s[0] != "siq-x" or label in EXPERT_SQ.get(stem, ())) and
                           (s[0] != "rust-x" or label in EXPERT_RS.get(stem, ()))]
                cargs = (vargs or [label]) + [str(div)]
                best = {s[0]: 1e18 for s in systems}
                allt = {s[0]: [] for s in systems}
                mem = {s[0]: 0.0 for s in systems}
                outs = {s[0]: set() for s in systems}
                if runs > 1:
                    # one untimed round: the first run of a new executable pays for the operating system's scan of it
                    for name, exe, info in systems:
                        once([exe] + cargs, env)
                for _ in range(runs):
                    for name, exe, info in systems:
                        ms, mib, out, rc = once([exe] + cargs, env)
                        if rc:
                            outs[name].add(f"EXIT {rc}")
                        best[name] = min(best[name], ms)
                        allt[name].append(ms)
                        mem[name] = max(mem[name], mib)
                        outs[name].add(out)
                ref = outs["siq"]
                same = all(outs[n] == ref for n, _, info in systems if not info) and len(ref) == 1 and not any(
                    o.startswith("EXIT") for o in ref)
                if not same:
                    bad += 1
                med = {n: statistics.median(v) for n, v in allt.items()}
                spread = (med["siq"] - best["siq"]) / best["siq"] * 100.0
                aa = (best["A/A"] / best["siq"] - 1.0) * 100.0
                rs = [best[n] for n, _, info in systems if n in ("rust", "tuned")]
                ratio = f"{best['siq'] / min(rs):.2f}" if rs else "-"
                rust_ms = f"{best['rust']:.1f}" if "rust" in best else "-"
                tuned_ms = f"{best['tuned']:.1f}" if "tuned" in best else "-"
                rmem = [mem[n] for n in ("rust", "tuned") if n in mem]
                mems = f"{mem['siq']:.0f} / {min(rmem):.0f}" if rmem and mem["siq"] else "-"
                chk = ("equal: " if same else "DIFFERENT: ") + (next(iter(ref)) if len(ref) == 1 else "several")
                if len(chk) > 40:
                    chk = chk[:37] + "..."
                extras = [f"{n} {best[n]:.1f}" for n, _, info in systems if n not in ("siq", "A/A", "rust", "tuned")]
                if "rust-x" in best:
                    extras.append(f"Siqod / best Rust incl. rust-x {best['siq'] / min(rs + [best['rust-x']]):.2f}")
                if "siq-x" in best and rs:
                    extras.append(f"siq-x / best Rust {best['siq-x'] / min(rs + ([best['rust-x']] if 'rust-x' in best else [])):.2f}")
                aa_cell = f"{aa:+.1f}%" + (" (noisy)" if abs(aa) > 2.0 else "")
                if unchecked:
                    cells = " | ".join(f"{best[UNCHECKED_NAMES[m]]:.1f}" for m in unchecked)
                    both = best.get("no-checks")
                    tax = f"{best['siq'] / both:.2f}" if both else "-"
                    row = f"| {label} | {best['siq']:.1f} | {cells} | {tax} | {chk} |"
                else:
                    row = (f"| {label} | {best['siq']:.1f} / {med['siq']:.1f} | {spread:.0f}% | {aa_cell} | {rust_ms} | {tuned_ms} | "
                           f"{mems} | {ratio} | {chk} |")
                lines.append(row)
                if extras and not unchecked:
                    lines.append(f"|  | other forms (ms): {', '.join(extras)} | | | | | | | |")
                print(row)
                if extras:
                    print("      other forms (ms):", ", ".join(extras))
                if len(ref) > 1 or not same:
                    for n, _, info in systems:
                        print("   ", n, sorted(outs[n])[:3])
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if md:
        with open(md, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(notes + lines) + "\n")
    if bad:
        print(f"\n{bad} variant(s) with different checksums or a failed run")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
