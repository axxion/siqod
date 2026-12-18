"""A dry run of the whole pipeline with no model: plan, resume, check, finish, score.

Two scripted solvers stand in for the external agents:
  oracle  copies the reference solution of the task in the language of the unit (every unit passes at the first check);
  noise   fails in a predictable way, decided by a hash of (task, language): the share of first-try passes differs by
          language on purpose (Siqod lower), a part of the units compiles badly, crashes, times out or is wrong at the
          first check and is repaired later, a part never passes.
This is NOT a run of the evaluation: its numbers mean nothing about any language, they only prove the pipeline.

    python eval/dry_run.py --refs DIR --tasks id1,id2,... [--runs DIR]

DIR holds the references: ID.py (always), ID.sq, ID.rs, ID.go (when they exist); a task is used only if it has one for
every language that this machine can run. Set EVAL_TASKS, EVAL_MANIFEST (the kit under test) and EVAL_RUNS (where the
runs go, outside the repository) before calling it; `selftest.py` does that for the public fixtures.
"""
import argparse
import hashlib
import os
import shutil
import sys
import types

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import common  # noqa: E402
import run  # noqa: E402

BROKEN = {
    "compile": {"siqod": 'fn main(){ let x:Int="a" }\n', "python": "def (:\n", "rust": "fn main( {\n", "go": "package main\nfunc main( {\n"},
    "wrong": {"siqod": 'fn main(){ print("0") }\n', "python": "print(0)\n", "rust": 'fn main(){ println!("0"); }\n',
              "go": 'package main\nimport "fmt"\nfunc main(){ fmt.Println(0) }\n'},
    "crash": {"siqod": 'fn main(){ let xs:List[Int]=[]\nprint("{xs[3]}") }\n', "python": "raise SystemExit(3)\n",
              "rust": "fn main(){ std::process::exit(3); }\n", "go": 'package main\nimport "os"\nfunc main(){ os.Exit(3) }\n'},
    "loop": {"siqod": "fn main(){ while true {} }\n", "python": "while True: pass\n", "rust": "fn main(){ loop {} }\n",
             "go": "package main\nfunc main(){ for {} }\n"},
}
# behaviours: the list of what the solver writes at checks 1, 2, 3, 4 ("ref" = the reference solution)
BEHAVE = {
    "ok": ["ref"], "compile_then_ok": ["compile", "ref"], "wrong2_then_ok": ["wrong", "wrong", "ref"], "crash_then_ok": ["crash", "ref"],
    "loop_then_ok": ["loop", "wrong", "ref"], "never": ["wrong", "wrong", "wrong", "wrong"],
}
# cumulative thresholds per language (the first-try pass share differs on purpose)
PROFILE = {
    "siqod": [("ok", 0.45), ("compile_then_ok", 0.65), ("wrong2_then_ok", 0.75), ("crash_then_ok", 0.85), ("loop_then_ok", 0.9), ("never", 1.0)],
    "python": [("ok", 0.8), ("compile_then_ok", 0.83), ("wrong2_then_ok", 0.93), ("crash_then_ok", 0.97), ("loop_then_ok", 0.98), ("never", 1.0)],
    "rust": [("ok", 0.7), ("compile_then_ok", 0.85), ("wrong2_then_ok", 0.93), ("crash_then_ok", 0.96), ("loop_then_ok", 0.97), ("never", 1.0)],
    "go": [("ok", 0.7), ("compile_then_ok", 0.85), ("wrong2_then_ok", 0.93), ("crash_then_ok", 0.96), ("loop_then_ok", 0.97), ("never", 1.0)],
}


def behaviour(task, lang):
    x = int(hashlib.sha256(f"noise/{task}/{lang}".encode()).hexdigest()[:8], 16) / 0xFFFFFFFF
    for name, th in PROFILE[lang]:
        if x <= th:
            return name
    return "never"


def write_solution(work, lang, content):
    with open(os.path.join(work, "solution" + common.EXT[lang]), "w", encoding="utf-8", newline="\n") as f:
        f.write(content)


def drive(model, refs, verbose=True):
    sched = run.load_schedule(model)
    done = run.done_set(model)
    shown = 0
    while True:
        cb = run.current_batch(sched, done)
        if cb is None:
            break
        for u in [u for u in sched["units"] if u["batch"] == cb and run.unit_name(u) not in done]:
            work, rel = run.prepare_unit(model, sched, u)
            ref = open(os.path.join(refs, u["task"] + common.EXT[u["lang"]]), encoding="utf-8").read()
            plan = BEHAVE["ok"] if model == "oracle" else BEHAVE[behaviour(u["task"], u["lang"])]
            for k in range(common.MAX_ATTEMPTS):
                what = plan[min(k, len(plan) - 1)] if k < len(plan) else plan[-1]
                write_solution(work, u["lang"], ref if what == "ref" else BROKEN[what][u["lang"]])
                if verbose and shown < 3 and what != "ref" and k == 0:
                    shown += 1
                    print(f"--- sample feedback ({u['lang']}, scripted '{what}') ---")
                    run.cmd_check(types.SimpleNamespace(workdir=work))
                else:
                    import io
                    import contextlib
                    with contextlib.redirect_stdout(io.StringIO()):
                        run.cmd_check(types.SimpleNamespace(workdir=work))
                if os.path.exists(os.path.join(work, ".closed")):
                    break
            import io
            import contextlib
            with contextlib.redirect_stdout(io.StringIO()):
                run.cmd_finish(types.SimpleNamespace(workdir=work, abandon=False))
            done.add(run.unit_name(u))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--refs", required=True)
    ap.add_argument("--tasks", required=True)
    ap.add_argument("--models", default="oracle,noise")
    a = ap.parse_args()
    langs = [l for l in run.available_langs() if l in ("siqod", "python", "rust")]
    ids = [t for t in a.tasks.split(",") if all(os.path.exists(os.path.join(a.refs, t + common.EXT[l])) for l in langs)]
    if not ids:
        raise SystemExit("no task has a reference in every available language")
    print(f"languages here: {', '.join(langs)}; tasks: {len(ids)}")
    for m in a.models.split(","):
        run.cmd_plan(types.SimpleNamespace(model=m, seed=run.DEFAULT_SEED, langs="", tasks=",".join(ids)))
        drive(m, a.refs)
        res = run.read_jsonl(run.results_path(m))
        print(f"{m}: {len(res)} units finished, {sum(r['first_pass'] for r in res)} first-try passes, {sum(r['solved'] for r in res)} solved")


if __name__ == "__main__":
    main()
