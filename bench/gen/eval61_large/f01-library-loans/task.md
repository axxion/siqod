# Repair: library loans

The program reads an item catalog and a log of events and prints a report. Started as `PROGRAM CATALOG EVENTS` (two file paths).

Catalog: lines `ID|TITLE|KIND`, kind `book`, `dvd` or `magazine`; other lines are ignored. Loan period: book 21 days, dvd 7, magazine 7. Fine per late day, in cents: book 10, dvd 100, magazine 5, at most 2500 per loan.

Events: one per line, `DATE ACTION MEMBER ITEM` (`CHECKOUT` or `RETURN`, ISO dates, whitespace separated; blank lines are skipped but count in line numbers). A return is late only after the due date (due date = checkout date + period). A member may hold at most 3 items. Errors, in order, as `LINE: MESSAGE`: `malformed event`, `unknown item`, `already on loan`, `limit reached`, `not on loan`, `wrong member`.

Output, always all sections:
```
-- errors --
-- on loan --      ID TITLE MEMBER due YYYY-MM-DD, by due date then ID
-- fines --        MEMBER D.CC, largest fine first, ties by member name, only fines > 0
-- totals --       checkouts N / returns N / late N
```
Unreadable input prints `error: cannot read input`.

Files (modules): `catalog`, `loans`, `fines`, `main`.

Symptom: many scenarios pass, but some fines are larger than the rules give, one member sometimes ends up with more items than the rules allow, and the list of items still on loan is not in the documented order.

Fix the program so that it passes all the tests; the failing test output is given. Change as little as needed.
