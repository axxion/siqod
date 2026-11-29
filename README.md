# Siqod

A systems language designed to be written by machines.

Code generators fail in predictable ways: hidden control flow, implicit conversions, ambiguous syntax, errors that explain nothing. Siqod removes those failure modes at the language level and turns the compiler into a precise collaborator. It compiles straight to native code with its own backend and linker, so the same language reaches kernels, servers, browsers, phones and games.

```siqod
/// Reads a user from disk.
pub fn load_user(id: Int) -> Res[User, LoadErr] !fs
    requires id > 0
{
    let text = fs.read_text("users/{id}.json")?
    ok(json.decode[User](text)?)
}
```

The signature says everything a caller needs: the result can fail with `LoadErr`, the function touches the file system and nothing else, and `id` must be positive.

## Principles

- **The signature is the contract.** Types, errors and effects (`!fs`, `!net`, `!async`, ...) are visible without reading the body.
- **One way to write things.** No null, no exceptions, no macros, no overloading, no implicit conversions, no shadowing. Naming conventions are enforced.
- **Memory safety without lifetimes or a GC.** Mutable value semantics with compiler-optimized reference counting.
- **Diagnostics are patches.** Every error has a stable code, an exact span and, where possible, a fix that can be applied mechanically.
- **No external toolchain.** `siq` is a single binary: compiler, native code generator, linker, formatter, test runner.
- **Capabilities.** Packages declare the effects they may use; a dependency that reaches for more fails the build.

A non-exhaustive `match`, as reported by `siq check --json`:

```json
{
  "code": "E0430",
  "severity": "error",
  "msg": "non-exhaustive match on `Shape`: `Rect { .. }` not covered",
  "at": { "line": 8, "col": 9, "end_line": 8, "end_col": 34, "offset": 117, "len": 25 },
  "fix": [{ "line": 8, "col": 34, "offset": 142, "len": 0, "with": "\nRect { .. } => todo()" }],
  "explain": "siq explain E0430"
}
```

## Status

Early development. The front end is complete, and programs compile to native Windows and Linux executables with no external tools: structs, enums, closures, lists and strings, managed by compiler-inserted reference counting with copy-on-write. The standard library is next.

| Component | State |
|---|---|
| Lexer, error-recovering parser | done |
| Name resolution, naming rules | done |
| Type inference, generics, traits, methods | done |
| Exhaustiveness, contracts, effects, ownership | done |
| SIR (SSA) and lowering | done |
| Interpreter, `siq run`, `siq test` | done |
| Native x86-64 backend, PE and ELF linkers | done |
| Reference counting, copy-on-write, allocator | done |
| Standard library | next |
| Core library, formatter | planned |

See [docs/roadmap.md](docs/roadmap.md) and [docs/tasks.md](docs/tasks.md).

## Building

The compiler is written in Siqod (`selfhost/`) and builds itself, so a fresh clone needs a seed: a `siq` executable that compiles it the first time. The bootstrap script fetches the pinned seed for the host from the repository's GitHub releases (a `seed-*` prerelease; its SHA-256 is in `bootstrap/seeds.sha256` and is checked before the seed runs) and installs the result:

```
bootstrap/bootstrap.sh                       # Linux (x86-64, AArch64) and macOS (Apple Silicon): installs bin/siq
powershell -File bootstrap\bootstrap.ps1     # Windows (x86-64): installs bin\siq.exe
```

The seed compiles the compiler (stage 1), which compiles itself (stage 2) and again (stage 3); stage 2 and stage 3 must be the same bytes, and the SHA-256 of each stage is printed. The download uses GitHub's command line (`gh`) when it is installed, which has the credentials a private repository needs, else a plain HTTPS request. `SIQ_SEED=path` uses a `siq` you already have as the seed (looked up in `bootstrap/seeds.sha256`). Without network, or with `SIQ_SEED=rust`, the seed is the Rust compiler of the project's beginnings, frozen in `bootstrap/rust/` and built with cargo (a recent stable Rust toolchain; no other dependencies): it is no longer developed and stays for building from nothing and for a final check. Then:

