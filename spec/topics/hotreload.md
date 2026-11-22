# Topic: hotreload

Hot reload for art development (`siq topic arttools` is the rest of `siq art`): what changes while a program or a tool runs is picked up without a restart.

A model (or a person) edits a palette or a script and wants the picture again without a restart. `asset_fs.Watcher` is the library half: it names the **assets** whose files changed, and the caller bakes those again and no others.

```siqod run
pub fn main() !io !fs {
    with fs = fs.memory() {
        fs.write_text("art/anvil.txt", "iron").unwrap()
        fs.write_text("art/hut.txt", "felt").unwrap()
        var w = asset_fs.Watcher.new(100).with_deep(true).watch("anvil", "art/anvil.txt").watch("hut", "art/hut.txt")
        w.prime()
        print("start: {w.poll(0)}")
        fs.write_text("art/anvil.txt", "steel").unwrap()
        print("too early: {w.poll(50)}")
        print("at the interval: {w.poll(100)} {w.changed_files()}")
        fs.write_text("art/hut.txt", "wool").unwrap()
        fs.write_text("art/anvil.txt", "bronze").unwrap()
        print("both: {w.poll(200)}")
        fs.write_text("art/hut.txt", "wool").unwrap()
        print("same bytes: {w.poll(300)}")
        fs.remove("art/hut.txt").unwrap()
        print("removed: {w.poll(400)}")
    }
}
```

```output
start: []
too early: []
at the interval: ["anvil"] ["art/anvil.txt"]
both: ["anvil", "hut"]
same bytes: []
removed: ["hut"]
```

```
asset_fs.Watcher.new(every_ms)            .watch(name, path)   .watch_dir(name, dir, ".sq")   .with_deep(bool)
w.prime() !fs                             the state changes are measured against (call it once, before the first poll)
w.poll(now_ms) -> [name] !fs              the assets with a changed file, sorted, each once; [] before the interval has passed
w.poll_now() !fs !time                    poll(time.unix_millis())
w.changed_files() -> [path]               the files of the last look that found a change
asset_fs.digest_file(path) !fs            the SHA-256 of a file, for a part of a cache key
```

- **No loop in the library.** The caller polls: a frame loop adds its `dt` to a clock in milliseconds and calls `poll` every frame (nothing happens until `every_ms` have passed), a tool sleeps and calls it, a test passes numbers (a fake clock) and, with `fs.memory()`, a fake file system. Nothing runs in the background and nothing busy-waits.
- **Cheap when idle.** A look is one `fs.metadata` per file; the file is read and hashed (SHA-256) only when its size or modification time moved, and a file saved with the same bytes (a touch, an editor's rewrite) is **no change**. `with_deep(true)` hashes every file at every look, for a system whose times are coarse and for `fs.memory()` (its times are all 0). A file that is new, gone or back is a change; a directory (`watch_dir`) is every file under it with the extension, hidden names left out.
- **`examples/art/village_win`** reads `palette.txt` (the colours of the yurt, the anvil and the hearth: `ID RED GREEN BLUE` lines) and watches it four times a second. Save the file while the window runs and only the building whose colour changed is baked again (`Village.rebake_prop`; the walkers and the other buildings stay), the next frame shows it. A bad line is named in the title and the old colours stay. `village.exe --hidden --auto --frames 40 --edit-palette` rewrites the anvil's colour at frame 10 and prints `palette reloaded 1 building(s): anvil` (a test).
- **The bytes of the baked output do not change.** A rebake with the colours it already has gives the same background, and a village built with the new colours from the start is the same picture as one rebaked into them.

```
siq art shot [FILE.sq|DIR] ... --watch [--interval MS] [--max-runs N] [--for SECONDS] [--watch-file FILE]... [-- ARGS...]
```

`--watch` builds and runs the program as `shot` does, then looks every `--interval` milliseconds (default 300; `time.sleep` in between) at the `.sq` files under `src` of its package, its `siq.toml` and every `--watch-file`, and runs again when the **content** of one changed (a file saved with the same bytes is no change; new files count):

- a change to the **program's source** builds it first (a build that fails prints its errors and the watch goes on: save a fix and it tries again), then runs it. The salt of the cache is of the source, so that run bakes what that source makes again, and the PNG is rewritten;
- a change to a **`--watch-file`** (a palette, a table of materials the program reads: the program gets its name after `--`) only runs the executable again. When the program puts `asset_fs.digest_file(path)` (or `asset_fs.digest` of the text) among the parts of its key, the object is baked again and every other object keeps its container. `examples/art/shot_scene` does this with `--materials FILE` (lines `ID RED GREEN BLUE`, ids 1 to 9): `siq art shot src/shot_scene.sq --object anvil --out anvil.png --watch --watch-file mats.txt -- --materials mats.txt`;
- `--max-runs N` ends the watch after N runs (builds that failed count) and `--for SECONDS` after that long, each with the status of the last run (a test bounds the loop with them; with neither it runs until you stop it, and a Ctrl-C leaves `target/siq-art-shot` behind, which the next command overwrites). The executable is removed when the watch ends. `--watch-file`, `--max-runs` and `--for` without `--watch` are an error.
- The tool is built by an older pinned library that has no `fs.metadata`, so its own looks hash every file each time (a package's sources are some hundreds of kilobytes); the library's `Watcher` looks at size and time first.
