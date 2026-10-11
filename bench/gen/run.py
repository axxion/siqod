"""Score solutions of the generation benchmark.

    python run.py <language> <solutions-dir> [--siq path/to/siq] [--json out.json] [--first-only]

<language> is siqod (interpreter), siqod-native, python, rust or go. The directory holds one file per
task, named after the task (`001-sum.sq`, `001-sum.py`, `001-sum.rs`, `001-sum.go`): the first answer of
the model. Repairs, if any, sit beside it as `001-sum.r1.sq`, `001-sum.r2.sq`, `001-sum.r3.sq` (see
eval.md); the last one present is the final solution. `--first-only` ignores them.

Every attempt is run on every case with the case's arguments; the output must match exactly, after
trailing whitespace is removed. For Siqod, "compiled" means the program was accepted by the compiler
and started: it is decided by running it (`siq run`), not by `siq check`. For the other languages it is
`py_compile`, `rustc` or `go build`.

Reported per task and in total: whether the first attempt compiled and passed, whether the final one
did, the number of repairs used, the size of the solutions in characters and tokens (the tiktoken
`cl100k_base` count of bench/gen/tokens.py when `tiktoken` is importable, else a model-independent rule:
identifiers, numbers and single punctuation marks), and the compiler codes that made attempts fail.
"""

import argparse
import collections
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile

try:
    import tiktoken

    _ENC = tiktoken.get_encoding("cl100k_base")
except Exception:  # not installed, or no vocabulary available offline
    _ENC = None

HERE = os.path.dirname(os.path.abspath(__file__))
EXT = {"siqod": ".sq", "siqod-native": ".sq", "python": ".py", "rust": ".rs", "go": ".go"}
TIMEOUT = 10
MAX_REPAIRS = 3
# A compile error of the Siqod compiler carries its code; a trap while running is `error: message`.
COMPILE_ERROR = re.compile(r"error\[(E\d{4})\]")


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
    if _ENC is not None:
        return len(_ENC.encode(src))
    return len(re.findall(r"[A-Za-z_][A-Za-z0-9_]*|\d+(?:\.\d+)?|\S", src))


def build(lang, path, work, siq):
    """Compile `path`; returns (command prefix to run it, error or None).

    Siqod runs on the interpreter and is compiled by running it, so it has no separate step here."""
    if lang == "siqod":
        return [siq, "run", path, "--"], None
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


def evaluate(lang, path, cases, siq):
    """Run one attempt on all cases: {compiled, passed, error, codes, failures}."""
    work = tempfile.mkdtemp(prefix="siqod-bench-")
    passed, failures, codes = 0, [], []
    try:
        run, error = build(lang, os.path.abspath(path), work, siq)
        if error is None:
            for args, want in cases:
                try:
                    r = subprocess.run(run + args, capture_output=True, text=True, encoding="utf-8", timeout=TIMEOUT)
                    got = r.stdout.rstrip()
                    if lang == "siqod" and r.returncode and COMPILE_ERROR.search(r.stderr or ""):
                        error = r.stderr  # the compiler refused the program: it never ran
                        break
                except subprocess.TimeoutExpired:
                    got = "<timeout>"
                if got == want.rstrip():
                    passed += 1
                else:
                    failures.append({"args": args, "want": want, "got": got})
        if error is not None:
            codes = sorted(set(COMPILE_ERROR.findall(error)))
            if not codes:
                codes = ["other"]
            passed, failures = 0, []
        elif passed < len(cases):
            codes = ["wrong-output"]  # compiled and ran, but a case differs
    finally:
        shutil.rmtree(work, ignore_errors=True)
    return {"compiled": error is None, "passed": passed, "cases": len(cases), "error": error, "codes": codes, "failures": failures}


def attempts_of(lang, folder, name, first_only):
    """The files of one task in order: the first answer, then repairs r1, r2, r3."""
    ext = EXT[lang]
    files = [os.path.join(folder, name + ext)]
    if not first_only:
        for k in range(1, MAX_REPAIRS + 1):
            p = os.path.join(folder, f"{name}.r{k}{ext}")
            if not os.path.exists(p):
                break
            files.append(p)
    return files


