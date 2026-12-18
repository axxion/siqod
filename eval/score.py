"""Score a run of the evaluation: python eval/score.py RUNS_DIR [RUNS_DIR ...] [--selftest]

RUNS_DIR is an eval-runs folder (or a copy of one from a solver's machine): it holds MODEL/results.jsonl and
MODEL/attempts.jsonl. Everything is computed per model; the unit of analysis is a TASK (the same 120 tasks are solved
in every language), so the comparisons are paired. The statistical code is the repository's own
(bench/gen/eval61/stats.py: Wilson, exact McNemar, Holm, exact power); this script needs the repository, the solvers do not.

Primary endpoint: first-try pass (attempt 1 passes every case). Secondary: pass within 3 repairs, repairs to green,
source tokens, harness-visible tokens, by difficulty. See eval/PREREGISTRATION.md for what is claimed and what is not.
"""
import argparse
import csv
import json
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
for cand in (os.path.join(HERE, "..", "bench", "gen", "eval61"), os.path.join(HERE, "stats_lib")):
    if os.path.exists(os.path.join(cand, "stats.py")):
        sys.path.insert(0, os.path.normpath(cand))
        break
import stats  # noqa: E402

LANG_ORDER = ["siqod", "python", "rust", "go"]
DIFFS = ["easy", "medium", "hard"]
BOOT = 10000
SEED = 20261211
ALPHA = 0.05


def read_jsonl(p):
    if not os.path.exists(p):
        return []
    with open(p, encoding="utf-8") as f:
        return [json.loads(l) for l in f if l.strip()]


def load(dirs, excl):
    """excl: a list of task ids (dropped for every model) or {model: [task ids or unit names], "*": [...]}: a task excluded for a model
    is dropped in all of that model's languages (the rule of the pre-registration), and the other model keeps it."""
    rows = []
    for d in dirs:
        for m in sorted(os.listdir(d)):
            rp = os.path.join(d, m, "results.jsonl")
            bad = set(excl) if isinstance(excl, list) else set(excl.get(m, [])) | set(excl.get("*", []))
            for r in read_jsonl(rp):
                if r["task"] not in bad and r["unit"] not in bad:
                    rows.append(r)
    return rows


def dedup(rows):
    seen, out = set(), []
    for r in rows:
        k = (r["model"], r["task"], r["lang"])
        if k not in seen:
            seen.add(k)
            out.append(r)
    return out


def tokens_total(r):
    """harness-visible tokens spent to reach the end of the unit: the prompt, every source version, every report, every doc lookup."""
    return r["prompt_tokens"] + r["src_tokens_all"] + r["feedback_tokens"] + r["tool_tokens"]


def pct(x):
    return f"{100 * x:5.1f}"


def ci(k, n):
    lo, hi = stats.wilson(k, n)
    return f"{pct(k / n) if n else '  n/a'} [{pct(lo)}, {pct(hi)}]"


def table(rows_, head):
    w = [max(len(str(r[i])) for r in [head] + rows_) for i in range(len(head))]
    out = []
    for r in [head] + rows_:
        out.append("  ".join(str(c).ljust(w[i]) if i == 0 else str(c).rjust(w[i]) for i, c in enumerate(r)))
        if r is head:
            out.append("  ".join("-" * x for x in w))
    return "\n".join(out)


def boot_diff(pairs, rnd, boot=BOOT):
    """task-level bootstrap of mean(a) - mean(b) over pairs of per-task values; 95% percentile interval."""
    n = len(pairs)
    ds = []
    for _ in range(boot):
        sa = sb = 0.0
        for _ in range(n):
            a, b = pairs[rnd.randrange(n)]
            sa += a
            sb += b
        ds.append((sa - sb) / n)
    ds.sort()
    return ds[int(0.025 * boot)], ds[int(0.975 * boot) - 1]


def cell_map(rows, key):
    return {(r["task"], r["lang"]): r for r in rows}


