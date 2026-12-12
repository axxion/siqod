# Topic: sqlite2

The rest of `std.sqlite`: a database that stays in its file, the pager, and the table writer (insert, delete, update). `siq topic sqlite` has the reader.

## A database in its file: `open_file`

`sqlite.open(path)` and `from_bytes` hold the whole file, so a database larger than memory cannot be opened. `sqlite.open_file(path)` (or `open_file_with(path, cache_pages)`, `!fs`) reads page 1 and the schema, keeps the file open and answers `FileDb`, whose `mut self` methods `scan`, `scan_with_rowid`, `lookup`, `lookup_key`, `index_range`, `index_rows` are those of `Db` with the same results and the same errors, reading only the pages a walk needs through a cache of the most recent pages (8 MiB, or `cache_pages`; the oldest goes first). `f.db` is the `Db` (header fields, `tables`, `indexes`) with no page in it; `page_reads()` and `cached_pages()` count; `close()`. The same checks as `open` (a hot journal is `HotJournal`, a committed log is `Wal`). Real files need a native build (the interpreter has no open files), but `open_file` works over `fs.memory()` on both. `sqlite.sql` reads a `Db` in memory, not a `FileDb`. A 310 MiB database: 2,000 lookups and an index range with its rows run in under 25 MiB; `scan` builds the whole result list (1.3 GiB for a 310 MiB file); `scan_each` does not:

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

`each` is called once per row in b-tree order and the row is forgotten after it, so the memory of a scan is the page cache (default 8 MiB) and one row: all 1,250,000 rows of the 310 MiB file in 20 MiB peak (the list form: 1,300 MiB), 75,190 page reads. `each` may use any effect its type has (`[g]` effect variable) but must not touch the `FileDb`.

Design: the reader is one code for both. Its page functions take the source of pages as a closure `|Int| -> Res[Bytes, sqlite.Err] !e` (an effect variable), so for `from_bytes` the source is never called and the reader is pure, and for a file it is `!fs`. The cache lives in the scan state; `FileDb` owns it and the file.

## The pager: writing whole pages

`sqlite.pager_open(path, page_size)` (0: from the header) opens a database for writing (made when it is not there); a `path-journal` a crash left is rolled back first (pages are put back while their checksums hold, a torn tail ends it, a count of -1 reads to the end, several headers are read, the file is cut to its old size, synced, the journal deleted and the directory synced). `begin`, `write_page(n, bytes)`, `truncate(pages)`, `read_page(n)`, `commit`, `rollback`, `close`, all `!fs`; no b-tree yet. `commit` sets the change counter (24), version-valid-for (92) and size (28) of page 1 when it has the SQLite header. Order: journal body, sync, `sync_dir`, patch the count, sync, database pages, sync, delete the journal, `sync_dir`; pages that share a sector with a changed page are journaled (`with_sector`). After any failed call that touched the disk every later call is `Io` until the database is opened again. A power cut leaves the file as before or as after, never a mix (tested: 1,000 random plans cut at every sync and at random places, five broken orders caught, Python opens every cut). No locks: a commit finding a journal gets `Io`, but opening a database during another writer's commit rolls that journal back (one writer, by contract). WAL databases, a super-journal, TRUNCATE and PERSIST modes are refused or not written.


## The table writer: inserting, deleting and changing rows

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

- `insert_row(table, row)`: one value per column in order; an `INTEGER PRIMARY KEY` column gives the rowid (`Null`: the largest plus one) and is stored as `Null`. Values are stored as given: no affinity, default, NOT NULL or CHECK yet. A table with an index (a UNIQUE or a PRIMARY KEY that is not the rowid makes one), WITHOUT ROWID, virtual, with a generated column or AUTOINCREMENT is `Unsupported` (index and constraint work is not done). `schema()` is the `Db` as the transaction sees it.
- `insert_record(root, rowid, values)`: the same by root page (page 1 is the schema table); `Opt` rowid, `none` for the next. A rowid that is there is `Err(Constraint)`; the largest rowid in use with `none` is `BadArgument`. `encode_record(values, schema_format)` is the record (smallest integer type, 0 and 1 as types 8 and 9 when the schema format is 4, NaN as NULL).
- A cell keeps up to X = usable-35 bytes in the page; more goes to overflow pages (the local size K or M as file format 1.6). A full page splits into as many pages as it needs (a cell at the end of a full leaf gets a page of its own), up to the root, which keeps its number. Pages come from the free list (a leaf of the first trunk is taken without being read; a trunk with no leaves is itself the page), then the file grows; the page that holds the lock byte (offset 1073741824) is never used (`with_pending_byte` moves it for tests). Pages are laid out whole (no free blocks, no fragments), which SQLite accepts.
- Refused: a database with auto-vacuum or incremental vacuum, UTF-16 text, WAL; a damaged page is `Corrupt`, never a trap. `Err.Constraint` is new.
- `delete_record(root, rowid)` / `delete_row(table, rowid)` answer whether the row was there (no row: nothing changes). The overflow pages go to the free list (a leaf of the first trunk while it has fewer than usable/4-8 entries, else the page becomes a new trunk in front), the cell leaves its leaf; a leaf left with no cell is freed and its cell leaves the parent, up to the root, which then is an empty leaf; a root left with one child and no cell takes the child's cells when they fit. Merging: a leaf left less than a third full is joined with a neighbour under the same parent when both fit one page (the right page is freed). SQLite refuses an interior page below the root that has no cell, so an interior page left with one child is joined to a neighbour the same way (or takes a cell from it), up to the root. 100,000 rows, 90 percent deleted: 193 pages in use (SQLite 212, 1,727 in the file, which does not shrink); without the merge 1,727.
- `update_record(root, rowid, new_rowid, values)` / `update_row(table, rowid, row)`: the same rowid replaces the cell in its leaf (old overflow pages freed, new ones taken, the leaf splits when the cell no longer fits); another rowid is a delete and an insert (`Constraint` when it is in use, nothing changes). In `update_row` the `INTEGER PRIMARY KEY` value is the new rowid and `Null` keeps it. Pages are always laid out whole, so there is no free-block or fragment bookkeeping to defragment.
- Checked: new databases of four page sizes against a model (100 seeds of 10,000 inserts, and 100 seeds of 10,000 operations with 30 percent deletes and 30 percent updates: 222,262 commits, natively, every payload edge, a free list, the lock page at page 20); a check of the whole file written in Siqod (every page in one place, leaves at one depth, no interior page with one child); Python `integrity_check` on the files, on exports every 400th commit and on 120 states of range deletes, and SQLite writing into them; crash plans cut at every sync and at random places: 1,500 over inserts (237,000 cuts) and 1,000 over the mix (157,020 cuts), five faults of the commit and nine of the writer each found; `siq fuzz` block `sqlite_write` (321,000 inputs, deletes and updates included).
