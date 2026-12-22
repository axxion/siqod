# Topic: sqlite

`std.sqlite`: SQLite 3 database files, read and written (`use std.sqlite`). Pure Siqod, no C and no system library, the same answers on the interpreter, every native target and `wasm`. It reads the file format: header, b-trees of tables and indexes, overflow pages, records with every serial type, `sqlite_schema` and the columns of the CREATE text, UTF-8 and UTF-16 text. SQL on top of it is `sqlite.sql` (`siq topic sql`); here: scan a table, look up a rowid or a key, search an index, or filter with `sqlite.query`. A damaged or hostile file is an `Err`, never a trap or a loop. Writing is not SQL: `open_rw`, `rw.insert`, `update`, `update_columns`, `delete`, `Tx`, `Kv` (`siq topic sqlite4`).

```siqod
use std.sqlite

fn show(path: Str) -> Res[(), sqlite.Err] {
    let db = sqlite.open(path)?
    for t in db.tables {
        print("{t.name}: {t.columns.map(|c| c.name + " " + c.decl_type)}")
    }
    for row in db.scan("users")? {
        print(row)                       // [Int(1), Text("ann"), Real(1.5), Null]
    }
    print(db.lookup("users", 7)?.unwrap_or([]))   // Opt[List[Value]]
    let named = db.index_range("users_by_name", [sqlite.Value.Text("ann")], [sqlite.Value.Text("bob")])?
    let adults = sqlite.query(db, "users", "age", ">=", sqlite.Value.Int(18))?
    print("{named.len()} entries, {adults.len()} adults")
    ok(())
}
```

```siqod run
use std.sqlite

fn main() {
    print(sqlite.from_bytes(Bytes.of([1, 2, 3])).unwrap_err().text())
    let empty = sqlite.from_bytes(Bytes.of([])).unwrap()
    print("{empty.tables.len()} tables, {empty.page_count} pages")
    print(sqlite.compare(sqlite.Value.Int(2), sqlite.Value.Real(2.5)))
    print(sqlite.compare(sqlite.Value.Text("a"), sqlite.Value.Blob(Bytes.of([0]))))
}
```

```output
not an SQLite 3 database (the header says no)
0 tables, 0 pages
-1
-1
```

## API

```
sqlite.open(path) -> Res[Db, Err]!fs      sqlite.from_bytes(bytes) -> Res[Db, Err]      (nothing is copied)
Db fields:  page_size page_count reserved encoding("UTF-8" "UTF-16le" "UTF-16be") user_version application_id schema_cookie
            schema_format change_counter freelist_pages sqlite_version wal_mode  schema:List[Entry]  tables:List[Table]  indexes:List[Index]
db.table(name) -> Opt[Table]  db.index(name) -> Opt[Index]     names ignore case; sqlite_schema and sqlite_master are the schema's own table
db.scan(table) -> Res[List[List[Value]], Err]                  every row, in b-tree order (rowid, or primary key for WITHOUT ROWID)
db.scan_with_rowid(table) -> Res[List[(Int, List[Value])], Err]   the rowid is 0 for a table WITHOUT ROWID
db.lookup(table, rowid) -> Res[Opt[List[Value]], Err]          a rowid table;  db.lookup_key(table, key) -> same, a WITHOUT ROWID table
db.index_range(index, lo, hi) -> Res[List[List[Value]], Err]   entries whose first values lie in [lo, hi] (both included), index order
db.index_rows(index, lo, hi) -> Res[List[List[Value]], Err]    the table rows of those entries
sqlite.query(db, table, col, op, value) -> Res[List[List[Value]], Err]   op: = == != <> < <= > >=   col may be "rowid"
sqlite.compare(a, b) -> Int                                    SQLite's order (BINARY): NULL < numbers < text < blobs
Value: Null  Int(Int)  Real(Float)  Text(Str)  Blob(Bytes)   (Eq, Show; is_null as_int as_real as_text as_blob kind)
Err: NotSqlite Truncated Corrupt(Str) Wal HotJournal Unsupported(Str) NoTable(Str) NoIndex(Str) NoColumn(Str) BadArgument(Str) Io(Str) Sql(Str) Constraint(Str) Busy Full   e.text()
Table{name root sql columns without_rowid is_virtual rowid_column parsed}   Column{name decl_type affinity pk not_null hidden collation dflt}
Index{name table root sql columns unique auto plain}   Entry{kind name table root sql}   (the rows of sqlite_schema)
```

## What the values are

