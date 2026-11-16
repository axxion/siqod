"""The runs of a stage of the 6.1 matrix: prepare them, list what is pending (see PROTOCOL.md, "Stages").

    python plan.py --stage 0|1|2|all --models sonnet,opus --root D:\\t61runs [--langs siqod,python,rust,go,ts] [--tasks 001,002]
                   [--prepare]      create the scratch directories and prompts of every run not yet prepared
                   [--status]       count prepared, graded (result.json) and pending runs

Prints one JSON object per line: {"model", "lang", "task", "run", "work", "prompt", "graded"}. `run` is the directory
prepare_run.py made; the agent starts in `work` with the text of `prompt` as its whole instruction. Stages:
    0  smoke       3 tasks (001, 061, 095), every language, first model: proves the launch with real agents
    1  calibration 20 tasks (every fifth: 005, 010, ... 100), every language, first model
    2  the 100 tasks, every language, every model (runs already graded are skipped, so stage 1 is reused)
Order inside a stage: task, then language, then model; nothing depends on the order.
"""
import argparse
import json
import os
import sys
import tempfile

import harness
import prepare_run

STAGES = {"0": ["001", "061", "095"], "1": [f"{i:03d}" for i in range(5, 101, 5)]}


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--stage", default="2")
    ap.add_argument("--models", required=True)
    ap.add_argument("--langs", default=",".join(harness.LANGS))
    ap.add_argument("--tasks")
    ap.add_argument("--root", default=os.path.join(tempfile.gettempdir(), "t61runs"))
    ap.add_argument("--prepare", action="store_true")
    ap.add_argument("--status", action="store_true")
    a = ap.parse_args()
    models = a.models.split(",")
    stage = a.stage
    tasks = a.tasks.split(",") if a.tasks else (STAGES.get(stage) or [f"{i:03d}" for i in range(1, 101)])
    if stage in ("0", "1") and not a.tasks:
        models = models[:1]
    root = os.path.abspath(a.root)
    counts = {"prepared": 0, "graded": 0, "pending": 0}
    for t in tasks:
        for lang in a.langs.split(","):
            for m in models:
                run = os.path.join(root, m, lang, t)
                graded = os.path.exists(os.path.join(run, "result.json"))
                if graded:
                    counts["graded"] += 1
                    if not a.status:
                        continue
                else:
                    counts["pending"] += 1
                if not os.path.exists(os.path.join(run, "prompt.md")):
                    if a.prepare:
                        prepare_run.prepare(t, lang, m, root)
                        counts["prepared"] += 1
                    elif not a.status:
                        print(json.dumps({"model": m, "lang": lang, "task": t, "run": run, "prepared": False}))
                        continue
                if not a.status:
                    print(json.dumps({"model": m, "lang": lang, "task": t, "run": run, "work": os.path.join(run, "work"),
                                      "prompt": os.path.join(run, "prompt.md"), "graded": graded}))
    if a.status or a.prepare:
        print(json.dumps(counts), file=sys.stderr)


if __name__ == "__main__":
    main()
