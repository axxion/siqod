"""Validates the 30 large tasks of 6.1 phase B.

    python validate.py [--only ID...] [--runs N] [--siq PATH] [--no-tokens] [--write]

For every task directory (`NN-name`, with `meta.json`):
  * ref/siqod and ref/python must pass `tests/run.py` (N runs each, default 1; `--runs 5` for the
    determinism check), each full run within 20 s;
  * buggy/siqod and buggy/python (repair tasks) must FAIL it (and `failing/LANG.txt` holds the short
    failing output the solver is given: written with `--write`);
  * the size of each reference: tiktoken cl100k_base tokens and non-blank lines of the source files
    (`.sq`/`.py`; a package's `siq.toml` is listed apart).
`--write` also writes results.json and RESULTS.md beside this file.

A program is started as the checker would: `siq run main.sq --` (a Siqod file), `siq run DIR --`
(a package: the directory has `siq.toml`), `python main.py`; the working directory is the program's.
"""

import argparse
import json
import os
import re
import subprocess
import sys
import time

HERE = os.path.dirname(os.path.abspath(__file__))
REPO = os.path.abspath(os.path.join(HERE, "..", "..", ".."))
MAX_SECONDS = 20.0

try:
    import tiktoken

    ENC = tiktoken.get_encoding("cl100k_base")
except Exception:
    ENC = None


def siq_path(arg):
    if arg:
        return os.path.abspath(arg)
    for c in (os.path.join(REPO, "bin", "siq.exe"), os.path.join(REPO, "bin", "siq")):
        if os.path.exists(c):
            return c
    return "siq"


def program_cmd(siq, d, lang):
    d = os.path.abspath(d)
    if lang == "siqod":
        if os.path.exists(os.path.join(d, "siq.toml")):
            return [siq, "run", d, "--"]
        return [siq, "run", os.path.join(d, "main.sq"), "--"]
    if lang == "python":
        return [sys.executable, os.path.join(d, "main.py")]
    raise SystemExit("language %s has no reference runner here" % lang)


def sources(d, lang):
    ext = {"siqod": ".sq", "python": ".py"}[lang]
    out = []
    for root, _, files in os.walk(d):
        for f in sorted(files):
            if f.endswith(ext):
                out.append(os.path.join(root, f))
    return sorted(out)


def size(d, lang):
    toks = lines = chars = 0
    for p in sources(d, lang):
        with open(p, encoding="utf-8") as f:
            s = f.read()
        lines += sum(1 for l in s.splitlines() if l.strip())
        chars += len(s)
        toks += len(ENC.encode(s)) if ENC else len(re.findall(r"\w+|\S", s))
    return toks, lines, chars


def run_tests(task_dir, cmd, cwd, extra=()):
    t0 = time.time()
    p = subprocess.run(
        [sys.executable, os.path.join(task_dir, "tests", "run.py"), *extra, "--"] + cmd,
        cwd=cwd,
        stdout=subprocess.PIPE,
        stderr=subprocess.PIPE,
        timeout=300,
    )
    dt = time.time() - t0
    try:
        res = json.loads(p.stdout.decode("utf-8", "replace").strip().splitlines()[-1])
    except Exception:
        res = {"ok": False, "passed": 0, "total": 0, "tests": [], "driver_error": p.stderr.decode("utf-8", "replace")[-800:] + p.stdout.decode("utf-8", "replace")[-400:]}
    res["wall"] = round(dt, 1)
    return res


def failing_text(res, limit=1500):
    lines = []
    for t in res.get("tests", []):
        if not t["ok"]:
            lines.append("FAIL %s\n%s" % (t["name"], t["diff"]))
    lines.append("%d of %d tests passed" % (res.get("passed", 0), res.get("total", 0)))
    s = "\n".join(lines)
    return s if len(s) <= limit else s[:limit] + "\n...[cut]"