- A row is the columns in the order of the table. An `INTEGER PRIMARY KEY` column holds the rowid (the file stores NULL there); a column of REAL affinity reads an integer the file stores as `Real`; a row cut short by `ALTER TABLE ADD COLUMN` gets the column's literal `DEFAULT` (`Null` for an expression). A table WITHOUT ROWID is stored primary key first: `scan` puts the columns back in table order. Text is decoded from UTF-8, UTF-16le or UTF-16be; bytes that are not valid text become U+FFFD. `Column.pk` is the place in the primary key (0 for none), `hidden` is 2 for a virtual and 3 for a stored generated column, `decl_type` is the type as written (`VARCHAR(10)`), `affinity` is SQLite's.
- An index entry is the record of the index: the key values, then the rowid (for a table WITHOUT ROWID the primary key columns the key does not hold). `index_range([], [])` is the whole index; an empty bound is no bound. NULL is the lowest value, so a search up to a key also returns the NULL entries (SQL's `<=` would not). A search with a bound needs `Index.plain`: only plain columns, BINARY collation, ascending, no WHERE (automatic indexes of UNIQUE and PRIMARY KEY included); otherwise `Unsupported`. Text in a UTF-16 database is compared as its UTF-16 bytes, as SQLite does.
- `query` filters the scan with SQL's rules (a NULL is never equal or less); values compare in SQLite's order with no affinity conversion (`Int(5)` does not match `Text("5")`). `col = rowid` or the `INTEGER PRIMARY KEY` with `=` is one lookup in the b-tree; everything else reads the table.

## Limits and what is refused

- `open` and `from_bytes` only read. `open` looks at the files beside the database. The committed transactions of a `path-wal` are merged into what is read (frames after the last commit, a bad header and the log of an empty database file are nothing), neither file is written; `from_bytes_with_wal(db, wal)` does it from bytes. No lock is taken: a writer that moves them under `open` or a `FileDb` is `Err(Busy)` where it leaves a trace in the files (no substitute for SQLite's locks). A `path-journal` of more than 512 bytes that starts with the eight journal magic bytes is `Err(HotJournal)` (a writer died in a transaction: open it once with SQLite, or with the writer, to roll it back; a journal that names a super-journal counts as hot too); a leftover of `journal_mode=PERSIST` (zeroed header) or a journal of 512 bytes or less is not hot. `from_bytes` sees no other file. A file whose write version is above 2 reads when its read version is 1 or 2. A 0-byte file is an empty database.
- Not read: virtual tables (`Unsupported` on scan; the shadow tables of FTS and R-tree are tables and read), collations other than BINARY in `index_range`, DESC keys in a search (`lookup_key` on such a primary key reads the whole table), schema formats above 4.
- Never a trap: page numbers, cell offsets, payload sizes, serial types, overflow chains and varints are checked against the file; a walk touches each page at most once (a loop is `Corrupt`), a tree deeper than 20 levels is `Corrupt`, a size larger than the file is `Corrupt`. Page counts come from the header only when it agrees with the file (`Truncated` when the file is shorter).

## The writer's limits

One process at a time until the locks of 9.242 (a second handle's commit is noticed, `Busy`, when the file changed since the transaction began); the rollback journal only until WAL writes (9.243: a database in WAL mode is `Unsupported`); UTF-8, schema format 4, no auto-vacuum, no reserved bytes. Refused with `Unsupported` before a byte changes: triggers, CHECK, foreign keys, generated columns, AUTOINCREMENT, ON CONFLICT, STRICT, partial and expression indexes on rows, collations other than BINARY, NOCASE and RTRIM, views, ALTER, VACUUM (the lists are in `sqlite2` and `sqlite3`). A freed page is not given back to the file; `sqlite_stat1` rows stay.

## More

`siq topic sqlite2`: a database kept in its file (`open_file`), the pager and the table writer.

`siq topic sqlite3`: `create`, CREATE and DROP of tables and indexes.

`siq topic sqlite4`: `open_rw`, the transaction scope `Tx`, `Busy` and `Full`, and `Kv`.

## Checked

`compiler/tests/sqlite`: Python's `sqlite3` made the databases (page sizes 512 to 65536, trees of up to 6 levels, overflow chains with the payload at exactly each local-size limit, 1-byte to 9-byte varints, all serial types, UTF-16, WITHOUT ROWID, deleted rows and free pages, auto-vacuum, STRICT, generated columns (virtual ones computed), ADD COLUMN defaults, partial and expression indexes, collations, a WAL file) and read them back; `std.sqlite`'s dump of every database (header, schema, every row, lookups, every index entry, range probes) is the same as Python's. The same bytes come out on the interpreter, natively at 1, 2 and 8 threads, on wasm, on linux-arm64 and riscv64 under qemu. The fuzz block `sqlite` of `examples/fuzz/parsers.sq` (`siq fuzz`) and a sweep of single-byte changes and cuts of a database found no trap.
