"""Grade one finished solver run and write RUN/result.json (6.1 phase A, see PROTOCOL.md).

    python finish_run.py RUNDIR [--in N --out N --total N --cache-read N --turns N --seconds S] [--violation TEXT]

RUNDIR is what prepare_run.py printed. The agent's own usage record (the numbers the orchestrator reads from the
agent's result: input, output, total tokens, turns, wall seconds) is passed on the command line and stored as given;
the rest comes from the logs. A run in which the agent never called the check command is checked once here and marked
`implicit_first_check`. A run the orchestrator saw break a rule of the protocol (read outside the scratch directory,
ran the toolchain itself, ...) gets `--violation TEXT` and is excluded from the tables unless score.py --keep-violations.

result.json fields (all of them are read by score.py):
    task slug lang model        what was run
    checks                      number of counted check calls (1 to 4)
    first_pass                  the first check passed every case (the first-try score)
    solved                      some check passed every case (within 3 repairs)
    solved_at                   the call that first passed, or null
    first_compiled              the first answer compiled
    first_cases_passed, cases_total, best_cases_passed, final_cases_passed   partial credit
    answer_tokens_first, answer_tokens_final      tiktoken cl100k_base tokens of the answer file
    read_tokens                 prompt (rules + spec + task) + check messages + documentation lookups, counted
    write_tokens                the answer file as written for each check (the answers, summed)
    harness_tokens              read + write
    agent                       {input, output, total, cache_read, turns, seconds} as the orchestrator supplied them
    perf                        final passing program: cpu_s, wall_s, peak_mb, source_bytes, binary_bytes (3 repeats, best)
    codes                       first line of the compile message of each failed check (what failed, in order)
    toolchain                   versions
"""
import argparse
import hashlib
import json
import os
import subprocess
import sys

import harness

HERE = harness.HERE


def read_jsonl(path):
    if not os.path.exists(path):
        return []
    with open(path, encoding="utf-8") as f:
        return [json.loads(x) for x in f if x.strip()]


def dir_hash(d):
    h = hashlib.sha1()
    for r, ds, fs in os.walk(d):
        ds.sort()
        for n in sorted(fs):
            if n.endswith((".pyc", ".exe")) or n == "prog":
                continue
            p = os.path.join(r, n)
            h.update(os.path.relpath(p, d).replace("\\", "/").encode())
            h.update(open(p, "rb").read())
    return h.digest()


def run_check(meta, answer, extra):
    cmd = [sys.executable, os.path.join(HERE, "check.py"), "--task", meta["task"], "--lang", meta["lang"], "--answer", answer,
           "--log", meta["log"], "--json"] + extra
    if meta.get("set") == "large":
        cmd += ["--set", "large"] + (["--os", meta.get("os", "win")] if "--os" not in extra else [])
    r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8")
    try:
        return json.loads(r.stdout)
    except ValueError:
        return None


