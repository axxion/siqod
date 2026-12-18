"""Cross-check of `std.regex` against the reference matcher of `refmatch.py` on random patterns and texts, and on the known tricky cases.

    python fuzz.py --driver PATH [--cases 100000] [--seed 1] [--batch 3000] [--no-shrink] [--json out.json]

The driver (`bench/regex/driver.sq`, built once) answers a batch of cases per process. Every case is judged on whether the pattern compiles,
and on every match: both byte offsets and the text of every group. The reference is itself checked against Python's `re` (a second opinion;
`--self-check`, on by default) wherever Python's loops over empty text and the documented rule of this engine agree.
Disagreements are findings: they are cut down to a minimal pair and printed; the ones listed in `known_findings.json` are expected (the
exit status is 0), any other disagreement makes the exit status 1. `SIQOD_REGEX_FUZZ=N` is read as the default of `--cases` by the tests.
"""
import argparse
import json
import os
import random
import shutil
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import common
import refmatch as R
from common import say

HERE = os.path.dirname(os.path.abspath(__file__))

# name, pattern, text, the matches the documented semantics give by hand: (byte start, byte end, [groups]); None = the pattern is refused
TRICKY = [
    ("empty matches advance one character", "a*", "baaac", [(0, 0, []), (1, 4, []), (4, 4, []), (5, 5, [])]),
    ("empty pattern steps over a whole multi-byte character", "", "é", [(0, 0, []), (2, 2, [])]),
    ("empty text", "a*", "", [(0, 0, [])]),
    ("leftmost-first, not longest (a|ab)", "a|ab", "ab", [(0, 1, [])]),
    ("leftmost-first, the longer one listed first", "ab|a", "ab", [(0, 2, [])]),
    ("leftmost beats an earlier alternative", "b|abc", "abc", [(0, 3, [])]),
    ("alternation order foo|foobar", "foo|foobar", "foobar", [(0, 3, [])]),
    ("perl's classic: (a|ab)(c|bcd)(d*)", "(a|ab)(c|bcd)(d*)", "abcd", [(0, 4, ["a", "bcd", ""])]),
    ("greedy", "<.+>", "<a><b>", [(0, 6, [])]),
    ("lazy", "<.+?>", "<a><b>", [(0, 3, []), (3, 6, [])]),
    ("lazy question", "a??b", "ab", [(0, 2, [])]),
    ("lazy star then anchor", "a*?$", "aaa", [(0, 3, []), (3, 3, [])]),
    ("lazy counted", "a{2,3}?", "aaaaa", [(0, 2, []), (2, 4, [])]),
    ("greedy counted", "a{2,3}", "aaaaaaa", [(0, 3, []), (3, 6, [])]),
    ("counted with an open maximum", "a{2,}", "aaaa b", [(0, 4, [])]),
    ("at most m", "a{,2}", "aaa", [(0, 2, []), (2, 3, []), (3, 3, [])]),
    ("a brace that is not a count is a literal", "a{x}", "a{x}", [(0, 4, [])]),
    ("a lone open brace is a literal", "x{", "x{", [(0, 2, [])]),
    ("nested groups", "((a)(b))c", "abc", [(0, 3, ["ab", "a", "b"])]),
    ("deeper nesting numbers by the opening paren", "(a(b(c)))", "abc", [(0, 3, ["abc", "bc", "c"])]),
    ("a group that took no part is empty", "(a)|(b)", "b", [(0, 1, ["", "b"])]),
    ("the last iteration is the group", "(a|b)*", "ab", [(0, 2, ["b"]), (2, 2, [""])]),
    ("a non-capturing group is not numbered", "(?:a)(b)", "ab", [(0, 2, ["b"])]),
    ("nullable body ends the loop", "(?:|a)+", "aa", [(0, 0, []), (1, 1, []), (2, 2, [])]),
    ("nullable body, other order", "(?:a|)+", "aa", [(0, 2, []), (2, 2, [])]),
    ("anchors are the text, not the line (^)", "^b", "a\nb", []),
    ("anchors are the text, not the line ($)", "a$", "a\nb", []),
    ("$ at the end of the text", "a$", "b\na", [(2, 3, [])]),
    ("^ only at 0, also for the later matches", "^a", "aaa", [(0, 1, [])]),
    ("a lazy empty match at the end", "$", "ab", [(2, 2, [])]),
    ("dot does not match a line feed", ".", "a\nb", [(0, 1, []), (2, 3, [])]),
    ("dot matches a carriage return", ".", "\r", [(0, 1, [])]),
    ("dot is one character, not one byte", "^.$", "é", [(0, 2, [])]),
    ("a class with a multi-byte range", "[à-ÿ]+", "aéèb", [(1, 5, [])]),
    ("no case folding", "é", "É", []),
    ("no folding of the Kelvin sign", "k", "K", []),
    ("\\w is ASCII: a word ends at an accented letter", "\\w+", "caféa", [(0, 3, []), (5, 6, [])]),
    ("\\b between ASCII and accented", "\\b\\w", "éa", [(2, 3, [])]),
    ("\\B on the empty text", "\\B", "", [(0, 0, [])]),
    ("\\b on the empty text", "\\b", "", []),
    ("\\b at the ends of a word", "\\bab\\b", "ab cab ab", [(0, 2, []), (7, 9, [])]),
    ("\\s is the six ASCII spaces", "\\s+", "a \t\n\r\x0b\x0cb", [(1, 7, [])]),
    ("\\d does not match other digits", "\\d", "٣", []),
    ("closing bracket first in a class is a literal", "[]a]+", "a]b", [(0, 2, [])]),
    ("a dash last in a class is a literal", "[a-]+", "a-b", [(0, 2, [])]),
    ("a negated class matches a line feed", "[^a]", "\n", [(0, 1, [])]),
    ("escaped metacharacters", "\\.\\*\\(", ".*(", [(0, 3, [])]),
    ("hex escape", "\\x41+", "AAa", [(0, 2, [])]),
    ("(a*)* on text without a", "(a*)*", "b", [(0, 0, [""]), (1, 1, [""])]),
    ("(a*)+ on text without a", "(a*)+", "b", [(0, 0, [""]), (1, 1, [""])]),
    ("the empty alternative", "a|", "b", [(0, 0, []), (1, 1, [])]),
    ("an empty group", "()", "a", [(0, 0, [""]), (1, 1, [""])]),
    ("repeated group keeps the last text", "(\\w)+", "abc", [(0, 3, ["c"])]),
    ("a group inside a counted loop", "(a|b){2}", "abab", [(0, 2, ["b"]), (2, 4, ["b"])]),
    ("F-001 a counted loop over a body that can be empty: the last iteration is empty, so is the group", "(|.){,2}$", "b", [(0, 1, [""]), (1, 1, [""])]),
    ("F-002 a count with too many digits is refused like a count over 1000", "a{99999999999}", "a", None),
    ("F-002 seven digits", "a{1000000}", "a", None),
    ("a brace that is no count is a literal", "a{x}", "a{x}", [(0, 4, [])]),
    ("a refused pattern: unclosed group", "(a", "a", None),
    ("a refused pattern: unmatched close", "a)", "a", None),
    ("a refused pattern: nothing to repeat", "*a", "a", None),
    ("a refused pattern: range out of order", "[z-a]", "a", None),
    ("a refused pattern: count out of order", "a{3,2}", "a", None),
    ("a refused pattern: unknown escape", "\\q", "q", None),
    ("a refused pattern: \\W inside a class", "[\\W]", "a", None),
    ("not supported: look-ahead", "a(?=b)", "ab", None),
    ("not supported: look-behind", "(?<=a)b", "ab", None),
    ("not supported: back-reference", "(a)\\1", "aa", None),
    ("a flag: case-insensitive ASCII", "(?i)abc", "xABcabC", [(1, 4, []), (4, 7, [])]),
    ("a flag: case-insensitive non-ASCII", "(?i)\u00e9", "\u00c9 \u00e9", [(0, 2, []), (3, 5, [])]),
    ("a flag: case-insensitive range", "(?i)[a-c]+", "xAbCd", [(1, 4, [])]),
    ("a flag: case-insensitive negated class", "(?i)[^a]", "aAb", [(2, 3, [])]),
    ("a flag: (?-i) ends it", "(?i)a(?-i)b", "AB Ab", [(3, 5, [])]),
    ("a flag: scoped group", "(?i:a)b", "Ab AB", [(0, 2, [])]),
    ("a flag: ends with its group", "(a(?i)b)c", "aBc aBC", [(0, 3, ["aB"])]),
    ("a flag: the Kelvin sign is a k", "(?i)k", "\u212a", [(0, 3, [])]),
    ("a flag: (?m) lines", "(?m)^b$", "a\nb\nc", [(2, 3, [])]),
    ("a flag: (?m) $ before a line feed and at the end", "(?m)a$", "a\na", [(0, 1, []), (2, 3, [])]),
    ("a flag: (?m) ^ after the last line feed", "(?m)^", "a\n", [(0, 0, []), (2, 2, [])]),
    ("^ is the start of the text without (?m)", "^b", "a\nb", []),
    ("a flag: (?s) the dot takes a line feed", "(?s)a.b", "a\nb", [(0, 3, [])]),
    ("the dot does not take a line feed", "a.b", "a\nb", []),
    ("\\A and \\z", "\\Aa|b\\z", "ab", [(0, 1, []), (1, 2, [])]),
    ("\\A is not a line start", "(?m)\\Ab", "a\nb", []),
    ("\\z is the end of the text", "(?m)a\\z", "a\na", [(2, 3, [])]),
    ("named groups are numbered", "(?P<n>a)(?<m>b)", "ab", [(0, 2, ["a", "b"])]),
    ("a name used twice is refused", "(?P<n>a)(?P<n>b)", "ab", None),
    ("a name does not begin with a digit", "(?P<1>a)", "a", None),
    ("an unknown flag is refused", "(?x)a", "a", None),
    ("an empty flag group is refused", "(?)a", "a", None),
    ("\\p{L}", "\\p{L}+", "ab1\u00e9", [(0, 2, []), (3, 5, [])]),
    ("\\p{Lu}", "\\p{Lu}", "aBc", [(1, 2, [])]),
    ("\\P{L}", "\\P{L}+", "ab12c", [(2, 4, [])]),
    ("\\pL, the short form", "\\pL", "1a", [(1, 2, [])]),
    ("\\p in a class", "[\\p{Nd}x]+", "a1x2b", [(1, 4, [])]),
    ("an unknown property is refused", "\\p{Nope}", "a", None),
    ("(?u) \\w", "(?u)\\w+", "caf\u00e9 x", [(0, 5, []), (6, 7, [])]),
    ("(?u) \\d", "(?u)\\d", "a\u0663", [(1, 3, [])]),
    ("(?u) \\s", "(?u)\\s", "a\u00a0b", [(1, 3, [])]),
    ("(?u) \\b", "(?u)\\b\u00e9", "a\u00e9 \u00e9", [(4, 6, [])]),
    ("\\b is ASCII without (?u)", "\\b\u00e9", "a\u00e9", [(1, 3, [])]),
    ("(?-u) goes back to ASCII", "(?u)(?-u)\\w", "\u00e9", []),
    ("F-003 a possessive quantifier is refused", "a*+", "aa", None),
    ("F-003 a stacked quantifier is refused", "a**", "aa", None),
    ("F-003 a count after a count is refused", "a{2}{2}", "aaaa", None),
    ("F-003 a lazy mark is not a stacked quantifier", "a*?", "aa", [(0, 0, []), (1, 1, []), (2, 2, [])]),
    ("F-003 a lazy mark twice is refused", "a*??", "aa", None),
    ("F-005 a POSIX class", "[[:alpha:]]+", "ab1", [(0, 2, [])]),
    ("F-005 a POSIX class beside a range", "[[:digit:]a-c]+", "a1d", [(0, 2, [])]),
    ("F-005 an unknown POSIX class is refused", "[[:nope:]]", "a", None),
    ("F-005 a half-written POSIX class is a plain class", "[[:a]", "a", [(0, 1, [])]),
]

