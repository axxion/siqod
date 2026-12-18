import sys

import format as fmt
import rows


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("error: cannot read " + sys.argv[1])
        return
    rs, skipped = rows.parse(text)
    for line in fmt.report(rs, skipped):
        print(line)


main()
