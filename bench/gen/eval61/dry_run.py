"""A solver run without a model: the protocol end to end with canned answers (no model is called).

    python dry_run.py [--root DIR] [--lang L] [--task NNN]

With `--set large` the answers are directories (see PROTOCOL.md): check 1 is a stub that compiles and prints nothing (a repair task starts
from its buggy program instead), check 2 the reference with a syntax error added, check 3 the reference; `--os wsl` runs it in WSL.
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
import large
import prepare_run

HERE = harness.HERE
REF = os.path.join(HERE, "reference")


def reference(lang, task):
    folder = os.path.join(HERE, "..", "reference", lang) if lang in ("siqod", "python") else os.path.join(REF, lang)
    for name in sorted(os.listdir(folder)):
        if name.startswith(task) and name.endswith(harness.EXT[lang]):
            return os.path.join(folder, name)
    raise SystemExit(f"no reference of task {task} in {lang}")


STUBS = {"python": ("main.py", "print()\n"), "ts": ("main.ts", "console.log('');\n"), "rust": ("main.rs", "fn main() {}\n"),
         "go": ("main.go", "package main\n\nfunc main() {}\n"), "siqod": ("src/main.sq", "fn main(){\n}\n")}
BREAK = {"python": ("main.py", "\ndef broken(:\n"), "ts": ("main.ts", "\nconst broken: number = \"x\";\n"), "rust": ("main.rs", "\nfn broken() { let x: i32 = \"x\"; }\n"),
         "go": ("main.go", "\nfunc broken() int { return \"x\" }\n"), "siqod": ("src/main.sq", "\nfn broken()->Int{\n\"x\"\n}\n")}


def dry_large(a):
    tid = large.resolve(a.task)
    run = prepare_run.prepare(tid, a.lang, "dry", os.path.abspath(a.root), "large", a.os)
    work = os.path.join(run, "work")
    ans = os.path.join(work, "answer")
    print("prompt tokens:", json.load(open(os.path.join(run, "meta.json")))["prompt_tokens"])
    ref = large.program_dir(tid, a.lang, "ref")
    steps = []
    if not large.is_repair(tid):
        steps.append(("stub", lambda: (shutil.rmtree(ans, ignore_errors=True), os.makedirs(ans), open(os.path.join(ans, "x"), "w").close(),
                                       os.remove(os.path.join(ans, "x")), write_stub(ans, a.lang))))
    if ref:
        steps.append(("reference with a syntax error", lambda: write_ref(ref, ans, a.lang, True)))
        steps.append(("reference", lambda: write_ref(ref, ans, a.lang, False)))
    else:
        print("(no reference of this task in this language: only the stub and a syntax error are tried)")
        steps.append(("stub with a syntax error", lambda: (write_stub(ans, a.lang), open(os.path.join(ans, BREAK[a.lang][0]), "a", newline="\n").write(BREAK[a.lang][1]))))
    for i, (name, act) in enumerate(steps, 1):
        act()
        if i == 2 and a.lang == "siqod":
            r = subprocess.run([sys.executable, "siq.py", "api", "std.io"], cwd=work, capture_output=True, text=True)
            print("siq.py api std.io ->", len(r.stdout), "characters")
        r = subprocess.run([sys.executable, "check.py"], cwd=work, capture_output=True, text=True, encoding="utf-8")
        print(f"--- check {i}: {name} (exit {r.returncode})\n{r.stdout.rstrip()[:700]}")
    r = subprocess.run([sys.executable, "check.py"], cwd=work, capture_output=True, text=True, encoding="utf-8")
    print("--- check 4 (exit %d)\n%s" % (r.returncode, r.stdout.rstrip()[:300]))
    res = finish_run.finish(run, {"input": 1200, "output": 400, "total": 1600, "cache_read": 2000, "turns": 4, "seconds": 12.5}, "", None, 1)
    slim = {k: v for k, v in res.items() if k != "perf_by_os"}
    slim["perf_tests"] = {o: {k: v for k, v in p.items() if k != "per_test"} for o, p in res.get("perf_by_os", {}).items()}
    print(json.dumps(slim, indent=1))


def write_stub(ans, lang):
    name, text = STUBS[lang]
    os.makedirs(os.path.dirname(os.path.join(ans, name)), exist_ok=True)
    open(os.path.join(ans, name), "w", newline="\n").write(text)
    large.write_provided(lang, ans)


def write_ref(ref, ans, lang, broken):
    shutil.rmtree(ans, ignore_errors=True)
    large.stage_program(ref, lang, ans)
    large.write_provided(lang, ans)
    if broken:
        name, text = BREAK[lang]
        open(os.path.join(ans, name), "a", newline="\n").write(text)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--root", default=os.path.join(tempfile.gettempdir(), "t61a_dry"))
    ap.add_argument("--lang", default="siqod")
    ap.add_argument("--task", default="003", help="small set: 003; large set: any task (default f01, which has references in all five languages)")
    ap.add_argument("--set", choices=("small", "large"), default="small")
    ap.add_argument("--os", choices=("win", "wsl"), default="win")
    a = ap.parse_args()
    if a.set == "large":
        if a.task == "003":
            a.task = "f01"
        return dry_large(a)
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
