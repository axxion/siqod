"""Smoke test of the kit with three public throwaway tasks (eval/fixtures): build, plan, check, finish, score, with the
oracle and the noise solver. No model, no network, nothing private is read. Needs python; the Siqod and Rust parts run
when `siq` and `rustc` exist. Set EVAL_SCRATCH to put the scratch folder somewhere (default: the system temp folder).

    python eval/selftest.py
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)


def main():
    import sheet_census
    sheet_census.selftest()
    import visible_first
    visible_first.selftest()
    scratch = tempfile.mkdtemp(prefix="siqeval-selftest-", dir=os.environ.get("EVAL_SCRATCH") or None)
    try:
        priv = os.path.join(scratch, "private")
        man = os.path.join(scratch, "manifest.json")
        r = subprocess.run([sys.executable, os.path.join(HERE, "build_tasks.py"), "--src", os.path.join(HERE, "fixtures", "src"),
                            "--alt", os.path.join(HERE, "fixtures", "alt"), "--out", priv, "--manifest", man, "--fixtures", "--expect", "3"],
                           capture_output=True, text=True)
        print(r.stdout.strip(), r.stderr.strip())
        assert r.returncode == 0, "build failed"
        os.environ["EVAL_TASKS"] = os.path.join(priv, "tasks")
        os.environ["EVAL_MANIFEST"] = man
        os.environ["EVAL_RUNS"] = os.path.join(scratch, "runs")
        os.environ["EVAL_TIME"] = "3"
        import dry_run
        import run
        import score
        refs = os.path.join(priv, "author", "ref")
        langs = run.available_langs()
        ids = sorted(json.load(open(man))["tasks"])
        sys.argv = ["dry_run", "--refs", refs, "--tasks", ",".join(ids)]
        dry_run.main()
        for m in ("oracle", "noise"):
            res = run.read_jsonl(run.results_path(m))
            assert len(res) == len(ids) * len(langs), f"{m}: {len(res)} results"
        orc = run.read_jsonl(run.results_path("oracle"))
        assert all(x["first_pass"] for x in orc), "the oracle must pass every first check"
        rows = score.dedup(score.load([os.environ["EVAL_RUNS"]], []))
        out = []
        for m in ("noise", "oracle"):
            score.analyse(rows, m, out)
        print("\n".join(out[:12]))
        # a tampered task set must be refused
        tp = os.path.join(priv, "tasks", ids[0], "prompt.md")
        with open(tp, "a", newline="\n") as f:
            f.write("x\n")
        try:
            run.verify_taskset()
            raise AssertionError("a changed task was not noticed")
        except SystemExit:
            pass
        print("harness selftest passed")
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


if __name__ == "__main__":
    main()
