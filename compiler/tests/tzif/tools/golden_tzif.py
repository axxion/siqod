#!/usr/bin/env python3
"""Checks `expected.txt` (what `std.tz` answers from the TZif files of `zones/`) against Python's `zoneinfo` reading the same files.

Every `I` line (an instant, its offset, abbreviation and daylight saving flag) must be what `zoneinfo` says. The `T` lines (the
changes from 1900 to 2040) are checked by scanning that time a day at a time: a day on which `zoneinfo`'s answer changes must hold one
of the listed changes and a listed change must leave the answer different (two changes in a day that cancel are allowed).
Usage: `python golden_tzif.py [EXPECTED]`. Status 0 when all agree, 1 on a mistake, 77 without `zoneinfo`.
"""
import collections
import datetime
import os
import sys

try:
    import zoneinfo
except ImportError:
    sys.stderr.write("skipped: no zoneinfo\n")
    sys.exit(77)

HERE = os.path.dirname(os.path.abspath(__file__))
ZONES = os.path.join(HERE, "..", "zones")
EPOCH = datetime.datetime(1970, 1, 1, tzinfo=datetime.timezone.utc)


def main():
    expected = sys.argv[1] if len(sys.argv) > 1 else os.path.join(HERE, "..", "expected.txt")
    with open(expected, encoding="utf-8", newline="") as f:
        text = f.read()
    zones = collections.OrderedDict()
    cur = None
    for line in text.split("\n"):
        if not line:
            continue
        if line.startswith("Z "):
            cur = line.split(" ")[1]
            zones[cur] = {"I": [], "T": []}
        elif line[0] in "IT":
            zones[cur][line[0]].append(line.split(" ")[1:])
        else:
            sys.stderr.write("unexpected line: %s\n" % line)
            sys.exit(1)
    bad = 0
    ninst = nchg = 0
    for name, d in zones.items():
        with open(os.path.join(ZONES, *name.split("/")), "rb") as f:
            zi = zoneinfo.ZoneInfo.from_file(f, key=name)

        def st(t):
            dt = (EPOCH + datetime.timedelta(seconds=t)).astimezone(zi)
            return (int(dt.utcoffset().total_seconds()), dt.tzname(), dt.dst() != datetime.timedelta(0))

        for t, off, ab, dst in d["I"]:
            ninst += 1
            if st(int(t)) != (int(off), ab, dst == "true"):
                bad += 1
                sys.stderr.write("%s at %s: mine %s %s %s, zoneinfo %s\n" % (name, t, off, ab, dst, st(int(t))))
        mine = collections.defaultdict(list)
        for at, before, off, ab, dst in d["T"]:
            mine[(int(at) + 86399) // 86400].append(int(at))
        lo, hi = -2208988800 // 86400, 2208988800 // 86400
        prev = st(lo * 86400)
        py = set()
        for day in range(lo + 1, hi + 1):
            s = st(day * 86400)
            if s != prev:
                py.add(day)
            prev = s
        nchg += len(py)
        for day in py - set(mine):
            bad += 1
            sys.stderr.write("%s: zoneinfo changes on day %d, std.tz lists no change\n" % (name, day))
        for day in set(mine) - py:
            if day > lo and st((day - 1) * 86400) != st(day * 86400):
                bad += 1
                sys.stderr.write("%s: std.tz lists a change on day %d that zoneinfo does not see\n" % (name, day))
    sys.stderr.write("%d zones, %d instants, %d days of change; mistakes %d\n" % (len(zones), ninst, nchg, bad))
    sys.exit(1 if bad else 0)


if __name__ == "__main__":
    main()