```
bin/siq build examples/hello.sq                  # native executable for this host
bin/siq build examples/hello.sq --target linux   # 663-byte static ELF
bin/siq build examples/hello.sq --target macos   # signed Mach-O for Apple Silicon
bin/siq build examples/hello.sq --target android # signed .apk (arm64, x86-64), output in logcat
bin/siq build examples/hello.sq --target ios-sim # signed .app bundle for the iOS simulator
bin/siq build examples/hello.sq --target ios-arm64 --bundle-id ID --profile FILE --sign IDENTITY # .app for an iPhone (on a Mac: codesign)
bin/siq run examples/hello.sq
bin/siq test examples/shapes.sq
bin/siq check --json examples/errors.sq
```

The test suite (`cd compiler && cargo test --release`; cargo only runs it) builds the compiler from `selfhost/` with `bin/siq` (or the seed named by `SIQ_SEED`), lets that build itself, and drives the result through its command line (`SIQ=path` names another compiler to test); outputs are compared with the recordings in `compiler/tests/expect`, executables with what the interpreter does, and the compiler with itself (stage 2 = stage 3 for every target). The tests make their scratch directories (`siqod-*`) in the system temporary directory, or in `SIQOD_TEST_TMP` when it is set (created if missing; on a machine with a small or crowded system drive: `SIQOD_TEST_TMP=/big/disk/siqod-tmp cargo test --release`), and each test removes its own when it ends, also when it fails.

## For agents

Models that have never seen Siqod learn it in layers (`siq topic`: the core in about 1,300 tokens, then topic sheets such as `siq topic collections`; `llms.txt` points at them and at `corpus/`, 142 verified programs with their expected output) and use the compiler as a tool through `siq mcp`, a Model Context Protocol server over standard input and output (protocol versions 2024-11-05 to 2026-07-28). Tools: `check` (one line per finding with its fix, or full JSON), `fix`, `ctx`, `api`, `query`, `explain`, `topic`, `run`, `test`, `fmt`, `build`; long output is cut at `max_chars` (default 8,000) with the `offset` that continues. Programs may be given as `path` or as `source` text.

For Claude Code, put this in `.mcp.json` at the root of a project (or run `claude mcp add siqod -- siq mcp`); other clients take the same command:

```json
{
  "mcpServers": {
    "siqod": { "command": "siq", "args": ["mcp"] }
  }
}
```

`siq` must be on the path of the client; otherwise give its full path as `command`, or pass `"args": ["mcp", "--exe", "/full/path/siq"]` (`SIQ_EXE` names it too). `check`, `fix`, `ctx`, `api`, `query`, `explain` and `topic` are answered by the server itself, in milliseconds; `run`, `test`, `fmt` and `build` start `siq` as a child. `run` and `test` execute the program given and stop it, with everything it started, after `timeout_secs` (default 120, at most 3600). The topic sheets are resources (`siq://topic/NAME`; the corpus too, `siq://corpus/PATH`, when the server runs at the root of the repository or is given `--corpus DIR`) and the prompt `start-task` puts the core in front of a task. Clients that speak HTTP can use `siq mcp --http PORT` (Streamable HTTP at `http://127.0.0.1:PORT/mcp`; `--host` changes the address, requests from other origins are refused).

## Documentation

- [Language design](docs/design.md)
- [Reference for code generation](spec/siqod.llms.md): the language in one page, every example checked by the test suite
- The reference in layers (`siq topic`): [the core](spec/core.md) (under 1,500 tokens), [topic sheets](spec/topics/) (`siq topic list`), every example checked by the test suite
- [Roadmap](docs/roadmap.md)
- [Examples](examples/)

## License

Licensed under either of [Apache License, Version 2.0](LICENSE) or [MIT license](LICENSE-MIT), at your option.
