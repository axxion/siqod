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

## Using it as a compiler

`selfhost build [PATH] [-o OUT] [--target windows|linux|macos] [--std DIR] [--check-leaks] [-g]` compiles the file or package at PATH (a directory with a `siq.toml`, or a file under a package's `src`; the working directory when absent). The output defaults to `target/NAME` for a package, or the file name with `.exe`/no extension. `--std` is the directory of the standard library sources (`compiler/std`; found automatically from the repository root or `selfhost/`). The target defaults to the host (macOS when `/usr/lib/dyld` exists). A program with errors is refused like `siq build` refuses it: the diagnostics are printed (sorted by position, as `siq check` prints them, but on standard output) and the status is 1, nothing is written. Warnings are printed and the program is built. `comptime` expressions are evaluated like the Rust compiler does, and a failing one is reported as `error[E0444]: ...` with its source line. Files written for Linux and macOS have no execute bit (SH.9d). A file is removed before it is written: macOS kills a process whose executable was rewritten in place.

`selfhost check [PATH...] [--json|--brief] [--std DIR]` prints what `siq check` prints (`ok` when there is nothing to report; status 1 on errors) for each file or package, with the file name and line of each package module. `compiler/tests/selfhost.rs` compares the output byte for byte on about 95 broken programs in `compiler/tests/diag` (every code the checker reports for a single file or package, human, JSON and one-line forms) and on mutated copies of the examples and benchmarks. Not yet: the capability checks of dependencies (`E0214`), import cycles (`E0213`) and `siq.lock` (SH.9c).

## Commands

| Command | Does what `siq` does |
|---|---|
| `selfhost run [FILE\|DIR] [--no-opt\|--opt=LIST] [-- ARGS]` | runs `main` on the interpreter (status 101 on a trap) |
| `selfhost test [FILE...] [--json]` | runs the tests and properties |
| `selfhost check [PATH...] [--json\|--brief]`, `selfhost build [PATH] [-o OUT] [--target T]` | diagnostics, executables |
| `selfhost fix [--all] [--dry-run] [FILE...]` | applies the machine-applicable fixes |
| `selfhost ctx FILE SYMBOL`, `selfhost api FILE\|std.MODULE`, `selfhost query type FILE:LINE:COL`, `selfhost query callers FILE FN` | signatures, public API, types and uses |
| `selfhost explain [CODE]`, `selfhost new NAME` | diagnostic codes, a new package |
| `selfhost lock [--release]`, `selfhost semver` | `siq.lock` and the public API check |
| `selfhost lsp` | the language server on standard input and output |

They print on standard output what `siq` prints on standard error (diagnostics, traps, errors). Every command takes `--std DIR` (found automatically from the repository root or `selfhost/`). `compiler/tests/selfhost_cli.rs` runs both binaries on the same inputs and compares output, status and written files.

## Bootstrap

```
cd compiler && cargo build                      # the Rust compiler
cd ../selfhost && ../compiler/target/debug/siq build        # stage 1: target/selfhost.exe, built by Rust
target/selfhost.exe build . --std ../compiler/std -o stage2.exe        # stage 2, built by stage 1
stage2.exe build . --std ../compiler/std -o stage3.exe                 # stage 3, built by stage 2
```

Stage 1, 2 and 3 are the same bytes (about 7 seconds per pass); `--target linux` and `--target macos` give the Linux and macOS executables, equal to `siq build --target linux` and `--target macos`. On an Apple Silicon Mac (M1) the macOS build of the compiler compiles itself in 7 seconds, stage 1 = stage 2 = stage 3. `compiler/tests/selfhost.rs` checks this, and that the executable of every test program is the Rust compiler's, byte for byte.

`selfhost sir FILE STD [rc] [comptime]` prints the lowered program (with reference counting, after `comptime` evaluation; with both, functions that wait are state machines), `selfhost sir FILE STD async` which functions suspend, `selfhost code FILE STD [rt]` its machine code. Run the other commands from this directory: `siq run -- lex FILE` or `siq run -- parse FILE`. `compiler/tests/selfhost.rs` compares both parts with the Rust ones on every source file of the repository and on broken copies.
