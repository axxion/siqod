"""Scorer and statistical analyzer for external comparison (Siqod, Rust, Go).

Pure Python standard library; safe under `python -I`.
Computes:
  - Per-language pass rates (overall, visible, hidden, single-file, multi-file) with Wilson 95% CIs
  - Compile rates, partial credit (case pass fraction), median source bytes & approx tokens
  - Exact two-sided McNemar test on paired tasks (Siqod vs Rust, Siqod vs Go) with Holm-Bonferroni correction
  - Deterministic task-clustered bootstrap (10,000 resamples, fixed seed) for paired pass-rate difference
  - Fault-detection selftest (`--selftest-faults`) against intentionally broken solutions in the private answer key (`faulty/`)

Usage:
  python -I scorer.py --input results.json
  python -I scorer.py --selftest-faults --answer-key DIR     (or set EXT_CMP_ANSWER_KEY)
"""
import argparse
import json
import math
import os
import random
import statistics
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
if HERE not in sys.path:
    sys.path.insert(0, HERE)

import runner

FAULT_CASES = [
    ("compile_error", "compile_error"),
    ("wrong_answer", "wrong_answer"),
    ("hidden_fail", "hidden_fail"),
    ("runtime_error", "runtime_error"),
    ("timeout", "timeout"),
]


def wilson_ci(k, n, z=1.959963984540054):
    if n == 0:
        return (0.0, 0.0)
    p = k / n
    denom = 1.0 + z * z / n
    center = (p + z * z / (2.0 * n)) / denom
    half = (z / denom) * math.sqrt((p * (1.0 - p) + z * z / (4.0 * n)) / n)
    return (max(0.0, center - half), min(1.0, center + half))


def exact_mcnemar_p(b, c):
    """Exact two-sided McNemar p-value from discordant counts (b, c)."""
    n = b + c
    if n == 0:
        return 1.0
    m = min(b, c)
    # Sum binomial probabilities P(X <= m) for X ~ Binomial(n, 0.5)
    prob = sum(math.comb(n, i) for i in range(m + 1)) / (2 ** n)
    return min(1.0, 2.0 * prob)


def holm_adjust(p_values):
    """Holm-Bonferroni step-down adjusted p-values."""
    m = len(p_values)
    indexed = sorted(enumerate(p_values), key=lambda kv: kv[1])
    adjusted = [0.0] * m
    running_max = 0.0
    for rank, (orig_idx, p) in enumerate(indexed):
        val = min(1.0, p * (m - rank))
        running_max = max(running_max, val)
        adjusted[orig_idx] = running_max
    return adjusted


def paired_bootstrap_diff(pairs, n_boot=10000, seed=20261222):
    """Task-clustered bootstrap 95% CI for mean(a - b) over paired (a, b) in {0,1}."""
    n = len(pairs)
    if n == 0:
        return (0.0, 0.0)
    rng = random.Random(seed)
    diffs = []
    for _ in range(n_boot):
        s = 0
        for _ in range(n):
            a, b = pairs[rng.randrange(n)]
            s += (a - b)
        diffs.append(s / n)
    diffs.sort()
    lo = diffs[int(0.025 * n_boot)]
    hi = diffs[int(0.975 * n_boot)]
    return (lo, hi)


