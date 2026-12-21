"""Analyze corpus/synth-b/ verified solutions, repair pairs, and first-try failures.

Usage:
    python -I tools/synth/analyze_b.py
"""
import json
import sys
from collections import Counter, defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent.parent
TASKS_PATH = ROOT / "tools" / "synth" / "tasks_b.jsonl"
HELDOUT_PATH = ROOT / "tools" / "synth" / "heldout_b.txt"
VERIFIED_PATH = ROOT / "corpus" / "synth-b" / "verified.jsonl"
REPAIR_PATH = ROOT / "corpus" / "synth-b" / "repair_pairs.jsonl"


def load_jsonl(path: Path) -> list[dict]:
    rows = []
    with path.open("r", encoding="utf-8") as f:
        for line in f:
            line = line.strip()
            if line:
                rows.append(json.loads(line))
    return rows


def load_heldout(path: Path) -> set[str]:
    return {
        ln.strip()
        for ln in path.read_text(encoding="utf-8").splitlines()
        if ln.strip() and not ln.strip().startswith("#")
    }


def main() -> int:
    tasks = load_jsonl(TASKS_PATH)
    heldout = load_heldout(HELDOUT_PATH)
    verified = load_jsonl(VERIFIED_PATH)
    repairs = load_jsonl(REPAIR_PATH)

    # Leakage assertion
    v_ids = {r["task_id"] for r in verified}
    r_ids = {r["task_id"] for r in repairs}
    assert not (v_ids & heldout), f"Heldout leak in verified.jsonl: {v_ids & heldout}"
    assert not (r_ids & heldout), f"Heldout leak in repair_pairs.jsonl: {r_ids & heldout}"

    # Gate verification
    for row in verified:
        gates = row["gates"]
        assert all(gates.values()), f"Non-passing gate in verified.jsonl: {row['task_id']} {gates}"

    # Domain stats
    by_domain: dict[str, dict[str, int]] = defaultdict(lambda: {"total": 0, "first_try": 0, "repaired": 0})
    for row in verified:
        d = row["domain"]
        by_domain[d]["total"] += 1
        if row["first_try_pass"]:
            by_domain[d]["first_try"] += 1
        else:
            by_domain[d]["repaired"] += 1

    # Failure breakdown from repair_pairs.jsonl (round 1 only)
    r1_repairs = [r for r in repairs if r["round"] == 1]
    error_codes = Counter()
    failed_gate_combos = Counter()
    non_fmt_failures = []
    fmt_only_by_domain = Counter()

    for r in r1_repairs:
        fg = tuple(r["failed_gates"])
        failed_gate_combos[fg] += 1
        for c in r["error_codes"]:
            error_codes[c] += 1
        if fg == ("fmt",):
            fmt_only_by_domain[r["domain"]] += 1
        else:
            non_fmt_failures.append(
                {
                    "task_id": r["task_id"],
                    "domain": r["domain"],
                    "failed_gates": r["failed_gates"],
                    "error_codes": r["error_codes"],
                    "diagnostics": [
                        {"code": d.get("code", ""), "msg": d.get("msg", "")}
                        for d in r.get("diagnostics", [])[:3]
                    ],
                }
            )

    summary = {
        "tasks_total": len(tasks),
        "heldout_total": len(heldout),
        "verified_total": len(verified),
        "repair_pairs_total": len(repairs),
        "first_try_overall": {
            "passed": sum(1 for r in verified if r["first_try_pass"]),
            "total": len(verified),
            "pct": round(100.0 * sum(1 for r in verified if r["first_try_pass"]) / max(1, len(verified)), 1),
        },
        "semantic_first_try_overall": {
            "passed": len(verified) - len(non_fmt_failures),
            "total": len(verified),
            "pct": round(100.0 * (len(verified) - len(non_fmt_failures)) / max(1, len(verified)), 1),
        },
        "by_domain": {
            d: {
                **stats,
                "first_try_pct": round(100.0 * stats["first_try"] / max(1, stats["total"]), 1),
                "fmt_only_fails": fmt_only_by_domain[d],
                "non_fmt_fails": stats["repaired"] - fmt_only_by_domain[d],
                "semantic_first_try_pct": round(
                    100.0 * (stats["total"] - (stats["repaired"] - fmt_only_by_domain[d])) / max(1, stats["total"]),
                    1,
                ),
            }
            for d, stats in sorted(by_domain.items())
        },
        "error_code_counts": dict(error_codes.most_common()),
        "failed_gate_combos": {"+".join(k): v for k, v in failed_gate_combos.most_common()},
        "non_fmt_failures": non_fmt_failures,
    }

    print(json.dumps(summary, indent=2, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
