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

`--watch` builds and runs the program, then looks every `--interval` ms (default 300) at the `.sq` files under `src` of its package, its `siq.toml` and every `--watch-file`, and runs again when the **content** of one changed (the same bytes saved again: no change). A source change builds first (a failed build is printed and the watch goes on); a `--watch-file` change only runs the program, and a key with `asset_fs.digest_file(path)` in its parts bakes that object again (`examples/art/shot_scene --materials FILE`). `--max-runs N` and `--for SECONDS` end it with the status of the last run (a test bounds the loop so); the executable is removed. `siq topic arttools` has the rest.

## A game that changes while it runs (C14)

Two things change under a running game, and each has its own way. **Files** (a texture, a table, a string file, a colour) are read again under the same name, with no restart. **Code** builds again and the new program takes the old one's state.

```siqod run
pub fn main() !io !fs {
    with fs = fs.memory() {
        fs.write_text("color.txt", "40 80 160").unwrap()
        var live = asset_fs.Live.new(100).with_deep(true).add("color", "color.txt")
        live.load()
        print("v{live.version("color")}: {live.text("color").unwrap()}")
        print("start: {live.poll(0)}")
        fs.write_text("color.txt", "200 100 50").unwrap()
        print("early: {live.poll(50)}")
        print("later: {live.poll(100)} v{live.version("color")}: {live.text("color").unwrap()}")
    }
}
```

```output
v1: 40 80 160
start: []
early: []
later: ["color"] v2: 200 100 50
```

```
asset_fs.Live.new(every_ms).add(name, path).with_deep(b)    live.load() !fs     (once, before the first poll)
live.poll(now_ms) / live.poll_secs(dt) -> [name] !fs        the names whose file changed, read again; each one's version is one more
live.bytes(name) / live.text(name) -> Opt                   the content now (none: the file is not there); live.version(name) -> Int
asset_fs.Reload.open() !fs      r.restore[T]() -> Opt[T]    r.poll_secs(dt) -> Bool      r.keep(state)     r.hand_over(state) !proc
```

- **Files.** `Live` is a `Watcher` that keeps the bytes. The **name is the handle**: it is the same before and after a reload, so a sprite table or a menu that holds `"hero"` is not told. The game decodes again when `version(name)` is not the one it decoded (`png.decode`, a parser; a bad file keeps the old value and names the fault in the title). It is polled every frame with `dt`, and idle it costs one `fs.metadata` a file every `every_ms`. A save, a log or anything the game writes itself is not watched: it is the game's.
- **Code.** `siq run [FILE|DIR] --watch [--interval MS] [--max-runs N] [--for SECONDS] [--std DIR] [-- ARGS...]` builds the program **natively** (a window is native: the interpreter has none and cannot call C), runs it, and when it ends with the status **75** builds again and runs it again; 0 ends the loop (the player closed the game), a crash waits for the next change. A build that fails is printed and the tool waits for the next save; the old process had ended, so Windows holds no lock on the executable. The program writes the status with `asset_fs.Reload`: at its start `let back: Opt[State] = reload.restore()`, in the loop `if reload.poll_secs(dt) { reload.hand_over(state) }` (`keep` and end with 75). The tool writes a marker in `target/siq-reload` of the **working directory** before each run (run from the package directory), and `open` takes it (removes it); without one `Reload` is inactive: `poll` is false, `restore` is `none`, so the same program runs as it is. `restore` takes the state too: it goes on once.
- **The state must be a plain value:** `@derive(Json)` structs, lists, enums, text, numbers, `Opt`, `Map` of text. A window, a texture or a handle is made again after the restart (the files come from `Live`). When the new code adds a field the old JSON has not, `restore` is `none` and the game starts fresh: give the field the type `Opt`, or read `json.Value` and migrate by field name (`save.Store.with_json_migration` is the same idea for a save).
- **What does not happen:** no code is swapped inside a running native process (the build is one fixed executable; swapping it needs the game as a shared library, and only Android's `--lib` writes one today; a Windows DLL (export table, base relocations) and a Linux `.so` are follow-ups 5.12w1 and 5.12w2 in `docs/tasks.md`), so the window closes and opens again (a build and a start: about a second here for this example) and anything in flight (a connection, a sound) restarts. An edit in the middle of a frame is taken at the next 250 ms look.
- **`examples/hotreload`**: `src/app.sq` (the state, `color.txt` and `sprite.png` as `Live` files), `src/main.sq` (no window: the test), `src/win_main.sq` (the window; `siq build src/win_main.sq -o hotreload.exe`, edit the files while it runs, or `siq run src/win_main.sq --watch` to change the code too). `siq run --watch -- --frames 40 --edit-self --edit-color` rewrites a colour file and its own source and prints that it went on from frame 6.
