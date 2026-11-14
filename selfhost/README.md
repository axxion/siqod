# The compiler in Siqod

The long-term plan is a compiler written in Siqod. Each part is first checked against the Rust one:
on every source file of the repository, and on broken copies of them, the two must agree exactly.

| Part | Status |
|---|---|
| `src/lexer.sq` | Done. Prints what `siq lex` prints for the Rust lexer. |
| `src/tree.sq`, `src/parser.sq` | Done: the same syntax tree as `compiler/src/parser.rs`, printed like `siq parse`, and the same syntax errors with the same recovery (lexer and parser diagnostics, messages and fixes included). |
| `src/fmt.sq` | Done: same output as `compiler/src/fmt.rs`, including which texts it refuses. |
| `src/resolver.sq`, `src/stdlink.sq` | Done: name resolution, same output as `siq resolve`. |
| `src/types.sq`, `src/tyctx.sq` | Done: type collection, same output as `siq types`. |
| `src/typeck.sq`, `src/exhaust.sq`, `src/consteval.sq` | Done: type inference with exhaustiveness and contracts, same output as `siq typeck`. |
| `src/effects.sq`, `src/ownership.sq` | Done: same findings as `siq effects` and `siq ownership`. |
| `src/sir.sq`, `src/lower.sq`, `src/rc.sq` | Done: same SIR as `siq sir --lowered --rc`. |
| `src/coro.sq` | Done: functions that wait as stackless state machines, after reference counting, as `compiler/src/coro.rs` (`sir FILE STD async` prints the analysis as `siq sir --async`; `sir FILE STD rc comptime` the program after it). |
| `src/opt.sq` | Done: the SIR optimizer (constant folding, trivial block parameters, branch and CFG simplification, dead code, inlining, scalar replacement of structs, tuples and enums, loop-invariant code motion and bounds-check removal in counted loops), the same program as `compiler/src/opt.rs` leaves, between `comptime` and reference counting; `build --no-opt`, `--opt=LIST`, dump commands `opt`/`noopt`/`opt=LIST`. |
| `src/x64.sq` | Done: the machine-code assembler, tested against the byte sequences of the Rust one. |
| `src/codegen.sq` | Done for Linux: the same machine code as `siq code`, byte for byte, with and without the runtime (heap values, closures, library operations, foreign calls). |
| `src/runtime.sq` | Done for Linux: the allocator, entry point and shared helpers, byte for byte as `runtime.rs`. |
| `src/sys.sq` | Done for Linux: files, environment and clocks, byte for byte as `sys.rs`. Tasks need nothing of the system: their scheduler is `std.task` itself. |
| `src/runtime.sq`, `src/sys.sq` (Windows parts) | Done: the Windows entry point, allocator on `VirtualAlloc` and `kernel32` system calls, plus `call_win64` in `codegen.sq`. |
| `src/netsys.sq` | Done: `std.net` natively (Linux system calls, Windows ws2_32, macOS libSystem), byte for byte as `net.rs`; `host.sq` passes the operations of interpreted programs to it. |
| `src/runtime.sq` (freestanding part) | Done: `--target freestanding`, an image without system calls (console buffer, static arena, the entry returns the status), byte for byte as `runtime::emit_freestanding`. |
| `src/elf.sq`, `src/pe.sq`, `src/bytes.sq` | Done: the ELF (static and dynamic) and PE writers; the executable of a program is byte for byte the Rust compiler's. |
| `src/dwarf.sq`, `src/pdb.sq` | Done: `build -g`, the DWARF sections (functions, lines, frames) and symbols after ELF images and in a `__DWARF` segment of Mach-O images, and for Windows a program database next to the executable (with the debug directory and unwind information in the image), byte for byte as `dwarf.rs` and `pdb.rs`. |
| `src/a64.sq`, `src/x64.sq` (AArch64 part), `src/macho.sq`, `src/runtime.sq` (macOS part) | Done: macOS on Apple Silicon. The AArch64 instruction words, the translation of the assembler's x86-64 instructions into them, the macOS entry point, crash handler and system-call shim over libSystem, and the signed Mach-O writer, as `a64.rs`, `x64.rs`, `runtime.rs` and `macho.rs`; byte for byte the Rust compiler's executables. |
| `src/qualify.sq`, `src/package.sq`, `src/front.sq` | Done: packages (`siq.toml`, `use pkg.x` modules, dependencies by `path`, qualified names), same lowered program as Rust. |
| `src/interp.sq`, `src/wide.sq`, `src/ctfe.sq` | Done: `comptime`. An SIR interpreter (same traps, fuel and recursion limit as `interp.rs`, 128-bit exact integer checks, the pure library operations) and the pass that puts the values in place of the calls, as `comptime.rs`; it runs between lowering and reference counting. |
| `src/diag.sq`, `src/check.sq` | Done: diagnostics as `diag.rs` and `source.rs` have them (code, severity, message, span, fixes, notes) and the three renderers (human, `--json`, `--brief`); `selfhost check`. Every pass reports with the messages, notes, fixes and spelling suggestions of its Rust counterpart: lexer, parser, resolver, type collection, type checking (exhaustiveness witnesses, contracts, `?` rules, traits and methods), effects, ownership, `comptime`, package modules (`E0201`, `E0205`, `E0212`). |
| `src/build.sq` | Done: `selfhost build`, a usable compiler. |
| `src/runner.sq`, `src/host.sq`, `src/interp.sq` | Done: `selfhost run`, the SIR interpreter as a program runner (effects through the host closure, traps with a trace, status 101). Tasks are state machines the scheduler of `std.task` runs; the interpreter only keeps the scheduler's word, boxed values and the failures of tasks. |
| `src/tester.sq`, `src/props.sq` | Done: `selfhost test`, the `test` and `prop` runners (generation and shrinking as `prop.rs`). |
| `src/tools.sq`, `src/toolcli.sq`, `src/explain.sq`, `src/codes.sq`, `src/scaffold.sq` | Done: `fix`, `ctx`, `api`, `query`, `explain`, `new`. |
| `src/lsp.sq` | Done: `selfhost lsp`, the language server (the editor queries are in `tools.sq`). |
| `src/manifest.sq`, `src/lockfile.sq`, `src/sha256.sq`, `src/release.sq` | Done: the manifest reader, dependency resolution, `siq.lock` (SHA-256), `lock`, `semver`; dependency capabilities (`E0214`) and import cycles (`E0213`) are reported by `package.sq`. |
| `src/main.sq`, `src/toolcli.sq`, `src/stdgen.sq`, `src/stdsrc.sq` | Done: the command line of `siq` (R.2a): every command and option of `compiler/src/main.rs`, with the standard library inside the executable. |

