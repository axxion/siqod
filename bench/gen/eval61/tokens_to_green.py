"""Tokens-to-green from the records we keep (9.201). Offline, no model, no price asserted.

    python tokens_to_green.py              the table from the summary files of results/*.txt
    python tokens_to_green.py --selftest   a made-up record checks every class and the failure handling

DEFINITION (so that a later run cannot change it; PROTOCOL.md names it):
  tokens-to-green of a run = every token the run used until the first passing check, or until the last check when it
  never passed, by class: fresh input, cache read, cache write (when recorded), visible output, reasoning (when the
  agent record has it). The raw view sums the classes; the weighted view multiplies each class by the price in
  `prices.json` (a file the maintainer owns; every entry is null here and the weighted view is then refused, never guessed).
  Two estimates per language: (1) PER SOLVED TASK over all runs: the tokens of all runs, failures included, divided by the
  number of runs that solved (a language that fails more must not look cheaper); (2) the PAIRED log-ratio of two
  languages on the tasks both solved, with a task-clustered bootstrap (stats.py) - needs per-run records.
  The agent shell (about 12,000 tokens a turn in COST.md) is a constant and is reported apart.

What the repository keeps of the 6.1 runs is the printed summary: per language and model the mean answer tokens, the harness
tokens (prompt with spec + task + check messages + lookups + every answer written) per run and per solved task, and the agent's
own total per run and per solved task. NOT kept: fresh input, cache read, cache write, visible output and reasoning apart
(the agent record of `score.py` has input, output, cache_read and total, but the summaries print only the total), and no per-run records. So
only the raw per-solved view of the harness and agent totals can be computed from what we have, and the weighted view and the
paired log-ratio need the per-run records of a new run; the functions for them are here and tested on made-up records.
"""
import json
import math
import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import resparse  # noqa: E402

LANGS = ["siqod", "python", "rust", "go", "ts"]
CLASSES = ("fresh_input", "cache_read", "cache_write", "output", "reasoning")
PRICES = os.path.join(HERE, "prices.json")


def load_prices(path=PRICES):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def raw_tokens(rec):
    """tokens of one run record by class; a class the record lacks is None and is not counted (and listed as missing)."""
    cls = {c: rec.get(c) for c in CLASSES}
    return cls, sum(v for v in cls.values() if v is not None), [c for c, v in cls.items() if v is None]


def weighted_cost(rec, prices, model):
    """price-weighted cost of one record; refuses (None) when a needed price or a class is missing."""
    p = (prices.get("models") or {}).get(model) or {}
    total = 0.0
    for c in CLASSES:
        v = rec.get(c)
        if not v:
            continue
        price = p.get(c)
        if price is None:
            return None
        total += v * price / 1e6
    return total


def per_solved(runs):
    """tokens of ALL runs (failures included) divided by the runs that solved; None when nothing solved."""
    solved = sum(1 for r in runs if r["solved"])
    return sum(r["tokens"] for r in runs) / solved if solved else None


def paired_log_ratio(runs_a, runs_b):
    """mean log(a/b) over the tasks both languages solved; a, b = {task: (solved, tokens)}."""
    xs = [math.log(runs_a[t][1] / runs_b[t][1]) for t in runs_a if t in runs_b and runs_a[t][0] and runs_b[t][0] and runs_a[t][1] > 0 and runs_b[t][1] > 0]
    return (sum(xs) / len(xs), len(xs)) if xs else (None, 0)


