import os, sys, random
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *

MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"]


def line(host="10.0.0.1", ts="10/Oct/2023:13:55:36 +0000", method="GET", target="/", status=200, size="512", lat=10):
    return '%s - - [%s] "%s %s HTTP/1.1" %s %s %s' % (host, ts, method, target, status, size, lat)


def oracle(lines):
    """Splits fields by hand instead of using a pattern."""
    reqs = []
    bad = 0
    for ln in lines:
        if ln.strip("\r\n") == "":
            continue
        try:
            ln = ln.rstrip("\r\n")
            a = ln.index(" [")
            b = ln.index("] \"")
            head = ln[:a].split(" ")
            ts = ln[a + 2 : b]
            rest = ln[b + 3 :]
            q = rest.index('"')
            req = rest[:q].split(" ")
            tail = rest[q + 2 :].split(" ")
            assert len(head) == 3 and all(head) and len(req) == 3 and all(req) and len(tail) == 3
            assert req[0].isalpha() and req[0].isupper() and req[2][:5] == "HTTP/" and len(req[2]) == 8
            assert len(ts) == 26 and ts[2] == "/" and ts[6] == "/" and ts[11] == ":" and ts[20] == " " and ts[21] in "+-"
            assert ts[0:2].isdigit() and ts[3:6].isalpha() and ts[7:11].isdigit() and ts[12:14].isdigit() and ts[15:17].isdigit() and ts[18:20].isdigit() and ts[22:].isdigit() and len(ts[22:]) == 4
            assert len(tail[0]) == 3 and tail[0].isdigit() and (tail[1] == "-" or tail[1].isdigit()) and tail[2].isdigit()
            reqs.append((ts[:17], req[1].split("?")[0], int(tail[0]), int(tail[2])))
        except (ValueError, AssertionError, IndexError):
            bad += 1
    n = len(reqs)
    out = ["requests: %d" % n, "malformed: %d" % bad]
    for c in range(1, 6):
        out.append("%dxx: %d" % (c, sum(1 for r in reqs if r[2] // 100 == c)))
    e = sum(1 for r in reqs if r[2] >= 400)
    h = 0 if n == 0 else (e * 10000 * 2 + n) // (2 * n)
    out.append("error rate: %d.%02d%%" % (h // 100, h % 100))
    lat = sorted(r[3] for r in reqs)
    for p in (50, 95):
        out.append("latency p%d: %d" % (p, 0 if n == 0 else lat[-(-p * n // 100) - 1]))
    out.append("TOP PATHS")
    cnt = {}
    for r in reqs:
        cnt[r[1]] = cnt.get(r[1], 0) + 1
    for k, v in sorted(cnt.items(), key=lambda kv: (-kv[1], kv[0]))[:5]:
        out.append("%s %d" % (k, v))
    out.append("PER MINUTE")
    mins = {}
    for r in reqs:
        mins[r[0]] = mins.get(r[0], 0) + 1
    for k, v in mins.items():
        out.append("%s %d" % (k, v))
    return "\n".join(out)


def go(lines, eol="\n", expected=None, tail=True):
    text = eol.join(lines) + (eol if tail and lines else "")
    with Workdir() as w:
        out = run_ok([w.file("access.log", text)])
    check_eq(out, expected if expected is not None else oracle(lines))


@test("hand-checked summary")
def t1():
    ls = [
        line(ts="10/Oct/2023:13:55:36 +0000", target="/a?x=1", status=200, lat=100),
        line(ts="10/Oct/2023:13:55:59 +0000", target="/a", status=200, lat=200),
        line(ts="10/Oct/2023:13:56:01 +0000", target="/b", status=404, lat=50),
        line(ts="10/Oct/2023:13:56:02 +0000", target="/a", status=500, lat=400, size="-"),
    ]
    exp = """requests: 4
malformed: 0
1xx: 0
2xx: 2
3xx: 0
4xx: 1
5xx: 1
error rate: 50.00%
latency p50: 100
latency p95: 400
TOP PATHS
/a 3
/b 1
PER MINUTE
10/Oct/2023:13:55 2
10/Oct/2023:13:56 2"""
    go(ls, expected=exp)


@test("nearest-rank percentiles on 1, 2, 20 and 21 values")
def t2():
    for n in (1, 2, 20, 21):
        ls = [line(lat=(i * 37) % 101, target="/p%d" % (i % 3)) for i in range(n)]
        go(ls)


@test("malformed lines are counted, blank lines are not")
def t3():
    good = line()
    ls = [
        good,
        "",
        "garbage",
        line(method="get"),
        good.replace("HTTP/1.1", "HTTP/11"),
        good.replace("[10/Oct", "[1/Oct"),
        good.replace("+0000", "0000"),
        good + " extra",
        " " + good,
        good.replace(" 200 ", "  200 "),
        good.replace(" 200 ", " 20 "),
        good.replace(" 512 ", " x "),
        good[: len(good) - 3],
        line(size="-"),
        '1.2.3.4 - bob [10/Oct/2023:13:55:36 +0000] "POST /x HTTP/2.0" 201 0 7',
    ]
    go(ls)


@test("CRLF endings and a missing final newline")
def t4():
    ls = [line(target="/x", lat=5), line(target="/y", status=301, lat=9), line(target="/x", status=503, lat=1)]
    go(ls, eol="\r\n")
    go(ls, tail=False)


@test("empty file and file with only malformed lines")
def t5():
    go([])
    go(["nonsense", "more nonsense"])


@test("top five paths, ties and query strings")
def t6():
    ls = []
    for i, p in enumerate(["/z", "/a", "/m", "/b", "/c", "/d", "/e", "/a?q=1", "/z?x", "/y"]):
        ls.append(line(target=p, lat=i))
    ls += [line(target="/b?k=v&l=w", lat=3)] * 2
    go(ls)


@test("per-minute buckets keep first-appearance order")
def t7():
    ts = ["10/Oct/2023:13:59:59 +0000", "10/Oct/2023:13:55:00 -0700", "11/Sep/2022:00:00:00 +0100", "10/Oct/2023:13:55:30 +0000", "10/Oct/2023:13:59:01 +0000"]
    go([line(ts=t) for t in ts])


@test("error rate rounds half up")
def t8():
    for errs, total in [(1, 3), (1, 8), (1, 16), (7, 9)]:
        ls = [line(status=500 if i < errs else 200, lat=i) for i in range(total)]
        go(ls)


@test("generated log of 500 lines")
def t9():
    rnd = random.Random(61)
    paths = ["/", "/index.html", "/api/users", "/api/users/42", "/static/app.js", "/login", "/logout", "/search?q=a", "/search?q=b", "/about"]
    ls = []
    for i in range(500):
        k = rnd.random()
        if k < 0.02:
            ls.append("junk line %d" % i)
            continue
        h, m, s = 9 + i // 400, (i // 7) % 60, i % 60
        status = rnd.choice([200] * 12 + [201, 204, 301, 302, 304, 400, 401, 403, 404, 404, 500, 502, 503, 100])
        ls.append(
            line(
                host="192.168.%d.%d" % (rnd.randint(0, 3), rnd.randint(1, 250)),
                ts="%02d/%s/2024:%02d:%02d:%02d +0200" % (rnd.randint(1, 3), MONTHS[rnd.randint(0, 1)], h, m, s) if False else "05/%s/2024:%02d:%02d:%02d +0200" % (MONTHS[2], h, m, s),
                method=rnd.choice(["GET", "GET", "POST", "PUT", "DELETE"]),
                target=rnd.choice(paths),
                status=status,
                size=rnd.choice(["-", str(rnd.randint(0, 99999))]),
                lat=rnd.randint(1, 2500),
            )
        )
    go(ls)


main("e02-log-analyzer")
