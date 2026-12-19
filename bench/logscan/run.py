#!/usr/bin/env python3
"""The logscan benchmark: builds `logscan.sq` (Siqod) and `logscan.rs` (rustc -O, standard library only), writes the log with `gen.py`, checks that both print the same bytes and
prints the best time of each over a few runs and their ratio. Python 3 standard library only; nothing is downloaded.

    python run.py --siq PATH-TO-SIQ [--std DIR] [--bytes 50000000] [--runs 3] [--tmp DIR] [--no-rust]

`--std DIR` builds the Siqod program against a copy of the library (to measure a change before the compiler carries it). The Rust twin is a hand-written matcher, the
floor for the work, not a regex engine; the ratio says how far a pattern engine is from code written for these three patterns.
"""
import argparse, os, shutil, subprocess, sys, time

HERE = os.path.dirname(os.path.abspath(__file__))

def timed(cmd, runs):
    best, out = None, None
    for _ in range(runs):
        t = time.perf_counter()
        p = subprocess.run(cmd, capture_output=True)
        dt = time.perf_counter() - t
        if p.returncode != 0:
            sys.exit("%s failed: %s" % (cmd, p.stderr.decode(errors="replace")[:400]))
        out = p.stdout
        best = dt if best is None else min(best, dt)
    return best, out

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", default=os.environ.get("SIQ") or shutil.which("siq"))
    ap.add_argument("--std")
    ap.add_argument("--bytes", type=int, default=50_000_000)
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--tmp", default=os.path.join(HERE, "target"))
    ap.add_argument("--no-rust", action="store_true")
    a = ap.parse_args()
    if not a.siq:
        sys.exit("no compiler: pass --siq PATH (or set SIQ)")
    os.makedirs(a.tmp, exist_ok=True)
    exe = ".exe" if os.name == "nt" else ""
    log = os.path.join(a.tmp, "log-%d.txt" % a.bytes)
    if not os.path.exists(log):
        subprocess.run([sys.executable, os.path.join(HERE, "gen.py"), log, str(a.bytes), "1"], check=True)
    sq = os.path.join(a.tmp, "logscan" + exe)
    cmd = [a.siq, "build", os.path.join(HERE, "logscan.sq"), "-o", sq]
    if a.std:
        cmd[2:2] = ["--std", a.std]
    subprocess.run(cmd, check=True, capture_output=True)
    t_sq, out_sq = timed([sq, log], a.runs)
    mb = os.path.getsize(log) / 1e6
    print("siqod  %7.3f s  %6.1f MB/s" % (t_sq, mb / t_sq))
    if a.no_rust:
        return
    rs = os.path.join(a.tmp, "logscan_rs" + exe)
    subprocess.run(["rustc", "--edition", "2021", "-O", os.path.join(HERE, "logscan.rs"), "-o", rs], check=True, capture_output=True)
    t_rs, out_rs = timed([rs, log], a.runs)
    print("rust   %7.3f s  %6.1f MB/s" % (t_rs, mb / t_rs))
    if out_sq.replace(b"\r\n", b"\n") != out_rs.replace(b"\r\n", b"\n"):
        sys.exit("the two programs print different bytes:\n--- siqod\n%s\n--- rust\n%s" % (out_sq.decode(errors="replace"), out_rs.decode(errors="replace")))
    print("same output; ratio siqod/rust = %.1f" % (t_sq / t_rs))

main()
