# Topic: files (std.fs, user directories)

```siqod
fn save(slot:Int,data:Bytes)->Res[(),fs.Err]!fs!env{
    let dir=env.data_dir("my-game")?
    fs.write_atomic("{dir}/slot{slot}.sav",data)
}
```

- `read_text` fails on a file that is not valid UTF-8 (`read_bytes` reads any).
- Paths use `/` on every platform. `read_text`, `read_bytes`, `write_text`, `write_bytes`, `append_text`, `exists`, `remove` (a file or an empty directory), `create_dir` (with parents), `list_dir` (sorted names); errors are `fs.Err` (`NotFound(path)`, `Denied(path)`, `Exists(path)`, `Other(path, why)`).
- `fs.rename(from, to)` moves a file or directory and replaces a file at `to`: one step of the system on one volume (`rename(2)`, `MoveFileExW` with replace and write-through), so a reader sees the old file or the new, never half.
- `fs.write_atomic(path, bytes)` (and `write_text_atomic`) writes `path.tmp` beside the target, flushes it to the disk (`fsync`; in the interpreter no flush) and renames it over: a program that stops after the temporary file leaves the old file whole (the stray `path.tmp` is overwritten by the next call). On a target with no rename (some embedded ones) it writes directly.
- `fs.copy(from, to)` copies one file. `fs.metadata(path)->Res[fs.Meta, fs.Err]` is `fs.Meta { size, is_dir, modified: Opt[Int] }` (`modified` is milliseconds since 1970; `none` in the interpreter). `fs.remove_dir(path)` removes a directory and everything in it (a link to a directory is followed: call it on trees you made). `fs.is_link(path)` is whether the last name is a symbolic link (a junction on Windows), which it does not follow (`NotFound` for a name that is not there; the interpreter cannot tell, a memory file system has no links).
- `with fs = fs.memory() { ... }` makes every `fs` call in the block work on a file system in memory (tests; `rename`, `metadata`, `remove_dir` included, `modified` is `some(0)`).
- `env.data_dir(app)`, `env.config_dir(app)`, `env.cache_dir(app)` give (and create) the user's directory for the program `app`: Windows `%APPDATA%/app`, `%APPDATA%/app/config`, `%LOCALAPPDATA%/app/cache`; macOS and iOS `~/Library/Application Support/app`, `.../app/config`, `~/Library/Caches/app`; Linux `$XDG_DATA_HOME/app` or `~/.local/share/app`, `$XDG_CONFIG_HOME/app` or `~/.config/app`, `$XDG_CACHE_HOME/app` or `~/.cache/app`. An `Err(fs.Err.Other(app, why))` says why there is none (no home, an Android app, the browser: use `std.web` storage).
- Not on `--target wasm` (E0218): files. Build for wasm without them and keep saves in `std.web` storage.
- A SQLite database file is read by `std.sqlite` (tables, indexes, rows; read only; `siq topic sqlite`); `sqlite.from_bytes` works on bytes with no file, also on `--target wasm`.
- `proc.run(program, args) -> Res[Int, Str] !proc` starts a program, waits and gives its exit status; the child shares this program's input, output and error. To read what a tool prints, feed it input, set its environment or directory or limit its time: `proc.command(program)...output()` (`siq topic process`). Native builds only (the interpreter and wasm answer `err`); a dependency needs `caps = [{ proc = ["git"] }]`.
