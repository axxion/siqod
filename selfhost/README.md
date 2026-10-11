# The compiler in Siqod

The long-term plan is a compiler written in Siqod. Each part is first checked against the Rust one:
on every source file of the repository, and on broken copies of them, the two must agree exactly.

| Part | Status |
|---|---|
| `src/lexer.sq` | Done. Prints what `siq lex` prints for the Rust lexer. |
| `src/tree.sq`, `src/parser.sq` | Done for valid programs: the same syntax tree as `compiler/src/parser.rs`, printed like `siq parse`. Error recovery and diagnostics are not reproduced. |
| `src/fmt.sq` | Done: same output as `compiler/src/fmt.rs`, including which texts it refuses. |
| `src/resolver.sq`, `src/stdlink.sq` | Done: name resolution, same output as `siq resolve`. |
| `src/types.sq`, `src/tyctx.sq` | Done: type collection, same output as `siq types`. |
| `src/typeck.sq`, `src/exhaust.sq`, `src/consteval.sq` | Done: type inference with exhaustiveness and contracts, same output as `siq typeck`. |
| `src/effects.sq`, `src/ownership.sq` | Done: same findings as `siq effects` and `siq ownership`. |
| `src/sir.sq`, `src/lower.sq`, `src/rc.sq` | Done: same SIR as `siq sir --lowered --rc`. |
| `src/x64.sq` | Done: the machine-code assembler, tested against the byte sequences of the Rust one. |
| `src/codegen.sq` | Done for Linux: the same machine code as `siq code`, byte for byte, with and without the runtime (heap values, closures, library operations, foreign calls). |
| `src/runtime.sq` | Done for Linux: the allocator, entry point and shared helpers, byte for byte as `runtime.rs`. |
| `src/sys.sq`, `src/tasks.sq` | Done for Linux: files, environment, clocks, tasks and channels, byte for byte as `sys.rs` and `tasks.rs`. |
| `src/runtime.sq`, `src/sys.sq`, `src/tasks.sq` (Windows parts) | Done: the Windows entry point, allocator on `VirtualAlloc`, `kernel32` system calls and fibers, plus `call_win64` in `codegen.sq`. |
| `src/elf.sq`, `src/pe.sq`, `src/bytes.sq` | Done: the ELF (static and dynamic) and PE writers; the executable of a program is byte for byte the Rust compiler's. |
| `src/qualify.sq`, `src/package.sq`, `src/front.sq` | Done: packages (`siq.toml`, `use pkg.x` modules, dependencies by `path`, qualified names), same lowered program as Rust. |
| `src/interp.sq`, `src/wide.sq`, `src/ctfe.sq` | Done: `comptime`. An SIR interpreter (same traps, fuel and recursion limit as `interp.rs`, 128-bit exact integer checks, the pure library operations) and the pass that puts the values in place of the calls, as `comptime.rs`; it runs between lowering and reference counting. |
| `src/build.sq` | Done: `selfhost build`, a usable compiler. |

## Using it as a compiler

`selfhost build [PATH] [-o OUT] [--target windows|linux] [--std DIR] [--check-leaks]` compiles the file or package at PATH (a directory with a `siq.toml`, or a file under a package's `src`; the working directory when absent). The output defaults to `target/NAME` for a package, or the file name with `.exe`/no extension. `--std` is the directory of the standard library sources (`compiler/std`; found automatically from the repository root or `selfhost/`). The target defaults to the host. It assumes a valid program (no diagnostics yet); `comptime` expressions are evaluated like the Rust compiler does, and a failing one is reported as `error[E0444]: ...` with status 1. Files written for Linux have no execute bit when the compiler runs on Windows.

## Bootstrap

```
cd compiler && cargo build                      # the Rust compiler
cd ../selfhost && ../compiler/target/debug/siq build        # stage 1: target/selfhost.exe, built by Rust
target/selfhost.exe build . --std ../compiler/std -o stage2.exe        # stage 2, built by stage 1
stage2.exe build . --std ../compiler/std -o stage3.exe                 # stage 3, built by stage 2
```

Stage 1, 2 and 3 are the same bytes (about 7 seconds per pass); `--target linux` gives the Linux executables, equal to `siq build --target linux`. `compiler/tests/selfhost.rs` checks this, and that the executable of every test program is the Rust compiler's, byte for byte.

`selfhost sir FILE STD [rc] [comptime]` prints the lowered program (with reference counting, after `comptime` evaluation), `selfhost code FILE STD [rt]` its machine code. Run the other commands from this directory: `siq run -- lex FILE` or `siq run -- parse FILE`. `compiler/tests/selfhost.rs` compares both parts with the Rust ones on every source file of the repository and on broken copies.
