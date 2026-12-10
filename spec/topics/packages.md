# Topic: packages and modules

One file is one module. There is no workspace: a "workspace" is a directory of packages joined by `path` dependencies, there is no root manifest, and every command runs in one package. `siq new [--edition ED] NAME` creates a package: `siq.toml`, `src/main.sq`, `.gitignore`. Commands without a file (`run`, `check`, `test`, `build`, `fmt`, `fix`) work from the package directory.

```toml
[package]
name = "webshop"
version = "0.1.0"
edition = "2027"

[caps]
allow = ["fs", "net", "async"]

[deps]
util = { path = "../util", caps = ["fs"] }
```

- `use pkg.net.http` imports `src/net/http.sq` (reached as `http.f()`; `use app.net.http` in a package named `app` is the same; an import that names no module is E0212; `use pkg.net.http as h` renames; the package's own root `src/lib.sq` is `use pkg.lib`, and `use app` alone is E0212). Only `pub` items are visible to other modules (`E0211`); `pub(pkg)` limits to the package. No import cycles, no glob imports.
- A dependency by path: `name = { path = "../name", caps = [..] }`; its modules are `use name.x`, and `use name` is its `src/lib.sq`. A dependency that uses an effect it was not granted fails the build (`E0214`); a package cannot grant more than it holds.
- Programs: `caps = [{ proc = ["git"] }, "stdio"]` lets a dependency start `git` and no other (bare file names; `proc` comes with it). `proc.run("git", ["status"])` (`std.proc`, native builds, no shell, looked up in `PATH`; `proc.command("git")` and `proc.output("git", ..)` alike) must name the program as a string literal in the dependency's code: a program it was not granted is `E0219`, a computed name or `proc.run` as a value is `E0220`. A plain `"proc"` or `"io"` grant starts no program, a package grants only programs it holds, and the root package may start any. A granted program runs with all its own power: granting `sh`, `env` or an interpreter grants everything, a dependency with `fs` can put a program of that name earlier on `PATH`, and `ffi` or `unsafe` grants are not limited.
- `siq.lock` records every dependency with a SHA-256 of its manifest and sources. Dependencies are local `path` packages (there is no fetching yet), so an edit of one, `siq fmt` in it, or a dependency added or removed rewrites its line by itself, with no message and no `siq lock`; a lock that cannot be read is an error. `siq lock` writes it by hand.
- `comptime embed("path")` reads inside its own package: the path is relative to the source file, with `/`, and `..` may climb as far as the directory with `siq.toml` and no further; an absolute path (`/x`, `C:/x`, `\\host\x`), a `:`, a `\` or a segment of dots is `E0467`, judged by the text on every system. Every embedded file is part of the hash `siq.lock` pins. `fs.is_link(path)` tells a symbolic link or junction from a file; `embed` will refuse a path through any link below the package directory (7.3b, the next seed): until then a link is followed, so read a dependency that is not trusted before you build with it.
- Editions: `edition` in `siq.toml` is the language a package is written in (`2027` now; `2028` is the next); `siq new --edition 2028 NAME` starts a package on it (`2027` without the option, an unknown edition is refused). Every package is read by its own edition, so a build may join several, and a dependency on an older one keeps compiling; the edition is part of what `siq.lock` pins. Two differences so far, both a warning in 2027 that 2028 makes an error with the same patch: a backslash that starts no escape in a string (`"a\d"`, `W0010`, `E0221`) and an empty `{}` in a string (`W0013`, `E0222`; write `\{}`); `siq explain` and `siq check --json` (`"edition":{"error_from":"2028",...}`) say which edition makes a diagnostic an error. `siq migrate [--to ED] [--check]` is all or nothing: it applies the patches of `siq fix` that the edition needs to every source file in memory, checks the whole package under the new edition, and only if that finds no error in the package's own files writes the files and changes `edition`; otherwise it writes nothing, names each failing place (`file:line:col: error[CODE]`) and exits 1. `--check` (or `--dry-run`) does everything but the writing, with the same status. It works on one package and never touches a dependency. A diagnostic code is never reused or removed.
- `siq lock --release` records the public API and the edition; `siq version` lists the editions the compiler knows; `siq semver` demands a major version for a removed or changed item (a minor one before 1.0) and a minor one for a new item.
- `siq api FILE|std.x` prints the public API (signatures and docs, no bodies); `siq ctx FILE SYMBOL` the minimum context to use one symbol (`siq ctx std.http Server`, `siq ctx std.http` for a library module); `siq query type FILE:LINE:COL`, `siq query callers FILE FN`.
- Tests: `siq test` runs every `test` and `prop` of the package, not those of its dependencies (they run in their own package); `siq test --deps` (or `--all`) adds them. `siq test --list` follows the same rule.
