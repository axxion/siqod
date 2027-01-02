# Siqod

Website: [siqod.org](https://siqod.org)

Siqod is an AI-first systems language: a language meant to be written and read by code generators (AI models), with a compiler that doubles as a tool for the generator. It compiles ahead of time with its own backend and linker, and `siq` is one self-contained binary with no external toolchain (no C compiler, no LLVM, no system linker).

## Design in brief

Details and the reason for each rule are in [docs/design.md](docs/design.md). The vision and the research agenda are in [docs/vision.md](docs/vision.md).

- **The signature is the contract.** Types, errors and effects (`!fs`, `!net`, `!async`, ...) are visible without reading the body.
- **One way to write things.** No null, no exceptions, no macros, no overloading, no implicit conversions. Naming conventions are enforced by the compiler.
- **Memory safety without a garbage collector or lifetimes.** Mutable value semantics; the compiler inserts reference counting and removes much of it (borrowed parameters, copy-on-write, in-place update at count 1). This is about safe code: `unsafe` code and calls into C are outside it.
- **Deterministic.** The same sources, flags and compiler are meant to give the same bytes on every host (an Android APK also depends on its signing key). The interpreter, native executables and wasm are tested against each other. Floating-point operations use fixed in-tree algorithms (no system libm, no multiply-add fused unless the program asks for it), so that results do not depend on the target.
- **Diagnostics are patches.** Every error has a stable code, an exact span and, where possible, a fix that can be applied mechanically (`siq fix`).
- **Capabilities.** A package grants each dependency the effects it may use; a dependency that the checker sees reaching for more fails the build. The root package's own effects are not checked against its `[caps]`. This is a check at compile time, not a sandbox ([known limits](docs/limits.md)).

A non-exhaustive `match`, as reported by `siq check --json` (abridged):

```json
{
  "code": "E0430",
  "severity": "error",
  "msg": "non-exhaustive match on `Shape`: `Rect { .. }` not covered",
  "at": { "line": 8, "col": 9, "end_line": 8, "end_col": 34, "offset": 117, "len": 25 },
  "fix": [{ "line": 8, "col": 34, "offset": 142, "len": 0, "with": "\nRect { .. } => todo()" }],
  "safe": false,
  "explain": "siq explain E0430"
}
```

This fix leaves a `todo()` to fill in, so it is marked unsafe: `siq fix` applies only safe fixes, and `siq fix --all` applies this one too.

## Status

This is the **0.1.0 preview**. It is not a stable release: the language, the standard library and the tools can still change, and a later version may not compile a program written for this one. Read the [known limits](docs/limits.md) before you rely on it. What changed is in [CHANGELOG.md](CHANGELOG.md).

What is in it:

- **The compiler is written in Siqod** (`selfhost/`) and builds itself; stage 2 and stage 3 must be the same bytes.
- **Targets** (`siq build --target ...`): `windows`, `windows-arm64`, `linux`, `linux-arm64`, `linux-riscv64`, `macos` (Apple Silicon), `android-arm64`, `android-x64`, `android` (an APK with both), `ios-sim`, `ios-arm64`, `wasm` (WASI preview 1), `freestanding` and `freestanding-riscv64` (a QEMU `virt` kernel), `uefi-x86_64` (a UEFI application) and `x86_64-none` (a program for your own kernel). See [spec/topics/targets.md](spec/topics/targets.md). That the compiler can build for a target does not make the target supported: see [Verified on](#verified-on).
- **Standard library** (`compiler/std`, inside the executable): collections, strings and Unicode (normalisation, segmentation, case folding), numbers (`BigInt`, `Decimal`, `std.math`), dates and time zones, JSON, TOML, CBOR, CSV, regular expressions, hashing and cryptography (with the post-quantum ML-KEM, ML-DSA and SLH-DSA), compression (`zstd`, deflate), PNG, JPEG and glTF models, texture compression (BC1, BC5 and BC7 encoders and decoders), Ogg Vorbis, files and processes, a C header reader (`siq bind`), tasks and channels with structured concurrency, TCP, UDP, TLS, HTTP/1.1, HTTP/2 and WebSocket, SQLite files (read and written) and a PostgreSQL client, both in Siqod, tensors and quantised model files (GGUF, safetensors), and for graphics and games a software renderer (`std.gfx`) and a software and a Vulkan `std.gpu`, windows and input, audio, sprites, animation and a deterministic simulation and netplay kit; a UI toolkit (`std.ui`: layout, widgets, text fields, light, dark and high-contrast themes) that draws and is tested, but is not yet connected to a system window. Each module with a topic sheet is listed by `siq topic list`.
- **Tools**, all subcommands of `siq`: `run` (interpreter), `build`, `check`, `fmt`, `fix`, `test` (tests and property tests), `fuzz` (coverage-guided, with crash minimisation), `ctx`, `api` and `query` (signatures and types for a model), `rename`, `explain`, `bench` and `profile`, `new`, `add`, `lock` and `semver` (packages and lock files), `audit` and `sbom` (dependencies), `migrate` (editions), `bind` (a C header into declarations), `lsp` (language server) and `mcp` (a Model Context Protocol server). `siq help` lists them.
- **Tests**: the suite in `compiler/tests` drives the built compiler. Documentation examples are checked by the suite, and `corpus/` holds programs with their expected output.

Not done, or not claimed: a public package registry (today a registry is a directory that `siq pkg publish` writes and `siq add` reads) and a stable language version. The cryptography in `std.crypto` and `std.tls` has not had an independent audit; do not rely on it for anything that matters without one (see [SECURITY.md](SECURITY.md)).

### Verified on

**Supported in this preview: Windows x86-64 and Linux x86-64.** The test suite runs programs on these two. There are no automated CI runs for this preview.

**Experimental: everything else.** The suite skips their run tests on a machine that lacks the hardware, the device or the emulator. The author has run programs on them by hand:

- **macOS on Apple Silicon**, and the iOS simulator on it.
- **Windows on ARM64** (`windows-arm64`) and **Linux arm64** (`linux-arm64`, under WSL2), on an ARM64 laptop.
- **iOS arm64**: test programs on one iPhone.
- **Android**: on an x86-64 emulator only (it translates the arm64 code); no arm64 phone.
- **wasm**: under a WASI runtime (`wasmtime` or Node.js).
- **RISC-V** (`linux-riscv64`, `freestanding-riscv64`), UEFI and bare-metal x86-64: under QEMU only.

There is no target for macOS on x86-64.

## Install

1. Open the release page of this version, [v0.1.0](https://github.com/axxion/siqod/releases/tag/v0.1.0), and download the archive for your system. If there is none for your system, [build from source](#build-from-source). macOS downloads are coming soon.
2. Check that the SHA-256 of the file you downloaded is the one published with the release (put the file's name for `ARCHIVE`):

   ```
   Get-FileHash -Algorithm SHA256 ARCHIVE     # Windows (PowerShell)
   sha256sum ARCHIVE                          # Linux
   shasum -a 256 ARCHIVE                      # macOS
   ```

   If it differs, do not use the file.
3. Unpack it and put `siq` (`siq.exe` on Windows) in a directory on your `PATH`. The binaries are not signed, so Windows or macOS may warn before they run.
4. Make a package and try it:

   ```
   siq version
   siq new hello
   cd hello
   siq run
   siq test
   ```

   `siq new` writes a manifest and a program that prints a greeting, so `siq run` prints `Hello, world!`. It writes no tests: `siq test` says `0 passed, 0 failed` until your agent adds some.
5. Connect your coding agent to the compiler with `siq mcp` (see [For agents](#for-agents)) and describe the program you want. Siqod code is meant to be written by a model, not by hand: the model writes it and uses the compiler's `check`, `fix`, `test`, `run` and `build` tools to get it right.

Programs written this way are in [examples/](examples/) (`platformer/`, `breakout/`, `snake/`, a web server, a SQLite example, a Vulkan cube, ...) and in `corpus/`.

## Build from source

The compiler is written in Siqod, so a fresh clone needs a seed: a `siq` executable that compiles it the first time. Seeds are assets of the repository's GitHub releases (the `seed-*` prereleases); the SHA-256 of each is pinned in `bootstrap/seeds.sha256` and checked before the seed runs.

```
git clone https://github.com/axxion/siqod.git
cd siqod
```

Clone the whole history: the seed may first have to build a few earlier commits, so a ZIP download or a shallow clone (`--depth 1`) can stop with an error. In a shallow clone, `git fetch --unshallow` repairs it. Then run the script for your system:

```
bootstrap/bootstrap.sh                       # Linux (x86-64, AArch64) and macOS (Apple Silicon): installs bin/siq
powershell -File bootstrap\bootstrap.ps1     # Windows (x86-64): installs bin\siq.exe
```

The seed compiles the compiler (stage 1), which compiles itself (stage 2) and again (stage 3); stage 2 and stage 3 must be the same bytes, and the SHA-256 of each stage is printed. The download uses GitHub's command line (`gh`) when it is installed, else a plain HTTPS request. `SIQ_SEED=path` uses a `siq` you already have as the seed. Without network, or with `SIQ_SEED=rust`, the seed is the frozen Rust compiler in `bootstrap/rust/`, built with cargo (a recent stable Rust toolchain, no other dependencies); it is slower and starts from the old language, but needs no download.

## Tests

```
cd compiler && cargo test --release
```

Cargo only runs the tests. They build the compiler from `selfhost/` with `bin/siq` (or the seed named by `SIQ_SEED`), let it build itself, and drive the result through its command line. Outputs are compared with the recordings in `compiler/tests/expect`, executables with what the interpreter does, and the compiler with itself. Tests that need something the machine lacks (a GPU, a QEMU, a device, a Mac) skip with a message. Scratch directories (`siqod-*`) go to the system temporary directory, or to `SIQOD_TEST_TMP` when it is set. See [CONTRIBUTING.md](CONTRIBUTING.md).

## For agents

Models that have never seen Siqod learn it in layers: `siq topic` prints the core, then topic sheets (`siq topic collections`); [llms.txt](llms.txt) points at them and at `corpus/`. A model uses the compiler as a tool through `siq mcp`, a Model Context Protocol server over standard input and output or Streamable HTTP. Its tools are `check`, `fix`, `ctx`, `api`, `query`, `rename`, `explain`, `topic`, `run`, `test`, `fmt` and `build`; long output is cut at `max_chars` (default 8,000) with the `offset` that continues. Programs may be given as `path` or as `source` text.

To use it from an MCP client, register the command (`.mcp.json` or the client's own settings):

```json
{
  "mcpServers": {
    "siqod": { "command": "siq", "args": ["mcp"] }
  }
}
```

When `siq` is not on the client's path, give its full path as `command`: the server starts its tools with the same executable (`--exe PATH` or `SIQ_EXE` names another). `run` and `test` execute the program given and stop it, with everything it started, after `timeout_secs` (default 120, at most 3600). `siq mcp --http PORT` serves Streamable HTTP at `http://127.0.0.1:PORT/mcp`; requests from other origins are refused, and an address other than this machine's (`--host`) needs `--token`. The tools reach only the directory the server was started in (`--root DIR` names another): paths outside it, links, and writes to `.git`, `.claude`, `AGENTS.md`, `siq.toml` and the like are refused. Do not point it at programs you do not trust: `run` and `test` execute them with your privileges (see [SECURITY.md](SECURITY.md)).

## Documentation

- [Language design](docs/design.md): the rules and the reason for each.
- [Reference for code generation](spec/siqod.llms.md): the language on one page; every example is checked by the test suite.
- [The core](spec/core.md) and the [topic sheets](spec/topics/) (`siq topic list`): the same reference in layers.
- [Known limits](docs/limits.md) and [CHANGELOG](CHANGELOG.md).
- [Roadmap](docs/roadmap.md): what is planned.
- [Examples](examples/) and [corpus](corpus/INDEX.md).
- [CONTRIBUTING.md](CONTRIBUTING.md), [SECURITY.md](SECURITY.md), [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md), [NOTICE](NOTICE).

## License

Licensed under `(Apache-2.0 WITH LLVM-exception) OR MIT`: either the [Apache License, Version 2.0 with the LLVM exception](LICENSE) or the [MIT license](LICENSE-MIT), at your option. A program compiled with Siqod may carry the embedded runtime and library code without the notice requirement, under the exception at the end of `LICENSE`. The folders `spec/`, `corpus/` and `examples/` are dedicated to the public domain under `CC0-1.0` (see `COPYING.md` in each), except the files that [NOTICE](NOTICE) item 8 excludes. Bundled third-party data is listed in [NOTICE](NOTICE).
