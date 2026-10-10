"""Score solutions of the generation benchmark.

    python run.py <language> <solutions-dir> [--siq path/to/siq] [--json out.json]

<language> is siqod (interpreter), siqod-native, python, rust or go. The directory holds one file per
task, named after the task (`001-sum.sq`, `001-sum.py`, `001-sum.rs`,
`001-sum.go`). For each task the solution is compiled (checked, for Siqod)
once, then run on every case with the case's arguments; the output must
match exactly, after trailing whitespace is removed.

Reported per task and in total: whether it compiled, cases passed, and the
size of the solution in characters and in tokens. Tokens are counted with a
model-independent rule (identifiers, numbers, and single punctuation marks)
so languages compare on the same scale.
"""

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = {"siqod": ".sq", "siqod-native": ".sq", "python": ".py", "rust": ".rs", "go": ".go"}
TIMEOUT = 10


def tasks():
    root = os.path.join(HERE, "tasks")
    for name in sorted(os.listdir(root)):
        cases = []
        with open(os.path.join(root, name, "cases.txt"), encoding="utf-8") as f:
            for line in f.read().splitlines():
                args, out = line.split("=>", 1)
                cases.append((args.split(), out[1:] if out.startswith(" ") else out))
        yield name, cases


def tokens(src):
    return len(re.findall(r"[A-Za-z_][A-Za-z0-9_]*|\d+(?:\.\d+)?|\S", src))


def build(lang, path, work, siq):
    """Compile `path`; returns (command prefix to run it, error or None)."""
    if lang == "siqod":
        r = subprocess.run([siq, "check", path], capture_output=True, text=True)
        return [siq, "run", path, "--"], (r.stderr or r.stdout) if r.returncode else None
    if lang == "siqod-native":
        exe = os.path.join(work, "prog" + (".exe" if os.name == "nt" else ""))
        r = subprocess.run([siq, "build", path, "-o", exe, "--check-leaks"], capture_output=True, text=True)
        return [exe], (r.stderr or r.stdout) if r.returncode else None
    if lang == "python":
        r = subprocess.run([sys.executable, "-m", "py_compile", path], capture_output=True, text=True)
        return [sys.executable, path], r.stderr if r.returncode else None
    exe = os.path.join(work, "prog" + (".exe" if os.name == "nt" else ""))
    if lang == "rust":
        cmd = ["rustc", "-O", "--edition", "2021", "-o", exe, path]
    else:
        cmd = ["go", "build", "-o", exe, path]
    r = subprocess.run(cmd, capture_output=True, text=True, cwd=work)
    return [exe], r.stderr if r.returncode else None


def score(lang, folder, siq):
    results = []
    for name, cases in tasks():
        path = os.path.join(folder, name + EXT[lang])
        if not os.path.exists(path):
            results.append({"task": name, "present": False, "compiled": False, "passed": 0, "cases": len(cases)})
            continue
        src = open(path, encoding="utf-8").read()
        work = tempfile.mkdtemp(prefix="siqod-bench-")
        try:
            run, error = build(lang, os.path.abspath(path), work, siq)
            passed, failures = 0, []
            if error is None:
                for args, want in cases:
                    try:
                        r = subprocess.run(run + args, capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT)
                        got = r.stdout.rstrip()
                    except subprocess.TimeoutExpired:
                        got = "<timeout>"
                    if got == want.rstrip():
                        passed += 1
                    else:
                        failures.append({"args": args, "want": want, "got": got})
        finally:
            shutil.rmtree(work, ignore_errors=True)
        results.append({
            "task": name, "present": True, "compiled": error is None, "passed": passed, "cases": len(cases),
            "chars": len(src), "tokens": tokens(src), "error": error, "failures": failures,
        })
    return results


def summary(lang, results):
    n = len(results)
    compiled = sum(r["compiled"] for r in results)
    solved = sum(r["compiled"] and r["passed"] == r["cases"] for r in results)
    present = [r for r in results if r["present"]]
    toks = sum(r["tokens"] for r in present)
    return {
        "language": lang, "tasks": n, "compiled": compiled, "solved": solved,
        "compile_rate": compiled / n, "pass_rate": solved / n,
        "tokens": toks, "tokens_per_task": toks / max(len(present), 1),
    }


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("language", choices=sorted(EXT))
    p.add_argument("folder")
    p.add_argument("--siq", default=shutil.which("siq") or os.path.join(HERE, "..", "..", "compiler", "target", "release", "siq"))
    p.add_argument("--json")
    a = p.parse_args()
    results = score(a.language, a.folder, a.siq)
    s = summary(a.language, results)
    for r in results:
        mark = "ok  " if r["compiled"] and r["passed"] == r["cases"] else "FAIL"
        detail = "missing" if not r["present"] else "does not compile" if not r["compiled"] else f"{r['passed']}/{r['cases']} cases"
        print(f"{mark}  {r['task']:<22} {detail}")
    print(f"\n{s['language']}: {s['solved']}/{s['tasks']} solved, {s['compiled']} compiled, "
          f"{s['tokens_per_task']:.0f} tokens per task")
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump({"summary": s, "results": results}, f, indent=2)
    return 0 if s["solved"] == s["tasks"] else 1


if __name__ == "__main__":
    sys.exit(main())