def selftest():
    rec = {"fresh_input": 100, "cache_read": 900, "cache_write": None, "output": 50, "reasoning": 10}
    cls, tot, missing = raw_tokens(rec)
    assert tot == 1060 and missing == ["cache_write"] and cls["output"] == 50
    prices = {"models": {"made-up": {"fresh_input": 1.0, "cache_read": 0.1, "cache_write": 1.25, "output": 5.0, "reasoning": 5.0}}}
    assert abs(weighted_cost(rec, prices, "made-up") - (100 * 1.0 + 900 * 0.1 + 50 * 5.0 + 10 * 5.0) / 1e6) < 1e-15
    assert weighted_cost(rec, {"models": {"made-up": {}}}, "made-up") is None      # no price: refused, not guessed
    assert weighted_cost(rec, {}, "made-up") is None
    # failure handling: A solves 1 of 2 runs at 100 tokens each, B solves 2 of 2 at 150 each: per solved A=200 > B=150
    a = [{"solved": True, "tokens": 100}, {"solved": False, "tokens": 100}]
    b = [{"solved": True, "tokens": 150}, {"solved": True, "tokens": 150}]
    assert per_solved(a) == 200 and per_solved(b) == 150 and per_solved([{"solved": False, "tokens": 5}]) is None
    # paired log-ratio only on the tasks both solved
    la = {"t1": (True, 100), "t2": (True, 400), "t3": (False, 50)}
    lb = {"t1": (True, 100), "t2": (True, 100), "t3": (True, 10)}
    r, n = paired_log_ratio(la, lb)
    assert n == 2 and abs(r - math.log(2)) < 1e-12
    p = load_prices()
    assert all(v is None for m in p["models"].values() for k, v in m.items() if k in CLASSES), "prices.json must stay placeholders"
    print("selftest ok")


def report(P):
    sets = [
        ("2026-11-19-large-3samples-5langs-sonnet.txt", "Sonnet, prompt A"),
        ("2026-11-19-large-3samples-5langs-fileTool-sonnet.txt", "Sonnet, file-tool prompts"),
        ("2026-11-20-large-3samples-5langs-haiku.txt", "Haiku, file-tool prompts"),
    ]
    files = {r["file"]: r for r in resparse.all_files()}
    P("Tokens per run and per solved task, 30 large tasks x 3 samples, from the summary files (cl100k_base counts of the harness; the agent total is the")
    P("orchestrator's own count). `per solved` = all tokens of all runs, failures included, divided by the runs that solved. `x py` = ratio to Python.")
    P("The residual agent - harness is the agent shell plus everything the harness does not see (reasoning, tool results); it is not split further")
    P("because the summaries do not keep fresh input, cache read, cache write, output and reasoning apart.\n")
    hdr = f"{'lang':7}{'answer mean':>12}{'harness/run':>13}{'harness/solved':>16}{'x py':>7}{'agent/run':>11}{'agent/solved':>14}{'x py':>7}{'residual/run':>14}"
    for fname, label in sets:
        r = files.get(fname)
        if not r:
            continue
        P(f"== {label}  [{fname}]")
        P(hdr)
        cells = {k[0]: c for k, c in r["cells"].items() if k[1] == "ALL"}
        py = cells.get("python")
        for lang in LANGS:
            c = cells.get(lang)
            if not c or "agent_per_run" not in c:
                continue
            hx = c["harness_per_solved"] / py["harness_per_solved"] if py else float("nan")
            ax = c["agent_per_solved"] / py["agent_per_solved"] if py else float("nan")
            P(f"{lang:7}{c['answer_mean']:12.1f}{c['harness_per_run']:13d}{c['harness_per_solved']:16d}{hx:7.2f}{c['agent_per_run']:11d}{c['agent_per_solved']:14d}{ax:7.2f}"
              f"{c['agent_per_run'] - c['harness_per_run']:14d}")
        P("")
    P("Siqod's harness tokens include the spec (core or full reference, 1,454 to 1,469 tokens in these runs) in every run; the other languages have none.")
    P("The share of the Siqod harness total that is the spec, from the same files: spec / harness per run.")
    for fname, label in sets:
        r = files.get(fname)
        c = {k[0]: x for k, x in r["cells"].items() if k[1] == "ALL"}.get("siqod") if r else None
        if c:
            P(f"  {label}: {c['spec_tokens']} / {c['harness_per_run']} = {100 * c['spec_tokens'] / c['harness_per_run']:.0f}%")
    P("")
    P("Missing from the records of 6.1 (so not computed): fresh input, cache read, cache write, output and reasoning apart; per-run records")
    P("(no paired log-ratio, no clustered bootstrap); every price. The weighted view is refused until `prices.json` has the maintainer's figures.")


def main():
    if "--selftest" in sys.argv:
        selftest()
        return
    out = []
    report(out.append)
    text = "\n".join(out) + "\n"
    if "--out" in sys.argv:
        with open(sys.argv[sys.argv.index("--out") + 1], "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
