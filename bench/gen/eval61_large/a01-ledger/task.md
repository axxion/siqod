# Account ledger

Write a program that replays a file of account commands and prints the final balances.

Run: `PROGRAM FILE` (one argument, the path of the command file). Standard library only.

Structure: three modules, each in its own file named by the language's convention: `parse` (turns one line into a command or an error message), `ledger` (the accounts and the rules), and `main` (reads the file, drives the other two, prints).

Commands, one per line, words separated by blanks (any amount of spaces or tabs, leading and trailing ignored). Blank lines and lines starting with `#` are skipped but still count in line numbers (the first line is line 1). Names are one or more lowercase ASCII letters; amounts are one or more ASCII digits (so `-5` or `x1` is a bad amount):

- `open NAME AMOUNT`: new account with that balance (0 is allowed)
- `deposit NAME AMOUNT`, `withdraw NAME AMOUNT`
- `transfer FROM TO AMOUNT`
- `close NAME`: removes an account whose balance is 0

A command that breaks a rule is ignored and printed at once as `line N: rejected: REASON`. Checks run in this order, the first failure wins:

1. `unknown command` (first word); `bad syntax` (wrong number of words); `bad name` (names left to right); `bad amount`
2. then by command: `open`: `account exists`. `deposit`, `withdraw`: `no such account`, `bad amount` (amount 0), `insufficient funds` (withdraw only). `transfer`: `no such account` (FROM, then TO), `bad amount` (0), `same account`, `insufficient funds`. `close`: `no such account`, `balance not zero`.

After the last line print every account as `NAME BALANCE`, sorted by name, then `total SUM`.

If the file cannot be read, print `cannot read PATH` and nothing else. Exit status is not checked.
