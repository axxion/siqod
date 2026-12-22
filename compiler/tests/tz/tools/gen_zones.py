#!/usr/bin/env python3
"""Writes zones into the table of `compiler/std/tz.sq` from the IANA database in its one-file form (`tzdata.zi`, the rearguard
data a Linux system installs, where no saving is negative): `python3 gen_zones.py TZDATA_ZI TZ_SQ NAME...` adds every NAME that
the table does not have (a link of the database becomes an `L` line, with the zone it names). A zone is written from 1970 on:
the lines of the database that are over before then are left out, and so are the rules that ended before 1950. A rule set with
the same rules as one of the table takes that set's name. The table is checked against `zoneinfo` by `golden_tz.py`."""
import sys

SINCE = 1970
MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
DAYS = ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"]


def one(names, text):
    found = [n for n in names if n.lower().startswith(text.lower())]
    assert len(found) == 1, (text, found)
    return found[0]


def day(text):
    if text.startswith("l"):
        return "last" + one(DAYS, text[4:] if text.startswith("last") else text[1:])
    for op in (">=", "<="):
        if op in text:
            d, n = text.split(op)
            return one(DAYS, d) + op + n
    return str(int(text))


def rule(name, w):
    first = int(w[2])
    to = "only" if "only".startswith(w[3]) else "max" if w[3].startswith("m") else w[3]
    return "R %s %d %s %s %s %s %s %s" % (name, first, to, one(MONTHS, w[5]), day(w[6]), w[7], w[8], w[9])


def last_year(w):
    if "only".startswith(w[3]):
        return int(w[2])
    return 9999 if w[3].startswith("m") else int(w[3])


def read(path):
    rules, zones, links, at = {}, {}, {}, None
    for line in open(path, encoding="utf8"):
        w = line.split()
        if not w or w[0].startswith("#"):
            continue
        if w[0] == "R":
            rules.setdefault(w[1], []).append(w)
            at = None
        elif w[0] == "Z":
            at = w[1]
            zones[at] = [w[2:]]
        elif w[0] == "L":
            links[w[2]] = w[1]
            at = None
        else:
            zones[at].append(w)
    return rules, zones, links


def until_year(era):
    return int(era[3]) if len(era) > 3 else 9999


def until(era):
    u = era[3:]
    if len(u) > 1:
        u[1] = one(MONTHS, u[1])
    if len(u) > 2:
        u[2] = day(u[2])
    return u


def main(database, table, names):
    rules, zones, links = read(database)
    src = open(table, "rb").read().decode("utf-8")
    newline = "\r\n" if "\r\n" in src else "\n"
    lines = src.split(newline)
    have = [i for i, l in enumerate(lines) if l[:3] in ('"R ', '"Z ', '"+ ', '"L ')]
    rows = [lines[i].strip().rstrip(",").strip('"') for i in have]
    old_zones = {r.split()[1] for r in rows if r.startswith("Z ")}
    old_links = {r.split()[2] for r in rows if r.startswith("L ")}
    sets = {}
    for r in rows:
        if r.startswith("R "):
            w = r.split()
            sets.setdefault(w[1], []).append(" ".join(w[2:]))
    new_rules, new_zones, new_links = [], [], []
    renamed = {}

    def set_name(s):
        if s not in renamed:
            name = "t" + s
            converted = [rule(name, w) for w in rules[s] if last_year(w) >= 1950]
            body = [r.split(" ", 2)[2] for r in converted]
            same = [n for n, b in sets.items() if sorted(b) == sorted(body)]
            if same:
                renamed[s] = same[0]
            else:
                assert name not in sets, name
                renamed[s] = name
                sets[name] = body
                new_rules.extend(converted)
        return renamed[s]

    for name in names:
        if name in old_zones or name in old_links:
            continue
        target = links.get(name, name)
        if target != name:
            new_links.append("L %s %s" % (target, name))
            old_links.add(name)
        if target in old_zones:
            continue
        old_zones.add(target)
        eras = [e for e in zones[target] if until_year(e) >= SINCE]
        for k, era in enumerate(eras):
            off, rset, fmt = era[0], era[1], era[2]
            if rset != "-" and not rset[0].isdigit() and rset[0] != "-":
                rset = set_name(rset)
            head = "Z %s %d" % (target, SINCE) if k == 0 else "+"
            new_zones.append(" ".join([head, off, rset, fmt] + until(era)))

    def quoted(r):
        return '"%s",' % r

    last = {k: max(i for i in have if lines[i].startswith('"%s ' % k) or (k == "Z" and lines[i].startswith('"+ '))) for k in "RZL"}
    for kind, added in (("L", new_links), ("Z", new_zones), ("R", new_rules)):
        if added and not lines[last[kind]].endswith(","):
            lines[last[kind]] += ","
        lines[last[kind] + 1 : last[kind] + 1] = [quoted(r) for r in added]
    out = newline.join(lines)
    open(table, "wb").write(out.encode("utf-8"))
    print("added %d rules, %d zone lines, %d links" % (len(new_rules), len(new_zones), len(new_links)))


if __name__ == "__main__":
    main(sys.argv[1], sys.argv[2], sys.argv[3:])
