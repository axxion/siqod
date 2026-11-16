"""Tables of the 6.1 measurement from a directory of finished runs (see PROTOCOL.md).

    python score.py RESULTS_ROOT [--csv PREFIX] [--keep-violations] [--matrix] [--tasks 001,002,...]
    python score.py --synthetic DIR [--tasks 100] [--seed 1]      write synthetic result.json files, then score them

RESULTS_ROOT is the folder given to prepare_run.py: every `*/*/*/result.json` below it is one run (model/lang/task).
Tables, per language and per model (and per language over all models):
  first-try %        the first check passed every case (Wilson 95% interval)
  within-3 %         some check of the 4 passed every case
  cases %            partial credit: the best answer's passed cases over all cases, averaged over runs
  checks             mean number of check calls
  answer tokens      tiktoken cl100k_base of the final answer file, over the runs that solved the task: median and mean
  tokens / run       harness tokens (read + written: prompt with the spec, task, check messages, documentation lookups,
                     answers) per run and per solved task (all runs' tokens divided by the runs that solved)
  agent tokens       the agent's own total, where the orchestrator supplied it
  time, memory       the final passing program, relative to the fastest language on the same task (geometric mean over
                     the tasks solved in at least two languages; the best result over models is used): CPU seconds,
                     wall seconds and peak memory
and with --matrix the per-task matrix (1 first try, 2-4 solved at that check, x compiled but wrong, c never compiled,
. no run). --csv PREFIX writes PREFIX-runs.csv (one row per run) and PREFIX-summary.csv.
"""
import argparse
import collections
import csv
import glob
import json
import math
import os
import random
import statistics
import sys

LANGS = ["siqod", "python", "rust", "go", "ts"]
FLOOR = 0.005   # seconds (megabytes: 1) below which a measurement is noise for the ratios


def load(root, keep_violations=False):
    runs = []
    for p in sorted(glob.glob(os.path.join(root, "*", "*", "*", "result.json"))):
        with open(p, encoding="utf-8") as f:
            r = json.load(f)
        if r.get("violation") and not keep_violations:
            continue
        runs.append(r)
    return runs


def wilson(k, n, z=1.96):
    if n == 0:
        return (0.0, 0.0)
    p = k / n
    d = 1 + z * z / n
    c = (p + z * z / (2 * n)) / d
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (max(0.0, c - h), min(1.0, c + h))


def pct(k, n):
    if n == 0:
        return "   -"
    lo, hi = wilson(k, n)
    return f"{100 * k / n:5.1f}% [{100 * lo:3.0f}-{100 * hi:3.0f}]"


def med(xs):
    return statistics.median(xs) if xs else float("nan")


def mean(xs):
    return sum(xs) / len(xs) if xs else float("nan")


def geomean(xs):
    xs = [x for x in xs if x > 0]
    return math.exp(sum(math.log(x) for x in xs) / len(xs)) if xs else float("nan")


def f(x, nd=1):
    return "-" if x != x else f"{x:.{nd}f}"


def groups(runs):
    g = collections.defaultdict(list)
    for r in runs:
        g[(r["lang"], r["model"])].append(r)
        g[(r["lang"], "ALL")].append(r)
    return g


def agent_total(r):
    a = r.get("agent") or {}
    return a.get("total")


def solved_cost(rs, key):
    """All the tokens of the runs divided by the number of runs that solved the task."""
    vals = [key(r) for r in rs]
    if any(v is None for v in vals) or not vals:
        return float("nan")
    s = sum(1 for r in rs if r["solved"])
    return sum(vals) / s if s else float("nan")


