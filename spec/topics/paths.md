# Topic: paths

A name that comes from outside (a request, an archive, a save slot, a line of a file) must not leave the directory it is meant for. `fs.join_within(root, rel)` (`use std.fs`) joins it to `root` by the text alone, or says why not: `Err(fs.Err.Other(rel, "refused: ..."))`. It is the same on every system.

```siqod run
use std.fs

fn main() {
    for rel in ["images/a.png", "./a/../b", "a\\b", "C:x", "NUL.txt", "file.txt::$DATA", "file.txt.", "PROGRA~1"] {
        match fs.join_within("/srv/files", rel) {
            ok(path) => print("{rel} -> {path}")
            err(e) => print(e.text())
        }
    }
}
```

```output
images/a.png -> /srv/files/images/a.png
./a/../b: refused: a `..` segment
a\b: refused: a backslash (write `/`, on every system)
C:x: refused: a `:` (a drive or a stream of a file)
NUL.txt: refused: a Windows device name (`NUL.txt`)
file.txt::$DATA: refused: a `:` (a drive or a stream of a file)
file.txt.: refused: a segment that ends in a dot or a space (Windows drops it)
PROGRA~1: refused: a short form of a name (`~` and a digit), which Windows reads as another name
```

- Refused: an empty name or one over 4,096 bytes; a byte below 32 or 127, `\`, `:` and `< > " | ? *`; an absolute name (`/x`, `//host/share`); an empty segment (`a//b`, `a/`), a `..` segment, a segment over 255 bytes or ending in a dot or a space (Windows drops them, so `...` is `..` there); a Windows device (`CON PRN AUX NUL COM0` to `COM9`, `LPT0` to `LPT9`, `CONIN$ CONOUT$`, with an extension or not: `nul.txt`); a `~` and a digit (`PROGRA~1`, a short name); `..namedfork` (macOS: a hidden part of a file). A `.` segment is dropped.
- It decodes nothing: decode the request **once**, then ask. A name decoded twice (`%252e%252e`) is a `..` the second time. `%2e%2e` that is still in the name is six characters.
- `fs.join_within_real(root, rel)` also looks at the disk (`!fs`) and refuses a name that has a link below `root` (a symbolic link, a junction, a dangling link), whatever it points to. A check is not a lock: between it and the `open` a part can become a link, so a program that serves files to others uses an `fs.Dir` (below) or runs as a user that cannot make a link in the tree.
- `std.save` slots hold to the same names, and `comptime embed` refuses the device names too.
- A `Str` is UTF-8 and a Linux file name is any bytes: `fs.list_dir` answers `Err(NotUtf8(dir))` when a name is not. `fs.list_dir_bytes(dir)` gives every name as `Bytes` (sorted), and `fs.open_bytes(path)` opens one for reading (join with `dir.plus("/".to_bytes()).plus(name)`); `fs.remove_dir` removes such a tree. An argument or environment value that is not UTF-8 is read as Latin-1.

## A directory as a value: `fs.Dir`

A function that takes a `fs.Dir` instead of a path says which files it means, and a dependency granted `fs:given` can touch no others.

```siqod run
use std.fs

fn save(d: fs.Dir, slot: Str, data: Str) -> Res[(), fs.Err] !fs {
    d.write_text("{slot}.sav", data)
}

fn main() {
    with fs = fs.memory() {
        fs.create_dir("saves").unwrap()
        with d = fs.dir("saves").unwrap() {
            save(d, "one", "level 3").unwrap()
            print(fs.read_text("saves/one.sav").unwrap())
            match save(d, "../one", "x") {
                ok(_) => print("saved")
                err(e) => print(e.text())
            }
        }
    }
}
```

```output
level 3
../one.sav: refused: a `..` segment
```

- `fs.dir(path)->Res[fs.Dir,fs.Err]` opens a directory that is there (it needs the whole of `fs`; links in `path` are followed, the caller chose it). The methods are `read_text`, `read_bytes`, `write_text`, `write_bytes`, `append_text`, `exists`, `create_dir`, `remove`, `rename(from,to)`, `list_dir` (`.` is the directory itself) as in `std.fs`, and `dir(name)`, a narrower `Dir`. They are `!fs`, and their errors name the relative name only.
- It holds the directory open: `with d = fs.dir(path)? { }`, or `d.close()` (all copies; a second one does nothing; a later call is `Err`). One made by `dir(name)` is open on its own and closed on its own. Every call resolves its whole name again, so for many files of one deep directory make that `Dir` first. One that is never closed keeps a handle until the program ends, as an `fs.File` does.
- Grant: `caps = ["fs:given"]` lets a dependency call these methods and nothing else of `fs` (`E0214` names `fs.read_text`, `fs.dir`, `fs.open`, `std.mmap`, ...). `fs:read` and `fs:write` cover the methods of their half too. A `Dir` cannot be built, taken apart or decoded from text outside `std.fs`.
- A name is judged as `join_within` judges it. On the disk the system then resolves it **from the open directory, in the call that opens the file**; a link anywhere below, the last part too, is refused, so nothing can change between a check and the use.
  - Linux (x86-64, AArch64): `openat2` with `RESOLVE_BENEATH` and `RESOLVE_NO_SYMLINKS`, or, on a kernel before 5.6 or where a filter refuses it, `openat` one part at a time with `O_NOFOLLOW`; `mkdirat`, `unlinkat`, `renameat` in the parent's handle.
  - macOS: `openat` with `O_NOFOLLOW_ANY`, or one part at a time where the kernel does not know the flag; `mkdirat`, `unlinkat`, `renameat` in the parent's handle. The built program does the same on iOS, where it was not run.
  - Windows x86-64: `NtCreateFile` below the handle with `OBJ_DONT_REPARSE`: symbolic links, junctions and every other reparse point stop it (a cloud placeholder too).
  - Elsewhere (Windows on AArch64, Android, RISC-V, the interpreter of `siq test`) `fs.dir` on the disk is `Err` (`not supported here`), never a path check. `siq run` builds such a program natively.
- A `Dir` is the directory and not its name: when somebody renames it, the `Dir` goes with it, and another directory put in its place is not reached. On Windows a directory cannot be renamed while one below it is open.
- Not covered: a hard link is the file itself, so one that leads out of the tree is followed; so is a volume mounted below on Linux and macOS. `rename` and `remove` act on the name at that moment. What the caller puts into the directory is reachable.
- Tests: a `Dir` made inside `with fs = fs.memory()` lives in memory. One made outside stays on the disk inside a `with`, and the function keeps its `!fs`.
