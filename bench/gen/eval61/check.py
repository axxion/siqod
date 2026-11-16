"""Check one answer file against the cases of one task (6.1 phase A).

    python check.py --task NNN --lang siqod|python|rust|go|ts --answer FILE [--log LOGDIR] [--json] [--final]

stdout is the SHORT message a solver reads (`PASS: all 5 cases`, the compiler's message, or the first failing case
with the expected and the printed line). `--json` prints the full result instead (per-case pass, diff, wall time,
peak memory, sizes, tokens), the orchestrator's view. `--out FILE` also writes the JSON to a file.

With `--log LOGDIR` every call is appended to LOGDIR/checks.jsonl: time, role, call number, the result (without the
long diffs of passing cases) and the answer file is copied to LOGDIR/answers/NNN.<ext> so that the first try and the
final answer are known afterwards. Roles: `check` (a solver call: counted, at most --max-calls, default 4: the first
is the first-try score, the later ones are repairs; a fifth call is refused and not counted) and `final` (the
orchestrator's grading of the last answer, repeated --repeat times for the performance axis: not counted).

Limits: --time per case (default 10 s), --mem in MB (default 1024). --no-typecheck skips tsc for ts.
Exit status: 0 pass, 1 fail or compile error, 3 no checks left.

`--set large --task a01 --answer DIR` checks a DIRECTORY of files against one of the 30 larger tasks (large.py):
the build, then the task's black-box driver; `--os wsl` runs everything in WSL (default: Windows; Go is always WSL).
`--time` and `--mem` then mean seconds per test (default 20) and megabytes (default 1024); `--total` the seconds for all tests.
"""
import argparse
import datetime
import json
import os
import shutil
import sys

import harness
import large

MAX_CALLS = 4


def read_log(logdir):
    p = os.path.join(logdir, "checks.jsonl")
    if not os.path.exists(p):
        return []
    with open(p, encoding="utf-8") as f:
        return [json.loads(line) for line in f if line.strip()]


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--task", required=True, help="task number, e.g. 007")
    ap.add_argument("--lang", required=True, choices=harness.LANGS)
    ap.add_argument("--answer", required=True)
    ap.add_argument("--log")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--out")
    ap.add_argument("--final", action="store_true", help="orchestrator grading call (role final)")
    ap.add_argument("--repeat", type=int, default=None, help="runs per case, the fastest counts (default 1, 3 with --final)")
    ap.add_argument("--max-calls", type=int, default=MAX_CALLS)
    ap.add_argument("--time", type=float, default=harness.TIME_LIMIT)
    ap.add_argument("--mem", type=int, default=harness.MEM_LIMIT_MB)
    ap.add_argument("--no-typecheck", action="store_true")
    ap.add_argument("--set", choices=("small", "large"), default="small")
    ap.add_argument("--os", choices=("win", "wsl"), default="win", help="large set: where everything runs (default win; Go is always WSL)")
    ap.add_argument("--total", type=float, default=large.TOTAL_TIMEOUT, help="large set: seconds for all the tests of one check")
    a = ap.parse_args(argv)
    is_large = a.set == "large"
    if is_large:
        if a.time == harness.TIME_LIMIT:
            a.time = large.TEST_TIMEOUT
        a.task = large.resolve(a.task)
    for s in (sys.stdout, sys.stderr):
        try:
            s.reconfigure(encoding="utf-8")
        except Exception:
            pass

    role = "final" if a.final else "check"
    calls = [r for r in read_log(a.log) if r["role"] == "check" and not r.get("refused")] if a.log else []
    call_no = len(calls) + 1
    if role == "check" and a.log and call_no > a.max_calls:
        msg = f"No checks left: {a.max_calls} calls were used. Stop and keep your last answer."
        with open(os.path.join(a.log, "checks.jsonl"), "a", encoding="utf-8") as f:
            f.write(json.dumps({"ts": datetime.datetime.now().isoformat(timespec="seconds"), "role": role, "refused": True,
                                "task": a.task, "lang": a.lang}) + "\n")
        print(msg)
        return 3
    if is_large and not os.path.isdir(a.answer):
        print(f"No answer directory at {a.answer}")
        return 1
    if not is_large and not os.path.isfile(a.answer):
        print(f"No answer file at {a.answer}")
        return 1

    repeat = a.repeat or (3 if a.final else 1)
    if is_large:
        res = large.evaluate(a.lang, a.task, a.answer, a.os, a.time, a.total, a.mem, a.final, a.repeat or 2, not a.no_typecheck)
        if role == "final":
            res["toolchain"] = large.toolchain(a.lang, a.os)
        msg = large.human_large(res, call_no if role == "check" and a.log else None, a.max_calls)
    else:
        res = harness.evaluate(a.lang, a.task, a.answer, a.time, a.mem, repeat, not a.no_typecheck)
        if role == "final":
            res["toolchain"] = harness.toolchain(a.lang)
        msg = harness.human(res, call_no if role == "check" and a.log else None, a.max_calls)
    res["message"] = msg
    res["message_tokens"] = harness.count_tokens(msg)
    res["role"] = role
    res["call"] = call_no if role == "check" else None

    if a.log:
        os.makedirs(os.path.join(a.log, "answers"), exist_ok=True)
        ext = "" if is_large else harness.EXT[a.lang]
        stem = f"{call_no:02d}" if role == "check" else "final"
        if is_large:
            large.snapshot(a.answer, os.path.join(a.log, "answers", stem))
        else:
            shutil.copyfile(a.answer, os.path.join(a.log, "answers", stem + ext))
        slim = dict(res)
        slim["per_case"] = [c if not c["ok"] else {k: v for k, v in c.items() if k not in ("diff", "stderr")}
                            for c in res["per_case"]]
        if is_large and role == "check":
            slim["perf_per_test"] = None
        with open(os.path.join(a.log, "checks.jsonl"), "a", encoding="utf-8") as f:
            f.write(json.dumps({"ts": datetime.datetime.now().isoformat(timespec="seconds"), "role": role, "call": res["call"],
                                "result": slim}, ensure_ascii=False) + "\n")
    if a.out:
        with open(a.out, "w", encoding="utf-8") as f:
            json.dump(res, f, ensure_ascii=False, indent=1)
    print(json.dumps(res, ensure_ascii=False, indent=1) if a.json else msg)
    return 0 if res["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
