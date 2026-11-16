import sys

import jobs
import pool


def main():
    try:
        with open(sys.argv[1], encoding="utf-8") as f:
            text = f.read()
    except OSError:
        print("error: cannot read " + sys.argv[1])
        return
    try:
        workers = int(sys.argv[2])
    except (IndexError, ValueError):
        workers = 1
    results = sorted(pool.run_all(jobs.parse(text), workers), key=lambda r: r.id)
    failed = 0
    for r in results:
        if r.ok:
            print("%d ok %s" % (r.id, r.text))
        else:
            failed += 1
            print("%d error %s" % (r.id, r.text))
    print("done: %d ok, %d failed" % (len(results) - failed, failed))


main()
