import sys
from datetime import date

import catalog
import fines
import loans


def report(items, events):
    ledger = loans.Ledger()
    for no, line in enumerate(events.split("\n"), 1):
        if line.strip():
            ledger.apply(items, no, line)
    print("-- errors --")
    for e in ledger.errors:
        print(e)
    print("-- on loan --")
    for x in sorted(ledger.on_loan.values(), key=lambda x: (-x.due, x.item)):
        print("%s %s %s due %s" % (x.item, items[x.item].title, x.member, date.fromordinal(x.due).isoformat()))
    print("-- fines --")
    for member, cents in sorted((m for m in ledger.fines.items() if m[1] > 0), key=lambda e: (-e[1], e[0])):
        print("%s %s" % (member, fines.money(cents)))
    print("-- totals --")
    print("checkouts %d" % ledger.checkouts)
    print("returns %d" % ledger.returns)
    print("late %d" % ledger.late)


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as c, open(sys.argv[2], encoding="utf-8") as e:
            report(catalog.parse(c.read()), e.read())
    except OSError:
        print("error: cannot read input")


main()
