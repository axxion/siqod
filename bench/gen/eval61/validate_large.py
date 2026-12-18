"""Proof that the large-task runners work, without a model (6.1d): the references pass, the buggy programs fail the same tests.

    python validate_large.py [--only a01 f0 ...] [--langs siqod,python,rust,go,ts] [--os win|wsl] [--kinds ref,buggy]
                             [--final] [--json OUT] [--show] [--strays]

For every task and language that has a program in `bench/gen/eval61_large/TASK/ref/LANG` (and `buggy/LANG` for the repair tasks)
the program is staged into the answer layout and checked through large.evaluate, exactly as check.py --set large does.
Expected: every `ref` passes every test; every `buggy` fails, and fails exactly the tests that the buggy Python (the first
language written) fails, so that the five languages ask the same repair question; the failing report a solver gets
is printed with --show. --final also grades like finish_run (every passing test alone behind measure.py: cpu, wall, memory).
--strays checks after every task that no process of a check (and no new listener) is left, on the host and in WSL.
Prints one line per (task, language, kind) with the seconds of the check (build, driver).
"""
import argparse
import json
import os
import shutil
import sys
import tempfile
import time

import harness
import large
import strays


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--only", nargs="*", default=[])
    ap.add_argument("--langs", default=",".join(harness.LANGS))
    ap.add_argument("--os", choices=("win", "wsl"), default="win")
    ap.add_argument("--kinds", default="ref,buggy")
    ap.add_argument("--final", action="store_true")
    ap.add_argument("--repeat", type=int, default=2)
    ap.add_argument("--json")
    ap.add_argument("--show", action="store_true")
    ap.add_argument("--strays", action="store_true")
    a = ap.parse_args()
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    ids = [t for t in large.task_ids() if not a.only or any(t.startswith(o) for o in a.only)]
    work = tempfile.mkdtemp(prefix="t61h_val_")
    rows, bad = [], 0
    before = strays.snapshot() if a.strays else None
    try:
        for tid in ids:
            failing_ref = {}
            for kind in a.kinds.split(","):
                if kind == "buggy" and not large.is_repair(tid):
                    continue
                for lang in a.langs.split(","):
                    src = large.program_dir(tid, lang, kind)
                    if not src:
                        continue
                    ans = os.path.join(work, tid, kind, lang, "answer")
                    shutil.rmtree(ans, ignore_errors=True)
                    large.stage_program(src, lang, ans)
                    t0 = time.perf_counter()
                    r = large.evaluate(lang, tid, ans, a.os, final=a.final, repeat=a.repeat)
                    secs = time.perf_counter() - t0
                    failed = sorted(t["name"] for t in r["per_case"] if not t["ok"])
                    problems = []
                    if kind == "ref" and not r["passed"]:
                        problems.append("the reference does not pass")
                    if kind == "buggy":
                        if r["passed"]:
                            problems.append("the buggy program passes every test")
                        elif not r["compiled"]:
                            problems.append("the buggy program does not compile")
                        failing_ref.setdefault("python" if lang == "python" else lang, failed)
                    row = {"task": tid, "lang": lang, "kind": kind, "os": r["os"], "passed": r["passed"], "tests": f"{r['cases_passed']}/{r['cases_total']}",
                           "compile_s": r["compile_s"], "driver_s": r["driver_s"], "check_s": round(secs, 1), "tokens": r["answer_tokens"],
                           "failed": failed, "problems": problems, "note": r["note"], "perf": r.get("perf_per_test"),
                           "cpu_total_s": r.get("cpu_total_s"), "peak_mb": r.get("peak_mb")}
                    rows.append(row)
                    if kind == "buggy" and lang != "python":
                        py = next((x for x in rows if x["task"] == tid and x["kind"] == "buggy" and x["lang"] == "python"), None)
                        if py and py["failed"] != failed:
                            row["problems"].append(f"fails other tests than the Python one: {failed} against {py['failed']}")
                    flag = "ok  " if not row["problems"] else "BAD "
                    bad += 1 if row["problems"] else 0
                    print(f"{flag}{tid:20} {lang:7} {kind:5} {row['tests']:>6} build {r['compile_s']:5.1f}s tests {r['driver_s']:5.1f}s total {secs:5.1f}s "
                          f"tokens {r['answer_tokens']:5d}  {'; '.join(row['problems'])}", flush=True)
                    if not r["compiled"] and (kind == "ref" or a.show):
                        print("      " + r["compile_message"][:600].replace("\n", "\n      "))
                    if (a.show or (kind == "ref" and not r["passed"])) and r["compiled"]:
                        print("      " + large.human_large(r).replace("\n", "\n      ")[:2500])
            if a.strays:
                procs, new = strays.find(before)
                if procs:
                    bad += 1
                    print(f"BAD stray after {tid}: processes {procs}", flush=True)
                if new:
                    print(f"note: new listeners after {tid}: {new} (other applications start and stop listeners too; a leftover of a check "
                          f"would also show as a process with `t61l-` in its command line)", flush=True)
                if procs or new:
                    rows.append({"task": tid, "stray": [list(map(str, p)) for p in procs], "listeners": [list(map(str, x)) for x in new]})
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(rows, f, indent=1)
    n = sum(1 for r in rows if "lang" in r)
    print(f"{n} programs checked, {bad} problems")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
