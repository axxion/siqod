# Topic: sql

`sqlite.sql(db, text, params)` (`use std.sqlite`) runs one `SELECT` and nothing else (it is read-only: any other statement is an `Err`, nothing is written; rows are written with `rw.insert`, `update`, `update_columns` and `delete`, `siq topic sqlite4`) on a database the reader opened (`siq topic sqlite`). Pure Siqod, no C and no system library, the same answers on the interpreter, every native target and `wasm`. The values, their order and their conversions are SQLite's own; the answers were compared with Python's `sqlite3` on thousands of statements.

```siqod
use std.sqlite

fn report(path: Str) -> Res[(), sqlite.Err] {
    let db = sqlite.open(path)?
    let r = sqlite.sql(db, "SELECT dept, count(*) AS n, avg(salary) FROM emp WHERE hired >= ? GROUP BY dept HAVING n > 1 ORDER BY n DESC, dept LIMIT 5", [sqlite.Value.Text("2020-01-01")])?
    print(r.columns)                     // ["dept", "n", "avg(salary)"]
    for row in r.rows {
        print(row)                       // [Text("eng"), Int(12), Real(61250.5)]
    }
    print(sqlite.sql_indexes(db, "SELECT * FROM emp WHERE id = 7")?)   // ["rowid"]
    ok(())
}
```

```siqod run
use std.sqlite

fn main() {
    let db = sqlite.from_bytes(Bytes.of([])).unwrap()
    let r = sqlite.sql(db, "SELECT 7 / 2, 7.0 / 2, '5' + 1, 'a' || 1, 1 = 1.0, NULL IS NULL, round(2.5), substr('hello', 2, 3), 1 << 4, typeof(1 / 0)", []).unwrap()
    print(r.rows[0])
    let s = sqlite.sql(db, "WITH t(x) AS (VALUES (3), (1), (NULL), (2)) SELECT x, x * 2 FROM t ORDER BY x DESC", []).unwrap()
    print(s.rows)
    print(sqlite.sql(db, "SELECT 1 +", []).unwrap_err().text())
}
```

```output
[Int(3), Real(3.5), Int(6), Text("a1"), Int(1), Int(1), Real(3.0), Text("ell"), Int(16), Text("null")]
[[Int(3), Int(6)], [Int(2), Int(4)], [Int(1), Int(2)], [Null, Null]]
SQL error: incomplete input
```

## API

```
sqlite.sql(db, text, params) -> Res[Rows, Err]          Rows{columns: List[Str], rows: List[List[Value]]}
sqlite.sql_budget(db, text, params, steps)              the same with a limit of steps (`sql` allows 100,000,000)
sqlite.sql_indexes(db, text) -> Res[List[Str], Err]     the indexes the statement reads ("rowid" for a rowid search), before it runs
Err.Sql(Str): the text is not SQL, or names what is not there, or is a statement that is not done; Unsupported(Str): a table that cannot be read
```

`params` fill `?`, `?N` and `:name`/`@name`/`$name` (numbered in the order of first appearance); a parameter with no value is NULL. The names of the columns are what SQLite gives: the alias, the declared column name (`rowid` of a table with an `INTEGER PRIMARY KEY` is that column), else the text of the expression as written.

## What is read

- `SELECT [DISTINCT|ALL]`, `*`, `t.*`, aliases; `FROM` tables, views, `(subqueries)`, `WITH` names (not recursive), `VALUES`; `JOIN`, `INNER`, `LEFT [OUTER]`, `CROSS`, comma, `NATURAL`, `ON`, `USING`; `NOT INDEXED` and `INDEXED BY` are accepted; `WHERE`, `GROUP BY` (names, aliases, ordinals), `HAVING`, `UNION [ALL]`, `INTERSECT`, `EXCEPT`, `ORDER BY` (`ASC`, `DESC`, `NULLS FIRST|LAST`, `COLLATE`, ordinals, aliases), `LIMIT n [OFFSET m]` and `LIMIT m, n`.
- Subqueries: scalar, `IN (SELECT ..)`, `EXISTS`, correlated ones too; one with no part of the outer row in it runs once, before the statement.
- Expressions: literals (integers, reals, `0x` hex, text, `x'..'` blobs, `NULL`, `TRUE`), `+ - * / %`, `|| & | << >> ~`, comparisons, `AND OR NOT`, `IS [NOT] [DISTINCT FROM]`, `ISNULL`, `NOTNULL`, `IN (list)`, `BETWEEN`, `LIKE [ESCAPE]`, `GLOB`, `CASE`, `CAST`, `COLLATE` (`BINARY`, `NOCASE`, `RTRIM`), `rowid`, `oid`, `_rowid_`, `sqlite_schema`.
- Functions: `abs coalesce ifnull nullif iif min max length octet_length lower upper substr substring replace instr trim ltrim rtrim hex quote concat unicode char typeof round sign like glob likely unlikely likelihood`; aggregates `count sum total avg min max group_concat` (also `DISTINCT`, `count(*)`).
- Virtual generated columns are computed (`scan`, `lookup` and `sql` give them).

