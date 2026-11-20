# Topic: packages and modules

One file is one module. `siq new NAME` creates a package: `siq.toml`, `src/main.sq`, `.gitignore`. Commands without a file (`run`, `check`, `test`, `build`, `fmt`, `fix`) work from the package directory.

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

- `use pkg.net.http` imports `src/net/http.sq` (reached as `http.f()`; `use app.net.http` in a package named `app` is the same; an import that names no module is E0212; `use pkg.net.http as h` renames). Only `pub` items are visible to other modules (`E0211`); `pub(pkg)` limits to the package. No import cycles, no glob imports.
- A dependency by path: `name = { path = "../name", caps = [..] }`; its modules are `use name.x`, and `use name` is its `src/lib.sq`. A dependency that uses an effect it was not granted fails the build (`E0214`); a package cannot grant more than it holds.
- `siq lock` writes `siq.lock`, pinning every dependency by a SHA-256 of its manifest and sources; a changed dependency fails the build until `siq lock` accepts it. Builds are reproducible.
- `siq lock --release` records the public API; `siq semver` demands a major version for a removed or changed item (a minor one before 1.0) and a minor one for a new item.
- `siq api FILE|std.x` prints the public API (signatures and docs, no bodies); `siq ctx FILE SYMBOL` the minimum context to use one symbol; `siq query type FILE:LINE:COL`, `siq query callers FILE FN`.
- Tests: `siq test` runs every `test` and `prop` of the package.
