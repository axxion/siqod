# Roadmap

The phases give the order of the work. Each has a gate (its tests and benchmarks pass); later phases have been started before every item of the earlier ones was finished. There has been no stable release.

**Done**: built, and checked by tests or measurements in this repository. **Partly**: the part named as missing is not built. **Open**: not built. On which systems something has run is listed in the [README](../README.md#verified-on); "Done" here does not extend it.

## Phase 1: Core

Real programs compile to native executables, and the machine-facing toolchain works from day one.

| # | Work package | Done when | Status |
|---|---|---|---|
| 1.1 | Language specification | [design.md](design.md); [spec/siqod.llms.md](../spec/siqod.llms.md), a complete summary under 4k tokens | Done (the test holds it under 16,000 characters) |
| 1.2 | Error-recovering lexer and parser | Every syntax error in a file is reported in one pass | Done |
| 1.3 | Name resolution, modules | Unknown names, duplicates, naming rules, import cycles | Done |
| 1.4 | Type checker | Inference, generics, traits, methods, exhaustive `match` | Done |
| 1.5 | `Opt`, `Res`, `?`, contracts | Checked at compile time where possible, at run time otherwise | Done |
| 1.6 | Effect checking | The checker refuses a function that performs an effect it does not declare | Done as a compile-time check, not a sandbox ([limits.md](limits.md)); holes found and closed are listed in [verification.md](verification.md) |
| 1.7 | SIR and interpreter | `comptime` evaluation and `siq test` run on SIR | Done |
| 1.8 | Native backend: x86-64, PE and ELF linker | `siq build` produces an executable with no external tools | Done |
| 1.9 | Memory model | Value semantics, reference counting, copy-on-write; leak tests clean | Done |
| 1.10 | Core library | `str`, `list`, `map`, `set`, `io`, `fs`, `fmt`, `math`, `time`, `json` | Done (formatting is string interpolation, not a module) |
| 1.11 | Test runner | `test` and `prop` blocks | Done |
| 1.12 | Formatter | One canonical output; `fmt(fmt(x)) == fmt(x)` | Done |
| 1.13 | Compiler as a service | `check --json`, `fix`, `explain`, `ctx`, `api`, `query` | Done |
| 1.14 | C interop | A real C library (SQLite) is callable | Done ([examples/sqlite.sq](../examples/sqlite.sq)) |
| 1.15 | Generation benchmark | 100 tasks written by language models in Python, Rust, Go and Siqod; first-try compile rate, test pass rate, tokens | Partly: run in five languages (TypeScript added) on 22 of the 100 tasks and on a set of 30 larger ones; the run of all 100 has not been made and no results are published ([protocol](../bench/gen/eval61/PROTOCOL.md)) |

1.15 is the most important package: claims about the language are measured, and the design is corrected by the results. It is repeated as the language changes.

## Phase 2: Power

| Item | Status |
|---|---|
| Structured concurrency and channels (`std.task`) | Done |
| Language server (`siq lsp`) | Done |
| Package manager with capabilities and lock files | Done; a registry is a local directory ([registry.md](registry.md)) |
| `comptime` | Done |
| Incremental compilation | Open: every build compiles the whole program ([performance.md](performance.md)) |
| Reference-count elision | Done: borrowed parameters and in-place update remove much of the counting, not all of it |
| macOS ARM64 | Done |

## Phase 3: Web

Frontend and backend share one language and one set of types.

| Item | Status |
|---|---|
| WASM backend | Done: WASI preview 1, and a browser build (`--web`) |
| DOM and Web API bindings (`std.web`) | Done: the part listed in [the `web` sheet](../spec/topics/web.md), not every Web API |
| Reactive UI library (`std.ui`) | Partly: layout, widgets and themes draw and are tested; not connected to a system window or a page ([ui-design.md](ui-design.md)) |
| HTTP server framework (`std.http`) | Done |
| PostgreSQL driver (`std.pg`) | Done, in Siqod |
| SQLite driver (`std.sqlite`) | Partly: reads and writes database files, in Siqod; SQL text is `SELECT` only (writes are functions) and a database in WAL mode cannot be written |

## Phase 4: Metal

| Item | Status |
|---|---|
| `freestanding` target | Partly: x86-64 (also UEFI) and RISC-V 64, and a first slice for RISC-V 32 ([mcu-design.md](mcu-design.md)); no ARM64 |
| Boot code, memory manager, interrupt handling | Done for x86-64, in [os/](../os/README.md) |
| Prototype kernel that boots in QEMU | Done (x86-64 UEFI) |
| SIMD | Done |
| Profile-guided optimization | Open (`siq profile` reports, it does not feed the optimizer) |

## Phase 5: Mobile and games

The GPU layer (`std.gpu`, a software reference device, a shader subset of Siqod) is designed in [gpu-design.md](gpu-design.md); code-made game art (SDF modelling, a baker, CPU lighting, tools for a model) in [art-design.md](art-design.md).

| Item | Status |
|---|---|
| iOS and Android targets | Done; an iOS device and an Android emulator only, no Android phone |
| Native UI bindings | Open for iOS and Android; `std.window` covers Windows, macOS and Linux (X11) |
| WebGPU, Vulkan and Metal bindings | Partly: Vulkan (`std.vulkan`, presenting to a window on Windows only); no WebGPU or Metal device |
| ECS | Open as a library; [examples/ecs](../examples/ecs/) shows one |
| Audio | Partly: mixing and synthesis; output on Windows and in the browser |
| Physics | Open |
| Hot reload | Done |

## Phase 6: Ecosystem

| Item | Status |
|---|---|
| The compiler rewritten in Siqod | Done: [selfhost/](../selfhost/README.md) builds itself; the Rust compiler is frozen as a seed of last resort |
| Translators from C, Rust, Python and TypeScript | Open (`siq bind` reads the declarations of a C header; it does not translate code) |
| Ports of widely used libraries with their known defects fixed | Open; the standard library has its own implementations of common formats and protocols |
| A public package registry | Open |

## Risks

| Risk | Mitigation |
|---|---|
| Models have never seen Siqod | Familiar syntax, a compact spec that fits in a prompt, diagnostics that teach, a large example corpus |
| Scope growth | Phase gates |
| Memory model is hard to change later | Kept small in phase 1, settled with benchmark data in phase 2 |
| Optimizer maturity | The absence of aliasing and visible purity give the optimizer an advantage; measured against C and Rust every phase |
