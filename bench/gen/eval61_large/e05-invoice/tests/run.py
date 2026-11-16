import os, sys, json, random
from fractions import Fraction
from math import floor
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "..", "_lib"))
from harness import *


def rnd_half_up(fr):
    return floor(fr + Fraction(1, 2))


def m(c):
    return "%d.%02d" % divmod(c, 100)


def oracle(doc):
    out = []
    ok = rej = rev = 0
    orders = sorted(enumerate(doc["orders"]), key=lambda t: (t[1]["id"], t[0]))
    for _, o in orders:
        out.append("INVOICE " + o["id"])
        cust = doc["customers"].get(o["customer"])
        err = None
        if cust is None:
            err = "unknown customer " + o["customer"]
        else:
            for ln in o["lines"]:
                if ln["sku"] not in doc["products"]:
                    err = "unknown sku " + ln["sku"]
                    break
                if ln["qty"] < 1:
                    err = "bad quantity for " + ln["sku"]
                    break
            else:
                if not o["lines"]:
                    err = "empty order"
        if err:
            out += ["ERROR: " + err, ""]
            rej += 1
            continue
        pct = cust.get("discount_pct", 0)
        sub = taxable = 0
        out.append("Customer: " + cust["name"])
        for ln in o["lines"]:
            p = doc["products"][ln["sku"]]
            lt = ln["qty"] * p["price_cents"]
            out.append("  %d x %s @ %s = %s" % (ln["qty"], p["name"], m(p["price_cents"]), m(lt)))
            sub += lt
            if p.get("taxable", True):
                taxable += lt
        disc = rnd_half_up(Fraction(sub * pct, 100))
        base = taxable - rnd_half_up(Fraction(taxable * pct, 100))
        tax = rnd_half_up(Fraction(base * doc["tax_bp"], 10000))
        total = sub - disc + tax
        out += [
            "Subtotal: " + m(sub),
            "Discount (%d%%): -%s" % (pct, m(disc)),
            "Tax (%s%%): %s" % ("%d.%02d" % divmod(doc["tax_bp"], 100), m(tax)),
            "Total: " + m(total),
            "",
        ]
        ok += 1
        rev += total
    out.append("SUMMARY: %d ok, %d rejected, revenue %s" % (ok, rej, m(rev)))
    return "\n".join(out)


def go(doc, expected=None, raw=None):
    with Workdir() as w:
        p = w.file("orders.json", raw if raw is not None else json.dumps(doc, indent=1, ensure_ascii=False))
        out = run_ok([p])
    check_eq(out, expected if expected is not None else oracle(doc))


BASE = {
    "tax_bp": 825,
    "customers": {"c1": {"name": "Ann Lee", "discount_pct": 10}, "c2": {"name": "Bob"}, "c3": {"name": "Zoë 日本", "discount_pct": 100}},
    "products": {
        "W1": {"name": "Widget", "price_cents": 1250, "taxable": True},
        "G1": {"name": "Gadget Pro", "price_cents": 9999},
        "B1": {"name": "Book", "price_cents": 1599, "taxable": False},
        "P1": {"name": "Penny", "price_cents": 1},
    },
    "orders": [],
}


def doc(orders, **kw):
    d = json.loads(json.dumps(BASE))
    d.update(kw)
    d["orders"] = orders
    return d


def order(id, cust, *lines):
    return {"id": id, "customer": cust, "lines": [{"sku": s, "qty": q} for s, q in lines]}


@test("the example of the task text")
def t1():
    d = doc([order("o-2", "c1", ("W1", 2))])
    go(d, expected="""INVOICE o-2
Customer: Ann Lee
  2 x Widget @ 12.50 = 25.00
Subtotal: 25.00
Discount (10%): -2.50
Tax (8.25%): 1.86
Total: 24.36

SUMMARY: 1 ok, 0 rejected, revenue 24.36""")


@test("orders are sorted by id, stable for equal ids")
def t2():
    d = doc([order("b", "c2", ("P1", 1)), order("a", "c2", ("P1", 2)), order("B", "c2", ("P1", 3)), order("b", "c2", ("P1", 4)), order("a10", "c2", ("P1", 5)), order("a2", "c2", ("P1", 6))])
    go(d)


@test("no discount, no tax-exempt goods")
def t3():
    go(doc([order("x", "c2", ("W1", 3), ("G1", 1))]))


@test("tax-exempt goods are not taxed but are discounted")
def t4():
    go(doc([order("x", "c1", ("B1", 3)), order("y", "c1", ("B1", 1), ("W1", 1))]))


@test("rounding half up on discount and tax")
def t5():
    for tax_bp in (0, 5, 825, 1999, 10000):
        d = doc([], tax_bp=tax_bp)
        for pct in (0, 5, 15, 33, 50, 99, 100):
            d["customers"]["p%d" % pct] = {"name": "P%d" % pct, "discount_pct": pct}
            for q in (1, 7, 33):
                d["orders"].append(order("%d-%d" % (pct, q), "p%d" % pct, ("P1", q), ("G1", 1)))
            d["orders"].append(order("%d-z" % pct, "p%d" % pct, ("W1", 1), ("B1", 3)))
        go(d)


@test("rejected orders")
def t6():
    d = doc(
        [
            order("e1", "nobody", ("W1", 1)),
            order("e2", "c1", ("W1", 1), ("ZZ", 1)),
            order("e3", "c1", ("W1", 0)),
            order("e4", "c1", ("W1", -2)),
            order("e5", "c1"),
            order("e6", "c1", ("W1", 1), ("ZZ", 0), ("QQ", 1)),
            order("e7", "c1", ("W1", 0), ("ZZ", 1)),
            order("e8", "zzz"),
            order("ok", "c1", ("W1", 1)),
        ]
    )
    go(d)


@test("no orders at all")
def t7():
    go(doc([]), expected="SUMMARY: 0 ok, 0 rejected, revenue 0.00")


@test("unicode names and compact JSON with escapes")
def t8():
    d = doc([order("u", "c3", ("W1", 2), ("G1", 1))])
    go(d)
    go(d, raw=json.dumps(d, ensure_ascii=True, separators=(",", ":")))


@test("large quantities and prices")
def t9():
    d = doc([order("big", "c1", ("G1", 123456), ("W1", 99999), ("P1", 1000000))], tax_bp=999)
    go(d)


@test("generated: 150 random orders")
def t10():
    rnd = random.Random(61)
    custs = {"c%d" % i: {"name": "Customer %d" % i, "discount_pct": rnd.choice([0, 5, 10, 12, 25, 33, 50])} for i in range(8)}
    custs["c0"].pop("discount_pct")
    prods = {}
    for i in range(12):
        p = {"name": "Item %d" % i, "price_cents": rnd.randint(1, 50000)}
        if rnd.random() < 0.3:
            p["taxable"] = rnd.random() < 0.5
        prods["S%d" % i] = p
    orders = []
    for i in range(150):
        lines = [(rnd.choice(list(prods) + (["NOPE"] if rnd.random() < 0.03 else [])), rnd.choice([1, 2, 3, 5, 10, 0] if rnd.random() < 0.03 else [1, 2, 3, 5, 10])) for _ in range(rnd.randint(1, 6))]
        orders.append(order("ord-%03d" % rnd.randint(0, 400), rnd.choice(list(custs) + (["ghost"] if rnd.random() < 0.03 else [])), *lines))
    go({"tax_bp": 775, "customers": custs, "products": prods, "orders": orders})


main("e05-invoice")