def score(lang, folder, siq, first_only=False):
    results = []
    for name, cases in tasks():
        files = attempts_of(lang, folder, name, first_only)
        if not os.path.exists(files[0]):
            results.append({"task": name, "present": False, "compiled": False, "passed": 0, "cases": len(cases),
                            "first_compiled": False, "first_solved": False, "repairs": 0, "total_tokens": 0})
            continue
        runs = []
        for p in files:
            src = open(p, encoding="utf-8").read()
            r = evaluate(lang, p, cases, siq)
            r.update({"chars": len(src), "tokens": tokens(src)})
            runs.append(r)
        first, last = runs[0], runs[-1]
        results.append({
            "task": name, "present": True, "compiled": last["compiled"], "passed": last["passed"], "cases": len(cases),
            "chars": last["chars"], "tokens": last["tokens"], "error": last["error"], "failures": last["failures"],
            "first_compiled": first["compiled"], "first_solved": first["compiled"] and first["passed"] == len(cases),
            "repairs": len(runs) - 1, "total_tokens": sum(r["tokens"] for r in runs),
            "attempt_codes": [r["codes"] for r in runs],
        })
    return results


def summary(lang, results):
    n = len(results)
    compiled = sum(r["compiled"] for r in results)
    solved = sum(r["compiled"] and r["passed"] == r["cases"] for r in results)
    first_compiled = sum(r["first_compiled"] for r in results)
    first_solved = sum(r["first_solved"] for r in results)
    present = [r for r in results if r["present"]]
    toks = sum(r["tokens"] for r in present)
    total = sum(r["total_tokens"] for r in present)
    codes = collections.Counter(c for r in present for cs in r["attempt_codes"] for c in cs)
    return {
        "language": lang, "tasks": n, "compiled": compiled, "solved": solved,
        "first_try_compiled": first_compiled, "first_try_solved": first_solved,
        "solved_by_repair": solved - first_solved, "repairs_used": sum(r["repairs"] for r in present),
        "compile_rate": compiled / n, "pass_rate": solved / n, "first_try_pass_rate": first_solved / n,
        "tokens": toks, "tokens_per_task": toks / max(len(present), 1),
        "total_tokens": total, "total_tokens_per_task": total / max(len(present), 1),
        "tokenizer": "tiktoken cl100k_base" if _ENC is not None else "model",
        "failed_codes": dict(codes.most_common()),
    }


def main():
    p = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    p.add_argument("language", choices=sorted(EXT))
    p.add_argument("folder")
    p.add_argument("--siq", default=shutil.which("siq") or os.path.join(HERE, "..", "..", "compiler", "target", "release", "siq"))
    p.add_argument("--json")
    p.add_argument("--first-only", action="store_true", help="ignore repair files (NAME.r1.EXT ...)")
    a = p.parse_args()
    results = score(a.language, a.folder, a.siq, a.first_only)
    s = summary(a.language, results)
    for r in results:
        mark = "ok  " if r["compiled"] and r["passed"] == r["cases"] else "FAIL"
        detail = "missing" if not r["present"] else "does not compile" if not r["compiled"] else f"{r['passed']}/{r['cases']} cases"
        if r["present"] and r["repairs"]:
            detail += f" (after {r['repairs']} repair{'s' if r['repairs'] > 1 else ''})"
        print(f"{mark}  {r['task']:<22} {detail}")
    print(f"\n{s['language']}: {s['solved']}/{s['tasks']} solved, {s['compiled']} compiled, "
          f"{s['tokens_per_task']:.1f} tokens per task ({s['tokenizer']})")
    print(f"first try: {s['first_try_solved']} solved, {s['first_try_compiled']} compiled; "
          f"repairs: {s['solved_by_repair']} more solved with {s['repairs_used']} repairs; "
          f"{s['total_tokens_per_task']:.1f} tokens per task over all attempts")
    if s["failed_codes"]:
        print("failing attempts by code: " + "  ".join(f"{c} x{k}" for c, k in s["failed_codes"].items()))
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump({"summary": s, "results": results}, f, indent=2)
    return 0 if s["solved"] == s["tasks"] else 1


if __name__ == "__main__":
    sys.exit(main())