# Patterns that are not refused for being unsupported but for a documented limit: they are checked by limits.py.


def judge(pattern, text, line):
    """None when the driver's line agrees with the reference, else (kind, detail). Returns 'skip' for a case the reference gave up on."""
    try:
        m = R.Matcher(pattern)
    except R.PatternError:
        return None if line == "E" else ("compile", "the reference refuses the pattern, std.regex takes it")
    except R.SkipScript:
        return "skip"
    try:
        want = R.find_all(m, text)
    except R.TooHard:
        return "skip"
    if line == "E":
        return ("compile", "the reference takes the pattern, std.regex refuses it")
    got = common.parse_line(line, m.ngroups)
    if got == want:
        return None
    nullable = R.has_nullable_loop(m.tree)
    spans = [(a, b) for a, b, _ in got] != [(a, b) for a, b, _ in want]
    kind = ("span" if spans else "group") + ("-nullable-loop" if nullable else "")
    if nullable and m.steps <= 30000:
        # a loop over a body that can be empty has no single answer among engines: Python's `re` breaks a tie. Where it sides with std.regex the
        # difference is the reference's own and is counted apart; where it sides with the reference it is a finding.
        try:
            py = R.python_find_all(m.tree, m.ngroups, text)
        except R.Unsupported:
            py = None
        if py == got:
            return ("contested", "Python re agrees with std.regex: " + str(got[:3]))
    return (kind, "std.regex gives %s, the reference %s" % (got[:4], want[:4]))