## It is `siq`

The package is named `siq` and builds `target/siq` (`target/siq.exe` on Windows): the command `siq` with every command of `compiler/src/main.rs`, printing the same text on the same streams (diagnostics, traps, `wrote` lines and errors on standard error, what a command is for on standard output) with the same exit statuses. `bootstrap/bootstrap.sh` and `bootstrap/bootstrap.ps1` build it from scratch and install it as `bin/siq` (see the README at the top).

| Command | Does |
|---|---|
| `siq run [FILE\|DIR] [--no-opt\|--opt=LIST] [-- ARGS]` | runs `main` on the interpreter (status 101 on a trap) |
| `siq test [FILE...\|std.MODULE...] [--json]` | runs the tests and properties |
| `siq check [PATH...] [--json\|--brief]` | diagnostics (`ok`, or status 1 on errors) |
| `siq build [PATH] [-o OUT] [--target windows\|linux\|macos\|freestanding\|wasm] [--check-leaks] [-g]` | executables (with the execute bit on Linux and macOS hosts) |
| `siq fmt [--check] [FILE...]`, `siq fix [--all] [--dry-run] [FILE...]` | formats in place, applies the machine-applicable fixes |
| `siq ctx FILE SYMBOL`, `siq api FILE\|std.MODULE`, `siq query type FILE:LINE:COL`, `siq query callers FILE FN` | signatures, public API, types and uses |
| `siq explain [CODE]`, `siq new NAME`, `siq version`, `siq help` | diagnostic codes, a new package, the version, the usage |
| `siq lock [--release]`, `siq semver` | `siq.lock` and the public API check |
| `siq lsp` | the language server on standard input and output |
| `siq lex\|parse\|resolve\|types\|typeck\|effects\|ownership FILE`, `siq sir FILE [--lowered [--rc]] [--async]`, `siq code FILE [--rt]` | the developer dumps of the Rust compiler, the same text |

Without a file, the commands work on the package around the working directory. The standard library is inside the executable (`src/stdsrc.sq`, generated from `compiler/std` by `siq stdsrc compiler/std src/stdsrc.sq`; `compiler/tests/selfhost_cli.rs` fails while it is not current); every command takes `--std DIR` to use a library directory instead. `build` refuses a program with errors as the Rust compiler does (diagnostics sorted by position, status 1, nothing written), prints the warnings of one it builds, and removes a file before writing it (macOS kills a process whose executable was rewritten in place). `comptime` expressions are evaluated as in the Rust compiler; a failing one is `error[E0444]` with its line. Left: a package found from the working directory is named by a path relative to it (`src/main.sq`), where the Rust compiler shows the absolute path (SH.9b2); the Rust compiler adds the system's words to `cannot read` errors.

`compiler/tests/selfhost_cli.rs` runs both compilers on the same inputs and compares both streams, the status and the files written; `compiler/tests/selfhost.rs` compares every part with the Rust one on every source file of the repository and on broken copies, and the executables of the test programs byte for byte. The older spellings the tests use name the library directory after the file: `siq sir FILE STD [rc] [comptime] [async] [opt|noopt|opt=LIST]`, `siq code FILE STD [rt]`, `siq types FILE STD` (with the `S` lines of the items checked completely in `typeck`), `siq psir PATH STD [rc]` for packages, `siq fmtdump FILE` (the formatted text, or `!`).

## Bootstrap

```
bootstrap/bootstrap.sh                 # Linux, macOS: seed -> stage 1 -> stage 2 -> stage 3, installed as bin/siq
powershell -File bootstrap\bootstrap.ps1   # Windows: the same, bin\siq.exe
```

The seed is the Rust compiler in `compiler/` (built with cargo), or an executable named by `SIQ_SEED` (checked against `bootstrap/seeds.sha256`). Stage 2 must equal stage 3 byte for byte; while the two compilers are in lockstep stage 1 equals them too (about 7 seconds per pass on a desktop x86-64 machine and on an M1). By hand:

```
cd compiler && cargo build --release
cd ../selfhost && ../compiler/target/release/siq build      # stage 1: target/siq(.exe), built by Rust
target/siq build . -o stage2                                 # stage 2, built by stage 1
./stage2 build . -o stage3                                   # stage 3, built by stage 2
```

`--target linux`, `--target macos` and `--target windows` give the executables for the other systems from any host, equal to the Rust compiler's. `compiler/tests/selfhost.rs` checks the chain for every target and runs the bootstrap script.
