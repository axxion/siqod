import sys
import time
from concurrent.futures import ThreadPoolExecutor


def collatz(n):
    steps = 0
    while n != 1:
        n = n // 2 if n % 2 == 0 else 3 * n + 1
        steps += 1
    return steps


def run_job(job):
    job_id, kind, arg = job
    if kind == "sleep":
        time.sleep(arg / 1000)
        result = "slept %d" % arg
    elif kind == "collatz":
        result = str(collatz(arg))
    elif kind == "sumsq":
        result = str(sum(i * i for i in range(1, arg + 1)))
    else:
        result = "error: unknown kind " + kind
    return job_id, result


def main():
    with open(sys.argv[1]) as f:
        rows = [line.split() for line in f if line.strip()]
    jobs = [(int(r[0]), r[1], int(r[2])) for r in rows if len(r) == 3]
    with ThreadPoolExecutor(max_workers=max(1, int(sys.argv[2]))) as pool:
        results = list(pool.map(run_job, jobs))
    for job_id, result in sorted(results):
        print(job_id, result)


main()
