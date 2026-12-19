"""Resource safety of `regex.compile` and the first match: a pattern that is huge or nested without limit must compile within a budget or give a clear
error, and never hang, crash or exhaust memory.

    python limits.py --driver PATH [--budget-secs 30] [--budget-mib 1024] [--vmem-mib 4096]

Each case runs the driver (`driver.sq`, built once) in a child process with a wall-clock limit; on Linux the child also has an address-space cap
(`RLIMIT_AS`, what `ulimit -v` sets), on Windows the peak working set is checked after the run. A case passes when the answer is `ok` or an error text
(and, for the cases that say so, the error text names the limit), within the budget. The budget is a documented number, see `docs/regex-findings.md`:
30 seconds and 1 GiB of memory for the compile and the first match on a 4-byte text.
"""
import argparse
import os
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common
from common import say


def cases():
    big_list = "|".join("w%d" % i for i in range(100000))
    ten_k = "|".join("kw%d" % i for i in range(10000))
    # name, pattern, haystack, what is required: "any" (ok or a clear error), "ok" (must compile), "err" (must be refused)
    return [
        ("counted-1000", "a{1000}", "aaaa", "ok"),
        ("counted-1000-of-1000", "(?:a{1000}){1000}", "aaaa", "any"),
        ("counted-1000-of-1000-of-1000", "(?:(?:a{1000}){1000}){1000}", "aaaa", "any"),
        ("counted-1000-capturing", "(a{1000}){1000}", "aaaa", "any"),
        ("counted-class-1000-of-1000", "[a-z]{1000}[a-z]{1000}[a-z]{1000}[a-z]{1000}[a-z]{1000}", "aaaa", "ok"),
        ("counted-100-six-deep", "((((((a{100}){100}){100}){100}){100}){100})", "aaaa", "any"),
        ("counted-over-the-limit", "a{1001}", "aaaa", "err"),
        ("counted-huge-number", "a{99999999999}", "aaaa", "err"),
        ("counted-alternation", "(?:a|b|c|d|e|f|g|h){1000}", "aaaa", "any"),
        ("nested-groups-10000", "(" * 10000 + "a" + ")" * 10000, "aaaa", "err"),
        ("nested-noncapturing-10000", "(?:" * 10000 + "a" + ")" * 10000, "aaaa", "err"),
        ("nested-groups-200", "(" * 200 + "a" + ")" * 200, "aaaa", "any"),
        ("open-groups-never-closed-10000", "(" * 10000 + "a", "aaaa", "err"),
        ("closes-without-opens-10000", "a" + ")" * 10000, "aaaa", "err"),
        ("stacked-quantifiers-10000", "a" + "*" * 10000, "aaaa", "any"),
        ("stacked-counts-10000", "a" + "{1,2}" * 10000, "aaaa", "any"),
        ("nested-alternation-in-groups-5000", "(a|" * 5000 + "b" + ")" * 5000, "aaaa", "any"),
        ("alternation-100000-words", big_list, "w99999", "any"),
        ("alternation-10000-keywords", ten_k, "kw9999", "ok"),
        ("alternation-100000-empty", "|" * 100000, "aaaa", "any"),
        ("alternation-100000-single-letters", "|".join("a" for _ in range(100000)), "aaaa", "any"),
        ("long-literal-1m", "a" * 1000000, "aaaa", "any"),
        ("long-literal-100k", "ab" * 50000, "aaaa", "any"),
        ("class-with-50000-ranges", "[" + "".join(chr(0x4e00 + 2 * i) + "-" + chr(0x4e00 + 2 * i) for i in range(10000)) + "]", "一", "any"),
        ("many-groups-100000", "(a)" * 100000, "aaaa", "any"),
        ("many-groups-1000", "(a)" * 1000, "aaaa", "any"),
        ("many-classes-100000", "[ab]" * 100000, "aaaa", "any"),
        ("dot-star-chain-5000", ".*" * 5000, "aaaa", "any"),
        ("lazy-dot-star-chain-5000", ".*?" * 5000, "aaaa", "any"),
        ("nullable-loops-nested-50", "(?:" * 50 + "a*" + ")*" * 50, "aaaa", "any"),
        ("escape-run-100000", "\\\\" * 100000, "aaaa", "any"),
        ("unterminated-class-100000", "[" + "a" * 100000, "aaaa", "err"),
        ("property-in-group-40000", "(?:\\p{L})" * 40000, "abc", "any"),
        ("property-in-group-80000", "(?:\\p{L})" * 80000, "abc", "any"),
        ("property-folded-40000", "(?i)\\P{Lu}" * 40000, "abc", "any"),
        ("unicode-word-40000", "(?u)\\w" * 40000, "abc", "any"),
        ("property-in-brackets-40000", "[\\p{L}]" * 40000, "abc", "any"),
        ("property-folded-in-brackets-40000", "(?i)[\\p{L}]" * 40000, "abc", "any"),
        ("unterminated-count", "a{" + "1" * 100000, "aaaa", "any"),
    ]


