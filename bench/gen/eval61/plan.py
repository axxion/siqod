"""The runs of a stage of the 6.1 matrix: prepare them, list what is pending (see PROTOCOL.md, "Stages").

    python plan.py --stage 0|1|2|all --models sonnet,opus --root D:\\t61runs [--langs siqod,python,rust,go,ts] [--tasks 001,002]
                   [--samples N]    N independent runs of every (model, language, task): directories `TASK#1` ... `TASK#N`
                                    (one sample, the default, keeps the plain `TASK` directory of the older layout)
                   [--prepare]      create the scratch directories and prompts of every run not yet prepared
                   [--status]       count prepared, graded (result.json) and pending runs

Prints one JSON object per line: {"model", "lang", "task", "run", "work", "prompt", "graded"}. `run` is the directory
prepare_run.py made; the agent starts in `work` with the text of `prompt` as its whole instruction. Stages:
    0  smoke       3 tasks (001, 061, 095), every language, first model: proves the launch with real agents
    1  calibration 20 tasks (every fifth: 005, 010, ... 100), every language, first model
    2  the 100 tasks, every language, every model (runs already graded are skipped, so stage 1 is reused)
With `--set large` (the 30 larger tasks, answers are directories; see PROTOCOL.md "The 30 larger tasks"): stages `smoke`
(a01-ledger, b01-http-kv, f01-library-loans, every language, first model: 15 runs) and `full` (all 30, every language, every
model), `--os win|wsl` is passed to the check commands (default win; Go always WSL). `--tasks a01,b0` takes prefixes.
Order inside a stage: task, then language, then model; nothing depends on the order.
"""
import argparse
import json
import os
import sys
import tempfile

import harness
import large
import prepare_run

LARGE_STAGES = {"smoke": ["a01-ledger", "b01-http-kv", "f01-library-loans"]}
STAGES = {"0": ["001", "061", "095"], "1": [f"{i:03d}" for i in range(5, 101, 5)]}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--stage", default=None, help="small set: 0, 1, 2; large set: smoke, full (default: 2 / full)")
    ap.add_argument("--models", required=True)
    ap.add_argument("--langs", default=",".join(harness.LANGS))
    ap.add_argument("--tasks")
    ap.add_argument("--root", default=os.path.join(tempfile.gettempdir(), "t61runs"))
    ap.add_argument("--samples", type=int, default=1, help="runs per (model, language, task): TASK#1 ... TASK#N when above 1")
    ap.add_argument("--prepare", action="store_true")
    ap.add_argument("--status", action="store_true")
    ap.add_argument("--set", choices=("small", "large"), default="small")
    ap.add_argument("--os", choices=("win", "wsl"), default="win")
    a = ap.parse_args()
    models = a.models.split(",")
    stage = a.stage or ("full" if a.set == "large" else "2")
    if a.set == "large":
        if stage == "2":
            stage = "full"
        tasks = [large.resolve(t) for t in a.tasks.split(",")] if a.tasks else (LARGE_STAGES.get(stage) or large.task_ids())
        if stage == "smoke" and not a.tasks:
            models = models[:1]
    else:
        tasks = a.tasks.split(",") if a.tasks else (STAGES.get(stage) or [f"{i:03d}" for i in range(1, 101)])
        if stage in ("0", "1") and not a.tasks:
            models = models[:1]
    root = os.path.abspath(a.root)
    counts = {"prepared": 0, "graded": 0, "pending": 0}
    for t in tasks:
        for lang in a.langs.split(","):
            for m, k in ((m, k) for m in models for k in range(1, max(1, a.samples) + 1)):
                run = os.path.join(root, m, lang, t if a.samples <= 1 else f"{t}#{k}")
                graded = os.path.exists(os.path.join(run, "result.json"))
                if graded:
                    counts["graded"] += 1
                    if not a.status:
                        continue
                else:
                    counts["pending"] += 1
                if not os.path.exists(os.path.join(run, "prompt.md")):
                    if a.prepare:
                        prepare_run.prepare(t, lang, m, root, a.set, a.os, k if a.samples > 1 else None)
                        counts["prepared"] += 1
                    elif not a.status:
                        print(json.dumps({"model": m, "lang": lang, "task": t, "sample": k, "run": run, "prepared": False}))
                        continue
                if not a.status:
                    print(json.dumps({"model": m, "lang": lang, "task": t, "sample": k, "run": run, "work": os.path.join(run, "work"),
                                      "prompt": os.path.join(run, "prompt.md"), "graded": graded}))
    if a.status or a.prepare:
        print(json.dumps(counts), file=sys.stderr)


if __name__ == "__main__":
    main()
