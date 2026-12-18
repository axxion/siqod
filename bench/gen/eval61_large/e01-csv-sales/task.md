# CSV sales report

Write a command-line program `PROGRAM SALES_CSV [N]` that reads a CSV file of sales and prints a report to standard output. `N` (default 3) is the number of top products.

The file is UTF-8, lines end in `\n` or `\r\n`, fields follow RFC 4180 quoting (a quoted field may hold commas and doubled quotes `""`). The first row is a header and is ignored. Blank lines are ignored and not counted. Columns:

`date,region,product,qty,unit_price`

A row is **valid** if it has exactly 5 fields, `date` is `YYYY-MM-DD` with month 01-12 and day 01-31, `region` and `product` are non-empty, `qty` is a positive integer (digits only), and `unit_price` is digits optionally followed by `.` and one or two digits (`12`, `12.5`, `12.50`). Every other row is skipped. Values are not trimmed.

The amount of a row is `qty * unit_price` in integer cents. Money prints as `D.CC` with no thousands separators (`1234.05`).

Output, exactly these lines:

```
REGION TOTALS
<one line per region, sorted by region name>
MONTH TOTALS
<one line per YYYY-MM, ascending>
TOP PRODUCTS
<at most N lines: products by total amount descending, ties by name ascending>
rows: <valid> ok, <skipped> skipped
```

A region or month line is the name left-aligned in 12 columns followed by the total right-aligned in 12 columns. A product line is `RANK. ` (rank from 1), the product left-aligned in 20 columns, then the total right-aligned in 12 columns. Names longer than the column are not cut. Sorting is by code point.

Only standard-library facilities may be used. The tests pass absolute file paths and compare standard output.
