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

The compiler of record is written in Siqod (`selfhost/`) and builds itself. From a fresh clone it is bootstrapped from the Rust compiler in `compiler/` (a recent stable Rust toolchain; no other dependencies):

```
bootstrap/bootstrap.sh                       # Linux (x86-64) and macOS (Apple Silicon): installs bin/siq
powershell -File bootstrap\bootstrap.ps1     # Windows (x86-64): installs bin\siq.exe
```

The script builds the Rust compiler with cargo, lets it compile the Siqod compiler (stage 1), which compiles itself (stage 2) and again (stage 3); stage 2 and stage 3 must be the same bytes, and their SHA-256 is printed. `SIQ_SEED=path` uses an existing Siqod compiler as the seed instead of cargo (checked against `bootstrap/seeds.sha256`). Then:

```
bin/siq build examples/hello.sq                  # native executable for this host
bin/siq build examples/hello.sq --target linux   # 663-byte static ELF
bin/siq build examples/hello.sq --target macos   # signed Mach-O for Apple Silicon
bin/siq run examples/hello.sq
bin/siq test examples/shapes.sq
bin/siq check --json examples/errors.sq
```

The test suite (`cd compiler && cargo test --release`) builds the Siqod compiler with the Rust one, runs the language tests against it through its command line (`SIQ=path` names another compiler to test, such as `compiler/target/release/siq`), checks its diagnostics against the recordings in `compiler/tests/expect`, and compares the two compilers on every command, program and executable.

## Documentation

- [Language design](docs/design.md)
- [Reference for code generation](spec/siqod.llms.md): the language in one page, every example checked by the test suite
- [Roadmap](docs/roadmap.md)
- [Examples](examples/)

## License

Licensed under either of [Apache License, Version 2.0](LICENSE) or [MIT license](LICENSE-MIT), at your option.