def relative(runs):
    """Per language: geometric mean of (best time or memory of the language on a task / best of any language)."""
    best = collections.defaultdict(dict)   # metric -> (task, lang) -> best over models
    for r in runs:
        p = r.get("perf")
        if not r["solved"] or not p or not p.get("valid"):
            continue
        for m, key, floor in (("cpu", "cpu_s", FLOOR), ("wall", "wall_s", FLOOR), ("mem", "peak_mb", 1.0)):
            v = max(p[key], floor)
            k = (r["task"], r["lang"])
            best[m][k] = min(v, best[m].get(k, v))
    out = {}
    for m, d in best.items():
        by_task = collections.defaultdict(dict)
        for (t, l), v in d.items():
            by_task[t][l] = v
        ratios = collections.defaultdict(list)
        for t, ls in by_task.items():
            if len(ls) < 2:
                continue
            lo = min(ls.values())
            for l, v in ls.items():
                ratios[l].append(v / lo)
        out[m] = {l: (geomean(v), len(v)) for l, v in ratios.items()}
    return out


def summary_rows(runs):
    g = groups(runs)
    rel = relative(runs)
    rows = []
    for (lang, model), rs in sorted(g.items(), key=lambda kv: (LANGS.index(kv[0][0]) if kv[0][0] in LANGS else 99, kv[0][1] != "ALL", kv[0][1])):
        n = len(rs)
        solved = [r for r in rs if r["solved"]]
        first = sum(1 for r in rs if r["first_pass"])
        cases = [r["best_cases_passed"] / r["cases_total"] for r in rs if r["cases_total"]]
        toks = [r["answer_tokens_final"] for r in solved]
        row = {"lang": lang, "model": model, "runs": n, "first_try": first, "within3": len(solved),
               "first_try_pct": 100 * first / n, "within3_pct": 100 * len(solved) / n,
               "first_try_ci": wilson(first, n), "within3_ci": wilson(len(solved), n),
               "cases_pct": 100 * mean(cases), "checks": mean([r["checks"] for r in rs]),
               "answer_tokens_median": med(toks), "answer_tokens_mean": mean(toks),
               "harness_tokens_per_run": mean([r["harness_tokens"] for r in rs]),
               "harness_tokens_per_solved": solved_cost(rs, lambda r: r["harness_tokens"]),
               "agent_tokens_per_run": mean([agent_total(r) for r in rs if agent_total(r) is not None]),
               "agent_tokens_per_solved": solved_cost(rs, agent_total),
               "spec_tokens": mean([r["read_parts"]["spec"] for r in rs])}
        if model == "ALL":
            for m in ("cpu", "wall", "mem"):
                v = rel.get(m, {}).get(lang)
                row["rel_" + m] = v[0] if v else float("nan")
                row["rel_n"] = v[1] if v else 0
        rows.append(row)
    return rows


