import os, sys, random
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

HEADER = "date,region,product,qty,unit_price\n"


def report(rows, n=3):
    """Independent oracle: rows are lists of already-split fields."""
    import re
    from collections import defaultdict

    reg, mon, prod = defaultdict(int), defaultdict(int), defaultdict(int)
    ok = bad = 0
    for r in rows:
        valid = False
        if len(r) == 5:
            d, rg, p, q, u = r
            m = re.fullmatch(r"([0-9]+)(?:\.([0-9]{1,2}))?", u)
            valid = bool(
                m
                and re.fullmatch(r"[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])", d)
                and rg
                and p
                and re.fullmatch(r"[0-9]+", q)
                and int(q) > 0
            )
        if not valid:
            bad += 1
            continue
        cents = int(m.group(1)) * 100 + int((m.group(2) or "0").ljust(2, "0"))
        a = int(q) * cents
        reg[rg] += a
        mon[d[:7]] += a
        prod[p] += a
        ok += 1
    money = lambda c: "%d.%02d" % (c // 100, c % 100)
    out = ["REGION TOTALS"] + ["%-12s%12s" % (k, money(reg[k])) for k in sorted(reg)]
    out += ["MONTH TOTALS"] + ["%-12s%12s" % (k, money(mon[k])) for k in sorted(mon)]
    out += ["TOP PRODUCTS"]
    for i, (k, v) in enumerate(sorted(prod.items(), key=lambda e: (-e[1], e[0]))[:n], 1):
        out.append("%d. %-20s%12s" % (i, k, money(v)))
    out.append("rows: %d ok, %d skipped" % (ok, bad))
    return "\n".join(out)


def q(f):
    if any(c in f for c in ',"\n'):
        return '"' + f.replace('"', '""') + '"'
    return f


def csv_text(rows, eol="\n"):
    return HEADER.replace("\n", eol) + "".join(",".join(q(f) for f in r) + eol for r in rows)


def go(text, rows=None, n=None, expected=None):
    with Workdir() as w:
        p = w.file("sales.csv", text)
        args = [p] + ([str(n)] if n else [])
        out = run_ok(args)
    check_eq(out, expected if expected is not None else report(rows, n or 3))


@test("small hand-checked report")
def t1():
    text = csv_text(
        [
            ["2024-01-05", "east", "widget", "2", "10.50"],
            ["2024-01-20", "west", "gadget", "1", "99.99"],
            ["2024-02-01", "east", "widget", "3", "10.5"],
            ["2024-02-03", "east", "gizmo", "10", "3"],
        ]
    )
    exp = "\n".join(
        [
            "REGION TOTALS",
            "%-12s%12s" % ("east", "82.50"),
            "%-12s%12s" % ("west", "99.99"),
            "MONTH TOTALS",
            "%-12s%12s" % ("2024-01", "120.99"),
            "%-12s%12s" % ("2024-02", "61.50"),
            "TOP PRODUCTS",
            "%d. %-20s%12s" % (1, "gadget", "99.99"),
            "%d. %-20s%12s" % (2, "widget", "52.50"),
            "%d. %-20s%12s" % (3, "gizmo", "30.00"),
            "rows: 4 ok, 0 skipped",
        ]
    )
    go(text, expected=exp)


@test("quoted fields with commas and quotes")
def t2():
    rows = [
        ["2024-03-01", "north", 'Widget, "large"', "2", "5.25"],
        ["2024-03-02", "north", "plain", "1", "1.00"],
        ["2024-03-03", "south", 'say "hi"', "4", "0.5"],
    ]
    go(csv_text(rows), rows)


@test("invalid rows are skipped and counted")
def t3():
    rows = [
        ["2024-01-01", "a", "p", "1", "1.00"],
        ["2024-13-01", "a", "p", "1", "1.00"],
        ["2024-01-32", "a", "p", "1", "1.00"],
        ["2024-1-01", "a", "p", "1", "1.00"],
        ["2024-01-01", "", "p", "1", "1.00"],
        ["2024-01-01", "a", "", "1", "1.00"],
        ["2024-01-01", "a", "p", "0", "1.00"],
        ["2024-01-01", "a", "p", "-1", "1.00"],
        ["2024-01-01", "a", "p", "1.5", "1.00"],
        ["2024-01-01", "a", "p", "x", "1.00"],
        ["2024-01-01", "a", "p", "1", "1.005"],
        ["2024-01-01", "a", "p", "1", "1."],
        ["2024-01-01", "a", "p", "1", ".5"],
        ["2024-01-01", "a", "p", "1", "-2"],
        ["2024-01-01", "a", "p", "1"],
        ["2024-01-01", "a", "p", "1", "1", "extra"],
        ["2024-01-02", "a", "p", "3", "7"],
        ["2024-01-02", "a ", "p", "1", "0.01"],
    ]
    go(csv_text(rows), rows)


@test("CRLF line endings and blank lines")
def t4():
    rows = [["2024-05-01", "e", "x", "2", "2.50"], ["2024-05-02", "w", "y", "1", "9"]]
    text = csv_text(rows, "\r\n") + "\r\n\r\n"
    go(text, rows)
    go(csv_text(rows) + "\n\n", rows)


@test("no trailing newline, header only, empty file")
def t5():
    rows = [["2024-05-01", "e", "x", "2", "2.50"]]
    go(csv_text(rows).rstrip("\n"), rows)
    go(HEADER, [])
    go("", [])


@test("top N argument and ties")
def t6():
    rows = [["2024-06-%02d" % (i + 1), "r", "prod%d" % (i % 7), "1", "10"] for i in range(14)]
    rows += [["2024-06-20", "r", "zeta", "2", "10"], ["2024-06-21", "r", "alpha", "2", "10"]]
    go(csv_text(rows), rows, n=5)
    go(csv_text(rows), rows, n=1)
    go(csv_text(rows), rows, n=50)
    go(csv_text(rows), rows)


@test("long names are not cut, unicode names")
def t7():
    rows = [
        ["2024-07-01", "a-very-long-region-name", "a product with a very long name indeed", "3", "100.10"],
        ["2024-07-02", "café", "crème brûlée", "1", "6"],
    ]
    go(csv_text(rows), rows)


@test("large money values stay exact")
def t8():
    rows = [["2024-08-01", "r", "big", "999999", "99999.99"], ["2024-08-02", "r", "big", "1", "0.01"]]
    go(csv_text(rows), rows)


@test("generated file with 1500 rows")
def t9():
    rnd = random.Random(61)
    regions = ["north", "south", "east", "west", "central"]
    prods = ["bolt", "nut", "washer, steel", 'rod "A"', "pipe", "valve", "gasket", "cap", "tee", "elbow"]
    rows = []
    for _ in range(1500):
        r = [
            "2023-%02d-%02d" % (rnd.randint(1, 12), rnd.randint(1, 28)),
            rnd.choice(regions),
            rnd.choice(prods),
            str(rnd.randint(1, 40)),
            "%d.%02d" % (rnd.randint(0, 300), rnd.randint(0, 99)),
        ]
        k = rnd.random()
        if k < 0.03:
            r[3] = "zero"
        elif k < 0.05:
            r[0] = "2023-00-10"
        elif k < 0.07:
            r.pop()
        rows.append(r)
    go(csv_text(rows), rows, n=4)


main("e01-csv-sales")
