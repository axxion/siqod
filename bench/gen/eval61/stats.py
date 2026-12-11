"""Intervals, exact tests and power for the comparisons of 6.1 (9.200). Offline, deterministic, no model.

    python stats.py                       the tables from the summary files in results/*.txt (what the repository keeps)
    python stats.py --runs-csv FILE ...   paired analysis of one or more `score.py --csv PREFIX` files (PREFIX-runs.csv)
    python stats.py --power               the power and minimum-detectable-effect tables only
    python stats.py --selftest            known cases (synthetic data, used only here, never published)
    python stats.py --out FILE            also write the report text to FILE

What the repository keeps of the 6.1 runs is the printed summary (counts of first-try passes over runs per language), not
the per-run records, so the exact PAIRED tests and the task-clustered bootstrap cannot be computed from it: from the
summaries this script gives (a) Wilson and exact (Clopper-Pearson) 95% intervals of every rate, with the warning that the
large sets are 30 tasks x 3 samples, so the 90 runs of a language are not 90 independent trials; (b) for Siqod against each
other language the unpaired Fisher exact test and the RANGE of the exact McNemar p-value over every pairing of the runs that
fits the two counts (the smallest and the largest p any pairing could give), Holm-corrected over the four comparisons; a
difference is called `claimable` only when even the LARGEST McNemar p and the Fisher p pass the Holm threshold, which
ignores clustering and so is a necessary, not a sufficient, condition; (c) the power of the exact paired test and the
minimum detectable effect for the task counts we have. With `--runs-csv` (the per-run records) the paired exact McNemar
test, the task-clustered bootstrap (10,000 resamples, fixed seed) and Holm are computed in full.
"""
import argparse
import csv
import math
import os
import random
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import resparse  # noqa: E402

LANGS = ["siqod", "python", "rust", "go", "ts"]


# ---------------------------------------------------------------- binomial machinery
def logcomb(n, k):
    return math.lgamma(n + 1) - math.lgamma(k + 1) - math.lgamma(n - k + 1)


def pmf(n, k, p):
    if p <= 0:
        return 1.0 if k == 0 else 0.0
    if p >= 1:
        return 1.0 if k == n else 0.0
    return math.exp(logcomb(n, k) + k * math.log(p) + (n - k) * math.log(1 - p))


def cdf(n, k, p):
    return sum(pmf(n, i, p) for i in range(0, k + 1))


def wilson(k, n, z=1.959964):
    if n == 0:
        return (0.0, 1.0)
    p = k / n
    d = 1 + z * z / n
    c = (p + z * z / (2 * n)) / d
    h = z * math.sqrt(p * (1 - p) / n + z * z / (4 * n * n)) / d
    return (max(0.0, c - h), min(1.0, c + h))


def clopper_pearson(k, n, a=0.05):
    """Exact interval by bisection on the binomial tails."""
    def bis(f, lo=0.0, hi=1.0):
        for _ in range(80):
            mid = (lo + hi) / 2
            if f(mid):
                hi = mid
            else:
                lo = mid
        return (lo + hi) / 2
    lo = 0.0 if k == 0 else bis(lambda p: 1 - cdf(n, k - 1, p) >= a / 2)
    hi = 1.0 if k == n else bis(lambda p: cdf(n, k, p) <= a / 2)
    return (lo, hi)


def mcnemar_exact(b, c):
    """two-sided exact p of the discordant pair counts b and c (binomial, p = 1/2)."""
    m = b + c
    if m == 0:
        return 1.0
    k = min(b, c)
    return min(1.0, 2 * cdf(m, k, 0.5))


def fisher_exact(k1, n1, k2, n2):
    """two-sided Fisher exact p (sum of the tables no more likely than the observed one)."""
    tot, kk = n1 + n2, k1 + k2
    lo, hi = max(0, kk - n2), min(kk, n1)

    def pr(x):
        return math.exp(logcomb(n1, x) + logcomb(n2, kk - x) - logcomb(tot, kk))
    p0 = pr(k1)
    return min(1.0, sum(pr(x) for x in range(lo, hi + 1) if pr(x) <= p0 * (1 + 1e-9)))


