import sys
import threading
import time
import queue


def main():
    jobs = {}
    order = []
    with open(sys.argv[1]) as f:
        for line in f:
            p = line.split()
            if len(p) >= 2 and p[0] not in jobs:
                deps = p[2].split(",") if len(p) >= 3 and p[2] != "-" else []
                jobs[p[0]] = (int(p[1]), deps)
                order.append(p[0])
    workers = max(1, int(sys.argv[2]))
    for jid in order:
        for d in jobs[jid][1]:
            if d not in jobs:
                print("error: unknown dependency %s for job %s" % (d, jid))
                return
    level = {}
    progress = True
    while progress:
        progress = False
        for jid in order:
            deps = jobs[jid][1]
            if jid not in level and all(d in level for d in deps):
                level[jid] = max((level[d] + 1 for d in deps), default=0)
                progress = True
    stuck = sorted(j for j in order if j not in level)
    if stuck:
        print("error: cycle: " + " ".join(stuck))
        return
    remaining = {j: len(jobs[j][1]) for j in order}
    ready, done = queue.Queue(), queue.Queue()

    def worker():
        while (jid := ready.get()) is not None:
            time.sleep(jobs[jid][0] / 1000)
            done.put(jid)

    threads = [threading.Thread(target=worker) for _ in range(workers)]
    for t in threads:
        t.start()
    for jid in order:
        if remaining[jid] == 0:
            ready.put(jid)
    for _ in order:
        finished = done.get()
        for jid in order:
            if finished in jobs[jid][1]:
                remaining[jid] -= 1
                if remaining[jid] == 0:
                    ready.put(jid)
    for _ in threads:
        ready.put(None)
    for t in threads:
        t.join()
    for jid in sorted(order, key=lambda j: (level[j], j)):
        print("%s level=%d" % (jid, level[jid]))
    print("jobs=%d levels=%d" % (len(order), max(level.values(), default=-1) + 1))


main()
