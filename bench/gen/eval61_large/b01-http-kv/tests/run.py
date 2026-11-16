import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


@test("put get delete")
def t1():
    with Server() as s:
        st, _, b = http(s.port, "PUT", "/kv/alpha", "one")
        check(st == 201 and b.strip() == "ok", "first PUT: want 201 ok, got %s %r" % (st, b))
        st, _, b = http(s.port, "PUT", "/kv/alpha", "uno")
        check(st == 200, "second PUT of the same key: want 200, got %s" % st)
        st, _, b = http(s.port, "GET", "/kv/alpha")
        check((st, b) == (200, "uno"), "GET: want 200 'uno', got %s %r" % (st, b))
        st, _, b = http(s.port, "DELETE", "/kv/alpha")
        check(st == 204, "DELETE: want 204, got %s" % st)
        st, _, b = http(s.port, "GET", "/kv/alpha")
        check(st == 404, "GET after DELETE: want 404, got %s" % st)
        st, _, b = http(s.port, "DELETE", "/kv/alpha")
        check(st == 404, "DELETE of a missing key: want 404, got %s" % st)


@test("body is stored verbatim")
def t2():
    with Server() as s:
        val = "line one\nline two  \n{\"x\": [1, 2]}"
        http(s.port, "PUT", "/kv/doc", val)
        st, _, b = http(s.port, "GET", "/kv/doc")
        check(b == val, "body changed: %r" % b)
        http(s.port, "PUT", "/kv/empty", "")
        st, _, b = http(s.port, "GET", "/kv/empty")
        check((st, b) == (200, ""), "empty value: got %s %r" % (st, b))


@test("keys sorted with prefix filter")
def t3():
    with Server() as s:
        for k in ["pear", "apple", "apricot", "banana", "app"]:
            http(s.port, "PUT", "/kv/" + k, k.upper())
        st, h, b = http(s.port, "GET", "/keys")
        check(st == 200 and "json" in h.get("content-type", ""), "GET /keys: status %s, content-type %r" % (st, h.get("content-type")))
        check_eq(b, '["app","apple","apricot","banana","pear"]')
        st, _, b = http(s.port, "GET", "/keys?prefix=ap")
        check_eq(b, '["app","apple","apricot"]')
        st, _, b = http(s.port, "GET", "/keys?prefix=zzz")
        check_eq(b, "[]")


@test("stats count hits and misses of GET /kv")
def t4():
    with Server() as s:
        http(s.port, "PUT", "/kv/a", "1")
        http(s.port, "PUT", "/kv/b", "2")
        http(s.port, "GET", "/kv/a")
        http(s.port, "GET", "/kv/a")
        http(s.port, "GET", "/kv/zzz")
        http(s.port, "DELETE", "/kv/b")
        st, h, b = http(s.port, "GET", "/stats")
        check(st == 200, "status %s" % st)
        check_eq(b, '{"keys":1,"hits":2,"misses":1}')


@test("unknown routes and methods")
def t5():
    with Server() as s:
        st, _, _ = http(s.port, "GET", "/nothing")
        check(st == 404, "GET /nothing: want 404, got %s" % st)
        st, _, _ = http(s.port, "GET", "/kv/")
        check(st == 404, "GET /kv/: want 404, got %s" % st)
        st, _, _ = http(s.port, "POST", "/kv/a", "x")
        check(st == 405, "POST /kv/a: want 405, got %s" % st)
        st, _, _ = http(s.port, "POST", "/keys", "x")
        check(st == 405, "POST /keys: want 405, got %s" % st)


@test("many keys from concurrent clients")
def t6():
    import threading
    with Server() as s:
        errs = []

        def worker(i):
            try:
                for j in range(15):
                    http(s.port, "PUT", "/kv/k%d_%d" % (i, j), str(i * 100 + j))
                for j in range(15):
                    st, _, b = http(s.port, "GET", "/kv/k%d_%d" % (i, j))
                    if (st, b) != (200, str(i * 100 + j)):
                        errs.append((i, j, st, b))
            except Fail as e:
                errs.append(str(e))

        ts = [threading.Thread(target=worker, args=(i,)) for i in range(4)]
        [t.start() for t in ts]
        [t.join() for t in ts]
        check(not errs, "wrong replies: %r" % errs[:3])
        st, _, b = http(s.port, "GET", "/stats")
        check_eq(b, '{"keys":60,"hits":60,"misses":0}')


main("b01-http-kv")
