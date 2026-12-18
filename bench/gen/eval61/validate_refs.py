"""Run the reference solutions through check.py: the proof that the cases and the runners agree.

    python validate_refs.py [--lang siqod,python,rust,go,ts] [--jobs 4] [--json out.json]

References: `../reference/siqod/NNN-slug.sq` and `../reference/python/NNN-slug.py` (100 and 25) and
`reference/<lang>/NNN.<ext>` of this directory (rust, go, ts: a hand-written sample). Prints one line per answer that does
not pass and the per-language pass counts and mean seconds per check (measured with --jobs 1 for honest timings).
"""
import argparse
import concurrent.futures
import glob
import json
import os
import sys
import time

import harness

HERE = harness.HERE


def refs(lang):
    if lang in ("siqod", "python"):
        folder = {"siqod": "siqod", "python": "python"}[lang]
        pat = os.path.join(HERE, "..", "reference", folder, "*" + harness.EXT[lang])
        return {os.path.basename(p)[:3]: p for p in sorted(glob.glob(pat))}
    pat = os.path.join(HERE, "reference", lang, "*" + harness.EXT[lang])
    return {os.path.basename(p)[:3]: p for p in sorted(glob.glob(pat))}


def check_cases():
    """cases.json against the reference functions of make_tasks.py (the expected lines are never typed by hand)."""
    sys.path.insert(0, os.path.join(HERE, ".."))
    import make_tasks
    bad = 0
    for i, (slug, text, cases, ref) in enumerate(make_tasks.TASKS, 1):
        _, meta = harness.load_task(f"{i:03d}")
        got = [(c["args"], c["expected"]) for c in meta["cases"]]
        want = [(c, ref(c)) for c in cases]
        if got != want or meta["slug"] != slug:
            bad += 1
            print(f"cases of {i:03d}-{slug} differ from make_tasks.py")
    print(f"cases.json against make_tasks.py: {len(make_tasks.TASKS) - bad} of {len(make_tasks.TASKS)} identical")
    return bad


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--lang", default=",".join(harness.LANGS))
    ap.add_argument("--jobs", type=int, default=1)
    ap.add_argument("--json")
    ap.add_argument("--cases", action="store_true", help="only compare cases.json with make_tasks.py")
    a = ap.parse_args()
    if a.cases:
        return 1 if check_cases() else 0
    out = {}
    bad = 0
    for lang in a.lang.split(","):
        rs = refs(lang)
        t0 = time.perf_counter()

        def one(item):
            num, path = item
            t = time.perf_counter()
            r = harness.evaluate(lang, num, path)
            return num, r, time.perf_counter() - t

        with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
            results = list(ex.map(one, rs.items()))
        total = time.perf_counter() - t0
        ok = 0
        for num, r, secs in results:
            if r["passed"]:
                ok += 1
            else:
                bad += 1
                print(f"[{lang}] {num} FAIL\n{harness.human(r)}\n")
        out[lang] = {"answers": len(results), "passed": ok, "seconds_total": round(total, 1),
                     "seconds_per_check": round(total / max(len(results), 1), 2),
                     "failed": [num for num, r, _ in results if not r["passed"]]}
        print(f"{lang}: {ok} of {len(results)} pass, {total:.1f} s in total, {total / max(len(results), 1):.2f} s per check (jobs={a.jobs})")
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(out, f, indent=1)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
