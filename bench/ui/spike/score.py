"""Score the answers of one model on the UI spike, and make the repair messages.

    python score.py table ANSWERS_DIR [--json OUT] [--md]
    python score.py repair SHAPE TASK ANSWER.sq       the message to send back, or `pass`

ANSWERS_DIR is `answers/MODEL`, holding `frame/` and `elm/`; in each, per task, the first answer `NN_name.sq` and
the repairs `NN_name.r1.sq`, `.r2.sq`, `.r3.sq` (at most three). Optional `NN_name.json` per task: the API's own
counts, `{"read": n, "written": n}` summed over the attempts.

An attempt is *compiled* when `siq check` accepts it, and *passes* when its dump equals `tasks/NN_name/expected.txt`
step for step. A repair message is the compiler's `check --brief` lines when it does not compile, else the first step
whose dump differs (what was expected, what was printed), or the run's error.

Per shape the table has: compiled first try, passed first try, passed within three repairs, repairs spent per task
that passed, tokens read (the prompt of `prompt.py` plus every repair message), tokens written (every answer), and
the five most frequent compiler codes and failures. A run that the time limit ended counts as failed.
"""

import collections
import glob
import json
import os
import re
import sys

import prompt as P
import run

HERE = os.path.dirname(os.path.abspath(__file__))
SUFFIX = ["", ".r1", ".r2", ".r3"]


def attempt(shape, task, path):
    """(compiled, passed, message) of one answer file."""
    d = P.task_dir(task)
    ccode, ctext = run.check(shape, path)
    code_lines = [l for l in ctext.split("\n") if "error" in l]
    if ccode != 0 or code_lines:
        return False, False, ctext
    want = open(os.path.join(d, "expected.txt"), encoding="utf8").read().replace("\r\n", "\n")
    rc, out, err = run.run(shape, path, os.path.join(d, "script.txt"))
    if rc != 0:
        return True, False, "the program failed:\n" + err.strip()
    msg = run.diff(want, out)
    return True, not msg, msg


def repair(shape, task, path):
    c, p, msg = attempt(shape, task, path)
    return "pass" if p else msg


def codes(text):
    return re.findall(r"\b([EW]\d{4})\b", text)


def score_shape(root, shape):
    d = os.path.join(root, shape)
    rows = []
    fails = collections.Counter()
    for task_dir in sorted(x for x in glob.glob(os.path.join(HERE, "tasks", "*")) if os.path.isdir(x)):
        task = os.path.basename(task_dir)
        first = os.path.join(d, task + ".sq")
        if not os.path.exists(first):
            continue
        base = P.tokens(P.prompt(shape, task))
        read, written = base, 0
        compiled_first = passed_first = False
        solved_at = None
        n = 0
        for k, suf in enumerate(SUFFIX):
            path = os.path.join(d, task + suf + ".sq")
            if not os.path.exists(path):
                break
            n = k
            c, p, msg = attempt(shape, task, path)
            written += P.tokens(open(path, encoding="utf8").read())
            if k == 0:
                compiled_first, passed_first = c, p
            if p:
                solved_at = k
                break
            fails.update(codes(msg) or (["wrong-output"] if c else ["compile"]))
            if k < 3:
                read += P.tokens(msg)
        api = os.path.join(d, task + ".json")
        rep = json.load(open(api)) if os.path.exists(api) else {}
        rows.append({"task": task, "compiled_first": compiled_first, "passed_first": passed_first, "solved_at": solved_at,
                     "attempts": n + 1, "read": read, "written": written, "api": rep})
    return rows, fails


def summary(rows, fails):
    n = len(rows)
    if not n:
        return {}
    solved = [r for r in rows if r["solved_at"] is not None]
    return {
        "tasks": n,
        "compiled_first": sum(r["compiled_first"] for r in rows),
        "passed_first": sum(r["passed_first"] for r in rows),
        "passed_within_3": len(solved),
        "repairs_per_solved": round(sum(r["solved_at"] for r in solved) / max(1, len(solved)), 2),
        "tokens_read_per_task": round(sum(r["read"] for r in rows) / n, 1),
        "tokens_written_per_task": round(sum(r["written"] for r in rows) / n, 1),
        "top_failures": fails.most_common(5),
    }


def table(root, md=False, out_json=None):
    result = {}
    for shape in ("frame", "elm"):
        rows, fails = score_shape(root, shape)
        result[shape] = {"rows": rows, "summary": summary(rows, fails)}
    tasks = sorted({r["task"] for s in result.values() for r in s["rows"]})
    by = {s: {r["task"]: r for r in result[s]["rows"]} for s in result}

    def cell(r):
        if r is None:
            return "-"
        if r["passed_first"]:
            return "pass"
        if r["solved_at"] is not None:
            return f"r{r['solved_at']}"
        return "FAIL" if r["compiled_first"] else "FAIL(c)"

    sep = " | " if md else "  "
    print(sep.join(["task".ljust(16), "frame".ljust(8), "elm".ljust(8)]))
    if md:
        print("|---|---|---|")
    for t in tasks:
        print(sep.join([t.ljust(16), cell(by["frame"].get(t)).ljust(8), cell(by["elm"].get(t)).ljust(8)]))
    print("\n(pass: first try; rN: passed after N repairs; FAIL: not within 3; FAIL(c): and the first answer did not compile)\n")
    keys = ["tasks", "compiled_first", "passed_first", "passed_within_3", "repairs_per_solved", "tokens_read_per_task", "tokens_written_per_task", "top_failures"]
    for k in keys:
        print(sep.join([k.ljust(24), str(result["frame"]["summary"].get(k, "-")).ljust(30), str(result["elm"]["summary"].get(k, "-"))]))
    if out_json:
        json.dump(result, open(out_json, "w", encoding="utf8"), indent=2)


def main():
    a = [x for x in sys.argv[1:] if not x.startswith("--")]
    if a[:1] == ["table"] and len(a) >= 2:
        out = sys.argv[sys.argv.index("--json") + 1] if "--json" in sys.argv else None
        if out and out in a:
            a.remove(out)
        table(a[1], md="--md" in sys.argv, out_json=out)
    elif a[:1] == ["repair"] and len(a) == 4:
        print(repair(a[1], a[2], a[3]))
    else:
        sys.exit(__doc__)


if __name__ == "__main__":
    main()
