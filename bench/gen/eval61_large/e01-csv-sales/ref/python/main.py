import csv
import re
import sys
from collections import defaultdict

PRICE = re.compile(r"([0-9]+)(?:\.([0-9]{1,2}))?")
DATE = re.compile(r"[0-9]{4}-(0[1-9]|1[0-2])-(0[1-9]|[12][0-9]|3[01])")


def money(c):
    return "%d.%02d" % (c // 100, c % 100)


def main():
    with open(sys.argv[1], encoding="utf-8", newline="") as f:
        rows = list(csv.reader(f))
    top_n = int(sys.argv[2]) if len(sys.argv) > 2 else 3
    regions, months, products = defaultdict(int), defaultdict(int), defaultdict(int)
    ok = bad = 0
    for row in rows[1:]:
        if not row:
            continue
        m = PRICE.fullmatch(row[4]) if len(row) == 5 else None
        if (
            m is None
            or not DATE.fullmatch(row[0])
            or not row[1]
            or not row[2]
            or not re.fullmatch(r"[0-9]+", row[3])
            or int(row[3]) <= 0
        ):
            bad += 1
            continue
        cents = int(m.group(1)) * 100 + int((m.group(2) or "0").ljust(2, "0"))
        amount = int(row[3]) * cents
        regions[row[1]] += amount
        months[row[0][:7]] += amount
        products[row[2]] += amount
        ok += 1
    print("REGION TOTALS")
    for k in sorted(regions):
        print("%-12s%12s" % (k, money(regions[k])))
    print("MONTH TOTALS")
    for k in sorted(months):
        print("%-12s%12s" % (k, money(months[k])))
    print("TOP PRODUCTS")
    ranked = sorted(products.items(), key=lambda e: (-e[1], e[0]))[:top_n]
    for i, (k, v) in enumerate(ranked, 1):
        print("%d. %-20s%12s" % (i, k, money(v)))
    print("rows: %d ok, %d skipped" % (ok, bad))


main()
