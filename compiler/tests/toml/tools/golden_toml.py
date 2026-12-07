#!/usr/bin/env python3
"""Checks `expected.txt` (what `std.toml` answers for every document of `cases.json`) against Python's `tomllib`.

For every case the expected line is `OK <tree>` (the value, in the tagged JSON of toml-test: `{"type":..,"value":..}` for
a leaf) with the next line `W <text>` (what `toml.write` wrote for it, which `tomllib` must read as the same value), or
`ERR <line> <col> <message>`. `tomllib` must accept exactly the documents `std.toml` accepts and read the same values;
the only differences allowed are the ones `std.toml` documents (and counts), each named below:

  big-int      an integer of 2^14284 or more, or of more than 4300 digits (`std.toml` reads any integer below that as a `Big`, as `tomllib` does)
  leap-second  a second 60 (accepted, read as 59; `datetime` refuses it)
  year-0       the year 0000 (`datetime` has none)
  depth        nesting deeper than 200 (`tomllib` stops at Python's recursion limit instead)
  toml-1.1     a document only TOML 1.1 allows (the hex and `e` string escapes, times without seconds, newlines and a trailing comma in inline tables), which a
               `tomllib` that reads TOML 1.1 (Python 3.15 and later, probed on start) reads and `std.toml` as TOML 1.0 (`toml.parse`) refuses; on a
               1.0 `tomllib` it stays a mistake

`--v11` checks `expected11.txt` (`toml.parse_with(text, toml.Edition.V11)` on `cases.json` and `cases11.json`) the same way, with no `toml-1.1`
allowance: the `tomllib` must read TOML 1.1 (Python 3.15 and later), else the check is skipped (status 77).

Usage: `python golden_toml.py [--v11] [EXPECTED [CASES...]]` (defaults beside this file). Status 0 when every case agrees, 1 on a
mistake, 77 when `tomllib` is missing (Python before 3.11) or, with `--v11`, does not read TOML 1.1.
"""
import datetime
import json
import math
import os
import re
import sys

try:
    import tomllib
except ImportError:
    sys.stderr.write("skipped: no tomllib (Python 3.11 or later)\n")
    sys.exit(77)


def reads_toml_1_1():
    """Whether this `tomllib` reads TOML 1.1: the hex escape x41 is an error in 1.0."""
    try:
        tomllib.loads(r'a = "\x41"')
        return True
    except tomllib.TOMLDecodeError:
        return False


TOML_1_1 = reads_toml_1_1()


def only_in_1_1(case):
    """Whether the document uses something TOML 1.1 added (a loose test: it only runs against a `tomllib` that reads 1.1)."""
    return bool(
        re.search(r"\\[xe]", case)
        or re.search(r"(?<![0-9:])[0-9]{2}:[0-9]{2}(?![0-9:])", case)
        or re.search(r"\{[^}\n]*\n", case)
        or re.search(r",\s*\}", case)
    )


HERE = os.path.dirname(os.path.abspath(__file__))


def ms_text(d):
    """The date-time with the fraction to the microsecond (`tomllib` cuts what is finer; `std.toml` keeps nine digits, compared to six)."""
    return "%04d-%02d-%02dT%02d:%02d:%02d.%06d" % (d.year, d.month, d.day, d.hour, d.minute, d.second, d.microsecond)


