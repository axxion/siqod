# ledger

Transfers between two accounts with exact decimal money and contracts: the struct `Book` has an `invariant` (no account below zero) and `move_cash` has `requires` and `ensures`, which are checked when the program runs. Two properties try transfers with generated amounts.

    siq test
    siq run -- 10 2.50 < transfers.txt

The two arguments are the opening balances of A and B. Each line of the input is the account to take from (`A` or `B`) and an amount with at most two decimals. The first line that is malformed or would overdraw stops the run with its number.
