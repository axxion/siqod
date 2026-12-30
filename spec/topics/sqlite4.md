# Topic: sqlite4

The writer API of `std.sqlite` (`sqlite.sql` only reads a `SELECT`, `siq topic sql`; rows are written by the calls below): `open_rw`, a transaction scope, reads that see it, `Busy` and `Full`, and `Kv`, an ordered key-value store in an ordinary SQLite file. Under it are the pager (`siq topic sqlite2`) and the DDL (`siq topic sqlite3`); the limits are in `siq topic sqlite`.

```siqod
use std.fs
use std.sqlite

fn fill(db: sqlite.Rw) -> Res[(), sqlite.Err] {
    let kv = sqlite.kv(db)?
    let tx = db.begin()?
    with tx {                                  // left without commit (a `?` too): rolled back
        kv.put("a".to_bytes(), "1".to_bytes())?
        db.create_table("CREATE TABLE t(id INTEGER PRIMARY KEY, name TEXT)")?
        db.insert("t", [sqlite.Value.Null, sqlite.Value.Text("ann")])?
        tx.commit()?
    }
    ok(())
}
```

A new file, one value written and read back after reopening (`get` answers `Res[Opt[Bytes], sqlite.Err]`: the error of the file, then the absent key):

```siqod run
use std.fs
use std.sqlite

fn store() -> Res[(), sqlite.Err] {
    let db = sqlite.create_rw("app.db", 4096)?      // a new file; `open_rw` needs an existing one
    let kv = sqlite.kv(db)?
    let tx = db.begin()?
    with tx {
        kv.put("name".to_bytes(), "ann".to_bytes())?
        tx.commit()?
    }
    db.close()?
    let again = sqlite.open_rw("app.db")?
    match sqlite.kv(again)?.get("name".to_bytes())? {
        some(v) => print(v.text().unwrap_or("not UTF-8"))
        none => print("no such key")
    }
    again.close()
}

fn main() {
    with fs = fs.memory() {
        store().unwrap()
    }
}
```

```output
ann
```

## API (all `!fs`, errors are `sqlite.Err`)

```
sqlite.create_rw(path, page_size) -> Res[Rw, Err]    a new file          sqlite.open_rw(path) -> Res[Rw, Err]   an existing one
sqlite.rw(pager) -> Rw                               wrap a Pager (create, pager_open) with its test hooks
rw.begin() -> Res[Tx, Err]   tx.commit()   tx.rollback()   tx.open()    rw.commit()   rw.rollback()   rw.in_transaction()   rw.close()
rw.insert(table,row)->Int  update(table,rowid,row)->Bool  delete(table,rowid)->Bool  update_key  delete_key   (the calls of `sqlite2`)
rw.update_columns(table,rowid,[(name,value)])->Bool   only those columns change, the others keep their values: reads the row and updates it in the
        transaction in progress or one of its own (BadArgument for an unknown column or a WITHOUT ROWID table, nothing changes)
rw.create_table(sql)  create_index(sql)  drop_table(name)  drop_index(name)  ddl(sql)                         (`sqlite3`)
rw.schema() -> Res[Db, Err] (tables and columns, no pages)   rw.snapshot() -> Res[Db, Err] (a copy with the pages: `sqlite.sql` reads it)   rw.sql(text,params) -> Res[Rows, Err] (`sql` on a snapshot: costs the size of the database)
   lookup(table,rowid)  lookup_key(table,key)  scan(table)  key_range(table,lo,hi)  index_range(index,lo,hi)
sqlite.kv(rw) / sqlite.kv_named(rw, name) -> Res[Kv, Err]   kv.get(k) -> Opt[Bytes]  put(k,v)  put_all(pairs)  delete(k) -> Bool
        range(lo,hi) (lo <= key < hi)  from(lo)  all()  count()        keys compare as bytes, a shorter prefix first, the empty key first
```

## What it does

- A copy of a handle is the same database. Every call is a transaction of its own unless a `Tx` is open, and a refused call changes not a byte (inside a `Tx`, not a page the handle sees). `Tx` is a `Scope`: `with tx { }` rolls back on every way out unless `commit` ran; a scope that ends while a newer transaction is open leaves it alone, and a commit of an old `Tx` is `BadArgument`. Reads (`lookup`, `scan`, `Kv.get`) see the open transaction's own writes.
- `open_rw`: the file must exist (none is made) and have the SQLite header; a hot rollback journal of a crashed writer is rolled back first (a journal that was hot for `create` leaves an empty file: `Io`); a WAL database, auto-vacuum, UTF-16, reserved bytes or schema format below 4 is `Unsupported`.
- `Kv` is `kv(k BLOB PRIMARY KEY, v BLOB) WITHOUT ROWID` (any other table name: `kv_named`; a table of another shape is `Unsupported`), made on first use and read by any SQLite tool with `SELECT ... ORDER BY k`. `put` replaces, `put_all` is one transaction (a later pair of a key wins).
- `Busy`: another writer or reader holds a conflicting lock, or a journal is there when a transaction begins (a crash that was not rolled back: open the file again), or the file's size or change counter moved since this transaction began: nothing was written, the transaction stays open, `rollback` it (or call `commit` again). The file locks are stock SQLite's (`siq topic files`, byte-range locks): `begin` takes the reserved lock (one writer; readers go on), `commit` the pending and exclusive locks (readers that are in make it `Busy`), a read outside a transaction the shared lock for the call, opening a file with a hot journal rolls it back under the exclusive lock (a live writer's journal is `Busy`); so Python's `sqlite3` and a writer in Siqod can use one file, on Windows and Linux (macOS has no locks yet: there the old best effort stays). `Full`: a call needs a page past the limit (`pager.with_max_pages(n)`, else 4,294,967,294); nothing changed. A full disk is `Io` (portable error kinds are 9.252).
- A failed commit after the journal was made (a failed `sync`) kills the handle: every call answers `Io` until the file is opened again, which rolls the journal back.

## Checked

`src/rw.sq`, the model campaign `rwcamp` (60 runs of 400 units, Python reads every Nth file, SQLite writes into them and into files it made, the writer takes them back), the crash campaign `rwcrash` (300 plans cut at every sync, the five commit faults found through the handle), faults 26 to 29 of `with_writer_mutant`, `examples/store.sq` under 1,000 seeds of `siq test --sim`.
