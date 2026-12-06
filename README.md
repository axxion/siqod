# Siqod

Siqod is an AI-first systems language: a language meant to be written by code generators and read by people, with a compiler that doubles as a tool for the generator. It compiles ahead of time with its own backend and linker, and `siq` is one self-contained binary with no external toolchain (no C compiler, no LLVM, no system linker).

```siqod
/// Reads a user from disk.
pub fn load_user(id: Int) -> Res[User, LoadErr] !fs
    requires id > 0
{
    let text = fs.read_text("users/{id}.json")?
    ok(json.decode[User](text)?)
}
```

The signature says what a caller needs: the result can fail with `LoadErr`, the function touches the file system and nothing else, and `id` must be positive.

## Design in brief

Details and the reason for each rule are in [docs/design.md](docs/design.md).

- **The signature is the contract.** Types, errors and effects (`!fs`, `!net`, `!async`, ...) are visible without reading the body.
- **One way to write things.** No null, no exceptions, no macros, no overloading, no implicit conversions, no shadowing. Naming conventions are enforced by the compiler.
- **Memory safety without a garbage collector or lifetimes.** Mutable value semantics; the compiler inserts reference counting and removes most of it (borrowed parameters, copy-on-write, in-place update at count 1).
- **Deterministic.** The same sources, flags and compiler give the same bytes on every host. The interpreter, native executables and wasm are tested against each other; floating-point operations use fixed in-tree algorithms (no system libm, no fused multiply-add), so they give the same bits on every target. The known exceptions and open items are in [docs/capacity-audit.md](docs/capacity-audit.md) and [docs/tasks.md](docs/tasks.md).
- **Diagnostics are patches.** Every error has a stable code, an exact span and, where possible, a fix that can be applied mechanically (`siq fix`).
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

Siqod is under active development and has not had a stable release; the language and the library can still change. What exists today:

- **The compiler is written in Siqod** (`selfhost/`) and builds itself; stage 2 and stage 3 must be the same bytes. The Rust compiler it started from is frozen in `bootstrap/rust/` as a seed of last resort.
- **Targets** (`siq build --target ...`): `windows`, `linux`, `linux-arm64`, `linux-riscv64`, `macos` (Apple Silicon), `android-arm64`, `android-x64`, `android` (an APK with both), `ios-sim`, `ios-arm64`, `wasm` (WASI preview 1), `freestanding` and `freestanding-riscv64` (a QEMU `virt` kernel). See [spec/topics/targets.md](spec/topics/targets.md). How far each is verified is in "Verified on" below.
- **Standard library** (`compiler/std`, inside the executable): collections, strings and Unicode (normalisation, segmentation, case folding), numbers (`BigInt`, `Decimal`, `std.math`), dates and time zones, JSON, TOML, CBOR, CSV, regular expressions, hashing and cryptography, compression (`zstd`, deflate), PNG, Ogg Vorbis, files and processes, tasks and channels with structured concurrency, TCP, UDP, TLS, HTTP/1.1, HTTP/2 and WebSocket, SQLite (a reader and a writer in Siqod), and for graphics and games a software and a Vulkan `std.gpu`, windows and input, audio, sprites, animation, UI and a deterministic simulation and netplay kit. Each module with a topic sheet is listed by `siq topic list`.
- **Tools**, all subcommands of `siq`: `run` (interpreter), `build`, `check`, `fmt`, `fix`, `test` (tests and property tests), `fuzz` (coverage-guided, with crash minimisation), `ctx`, `api` and `query` (signatures and types for a model), `explain`, `new`, `lock` and `semver` (packages and lock files), `migrate` (editions), `lsp` (language server) and `mcp` (a Model Context Protocol server). `siq help` lists them.
- **Tests**: the suite is in `compiler/tests` (about 90 Rust test files that drive the built compiler). Documentation examples are checked by the suite, and `corpus/` holds 142 programs with their expected output.

Not done, or not claimed: a package registry, a stable language version, and the items listed as open in [docs/tasks.md](docs/tasks.md) and [docs/capacity-audit.md](docs/capacity-audit.md).

### Verified on

Run on the real system, by the author's tests:

- **Windows x86-64**: native, the main development system (interpreter, native, GPU with a Vulkan driver, audio).
- **Linux x86-64**: natively under WSL (Ubuntu), including the software Vulkan driver (lavapipe).
- **macOS on Apple Silicon**: on a Mac with an M-series chip, and the iOS simulator on it.
- **iOS arm64 device**: the test programs, on one iPhone.
- **wasm**: run under a WASI runtime (`wasmtime` or Node.js) when one is installed.

### Built but not verified on hardware

- **RISC-V** (`linux-riscv64`, `freestanding-riscv64`): only under QEMU.
- **Linux arm64**: only under QEMU; a seed for it is built but has not been run on AArch64 hardware, so bootstrapping on AArch64 Linux falls back to the frozen Rust seed (see `bootstrap/seeds.sha256`).
- **Android arm64**: the APK is run on an x86-64 emulator, which translates the arm64 code; no arm64 phone.
- **windows-arm64** and **macos x86-64**: there is no target for either.
- GPU work was tried on one NVIDIA card (GTX 1050 Ti) and on lavapipe; other GPUs, game controllers with force feedback and other audio devices are not tested.