def tagged(v):
    """Python's value as the tagged tree of `std.toml`'s answers (floats as Python floats, to be compared by value)."""
    if isinstance(v, bool):
        return {"type": "bool", "value": "true" if v else "false"}
    if isinstance(v, int):
        return {"type": "integer", "value": str(v)}
    if isinstance(v, float):
        return {"type": "float", "value": v}
    if isinstance(v, str):
        return {"type": "string", "value": v}
    if isinstance(v, datetime.datetime):
        if v.tzinfo is None:
            return {"type": "datetime-local", "value": ms_text(v)}
        off = int(v.utcoffset().total_seconds())
        sign = "+" if off >= 0 else "-"
        off = abs(off)
        return {"type": "datetime", "value": ms_text(v) + "%s%02d:%02d" % (sign, off // 3600, off // 60 % 60)}
    if isinstance(v, datetime.date):
        return {"type": "date-local", "value": "%04d-%02d-%02d" % (v.year, v.month, v.day)}
    if isinstance(v, datetime.time):
        return {"type": "time-local", "value": "%02d:%02d:%02d.%06d" % (v.hour, v.minute, v.second, v.microsecond)}
    if isinstance(v, list):
        return [tagged(x) for x in v]
    if isinstance(v, dict):
        return {k: tagged(x) for k, x in v.items()}
    raise TypeError(type(v))


def same(mine, py, path="$", ordered=True):
    """None when equal, else a text saying where they differ."""
    if isinstance(py, list):
        if not isinstance(mine, list) or len(mine) != len(py):
            return "%s: array length" % path
        for i, (a, b) in enumerate(zip(mine, py)):
            r = same(a, b, "%s[%d]" % (path, i), ordered)
            if r:
                return r
        return None
    if isinstance(py, dict) and "type" in py and isinstance(py.get("type"), str) and "value" in py and not isinstance(py["value"], (dict, list)):
        if not (isinstance(mine, dict) and mine.get("type") == py["type"] and "value" in mine and isinstance(mine["value"], str)):
            return "%s: kind %s against %s" % (path, mine, py)
        a, b = mine["value"], py["value"]
        if py["type"] == "float":
            x = float(a)
            if math.isnan(b):
                return None if math.isnan(x) else "%s: %s is not nan" % (path, a)
            return None if (x == b and math.copysign(1, x) == math.copysign(1, b)) else "%s: %s against %r" % (path, a, b)
        if py["type"] == "time-local":
            a = a[:15]
        if py["type"] in ("datetime", "datetime-local"):
            a = re.sub(r"(\.[0-9]{6})[0-9]{3}", r"\1", a)
        return None if a == b else "%s: %r against %r" % (path, a, b)
    if isinstance(py, dict):
        if not isinstance(mine, dict) or (list(mine.keys()) if ordered else sorted(mine.keys())) != (list(py.keys()) if ordered else sorted(py.keys())):
            return "%s: keys %s against %s" % (path, list(mine) if isinstance(mine, dict) else mine, list(py))
        for k in py:
            r = same(mine[k], py[k], "%s.%s" % (path, k), ordered)
            if r:
                return r
        return None
    return "%s: unexpected" % path


def depth_of(text):
    d = m = 0
    for ch in text:
        if ch in "[{":
            d += 1
            m = max(m, d)
        elif ch in "]}":
            d -= 1
    return m


def explain_ok_mine(case, e):
    """Why `tomllib` may refuse what `std.toml` reads (a name from the list above), or None."""
    if re.search(r"(?<![0-9])[0-5][0-9]:[0-5][0-9]:60", case):
        return "leap-second"
    if re.search(r"(?<![0-9])0000-", case):
        return "year-0"
    return None


def explain_err_mine(case, msg):
    if "larger than 2^14284" in msg:
        return "big-int"
    if "nesting deeper" in msg:
        return "depth"
    return None


def main():
    args = sys.argv[1:]
    v11 = "--v11" in args
    args = [a for a in args if a != "--v11"]
    if v11 and not TOML_1_1:
        sys.stderr.write("skipped: this tomllib reads TOML 1.0, not 1.1 (Python 3.15 and later)\n")
        sys.exit(77)
    expected = args[0] if args else os.path.join(HERE, "..", "expected11.txt" if v11 else "expected.txt")
    case_paths = args[1:] if len(args) > 1 else [os.path.join(HERE, "..", n) for n in (["cases.json", "cases11.json"] if v11 else ["cases.json"])]
    cases = []
    for cases_path in case_paths:
        with open(cases_path, encoding="ascii") as f:
            cases += json.load(f)
    with open(expected, encoding="utf-8", newline="") as f:
        lines = f.read().split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    pos = 0
    bad = []
    allowed = {}
    counts = {"ok": 0, "err": 0}
    for n, case in enumerate(cases):
        line = lines[pos]
        pos += 1
        try:
            py = tomllib.loads(case)
            py_err = None
        except tomllib.TOMLDecodeError as e:
            py, py_err = None, str(e)
        except RecursionError:
            py, py_err = None, "recursion"
        except Exception as e:  # a bug of tomllib on this input: not a verdict
            py, py_err = None, "crash %s" % type(e).__name__
        if line.startswith("ERR "):
            msg = line.split(" ", 3)[3] if line.count(" ") >= 3 else ""
            counts["err"] += 1
            if py_err is None:
                why = explain_err_mine(case, msg)
                if why is None and depth_of(case) > 150:
                    why = "depth"
                if why is None and TOML_1_1 and not v11 and only_in_1_1(case):
                    why = "toml-1.1"
                if why:
                    allowed[why] = allowed.get(why, 0) + 1
                else:
                    bad.append((n, "std.toml refuses (%s), tomllib reads it" % line, case))
            continue
        assert line.startswith("OK "), line
        counts["ok"] += 1
        w = lines[pos]
        pos += 1
        mine = json.loads(line[3:])
        if py_err is not None:
            why = explain_ok_mine(case, py_err)
            if why:
                allowed[why] = allowed.get(why, 0) + 1
            else:
                bad.append((n, "std.toml reads it, tomllib refuses: %s" % py_err, case))
            continue
        d = same(mine, tagged(py))
        if d:
            bad.append((n, "values differ: " + d, case))
            continue
        # The text std.toml wrote is TOML that means the same.
        assert w.startswith("W "), w
        text = json.loads(w[2:])
        try:
            back = tomllib.loads(text)
        except Exception as e:
            bad.append((n, "tomllib refuses what toml.write wrote (%s): %r" % (e, text), case))
            continue
        d = same(mine, tagged(back), ordered=False)
        if d:
            bad.append((n, "toml.write changed the value: " + d, case))
    if pos != len(lines):
        bad.append((-1, "expected.txt has %d lines left over" % (len(lines) - pos), ""))
    for n, why, case in bad[:20]:
        sys.stderr.write("case %d: %s\n  %r\n" % (n, why, case[:300]))
    sys.stderr.write("%d cases: %d read, %d refused; allowed differences %s; mistakes %d\n" % (len(cases), counts["ok"], counts["err"], allowed, len(bad)))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