def paired(rows, langs, endpoint, rnd, ref="siqod"):
    """Siqod against each other language on the tasks that have both; exact McNemar, bootstrap, Holm over the family."""
    cells = cell_map(rows, None)
    tasks = sorted({r["task"] for r in rows})
    out = []
    for l in langs:
        if l == ref:
            continue
        pairs = [(int(bool(cells[(t, ref)][endpoint])), int(bool(cells[(t, l)][endpoint]))) for t in tasks if (t, ref) in cells and (t, l) in cells]
        if not pairs:
            continue
        b = sum(1 for a, c in pairs if a and not c)
        c = sum(1 for a, c in pairs if c and not a)
        lo, hi = boot_diff(pairs, rnd)
        n = len(pairs)
        out.append({"lang": l, "n": n, "ref": sum(a for a, _ in pairs), "other": sum(c_ for _, c_ in pairs), "b": b, "c": c,
                    "p": stats.mcnemar_exact(b, c), "diff": (b - c) / n, "lo": lo, "hi": hi})
    adj = stats.holm([o["p"] for o in out])
    for o, a in zip(out, adj):
        o["p_holm"] = a
    return out


def token_pairs(rows, l, ref="siqod"):
    """paired log ratio of harness-visible tokens over tasks that both languages solved (the survivor view, said so in the table)."""
    cells = cell_map(rows, None)
    xs = []
    for t in sorted({r["task"] for r in rows}):
        a, b = cells.get((t, ref)), cells.get((t, l))
        if a and b and a["solved"] and b["solved"] and tokens_total(a) > 0 and tokens_total(b) > 0:
            xs.append(math.log(tokens_total(a) / tokens_total(b)))
    return xs


def ratio_pairs(rows, l, field, both_solved, ref="siqod"):
    """log of (siqod value / other value) of a token field, per task; both_solved keeps only the tasks both languages solved."""
    cells = cell_map(rows, None)
    xs = []
    for t in sorted({r["task"] for r in rows}):
        a, b = cells.get((t, ref)), cells.get((t, l))
        if a and b and a[field] > 0 and b[field] > 0 and (not both_solved or (a["solved"] and b["solved"])):
            xs.append(math.log(a[field] / b[field]))
    return xs


def mean(xs):
    return sum(xs) / len(xs) if xs else float("nan")


