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
| Windows runtime, executable writers | Later. |

Run it from this directory: `siq run -- lex FILE` or `siq run -- parse FILE`. `compiler/tests/selfhost.rs` compares both parts with the Rust ones on every source file of the repository and on broken copies.
