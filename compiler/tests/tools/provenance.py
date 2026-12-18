#!/usr/bin/env python3
"""Provenance audit (item 9.178): read-only, offline.

Lists every tracked file of spec/, corpus/, examples/ and the recorded expectations
(files under compiler/tests that sit in an expect/expected/golden folder or end in
.out/.expected/.stdout) with its first and last commit and the class of its author,
and flags a file when it
  - carries a licence or copyright line ("licence"),
  - quotes an RFC or a standard beyond a short quotation ("quotation"),
  - holds data made by another program, the items 2 to 6 of NOTICE ("generated"),
  - or was added or changed by anyone but the maintainer ("author").

Authors are never printed by name: the maintainer identities are the author of the
first commit of the history plus any --maintainer value; every other identity is
counted as "other".

Usage: provenance.py [--list] [--maintainer ID]... [--json]
  default prints the summary; --list prints every file with its first/last commit.
Exit status 0 always (an audit, not a gate); the numbers are in the output.
"""
import re
import subprocess
import sys
from collections import defaultdict

ROOTS = ("spec/", "corpus/", "examples/")
EXPECT_DIRS = ("expect", "expected", "golden")
EXPECT_SUFFIXES = (".out", ".expected", ".stdout")

# Prefixes of NOTICE items 2 to 6 (data made by other programs or taken from other
# sources). Items 2: Unicode/CLDR derived tables and their expected outputs; 3: tzdata;
# 4: PngSuite; 5: standard test vectors; 6: generated data.
GENERATED_PREFIXES = (
    ("compiler/tests/unicode/", "NOTICE 2"),
    ("compiler/tests/i18n/", "NOTICE 2"),
    ("compiler/tests/tzif/zones/", "NOTICE 3"),
    ("compiler/tests/png/suite/", "NOTICE 4"),
    ("compiler/tests/sqlite/dbs/", "NOTICE 6"),
    ("compiler/tests/zstd/", "NOTICE 6"),
    ("compiler/tests/jpeg/data/", "NOTICE 6"),
    ("examples/fuzz/testdata/fuzz/jpeg/", "NOTICE 6"),
    ("compiler/tests/ogg/data/", "NOTICE 6"),
    ("compiler/tests/audio/golden/", "NOTICE 6"),
    ("compiler/tests/h2/certs/", "NOTICE 6"),
    ("compiler/tests/ws/certs/", "NOTICE 6"),
)
VECTOR_DIRS = (  # NOTICE 5: expectations of published-standard test vectors
    "compiler/tests/hash", "compiler/tests/mac", "compiler/tests/cipher", "compiler/tests/kex",
    "compiler/tests/sig", "compiler/tests/hpack", "compiler/tests/h2", "compiler/tests/ws",
    "compiler/tests/cbor", "compiler/tests/zstd",
)
BINARY_SUFFIXES = (".png", ".jpg", ".db", ".ogg", ".spv", ".pcm", ".pem", ".ttf", ".wav", ".bin", ".gif", ".zst")

LICENCE_RE = re.compile(
    r"(?i)(copyright\s*(\(c\)|©|\d{4})|\(c\)\s*\d{4}|©|spdx-license|licen[sc]ed under|all rights reserved"
    r"|permission is hereby granted|redistribution and use|without warranty)")
STANDARD_RE = re.compile(r"(?i)\b(RFC\s?\d{3,5}|FIPS\s?\d|NIST|ISO/IEC|IEEE\s?\d|ECMA-\d+|W3C|IETF)\b")
QUOTE_RE = re.compile(r"[\"“]([^\"”`\n]{200,})[\"”]")


