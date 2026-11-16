import json
import os, sys
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def jh(port, method, path, body=None):
    if isinstance(body, (dict, list)):
        body = json.dumps(body)
    st, h, text = http(port, method, path, body)
    if text.strip() == "":
        return st, None
    try:
        return st, json.loads(text)
    except ValueError:
        raise Fail("%s %s: status %s, body is not JSON: %r" % (method, path, st, text[:200]))


def make(port, title):
    st, v = jh(port, "POST", "/todos", {"title": title})
    check(isinstance(v, dict) and "id" in v, "POST /todos {title: %r} gave %s %r" % (title, st, v))
    return v["id"]


@test("create returns 201 and the new todo")
def t_create():
    with Server() as s:
        st, v = jh(s.port, "POST", "/todos", {"title": "write tests"})
        check(st == 201, "POST /todos: want status 201, got %s" % st)
        check(v == {"id": 1, "title": "write tests", "done": False}, "POST /todos: body %r" % (v,))
        st, v = jh(s.port, "POST", "/todos", {"title": "ship"})
        check((st, v) == (201, {"id": 2, "title": "ship", "done": False}), "second POST: %s %r" % (st, v))


@test("get one and list in id order")
def t_get():
    with Server() as s:
        for t in ["a", "b", "c"]:
            make(s.port, t)
        st, v = jh(s.port, "GET", "/todos/2")
        check((st, v) == (200, {"id": 2, "title": "b", "done": False}), "GET /todos/2: %s %r" % (st, v))
        st, v = jh(s.port, "GET", "/todos")
        check(st == 200 and [t["title"] for t in v] == ["a", "b", "c"], "GET /todos: %s %r" % (st, v))
        check([t["id"] for t in v] == [1, 2, 3], "ids: %r" % [t["id"] for t in v])
        title = 'He said "hi" \\ then left'
        i = make(s.port, title)
        st, v = jh(s.port, "GET", "/todos/%d" % i)
        check(v and v.get("title") == title, "title with quotes came back as %r" % (v,))


@test("missing and malformed ids, unknown routes and methods")
def t_missing():
    with Server() as s:
        make(s.port, "x")
        for m in ["GET", "DELETE"]:
            st, v = jh(s.port, m, "/todos/9")
            check((st, v) == (404, {"error": "not found"}), "%s /todos/9: %s %r" % (m, st, v))
        st, v = jh(s.port, "PATCH", "/todos/9", {"done": True})
        check((st, v) == (404, {"error": "not found"}), "PATCH /todos/9: %s %r" % (st, v))
        st, v = jh(s.port, "GET", "/todos/abc")
        check((st, v) == (400, {"error": "bad id"}), "GET /todos/abc: %s %r" % (st, v))
        for m, p, want in [("GET", "/nothing", 404), ("GET", "/todos/1/x", 404), ("PUT", "/todos", 405), ("PUT", "/todos/1", 405), ("DELETE", "/todos", 405)]:
            st, v = jh(s.port, m, p)
            check(st == want, "%s %s: want %d, got %s" % (m, p, want, st))


@test("patch changes only the given fields")
def t_patch():
    with Server() as s:
        make(s.port, "first")
        st, v = jh(s.port, "PATCH", "/todos/1", {"done": True})
        check((st, v) == (200, {"id": 1, "title": "first", "done": True}), "PATCH done: %s %r" % (st, v))
        st, v = jh(s.port, "PATCH", "/todos/1", {"title": "renamed"})
        check((st, v) == (200, {"id": 1, "title": "renamed", "done": True}), "PATCH title: %s %r" % (st, v))
        st, v = jh(s.port, "PATCH", "/todos/1", {"title": "both", "done": False})
        check((st, v) == (200, {"id": 1, "title": "both", "done": False}), "PATCH both: %s %r" % (st, v))
        st, v = jh(s.port, "PATCH", "/todos/1", "{not json")
        check((st, v) == (400, {"error": "bad json"}), "PATCH with bad JSON: %s %r" % (st, v))
        st, v = jh(s.port, "GET", "/todos/1")
        check(v == {"id": 1, "title": "both", "done": False}, "todo after patches: %r" % (v,))


@test("delete, and ids are never reused")
def t_delete():
    with Server() as s:
        make(s.port, "one")
        make(s.port, "two")
        st, v = jh(s.port, "DELETE", "/todos/2")
        check(st == 204, "DELETE /todos/2: want 204, got %s" % st)
        st, v = jh(s.port, "GET", "/todos/2")
        check(st == 404, "GET after delete: %s" % st)
        st, v = jh(s.port, "POST", "/todos", {"title": "three"})
        check(v and v.get("id") == 3, "the id after a delete: want 3, got %r" % (v,))
        st, v = jh(s.port, "GET", "/todos")
        check([t["id"] for t in v] == [1, 3], "list after delete: %r" % v)


@test("filter by done")
def t_filter():
    with Server() as s:
        for t in ["a", "b", "c", "d"]:
            make(s.port, t)
        jh(s.port, "PATCH", "/todos/2", {"done": True})
        jh(s.port, "PATCH", "/todos/4", {"done": True})
        st, v = jh(s.port, "GET", "/todos?done=true")
        check([t["title"] for t in v] == ["b", "d"], "done=true: %r" % v)
        st, v = jh(s.port, "GET", "/todos?done=false")
        check([t["title"] for t in v] == ["a", "c"], "done=false: %r" % v)
        st, v = jh(s.port, "GET", "/todos?done=maybe")
        check(len(v) == 4, "done=maybe should not filter: %r" % v)


@test("a title is required")
def t_validation():
    with Server() as s:
        for body in [{}, {"title": ""}, {"title": "   "}, {"title": 5}, "not json", "[1]"]:
            st, v = jh(s.port, "POST", "/todos", body)
            check((st, v) == (400, {"error": "title required"}), "POST %r: want 400 title required, got %s %r" % (body, st, v))
        st, v = jh(s.port, "GET", "/todos")
        check(v == [], "nothing may have been created: %r" % v)


@test("ids with several digits")
def t_ids():
    with Server() as s:
        for i in range(1, 13):
            make(s.port, "item%d" % i)
        st, v = jh(s.port, "GET", "/todos/11")
        check(v and v.get("title") == "item11", "GET /todos/11: %s %r" % (st, v))
        st, v = jh(s.port, "PATCH", "/todos/12", {"done": True})
        check(v and v.get("id") == 12 and v.get("done") is True, "PATCH /todos/12: %s %r" % (st, v))
        st, v = jh(s.port, "DELETE", "/todos/10")
        check(st == 204, "DELETE /todos/10: %s" % st)
        st, v = jh(s.port, "GET", "/todos")
        check(len(v) == 11, "after deleting one of 12: %d left" % len(v))


main("f03-todo-api")
