import sys

from ledger import Ledger
from parse import parse_line


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("cannot read " + sys.argv[1])
        return
    book = Ledger()
    for n, raw in enumerate(text.split("\n"), 1):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        try:
            book.apply(parse_line(line))
        except ValueError as e:
            print("line %d: rejected: %s" % (n, e))
    for name in sorted(book.accounts):
        print(name, book.accounts[name])
    print("total", book.total())


main()
