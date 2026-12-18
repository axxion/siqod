import json
import sys


def money(c):
    return "%d.%02d" % (c // 100, c % 100)


def half_up(n, d):
    return (2 * n + d) // (2 * d)


def invoice(order, customers, products, tax_bp):
    head = "INVOICE %s" % order.get("id", "")
    cid = order.get("customer", "")
    if cid not in customers:
        return head + "\nERROR: unknown customer " + cid, -1
    cust = customers[cid]
    pct = cust.get("discount_pct", 0)
    lines, subtotal, taxable = [], 0, 0
    for line in order.get("lines", []):
        sku, qty = line.get("sku", ""), line.get("qty", 0)
        if sku not in products:
            return head + "\nERROR: unknown sku " + sku, -1
        if qty <= 0:
            return head + "\nERROR: bad quantity for " + sku, -1
        prod = products[sku]
        total = qty * prod["price_cents"]
        lines.append("  %d x %s @ %s = %s" % (qty, prod["name"], money(prod["price_cents"]), money(total)))
        subtotal += total
        if prod.get("taxable", True):
            taxable += total
    if not lines:
        return head + "\nERROR: empty order", -1
    discount = half_up(subtotal * pct, 100)
    base = taxable - half_up(taxable * pct, 100)
    tax = half_up(base * tax_bp, 10000)
    total = subtotal - discount + tax
    out = [head, "Customer: " + cust.get("name", "")] + lines
    out.append("Subtotal: " + money(subtotal))
    out.append("Discount (%d%%): -%s" % (pct, money(discount)))
    out.append("Tax (%d.%02d%%): %s" % (tax_bp // 100, tax_bp % 100, money(tax)))
    out.append("Total: " + money(total))
    return "\n".join(out), total


def main():
    with open(sys.argv[1], encoding="utf-8") as f:
        root = json.load(f)
    good = bad = revenue = 0
    for order in sorted(root.get("orders", []), key=lambda o: o.get("id", "")):
        text, total = invoice(order, root.get("customers", {}), root.get("products", {}), root.get("tax_bp", 0))
        print(text)
        print()
        if total < 0:
            bad += 1
        else:
            good += 1
            revenue += total
    print("SUMMARY: %d ok, %d rejected, revenue %s" % (good, bad, money(revenue)))


main()