def print_tables(runs, matrix, out):
    P = lambda s="": print(s, file=out)
    models = sorted({r["model"] for r in runs})
    P(f"{len(runs)} runs, {len({r['task'] for r in runs})} tasks, languages {sorted({r['lang'] for r in runs}, key=LANGS.index)}, models {models}")
    rows = summary_rows(runs)
    P("\nSolving (per language and model; ALL = every model together)")
    P(f"{'lang':7}{'model':10}{'runs':>5}  {'first try':>18}  {'within 3':>18}  {'cases':>6} {'checks':>6}")
    for r in rows:
        P(f"{r['lang']:7}{r['model']:10}{r['runs']:5d}  {pct(r['first_try'], r['runs']):>18}  {pct(r['within3'], r['runs']):>18}  "
          f"{f(r['cases_pct']):>5}% {f(r['checks'], 2):>6}")
    P("\nTokens (tiktoken cl100k_base; harness = prompt incl. spec + task + check messages + lookups + every answer written)")
    P(f"{'lang':7}{'model':10}{'answer med':>11}{'answer mean':>12}{'spec':>6}{'harness/run':>12}{'harness/solved':>15}{'agent/run':>11}{'agent/solved':>13}")
    for r in rows:
        P(f"{r['lang']:7}{r['model']:10}{f(r['answer_tokens_median'], 0):>11}{f(r['answer_tokens_mean']):>12}{f(r['spec_tokens'], 0):>6}"
          f"{f(r['harness_tokens_per_run'], 0):>12}{f(r['harness_tokens_per_solved'], 0):>15}{f(r['agent_tokens_per_run'], 0):>11}"
          f"{f(r['agent_tokens_per_solved'], 0):>13}")
    P("\nRun time and memory of the final passing programs, relative to the fastest language on the same task (1.00 = fastest)")
    P("(the 100 tasks run for milliseconds: start-up of the runtime dominates, see PROTOCOL.md)")
    P(f"{'lang':7}{'cpu':>8}{'wall':>8}{'memory':>8}{'tasks':>7}")
    for r in rows:
        if r["model"] == "ALL":
            P(f"{r['lang']:7}{f(r.get('rel_cpu', float('nan')), 2):>8}{f(r.get('rel_wall', float('nan')), 2):>8}"
              f"{f(r.get('rel_mem', float('nan')), 2):>8}{r.get('rel_n', 0):7d}")
    if matrix:
        cols = sorted({(r["lang"], r["model"]) for r in runs}, key=lambda c: (LANGS.index(c[0]), c[1]))
        cell = {}
        for r in runs:
            if r["first_pass"]:
                c = "1"
            elif r["solved"]:
                c = str(r["solved_at"])
            elif r["first_compiled"] or any(x == "wrong-output" for x in r["codes"]):
                c = "x"
            else:
                c = "c"
            cell[(r["task"], r["lang"], r["model"])] = c
        P("\nPer task: 1 first try, 2-4 solved at that check, x compiled but wrong, c never compiled, . no run")
        P("task " + " ".join(f"{l[:2]}/{m[:6]:6}" for l, m in cols))
        for t in sorted({r["task"] for r in runs}):
            P(f"{t}  " + " ".join(f"{cell.get((t, l, m), '.'):^9}" for l, m in cols))


