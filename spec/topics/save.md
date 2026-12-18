# Topic: save

`std.save`: save files for games. A save is a record (bytes, or JSON of any type that has a JSON form) kept in a named slot of a directory. The file is a versioned container with a SHA-256 over all of it, written with `fs.write_atomic` so it is never seen half written; the last intact file is kept as a backup, and `load` falls back to it when the main file is damaged; migrations carry an older save to the version of the program. The bytes are a function of the version, the payload and the format, so the same save is the same file on every target (Windows, Linux, macOS, wasm).

```siqod run
@derive(Eq, Show, Json)
struct Hero {
    name: Str
    level: Int
    gold: Int
}

fn demo() !io !fs {
    let s = save.Store.at("saves", 2)
        .with_json_migration(1, |v: json.Value| match v {
            json.Value.Fields(fs) => ok(json.Value.Fields(fs + [("gold", json.Value.Integer(0))]))
            _ => err("not an object")
        })
    // A save written by version 1 of the game: no gold yet.
    save.Store.at("saves", 1).save("slot1", "\{\"name\":\"Ada\",\"level\":3}".to_bytes()).unwrap()
    let h: Hero = s.load_json("slot1").unwrap()
    print("{h}")
    s.save_json("slot1", Hero { name: h.name, level: h.level + 1, gold: 50 }).unwrap()
    let l = s.load("slot1").unwrap()
    print("from v{l.from}, migrated {l.migrated}, backup {l.backup}")
    // The main file is damaged: the backup (the previous save) answers.
    fs.write_text("saves/slot1.sav", "oops").unwrap()
    let b = s.load("slot1").unwrap()
    print("backup {b.backup}: {b.problem}; {b.payload.text().unwrap()}")
}

fn main() !io !fs {
    with fs = fs.memory() {
        demo()
    }
}
```

```output
Hero { name: "Ada", level: 3, gold: 0 }
from v2, migrated false, backup false
backup true: 4 bytes is too short for a save; {"name":"Ada","level":3,"gold":0}
```

```
store     save.Store.at(dir, version)   save.Store.open(app, version) -> Res[Store, Err] (the data directory of the game: env.data_dir)   .with_compress(true)   .with_key(key)   .with_format(save.Format)
          .with_migration(from, |Bytes| -> Res[Bytes, Str])   .with_json_migration(from, |json.Value| -> Res[json.Value, Str])   (the step takes a payload of `from` to `from + 1`)
write     s.save(slot, bytes) -> Res[(), Err]   s.save_json(slot, x)   old main file intact: it becomes slot.bak first (a damaged one never replaces a good backup); then slot.sav is written atomically
read      s.load(slot) -> Res[Loaded {payload, from, migrated, backup, problem}, Err]   s.load_json[T](slot) -> Res[T, Err]   a main file missing or damaged: the backup is read (backup true, problem says why)
slots     s.slots() -> names   s.exists(slot)   s.info(slot) -> Info {slot, version, size, ok, backup, modified}   s.delete(slot)   s.path(slot)   s.backup_path(slot)   (names: 1 to 64 of A-Z a-z 0-9 _ -)
bytes     save.encode(format, version, payload) -> Res[Bytes, Err]   save.decode(format, bytes) -> Res[Decoded {version, payload}, Err]   save.verify(bytes) -> Res[version, Err]   (no key, no payload: structure and checksum)
format    save.Format.new().with_compress(true).with_key(save.key("secret", "mygame"))   compress: zlib, kept only when smaller   key: 32 bytes, ChaCha20-Poly1305
err       NotFound(slot)  BadSlot(name)  Corrupt(why)  Newer(file, program)  NoMigration(from)  Migration(from, why)  NeedKey  WrongKey  Bad(why)  Decode(why)  Io(why)
```

- Versions: a store has the version of the program. A file of a lower version is migrated step by step (`from`, `from + 1`, ...); a gap is `NoMigration(v)`, a refusal `Migration(v, why)`, a file of a higher version `Newer(file, program)` (older programs never rewrite what they do not understand). `Loaded.migrated` says the file is old: `save` it again to bring it up to date. Migrations run on every load; they do not write.
- Failures that fall back: a missing main file, a short or foreign file, a bad checksum. A wrong key, a newer version and a failed migration are errors at once (the backup would not do better). Both files damaged: `Corrupt` with both reasons; neither there: `NotFound`.
- The layout (little-endian): `"SQSV"`, format `1`, flags (bit 0 zlib, bit 1 sealed), two zero bytes, schema `u32`, raw length `u32`, body length `u32`, the body, SHA-256 of everything before. A sealed body is `nonce (12) | ciphertext | tag (16)`, the first 20 bytes are the authenticated data, the nonce is HMAC-SHA-256 of the header and the plain body (so equal saves are equal files, and a nonce is never reused for different data). The SHA-256 also detects a damaged sealed file without a key.
- A key in the program keeps a save from accidental edits and from a casual cheat; it does not stop one who reads the program. A file with no seal is read whatever key the store has.
- Where: `save.Store.open("mygame", 1)` is `%APPDATA%/mygame` on Windows, `~/Library/Application Support/mygame` on macOS, `$XDG_DATA_HOME/mygame` or `~/.local/share/mygame` on Linux (`siq topic files`). A browser has no files: keep `save.encode` bytes in `std.web` storage and `save.decode` them. The functions of a store have the effect `!fs`; `encode`, `decode` and `verify` are pure.
- Tested on the interpreter, natively (1, 2 and 8 threads) and on wasm (the container bytes), in memory and on the disk; the files are rebuilt and decoded by an independent Python (`compiler/tests/save/tools/golden_save.py`: hashlib, hmac, zlib, cryptography).