def score_records(records):
    by_lang = {}
    for r in records:
        by_lang.setdefault(r["lang"], []).append(r)

    summary = {}
    for lang, rs in sorted(by_lang.items()):
        n = len(rs)
        passed = sum(1 for r in rs if r["passed"])
        compiled = sum(1 for r in rs if r["compiled"])
        vis_all = sum(1 for r in rs if r["compiled"] and r["visible_passed"] == r["visible_total"])
        hid_all = sum(1 for r in rs if r["compiled"] and r["hidden_passed"] == r["hidden_total"])
        multi = [r for r in rs if r.get("kind") == "multi"]
        multi_ok = sum(1 for r in multi if r["passed"])
        case_fracs = []
        for r in rs:
            tot = r["visible_total"] + r["hidden_total"]
            ok = (r["visible_passed"] + r["hidden_passed"]) if r["compiled"] else 0
            case_fracs.append(ok / tot if tot else 0.0)
        lo, hi = wilson_ci(passed, n)
        summary[lang] = {
            "n": n,
            "passed": passed,
            "pass_rate": round(passed / n, 4) if n else 0.0,
            "wilson_95": [round(lo, 4), round(hi, 4)],
            "compiled": compiled,
            "compile_rate": round(compiled / n, 4) if n else 0.0,
            "visible_all_pass": vis_all,
            "hidden_all_pass": hid_all,
            "multi_passed": multi_ok,
            "multi_total": len(multi),
            "partial_credit": round(sum(case_fracs) / n, 4) if n else 0.0,
            "median_bytes": int(statistics.median(r["source_bytes"] for r in rs)) if rs else 0,
            "median_tokens_approx": int(statistics.median(r["tokens_approx"] for r in rs)) if rs else 0,
        }

    comparisons = []
    if "siqod" in by_lang:
        def per_task(rs):
            runs = {}
            for r in rs:
                runs.setdefault(r["task"], []).append(int(r["passed"]))
            return {t: sum(v) / len(v) for t, v in runs.items()}, any(len(v) > 1 for v in runs.values())

        siq_map, siq_repeated = per_task(by_lang["siqod"])
        raw_ps = []
        for other in ("rust", "go"):
            if other not in by_lang:
                continue
            oth_map, oth_repeated = per_task(by_lang[other])
            repeated = siq_repeated or oth_repeated
            shared = sorted(set(siq_map) & set(oth_map))
            pairs = [(siq_map[t], oth_map[t]) for t in shared]
            b = sum(1 for a, o in pairs if a > o)
            c = sum(1 for a, o in pairs if a < o)
            # McNemar is defined for one run per task; with replicates only the bootstrap applies.
            p = None if repeated else exact_mcnemar_p(b, c)
            diff = (sum(a - o for a, o in pairs) / len(pairs)) if pairs else 0.0
            ci_lo, ci_hi = paired_bootstrap_diff(pairs)
            if p is not None:
                raw_ps.append(p)
            comparisons.append({
                "pair": f"siqod_vs_{other}",
                "n_shared": len(pairs),
                "siqod_only": b,
                "other_only": c,
                "diff": round(diff, 4),
                "bootstrap_95": [round(ci_lo, 4), round(ci_hi, 4)],
                "mcnemar_p": None if p is None else round(p, 6),
            })
        adj = holm_adjust(raw_ps)
        for comp in comparisons:
            comp["holm_p"] = None
        for comp, ap_val in zip([x for x in comparisons if x["mcnemar_p"] is not None], adj):
            comp["holm_p"] = round(ap_val, 6)

    return {"languages": summary, "comparisons": comparisons}


def print_report(report):
    print("=== External Comparison Score Summary ===")
    print(f"{'Lang':<8} {'Pass':<10} {'Rate':<8} {'Wilson 95%':<18} {'Comp':<8} {'Multi':<8} {'Partial':<8} {'MedTok':<8}")
    for lang, s in report["languages"].items():
        w = f"[{s['wilson_95'][0]*100:4.1f}, {s['wilson_95'][1]*100:4.1f}]%"
        print(
            f"{lang:<8} {s['passed']}/{s['n']:<7} {s['pass_rate']*100:5.1f}%  {w:<18} "
            f"{s['compile_rate']*100:5.1f}%  {s['multi_passed']}/{s['multi_total']:<5} "
            f"{s['partial_credit']*100:5.1f}%  {s['median_tokens_approx']:<8}"
        )
    if report["comparisons"]:
        print("\n=== Paired Comparisons (Siqod minus comparator) ===")
        for c in report["comparisons"]:
            ci = f"[{c['bootstrap_95'][0]*100:+5.1f}, {c['bootstrap_95'][1]*100:+5.1f}] pp"
            tests = "mcnemar: n/a (repeated runs)" if c["mcnemar_p"] is None else \
                f"mcnemar_p={c['mcnemar_p']:.4f}  holm_p={c['holm_p']:.4f}"
            print(
                f"{c['pair']:<16} n={c['n_shared']} disc=({c['siqod_only']},{c['other_only']}) "
                f"diff={c['diff']*100:+5.1f} pp  boot95={ci}  {tests}"
            )


