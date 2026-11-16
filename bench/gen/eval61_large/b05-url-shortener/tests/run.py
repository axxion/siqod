import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *
import json
import threading
import atexit


_SHARED = {}


def shared(name):
    if name not in _SHARED:
        srv = Server()
        srv.__enter__()
        _SHARED[name] = srv
        atexit.register(srv.__exit__)
    return _SHARED[name]


def b36(n):
    d = "0123456789abcdefghijklmnopqrstuvwxyz"
    s = ""
    while n:
        s = d[n % 36] + s
        n //= 36
    return s


def jbody(text, what):
    try:
        return json.loads(text)
    except ValueError:
        raise Fail("%s: body is not JSON: %r" % (what, text))


def shorten(port, url):
    return http(port, "POST", "/shorten", json.dumps({"url": url}), {"Content-Type": "application/json"})


def expect(port, method, path, status, obj=None, body=None):
    st, h, text = http(port, method, path, body)
    check(st == status, "%s %s: want status %d, got %d (%r)" % (method, path, status, st, text[:100]))
    if obj is not None:
        got = jbody(text, "%s %s" % (method, path))
        check(got == obj, "%s %s: want %r, got %r" % (method, path, obj, got))
    return h, text


@test("shorten: 201 for a new URL, 200 and the same code for a known one")
def t1():
    if True:
        s = shared("a")
        expect(s.port, "POST", "/shorten", 201, {"code": "1"}, '{"url":"http://example.com/a"}')
        expect(s.port, "POST", "/shorten", 201, {"code": "2"}, '{"url": "https://example.com/b?x=1&y=2"}')
        expect(s.port, "POST", "/shorten", 200, {"code": "1"}, '{"url":"http://example.com/a"}')
        expect(s.port, "POST", "/shorten", 200, {"code": "2"}, ' {"extra":1,"url":"https://example.com/b?x=1&y=2"} ')


@test("codes are the counter in base 36")
def t2():
    if True:
        s = shared("a")
        want = [b36(i) for i in range(3, 39)]
        got = []
        for i in range(len(want)):
            st, _, b = shorten(s.port, "http://host.test/p%d" % i)
            check(st == 201, "status %d for url %d" % (st, i))
            got.append(jbody(b, "shorten")["code"])
        check(got == want, "codes: %r" % got)


@test("redirect: 302 with Location, empty body, hits counted")
def t3():
    if True:
        s = shared("a")
        url = 'http://example.com/path?a=1&b=two#frag'
        shorten(s.port, url)
        code = b36(39)
        for _ in range(3):
            st, h, b = http(s.port, "GET", "/s/" + code)
            check(st == 302, "want 302, got %d" % st)
            check(h.get("location") == url, "Location: %r" % h.get("location"))
            check(b == "", "body not empty: %r" % b)
        expect(s.port, "GET", "/info/" + code, 200, {"code": code, "url": url, "hits": 3})


@test("quotes and backslashes in a URL survive the JSON round trip")
def t4():
    with Server() as s:
        url = 'http://example.com/say/"hi"/a\\b'
        st, _, b = http(s.port, "POST", "/shorten", json.dumps({"url": url}))
        check(st == 201, "status %d" % st)
        expect(s.port, "GET", "/info/1", 200, {"code": "1", "url": url, "hits": 0})
        st, h, _ = http(s.port, "GET", "/s/1")
        check(h.get("location") == url, "Location: %r" % h.get("location"))


@test("bad requests get 400 and use no code")
def t5():
    if True:
        s = shared("b")
        bad = [("not json", "invalid json"), ("[1,2]", "invalid json"), ("{}", "invalid json"), ('{"url":5}', "invalid json"), ("", "invalid json"),
               ('{"url":"ftp://example.com"}', "invalid url"), ('{"url":"http://"}', "invalid url"), ('{"url":"https://"}', "invalid url"),
               ('{"url":"http://a b.com"}', "invalid url"), ('{"url":""}', "invalid url")]
        for body, msg in bad:
            expect(s.port, "POST", "/shorten", 400, {"error": msg}, body)
        expect(s.port, "POST", "/shorten", 201, {"code": "1"}, '{"url":"http://ok.test"}')


@test("unknown codes, paths and wrong methods")
def t6():
    if True:
        s = shared("b")
        shorten(s.port, "http://ok.test")
        expect(s.port, "GET", "/s/zz", 404, {"error": "not found"})
        expect(s.port, "GET", "/info/zz", 404, {"error": "not found"})
        expect(s.port, "GET", "/nothing", 404, {"error": "not found"})
        expect(s.port, "GET", "/s/", 404, {"error": "not found"})
        expect(s.port, "GET", "/shorten", 405, {"error": "method not allowed"})
        expect(s.port, "POST", "/stats", 405, {"error": "method not allowed"})
        expect(s.port, "POST", "/s/1", 405, {"error": "method not allowed"}, "{}")
        expect(s.port, "DELETE", "/info/1", 405, {"error": "method not allowed"})
        expect(s.port, "GET", "/info/1", 200, {"code": "1", "url": "http://ok.test", "hits": 0})


@test("stats: totals and the top three by hits, ties in creation order")
def t7():
    with Server() as s:
        expect(s.port, "GET", "/stats", 200, {"urls": 0, "hits": 0, "top": []})
        for i in range(5):
            shorten(s.port, "http://t.test/%d" % i)
        for code, n in [("1", 1), ("2", 3), ("3", 0), ("4", 3), ("5", 1)]:
            for _ in range(n):
                http(s.port, "GET", "/s/" + code)
        http(s.port, "GET", "/info/3")
        expect(s.port, "GET", "/stats", 200, {"urls": 5, "hits": 8, "top": [{"code": "2", "hits": 3}, {"code": "4", "hits": 3}, {"code": "1", "hits": 1}]})


@test("concurrent clients shortening the same URLs agree")
def t8():
    with Server() as s:
        results = []
        lock = threading.Lock()

        def worker():
            for i in range(4):
                try:
                    st, _, b = shorten(s.port, "http://c.test/%d" % (i % 4))
                    with lock:
                        results.append((i % 4, st, json.loads(b)["code"]))
                except Fail as e:
                    with lock:
                        results.append(str(e))

        ts = [threading.Thread(target=worker) for _ in range(4)]
        [t.start() for t in ts]
        [t.join() for t in ts]
        check(all(isinstance(r, tuple) for r in results), "errors: %r" % [r for r in results if not isinstance(r, tuple)][:2])
        check(sum(1 for r in results if r[1] == 201) == 4, "exactly 4 URLs are new, got %d" % sum(1 for r in results if r[1] == 201))
        codes = {}
        for i, st, c in results:
            check(codes.setdefault(i, c) == c, "URL %d got two codes" % i)
        check(sorted(codes.values()) == ["1", "2", "3", "4"], "codes: %r" % codes)


main("b05-url-shortener")
