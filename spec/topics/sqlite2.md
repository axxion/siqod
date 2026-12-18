# Topic: sqlite2

The rest of `std.sqlite`: a database that stays in its file, the pager, and the writer (rows, indexes, constraints). `siq topic sqlite` has the reader.

## A database in its file: `open_file`

`sqlite.open(path)` and `from_bytes` hold the whole file, so a database larger than memory cannot be opened. `sqlite.open_file(path)` (or `open_file_with(path, cache_pages)`, `!fs`) reads page 1 and the schema, keeps the file open and answers `FileDb`, whose `mut self` methods `scan`, `scan_with_rowid`, `lookup`, `lookup_key`, `index_range`, `index_rows` are those of `Db` with the same results and the same errors, reading only the pages a walk needs through a cache of the most recent pages (8 MiB, or `cache_pages`; the oldest goes first). `f.db` is the `Db` (header fields, `tables`, `indexes`) with no page in it; `page_reads()` and `cached_pages()` count; `close()`. The same checks as `open`. Real files run under `siq run` (it builds the program; the interpreter of `siq test` has no open files), but `open_file` works over `fs.memory()` on both. `sqlite.sql` reads a `Db` in memory, not a `FileDb`. A 310 MiB database: 2,000 lookups and an index range run in under 25 MiB; `scan` builds the whole result list (1.3 GiB), `scan_each` does not:

```siqod
use std.sqlite

fn total(path: Str) -> Res[Int, sqlite.Err] {
    var f = sqlite.open_file(path)?
    var sum = 0
    let n = f.scan_each("t", |row| {   // or scan_each_with_rowid("t", |rowid, row| ...)
        match row[1] {
            Int(v) => { sum += v }
            _ => {}
        }
        true                           // false stops the scan (not an error)
    })?                                // n: the rows given; Db has scan_each too, and it is pure
    ok(sum + n)
}
```

`each` is called once per row in b-tree order and the row is forgotten after it, so the memory of a scan is the page cache and one row (1,250,000 rows in 20 MiB peak; the list form: 1,300 MiB). `each` may use any effect (`[g]`) but must not touch the `FileDb`.

Design: the reader is one code for both: its page functions take the source of pages as a closure `|Int| -> Res[Bytes, sqlite.Err] !e`, never called for `from_bytes` (pure), `!fs` for a file.

## The pager: writing whole pages

`sqlite.pager_open(path, page_size)` (0: from the header) opens a database for writing (made when it is not there); a `path-journal` a crash left is rolled back first (pages are put back while their checksums hold, the file is cut to its old size and synced, the journal deleted). `begin`, `write_page(n, bytes)`, `truncate(pages)`, `read_page(n)`, `commit`, `rollback`, `close`, all `!fs`. `commit` sets the change counter (24), version-valid-for (92) and size (28) of page 1 when it has the SQLite header. Order: journal body, sync, `sync_dir`, patch the count, sync, database pages, sync, delete the journal, `sync_dir`; pages that share a sector with a changed page are journaled (`with_sector`). After any failed call that touched the disk every later call is `Io` until the database is opened again. A power cut leaves the file as before or as after, never a mix (1,000 random plans, five broken orders caught). No locks (one writer, by contract). WAL databases, a super-journal, TRUNCATE and PERSIST modes are refused or not written.


## The writer: inserting, deleting and changing rows, with their indexes

```siqod
use std.sqlite

fn add(path: Str) -> Res[(), sqlite.Err] {
    var p = sqlite.pager_open(path, 0)?
    let id = p.insert_row("t", [sqlite.Value.Null, sqlite.Value.Text("a"), sqlite.Value.Int(7)])?
    print(id)
    p.begin()?
    let _a = p.insert_record(2, none, [sqlite.Value.Null, sqlite.Value.Text("b"), sqlite.Value.Null])?
    let _b = p.insert_row("t", [sqlite.Value.Int(40), sqlite.Value.Text("c"), sqlite.Value.Real(1.5)])?
    p.commit()?
    p.close()
}
```

Both calls are on the pager and `!fs`; without `begin` an insert is a transaction of its own (committed, or rolled back on an error), inside one it joins it, and a refused insert changes nothing of it (the pages are built in memory and given to `write_page` only when the insert has worked).

