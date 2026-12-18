# Roadmap

Each phase ends with a gate: its tests and benchmarks must pass before the next phase starts. Detailed task status lives in [tasks.md](tasks.md).

## Phase 1: Core

Real programs compile to native executables, and the machine-facing toolchain works from day one.

| # | Work package | Done when |
|---|---|---|
| 1.1 | Language specification | [design.md](design.md); `spec/siqod.llms.md`, a complete summary under 4k tokens |
| 1.2 | Error-recovering lexer and parser | Every syntax error in a file is reported in one pass |
| 1.3 | Name resolution, modules | Unknown names, duplicates, naming rules, import cycles |
| 1.4 | Type checker | Inference, generics, traits, methods, exhaustive `match` |
| 1.5 | `Opt`, `Res`, `?`, contracts | Checked at compile time where possible, at run time otherwise |
| 1.6 | Effect checking | A function cannot perform an effect it does not declare |
| 1.7 | SIR and interpreter | `comptime` evaluation and `siq test` run on SIR |
| 1.8 | Native backend: x86-64, PE and ELF linker | `siq build` produces an executable with no external tools |
| 1.9 | Memory model | Value semantics, reference counting, copy-on-write; leak tests clean |
| 1.10 | Core library | `str`, `list`, `map`, `set`, `io`, `fs`, `fmt`, `math`, `time`, `json` |
| 1.11 | Test runner | `test` and `prop` blocks |
| 1.12 | Formatter | One canonical output; `fmt(fmt(x)) == fmt(x)` |
| 1.13 | Compiler as a service | `check --json`, `fix`, `explain`, `ctx`, `api`, `query` |
| 1.14 | C interop | A real C library (SQLite) is callable |
| 1.15 | Generation benchmark | 100 tasks written by language models in Python, Rust, Go and Siqod; first-try compile rate, test pass rate, tokens |

1.15 is the most important package: claims about the language are measured, and the design is corrected by the results.

## Phase 2: Power
Structured concurrency and channels, language server, package manager with capabilities and lock files, `comptime`, incremental compilation, reference-count elision, macOS ARM64.

## Phase 3: Web
WASM backend, DOM and Web API bindings, a reactive UI library, HTTP server framework, PostgreSQL and SQLite drivers. Frontend and backend share one language and one set of types.

## Phase 4: Metal
`freestanding` target on x86-64, ARM64 and RISC-V: boot code, memory manager, interrupt handling, and a prototype kernel that boots in QEMU. SIMD and profile-guided optimization.

## Phase 5: Mobile and games
iOS and Android targets, native UI bindings. Game engine core: WebGPU, Vulkan and Metal bindings, ECS, audio, physics, hot reload. The GPU layer (`std.gpu`, a software reference device, a shader subset of Siqod) is designed in `docs/gpu-design.md`; code-made game art (SDF modelling, a baker, CPU lighting, tools for a model) in `docs/art-design.md`.

## Phase 6: Ecosystem
Translators from C, Rust, Python and TypeScript; ports of widely used libraries with their known defects fixed; the compiler rewritten in Siqod; a public package registry.

## Risks

| Risk | Mitigation |
|---|---|
| Models have never seen Siqod | Familiar syntax, a compact spec that fits in a prompt, diagnostics that teach, a large example corpus |
| Scope growth | Phase gates |
| Memory model is hard to change later | Kept small in phase 1, settled with benchmark data in phase 2 |
| Optimizer maturity | The absence of aliasing and visible purity give the optimizer an advantage; measured against C and Rust every phase |
