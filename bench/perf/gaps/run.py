"""Fourteen programs of an independent audit (items 9.318 to 9.329 of docs/tasks.md): each is `gNN_name.sq` and a std-only Rust twin
`gNN_name.rs` that print the same line.

    python run.py [--siq path/to/siq] [--runs N] [--only g06,g13] [--smoke] [--md out.md]

Siqod is built with `siq build`, Rust with `rustc -O` (and, as a second column, `-C overflow-checks=on`). The three are run
interleaved, N rounds (default 15) after one untimed round; the table has the minimum and the median of the wall time in
milliseconds, the spread, and the ratio of the minima Siqod / Rust. The checksums must be equal (else the run fails). `--smoke`
is one round of a hundredth of the size. Scratch files go to the directory of TMPDIR/TMP/TEMP and are removed. Nothing is
downloaded. `g12_file_io` writes and reads 64 MiB: its ratio depends on the disk and is not comparable between machines.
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
NAMES = ["g01_str_format", "g02_json_codec", "g03_map_str_keys", "g04_sort_strings", "g05_binary_trees", "g06_sieve",
         "g07_mandelbrot", "g08_nbody", "g09_spectral_norm", "g10_fannkuch", "g11_base64", "g12_file_io",
         "g13_revcomp", "g14_deque_window"]


def once(cmd):
    t = time.perf_counter()
    p = subprocess.run(cmd, capture_output=True, text=True)
    return (time.perf_counter() - t) * 1000.0, p.stdout.strip(), p.returncode


def build(cmd, what):
    r = subprocess.run(cmd, capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"{what} failed:\n{(r.stdout + r.stderr).strip()[:2000]}")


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

    smoke = opt("--smoke", flag=True)
    siq = opt("--siq", os.environ.get("SIQ") or os.path.join(HERE, "..", "..", "..", "bin", "siq"))
    runs = int(opt("--runs", 1 if smoke else 15))
    only = opt("--only", None)
    md = opt("--md", None)
    div = 100 if smoke else 1
    if os.name == "nt" and not siq.endswith(".exe"):
        siq += ".exe"
    rustc = shutil.which("rustc")
    if rustc is None:
        print("rustc not found: Siqod only, no ratios")
    names = [n for n in NAMES if only is None or n.split("_")[0] in only.split(",")]
    work = tempfile.mkdtemp(prefix="siqod-gaps-")
    rows = []
    bad = 0
    try:
        for n in names:
            sx = os.path.join(work, n + "_sq" + EXT)
            build([siq, "build", os.path.join(HERE, n + ".sq"), "-o", sx], "siq build " + n)
            systems = [("sq", sx)]
            if rustc:
                for tag, flags in (("rs", []), ("rs_ovf", ["-C", "overflow-checks=on"])):
                    rx = os.path.join(work, f"{n}_{tag}{EXT}")
                    build([rustc, "-O", "--edition", "2021"] + flags + ["-o", rx, os.path.join(HERE, n + ".rs")], "rustc " + n)
                    systems.append((tag, rx))
            extra = [os.path.join(work, "io.bin")] if n == "g12_file_io" else []
            cmds = {tag: [exe, str(div)] + extra for tag, exe in systems}
            if runs > 1:
                for c in cmds.values():
                    once(c)
            times = {t: [] for t in cmds}
            outs = {t: set() for t in cmds}
            for _ in range(runs):
                for t, c in cmds.items():
                    ms, out, rc = once(c)
                    outs[t].add(out if rc == 0 else f"EXIT {rc}")
                    if rc == 0:
                        times[t].append(ms)
            ok = len(outs["sq"]) == 1 and all(outs[t] == outs["sq"] for t in outs)
            bad += 0 if ok else 1
            mn = {t: min(v) if v else 0.0 for t, v in times.items()}
            md_ = statistics.median(times["sq"]) if times["sq"] else 0.0
            ratio = f"{mn['sq'] / mn['rs']:.2f}" if "rs" in mn and mn["rs"] else "-"
            spread = (md_ - mn["sq"]) / mn["sq"] * 100.0 if mn["sq"] else 0.0
            row = (f"| {n} | {mn['sq']:.1f} / {md_:.1f} | {spread:.0f}% | {mn.get('rs', 0):.1f} | {mn.get('rs_ovf', 0):.1f} | "
                   f"{ratio} | {'equal' if ok else 'DIFFERENT'}: {next(iter(outs['sq']))[:30]} |")
            rows.append(row)
            print(row)
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if md:
        with open(md, "w", encoding="utf-8", newline="\n") as f:
            f.write("| program | Siqod ms (min / med) | spread | Rust ms | Rust +overflow checks ms | Siqod / Rust | checksum |\n"
                    "|---|---|---|---|---|---|---|\n" + "\n".join(rows) + "\n")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
