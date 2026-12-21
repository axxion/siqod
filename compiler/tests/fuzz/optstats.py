#!/usr/bin/env python3
"""Aggregate optimizer pass and rule fire counts (`--opt-stats`) over generated seeds (9.311).

    python optstats.py --siq PATH/TO/siq --work DIR --seeds 1 1000 [--batch 20] [--jobs 4] [--json OUT.json]

Each batch is compiled in its own scratch directory so `.siq-optdbg.cfg`/`.siq-optdbg.log` never collide across
workers. Honors `SIQ_FUZZ_POLICY`, `SIQ_FUZZ_SWARM`, and `SIQ_FUZZ_BLOCKS` via `blocks.build_file`.
"""
import argparse
import collections
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import blocks  # noqa: E402


def parse_stats(stderr_text):
    counts = collections.Counter()
    seen_keys = []
    for line in stderr_text.splitlines():
        if line.startswith("OPT-STAT: "):
            parts = line.split()
            if len(parts) == 3:
                k = parts[1]
                v = int(parts[2])
                if k not in counts:
                    seen_keys.append(k)
                counts[k] += v
    return counts, seen_keys


def run_batch(siq, work, first, count, extra_flags):
    bdir = os.path.join(work, f"b{first}")
    os.makedirs(bdir, exist_ok=True)
    try:
        src = os.path.join(bdir, "prog.sq")
        exe = os.path.join(bdir, "prog.exe")
        text = blocks.build_file(first, count)
        with open(src, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
        cmd = [siq, "build", src, "-o", exe, "--opt-stats"] + extra_flags
        p = subprocess.run(cmd, cwd=bdir, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=180)
        counts, keys = parse_stats(p.stderr)
        return first, p.returncode, counts, keys, p.stderr if p.returncode != 0 else ""
    finally:
        shutil.rmtree(bdir, ignore_errors=True)


def main(argv=None):
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", required=True)
    ap.add_argument("--work", required=True)
    ap.add_argument("--seeds", nargs=2, type=int, default=[1, 1000], metavar=("FIRST", "COUNT"))
    ap.add_argument("--batch", type=int, default=20)
    ap.add_argument("--jobs", type=int, default=4)
    ap.add_argument("--opt", default="", help="Optional --opt=... flag passed to siq build")
    ap.add_argument("--json", default="", help="Write full JSON summary to this path")
    a = ap.parse_args(argv)

    siq = os.path.abspath(a.siq)
    work = os.path.abspath(a.work)
    os.makedirs(work, exist_ok=True)
    extra = [f"--opt={a.opt}"] if a.opt else []

    first, count = a.seeds
    batches = []
    cur = first
    end = first + count
    while cur < end:
        n = min(a.batch, end - cur)
        batches.append((cur, n))
        cur += n

    t0 = time.time()
    total = collections.Counter()
    all_keys = []
    seen_set = set()
    failures = []

    with concurrent.futures.ThreadPoolExecutor(max_workers=a.jobs) as ex:
        futs = [ex.submit(run_batch, siq, work, s, n, extra) for s, n in batches]
        done = 0
        for fut in concurrent.futures.as_completed(futs):
            s, rc, c, keys, err = fut.result()
            done += 1
            for k in keys:
                if k not in seen_set:
                    seen_set.add(k)
                    all_keys.append(k)
            total.update(c)
            if rc != 0:
                failures.append((s, rc, err[:400]))
            if done % 10 == 0 or done == len(batches):
                print(f"... {done}/{len(batches)} batches ({time.time() - t0:.1f}s)", file=sys.stderr, flush=True)

    elapsed = time.time() - t0
    passes = [k for k in all_keys if k.startswith("pass:")]
    rules = [k for k in all_keys if not k.startswith("pass:")]
    pass_total = sum(total[k] for k in passes)
    rule_total = sum(total[k] for k in rules)
    zero_passes = [k for k in passes if total[k] == 0]
    zero_rules = [k for k in rules if total[k] == 0]

    print(f"seeds={first}..{first + count - 1} ({count}), policy={os.environ.get('SIQ_FUZZ_POLICY', '')!r}, swarm={os.environ.get('SIQ_FUZZ_SWARM', '1')}, elapsed={elapsed:.1f}s, failures={len(failures)}")
    print(f"pass_firings={pass_total}, rule_firings={rule_total}, total={pass_total + rule_total}")
    print(f"passes_fired={len(passes) - len(zero_passes)}/{len(passes)}, rules_fired={len(rules) - len(zero_rules)}/{len(rules)}, never_fired_total={len(zero_passes) + len(zero_rules)}/{len(all_keys)}")
    print("\n--- PASSES ---")
    for k in passes:
        print(f"  {k:32s} {total[k]:8d}")
    print("\n--- RULES ---")
    for k in rules:
        print(f"  {k:32s} {total[k]:8d}")
    print(f"\n--- NEVER FIRED ({len(zero_passes) + len(zero_rules)}) ---")
    for k in zero_passes + zero_rules:
        print(f"  {k}")

    if failures:
        print(f"\n--- BUILD FAILURES ({len(failures)}) ---", file=sys.stderr)
        for s, rc, err in failures[:5]:
            print(f"  batch {s} rc={rc}: {err}", file=sys.stderr)

    if a.json:
        out = {
            "first": first,
            "count": count,
            "policy": os.environ.get("SIQ_FUZZ_POLICY", ""),
            "swarm": os.environ.get("SIQ_FUZZ_SWARM", "1"),
            "elapsed_s": round(elapsed, 2),
            "failures": len(failures),
            "pass_total": pass_total,
            "rule_total": rule_total,
            "counts": {k: total[k] for k in all_keys},
            "never_fired_passes": zero_passes,
            "never_fired_rules": zero_rules,
        }
        with open(a.json, "w", encoding="utf-8", newline="\n") as f:
            json.dump(out, f, indent=2, sort_keys=False)

    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
