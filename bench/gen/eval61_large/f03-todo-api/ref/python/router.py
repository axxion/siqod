import json
from urllib.parse import parse_qs


def dump(v):
    return json.dumps(v, separators=(",", ":"))


def failure(status, message):
    return status, dump({"error": message})


def query_done(query):
    v = parse_qs(query).get("done", [None])[0]
    return {"true": True, "false": False}.get(v)


def parse_body(body):
    try:
        v = json.loads(body)
    except ValueError:
        return None
    return v if isinstance(v, dict) else None


def text_of(v, key):
    x = v.get(key)
    return x if isinstance(x, str) else None


def bool_of(v, key):
    x = v.get(key)
    return x if isinstance(x, bool) else None


def create(store, body):
    v = parse_body(body)
    title = text_of(v, "title") if v else None
    if not title or not title.strip():
        return failure(400, "title required")
    return 201, dump(store.add(title))


def change(store, id, body):
    if store.find(id) is None:
        return failure(404, "not found")
    v = parse_body(body)
    if v is None:
        return failure(400, "bad json")
    return 200, dump(store.update(id, text_of(v, "title"), bool_of(v, "done")))


def by_id(store, method, id_text, body):
    if not id_text.isdigit():
        return failure(400, "bad id")
    id = int(id_text)
    if method == "GET":
        t = store.find(id)
        return (200, dump(t)) if t else failure(404, "not found")
    if method == "PATCH":
        return change(store, id, body)
    if method == "DELETE":
        if store.find(id) is None:
            return failure(404, "not found")
        store.remove(id)
        return 204, ""
    return failure(405, "method not allowed")


def handle(store, method, path, query, body):
    parts = path.split("/")
    if path == "/todos":
        if method == "GET":
            return 200, dump(store.list(query_done(query)))
        if method == "POST":
            return create(store, body)
        return failure(405, "method not allowed")
    if len(parts) == 3 and parts[1] == "todos":
        return by_id(store, method, parts[2], body)
    return failure(404, "no route")
