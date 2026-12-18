# Invoice generator

Write `PROGRAM ORDERS_JSON` that reads a JSON file and prints one invoice per order. The language's JSON library may be used.

```json
{"tax_bp": 825,
 "customers": {"c1": {"name": "Ann Lee", "discount_pct": 10}},
 "products": {"W1": {"name": "Widget", "price_cents": 1250, "taxable": true}},
 "orders": [{"id": "o-2", "customer": "c1", "lines": [{"sku": "W1", "qty": 2}]}]}
```

`tax_bp` is the tax rate in basis points (hundredths of a percent). `discount_pct` is a whole percent (default 0); `taxable` defaults to true. All amounts are integer cents.

Orders are processed sorted by `id` (code points, stable for equal ids). Money prints as `D.CC`. Rounding is half up on integers: `round(n/d) = (2*n + d) // (2*d)`.

For a valid order:

```
INVOICE o-2
Customer: Ann Lee
  2 x Widget @ 12.50 = 25.00
Subtotal: 25.00
Discount (10%): -2.50
Tax (8.25%): 1.86
Total: 24.36
```

- one line item per order line, in order: `  QTY x NAME @ PRICE = LINETOTAL`
- `subtotal` = sum of line totals; `discount = round(subtotal * pct / 100)`
- the tax base is the sum of the taxable line totals `T` minus `round(T * pct / 100)`; `tax = round(base * tax_bp / 10000)`
- `total = subtotal - discount + tax`; the tax rate prints with two decimals (`8.25%`, `7.00%`); the discount line always shows `-` (`-0.00` for no discount)

An order is **rejected** and prints only `INVOICE id` followed by one error line, the first that applies: `ERROR: unknown customer CID`; then, going through the lines in order, `ERROR: unknown sku SKU` or `ERROR: bad quantity for SKU` (qty below 1); `ERROR: empty order` when there are no lines.

Every invoice (or rejection) is followed by an empty line. After the last, print:

```
SUMMARY: <ok> ok, <rejected> rejected, revenue <sum of totals of valid orders>
```

Only the standard library may be used. The tests pass an absolute path and compare standard output.
