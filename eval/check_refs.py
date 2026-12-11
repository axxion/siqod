"""Check second references against the hidden vectors through the same code path as `run.py check`.

    python eval/check_refs.py REFDIR LANG [--tasks id,id,...] [--jobs N]

REFDIR holds ID.py, ID.sq, ID.rs, ID.go (the author's references). Every task that has a file for LANG is built and run on all
of its cases (the visible ones and the hidden ones); the table says how many cases pass. Uses EVAL_TASKS and EVAL_MANIFEST like run.py."""
import argparse
import os
import shutil
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import common  # noqa: E402
import run  # noqa: E402


def check_one(refdir, lang, tid, scratch):
    src = os.path.join(refdir, tid + common.EXT[lang])
    build = os.path.join(scratch, f"{tid}-{lang}")
    shutil.rmtree(build, ignore_errors=True)
    os.makedirs(build)
    shutil.copyfile(src, os.path.join(build, "solution" + common.EXT[lang]))
    task = common.load_task(common.tasks_dir(), tid)
    ev = run.evaluate(lang, build, task)
    if not ev["compile_ok"]:
        return tid, False, "compile: " + ev["message"][:300].replace("\n", " ")
    bad = [i + 1 for i, c in enumerate(ev["cases"]) if not c["ok"]]
    shutil.rmtree(build, ignore_errors=True)
    return tid, not bad, f"{len(ev['cases']) - len(bad)}/{len(ev['cases'])} pass" + (f", failing cases {bad[:6]}" if bad else "")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("refdir")
    ap.add_argument("lang", choices=common.LANGS)
    ap.add_argument("--tasks", default="")
    ap.add_argument("--jobs", type=int, default=1)
    a = ap.parse_args()
    ids = [t for t in sorted(common.load_manifest()["tasks"]) if os.path.exists(os.path.join(a.refdir, t + common.EXT[a.lang]))]
    if a.tasks:
        ids = [t for t in ids if t in a.tasks.split(",")]
    scratch = tempfile.mkdtemp(prefix="siqeval-refs-", dir=os.environ.get("EVAL_SCRATCH") or None)
    try:
        with ThreadPoolExecutor(a.jobs) as ex:
            results = list(ex.map(lambda t: check_one(a.refdir, a.lang, t, scratch), ids))
    finally:
        shutil.rmtree(scratch, ignore_errors=True)
    for tid, ok, msg in results:
        print(f"{tid} {'PASS' if ok else 'FAIL'} {msg}")
    print(f"{a.lang}: {sum(1 for r in results if r[1])} of {len(results)} references pass all cases")
    sys.exit(0 if all(r[1] for r in results) else 1)


if __name__ == "__main__":
    main()
