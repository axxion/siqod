"""A solver run without a model: the protocol end to end with canned answers (no model is called).

    python dry_run.py [--root DIR] [--lang L] [--task NNN]

Sets up a run with prepare_run.py, plays the agent (a failing first answer, a compile error or wrong output, then the
reference), runs the check wrapper of the scratch directory, looks a topic up for Siqod, then grades the run with
finish_run.py and prints result.json. Used to prove the plumbing; the main session can run it before a real batch.
"""
import argparse
import json
import os
import shutil
import subprocess
import sys
import tempfile

import finish_run
import harness
import prepare_run

HERE = harness.HERE
REF = os.path.join(HERE, "reference")


def reference(lang, task):
    folder = os.path.join(HERE, "..", "reference", lang) if lang in ("siqod", "python") else os.path.join(REF, lang)
    for name in sorted(os.listdir(folder)):
        if name.startswith(task) and name.endswith(harness.EXT[lang]):
            return os.path.join(folder, name)
    raise SystemExit(f"no reference of task {task} in {lang}")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.join(tempfile.gettempdir(), "t61a_dry"))
    ap.add_argument("--lang", default="siqod")
    ap.add_argument("--task", default="003")
    a = ap.parse_args()
    run = prepare_run.prepare(a.task, a.lang, "dry", os.path.abspath(a.root))
    work = os.path.join(run, "work")
    ans = os.path.join(work, "answer" + harness.EXT[a.lang])
    failing = os.path.join(REF, "failing", a.lang, "wrong" + harness.EXT[a.lang])
    steps = [failing, reference(a.lang, a.task)]
    for i, src in enumerate(steps, 1):
        shutil.copyfile(src, ans)
        if i == 2 and a.lang == "siqod":
            r = subprocess.run([sys.executable, "siq.py", "topic", "list"], cwd=work, capture_output=True, text=True)
            print("siq.py topic list ->", len(r.stdout), "characters")
        r = subprocess.run([sys.executable, "check.py"], cwd=work, capture_output=True, text=True, encoding="utf-8")
        print(f"--- check {i} (exit {r.returncode})\n{r.stdout.rstrip()}")
    r = subprocess.run([sys.executable, "check.py"], cwd=work, capture_output=True, text=True, encoding="utf-8")
    print("--- check 3 (exit %d)\n%s" % (r.returncode, r.stdout.rstrip()))
    res = finish_run.finish(run, {"input": 1200, "output": 400, "total": 1600, "cache_read": 2000, "turns": 4, "seconds": 12.5}, "")
    print(json.dumps(res, indent=1))


if __name__ == "__main__":
    main()