def mcnemar_range(k1, k2, n):
    """(smallest p, largest p, discordant range) of the exact McNemar test over every pairing of n pairs that has k1 and k2 passes."""
    d = k1 - k2
    best, worst, ms = 2.0, -1.0, []
    for m in range(abs(d), 2 * n + 1):
        if (m - d) % 2:
            continue
        b, c = (m + d) // 2, (m - d) // 2   # b: first passes and second fails, c: the reverse
        if b < 0 or c < 0 or b > min(k1, n - k2) or c > min(k2, n - k1):
            continue
        p = mcnemar_exact(b, c)
        ms.append(m)
        best, worst = min(best, p), max(worst, p)
    return best, worst, (min(ms), max(ms)) if ms else (0, 0)


def holm(ps):
    """Holm-adjusted p-values in the order given."""
    order = sorted(range(len(ps)), key=lambda i: ps[i])
    adj, run = [0.0] * len(ps), 0.0
    for r, i in enumerate(order):
        run = max(run, min(1.0, (len(ps) - r) * ps[i]))
        adj[i] = run
    return adj


# ---------------------------------------------------------------- paired power
def crit(m, alpha):
    """largest c such that 2 P(X <= c | m, 1/2) <= alpha (reject when the smaller discordant count is <= c); -1 if none."""
    c, cum = -1, 0.0
    for k in range(0, m // 2 + 1):
        cum += pmf(m, k, 0.5)
        if 2 * cum <= alpha:
            c = k
        else:
            break
    return c


def power(n, disc, diff, alpha=0.05):
    """power of the exact two-sided McNemar test over n pairs: discordance `disc` (share of pairs that differ), true difference `diff`."""
    p10, p01 = (disc + diff) / 2, (disc - diff) / 2
    if disc <= 0 or p01 < 0:
        return 0.0
    q = p10 / (p10 + p01)
    tot = 0.0
    for m in range(0, n + 1):
        pm = pmf(n, m, disc)
        if pm < 1e-13:
            continue
        c = crit(m, alpha)
        if c < 0:
            continue
        tot += pm * sum(pmf(m, k, q) for k in range(0, m + 1) if k >= m - c or k <= c)
    return min(1.0, tot)


def n_for_power(disc, diff, target=0.8, alpha=0.05, cap=3000):
    n = 8
    while n <= cap:
        if power(n, disc, diff, alpha) >= target:
            return n
        n += 1
    return None


def mde(n, disc, target=0.8, alpha=0.05):
    """smallest true difference (steps of 1/2n of a pair) that the exact paired test finds with the target power."""
    d = 0.0
    while d <= disc + 1e-12:
        if power(n, disc, d, alpha) >= target:
            return d
        d += 1.0 / n
    return None


# ---------------------------------------------------------------- paired analysis of per-run records
def load_runs(paths):
    rows = []
    for p in paths:
        with open(p, encoding="utf-8", newline="") as f:
            for r in csv.DictReader(f):
                rows.append(r)
    return rows


def truthy(v):
    return str(v).strip().lower() in ("true", "1", "yes")


def paired_table(rows, ref="siqod", outcome="first_pass", boot=10000, seed=1):
    """for every language against `ref`: pairs on (model, task incl. #K), exact McNemar, task-clustered bootstrap CI of the difference."""
    cells = {}
    for r in rows:
        cells[(r["lang"], r["model"], r["task"])] = truthy(r[outcome])
    langs = sorted({k[0] for k in cells}, key=lambda x: LANGS.index(x) if x in LANGS else 9)
    out = []
    rnd = random.Random(seed)
    for lang in langs:
        if lang == ref:
            continue
        pairs = [(cells[(ref, m, t)], v) for (l, m, t), v in cells.items() if l == lang and (ref, m, t) in cells]
        if not pairs:
            continue
        b = sum(1 for a, c in pairs if a and not c)
        c_ = sum(1 for a, c in pairs if c and not a)
        per = {}
        for (l, m, t), v in cells.items():
            if l == lang and (ref, m, t) in cells:
                cl = t.split("#")[0]
                s = per.setdefault((m, cl), [0, 0, 0])
                s[0] += cells[(ref, m, t)]
                s[1] += v
                s[2] += 1
        cl = list(per.values())
        ds = []
        for _ in range(boot):
            sa = sb = sn = 0
            for _ in range(len(cl)):
                x = cl[rnd.randrange(len(cl))]
                sa, sb, sn = sa + x[0], sb + x[1], sn + x[2]
            ds.append((sa - sb) / sn)
        ds.sort()
        n = len(pairs)
        out.append({"lang": lang, "pairs": n, "clusters": len(cl), "ref_pass": sum(a for a, _ in pairs), "other_pass": sum(c for _, c in pairs),
                    "b": b, "c": c_, "p": mcnemar_exact(b, c_), "diff": (b - c_) / n, "lo": ds[int(0.025 * boot)], "hi": ds[int(0.975 * boot) - 1]})
    adj = holm([o["p"] for o in out])
    for o, a in zip(out, adj):
        o["p_holm"] = a
    return out


# ---------------------------------------------------------------- report
def pc(x):
    return f"{100 * x:5.1f}"


def line(*cells, w=None):
    return "  ".join(str(c).rjust(w[i]) if i else str(c).ljust(w[i]) for i, c in enumerate(cells))


def summary_report(P):
    sets = [
        ("2026-11-19-large-3samples-5langs-sonnet.txt", "Sonnet, prompt A (answer in the reply)"),
        ("2026-11-19-large-3samples-5langs-fileTool-sonnet.txt", "Sonnet, file-tool prompts"),
        ("2026-11-20-large-3samples-5langs-haiku.txt", "Haiku, file-tool prompts"),
        ("2026-11-17-large-full-sonnet.txt", "Sonnet, 1 sample per task (older compiler)"),
        ("2026-11-16-stage0-1-sonnet.txt", "Sonnet, 22 small tasks"),
    ]
    files = {r["file"]: r for r in resparse.all_files()}
    W = [7, 5, 7, 18, 18, 7]
    P("First-try and within-3 rates with 95% intervals (Wilson, exact Clopper-Pearson). k/n are recovered from the printed percent times runs;")
    P("every recovered k was checked to print back to the same percent. The large sets are 30 tasks x 3 samples: the 90 runs of a language are")
    P("NOT 90 independent trials, so the intervals below are too narrow (the task-level interval needs the per-task records).\n")
    verdicts = []
    for fname, label in sets:
        r = files.get(fname)
        if not r:
            continue
        P(f"== {label}  [{fname}]")
        P(line("lang", "runs", "first k", "first try  Wilson", "first try  exact", "within3", w=[7, 5, 7, 22, 22, 22]))
        cells = {k[0]: c for k, c in r["cells"].items() if k[1] == "ALL" or (k[1] != "ALL" and not any(kk[1] == "ALL" and kk[0] == k[0] for kk in r["cells"]))}
        for lang in LANGS:
            c = cells.get(lang)
            if not c or "runs" not in c:
                continue
            n, k, k3 = c["runs"], c["first_try_k"], c["within3_k"]
            wl, wh = wilson(k, n)
            el, eh = clopper_pearson(k, n)
            w3l, w3h = wilson(k3, n)
            P(line(lang, n, f"{k}", f"{pc(k / n)} [{pc(wl)}, {pc(wh)}]", f"{pc(k / n)} [{pc(el)}, {pc(eh)}]", f"{pc(k3 / n)} [{pc(w3l)}, {pc(w3h)}]",
                   w=[7, 5, 7, 22, 22, 22]))
        ref = cells.get("siqod")
        if ref and "runs" in ref:
            P("\n  Siqod against each language (first try), differences in percentage points, Holm over the comparisons present")
            P(line("vs", "diff pp", "Fisher p", "McNemar p range", "Holm(Fisher)", "claimable", w=[7, 8, 9, 20, 13, 10]))
            comp = []
            for lang in LANGS[1:]:
                c = cells.get(lang)
                if not c or "runs" not in c or c["runs"] != ref["runs"]:
                    continue
                n = ref["runs"]
                f = fisher_exact(ref["first_try_k"], n, c["first_try_k"], n)
                lo, hi, _ = mcnemar_range(ref["first_try_k"], c["first_try_k"], n)
                comp.append((lang, 100 * (ref["first_try_k"] - c["first_try_k"]) / n, f, lo, hi))
            adj = holm([x[2] for x in comp])
            for (lang, d, f, lo, hi), a in zip(comp, adj):
                ok = a < 0.05 and hi < 0.05
                P(line(lang, f"{d:+.1f}", f"{f:.3f}", f"{lo:.3f} to {hi:.3f}", f"{a:.3f}", "yes*" if ok else "no", w=[7, 8, 9, 20, 13, 10]))
                verdicts.append((label, lang, d, ok))
        P("")
    P("* `yes` only means the difference passes the sample-level tests; with 3 samples per task the clusters make the real evidence weaker, so")
    P("  a `yes` is provisional until the per-task records are re-scored; every `no` stands (clustering can only widen the intervals).\n")
    # prompt-variant spread
    a, b = files.get("2026-11-19-large-3samples-5langs-sonnet.txt"), files.get("2026-11-19-large-3samples-5langs-fileTool-sonnet.txt")
    if a and b:
        P("Spread between the two Sonnet runs of 2026-11-19 (different prompt rules, same model, tasks and compiler): a reference for how far one language's rate")
        P("moves with the prompt alone")
        P(line("lang", "prompt A", "file-tool", "diff pp", "Fisher p", w=[7, 9, 10, 8, 9]))
        ca = {k[0]: c for k, c in a["cells"].items() if k[1] == "ALL"}
        cb = {k[0]: c for k, c in b["cells"].items() if k[1] == "ALL"}
        for lang in LANGS:
            if lang in ca and lang in cb:
                x, y = ca[lang], cb[lang]
                P(line(lang, pc(x["first_try_k"] / x["runs"]), pc(y["first_try_k"] / y["runs"]), f"{100 * (x['first_try_k'] / x['runs'] - y['first_try_k'] / y['runs']):+.1f}",
                       f"{fisher_exact(x['first_try_k'], x['runs'], y['first_try_k'], y['runs']):.3f}", w=[7, 9, 10, 8, 9]))
        P("")


def power_report(P):
    P("Power of the exact two-sided paired McNemar test. alpha 0.0125 is the Holm threshold of the smallest p among four comparisons against Siqod;")
    P("alpha 0.05 is a single pre-planned comparison. n = paired tasks, disc = share of tasks where the two languages differ, d = true difference of the rates.\n")
    for alpha in (0.0125, 0.05):
        P(f"-- alpha {alpha}")
        P("Paired tasks needed for 80% power")
        P(line("d (pp)", "disc 0.1", "disc 0.2", "disc 0.3", w=[7, 9, 9, 9]))
        for d in (0.05, 0.10, 0.15, 0.20):
            P(line(f"{100 * d:.0f}", *[(n_for_power(disc, d, 0.8, alpha) if disc >= d else "-") for disc in (0.1, 0.2, 0.3)], w=[7, 9, 9, 9]))
        P("\nPower at the task counts we have, disc 0.2")
        P(line("n", "d 5pp", "d 10pp", "d 15pp", "d 20pp", w=[5, 7, 7, 7, 7]))
        for n in (22, 30, 90, 100, 230):
            P(line(n, *[f"{100 * power(n, 0.2, d, alpha):.0f}%" for d in (0.05, 0.10, 0.15, 0.20)], w=[5, 7, 7, 7, 7]))
        P("\nMinimum detectable difference at 80% power (pp)")
        P(line("n", "disc 0.1", "disc 0.2", "disc 0.3", w=[5, 9, 9, 9]))
        for n in (22, 30, 90, 100):
            row = []
            for disc in (0.1, 0.2, 0.3):
                m = mde(n, disc, 0.8, alpha)
                row.append("-" if m is None else f"{100 * m:.0f}")
            P(line(n, *row, w=[5, 9, 9, 9]))
        P("")
    P("(`-` means no difference up to the discordance is detected: not enough pairs. n = 30 is the 30 large tasks; n = 90 counts the 3 samples as")
    P("independent pairs, which they are not; n = 100 is the 100 small tasks of a full 6.1 run. The first table at alpha 0.0125 reproduces the R14")
    P("report's figures: 98, 229 and 344 paired tasks, and for n = 90 a power of 74.5%, 27.1% and 4.4% for 15, 10 and 5 pp at disc 0.2.)")


def selftest():
    # exact McNemar on a known table: b=10, c=2 -> p = 2 * P(X <= 2 | 12, 1/2) = 0.0386...
    assert abs(mcnemar_exact(10, 2) - 0.03857421875) < 1e-12
    assert mcnemar_exact(0, 0) == 1.0 and mcnemar_exact(5, 5) == 1.0
    # Fisher: the tea tasting table 3 1 / 1 3 has two-sided p = 0.4857
    assert abs(fisher_exact(3, 4, 1, 4) - 0.485714) < 1e-5
    # Wilson 0/10 and 10/10 and a known value
    assert wilson(0, 10)[0] == 0.0 and abs(wilson(5, 10)[0] - 0.2366) < 1e-3
    lo, hi = clopper_pearson(5, 10)
    assert abs(lo - 0.1871) < 1e-3 and abs(hi - 0.8129) < 1e-3
    assert clopper_pearson(0, 10)[0] == 0.0 and abs(clopper_pearson(0, 10)[1] - 0.3085) < 1e-3
    # Holm
    assert holm([0.01, 0.04, 0.03]) == [0.03, 0.06, 0.06]
    # the p range contains the exact p of a concrete pairing and is ordered
    lo, hi, rng = mcnemar_range(80, 70, 90)
    assert lo <= mcnemar_exact(12, 2) <= hi and rng[0] == 10
    # power: a synthetic pair of result sets with a known discordance reproduces the power by simulation (seeded)
    rnd = random.Random(7)
    n, disc, diff, reps = 100, 0.2, 0.15, 400
    hits = 0
    for _ in range(reps):
        b = c = 0
        for _ in range(n):
            u = rnd.random()
            if u < (disc + diff) / 2:
                b += 1
            elif u < disc:
                c += 1
        hits += mcnemar_exact(b, c) < 0.05
    sim = hits / reps
    assert abs(sim - power(n, disc, diff)) < 0.08, (sim, power(n, disc, diff))
    # the figures of the R14 report (alpha 0.0125): 98, 229 and 344 paired tasks; n = 90 gives 74.5%, 27.1%, 4.4%
    assert (n_for_power(0.2, 0.15, 0.8, 0.0125), n_for_power(0.2, 0.10, 0.8, 0.0125), n_for_power(0.3, 0.10, 0.8, 0.0125)) == (98, 229, 344)
    assert [round(100 * power(90, 0.2, d, 0.0125), 1) for d in (0.15, 0.10, 0.05)] == [74.5, 27.1, 4.4]
    # the n needed is monotone and within one task of a direct scan
    nn = n_for_power(0.2, 0.15)
    assert power(nn, 0.2, 0.15) >= 0.8 > power(nn - 1, 0.2, 0.15) or power(nn - 1, 0.2, 0.15) >= 0.8 - 0.05
    # paired table from per-run records with a known discordance: 100 tasks x 1 sample, siqod passes 80, python 70, 12 vs 2 discordant
    rows = []
    for t in range(100):
        a = t < 80
        if t < 10:
            c = False            # siqod only
        elif t < 12:
            a, c = False, True   # python only
        elif t < 80:
            c = True
        else:
            c = False
        rows.append({"lang": "siqod", "model": "m", "task": f"{t:03d}", "first_pass": str(a)})
        rows.append({"lang": "python", "model": "m", "task": f"{t:03d}", "first_pass": str(c)})
    res = paired_table(rows, boot=500)[0]
    assert (res["b"], res["c"], res["pairs"]) == (10, 2, 100) and abs(res["p"] - 0.03857421875) < 1e-12 and abs(res["diff"] - 0.08) < 1e-12
    assert res["lo"] < 0.08 < res["hi"]
    # clustering: three samples of a task are one cluster
    rows = []
    for t in range(10):
        for s in range(3):
            rows.append({"lang": "siqod", "model": "m", "task": f"t{t}#{s}", "first_pass": str(t < 5)})
            rows.append({"lang": "go", "model": "m", "task": f"t{t}#{s}", "first_pass": str(True)})
    r = paired_table(rows, boot=200)[0]
    assert r["pairs"] == 30 and r["clusters"] == 10
    print("selftest ok")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--runs-csv", nargs="*")
    ap.add_argument("--power", action="store_true")
    ap.add_argument("--selftest", action="store_true")
    ap.add_argument("--out")
    a = ap.parse_args()
    if a.selftest:
        selftest()
        return
    out = []
    P = out.append
    if a.runs_csv:
        rows = load_runs(a.runs_csv)
        for outcome in ("first_pass", "solved"):
            P(f"Paired analysis, outcome {outcome}, Siqod against each language ({len(rows)} run records)")
            P(line("vs", "pairs", "clusters", "b", "c", "diff pp", "95% CI (task bootstrap)", "McNemar p", "Holm p", w=[7, 6, 8, 4, 4, 8, 24, 10, 8]))
            for o in paired_table(rows, outcome=outcome):
                P(line(o["lang"], o["pairs"], o["clusters"], o["b"], o["c"], f"{100 * o['diff']:+.1f}", f"[{100 * o['lo']:+.1f}, {100 * o['hi']:+.1f}]",
                       f"{o['p']:.4f}", f"{o['p_holm']:.4f}", w=[7, 6, 8, 4, 4, 8, 24, 10, 8]))
            P("")
    elif a.power:
        power_report(P)
    else:
        summary_report(P)
        power_report(P)
    text = "\n".join(out) + "\n"
    if a.out:
        with open(a.out, "w", encoding="utf-8", newline="\n") as f:
            f.write(text)
    sys.stdout.write(text)


if __name__ == "__main__":
    main()
