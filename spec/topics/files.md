# Topic: files (std.fs, user directories)

```siqod
fn save(slot:Int,data:Bytes)->Res[(),fs.Err]!fs!env{
    let dir=env.data_dir("my-game")?
    fs.write_atomic("{dir}/slot{slot}.sav",data)
}
```

```siqod
fn header_and_tail(path:Str)->Res[Bytes,fs.Err]!fs{
let f=fs.open(path)?
let head=f.read_exact_at(0,4)?
let tail=f.read_at(f.len()?-16,16)?
let _closed=f.close()
ok(head.plus(tail))
}
```

- `read_text` fails on a file that is not valid UTF-8 (`read_bytes` reads any).
- Paths use `/` on every platform. `read_text`, `read_bytes`, `write_text`, `write_bytes`, `append_text`, `exists`, `remove` (a file or an empty directory), `create_dir` (with parents), `list_dir` (sorted names); errors are `fs.Err` (`NotFound(path)`, `Denied(path)`, `Exists(path)`, `Other(path, why)`).
- `fs.rename(from, to)` moves a file or directory and replaces a file at `to`: one step of the system on one volume (`rename(2)`, `MoveFileExW` with replace and write-through), so a reader sees the old file or the new, never half.
- `fs.write_atomic(path, bytes)` (and `write_text_atomic`) writes a new file `.NAME.TIME.tmp` beside the target (made with an exclusive create: a name that is there, a planted symbolic link included, is never opened, the next name is tried, 100 tries then an `Err`), flushes it to the disk (`fsync`; the directory too where the system allows; in the interpreter no handles, so a plain write to a name found unused) and renames it over: a program that stops after the temporary file leaves the old file whole and a stray `.NAME.TIME.tmp`. The temporary file is created with mode 0600 (not 0666 less the umask) and gets, before the rename, the permission bits (0777 part) of the file it replaces, or 0644 when there is none; so a secret never shows group-writable and a 0600 file stays 0600 (Linux and macOS, set on the open file; a file system that refuses the bits leaves it 0600; Windows and the interpreter keep the inherited ACL and do nothing). On a target with no rename (some embedded ones) it writes directly.
- `fs.copy(from, to)` copies one file. `fs.metadata(path)->Res[fs.Meta, fs.Err]` is `fs.Meta { size, is_dir, modified: Opt[Int] }` (`modified` is milliseconds since 1970; `none` in the interpreter). `fs.remove_dir(path)` removes a directory and everything in it (a link to a directory is followed: call it on trees you made). `fs.is_link(path)` is whether the last name is a symbolic link (a junction on Windows), which it does not follow (`NotFound` for a name that is not there; the interpreter cannot tell, a memory file system has no links).
- Open files, for what does not fit in memory or is read at one place: `fs.open(path)` (read), `fs.create(path)` (write, emptied), `fs.open_with(path, fs.OpenOptions{read, write, append, create, truncate, create_new})` (all six `Bool`s; a directory is `Other(path, "is a directory")`). A `fs.File` (copies are the same open file; `!fs`) has `len()`, `read(n)` (from the position, up to `n`, empty at the end), `read_exact(n)` (`Other(path, "unexpected end of file")`), `read_to_end()`, `read_at(offset, n)` and `read_exact_at` (the position stays; tasks on several threads may call it together: `pread`), `seek(fs.Seek.Start(n) | Current(d) | End(d))` (gives the position; before the start fails, past the end is fine), `position()`, `write(bytes)` and `write_text` (all of it, at the position), `write_at(offset, bytes)` (zeros fill a gap; a hole where the system has them, so a 5 GiB file costs nothing; not on `append`, whose writes go to the end), `set_len(n)`, `flush()` (a `File` has no buffer), `sync()` (`fsync`), `close()` (all copies; a second one does nothing; there is no closing when the last copy goes, so `close` it or write `with f { }`). Offsets are `Int`: files over 4 GiB work. `fs.read_range(path, offset, n)` is one `read_at`.
- `fs.buf_reader(file)` takes 64 KiB at a time (`buf_reader_with(file, n)`) and has `read_line()` (`Opt[Str]`, no `
` or `
`), `lines()`, `read_until(byte)`, `read(n)`, `read_exact(n)`; `fs.buf_writer(file)` holds what is written until 64 KiB or `flush()`/`close()` (which say if the file took it; leaving a `with` block cannot). `fs.for_each_chunk(path, size, |bytes| ...)` and `fs.for_each_line(path, |line| ...)` never hold the whole file; `fs.copy` copies in pieces of 1 MiB and `crypto.sha256_file(path)` (`sha384_file`, `sha512_file`, `digest_file(alg, path)`) hashes in pieces: 500 MiB take 4 MiB.
- A `Bytes` is a value: `read_at` copies. There is no memory map: `read_at` costs the copy a view would (no borrowed view exists to give out), and a model file of any size is read at the places it needs.
- Open files are native only: `siq run` says `Other(path, "open files are not supported here ...")` (use `fs.memory()`, which has all of the above, to test), and `--target wasm` is `E0218` like the rest of `std.fs`. A dependency needs `fs` in `caps` (`E0214`).
- `with fs = fs.memory() { ... }` makes every `fs` call in the block work on a file system in memory (tests; `rename`, `metadata`, `remove_dir` included, `modified` is `some(0)`).
- `env.data_dir(app)`, `env.config_dir(app)`, `env.cache_dir(app)` give (and create) the user's directory for the program `app`: Windows `%APPDATA%/app`, `%APPDATA%/app/config`, `%LOCALAPPDATA%/app/cache`; macOS and iOS `~/Library/Application Support/app`, `.../app/config`, `~/Library/Caches/app`; Linux `$XDG_DATA_HOME/app` or `~/.local/share/app`, `$XDG_CONFIG_HOME/app` or `~/.config/app`, `$XDG_CACHE_HOME/app` or `~/.cache/app`. An `Err(fs.Err.Other(app, why))` says why there is none (no home, an Android app, the browser: use `std.web` storage).
- Not on `--target wasm` (E0218): files. Build for wasm without them and keep saves in `std.web` storage.
- A SQLite database file is read by `std.sqlite` (tables, indexes, rows; read only; `siq topic sqlite`); `sqlite.from_bytes` works on bytes with no file, also on `--target wasm`.
- `proc.run(program, args) -> Res[Int, Str] !proc` starts a program, waits and gives its exit status; the child shares this program's input, output and error. To read what a tool prints, feed it input, set its environment or directory or limit its time: `proc.command(program)...output()` (`siq topic process`). Native builds only (the interpreter and wasm answer `err`); a dependency needs `caps = [{ proc = ["git"] }]`.
