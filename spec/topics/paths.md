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

- Refused: an empty name or one over 4,096 bytes; a byte below 32 or 127, `\`, `:` and `< > " | ? *`; an absolute name (`/x`, `//host/share`); an empty segment (`a//b`, `a/`), a `..` segment, a segment over 255 bytes or ending in a dot or a space (Windows drops them, so `...` is `..` there); a Windows device (`CON PRN AUX NUL COM0` to `COM9`, `LPT0` to `LPT9`, `CONIN$ CONOUT$`, with an extension or not: `nul.txt`); a `~` and a digit (`PROGRA~1`, a short name). A `.` segment is dropped.
- It decodes nothing: decode the request **once**, then ask. A name decoded twice (`%252e%252e`) is a `..` the second time. `%2e%2e` that is still in the name is six characters.
- `fs.join_within_real(root, rel)` also looks at the disk (`!fs`) and refuses a name that has a link below `root` (a symbolic link, a junction, a dangling link), whatever it points to. A check is not a lock: between it and the `open` a part can become a link, so a program that serves files to others opens relative to a directory it holds (`openat`) or runs as a user that cannot make a link in the tree.
- `std.save` slots hold to the same names, and `comptime embed` refuses the device names too.
- A `Str` is UTF-8 and a Linux file name is any bytes: `fs.list_dir` answers `Err(NotUtf8(dir))` when a name is not. `fs.list_dir_bytes(dir)` gives every name as `Bytes` (sorted), and `fs.open_bytes(path)` opens one for reading (join with `dir.plus("/".to_bytes()).plus(name)`); `fs.remove_dir` removes such a tree. An argument or environment value that is not UTF-8 is read as Latin-1.
