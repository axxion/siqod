# Task 09: Pivot Table Aggregator

Read records from standard input. Each non-empty line has three whitespace-separated fields:

    ROW_KEY COL_KEY VALUE

where `ROW_KEY` and `COL_KEY` are non-empty ASCII strings without spaces, and `VALUE` is a signed integer. Multiple records with the same `(ROW_KEY, COL_KEY)` are summed.

Output a tab-separated (`\t`) pivot table:
- Header line: `KEY`, then all distinct `COL_KEY` values in ascending ASCII order, then `TOTAL`.
- One line per distinct `ROW_KEY` in ascending ASCII order: `ROW_KEY`, then the summed integer for each column (0 if absent), then the row sum.
- Final line: `TOTAL`, then the sum of each column, then the grand total.

If there are no records, print `EMPTY`.

Every cell, row total, column total and the grand total fit in a signed 64-bit integer.