def self_check(pattern, text):
    """Python's `re` as a second opinion on the reference; returns a message when they differ (a bug of the reference)."""
    try:
        m = R.Matcher(pattern)
        want = R.find_all(m, text)
    except (R.PatternError, R.TooHard, R.SkipScript):
        return None
    if m.steps > 30000 or R.has_nullable_loop(m.tree) or (text == "" and "\\B" in pattern):
        return None
    try:
        got = R.python_find_all(m.tree, m.ngroups, text)
    except R.Unsupported:
        return None
    return None if got == want else "the reference %s, Python re %s" % (want[:3], got[:3])


def variants(pattern, text):
    """Smaller cases than (pattern, text): one character less, a group unwrapped, an alternative dropped."""
    out = []
    for i in range(len(text)):
        out.append((pattern, text[:i] + text[i + 1:]))
    for i in range(len(pattern)):
        out.append((pattern[:i] + pattern[i + 1:], text))
        if pattern[i] == "(":
            depth = 0
            for j in range(i, len(pattern)):
                if pattern[j] == "(":
                    depth += 1
                elif pattern[j] == ")":
                    depth -= 1
                    if depth == 0:
                        inner = pattern[i + 1:j]
                        if inner.startswith("?:"):
                            inner = inner[2:]
                        out.append((pattern[:i] + inner + pattern[j + 1:], text))
                        out.append((pattern[:i] + pattern[j + 1:], text))
                        break
    for i in range(len(pattern)):
        if pattern[i] == "|":
            out.append((pattern[:i], text))
            out.append((pattern[i + 1:], text))
    seen = set()
    uniq = []
    for v in out:
        if v not in seen and v != (pattern, text):
            seen.add(v)
            uniq.append(v)
    return uniq