def git(*args):
    return subprocess.run(("git",) + args, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", check=True).stdout


def is_expectation(path):
    if not path.startswith("compiler/tests/"):
        return False
    parts = path.split("/")
    return any(p in EXPECT_DIRS for p in parts[:-1]) or path.endswith(EXPECT_SUFFIXES)


def folder_of(path):
    for r in ROOTS:
        if path.startswith(r):
            return r.rstrip("/")
    return "expectations"


def history(paths):
    """path -> (first_commit, last_commit, set of author ids); one pass over the log."""
    out = git("log", "--no-renames", "--name-only", "--format=%x01%H|%ae", "--", *ROOTS, "compiler/tests")
    first, last, auth = {}, {}, defaultdict(set)
    cur = None
    for line in out.splitlines():  # newest commit first
        if line.startswith("\x01"):
            cur = line[1:].split("|")
        elif line and cur:
            if line in paths:
                last.setdefault(line, cur[0])
                first[line] = cur[0]
                auth[line].add(cur[1])
    return first, last, auth


def quotation_flag(text):
    if not STANDARD_RE.search(text):
        return None
    lines = text.splitlines()
    run = 0
    for ln in lines:  # three or more consecutive block-quote lines
        run = run + 1 if ln.lstrip().startswith(">") else 0
        if run >= 3:
            return "block quote of three or more lines in a file that cites a standard"
    if QUOTE_RE.search(text):
        return "quoted passage of 200 or more characters in a file that cites a standard"
    return None


def main():
    argv = sys.argv[1:]
    listing = "--list" in argv
    extra = {argv[i + 1] for i, a in enumerate(argv) if a == "--maintainer" and i + 1 < len(argv)}
    files = [f for f in git("ls-files").splitlines() if f.startswith(ROOTS) or is_expectation(f)]
    fileset = set(files)
    first, last, auth = history(fileset)
    root_author = git("log", "--reverse", "--format=%ae").splitlines()[0]
    maint = {root_author} | extra

    per_folder = defaultdict(int)
    flagged = defaultdict(list)
    rows = []
    for f in files:
        per_folder[folder_of(f)] += 1
        reasons = []
        for pre, tag in GENERATED_PREFIXES:
            if f.startswith(pre):
                reasons.append(("generated", tag))
        if any(f.startswith(d + "/") for d in VECTOR_DIRS) and is_expectation(f):
            reasons.append(("generated", "NOTICE 5 (standard test vectors)"))
        if f.endswith(BINARY_SUFFIXES) and not any(r[0] == "generated" for r in reasons):
            reasons.append(("generated", "binary data, generator not named in NOTICE"))
        if not f.endswith(BINARY_SUFFIXES):
            try:
                with open(f, encoding="utf-8", errors="replace") as fh:
                    text = fh.read()
            except OSError:
                text = ""
            m = LICENCE_RE.search(text)
            if m:
                reasons.append(("licence", "matches '%s'" % m.group(0).strip()))
            q = quotation_flag(text)
            if q:
                reasons.append(("quotation", q))
        if auth.get(f) and not auth[f] <= maint:
            reasons.append(("author", "touched by an identity other than the maintainer"))
        for r in reasons:
            flagged[r[0]].append((f, r[1]))
        rows.append((f, first.get(f, "-"), last.get(f, "-"), "maintainer" if auth.get(f, set()) <= maint else "other"))

    if listing:
        for f, a, b, who in rows:
            print("%s\t%s\t%s\t%s" % (f, a[:10], b[:10], who))
    print("files: %d" % len(files))
    for k in sorted(per_folder):
        print("  %-14s %d" % (k, per_folder[k]))
    print("maintainer identities: %d" % len(maint))
    print("files touched by other identities: %d" % len(flagged["author"]))
    for reason in ("licence", "quotation", "generated", "author"):
        items = flagged[reason]
        print("flag %s: %d files" % (reason, len({f for f, _ in items})))
        by = defaultdict(list)
        for f, why in items:
            by[why].append(f)
        for why in sorted(by):
            print("  [%s] %d" % (why, len(by[why])))
            if not reason == "generated" or len(by[why]) <= 3:
                for f in sorted(by[why])[:60]:
                    print("    " + f)
    return 0


if __name__ == "__main__":
    sys.exit(main())