def median(xs):
    s = sorted(xs)
    return float("nan") if not s else (s[len(s) // 2] if len(s) % 2 else (s[len(s) // 2 - 1] + s[len(s) // 2]) / 2)


def analyse(rows, model, out, per_task=False):
    rnd = random.Random(SEED)
    rows = [r for r in rows if r["model"] == model]
    langs = [l for l in LANG_ORDER if any(r["lang"] == l for r in rows)]
    tasks_all = sorted({r["task"] for r in rows})
    tasks_full = [t for t in tasks_all if all(any(r["task"] == t and r["lang"] == l for r in rows) for l in langs)]
    full = [r for r in rows if r["task"] in set(tasks_full)]
    P = out.append
    P(f"\n=== model {model}: {len(rows)} units, {len(tasks_all)} tasks, {len(tasks_full)} tasks finished in all of {', '.join(langs)} (the paired set) ===")
    toks = sorted({r["tok_counter"] for r in rows})
    P(f"token counter: {', '.join(toks)}" + ("  (PROXY counts: not comparable with real tokenizer counts)" if "proxy-regex" in toks else ""))
    flagged = sum(1 for r in rows if r["abandoned"] or r["unchecked_edit"])
    P(f"abandoned or edited after the last check (graded as the last checked attempt, abandoned = fail): {flagged}")

    P("\n-- first-try pass (attempt 1 passes every case), all finished units, Wilson 95% --")
    tr = []
    for l in langs:
        rs = [r for r in rows if r["lang"] == l]
        k = sum(1 for r in rs if r["first_pass"])
        s = sum(1 for r in rs if r["solved"])
        tr.append([l, len(rs), f"{k}", ci(k, len(rs)), f"{s}", ci(s, len(rs))])
    P(table(tr, ["lang", "units", "first", "first-try %  [95% CI]", "<=3rep", "pass within 3 repairs %  [95% CI]"]))

    for endpoint, label in (("first_pass", "PRIMARY: first-try pass"), ("solved", "secondary: pass within 3 repairs")):
        P(f"\n-- {label}: Siqod against each language, paired on {len(tasks_full)} tasks (exact McNemar, task bootstrap {BOOT}, Holm over {len(langs) - 1} comparisons) --")
        res = paired(full, langs, endpoint, random.Random(SEED))
        tr = [[f"siqod vs {o['lang']}", o["n"], f"{o['ref']}/{o['other']}", f"{o['b']}/{o['c']}", f"{100 * o['diff']:+.1f}", f"[{100 * o['lo']:+.1f}, {100 * o['hi']:+.1f}]",
               f"{o['p']:.4f}", f"{o['p_holm']:.4f}"] for o in res]
        P(table(tr, ["comparison", "pairs", "pass siq/other", "siq only/other only", "diff pp", "bootstrap 95% CI", "p exact", "p Holm"]))
        if endpoint == "first_pass":
            for o in res:
                disc = (o["b"] + o["c"]) / o["n"]
                P(f"   siqod vs {o['lang']}: observed discordance {100 * disc:.0f}% of tasks; a difference stands only if Holm p < 0.05 and the interval excludes 0, otherwise it is not distinguishable at this N")
            nj = [r for r in full if r["category"] != "json"]
            if len(nj) != len(full):
                res = paired(nj, langs, "first_pass", random.Random(SEED))
                P(f"\n-- sensitivity (pre-registered): the same primary test without the json tasks ({len(nj) // len(langs)} tasks) --")
                tr = [[f"siqod vs {o['lang']}", o["n"], f"{o['b']}/{o['c']}", f"{100 * o['diff']:+.1f}", f"[{100 * o['lo']:+.1f}, {100 * o['hi']:+.1f}]", f"{o['p']:.4f}", f"{o['p_holm']:.4f}"] for o in res]
                P(table(tr, ["comparison", "pairs", "siq only/other only", "diff pp", "bootstrap 95% CI", "p exact", "p Holm"]))

    P("\n-- repairs and tokens (harness-visible tokens: prompt + every source version + every report + doc lookups; not the agents' billed tokens) --")
    tr = []
    for l in langs:
        rs = [r for r in rows if r["lang"] == l]
        sv = [r for r in rs if r["solved"]]
        tr.append([l, len(sv), f"{mean([r['repairs_to_green'] for r in sv]):.2f}", f"{mean([r['src_tokens_first'] for r in rs]):.0f}",
                   f"{mean([r['src_tokens_final'] for r in sv]):.0f}", f"{mean([r['feedback_tokens'] for r in rs]):.0f}",
                   f"{mean([r['prompt_tokens'] for r in rs]):.0f}", f"{mean([tokens_total(r) for r in sv]):.0f}",
                   f"{median([tokens_total(r) for r in sv]):.0f}", f"{sum(1 for r in rs if not r['solved'])}"])
    P(table(tr, ["lang", "solved", "repairs/solved", "src tok first", "src tok final", "feedback tok/unit", "prompt tok", "tokens-to-green mean", "median", "unsolved"]))
    P("  (tokens-to-green counts solved units only, a survivor view; unsolved units are listed apart and their spend is in the CSV)")
    for l in langs:
        if l == "siqod":
            continue
        for label, xs in (("tokens-to-green (both solved)", token_pairs(full, l)),
                          ("source tokens of the FIRST answer (all paired tasks)", ratio_pairs(full, l, "src_tokens_first", False)),
                          ("source tokens of the FINAL answer (both solved)", ratio_pairs(full, l, "src_tokens_final", True))):
            if len(xs) >= 5:
                bs = sorted(mean([xs[rnd.randrange(len(xs))] for _ in xs]) for _ in range(BOOT))
                P(f"  paired log-ratio of {label}, siqod/{l}, {len(xs)} tasks: geometric ratio {math.exp(mean(xs)):.2f} "
                  f"[{math.exp(bs[int(0.025 * BOOT)]):.2f}, {math.exp(bs[int(0.975 * BOOT) - 1]):.2f}]  (below 1: Siqod smaller)")

    P("\n-- by difficulty: first-try pass %, (k/n) --")
    tr = []
    for d in DIFFS:
        row = [d]
        for l in langs:
            rs = [r for r in rows if r["lang"] == l and r["difficulty"] == d]
            row.append(f"{pct(sum(1 for r in rs if r['first_pass']) / len(rs)) if rs else '  n/a'} ({sum(1 for r in rs if r['first_pass'])}/{len(rs)})")
        tr.append(row)
    P(table(tr, ["difficulty"] + langs))
    P("\n-- by category: first-try pass %, (k/n) --")
    tr = []
    for c in sorted({r["category"] for r in rows}):
        row = [c]
        for l in langs:
            rs = [r for r in rows if r["lang"] == l and r["category"] == c]
            row.append(f"{pct(sum(1 for r in rs if r['first_pass']) / len(rs)) if rs else '  n/a'} ({sum(1 for r in rs if r['first_pass'])}/{len(rs)})")
        tr.append(row)
    P(table(tr, ["category"] + langs))

    P("\n-- exposure order (a task is solved three times, in three languages; carry-over would show as a rise with the exposure index) --")
    tr = []
    for l in langs:
        row = [l]
        for e in (1, 2, 3, 4):
            rs = [r for r in rows if r["lang"] == l and r["exposure"] == e]
            row.append(f"{pct(sum(1 for r in rs if r['first_pass']) / len(rs))} ({len(rs)})" if rs else "-")
        tr.append(row)
    P(table(tr, ["lang", "1st exposure", "2nd", "3rd", "4th"]))
    first = [r for r in rows if r["exposure"] == 1]
    for l in langs:
        if l == "siqod":
            continue
        a = [r for r in first if r["lang"] == "siqod"]
        b = [r for r in first if r["lang"] == l]
        if a and b:
            ka, kb = sum(1 for r in a if r["first_pass"]), sum(1 for r in b if r["first_pass"])
            P(f"  first exposure only, unpaired (different tasks): siqod {ka}/{len(a)} vs {l} {kb}/{len(b)}, Fisher exact p {stats.fisher_exact(ka, len(a), kb, len(b)):.4f}")

    n = len(tasks_full)
    if n >= 8 and len(langs) > 1:
        m = len(langs) - 1
        alpha = ALPHA / m
        P(f"\n-- minimum detectable effect at the achieved N = {n} paired tasks (exact McNemar, 80% power, alpha {alpha:.4f} = 0.05/{m}, Holm's strictest step) --")
        tr = []
        for disc in (0.1, 0.2, 0.3):
            d = stats.mde(n, disc, 0.8, alpha)
            tr.append([f"{disc:.1f}", "n/a" if d is None else f"{100 * d:.1f} pp"])
        P(table(tr, ["discordance", "smallest difference found with 80% power"]))
        P("  A difference smaller than this can be real and still not be seen; an overlapping interval is then \"not distinguishable\", never \"equal\".")

    if per_task:
        P("\n-- per task: first-try pass (1/0) and attempts used (solved at) per language --")
        tr = []
        for t in tasks_all:
            row = [t, next((r["difficulty"] for r in rows if r["task"] == t), "")]
            for l in langs:
                r = next((x for x in rows if x["task"] == t and x["lang"] == l), None)
                row.append("-" if r is None else f"{int(r['first_pass'])} ({r['solved_at'] if r['solved'] else 'x'})")
            tr.append(row)
        P(table(tr, ["task", "diff"] + langs))
    return full


def pooled(rows, out):
    models = sorted({r["model"] for r in rows})
    if len(models) < 2:
        return
    langs = [l for l in LANG_ORDER if any(r["lang"] == l for r in rows)]
    tasks = sorted({r["task"] for r in rows})
    cells = {(r["model"], r["task"], r["lang"]): r for r in rows}
    out.append(f"\n=== both models pooled (secondary; bootstrap over tasks, each task contributes the pair of its models; no McNemar: the two models share tasks) ===")
    rnd = random.Random(SEED)
    tr = []
    for l in langs:
        if l == "siqod":
            continue
        vals = []
        for t in tasks:
            a = [cells[(m, t, "siqod")]["first_pass"] for m in models if (m, t, "siqod") in cells]
            b = [cells[(m, t, l)]["first_pass"] for m in models if (m, t, l) in cells]
            if a and b and len(a) == len(b):
                vals.append((mean([float(x) for x in a]), mean([float(x) for x in b])))
        if vals:
            lo, hi = boot_diff(vals, rnd)
            tr.append([f"siqod vs {l}", len(vals), f"{100 * mean([a - b for a, b in vals]):+.1f}", f"[{100 * lo:+.1f}, {100 * hi:+.1f}]"])
    out.append(table(tr, ["comparison", "tasks", "diff pp", "bootstrap 95% CI"]))


def write_csv(rows, prefix):
    cols = ["model", "task", "lang", "difficulty", "category", "exposure", "batch", "attempts", "first_pass", "solved", "solved_at",
            "repairs_to_green", "src_tokens_first", "src_tokens_final", "src_tokens_all", "feedback_tokens", "prompt_tokens", "tool_tokens",
            "check_wall_s", "abandoned", "unchecked_edit", "tok_counter"]
    with open(prefix + "-runs.csv", "w", encoding="utf-8", newline="") as f:
        w = csv.writer(f, lineterminator="\n")
        w.writerow(cols)
        for r in rows:
            w.writerow([r.get(c, "") for c in cols])


# ------------------------------------------------------------------------------------------------ self test
def synth(seed=7, n=120, effect=0.0, models=("m1",)):
    """Synthetic results: a latent difficulty per task, languages shifted by `effect` (Siqod minus the others, in logit units)."""
    rnd = random.Random(seed)
    rows = []
    diffs = ["easy"] * (n * 2 // 5) + ["medium"] * (n * 2 // 5) + ["hard"] * (n - 2 * (n * 2 // 5))
    for mi, m in enumerate(models):
        for ti in range(n):
            base = {"easy": 1.8, "medium": 0.6, "hard": -0.6}[diffs[ti]] + rnd.gauss(0, 0.8)
            for li, l in enumerate(["siqod", "python", "rust"]):
                z = base + (effect if l == "siqod" else 0.0) + rnd.gauss(0, 0.5)
                p = 1 / (1 + math.exp(-z))
                fp = rnd.random() < p
                solved = fp or rnd.random() < 0.6
                at = 1 if fp else (rnd.randint(2, 4) if solved else None)
                st = rnd.randint(40, 300)
                rows.append({"model": m, "unit": f"u{ti}-{l}", "task": f"q{ti:03d}", "lang": l, "difficulty": diffs[ti], "category": ["text", "json", "parse"][ti % 3],
                             "round": 0, "exposure": 1 + (ti + li) % 3, "batch": ti // 20, "attempts": at or 4, "first_pass": fp, "solved": solved,
                             "solved_at": at, "repairs_to_green": (at - 1) if at else None, "src_tokens_first": st, "src_tokens_final": st, "src_tokens_all": st * (at or 4),
                             "feedback_tokens": 0 if fp else rnd.randint(50, 400), "prompt_tokens": 1500 if l == "siqod" else 300, "tool_calls": 0, "tool_tokens": 0,
                             "check_wall_s": 1.0, "abandoned": False, "unchecked_edit": False, "tok_counter": "synthetic"})
    return rows


def selftest():
    ok = True

    def check(name, cond):
        nonlocal ok
        print(("ok   " if cond else "FAIL ") + name)
        ok = ok and cond

    lo, hi = stats.wilson(8, 10)
    check("Wilson 8/10 = [0.490, 0.943]", abs(lo - 0.4902) < 1e-3 and abs(hi - 0.9433) < 1e-3)
    check("exact McNemar 10/2 p = 0.0386", abs(stats.mcnemar_exact(10, 2) - 0.03857) < 1e-4)
    check("exact McNemar 5/5 p = 1", stats.mcnemar_exact(5, 5) == 1.0)
    check("Holm [0.01, 0.04, 0.03] = [0.03, 0.06, 0.06]", [round(x, 6) for x in stats.holm([0.01, 0.04, 0.03])] == [0.03, 0.06, 0.06])
    check("98 paired tasks reach 80% power for 15 pp at discordance 0.2, alpha 0.0125 (docs/eval-statistics.md)", stats.n_for_power(0.2, 0.15, 0.8, 0.0125) == 98)
    # a known effect is found, a null is not
    rows = synth(effect=-1.6)
    res = {o["lang"]: o for o in paired(rows, ["siqod", "python", "rust"], "first_pass", random.Random(1))}
    check("planted effect (Siqod far worse) is significant against Python and Rust after Holm", all(res[l]["p_holm"] < 0.05 and res[l]["diff"] < 0 and res[l]["hi"] < 0 for l in ("python", "rust")))
    nul = {o["lang"]: o for o in paired(synth(seed=11, effect=0.0), ["siqod", "python", "rust"], "first_pass", random.Random(1))}
    check("no effect: both intervals contain 0", all(nul[l]["lo"] <= 0 <= nul[l]["hi"] for l in ("python", "rust")))
    # coverage of the bootstrap on synthetic nulls: the interval holds 0 in most runs
    cover = 0
    for sd in range(40):
        o = paired(synth(seed=100 + sd, effect=0.0, n=80), ["siqod", "python"], "first_pass", random.Random(sd))[0]
        cover += o["lo"] <= 0 <= o["hi"]
    check(f"bootstrap interval covers the true 0 in {cover}/40 null runs (expect about 38)", cover >= 34)
    # the report runs end to end on synthetic data
    out = []
    analyse(synth(), "m1", out, per_task=True)
    pooled(synth(models=("m1", "m2")), out)
    text = "\n".join(out)
    check("report has the primary table, the json sensitivity, the source-token ratios and the MDE section",
          "PRIMARY" in text and "without the json tasks" in text and "FIRST answer" in text and "FINAL answer" in text and "minimum detectable effect" in text)
    import tempfile
    with tempfile.TemporaryDirectory() as td:
        for m in ("m1", "m2"):
            os.makedirs(os.path.join(td, m))
            with open(os.path.join(td, m, "results.jsonl"), "w", encoding="utf-8") as f:
                for r in synth(models=(m,), n=6):
                    f.write(json.dumps(r) + "\n")
        got = load([td], {"m1": ["q000"]})
        check("an exclusion applies to its model only, in all languages of the task",
              not any(r["model"] == "m1" and r["task"] == "q000" for r in got) and sum(1 for r in got if r["task"] == "q000") == 3)
    d = stats.mde(120, 0.2, 0.8, 0.025)
    check(f"MDE at N=120, discordance 0.2, alpha 0.025 is {100 * d:.1f} pp (between 8 and 16)", d is not None and 0.08 <= d <= 0.16)
    print("selftest " + ("passed" if ok else "FAILED"))
    return ok


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("runs", nargs="*")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--exclude", default="", help='a JSON file {"MODEL": ["task id or unit name", ...]} (or a plain list for every model): the exclusions of the pre-registration, per model')
    ap.add_argument("--per-task", action="store_true")
    ap.add_argument("--csv", default="", help="write PREFIX-runs.csv, one row per unit")
    a = ap.parse_args()
    if a.selftest:
        sys.exit(0 if selftest() else 1)
    if not a.runs:
        ap.error("RUNS_DIR needed")
    excl = json.load(open(a.exclude)) if a.exclude else {}
    rows = dedup(load(a.runs, excl))
    if not rows:
        raise SystemExit("no results found")
    out = []
    for m in sorted({r["model"] for r in rows}):
        analyse(rows, m, out, a.per_task)
    pooled(rows, out)
    print("\n".join(out))
    if a.csv:
        write_csv(rows, a.csv)


if __name__ == "__main__":
    main()
