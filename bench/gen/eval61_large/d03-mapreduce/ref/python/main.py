import re
import sys
from collections import Counter
from concurrent.futures import ThreadPoolExecutor


def map_file(path):
    try:
        with open(path) as f:
            return Counter(re.findall(r"[a-z0-9]+", f.read().lower()))
    except OSError:
        return None


def main():
    workers = max(1, int(sys.argv[1]))
    top_n = int(sys.argv[2])
    paths = sys.argv[3:]
    with ThreadPoolExecutor(max_workers=workers) as pool:
        results = list(pool.map(map_file, paths))
    total = Counter()
    ok_files = 0
    for path, counts in zip(paths, results):
        if counts is None:
            print("error: cannot read " + path)
        else:
            ok_files += 1
            total.update(counts)
    for word, n in sorted(total.items(), key=lambda e: (-e[1], e[0]))[:top_n]:
        print(word, n)
    print("files=%d words=%d distinct=%d" % (ok_files, sum(total.values()), len(total)))


main()
