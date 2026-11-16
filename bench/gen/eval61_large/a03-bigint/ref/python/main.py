import sys

from calc import evaluate


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("cannot read " + sys.argv[1])
        return
    for raw in text.split("\n"):
        line = raw.strip()
        if not line or line.startswith("#"):
            continue
        try:
            print(evaluate(line))
        except ValueError as e:
            print("error: %s" % e)


main()
