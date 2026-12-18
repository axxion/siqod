import sys

from eval import evaluate
from lexer import CalcError, lex
from parser import parse


def calc(line):
    return evaluate(parse(lex(line)))


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("error: cannot read " + sys.argv[1])
        return
    for line in text.split("\n"):
        line = line.strip()
        if line and not line.startswith("#"):
            try:
                print(calc(line))
            except CalcError as e:
                print("error: " + str(e))


main()
