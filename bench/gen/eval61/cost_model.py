"""Estimate the tokens of the 6.1 matrix before it runs (no model is called).

    python cost_model.py [--overhead 12000] [--think 300] [--factor 1.15] [--markdown]

Inputs, all measured offline: the token count (tiktoken cl100k_base) of each language's real first message
(prepare_run.build_prompt with the average task text of the 100), the average size of the reference solutions of the
12-task sample in each language (reference/rust|go|ts, ../reference/python|siqod on the same tasks), and the pilot
(bench/gen/results/pilot25-*: model answers are 1.07 to 1.18 times the hand-tuned references).

Assumptions (flags): an agent in a coding-agent shell carries `--overhead` tokens of system prompt and tool definitions in
every turn (the largest term of a run, and the same for every language); every turn writes `--think` tokens besides the
tool call; `--factor` is model answer / reference size. An attempt is one file write plus one check call, two turns;
a run is the attempts plus a final reply. Expected check calls per language are guesses from the pilot (Siqod: 25 of 25
first try on the easier tasks) and from how often each language is rejected by its compiler; the worst case is 4.
"""
import argparse
import glob
import os
import statistics

import harness
import prepare_run
from validate_refs import refs

EXPECTED_CHECKS = {"siqod": 1.3, "python": 1.05, "rust": 1.4, "go": 1.2, "ts": 1.15}
MSG = {"siqod": 90, "python": 60, "rust": 220, "go": 90, "ts": 90}   # tokens of one failing check message, shown to the solver


def averages():
    tasks = sorted(refs("rust"))
    out = {}
    for lang in harness.LANGS:
        r = refs(lang)
        t = [harness.count_tokens(open(r[x], encoding="utf-8").read()) for x in tasks if x in r]
        out[lang] = statistics.mean(t)
    return out


def task_tokens():
    return statistics.mean(harness.count_tokens(open(p, encoding="utf-8").read()) for p in glob.glob(os.path.join(harness.HERE, "tasks", "*", "task.md")))


def estimate(lang, prompt, answer, k, overhead, think):
    """(fresh input, cache-read input, output, turns) of one run with k attempts."""
    turns = 2 * k + 1
    ctx = overhead + prompt
    fresh = ctx
    read = 0
    out = 0
    for t in range(turns):
        if t > 0:
            read += ctx
        # growth: the tool call and result of the turn just ended
        if t % 2 == 0 and t < turns - 1:
            out += think + answer + 40          # write the file
            ctx += answer + 40
        elif t < turns - 1:
            out += 30                           # the check call
            ctx += 30 + MSG[lang] * (1 if t // 2 + 1 < k else 0.2)
        else:
            out += 5
    return fresh, read, out, turns


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--overhead", type=int, default=12000)
    ap.add_argument("--think", type=int, default=300)
    ap.add_argument("--factor", type=float, default=1.15)
    ap.add_argument("--markdown", action="store_true")
    a = ap.parse_args()
    avg = averages()
    tt = task_tokens()
    rows = []
    for lang in harness.LANGS:
        text = "word " * int(tt * 0.9)
        prompt, _ = prepare_run.build_prompt(lang, text, "answer" + harness.EXT[lang])
        P = harness.count_tokens(prompt)
        A = avg[lang] * a.factor
        row = {"lang": lang, "prompt": P, "ref": avg[lang], "answer": A}
        for name, k in (("exp", EXPECTED_CHECKS[lang]), ("worst", 4)):
            lo, hi = int(k), int(k) + 1
            f_lo, r_lo, o_lo, _ = estimate(lang, P, A, lo, a.overhead, a.think)
            f_hi, r_hi, o_hi, _ = estimate(lang, P, A, hi, a.overhead, a.think)
            w = k - lo
            row[name] = tuple((1 - w) * x + w * y for x, y in ((f_lo, f_hi), (r_lo, r_hi), (o_lo, o_hi)))
        rows.append(row)
    sep = "|" if a.markdown else " "
    print(f"overhead per turn {a.overhead}, thinking per write {a.think}, model answer = {a.factor} x reference, task text {tt:.0f} tokens\n")
    print("| language | first message | reference (sample) | answer | checks | fresh in | cache reads | out | total (agent record) | harness (read+write) |")
    print("|---|---|---|---|---|---|---|---|---|---|")
    tot = {"exp": [0, 0, 0], "worst": [0, 0, 0], "harness": 0}
    for r in rows:
        f, rd, o = r["exp"]
        h = r["prompt"] + MSG[r["lang"]] * (EXPECTED_CHECKS[r["lang"]] - 1) + 25 + r["answer"] * EXPECTED_CHECKS[r["lang"]]
        print(f"| {r['lang']} | {r['prompt']} | {r['ref']:.0f} | {r['answer']:.0f} | {EXPECTED_CHECKS[r['lang']]} | {f:.0f} | {rd:.0f} | {o:.0f} | {f + rd + o:.0f} | {h:.0f} |")
        for i in range(3):
            tot["exp"][i] += r["exp"][i]
            tot["worst"][i] += r["worst"][i]
        tot["harness"] += h
    print("\nPer task, all five languages together: expected %.0f tokens (fresh %.0f, cached reads %.0f, output %.0f), worst case (4 checks everywhere) %.0f" % (
        sum(tot["exp"]), tot["exp"][0], tot["exp"][1], tot["exp"][2], sum(tot["worst"])))
    per_task, per_task_worst = sum(tot["exp"]), sum(tot["worst"])
    print("\n| stage | runs | expected tokens | worst case |")
    print("|---|---|---|---|")
    stages = [("0 smoke: 3 tasks x 5 languages x 1 model", 3, 1), ("1 calibration: 20 tasks x 5 x 1 model", 20, 1),
              ("2 the 100 tasks x 5 x 1 model", 100, 1), ("3 the second model: 100 x 5 x 1", 100, 1),
              ("whole matrix: 100 x 5 x 2 models", 100, 2)]
    for name, n, m in stages:
        print(f"| {name} | {n * 5 * m} | {n * m * per_task / 1e6:.1f} M | {n * m * per_task_worst / 1e6:.1f} M |")
    print("\nWithout the agent shell (the harness count: first message + check messages + answers): %.0f tokens per task over the five languages, %.2f M for the whole matrix" % (
        tot["harness"], tot["harness"] * 200 / 1e6))


if __name__ == "__main__":
    main()
