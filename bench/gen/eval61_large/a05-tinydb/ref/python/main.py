import sys

import query


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("cannot read " + sys.argv[1])
        return
    db = {}
    for n, raw in enumerate(text.split("\n"), 1):
        line = raw.strip()
        if not line or line.startswith("--"):
            continue
        try:
            for out in query.execute(db, query.parse(line)):
                print(out)
        except ValueError as e:
            print("line %d: error: %s" % (n, e))


main()
