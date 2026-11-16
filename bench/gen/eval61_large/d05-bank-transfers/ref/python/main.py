import sys
import threading
from collections import defaultdict
from concurrent.futures import ThreadPoolExecutor


def main():
    opening = {}
    with open(sys.argv[1]) as f:
        for line in f:
            p = line.split()
            if len(p) == 2:
                opening[p[0]] = int(p[1])
    workers = max(1, int(sys.argv[3]))
    bad = []
    groups = defaultdict(list)
    with open(sys.argv[2]) as f:
        for n, line in enumerate(f, 1):
            p = line.split()
            if not p:
                continue
            try:
                amount = int(p[2]) if len(p) == 3 else None
            except ValueError:
                amount = None
            if amount is None or amount <= 0:
                bad.append((n, "invalid line"))
            elif p[0] == p[1]:
                bad.append((n, "same account"))
            elif p[0] not in opening:
                bad.append((n, "unknown account " + p[0]))
            else:
                groups[p[0]].append((n, p[1], amount))
    lock = threading.Lock()
    credits = defaultdict(int)

    def process(item):
        source, group = item
        spent = 0
        accepted = 0
        rejected = []
        for n, to, amount in group:
            if to not in opening:
                rejected.append((n, "unknown account " + to))
            elif opening[source] - spent < amount:
                rejected.append((n, "insufficient funds"))
            else:
                spent += amount
                accepted += 1
                with lock:
                    credits[to] += amount
        return source, spent, accepted, rejected

    with ThreadPoolExecutor(max_workers=workers) as pool:
        outcomes = list(pool.map(process, groups.items()))
    debits = defaultdict(int)
    accepted = 0
    for source, spent, ok, rejected in outcomes:
        debits[source] += spent
        accepted += ok
        bad.extend(rejected)
    for n, reason in sorted(bad):
        print("rejected: line %d %s" % (n, reason))
    total = 0
    for name in sorted(opening):
        final = opening[name] - debits[name] + credits[name]
        total += final
        print(name, final)
    print("total=%d transfers=%d rejected=%d" % (total, accepted, len(bad)))


main()
