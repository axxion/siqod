import re
import sys
from collections import Counter

LINE = re.compile(
    r'(\S+) (\S+) (\S+) \[([0-9]{2}/[A-Za-z]{3}/[0-9]{4}:[0-9]{2}:[0-9]{2}:[0-9]{2}) [+-][0-9]{4}\] '
    r'"([A-Z]+) (\S+) HTTP/[0-9]\.[0-9]" ([0-9]{3}) ([0-9]+|-) ([0-9]+)'
)


def percentile(sorted_values, p):
    if not sorted_values:
        return 0
    n = len(sorted_values)
    return sorted_values[(p * n + 99) // 100 - 1]


def main():
    with open(sys.argv[1], encoding="utf-8", newline="") as f:
        lines = [l.rstrip("\r\n") for l in f.read().split("\n")]
    classes = Counter()
    paths = Counter()
    minutes = {}
    latencies = []
    bad = 0
    for line in lines:
        if line == "":
            continue
        m = LINE.fullmatch(line)
        if not m:
            bad += 1
            continue
        classes[m.group(7)[0]] += 1
        paths[m.group(6).split("?")[0]] += 1
        minute = m.group(4)[:17]
        minutes[minute] = minutes.get(minute, 0) + 1
        latencies.append(int(m.group(9)))
    n = len(latencies)
    errors = classes["4"] + classes["5"]
    rate = (errors * 20000 + n) // (2 * n) if n else 0
    latencies.sort()
    print("requests: %d" % n)
    print("malformed: %d" % bad)
    for c in "12345":
        print("%sxx: %d" % (c, classes[c]))
    print("error rate: %d.%02d%%" % (rate // 100, rate % 100))
    print("latency p50: %d" % percentile(latencies, 50))
    print("latency p95: %d" % percentile(latencies, 95))
    print("TOP PATHS")
    for path, count in sorted(paths.items(), key=lambda e: (-e[1], e[0]))[:5]:
        print("%s %d" % (path, count))
    print("PER MINUTE")
    for minute, count in minutes.items():
        print("%s %d" % (minute, count))


main()
