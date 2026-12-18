"""A table of (pattern, haystack, expected count) cases through one compiled driver: MB/s, peak memory, and a baseline to compare against.

    python bench.py --siq PATH [--full] [--runs 3] [--only substr,substr] [--timeout 120] [--tmp DIR]
    python bench.py --siq PATH --update-baseline          # write baseline.json from this run (use --full)
    python bench.py --siq PATH --compare baseline.json    # exit 1 on a wrong count, a timeout, or a match speed more than 15% below the baseline

The driver (`driver.sq`) is built once; for every case it reads the pattern and the haystack from files, compiles, runs `count` (or `matches` or
`find`) and prints the time of the matching alone, measured inside the program. The row reports the minimum of the runs, so MB/s is the speed of the
engine and not of the process start or the file read; the peak memory is of the whole process (the haystack included, so a 50 MB row starts near 50 MiB).
There is no Rust twin (nothing is downloaded and the `regex` crate is not a dependency): the reference for later changes is `baseline.json`.
Sizes are decimal: 1k = 1,000 bytes, 1m = 1,000,000, 50m = 50,000,000; the default run stops at 1m, `--full` adds the 50m rows.
The expected counts come from the reference of `refmatch.py` checked against Python's `re`, or are known by construction; a 50m haystack is a 1m
chunk repeated, and only patterns that cannot match across the chunk edge (`local`) are asked for there.
"""
import argparse
import json
import os
import platform
import random
import shutil
import subprocess
import sys
import tempfile
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common
import refmatch as R
from common import say

HERE = os.path.dirname(os.path.abspath(__file__))
SIZES = {"1k": 1000, "1m": 1000000, "50m": 50000000}
CHUNK = 1000000

# ---- haystacks ----

WORDS = None


def vocabulary(rng):
    syl = ["ba", "ce", "di", "fo", "gu", "ha", "ji", "ka", "lo", "mu", "ne", "pi", "qua", "ro", "su", "ti", "va", "wo", "ye", "ing", "ed", "er", "ion", "al"]
    words = ["".join(rng.choice(syl) for _ in range(rng.choice([1, 2, 2, 3]))) for _ in range(400)]
    return [w for w in words if "x" not in w and "z" not in w]


def fit(data, n, tail=b"\n"):
    """Exactly n bytes of valid UTF-8 from data (cut at a character edge, padded with spaces), ending in `tail`."""
    data = data[:n - len(tail)]
    while data and (data[-1] & 0xC0) == 0x80:
        data = data[:-1]
    if data and data[-1] >= 0xC0:
        data = data[:-1]
    else:
        # an incomplete lead sequence at the end: decode check
        try:
            data.decode("utf-8")
        except UnicodeDecodeError as e:
            data = data[:e.start]
    return data + b" " * (n - len(data) - len(tail)) + tail


def build_text(n, mixed=False):
    rng = random.Random(20260101)
    words = vocabulary(rng)
    specials = ["Sherlock Holmes", "Watson", "Moriarty", "Irene Adler", "http://example.org/a/b.html", "x12", "2024", "Holmes"]
    extra = ["café", "naïve", "über", "Δελτα", "журнал", "世界", "été"] if mixed else []
    out = []
    size = 0
    line = 0
    target = min(n, CHUNK)
    while size < target:
        r = rng.random()
        w = rng.choice(specials) if r < 0.03 else (rng.choice(extra) if extra and r < 0.12 else rng.choice(words))
        if r > 0.99:
            w = str(rng.randint(0, 99999))
        out.append(w)
        size += len(w.encode("utf-8")) + 1
        line += len(w) + 1
        if line > 70:
            out.append("\n")
            line = 0
    data = " ".join(out).replace(" \n ", "\n").encode("utf-8")
    return fit(data, target)


def build_dna(n):
    rng = random.Random(7)
    raw = rng.randbytes(min(n, CHUNK))
    table = bytes.maketrans(bytes(range(256)), bytes(b"acgt"[i & 3] for i in range(256)))
    return fit(raw.translate(table), min(n, CHUNK))


def build_bits(n):
    rng = random.Random(9)
    raw = rng.randbytes(min(n, CHUNK))
    table = bytes.maketrans(bytes(range(256)), bytes(b"01"[i & 1] for i in range(256)))
    return fit(raw.translate(table), min(n, CHUNK))


