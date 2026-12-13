"""How often the first check is spent on a program that already fails a visible example (item 9.452, part b; no model call).

    python -I eval/visible_first.py ATTEMPTS.jsonl [ATTEMPTS.jsonl ...]

The unit rules let the agent run the visible examples itself before it spends a check. The harness does not see those runs, but it sees the
result of the first check: a first check that fails a visible example is a check the agent could have saved by running the examples first,
so the count of such checks is the number of first-try failures that running the examples would have caught (a lower bound of the first
tries lost to not running them: a hidden case can fail for the same reason). Prints aggregates per language only: no source, no task text,
no file names. The records are the `check` events of `eval/run.py` (`attempt`, `outcome`, `visible_pass`, `visible_total`)."""
import json
import sys


def first_checks(records):
    """The first check of each unit: {unit: record}."""
    out = {}
    for r in records:
        if r.get("event") == "check" and r.get("attempt") == 1:
            out[r["unit"]] = r
    return out


def count(records):
    """{lang: {"units": n, "pass": n, "compile": n, "visible": n, "hidden_only": n}} over the first checks."""
    table = {}
    for r in first_checks(records).values():
        t = table.setdefault(r["lang"], {"units": 0, "pass": 0, "compile": 0, "visible": 0, "hidden_only": 0})
        t["units"] += 1
        if r["outcome"] == "pass":
            t["pass"] += 1
        elif not r.get("compile_ok", True):
            t["compile"] += 1
        elif r["visible_pass"] < r["visible_total"]:
            t["visible"] += 1
        else:
            t["hidden_only"] += 1
    return table


def render(table):
    lines = ["| language | first checks | passed | compile error | failed a visible example | failed hidden cases only |", "|---|---|---|---|---|---|"]
    for lang in sorted(table):
        t = table[lang]
        lines.append(f"| {lang} | {t['units']} | {t['pass']} | {t['compile']} | {t['visible']} | {t['hidden_only']} |")
    return "\n".join(lines)


def selftest():
    def rec(unit, lang, attempt, outcome, vp, vt, ok=True):
        return {"event": "check", "unit": unit, "lang": lang, "attempt": attempt, "outcome": outcome, "visible_pass": vp, "visible_total": vt, "compile_ok": ok}
    rows = [rec("a", "siqod", 1, "pass", 3, 3), rec("b", "siqod", 1, "wrong_output", 1, 3), rec("b", "siqod", 2, "pass", 3, 3),
            rec("c", "siqod", 1, "wrong_output", 3, 3), rec("d", "siqod", 1, "compile_error", 0, 3, False), {"event": "prepare", "unit": "e"}]
    t = count(rows)["siqod"]
    assert t == {"units": 4, "pass": 1, "compile": 1, "visible": 1, "hidden_only": 1}, t
    assert "| siqod | 4 | 1 | 1 | 1 | 1 |" in render(count(rows))


def main():
    if sys.argv[1:] == ["--selftest"]:
        selftest()
        print("visible_first selftest passed")
        return
    records = []
    for p in sys.argv[1:]:
        with open(p, encoding="utf-8") as f:
            records += [json.loads(line) for line in f if line.strip()]
    print(render(count(records)))


if __name__ == "__main__":
    main()