def shrink(driver, work, pattern, text, kind):
    for _ in range(30):
        cands = variants(pattern, text)
        if not cands:
            break
        cands = cands[:1500]
        try:
            lines = common.run_batch(driver, cands, work)
        except RuntimeError:
            break
        best = None
        for (p, h), line in zip(cands, lines):
            r = judge(p, h, line)
            if r and r != "skip" and r[0] == kind and (best is None or len(p) + len(h) < len(best[0]) + len(best[1])):
                best = (p, h)
        if best is None:
            break
        pattern, text = best
    return pattern, text


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--driver", required=True)
    ap.add_argument("--cases", type=int, default=int(os.environ.get("SIQOD_REGEX_FUZZ", "100000")))
    ap.add_argument("--seed", type=int, default=1)
    ap.add_argument("--batch", type=int, default=3000)
    ap.add_argument("--no-shrink", action="store_true")
    ap.add_argument("--no-self-check", action="store_true")
    ap.add_argument("--json", default="")
    ap.add_argument("--tmp", default="")
    ap.add_argument("--dfa", action="store_true", help="the driver makes every search use the lazy DFA, whatever the length of the text")
    a = ap.parse_args()
    if a.dfa:
        common.BATCH_EXTRA = ["dfa"]
    work = tempfile.mkdtemp(prefix="rxfuzz-", dir=a.tmp or None)
    known = json.load(open(os.path.join(HERE, "known_findings.json"), encoding="utf-8")) if os.path.exists(os.path.join(HERE, "known_findings.json")) else []
    known_keys = {(k["pattern"], k["text"]) for k in known}
    known_kinds = {k["kind"] for k in known if k.get("class")}
    problems = []
    try:
        # the tricky cases first: against the hand-written answer, and against the reference
        bad_ref = 0
        lines = common.run_batch(a.driver, [(p, h) for _, p, h, _ in TRICKY], work)
        for (name, p, h, want), line in zip(TRICKY, lines):
            try:
                ref = R.find_all(R.Matcher(p), h)
            except R.PatternError:
                ref = None
            except R.SkipScript:
                ref = want  # a script name: the reference has no table of scripts, the hand-written answer stands alone
            if ref != want:
                bad_ref += 1
                say("REFERENCE DISAGREES WITH THE HAND-WRITTEN ANSWER:", name, ascii(p), ascii(h), ref, want)
            try:
                ngroups = R.Matcher(p).ngroups if ref is not None else 1
            except R.SkipScript:
                ngroups = 1
            got = common.parse_line(line, ngroups)
            if got != want:
                problems.append({"kind": "tricky", "name": name, "pattern": p, "text": h, "got": got, "want": want})
        say("tricky cases: %d, disagreements with the engine: %d, with the reference: %d" % (len(TRICKY), len(problems), bad_ref))

        rng = random.Random(a.seed)
        done = 0
        skipped = 0
        checked = 0
        counts = {}
        raw = []
        seen = set()
        while done < a.cases:
            batch = []
            while len(batch) < min(a.batch, a.cases - done):
                p, h = R.gen_case(rng)
                if (p, h) in seen:
                    continue
                seen.add((p, h))
                batch.append((p, h))
            try:
                lines = common.run_batch(a.driver, batch, work)
            except RuntimeError as e:
                # a crash or a hang inside a batch: run the cases one at a time to name the culprit
                say("a batch failed (%s): looking for the case" % e)
                lines = []
                for c in batch:
                    try:
                        lines += common.run_batch(a.driver, [c], work, timeout=60)
                    except RuntimeError as e2:
                        lines.append("CRASH")
                        problems.append({"kind": "crash", "pattern": c[0], "text": c[1], "detail": str(e2)})
            for (p, h), line in zip(batch, lines):
                if line == "CRASH":
                    continue
                r = judge(p, h, line)
                if r == "skip":
                    skipped += 1
                    continue
                checked += 1
                if r:
                    counts[r[0]] = counts.get(r[0], 0) + 1
                    if r[0] != "contested":
                        raw.append((p, h, r))
                if not a.no_self_check:
                    msg = self_check(p, h)
                    if msg:
                        say("REFERENCE BUG (differs from Python re):", ascii(p), ascii(h), msg)
                        problems.append({"kind": "reference", "pattern": p, "text": h, "detail": msg})
            done += len(batch)
        say("random cases: %d run, %d judged, %d skipped (too hard for the reference), disagreements: %s (\"contested\": Python re sides with std.regex, not counted)" % (done, checked, skipped, counts or "none"))

        # minimal forms, one per kind and per shrunk pair
        shrunk = {}
        for p, h, r in raw:
            if len(shrunk) >= 40:
                break
            key = (p, h)
            if not a.no_shrink:
                key = shrink(a.driver, work, p, h, r[0])
            shrunk.setdefault(key, r[0])
        for (p, h), kind in sorted(shrunk.items(), key=lambda kv: (kv[1], len(kv[0][0]) + len(kv[0][1]))):
            try:
                m = R.Matcher(p)
                want = R.find_all(m, h)
                line = common.run_batch(a.driver, [(p, h)], work)[0]
                got = common.parse_line(line, m.ngroups)
            except Exception:
                want, got = "?", "?"
            problems.append({"kind": kind, "pattern": p, "text": h, "got": got, "want": want})
    finally:
        shutil.rmtree(work, ignore_errors=True)
    problems = [x for x in problems if x["kind"] != "contested"]
    new = [x for x in problems if (x["pattern"], x["text"]) not in known_keys and x["kind"] not in known_kinds]
    new_keys = {(n["pattern"], n["text"]) for n in new}
    for x in problems:
        tag = "NEW" if (x["pattern"], x["text"]) in new_keys else "known"
        say("[%s] %s pattern=%s text=%s got=%s want=%s" % (tag, x["kind"], ascii(x["pattern"]), ascii(x["text"]), x.get("got", x.get("detail")), x.get("want", "")))
    if a.json:
        json.dump(problems, open(a.json, "w", encoding="utf-8"), indent=1, ensure_ascii=True)
    say("findings: %d (%d not in known_findings.json)" % (len(problems), len(new)))
    return 1 if new else 0


if __name__ == "__main__":
    sys.exit(main())
