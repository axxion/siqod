# Changelog

## Unreleased

Fixed since 0.1.0:

- `siq check` honours `--max`, `--offset` and `--max-chars` in its default output too.
- `siq check --brief` writes a line break inside a fix as `\n`, so that each finding is one line.
- `E0430` on a `match` with no arms points at the `match`, and the types of the holes of a fix are the resolved ones.
- `siq bind` reads a header that starts with a UTF-8 byte order mark.
- `siq help` lists the `--root` and `--token` options of `siq mcp`.
- One request for more memory than there is (a long `repeat` or padding, a large `Buf`) under `siq run` is `out of memory` with the program's own trace.
- A top-level statement may start with a number, a text, a character, `true`, `false`, `[`, `-` or `not`.
- `siq run` indexes and slices a long text by characters far faster.
- The interpreter's trace keeps the frames of inlined calls (`--opt=all`).
- `png.decode` refuses `PLTE` and `tRNS` chunks where the PNG specification allows none, or of a wrong length.
- An `@arena` size that is not 0 or a literal of at least 65536 is an error (`E0207`); it was ignored.
- `7//2` is an error (`E0115`): `//` starts a comment, so it silently gave 7. A comment after a value needs a space before it. `(a + b) // 2` and `f(n // 2)` warn (`W0032`).
- `W0024` also reports a lost change to a copy of an element (`let o = xs[0]` then `o.q -= 5`, with `xs` used on) and to a value no variable holds (`m.get(k).unwrap().push(x)`).
- One error with a fix for `->!fs`, `!io+fs`, `!fs:args`, `x as Float`, `xor`, `shl`, `shr`, `mod`, `div`, `List.new()`, `std.io.lines()`, `[]: List[Str]`, `f(name: x)` and a `{` on a line of its own.
- The fix for a parameter that the function changes and a call gives a literal is a local copy (`var n=n`), not `mut`, which the call could not satisfy.
- Windows: a program started with a time limit, or tied to the life of the one that starts it, is created inside its job; it stayed suspended when the starter was killed at the wrong moment.

## 0.1.0 (preview)

The first public preview. The language, the library and the tools can still change. Read the [known limits](docs/limits.md) and the [known issues](docs/limits.md#known-issues).

### Behaviour changes since earlier source builds

- Changing something through a slice (`xs[a..b]`) is now an error (`E0451`): there is nowhere to store the change.
- Changing what a user-defined `Index` returns is now an error (`E0451`), for the same reason.
- A temporary receiver of a changing method (`make().items[0].bump()`) is evaluated once.
- `ps[i].hit(mut ps[j])` is refused (`E0452`): the two indexes may be equal. Indexes through a receiver are evaluated once.
- Some certificates that are not strict DER are now refused.
- The HTTP servers check requests more strictly (request line, `Host` and `:authority`, chunk sizes, HTTP/2 pseudo-header values); a handler sees exactly one `host` over HTTP/2.
- An ECDSA private key must have the exact length and be in range.
- ML-KEM decapsulation checks the modulus of the key it is given.

### Language

- A statically typed systems language meant to be written by code generators: types, errors and effects are in the signature.
- Memory safety in safe code without a garbage collector or lifetimes (value semantics with reference counting).
- Generics, traits, exhaustive `match`, `Opt` and `Res`, contracts, structured concurrency and channels.
- Effect checking and package capabilities, checked at compile time.

### Compiler and tools

- `siq` is one executable with its own backend and linker. The compiler is written in Siqod and builds itself.
- Interpreter (`run`), native and wasm builds (`build`), tests, property tests, fuzzing, benchmarks and a profiler.
- Diagnostics with stable codes and fixes (`check`, `fix`, `explain`), formatter, language server and an MCP server for agents (`mcp`).
- Packages with lock files and capabilities; a registry that is a directory.

### Standard library

- Collections, text and Unicode, numbers, dates, common data formats, compression, images and audio.
- Files, processes, networking, HTTP, WebSocket, TLS, SQLite files and a PostgreSQL client.
- Cryptography, including ML-KEM, ML-DSA and SLH-DSA (no independent audit).
- Graphics, windows, input and a UI toolkit that is not yet connected to a system window.

### Platforms

- Supported: Windows x86-64 and Linux x86-64.
- Experimental: macOS on Apple Silicon, ARM64 Windows and Linux, Android, iOS, wasm, RISC-V, UEFI and bare-metal x86-64.