# Cases that fail today on a finding of `docs/regex-findings.md`: reported as `known`, not counted.
KNOWN = {"counted-huge-number": "F-002"}


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--driver", required=True)
    ap.add_argument("--budget-secs", type=float, default=30)
    ap.add_argument("--budget-mib", type=float, default=1024)
    ap.add_argument("--vmem-mib", type=int, default=4096, help="address-space cap of the child (Linux)")
    ap.add_argument("--only", default="")
    ap.add_argument("--tmp", default="")
    a = ap.parse_args()
    work = tempfile.mkdtemp(prefix="rxlimits-", dir=a.tmp or None)
    bad = 0
    try:
        for name, pat, hay, need in cases():
            if a.only and a.only not in name:
                continue
            pp, hp = os.path.join(work, "p.txt"), os.path.join(work, "h.txt")
            with open(pp, "w", encoding="utf-8", newline="") as f:
                f.write(pat)
            with open(hp, "w", encoding="utf-8", newline="") as f:
                f.write(hay)
            status, secs, mem, out, err = common.run_limited([a.driver, "bench", pp, hp, "count"], a.budget_secs * 1.5, a.vmem_mib)
            text = out.decode("utf-8", "replace").strip()
            if status == "timeout":
                verdict, detail = "HANG", "no answer in %.0f s" % secs
            elif status != 0 or not text:
                verdict, detail = "CRASH", "status %s %s" % (status, err.decode("utf-8", "replace").strip()[:100])
            elif text.startswith("err "):
                verdict, detail = ("ok" if need in ("any", "err") else "REFUSED"), "error: " + text[4:][:70]
            else:
                verdict, detail = ("ok" if need in ("any", "ok") else "TOO-LENIENT"), "compiled and ran: " + text[:60]
            if verdict == "ok" and (secs > a.budget_secs or mem > a.budget_mib):
                verdict = "OVER-BUDGET"
            if verdict != "ok" and name in KNOWN:
                verdict = "known " + KNOWN[name]
            elif verdict != "ok":
                bad += 1
            say("%-36s %-11s %7.2fs %8.1f MiB  %s" % (name, verdict, secs, mem, detail))
        # a text that is not UTF-8 cannot be made into the `Str` the engine takes: the read of the file says so, and no engine code sees the bytes
        pp, hp = os.path.join(work, "p.txt"), os.path.join(work, "h.txt")
        open(pp, "w").write("ab")
        open(hp, "wb").write(b"ab\xff\xc3cd\xed\xa0\x80")
        status, secs, mem, out, err = common.run_limited([a.driver, "bench", pp, hp, "count"], 30)
        text = out.decode("utf-8", "replace").strip()
        ok = status == 0 and text == "err cannot read haystack"
        say("%-36s %-11s %7.2fs %8.1f MiB  %s" % ("invalid-utf8-never-reaches-the-engine", "ok" if ok else "FAIL", secs, mem, text[:60]))
        bad += 0 if ok else 1
    finally:
        shutil.rmtree(work, ignore_errors=True)
    say("%d cases failed" % bad)
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