def write_csv(runs, prefix):
    keys = ["model", "lang", "task", "slug", "checks", "first_pass", "solved", "solved_at", "first_compiled", "cases_total",
            "first_cases_passed", "best_cases_passed", "answer_tokens_first", "answer_tokens_final", "read_tokens",
            "write_tokens", "harness_tokens", "agent_total", "agent_turns", "agent_seconds", "cpu_s", "wall_s", "peak_mb",
            "source_bytes", "binary_bytes", "violation"]
    with open(prefix + "-runs.csv", "w", encoding="utf-8", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(keys)
        for r in runs:
            p, a = r.get("perf") or {}, r.get("agent") or {}
            row = dict(r, agent_total=a.get("total"), agent_turns=a.get("turns"), agent_seconds=a.get("seconds"),
                       cpu_s=p.get("cpu_s"), wall_s=p.get("wall_s"), peak_mb=p.get("peak_mb"),
                       source_bytes=p.get("source_bytes"), binary_bytes=p.get("binary_bytes"))
            w.writerow([row.get(k, "") for k in keys])
    rows = summary_rows(runs)
    skeys = [k for k in rows[0] if not k.endswith("_ci")] if rows else []
    with open(prefix + "-summary.csv", "w", encoding="utf-8", newline="") as fh:
        w = csv.writer(fh)
        w.writerow(skeys)
        for r in rows:
            w.writerow([r.get(k, "") for k in skeys])


def synthetic(root, ntasks, seed):
    """Plausible results for 5 languages and 2 models, to exercise the scorer (not a measurement)."""
    rnd = random.Random(seed)
    skill = {"siqod": 0.80, "python": 0.95, "rust": 0.82, "go": 0.88, "ts": 0.92}
    toks = {"siqod": 60, "python": 65, "rust": 120, "go": 125, "ts": 75}
    startup = {"siqod": 0.002, "python": 0.12, "rust": 0.01, "go": 0.004, "ts": 0.1}
    mem = {"siqod": 1.6, "python": 7.4, "rust": 2.0, "go": 9.7, "ts": 34.0}
    spec = {"siqod": 1286}
    n = 0
    for model, bonus in (("modelA", 0.0), ("modelB", 0.05)):
        for lang in LANGS:
            for t in range(1, ntasks + 1):
                task = f"{t:03d}"
                p1 = min(0.99, skill[lang] + bonus - 0.2 * (t / ntasks))
                ok_at = None
                compiled_first = rnd.random() < p1 + 0.05
                for call in range(1, 5):
                    if rnd.random() < (p1 if call == 1 else 0.6):
                        ok_at = call
                        break
                checks = ok_at or 4
                atok = max(10, int(rnd.gauss(toks[lang] * (1 + t / 100), 15)))
                cases = rnd.randint(3, 6)
                got = cases if ok_at else rnd.randint(0, cases - 1)
                prompt = 380 + spec.get(lang, 0)
                msgs = 8 * checks
                res = {"task": task, "slug": "t" + task, "lang": lang, "model": model, "checks": checks,
                       "implicit_first_check": False, "violation": "", "first_pass": ok_at == 1, "solved": ok_at is not None,
                       "solved_at": ok_at, "first_compiled": compiled_first, "cases_total": cases,
                       "first_cases_passed": cases if ok_at == 1 else 0, "best_cases_passed": got, "final_cases_passed": got,
                       "answer_tokens_first": atok, "answer_tokens_final": atok,
                       "codes": ["pass" if (ok_at == i + 1) else "wrong-output" for i in range(checks)],
                       "read_tokens": prompt + msgs, "read_parts": {"prompt": prompt, "spec": spec.get(lang, 0), "task": 45,
                                                                 "check_messages": msgs, "doc_lookups": 0, "doc_calls": 0},
                       "write_tokens": atok * checks, "harness_tokens": prompt + msgs + atok * checks,
                       "agent": {"input": prompt, "output": atok * checks + 200, "total": prompt * checks + atok * checks + 300,
                                 "cache_read": None, "turns": checks + 2, "seconds": 10 + 5 * checks},
                       "perf": {"cpu_s": startup[lang] * rnd.uniform(0.9, 1.3), "wall_s": startup[lang] * rnd.uniform(1.0, 1.6) + 0.02,
                                "peak_mb": mem[lang] * rnd.uniform(0.95, 1.1), "source_bytes": atok * 4, "binary_bytes": 0,
                                "valid": True} if ok_at else None,
                       "toolchain": "synthetic"}
                d = os.path.join(root, model, lang, task)
                os.makedirs(d, exist_ok=True)
                with open(os.path.join(d, "result.json"), "w", encoding="utf-8", newline="\n") as fh:
                    json.dump(res, fh, indent=1)
                n += 1
    return n


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("root", nargs="?")
    ap.add_argument("--csv")
    ap.add_argument("--matrix", action="store_true")
    ap.add_argument("--keep-violations", action="store_true")
    ap.add_argument("--synthetic", metavar="DIR")
    ap.add_argument("--tasks", default=None, help="with --synthetic: the number of tasks (default 100)")
    ap.add_argument("--seed", type=int, default=1)
    a = ap.parse_args()
    try:
        sys.stdout.reconfigure(encoding="utf-8")
    except Exception:
        pass
    root = a.root
    if a.synthetic:
        k = synthetic(a.synthetic, int(a.tasks or 100), a.seed)
        print(f"{k} synthetic runs in {a.synthetic}")
        root = a.synthetic
    if not root:
        ap.error("RESULTS_ROOT or --synthetic DIR")
    runs = load(root, a.keep_violations)
    if not runs:
        print("no result.json found")
        return 1
    print_tables(runs, a.matrix, sys.stdout)
    if a.csv:
        write_csv(runs, a.csv)
        print(f"\nwrote {a.csv}-runs.csv and {a.csv}-summary.csv")
    return 0


if __name__ == "__main__":
    sys.exit(main())
