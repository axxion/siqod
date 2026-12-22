# Task 13: Double-Entry Accounting Ledger (Multi-Module)

Structure your solution into two modules in separate files according to the language's convention:
- `ledger`: holds the ledger state and executes account operations.
- `main`: reads commands from standard input, invokes `ledger`, and prints responses.

Commands (one per non-empty line, amounts are integers in cents and may be zero or negative):
- `OPEN <acct>`: create account with balance 0 and status active. If already exists, print `ERR:EXISTS`, else `OK`.
- `DEPOSIT <acct> <amt>`: add `<amt>` to `<acct>`. Check in this order: unknown account -> `ERR:UNKNOWN`, frozen account -> `ERR:FROZEN`, `amt <= 0` -> `ERR:AMOUNT`. On success print `OK`.
- `TRANSFER <from> <to> <amt>`: move `<amt>` from `<from>` to `<to>`. Check in order:
  1. `amt <= 0` or `from == to` -> `ERR:INVALID`
  2. either account missing -> `ERR:UNKNOWN`
  3. either account frozen -> `ERR:FROZEN`
  4. balance of `from` < `amt` -> `ERR:FUNDS`
  On success update both balances and print `OK`.
- `FREEZE <acct>` / `UNFREEZE <acct>`: set frozen flag. If unknown print `ERR:UNKNOWN`, else `OK`.
- `BALANCE <acct>`: print `<balance>` or `ERR:UNKNOWN`.
- `AUDIT`: print `TOTAL <sum>` followed by `<acct> <balance> <ACTIVE|FROZEN>` for every account sorted by ASCII account name.

Every balance and the total of all balances fit in a signed 64-bit integer.
