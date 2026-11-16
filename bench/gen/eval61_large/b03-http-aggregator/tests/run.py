import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
import json
import threading
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from urllib.parse import urlsplit, parse_qs

CATS = ["tools", "toys", "food", "books"]


def make_items(n):
    return [{"id": i, "category": CATS[i % 4], "price_cents": 199 + i * 37, "qty": i % 4 + 1} for i in range(1, n + 1)]


class Mock:
    """pages: {page number: (list of items, next path or None)}; fail: {page number: statuses to answer first}."""

    def __init__(self, pages, fail=None):
        self.pages = pages
        self.fail = {k: list(v) for k, v in (fail or {}).items()}
        self.requests = []
        mock = self

        class H(BaseHTTPRequestHandler):
            protocol_version = "HTTP/1.1"

            def log_message(self, *a):
                pass

            def do_GET(self):
                u = urlsplit(self.path)
                mock.requests.append(self.path)
                q = parse_qs(u.query)
                page = int(q.get("page", ["0"])[0]) if u.path == "/items" else -1
                status, body = 200, b""
                if page not in mock.pages:
                    status, body = 404, b"{}"
                elif mock.fail.get(page):
                    status, body = mock.fail[page].pop(0), b"{}"
                else:
                    items, nxt = mock.pages[page]
                    body = json.dumps({"items": items, "next": nxt}).encode()
                self.send_response(status)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

        self.httpd = ThreadingHTTPServer(("127.0.0.1", 0), H)
        self.httpd.daemon_threads = True
        self.url = "http://127.0.0.1:%d" % self.httpd.server_address[1]

    def __enter__(self):
        threading.Thread(target=self.httpd.serve_forever, daemon=True).start()
        return self

    def __exit__(self, *a):
        self.httpd.shutdown()
        self.httpd.server_close()


def paged(items, size, overlap=False):
    chunks = [items[i:i + size] for i in range(0, len(items), size)] or [[]]
    pages = {}
    for n, ch in enumerate(chunks, 1):
        ch = list(ch)
        if overlap and n > 1:
            ch.insert(0, chunks[n - 2][-1])
        pages[n] = (ch, "/items?page=%d" % (n + 1) if n < len(chunks) else None)
    return pages


def money(c):
    return "%d.%02d" % (c // 100, c % 100)


def report(items, pages):
    agg = {}
    for it in items:
        n, q, r = agg.get(it["category"], (0, 0, 0))
        agg[it["category"]] = (n + 1, q + it["qty"], r + it["price_cents"] * it["qty"])
    lines = ["%s items=%d units=%d revenue=%s" % (k, v[0], v[1], money(v[2])) for k, v in sorted(agg.items())]
    lines.append("TOTAL pages=%d items=%d units=%d revenue=%s" % (pages, len(items), sum(v[1] for v in agg.values()), money(sum(v[2] for v in agg.values()))))
    return "\n".join(lines)


@test("aggregates all pages in order")
def t1():
    items = make_items(23)
    with Mock(paged(items, 5)) as m:
        out = run_ok([m.url])
        check_eq(out, report(items, 5))
        want = ["/items?page=%d" % i for i in range(1, 6)]
        check(m.requests == want, "requests: %r, want %r" % (m.requests, want))


@test("an item repeated on the next page counts once")
def t2():
    items = make_items(12)
    with Mock(paged(items, 4, overlap=True)) as m:
        out = run_ok([m.url])
        check_eq(out, report(items, 3))


@test("follows the next link, not a page counter")
def t3():
    items = make_items(9)
    pages = {1: (items[:3], "/items?page=3"), 3: (items[3:6], "/items?page=2"), 2: (items[6:], None)}
    with Mock(pages) as m:
        out = run_ok([m.url])
        check_eq(out, report(items, 3))
        check(m.requests == ["/items?page=1", "/items?page=3", "/items?page=2"], "requests: %r" % m.requests)


@test("a 503 is retried once")
def t4():
    items = make_items(10)
    with Mock(paged(items, 5), fail={2: [503]}) as m:
        out = run_ok([m.url])
        check_eq(out, report(items, 2))
        check(m.requests == ["/items?page=1", "/items?page=2", "/items?page=2"], "requests: %r" % m.requests)


@test("two 503 in a row end the run with an error line")
def t5():
    items = make_items(15)
    with Mock(paged(items, 5), fail={2: [503, 503, 503]}) as m:
        out = run_ok([m.url])
        check_eq(out, "error: /items?page=2: status 503")
        check(m.requests == ["/items?page=1", "/items?page=2", "/items?page=2"], "requests: %r" % m.requests)


@test("another status is not retried")
def t6():
    items = make_items(10)
    with Mock(paged(items, 5), fail={1: [500]}) as m:
        out = run_ok([m.url])
        check_eq(out, "error: /items?page=1: status 500")
        check(m.requests == ["/items?page=1"], "requests: %r" % m.requests)


@test("no items; amounts are exact in cents")
def t7():
    with Mock({1: ([], None)}) as m:
        check_eq(run_ok([m.url]), "TOTAL pages=1 items=0 units=0 revenue=0.00")
    items = [{"id": 1, "category": "b", "price_cents": 5, "qty": 1}, {"id": 2, "category": "a", "price_cents": 1999, "qty": 3}, {"id": 3, "category": "a", "price_cents": 1, "qty": 100}]
    with Mock({1: (items, None)}) as m:
        check_eq(run_ok([m.url]), "a items=2 units=103 revenue=60.97\nb items=1 units=1 revenue=0.05\nTOTAL pages=1 items=3 units=104 revenue=61.02")


@test("a server that is not there")
def t8():
    port = free_port()
    out = run_ok(["http://127.0.0.1:%d" % port])
    check(out.strip().startswith("error: /items?page=1:"), "got %r" % out)


main("b03-http-aggregator")