def build_cjk(n):
    rng = random.Random(11)
    pool = ["世", "界", "你", "好", "漢", "字", "\U0001f600", "é", "a", "b", " ", "あ", "カ"]
    s = "".join(rng.choice(pool) for _ in range(min(n, CHUNK) // 2 + 8))
    return fit(s.encode("utf-8"), min(n, CHUNK))


def hay_bytes(kind, n):
    """The haystack of `kind` and size n (n above CHUNK: the chunk repeated, so every chunk is the same)."""
    m = min(n, CHUNK)
    if kind == "text":
        d = build_text(m)
    elif kind == "utext":
        d = build_text(m, mixed=True)
    elif kind == "dna":
        d = build_dna(m)
    elif kind == "bits":
        d = build_bits(m)
    elif kind == "cjk":
        d = build_cjk(m)
    elif kind == "ends":  # begins with "Sherlock", ends with "Holmes", no final line feed
        d = build_text(m)
        d = b"Sherlock Holmes " + d[16:-7] + b" Holmes"
    elif kind == "aaaa":
        d = b"a" * m
    elif kind == "aaab":  # no b at the end: nothing matches `a*a*a*a*b`
        d = b"a" * m
    elif kind == "xxxx":
        d = b"x" * m
    elif kind == "aab":  # the text of `(a+)+$`: a run of a, then a b
        d = b"a" * (m - 1) + b"b"
    else:
        raise ValueError(kind)
    assert len(d) == m, (kind, len(d), m)
    return d * (n // m) if n > m else d


# ---- expected counts ----

_cache = {}


def count_by_reference(pattern, data):
    """The number of matches by the reference tree translated to Python's `re` (same walk as std.regex: an empty match steps one character)."""
    key = (pattern, hash(data))
    if key in _cache:
        return _cache[key]
    import re
    tree = R.Matcher(pattern).tree
    rx = re.compile(R.python_regex(tree), re.ASCII)
    text = data.decode("utf-8")
    n = 0
    pos = 0
    while pos <= len(text):
        m = rx.search(text, pos)
        if m is None:
            break
        n += 1
        b, e = m.span()
        pos = e if e > b else e + 1
    _cache[key] = n
    return n


class Case:
    def __init__(self, name, pattern, kind, sizes, expect="re", local=True, op="count", group=""):
        self.name, self.pattern, self.kind, self.sizes, self.expect, self.local, self.op, self.group = name, pattern, kind, sizes, expect, local, op, group

    def expected(self, size):
        n = SIZES[size]
        if self.expect == "refused":
            return "refused"
        if callable(self.expect):
            return self.expect(n)
        if self.expect == "replace":  # every match grows by the two angle brackets
            data = hay_bytes(self.kind, n)
            return len(data) + 2 * count_by_reference(self.pattern, data)
        if self.expect == "split":  # pieces: matches that are not empty, plus one
            return count_by_reference(self.pattern, hay_bytes(self.kind, n)) + 1
        if self.expect != "re":
            return self.expect
        if n > CHUNK:
            assert self.local, "a 50m row must be local: " + self.name
            return count_by_reference(self.pattern, hay_bytes(self.kind, CHUNK)) * (n // CHUNK)
        return count_by_reference(self.pattern, hay_bytes(self.kind, n))


DNA = ["agggtaaa|tttaccct", "[cgt]gggtaaa|tttaccc[acg]", "a[act]ggtaaa|tttacc[agt]t", "ag[act]gtaaa|tttac[agt]ct", "agg[act]taaa|ttta[agt]cct",
       "aggg[acg]aaa|ttt[cgt]ccct", "agggt[cgt]aa|tt[acg]accct", "agggta[cgt]a|t[acg]taccct", "agggtaa[cgt]|[acg]ttaccct"]
K1, M1, M50 = "1k", "1m", "50m"
S2 = [K1, M1]
S3 = [K1, M1, M50]


def table():
    t = [
        Case("literal", "Sherlock", "text", S3, group="literal"),
        Case("literal-rare", "Moriarty", "text", S3, group="literal"),
        Case("literal-nomatch", "Zxqvjk", "text", S3, expect=0, group="no match"),
        Case("literal-first-find", "Sherlock", "text", S2, expect=8, op="find", group="literal"),
        Case("literal-matches", "Sherlock", "text", S2, expect=1, op="matches", group="literal"),
        Case("alternation-of-literals", "Sherlock|Holmes|Watson|Irene Adler|Moriarty", "text", S3, group="alternation"),
        Case("prefix-literal-class", "Holmes [a-z]+", "text", S3, group="prefix literal"),
        Case("suffix-class", "[a-z]+ing", "text", S2, group="class"),
        Case("rebar-class-run", "[a-q][^u-z]{13}x", "text", S3, group="class"),
        Case("url", "https?://[a-z0-9./-]+", "text", S2, group="prefix literal"),
        Case("case-insensitive-by-classes", "[sS][hH][eE][rR][lL][oO][cC][kK]", "text", S2, group="case-insensitive"),
        Case("case-insensitive-flag", "(?i)sherlock", "text", S2, group="case-insensitive"),
        Case("case-insensitive-words", "(?i)the\\s+(?:cat|dog)", "text", S2, group="case-insensitive"),
        Case("word-ascii", "\\w+", "text", S3, group="unicode class"),
        Case("word-mixed", "\\w+", "utext", S2, group="unicode class"),
        Case("letters-latin-by-class", "[a-zA-ZÀ-ɏ]+", "utext", S2, group="unicode class"),
        Case("property-letter-flag", "\\p{L}+", "utext", S2, group="unicode class"),
        Case("unicode-word-flag", "(?u)\\w+", "utext", S2, group="unicode class"),
        Case("multiline-flag", "(?m)^[a-z]+", "text", S2, group="flags"),
        Case("named-group", "(?P<w>[a-z]+)ing", "text", S2, group="flags"),
        Case("anchored-start", "^Sherlock", "ends", S2, local=False, group="anchored"),
        Case("anchored-end", "Holmes$", "ends", S2, local=False, group="anchored"),
        Case("anchored-nomatch", "^Zxqvjk", "text", S3, expect=0, group="anchored"),
        Case("anchored-end-nomatch", "Zxqvjk$", "text", S2, expect=0, group="anchored"),
        Case("boundary-word", "\\bSherlock\\b", "text", S3, group="boundary"),
        Case("boundary-words-ascii", "\\b\\w+\\b", "text", S2, group="boundary"),
        Case("boundary-words-mixed", "\\b\\w+\\b", "utext", S2, group="boundary"),
        Case("boundary-five-letters", "\\b[a-z]{5}\\b", "text", S2, group="boundary"),
        Case("many-matches-words", "[a-z]+", "text", S2, group="many matches"),
        Case("many-matches-chars", "\\w", "text", S2, group="many matches"),
        Case("many-matches-every-byte", "a", "aaaa", S2, expect=lambda n: n, group="many matches"),
        Case("few-matches-digits", "\\d{5}", "text", S3, group="few matches"),
        Case("nomatch-digits", "\\d{12}", "text", S3, expect=0, group="no match"),
        Case("nomatch-class", "[A-Z]{8}", "text", S3, expect=0, group="no match"),
        Case("catastrophic-nested-plus", "(a+)+$", "aab", [K1, "100k", M1], expect=0, group="catastrophic"),
        Case("catastrophic-two-plus", "(x+x+)+y", "xxxx", [K1, "100k", M1], expect=0, group="catastrophic"),
        Case("catastrophic-stars", "a*a*a*a*b", "aaab", [K1, "100k", M1], expect=0, group="catastrophic"),
        Case("counted-1000", "a{1000}", "aaaa", S2, expect=lambda n: n // 1000, group="counted"),
        Case("counted-nested", "(?:ab?){300}c", "aaaa", [K1, M1], expect=0, group="counted"),
        Case("dfa-blowup", "[01]*1[01]{12}", "bits", S2, group="state blow-up"),
        Case("dfa-blowup-search", "1[01]{12}0", "bits", S2, group="state blow-up"),
        Case("utf8-literal", "世界", "cjk", S3, group="utf-8"),
        Case("utf8-class-run", "[世界]+", "cjk", S2, group="utf-8"),
        Case("utf8-dot", ".", "cjk", S2, group="utf-8"),
        Case("utf8-accent", "é+", "utext", S2, group="utf-8"),
    ]
    t += [
        Case("findall-words", "[a-z]+", "text", S2, op="all", group="memory of the results"),
        Case("findall-chars", "\\w", "text", S2, op="all", group="memory of the results"),
        Case("findall-dna", DNA[1], "dna", S2, op="all", group="memory of the results"),
        Case("finditer-words", "[a-z]+", "text", S2, op="iter", group="memory of the results"),
        Case("finditer-chars", "\\w", "text", S2, op="iter", group="memory of the results"),
        Case("replace-words", "[a-z]+", "text", S2, op="replace", expect="replace", group="memory of the results"),
        Case("split-lines", "\n", "text", S2, op="split", expect="split", group="memory of the results"),
    ]
    for i, p in enumerate(DNA):
        t.append(Case("dna-%d" % (i + 1), p, "dna", S3 if i == 0 else S2, group="regex-redux"))
    return t


SIZES["100k"] = 100000


def peak_and_time(driver, work, pat_path, hay_path, op, timeout):
    status, secs, mem, out, err = common.run_limited([driver, "bench", pat_path, hay_path, op], timeout)
    if status == "timeout":
        return {"status": "timeout", "secs": secs}
    text = out.decode("utf-8", "replace").strip()
    if status != 0 or not text:
        return {"status": "crash %s %s" % (status, err.decode("utf-8", "replace")[:120])}
    if text.startswith("err "):
        return {"status": "refused", "message": text[4:]}
    f = dict(x.split("=") for x in text.split()[1:])
    return {"status": "ok", "count": int(f["count"]), "match_ns": int(f["match_ns"]), "compile_ns": int(f["compile_ns"]), "peak": mem, "secs": secs}


def measure(driver, work, case, size, runs, timeout):
    n = SIZES[size]
    ppath = os.path.join(work, "p.txt")
    with open(ppath, "w", encoding="utf-8", newline="") as f:
        f.write(case.pattern)
    hpath = os.path.join(work, "h-%s-%s.txt" % (case.kind, size))
    if not os.path.exists(hpath):
        with open(hpath, "wb") as f:
            f.write(hay_bytes(case.kind, n))
    best = None
    for _ in range(runs):
        r = peak_and_time(driver, work, ppath, hpath, case.op, timeout)
        if r["status"] != "ok":
            return r, n
        if best is None or r["match_ns"] < best["match_ns"]:
            best = r
    return best, n


def judge(case, size, r):
    want = case.expected(size)
    if want == "refused":
        return ("unsupported", "refused as documented") if r["status"] == "refused" else ("WRONG", "accepted a pattern outside the documented syntax")
    if r["status"] == "timeout":
        return "TIMEOUT", "no answer in %.0f s" % r["secs"]
    if r["status"] != "ok":
        return "FAIL", r.get("message") or r["status"]
    if r["count"] != want:
        return "WRONG", "count %d, expected %d" % (r["count"], want)
    return "ok", ""


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--siq", default="")
    ap.add_argument("--driver", default="", help="an already built driver")
    ap.add_argument("--full", action="store_true", help="also the 50m rows")
    ap.add_argument("--runs", type=int, default=3)
    ap.add_argument("--only", default="")
    ap.add_argument("--sizes", default="", help="only these sizes, for example 1k or 1k,1m")
    ap.add_argument("--timeout", type=float, default=120)
    ap.add_argument("--tmp", default="")
    ap.add_argument("--compare", default="")
    ap.add_argument("--update-baseline", action="store_true")
    ap.add_argument("--threshold", type=float, default=0.15)
    ap.add_argument("--note", default="", help="kept in the baseline (for example the load of the machine)")
    ap.add_argument("--list", action="store_true")
    a = ap.parse_args()
    only = [x for x in a.only.split(",") if x]
    cases = [c for c in table() if not only or any(o in c.name or o in c.group for o in only)]
    if a.list:
        for c in cases:
            say(c.name, c.pattern, c.kind, c.sizes)
        return 0
    work = tempfile.mkdtemp(prefix="rxbench-", dir=a.tmp or None)
    results = {}
    failures = []
    try:
        driver = a.driver or common.build_driver(common.find_siq(a.siq), work)
        say("%-30s %5s %9s %9s %9s %8s  %s" % ("case", "size", "MB/s", "match ms", "comp ms", "peak MiB", "status"))
        order = {}
        for c in cases:
            for s in c.sizes:
                if s == M50 and not a.full:
                    continue
                if a.sizes and s not in a.sizes.split(","):
                    continue
                order.setdefault((c.kind, s), []).append(c)
        for (kind, s), group in order.items():
            for c in group:
                runs = 1 if s == M50 else a.runs
                r, n = measure(driver, work, c, s, runs, a.timeout)
                verdict, why = judge(c, s, r)
                key = "%s@%s" % (c.name, s)
                row = {"verdict": verdict}
                if r["status"] == "ok":
                    ms = r["match_ns"] / 1e6
                    row.update(mbps=round(n / 1e6 / max(r["match_ns"] / 1e9, 1e-9), 2), match_ms=round(ms, 3), compile_ms=round(r["compile_ns"] / 1e6, 3), peak_mib=round(r["peak"], 1))
                results[key] = row
                if verdict not in ("ok", "unsupported"):
                    failures.append((key, verdict, why))
                if "mbps" in row:
                    say("%-30s %5s %9.1f %9.2f %9.3f %8.1f  %s %s" % (c.name, s, row["mbps"], row["match_ms"], row["compile_ms"], row["peak_mib"], verdict, why))
                else:
                    say("%-30s %5s %9s %9s %9s %8s  %s %s" % (c.name, s, "-", "-", "-", "-", verdict, why))
            hp = os.path.join(work, "h-%s-%s.txt" % (kind, s))
            if os.path.exists(hp):
                os.remove(hp)
        # the catastrophic rows must stay linear: 10x the text must not cost much more than 10x the time (quadratic would be 100x)
        for name in ("catastrophic-nested-plus", "catastrophic-two-plus", "catastrophic-stars"):
            lo, hi = results.get(name + "@100k"), results.get(name + "@1m")
            if lo and hi and "match_ms" in lo and "match_ms" in hi and lo["match_ms"] >= 5:
                ratio = hi["match_ms"] / lo["match_ms"]
                say("%-30s 10x text costs %.1fx time%s" % (name, ratio, "" if ratio < 25 else "  SUPERLINEAR"))
                if ratio >= 25:
                    failures.append((name, "SUPERLINEAR", "10x the text cost %.1fx the time" % ratio))
        if a.compare:
            base = json.load(open(a.compare, encoding="utf-8"))["rows"]
            say("")
            say("compared with %s" % a.compare)
            for key, row in results.items():
                b = base.get(key)
                if not b or "mbps" not in b or "mbps" not in row:
                    continue
                dm = (row["peak_mib"] - b["peak_mib"])
                slow = row["mbps"] < b["mbps"] * (1 - a.threshold) and b["match_ms"] >= 20
                if slow:
                    name, s = key.split("@")
                    c = next(x for x in cases if x.name == name)
                    r2, n = measure(driver, work, c, s, max(a.runs, 3), a.timeout)
                    if r2["status"] == "ok":
                        row["mbps"] = max(row["mbps"], round(n / 1e6 / (r2["match_ns"] / 1e9), 2))
                    slow = row["mbps"] < b["mbps"] * (1 - a.threshold)
                    hp = os.path.join(work, "h-%s-%s.txt" % (c.kind, s))
                    if os.path.exists(hp):
                        os.remove(hp)
                if slow:
                    failures.append((key, "REGRESSION", "%.1f MB/s against %.1f in the baseline (%.0f%%)" % (row["mbps"], b["mbps"], 100.0 * (row["mbps"] / b["mbps"] - 1))))
                flag = " SLOWER" if slow else ""
                if slow or abs(dm) >= 1.0 and abs(dm) >= 0.05 * b["peak_mib"]:
                    say("  %-34s speed %7.1f -> %7.1f MB/s (%+.0f%%)   peak %6.1f -> %6.1f MiB (%+.1f)%s" % (
                        key, b["mbps"], row["mbps"], 100.0 * (row["mbps"] / b["mbps"] - 1), b["peak_mib"], row["peak_mib"], dm, flag))
    finally:
        shutil.rmtree(work, ignore_errors=True)
    if a.update_baseline:
        meta = {"platform": platform.platform(), "python": platform.python_version(), "date": time.strftime("%Y-%m-%d"), "full": a.full, "runs": a.runs, "cpus": os.cpu_count(), "note": a.note}
        json.dump({"meta": meta, "rows": results}, open(os.path.join(HERE, "baseline.json"), "w", encoding="utf-8"), indent=1, sort_keys=True)
        say("wrote baseline.json (%d rows)" % len(results))
    for key, verdict, why in failures:
        say("%s: %s: %s" % (verdict, key, why))
    say("%d rows, %d failures" % (len(results), len(failures)))
    return 1 if failures else 0


if __name__ == "__main__":
    sys.exit(main())