- `insert_row(table, row)`: one value per column in order; an `INTEGER PRIMARY KEY` column gives the rowid (`Null`: the largest plus one) and is stored as `Null`. The affinity of each column is applied (text `'5'` into an INTEGER column is stored as 5). Answers the rowid (0 for a table WITHOUT ROWID). Indexes, constraints and refusals: see the bullet on indexes below. `schema()` is the `Db` as the transaction sees it.
- `insert_record(root, rowid, values)`: the same by root page (page 1 is the schema table); `Opt` rowid, `none` for the next. A rowid that is there is `Err(Constraint)`; the largest rowid in use with `none` is `BadArgument`. `encode_record(values, schema_format)` is the record (smallest integer type, 0 and 1 as types 8 and 9 when the schema format is 4, NaN as NULL).
- A cell keeps up to X = usable-35 bytes in the page; more goes to overflow pages (the local size K or M as file format 1.6). A full page splits into as many pages as it needs (a cell at the end of a full leaf gets a page of its own), up to the root, which keeps its number. Pages come from the free list (a leaf of the first trunk is taken without being read; a trunk with no leaves is itself the page), then the file grows; the page that holds the lock byte (offset 1073741824) is never used (`with_pending_byte` moves it for tests). Pages are laid out whole (no free blocks, no fragments), which SQLite accepts.
- Refused: a database with auto-vacuum or incremental vacuum, UTF-16 text, WAL; a damaged page is `Corrupt`, never a trap. `Err.Constraint` is new.
- `delete_record(root, rowid)` / `delete_row(table, rowid)` answer whether the row was there (no row: nothing changes). The overflow pages go to the free list (a leaf of the first trunk while it has fewer than usable/4-8 entries, else the page becomes a new trunk in front), the cell leaves its leaf; a leaf left with no cell is freed and its cell leaves the parent, up to the root, which then is an empty leaf; a root left with one child and no cell takes the child's cells when they fit. Merging: a leaf left less than a third full is joined with a neighbour under the same parent when both fit one page (the right page is freed). SQLite refuses an interior page below the root that has no cell, so an interior page left with one child is joined to a neighbour the same way (or takes a cell from it), up to the root. 100,000 rows, 90 percent deleted: 193 pages in use (SQLite 212; the file does not shrink).
- `update_record(root, rowid, new_rowid, values)` / `update_row(table, rowid, row)`: the same rowid replaces the cell in its leaf (old overflow pages freed, new ones taken, the leaf splits when the cell no longer fits); another rowid is a delete and an insert (`Constraint` when it is in use, nothing changes). In `update_row` the `INTEGER PRIMARY KEY` value is the new rowid and `Null` keeps it.
- Indexes and constraints: `insert_row`, `delete_row` and `update_row` keep every index of the table (UNIQUE and PRIMARY KEY ones, `CREATE INDEX`, composite, DESC, COLLATE NOCASE or RTRIM, on the rowid column) in step with the table in one `Wx`, so a refused row changes not a byte, in a transaction of its own or inside `begin`. `Err(Constraint)`: a NULL in a NOT NULL column, a rowid in use, a UNIQUE key in use (a key with a NULL never clashes, and an update does not clash with its own old key). A table WITHOUT ROWID (an index tree of its rows) is written by key: `insert_row` (answers 0), `delete_key(table, key)`, `update_key(table, key, row)`. Index pages are types 2 and 10; a cell keeps up to X = (usable-12)*64/255-23 bytes. An interior entry is in no leaf, so a split moves the middle entry up, a delete there takes the last entry of the left subtree, and a page left with no cell joins a neighbour and the entry between them. `Unsupported` before the file is touched: a virtual table, a trigger, CHECK, a foreign key, a generated column, AUTOINCREMENT, ON CONFLICT, STRICT, a partial or expression index, a collation other than BINARY, NOCASE, RTRIM, a DESC key or a COLLATE in a constraint, a repeated constraint. `insert_record` and the other `_record` calls stay below all this (no index, no check, no affinity).
- Checked: tables against a model (100 seeds of 10,000 operations, natively; every payload edge, a free list, the lock page at 20) and 50 index schemas of 600 operations in transactions that commit or roll back (every refusal predicted, entries in the model's order, a whole-file audit after each commit); `integrity_check` and a dump (indexes via INDEXED BY) equal the reader's on exports, SQLite writes into them and the writer takes them back; range deletes of 3- and 4-level trees; crash plans cut at every sync (394,000 cuts); the writer's faults each found; damaged files never trap; `siq fuzz` block `sqlite_write`.
