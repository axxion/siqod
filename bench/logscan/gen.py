#!/usr/bin/env python3
"""Writes the input of the logscan benchmark: about N bytes of log lines, the same bytes for the same arguments (a seeded generator, Python 3 standard library only).

    python gen.py OUT [BYTES] [SEED]       (50,000,000 bytes and seed 1 by default)

Three kinds of line, in the proportions 5 : 4 : 1:
  combined   192.0.2.17 - - [10/Oct/2000:13:55:36 +0000] "GET /a/b HTTP/1.1" 200 1234 "-" "agent/1.0"   (a third of them end with ` 87ms`)
  ISO        2026-01-01T12:00:00Z ip=127.0.0.1 status=200 latency=12ms
  noise      a line that is neither (a stack trace line)
"""
import sys

def main():
    out = sys.argv[1]
    want = int(sys.argv[2]) if len(sys.argv) > 2 else 50_000_000
    state = [int(sys.argv[3]) if len(sys.argv) > 3 else 1]

    def rnd(n):
        # 64-bit LCG (Knuth's constants), the high bits
        state[0] = (state[0] * 6364136223846793005 + 1442695040888963407) & 0xFFFFFFFFFFFFFFFF
        return (state[0] >> 33) % n

    ips = ["192.0.2.%d" % i for i in range(1, 121)] + ["198.51.100.%d" % i for i in range(1, 81)] + ["10.0.%d.%d" % (i, j) for i in range(4) for j in range(1, 50)]
    # a few addresses are much more common than the rest
    def pick_ip():
        r = rnd(100)
        if r < 30:
            return ips[rnd(5)]
        return ips[rnd(len(ips))]

    statuses = [200] * 12 + [204, 301, 304, 404, 404, 500, 503, 201, 400, 403]
    paths = ["/", "/index.html", "/api/v1/items", "/api/v1/items/42", "/static/app.js", "/static/site.css", "/login", "/search?q=regex", "/img/logo.png"]
    agents = ["agent/1.0", "curl/8.4.0", "Mozilla/5.0 (X11; Linux x86_64) Gecko/20100101 Firefox/120.0", "python-requests/2.31"]
    months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]
    total = 0
    with open(out, "w", newline="\n") as f:
        while total < want:
            kind = rnd(10)
            if kind < 5:
                line = '%s - - [%02d/%s/2024:%02d:%02d:%02d +0000] "%s %s HTTP/1.1" %d %d "-" "%s"' % (
                    pick_ip(), 1 + rnd(28), months[rnd(12)], rnd(24), rnd(60), rnd(60), "GET" if rnd(4) else "POST", paths[rnd(len(paths))],
                    statuses[rnd(len(statuses))], rnd(100000), agents[rnd(len(agents))])
                if rnd(3) == 0:
                    line += " %dms" % (1 + rnd(400))
            elif kind < 9:
                line = "2026-%02d-%02dT%02d:%02d:%02dZ ip=%s status=%d latency=%dms" % (1 + rnd(12), 1 + rnd(28), rnd(24), rnd(60), rnd(60), pick_ip(), statuses[rnd(len(statuses))], 1 + rnd(900))
            else:
                line = "    at com.example.Service.handle(Service.java:%d)" % (10 + rnd(900))
            f.write(line + "\n")
            total += len(line) + 1

main()
