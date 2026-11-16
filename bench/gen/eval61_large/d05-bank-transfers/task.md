# Concurrent bank transfers

Write a program that applies a file of transfers to a set of accounts using several concurrent workers and shared mutable state, with an outcome that does not depend on how the workers interleave.

Start: `PROGRAM ACCOUNTS_FILE TRANSFERS_FILE WORKERS` (absolute paths; `WORKERS` >= 1). Standard library only.

`ACCOUNTS_FILE`: lines `NAME BALANCE` (non-negative integers, unique names). `TRANSFERS_FILE`: lines `FROM TO AMOUNT`; blank lines are skipped but count in the 1-based line numbers.

The rule that makes the result deterministic: a transfer is accepted when `AMOUNT` is at most the opening balance of `FROM` minus the amounts of the earlier accepted transfers out of `FROM` (file order). Money received during the run is not available for spending in the run. Credits to the receiver are added to the shared state by whichever worker handles the transfer; the transfers out of one account are handled in file order by one worker at a time, and different accounts' transfers run concurrently.

Rejections, checked in this order: not exactly three fields, or `AMOUNT` not a positive integer: `invalid line`; `FROM` equals `TO`: `same account`; `FROM` not in the accounts file, or else `TO` not: `unknown account NAME`; not enough funds: `insufficient funds`.

Output on standard output:
1. `rejected: line N REASON` for each rejected transfer, by line number ascending;
2. `NAME FINAL` for every account, sorted by name (byte order), final = opening - accepted out + accepted in;
3. `total=SUM transfers=ACCEPTED rejected=R`, where `SUM` is the sum of the final balances (it equals the opening sum).

Files: one program (entry point `main`).