def selftest_faults(answer_key=None):
    """Verify that intentionally broken solutions in the answer key's faulty/ are caught."""
    key = runner.answer_key_dir(answer_key)
    faulty_root = os.path.join(key, "faulty")
    task_id = "01-metric-rollup"
    ok = 0
    total = 0
    failures = []
    for lang in runner.LANGS:
        for fault_name, expected_cat in FAULT_CASES:
            total += 1
            sol = os.path.join(faulty_root, lang, fault_name + runner.EXT[lang])
            timeout_s = 1.0 if fault_name == "timeout" else 5.0
            res = runner.evaluate(lang, task_id, sol, suite="all", timeout_s=timeout_s, answer_key=key)
            if (not res["passed"]) and res["failure_category"] == expected_cat:
                ok += 1
                print(f"CAUGHT [{lang:5s}] {fault_name:<14s} -> {res['failure_category']} (vis={res['visible_passed']}/{res['visible_total']}, hid={res['hidden_passed']}/{res['hidden_total']})")
            else:
                failures.append((lang, fault_name, expected_cat, res["passed"], res["failure_category"]))
                print(f"MISSED [{lang:5s}] {fault_name:<14s}: expected {expected_cat}, got passed={res['passed']} cat={res['failure_category']}")
    print(f"Fault detection selftest: {ok}/{total} caught cleanly")
    return 0 if not failures else 1


def selftest_stats():
    # Known exact McNemar values: b=10, c=0 -> 2 * (1/1024) = 0.001953125
    assert abs(exact_mcnemar_p(10, 0) - 2.0 / 1024.0) < 1e-12
    assert exact_mcnemar_p(0, 0) == 1.0
    assert holm_adjust([0.01, 0.04]) == [0.02, 0.04]
    lo, hi = wilson_ci(20, 20)
    assert 0.80 < lo < 0.85 and hi == 1.0
    def rec(lang, passed):
        return {"task": "t", "lang": lang, "kind": "single", "passed": passed, "compiled": True,
                "visible_passed": 0, "visible_total": 0, "hidden_passed": 0, "hidden_total": 1,
                "source_bytes": 1, "tokens_approx": 1}

    rep = score_records([rec("siqod", True), rec("siqod", False), rec("rust", True), rec("rust", True)])
    comp = rep["comparisons"][0]
    assert comp["diff"] == -0.5 and comp["mcnemar_p"] is None and comp["holm_p"] is None
    print("Stats unit selftest: ok")
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description="External comparison scorer (Siqod, Rust, Go)")
    ap.add_argument("--input", help="JSON results file from runner.py --verify-refs")
    ap.add_argument("--json", action="store_true")
    ap.add_argument("--selftest-faults", action="store_true", help="verify scorer catches intentionally broken solutions")
    ap.add_argument("--answer-key", help="private answer key directory (or set EXT_CMP_ANSWER_KEY)")
    ap.add_argument("--selftest-stats", action="store_true", help="verify statistical functions")
    args = ap.parse_args(argv)

    if args.selftest_stats:
        return selftest_stats()
    if args.selftest_faults:
        return selftest_faults(args.answer_key)
    if not args.input:
        ap.error("Provide --input FILE, --selftest-faults, or --selftest-stats")

    with open(args.input, "r", encoding="utf-8") as f:
        records = json.load(f)
    rep = score_records(records)
    if args.json:
        print(json.dumps(rep, indent=2))
    else:
        print_report(rep)
    return 0


if __name__ == "__main__":
    sys.exit(main())
