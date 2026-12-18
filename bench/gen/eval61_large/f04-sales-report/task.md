# Repair: sales report

The program reads a CSV file of sales (path as its only argument) and prints a report. The CSV is parsed by the program itself.

Input: a header line, then rows `date,region,product,qty,unit_price`. Fields may be quoted with `"`, a quote inside is doubled, commas inside quotes are text; lines may end in `\r\n`; the last line may have no newline. A row is skipped (and counted) unless it has 5 fields, a 10-character date, an integer `qty` > 0, and a price of digits with at most 2 decimals (`12`, `12.5`, `12.05`). Blank lines are ignored. Money is kept in whole cents.

Output:
```
rows: N (skipped S)
revenue: D.CC                         total of qty*price
-- regions --                         by name: "NAME: N orders, revenue D.CC, avg D.CC"
-- months --                          by YYYY-MM: "2024-01: D.CC"
-- top products --                    the 3 largest by revenue, ties by name: "1. NAME D.CC"
```
`avg` is the region's revenue divided by its number of rows, rounded half up to the cent. Amounts always show two digits after the point. An unreadable file prints `error: cannot read PATH`.

Files (modules): `rows`, `aggregate`, `format`, `main`.

Symptom: the full report is right for some inputs and wrong for others: certain averages are one cent off, some product names lose characters, and data seems to go missing for some files.

Fix the program so that it passes all the tests; the failing test output is given. Change as little as needed.
