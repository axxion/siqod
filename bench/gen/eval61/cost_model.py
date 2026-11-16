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
import large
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


# ---- the 30 larger tasks (6.1d): reference sizes over the 30 tasks (Siqod and Python: eval61_large/RESULTS.md; the other three scaled by their
# ratio to Python over the five repair tasks, where all five languages have references: 4,913 / 4,750 siqod, 9,722 rust, 6,724 go, 6,588 ts)
LARGE_REF = {"siqod": 1126, "python": 966, "rust": 1980, "go": 1370, "ts": 1340}
LARGE_CHECKS = {"siqod": 2.2, "python": 1.5, "rust": 2.0, "go": 1.7, "ts": 1.7}   # guesses: the 100 tasks needed 1.0 to 1.2, these are 5 to 15 times larger
LARGE_MSG = {"siqod": 450, "python": 500, "rust": 600, "go": 500, "ts": 550}      # a check message: up to three failing tests with diffs, or a compile message
LARGE_FILES = 4                                                                  # files written per answer (modules)


def estimate_large(prompt, answer, k, overhead, think, repair, files=LARGE_FILES):
    """(fresh input, cache reads, output, turns): reading (a repair reads the files), writing `files` files, a check call, and per repair
    one reading of the message, edits of about two files and a check call; a final reply."""
    ctx = overhead + prompt
    fresh, read, out, turns = ctx, 0, 0, 0

    def turn(add_ctx, add_out):
        nonlocal ctx, read, out, turns
        if turns > 0:
            read += ctx
        turns += 1
        ctx += add_ctx
        out += add_out
    if repair:
        for _ in range(files):
            turn(answer / files + 40, 30)                        # read one file
        turn(0, think)
        turn(answer * 0.1 + 40, think + answer * 0.1)            # the first edit
    else:
        turn(0, think * 2)                                        # plans
        for _ in range(files):
            turn(answer / files + 40, think / 2 + answer / files + 40)
    for i in range(k):
        turn(30 + LARGE_MSG_AVG[0] * (1 if i < k - 1 else 0.2), 30)   # the check call and its message
        if i < k - 1:
            for _ in range(2):
                turn(answer * 0.08 + 40, think + answer * 0.08)  # edits
    turn(0, 5)
    return fresh, read, out, turns


LARGE_MSG_AVG = [500]


def main_large(a):
    ov = 24000 if a.overhead == 12000 else a.overhead   # calibrated on the 110 real runs of stage 0-1: about 210,000 tokens per run in the agent's record
    tt = statistics.mean(harness.count_tokens(open(os.path.join(large.task_dir(t), "task.md"), encoding="utf-8").read()) for t in large.task_ids())
    print(f"overhead per turn {ov}, thinking per write {a.think}, model answer = {a.factor} x reference, task text {tt:.0f} tokens (mean of 30)\n")
    print("| language | first message | repair first message | reference (mean of 30) | answer | checks | fresh in | cache reads | out | turns | total (agent record) |")
    print("|---|---|---|---|---|---|---|---|---|---|---|")
    per_task, worst = 0.0, 0.0
    harness_total = 0.0
    for lang in harness.LANGS:
        text = "word " * int(tt * 0.9)
        P = harness.count_tokens(prepare_run.build_prompt_large(lang, text)[0])
        refs = {"siqod": 1126, "python": 966}.get(lang) or LARGE_REF[lang]
        A = refs * a.factor
        LARGE_MSG_AVG[0] = LARGE_MSG[lang]
        k = LARGE_CHECKS[lang]
        lo, hi = int(k), int(k) + 1
        w = k - lo
        mix = []
        for repair, share in ((False, 25 / 30), (True, 5 / 30)):
            Pr = P + (LARGE_REF[lang] * 0.7 * 1 if repair else 0) + (400 if repair else 0)   # a repair message holds the failing report (~400 tokens) and reads the buggy files
            vals = []
            for kk in (lo, hi):
                vals.append(estimate_large(Pr, A * (0.5 if repair else 1.0) if False else A, kk, ov, a.think, repair))
            mix.append((share, tuple((1 - w) * x + w * y for x, y in zip(vals[0], vals[1]))))
        f_ = sum(sh * v[0] for sh, v in mix)
        r_ = sum(sh * v[1] for sh, v in mix)
        o_ = sum(sh * v[2] for sh, v in mix)
        t_ = sum(sh * v[3] for sh, v in mix)
        wv = []
        for repair, share in ((False, 25 / 30), (True, 5 / 30)):
            wv.append(share * sum(estimate_large(P + (1100 if repair else 0), A, 4, ov, a.think, repair)[:3]))
        per_task += f_ + r_ + o_
        worst += sum(wv)
        h = P + LARGE_MSG[lang] * (k - 1) + A * k
        harness_total += h
        print(f"| {lang} | {P} | {P + 1100:.0f} | {refs} | {A:.0f} | {k} | {f_:.0f} | {r_:.0f} | {o_:.0f} | {t_:.0f} | {f_ + r_ + o_:.0f} |")
    print("\nPer task over the five languages: expected %.0f tokens as an agent reports them, worst case (4 checks everywhere) %.0f; the harness count (what the language itself costs) %.0f" % (
        per_task, worst, harness_total))
    print("\n| stage | runs | expected tokens (agent record) | worst case |")
    print("|---|---|---|---|")
    for name, n, m in (("smoke: 3 tasks x 5 languages x 1 model", 3, 1), ("full: 30 x 5 x 1 model", 30, 1), ("full: 30 x 5 x 2 models", 30, 2)):
        print(f"| {name} | {n * 5 * m} | {n * m * per_task / 1e6:.1f} M | {n * m * worst / 1e6:.1f} M |")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--set", choices=("small", "large"), default="small")
    ap.add_argument("--overhead", type=int, default=12000)
    ap.add_argument("--think", type=int, default=300)
    ap.add_argument("--factor", type=float, default=1.15)
    ap.add_argument("--markdown", action="store_true")
    a = ap.parse_args()
    if a.set == "large":
        return main_large(a)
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