## The rules of SQLite that it follows

- Order: NULL, then numbers, then text, then blobs; `ORDER BY` puts NULL first (last for `DESC`); text compares by bytes (`NOCASE` folds ASCII letters, `RTRIM` ignores trailing spaces) with the collation of a column or of `COLLATE`.
- Comparing converts by the affinity of the two sides: a column of INTEGER, REAL or NUMERIC affinity makes the other side a number when it can be one; TEXT affinity makes a number text; a column with no type, a literal or a function result converts nothing (`'5' = 5` is false, `c = '5'` on an INTEGER column is true). `+c` and `c || ''` have no affinity, `CAST` has that of its type.
- Arithmetic reads text as a number (`'3abc' + 1` is 4), integers overflow into reals, `x / 0` and `x % 0` are NULL, `/` of two integers is an integer, `%` works on integers. A real is written with 15 digits (`1.0e+20`).
- Aggregates: `sum` of integers is an integer (an overflow is an Err), `avg` and `total` are reals, with Kahan summation as SQLite does; `max(x), id` takes the other columns from the row of the maximum; with `GROUP BY` the other columns come from the first row of the group; groups come out in key order.

## Indexes

A one-table select with `col = constant`, `<`, `<=`, `>`, `>=` or `BETWEEN` on the leading columns of a plain index (ordinary columns, BINARY, ascending, no `WHERE`: `Index.plain`), or on the rowid or `INTEGER PRIMARY KEY`, reads the index (`index_range`) instead of the table, and then applies the whole `WHERE`: the rows are those of a scan (checked for every operator and type against a scan with `NOT INDEXED`), in index order. The constant is converted by the affinity of the comparison first, and only a comparison that converts nothing but the constant is searched (a `TEXT` column against `CAST(10 AS INTEGER)` is scanned); a UTF-16 database is always scanned. Other statements read each table whole.

## Not done

`RIGHT` and `FULL JOIN`, `WITH RECURSIVE`, window functions and `FILTER`, row values, date and time functions, `printf`, JSON, math functions (`sqrt`, ..), `random`, `MATCH`/`REGEXP`, `->`, table-valued functions, virtual tables, every statement but `SELECT` (an Err). The text of a UTF-16 database compares as code points, not by its UTF-16 bytes (`index_range` does the latter). `quote` of a real that 15 digits do not give back is written as SQLite 3.49 writes it (3.45 has one digit less). A statement may take 100,000,000 steps (rows read from a table, joined, grouped, subqueries run; `sql_budget` sets another number), a join 4,000,000 rows, a text 100,000,000 bytes, an expression 1,000 levels: more is an Err.

## Checked

`compiler/tests/sqlite/sql`: three databases made by Python's `sqlite3` (a dozen tables with indexes, a view, collations, WITHOUT ROWID, generated columns, UTF-16) and 1,327 statements (hand-written and random: expressions over every affinity, aggregates, joins, subqueries, compounds, index searches), whose answers are Python's (SQLite 3.45 to 3.49: a newer one writes some reals as text differently, and the tests skip then); `tools/golden_sql.py` makes them, and the test makes two more random sets (seeds 20261207 and 77) each run. The same bytes come out on the interpreter, natively and on wasm. The fuzz block `sql_select` and a sweep of cut and changed statements and of damaged files found no trap.
