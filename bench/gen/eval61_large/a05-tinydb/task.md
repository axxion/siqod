# Tiny SQL engine

Write an in-memory table engine that runs a script of SQL-like statements.

Run: `PROGRAM FILE` (the script path). Standard library only.

Structure: modules `schema` (column and value types, comparing values), `table` (rows: filter, update, delete, sort) and `query` (tokenizer, parser, executor), each in its own file by the language's convention, plus `main`.

One statement per line; blank lines and lines starting with `--` are skipped but count in line numbers. Keywords are UPPERCASE, identifiers start with a lowercase letter or `_`. Literals: integers (`12`, `-7`) and `'text'` (any characters but `'`). Tokens may be separated by any blanks; `( ) , * = != < <= > >=` need none.

- `CREATE TABLE t (a int, b text)`
- `INSERT INTO t VALUES (1, 'x')`
- `SELECT * | a, b | COUNT(*) FROM t [WHERE cond [AND cond]...] [ORDER BY col [DESC]]`
- `UPDATE t SET col = literal [WHERE ...]`, `DELETE FROM t [WHERE ...]`

A cond is `col OP literal`, OP one of `= != < <= > >=`. Ints compare numerically, text by bytes. ORDER BY is stable (ties keep insertion order, also with DESC).

Output: CREATE and INSERT print nothing. SELECT prints a header (column names joined by `|`, or `count`), one line per row (values joined by `|`, text raw, ints in decimal), then `(N rows)` (always "rows"; COUNT gives one row). UPDATE prints `updated N`, DELETE `deleted N`.

A failing statement changes nothing and prints `line L: error: MESSAGE`, then the script goes on. Checks in this order, first failure wins: `syntax error` (including bad tokens and leftover tokens); `table exists` / `no such table`; for INSERT `wrong number of values`, then `type mismatch in COL` (leftmost); for SELECT the listed columns, then WHERE conds left to right, then ORDER BY column; for UPDATE the SET column, its type, then WHERE; for DELETE the WHERE conds. A missing column is `no such column COL`, a literal of the wrong type `type mismatch in COL`.

If FILE cannot be read print `cannot read PATH`. Exit status is not checked.