def finish(run, agent, violation, perf_os=None, repeat=2):
    with open(os.path.join(run, "meta.json"), encoding="utf-8") as f:
        meta = json.load(f)
    log = meta["log"]
    work_answer = os.path.join(meta["work"], meta["answer"])
    checks = [r for r in read_jsonl(os.path.join(log, "checks.jsonl")) if r["role"] == "check" and not r.get("refused")]
    implicit = False
    if not checks and os.path.exists(work_answer):
        run_check(meta, work_answer, [])
        implicit = True
        checks = [r for r in read_jsonl(os.path.join(log, "checks.jsonl")) if r["role"] == "check" and not r.get("refused")]
    is_large = meta.get("set") == "large"
    res = {"set": meta.get("set", "small"), "category": meta.get("category"), "os": meta.get("os"),
           "task": meta["task"], "sample": meta.get("sample"), "slug": meta["slug"], "lang": meta["lang"], "model": meta["model"],
           "checks": len(checks),
           "implicit_first_check": implicit, "violation": violation, "agent": agent}
    results = [c["result"] for c in checks]
    n = results[0]["cases_total"] if results else 0
    solved_at = next((i + 1 for i, r in enumerate(results) if r["passed"]), None)
    res.update({
        "first_pass": bool(results and results[0]["passed"]), "solved": solved_at is not None, "solved_at": solved_at,
        "first_compiled": bool(results and results[0]["compiled"]), "cases_total": n,
        "first_cases_passed": results[0]["cases_passed"] if results else 0,
        "best_cases_passed": max((r["cases_passed"] for r in results), default=0),
        "final_cases_passed": results[-1]["cases_passed"] if results else 0,
        "answer_tokens_first": results[0]["answer_tokens"] if results else 0,
        "answer_tokens_final": results[-1]["answer_tokens"] if results else 0,
        "codes": [(r["compile_message"].strip().splitlines() or ["wrong-output"])[0][:120] if not r["compiled"]
                  else ("wrong-output" if not r["passed"] else "pass") for r in results],
    })
    docs = read_jsonl(os.path.join(log, "docs.jsonl"))
    msg_tokens = sum(r.get("message_tokens", 0) for r in results)
    doc_tokens = sum(d["tokens"] for d in docs)
    read_tokens = meta["prompt_tokens"] + msg_tokens + doc_tokens + meta.get("buggy_tokens", 0)
    write_tokens = sum(r["answer_tokens"] for r in results)
    res.update({"read_tokens": read_tokens, "read_parts": {"prompt": meta["prompt_tokens"], "spec": meta["spec_tokens"],
                                                            "task": meta["task_tokens"], "check_messages": msg_tokens,
                                                            "doc_lookups": doc_tokens, "doc_calls": len(docs),
                                                            "buggy_source": meta.get("buggy_tokens", 0)},
                "write_tokens": write_tokens, "harness_tokens": read_tokens + write_tokens})
    # the final answer is the file the last check saw; an edit after it is noted, not graded
    ext = "" if is_large else harness.EXT[meta["lang"]]
    last = os.path.join(log, "answers", f"{len(checks):02d}{ext}")
    exists = os.path.isdir if is_large else os.path.isfile
    if checks and exists(work_answer) and exists(last):
        if is_large:
            res["unchecked_edit"] = dir_hash(work_answer) != dir_hash(last)
        else:
            res["unchecked_edit"] = hashlib.sha1(open(work_answer, "rb").read()).digest() != hashlib.sha1(open(last, "rb").read()).digest()
    if checks and exists(last):
        pick = os.path.join(log, "answers", f"{solved_at:02d}{ext}") if solved_at else last
        if is_large:
            res["files_final"] = results[-1].get("files")
            res["category"] = meta["category"]
            res["tests_total"] = n
            res["perf_by_os"] = {}
            for o in (perf_os or [meta.get("os", "win")]):
                fin = run_check(meta, pick, ["--final", "--os", o, "--repeat", str(repeat)])
                if not fin:
                    continue
                perf = {"cpu_s": fin["cpu_total_s"], "wall_s": fin["time_total_s"], "peak_mb": fin["peak_mb"], "source_bytes": fin["source_bytes"],
                        "binary_bytes": fin["binary_bytes"], "valid": bool(fin["passed"]), "tests_passed": fin["cases_passed"],
                        "per_test": fin.get("perf_per_test"), "toolchain": fin.get("toolchain", "")}
                res["perf_by_os"][fin["os"]] = perf
                if "perf" not in res:
                    res["perf"], res["perf_os"], res["toolchain"] = perf, fin["os"], fin.get("toolchain", "")
                    res["final_graded_call"] = solved_at or len(checks)
        else:
            fin = run_check(meta, pick, ["--final"])
            if fin:
                res["toolchain"] = fin.get("toolchain", "")
                res["final_graded_call"] = solved_at or len(checks)
                res["perf"] = {"cpu_s": fin["cpu_total_s"], "wall_s": fin["time_total_s"], "peak_mb": fin["peak_mb"],
                               "source_bytes": fin["source_bytes"], "binary_bytes": fin["binary_bytes"],
                               "valid": bool(fin["passed"])}
    with open(os.path.join(run, "result.json"), "w", encoding="utf-8", newline="\n") as f:
        json.dump(res, f, ensure_ascii=False, indent=1)
    return res


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("run")
    ap.add_argument("--in", dest="inp", type=int, default=None, help="input tokens of the agent (uncached part)")
    ap.add_argument("--out", type=int, default=None, help="output tokens of the agent")
    ap.add_argument("--total", type=int, default=None, help="total tokens the agent used")
    ap.add_argument("--cache-read", type=int, default=None)
    ap.add_argument("--turns", type=int, default=None)
    ap.add_argument("--seconds", type=float, default=None)
    ap.add_argument("--violation", default="")
    ap.add_argument("--perf-os", default=None, help="large set: comma list of win,wsl for the final performance grading (default: the run's own os)")
    ap.add_argument("--repeat", type=int, default=2, help="large set: repeats of every test in the final grading (the fastest counts)")
    a = ap.parse_args()
    agent = {"input": a.inp, "output": a.out, "total": a.total, "cache_read": a.cache_read, "turns": a.turns, "seconds": a.seconds}
    res = finish(os.path.abspath(a.run), agent, a.violation, a.perf_os.split(",") if a.perf_os else None, a.repeat)
    print(json.dumps({k: res[k] for k in ("task", "lang", "model", "checks", "first_pass", "solved", "answer_tokens_final",
                                          "harness_tokens") if k in res}))


if __name__ == "__main__":
    sys.exit(main())
