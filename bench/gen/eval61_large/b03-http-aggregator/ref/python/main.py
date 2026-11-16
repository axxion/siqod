import json
import sys
import urllib.error
import urllib.request


def money(c):
    return "%d.%02d" % (c // 100, c % 100)


def fetch(url):
    retried = False
    while True:
        try:
            with urllib.request.urlopen(url) as r:
                return json.loads(r.read().decode())
        except urllib.error.HTTPError as e:
            if e.code == 503 and not retried:
                retried = True
                continue
            raise RuntimeError("status %d" % e.code)
        except urllib.error.URLError:
            raise RuntimeError("connection failed")
        except ValueError:
            raise RuntimeError("bad JSON")


def collect(base):
    path = "/items?page=1"
    seen = set()
    cats = {}
    pages = 0
    while path:
        try:
            doc = fetch(base + path)
        except RuntimeError as e:
            raise RuntimeError("%s: %s" % (path, e))
        pages += 1
        for it in doc.get("items", []):
            if it["id"] in seen:
                continue
            seen.add(it["id"])
            n, q, r = cats.get(it["category"], (0, 0, 0))
            cats[it["category"]] = (n + 1, q + it["qty"], r + it["price_cents"] * it["qty"])
        path = doc.get("next")
    return cats, pages


try:
    cats, pages = collect(sys.argv[1])
except RuntimeError as e:
    print("error: %s" % e)
    sys.exit(0)
items = units = revenue = 0
for name in sorted(cats):
    n, q, r = cats[name]
    print("%s items=%d units=%d revenue=%s" % (name, n, q, money(r)))
    items += n
    units += q
    revenue += r
print("TOTAL pages=%d items=%d units=%d revenue=%s" % (pages, items, units, money(revenue)))