## Quick start

The compiler is written in Siqod, so a fresh clone needs a seed: a `siq` executable that compiles it the first time. Seeds are assets of the repository's GitHub releases (the `seed-*` prereleases); the SHA-256 of each is pinned in `bootstrap/seeds.sha256` and checked before the seed runs.

```
bootstrap/bootstrap.sh                       # Linux (x86-64, AArch64) and macOS (Apple Silicon): installs bin/siq
powershell -File bootstrap\bootstrap.ps1     # Windows (x86-64): installs bin\siq.exe
```

The seed compiles the compiler (stage 1), which compiles itself (stage 2) and again (stage 3); stage 2 and stage 3 must be the same bytes, and the SHA-256 of each stage is printed. The download uses GitHub's command line (`gh`) when it is installed, else a plain HTTPS request. `SIQ_SEED=path` uses a `siq` you already have as the seed. Without network, or with `SIQ_SEED=rust`, the seed is the frozen Rust compiler in `bootstrap/rust/`, built with cargo (a recent stable Rust toolchain, no other dependencies); it is slower and starts from the old language, but needs no download.

A first program, `hello.sq`:

```siqod
use std.io

fn add(a: Int, b: Int) -> Int { a + b }

test "add adds" {
    assert add(2, 3) == 5
}

pub fn main() !io {
    io.print("2 + 3 = {add(2, 3)}")
}
```

```
bin/siq run hello.sq        # interpreter: prints "2 + 3 = 5"
bin/siq test hello.sq       # runs the test
bin/siq check --json hello.sq
bin/siq fmt hello.sq
bin/siq build hello.sq      # native executable for this host
bin/siq build hello.sq --target linux     # static ELF
bin/siq build hello.sq --target wasm
```

More programs are in [examples/](examples/) (`hello.sq`, `shapes.sq`, `platformer/`, `breakout/`, `snake/`, a web server, a SQLite example, a Vulkan cube, ...) and in `corpus/`.

## Tests

```
cd compiler && cargo test --release
```

Cargo only runs the tests. They build the compiler from `selfhost/` with `bin/siq` (or the seed named by `SIQ_SEED`), let it build itself, and drive the result through its command line. Outputs are compared with the recordings in `compiler/tests/expect`, executables with what the interpreter does, and the compiler with itself. Tests that need something the machine lacks (a GPU, a QEMU, a device, a Mac) skip with a message. Scratch directories (`siqod-*`) go to the system temporary directory, or to `SIQOD_TEST_TMP` when it is set. See [CONTRIBUTING.md](CONTRIBUTING.md).

## For agents

Models that have never seen Siqod learn it in layers: `siq topic` prints the core in about 1,300 tokens, then topic sheets (`siq topic collections`); [llms.txt](llms.txt) points at them and at `corpus/`. A model uses the compiler as a tool through `siq mcp`, a Model Context Protocol server over standard input and output or Streamable HTTP. Its tools are `check`, `fix`, `ctx`, `api`, `query`, `explain`, `topic`, `run`, `test`, `fmt` and `build`; long output is cut at `max_chars` (default 8,000) with the `offset` that continues. Programs may be given as `path` or as `source` text.

To use it from an MCP client, register the command (`.mcp.json` or the client's own settings):

```json
{
  "mcpServers": {
    "siqod": { "command": "siq", "args": ["mcp"] }
  }
}
```

`siq` must be on the client's path; otherwise give its full path as `command`, or pass `"args": ["mcp", "--exe", "/full/path/siq"]` (`SIQ_EXE` names it too). `run` and `test` execute the program given and stop it, with everything it started, after `timeout_secs` (default 120, at most 3600). `siq mcp --http PORT` serves Streamable HTTP at `http://127.0.0.1:PORT/mcp`; requests from other origins are refused. Do not point it at programs you do not trust: `run` and `test` execute them with your privileges (see [SECURITY.md](SECURITY.md)).

## Documentation

- [Language design](docs/design.md): the rules and the reason for each.
- [Reference for code generation](spec/siqod.llms.md): the language on one page; every example is checked by the test suite.
- [The core](spec/core.md) and the [topic sheets](spec/topics/) (`siq topic list`): the same reference in layers.
- [Capacity audit](docs/capacity-audit.md): a check of outside requirements against the tree, with what was found.
- [Task list and development log](docs/tasks.md) and [roadmap](docs/roadmap.md): what was done, how it was checked, what is open.
- [Examples](examples/) and [corpus](corpus/INDEX.md).
- [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), [NOTICE](NOTICE).

## License

Licensed under either of [Apache License, Version 2.0](LICENSE) or [MIT license](LICENSE-MIT), at your option. Bundled third-party data is listed in [NOTICE](NOTICE).
