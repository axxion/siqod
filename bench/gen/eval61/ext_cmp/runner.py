"""External comparison runner for Siqod, Rust, and Go (item 6.1).

Pure Python standard library; safe under `python -I`.
Strictly separates `model_kit/` (visible cases) from the answer key (hidden cases and references).
The answer key is not part of the repository. Give its directory with `--answer-key DIR` or the
environment variable EXT_CMP_ANSWER_KEY. Only `--suite visible` works without it.

Usage:
  python -I runner.py --lang siqod|rust|go --task 01-metric-rollup --solution PATH [--suite visible|hidden|all] [--json]
  python -I runner.py --verify-refs [--lang siqod,rust,go] [--task ID] [--out results.json]
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

REPO_ROOT = os.path.normpath(os.path.join(HERE, "..", "..", "..", ".."))
MODEL_KIT = os.path.join(HERE, "model_kit")
ANSWER_KEY_ENV = "EXT_CMP_ANSWER_KEY"
LANGS = ("siqod", "rust", "go")
EXT = {"siqod": ".sq", "rust": ".rs", "go": ".go"}
WIN = os.name == "nt"
WSL_DISTRO = "Ubuntu"


def answer_key_dir(explicit=None):
    """The private answer key: the argument first, then the environment. No default location."""
    path = explicit or os.environ.get(ANSWER_KEY_ENV)
    if not path:
        raise SystemExit(f"answer key not given: pass --answer-key DIR or set {ANSWER_KEY_ENV}")
    if not os.path.isdir(os.path.join(path, "hidden_cases")):
        raise SystemExit("answer key directory has no hidden_cases/ folder")
    return os.path.abspath(path)


def siq_exe():
    return os.environ.get("SIQ") or os.path.join(REPO_ROOT, "bin", "siq.exe" if WIN else "siq")


def wsl_path(p):
    p = os.path.abspath(p).replace("\\", "/")
    if len(p) > 1 and p[1] == ":":
        return "/mnt/" + p[0].lower() + p[2:]
    return p


def count_tokens_approx(text):
    """Deterministic stdlib-only token count (identifier/number/symbol units)."""
    return len(re.findall(r"[A-Za-z_][A-Za-z0-9_]*|\d+(?:\.\d+)?|\S", text))


def list_tasks():
    tdir = os.path.join(MODEL_KIT, "tasks")
    return sorted(d for d in os.listdir(tdir) if os.path.isdir(os.path.join(tdir, d)))


def load_cases(task_id, suite, answer_key=None):
    cases = []
    if suite in ("visible", "all"):
        vp = os.path.join(MODEL_KIT, "tasks", task_id, "visible_cases.json")
        with open(vp, "r", encoding="utf-8") as f:
            vmeta = json.load(f)
        for c in vmeta["cases"]:
            cases.append({"name": c["name"], "suite": "visible", "stdin": c["stdin"], "expected": c["expected"]})
        kind = vmeta["kind"]
        modules = vmeta["modules"]
    else:
        vp = os.path.join(MODEL_KIT, "tasks", task_id, "visible_cases.json")
        with open(vp, "r", encoding="utf-8") as f:
            vmeta = json.load(f)
        kind = vmeta["kind"]
        modules = vmeta["modules"]

    if suite in ("hidden", "all"):
        hp = os.path.join(answer_key_dir(answer_key), "hidden_cases", task_id, "hidden_cases.json")
        with open(hp, "r", encoding="utf-8") as f:
            hmeta = json.load(f)
        for c in hmeta["cases"]:
            cases.append({"name": c["name"], "suite": "hidden", "stdin": c["stdin"], "expected": c["expected"]})
    return kind, modules, cases


def collect_sources(lang, solution_path):
    """Return dict {relative_path: text_content} for all source files in solution_path."""
    ext = EXT[lang]
    files = {}
    if os.path.isfile(solution_path):
        with open(solution_path, "r", encoding="utf-8") as f:
            files["main" + ext] = f.read()
        return files
    if not os.path.isdir(solution_path):
        raise FileNotFoundError(f"Solution path not found: {solution_path}")
    for root, _, names in os.walk(solution_path):
        for n in sorted(names):
            if n.endswith(ext):
                full = os.path.join(root, n)
                rel = os.path.relpath(full, solution_path).replace("\\", "/")
                with open(full, "r", encoding="utf-8") as f:
                    files[rel] = f.read()
    return files


def compare_output(expected, actual):
    e = expected.replace("\r\n", "\n")
    a = actual.replace("\r\n", "\n")
    if e == a:
        return True, ""
    if e.rstrip("\n") == a.rstrip("\n") and (e.endswith("\n") or e == ""):
        return True, ""
    idx = 0
    lim = min(len(e), len(a))
    while idx < lim and e[idx] == a[idx]:
        idx += 1
    return False, f"expected={e[:160]!r} got={a[:160]!r} diff_at={idx}"


def run_cases_native(exe_cmd, cases, cwd, timeout_s):
    results = []
    for c in cases:
        t0 = time.perf_counter()
        timed_out = False
        try:
            p = subprocess.run(
                exe_cmd,
                input=c["stdin"].encode("utf-8"),
                cwd=cwd,
                capture_output=True,
                timeout=timeout_s,
            )
            rc = p.returncode
            stdout = p.stdout.decode("utf-8", "replace")
            stderr = p.stderr.decode("utf-8", "replace")
        except subprocess.TimeoutExpired:
            timed_out = True
            rc = -1
            stdout = ""
            stderr = f"timed out after {timeout_s}s"
        wall_s = round(time.perf_counter() - t0, 4)

        if timed_out:
            ok = False
            reason = "timeout"
            diff = f"timed out after {timeout_s}s"
        elif rc != 0:
            ok = False
            reason = "runtime_error"
            diff = f"exit code {rc}: {stderr.strip()[:200]}"
        else:
            ok, diff = compare_output(c["expected"], stdout)
            reason = "ok" if ok else "wrong_answer"

        results.append({
            "name": c["name"],
            "suite": c["suite"],
            "ok": ok,
            "reason": reason,
            "rc": rc,
            "timeout": timed_out,
            "wall_s": wall_s,
            "diff": diff,
        })
    return results


def eval_siqod(files, cases, timeout_s):
    work = tempfile.mkdtemp(prefix="extcmp-sq-")
    try:
        for rel, content in files.items():
            dst = os.path.join(work, rel)
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "w", encoding="utf-8", newline="\n") as f:
                f.write(content)

        is_pkg = any(k.startswith("src/") for k in files)
        siq = siq_exe()
        exe = os.path.join(work, "prog.exe" if WIN else "prog")

        if is_pkg:
            with open(os.path.join(work, "siq.toml"), "w", encoding="utf-8", newline="\n") as f:
                f.write('[package]\nname = "answer"\nversion = "0.1.0"\nedition = "2027"\n\n[caps]\nallow = ["stdio"]\n')
            check_cmd = [siq, "check", "--brief"]
            build_cmd = [siq, "build", "-o", exe]
        else:
            entry = "main.sq" if "main.sq" in files else sorted(files)[0]
            check_cmd = [siq, "check", "--brief", entry]
            build_cmd = [siq, "build", entry, "-o", exe]

        t0 = time.perf_counter()
        chk = subprocess.run(check_cmd, cwd=work, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
        chk_out = (chk.stdout + chk.stderr).strip()
        if chk.returncode != 0:
            return {
                "compiled": False,
                "compile_s": round(time.perf_counter() - t0, 4),
                "compile_message": chk_out[:2000],
                "warnings": "",
                "binary_bytes": 0,
                "cases": [],
            }
        warnings = "" if chk_out == "ok" else chk_out
        bld = subprocess.run(build_cmd, cwd=work, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=120)
        compile_s = round(time.perf_counter() - t0, 4)
        if bld.returncode != 0 or not os.path.exists(exe):
            return {
                "compiled": False,
                "compile_s": compile_s,
                "compile_message": (bld.stdout + bld.stderr).strip()[:2000],
                "warnings": warnings,
                "binary_bytes": 0,
                "cases": [],
            }
        return {
            "compiled": True,
            "compile_s": compile_s,
            "compile_message": "",
            "warnings": warnings,
            "binary_bytes": os.path.getsize(exe),
            "cases": run_cases_native([exe], cases, work, timeout_s),
        }
    finally:
        shutil.rmtree(work, ignore_errors=True)


def eval_rust(files, cases, timeout_s):
    work = tempfile.mkdtemp(prefix="extcmp-rs-")
    try:
        for rel, content in files.items():
            dst = os.path.join(work, rel)
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "w", encoding="utf-8", newline="\n") as f:
                f.write(content)
        entry = "main.rs" if "main.rs" in files else sorted(files)[0]
        exe = os.path.join(work, "prog.exe" if WIN else "prog")
        t0 = time.perf_counter()
        comp = subprocess.run(
            ["rustc", "-O", "--edition", "2021", "--color", "never", "-o", exe, entry],
            cwd=work,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=120,
        )
        compile_s = round(time.perf_counter() - t0, 4)
        if comp.returncode != 0 or not os.path.exists(exe):
            return {
                "compiled": False,
                "compile_s": compile_s,
                "compile_message": (comp.stderr or comp.stdout).strip()[:2000],
                "warnings": "",
                "binary_bytes": 0,
                "cases": [],
            }
        return {
            "compiled": True,
            "compile_s": compile_s,
            "compile_message": "",
            "warnings": comp.stderr.strip()[:1000],
            "binary_bytes": os.path.getsize(exe),
            "cases": run_cases_native([exe], cases, work, timeout_s),
        }
    finally:
        shutil.rmtree(work, ignore_errors=True)


def eval_go(files, cases, timeout_s):
    if shutil.which("go"):
        work = tempfile.mkdtemp(prefix="extcmp-go-")
        try:
            for rel, content in files.items():
                dst = os.path.join(work, rel)
                os.makedirs(os.path.dirname(dst), exist_ok=True)
                with open(dst, "w", encoding="utf-8", newline="\n") as f:
                    f.write(content)
            with open(os.path.join(work, "go.mod"), "w", encoding="utf-8", newline="\n") as f:
                f.write("module answer\n\ngo 1.22\n")
            exe = os.path.join(work, "prog.exe" if WIN else "prog")
            env = dict(os.environ, CGO_ENABLED="0", GOFLAGS="-buildvcs=false")
            t0 = time.perf_counter()
            comp = subprocess.run(
                ["go", "build", "-o", exe, "."],
                cwd=work,
                env=env,
                capture_output=True,
                text=True,
                encoding="utf-8",
                errors="replace",
                timeout=120,
            )
            compile_s = round(time.perf_counter() - t0, 4)
            if comp.returncode != 0 or not os.path.exists(exe):
                return {
                    "compiled": False,
                    "compile_s": compile_s,
                    "compile_message": (comp.stderr or comp.stdout).strip()[:2000],
                    "warnings": "",
                    "binary_bytes": 0,
                    "cases": [],
                }
            return {
                "compiled": True,
                "compile_s": compile_s,
                "compile_message": "",
                "warnings": "",
                "binary_bytes": os.path.getsize(exe),
                "cases": run_cases_native([exe], cases, work, timeout_s),
            }
        finally:
            shutil.rmtree(work, ignore_errors=True)

    # Go runs in WSL Ubuntu when not present natively on Windows.
    work = tempfile.mkdtemp(prefix="extcmp-gow-")
    try:
        job_path = os.path.join(work, "job.json")
        with open(job_path, "w", encoding="utf-8", newline="\n") as f:
            json.dump({"files": files, "cases": cases, "timeout_s": timeout_s}, f)
        worker = os.path.join(HERE, "wsl_go_runner.py")
        env = dict(os.environ, MSYS_NO_PATHCONV="1")
        r = subprocess.run(
            ["wsl", "-d", WSL_DISTRO, "--", "python3", "-I", wsl_path(worker), wsl_path(job_path)],
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=180,
        )
        lines = [ln for ln in r.stdout.splitlines() if ln.strip()]
        if not lines:
            return {
                "compiled": False,
                "compile_s": 0.0,
                "compile_message": f"WSL Go runner failed: {r.stderr.strip()[:1000]}",
                "warnings": "",
                "binary_bytes": 0,
                "cases": [],
            }
        return json.loads(lines[-1])
    finally:
        shutil.rmtree(work, ignore_errors=True)


def evaluate(lang, task_id, solution_path, suite="all", timeout_s=5.0, answer_key=None):
    kind, modules, cases = load_cases(task_id, suite, answer_key)
    files = collect_sources(lang, solution_path)
    if not files:
        return {
            "task": task_id,
            "kind": kind,
            "lang": lang,
            "suite": suite,
            "compiled": False,
            "passed": False,
            "failure_category": "missing_source",
            "compile_message": f"No {EXT[lang]} source files found in {solution_path}",
            "file_count": 0,
            "source_bytes": 0,
            "tokens_approx": 0,
            "visible_passed": 0,
            "visible_total": sum(1 for c in cases if c["suite"] == "visible"),
            "hidden_passed": 0,
            "hidden_total": sum(1 for c in cases if c["suite"] == "hidden"),
            "cases": [],
        }

    all_text = "\n".join(files[k] for k in sorted(files))
    source_bytes = sum(len(v.encode("utf-8")) for v in files.values())
    tokens_approx = count_tokens_approx(all_text)

    if lang == "siqod":
        raw = eval_siqod(files, cases, timeout_s)
    elif lang == "rust":
        raw = eval_rust(files, cases, timeout_s)
    elif lang == "go":
        raw = eval_go(files, cases, timeout_s)
    else:
        raise ValueError(f"Unsupported language: {lang}")

    vis_cases = [c for c in raw["cases"] if c["suite"] == "visible"]
    hid_cases = [c for c in raw["cases"] if c["suite"] == "hidden"]
    vis_total = sum(1 for c in cases if c["suite"] == "visible")
    hid_total = sum(1 for c in cases if c["suite"] == "hidden")
    vis_ok = sum(1 for c in vis_cases if c["ok"])
    hid_ok = sum(1 for c in hid_cases if c["ok"])
    passed = bool(raw["compiled"] and vis_ok == vis_total and hid_ok == hid_total)

    if not raw["compiled"]:
        cat = "compile_error"
    elif passed:
        cat = "pass"
    else:
        first_fail = next(c for c in raw["cases"] if not c["ok"])
        if first_fail["reason"] == "timeout":
            cat = "timeout"
        elif first_fail["reason"] == "runtime_error":
            cat = "runtime_error"
        elif vis_ok == vis_total and hid_ok < hid_total:
            cat = "hidden_fail"
        else:
            cat = "wrong_answer"

    return {
        "task": task_id,
        "kind": kind,
        "lang": lang,
        "suite": suite,
        "file_count": len(files),
        "source_bytes": source_bytes,
        "tokens_approx": tokens_approx,
        "compiled": raw["compiled"],
        "compile_s": raw["compile_s"],
        "compile_message": raw["compile_message"],
        "warnings": raw.get("warnings", ""),
        "binary_bytes": raw.get("binary_bytes", 0),
        "visible_passed": vis_ok,
        "visible_total": vis_total,
        "hidden_passed": hid_ok,
        "hidden_total": hid_total,
        "passed": passed,
        "failure_category": cat,
        "cases": raw["cases"],
    }


def verify_refs(langs, task_filter=None, timeout_s=5.0, answer_key=None):
    key = answer_key_dir(answer_key)
    tasks = [task_filter] if task_filter else list_tasks()
    records = []
    failures = 0
    for lang in langs:
        ok_count = 0
        t0 = time.perf_counter()
        for tid in tasks:
            sol = os.path.join(key, "reference", lang, tid)
            res = evaluate(lang, tid, sol, suite="all", timeout_s=timeout_s, answer_key=key)
            records.append(res)
            if res["passed"]:
                ok_count += 1
            else:
                failures += 1
                print(f"FAIL [{lang}] {tid}: {res['failure_category']}")
                if not res["compiled"]:
                    print("  " + res["compile_message"][:400])
                else:
                    for c in res["cases"]:
                        if not c["ok"]:
                            print(f"  case {c['suite']}/{c['name']}: {c['reason']} {c['diff']}")
                            break
        dt = time.perf_counter() - t0
        print(f"{lang:5s}: {ok_count}/{len(tasks)} tasks passed ({dt:.1f}s)")
    return records, failures


def main(argv=None):
    ap = argparse.ArgumentParser(description="External comparison runner (Siqod, Rust, Go)")
    ap.add_argument("--lang", help="language (siqod|rust|go), or comma-separated for --verify-refs")
    ap.add_argument("--task", help="task id (e.g. 01-metric-rollup)")
    ap.add_argument("--solution", help="path to solution file or directory")
    ap.add_argument("--suite", choices=("visible", "hidden", "all"), default="all")
    ap.add_argument("--answer-key", help=f"private answer key directory (or set {ANSWER_KEY_ENV})")
    ap.add_argument("--timeout", type=float, default=5.0)
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--out", help="write JSON output to file")
    ap.add_argument("--verify-refs", action="store_true", help="verify all reference solutions")
    args = ap.parse_args(argv)

    if args.verify_refs:
        langs = tuple(args.lang.split(",")) if args.lang else LANGS
        records, failures = verify_refs(langs, args.task, args.timeout, args.answer_key)
        if args.out:
            with open(args.out, "w", encoding="utf-8", newline="\n") as f:
                json.dump(records, f, indent=2)
                f.write("\n")
        return 1 if failures else 0

    if not args.lang or not args.task or not args.solution:
        ap.error("--lang, --task, and --solution are required unless --verify-refs is set")

    res = evaluate(args.lang, args.task, args.solution, suite=args.suite, timeout_s=args.timeout,
                   answer_key=args.answer_key)
    if args.out:
        with open(args.out, "w", encoding="utf-8", newline="\n") as f:
            json.dump(res, f, indent=2)
            f.write("\n")
    if args.json:
        print(json.dumps(res, indent=2))
    else:
        if res["passed"]:
            print(f"PASS {res['lang']} {res['task']} (visible {res['visible_passed']}/{res['visible_total']}, hidden {res['hidden_passed']}/{res['hidden_total']})")
        else:
            print(f"FAIL {res['lang']} {res['task']} [{res['failure_category']}]")
            if not res["compiled"]:
                print(res["compile_message"])
            else:
                for c in res["cases"]:
                    if not c["ok"]:
                        print(f"  {c['suite']}/{c['name']}: {c['reason']} {c['diff']}")
    return 0 if res["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