def write_table(rows):
    with open(os.path.join(HERE, "results.json"), "w", encoding="utf-8") as f:
        json.dump(rows, f, indent=1)
    with open(os.path.join(HERE, "RESULTS.md"), "w", encoding="utf-8", newline="\n") as f:
        f.write("| task | category | Siqod tokens | Python tokens | ratio | Siqod lines | Python lines | validation |\n|---|---|---|---|---|---|---|---|\n")
        ts = tp = 0
        for r in rows:
            s, p = r.get("tokens_siqod", 0), r.get("tokens_python", 0)
            ts += s
            tp += p
            f.write("| %s | %s | %d | %d | %.2f | %d | %d | %s |\n" % (r["id"], r["category"], s, p, (s / p if p else 0), r.get("lines_siqod", 0), r.get("lines_python", 0), "ok" if r["ok"] else "PROBLEMS"))
        f.write("| total | | %d | %d | %.2f | | | |\n" % (ts, tp, ts / tp if tp else 0))


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--only", nargs="*", default=[])
    ap.add_argument("--runs", type=int, default=1)
    ap.add_argument("--siq", default=None)
    ap.add_argument("--no-tokens", action="store_true")
    ap.add_argument("--write", action="store_true")
    ap.add_argument("--json", default=None, help="write the rows to this file (a shard) instead of results.json/RESULTS.md")
    ap.add_argument("--merge", nargs="*", default=None, help="build results.json and RESULTS.md from shard files, run nothing")
    a = ap.parse_args()
    if a.merge is not None:
        rows = []
        for fn in a.merge:
            rows += json.load(open(fn, encoding="utf-8"))
        write_table(sorted(rows, key=lambda r: r["id"]))
        return
    siq = siq_path(a.siq)
    rows = []
    bad = 0
    for name in sorted(os.listdir(HERE)):
        td = os.path.join(HERE, name)
        if not os.path.isfile(os.path.join(td, "meta.json")):
            continue
        if a.only and not any(name.startswith(o) for o in a.only):
            continue
        meta = json.load(open(os.path.join(td, "meta.json"), encoding="utf-8"))
        row = {"id": name, "category": meta.get("category"), "status": {}, "problems": []}
        for lang in ("siqod", "python"):
            rd = os.path.join(td, "ref", lang)
            if not os.path.isdir(rd):
                row["problems"].append("missing ref/" + lang)
                continue
            cmd = program_cmd(siq, rd, lang)
            if lang == "siqod":
                srcs = sources(rd, "siqod")
                f = subprocess.run([siq, "fmt", "--check"] + srcs, stdout=subprocess.PIPE, stderr=subprocess.PIPE)
                if f.returncode != 0:
                    row["problems"].append("ref/siqod is not `siq fmt` clean: " + (f.stdout + f.stderr).decode()[:200])
            ok_runs = 0
            slow = 0.0
            for i in range(a.runs):
                res = run_tests(td, cmd, rd)
                slow = max(slow, res["wall"])
                if res.get("ok"):
                    ok_runs += 1
                else:
                    row["problems"].append("ref/%s run %d: %s" % (lang, i + 1, failing_text(res, 600) or res.get("driver_error")))
                    break
            row["status"][lang] = "pass" if ok_runs == a.runs else "FAIL"
            row["seconds_" + lang] = slow
            if slow > MAX_SECONDS:
                row["problems"].append("ref/%s too slow: %.1fs" % (lang, slow))
            if not a.no_tokens:
                row["tokens_" + lang], row["lines_" + lang], row["chars_" + lang] = size(rd, lang)
        if meta.get("category") == "repair":
            for lang in ("siqod", "python"):
                bd = os.path.join(td, "buggy", lang)
                if not os.path.isdir(bd):
                    row["problems"].append("missing buggy/" + lang)
                    continue
                res = run_tests(td, program_cmd(siq, bd, lang), bd)
                if res.get("ok"):
                    row["problems"].append("buggy/%s passes the tests" % lang)
                    row["status"]["buggy_" + lang] = "PASSES"
                else:
                    row["status"]["buggy_" + lang] = "fails %d/%d" % (res["total"] - res["passed"], res["total"])
                    if res["passed"] == 0:
                        row["problems"].append("buggy/%s fails every test (a bug should leave some passing)" % lang)
                    if a.write:
                        os.makedirs(os.path.join(td, "failing"), exist_ok=True)
                        with open(os.path.join(td, "failing", lang + ".txt"), "w", encoding="utf-8", newline="\n") as f:
                            f.write(failing_text(res) + "\n")
        row["ok"] = not row["problems"]
        bad += 0 if row["ok"] else 1
        rows.append(row)
        print(name, row["status"], "OK" if row["ok"] else "PROBLEMS", file=sys.stderr)
        for p in row["problems"]:
            print("   ", p.replace("\n", "\n    "), file=sys.stderr)
    if a.json:
        with open(a.json, "w", encoding="utf-8") as f:
            json.dump(rows, f, indent=1)
    elif a.write:
        write_table(rows)
    print(json.dumps({"tasks": len(rows), "problems": bad}))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
