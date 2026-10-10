# Tasks

Work proceeds top to bottom. A task is done when it is implemented, covered by tests, and `cargo test` passes. Tasks too large for one step are split here; tasks blocked on a decision are marked `[?]` with the question.

## Phase 1

- [x] 1.1 Language design v0.3
- [x] 1.2 Lexer and error-recovering parser
- [x] 1.13a JSON diagnostics, fixes, `siq explain`
- [x] 1.3 Name resolution: scopes, `use`, unknown names with suggestions, naming rules
- [x] 1.4a Type representation, declarations, signatures
- [x] 1.4b Inference for expressions, statements, closures
- [x] 1.4c Generics, traits, impls, method resolution
- [x] 1.4d Exhaustiveness and reachability of patterns
- [x] 1.5 `Opt` / `Res` / `?` conversions; `requires` / `ensures` / `invariant` checks
- [x] 1.6 Effect checking, inference and polymorphism; contracts must be pure
- [x] 1.9a Ownership checks: `mut` / `own` arguments, exclusivity, use after move
- [x] 1.7a SIR design (SSA) and lowering from the AST
- [x] 1.7b SIR interpreter (`comptime`, tests); `siq test` runs
- [x] 1.8a x86-64 instruction encoder
- [x] 1.8b Instruction selection, linear-scan register allocation
- [x] 1.8c PE/COFF linker; first native Windows executable
- [x] 1.8d ELF linker; Linux executables
- [x] 1.9b-1 Reference counting in SIR (Perceus-style `dup`/`drop` from liveness), checked by a shadow-count mode of the interpreter
- [x] 1.9b-2 Runtime allocator and writable data sections (PE, ELF)
- [x] 1.9b-3 Native aggregates: structs, tuples, enums, closures, strings, lists; copy-on-write; leak and use-after-free checks
- [x] 1.10a Standard library as Siqod source: `use std.x` modules, `@intrinsic` declarations, `io`, `math`, methods of `List`, `Str`, `Opt`, `Res`
- [x] 1.10b `Map` and `Set`
- [x] 1.10c-1 `fs` and `env`: modules, checking, interpreter, `siq run -- args`
- [x] 1.10c-2 Native `fs` and `env` (Windows API, Linux system calls)
- [x] 1.11 `siq test` with `prop` blocks
- [x] 1.12 `siq fmt`
- [x] 1.13b `siq fix`, `siq ctx`, `siq api`, `siq query`
- [x] 1.14a C interop on Windows: `extern "c"` calls, `@link`, `Ptr` basics
- [x] 1.14b C interop on Linux: dynamic executables (interpreter, `DT_NEEDED`, GOT)
- [x] 1.14c C strings and raw memory: NUL-terminated strings, reads and writes through `Ptr`
- [x] 1.14d `@layout(c)` structs: C field layout, passing and reading them through `Ptr`
- [x] 1.15a Generation benchmark harness: tasks, cases, reference solutions, scorer
- [x] 1.15b Benchmark tasks 21-40
- [x] 1.15c Benchmark tasks 41-60
- [x] 1.15d Benchmark tasks 61-80
- [x] 1.15e Benchmark tasks 81-100
- [?] 1.15f Run the benchmark with language models: which models and API access? (Decided after the task set reaches 100.)
- [x] 1.10d-1 Native parity: slices, string methods (written in Siqod over a few native primitives)
- [ ] 1.10d-2 Native parity: list methods (`map`, `filter`, `sort`, `join`, ...)
- [ ] 1.10d-3 Native parity: `show` for floats; every benchmark reference runs natively with the interpreter's output
- [ ] 1.10e `std.time`: clocks and durations
- [ ] 1.10f `std.json`: parsing and printing, `@derive(Json)`
- [ ] 1.14e A real C library: SQLite through `extern "c"`

## Phase 2

- [ ] 2.1 Structured concurrency: tasks, `!async`, channels
- [ ] 2.2 Language server (`siq lsp`)
- [ ] 2.3 Package manager: manifests, capabilities, lock files
- [ ] 2.4 `comptime` evaluation and `@derive` through it
- [ ] 2.5 Incremental compilation
- [ ] 2.6 Reference-count elision
- [ ] 2.7 macOS ARM64 backend
- [x] `spec/siqod.llms.md`

## Log

- **1.2** Lexer with newline-sensitive statement ends, string interpolation, error recovery; recursive-descent parser covering the full syntax. Common mistakes (`&&`, `;`, chained comparisons) carry fixes.
- **1.3** `resolve.rs`. Unknown names, types and effects with spelling suggestions (OSA distance), duplicates, no shadowing, naming rules with automatic case conversion, placement of `self` / `Self` / `break`, unused bindings.
- **1.4a** `types.rs`: hash-consed types. `tyctx.rs`: two-pass collection of layouts and signatures, aliases with cycle detection, arity checks, infinite-size structs. Recursive enums are boxed implicitly.
- **1.4b** `typeck.rs`: unification with bidirectional propagation of expected types. Literal polymorphism without implicit int-to-float conversion, struct literals with missing-field fixes, `some(...)` / `ok(...)` wrapping fixes, generic instantiation, call-site parameter modes, immutable assignment. Semantic passes are skipped after syntax errors.
- **1.4c** Prelude written in Siqod (`Order`, standard traits). Impl collection, orphan rule, duplicate impls, missing trait methods with signature stubs, signature conformance, derive validation. Method lookup across inherent impls, trait impls, defaults, derived and built-in traits, generic bounds and `dyn`. Associated functions, mutable receivers, deferred trait obligations for bounds and operators, user-defined `Iter` and `Index`.
- **1.4d** `exhaust.rs`: Maranget usefulness with witnesses. Non-exhaustive matches list the missing patterns and insert arms; unreachable arms; `_` covering few variants; refutable `let` / `for`.
- **1.5** `?` rules (enclosing return type, no `Opt`/`Res` mixing), automatic error wrapping into a unique holding variant or through `From`, recorded per `?` for lowering. Discarded `Res` is an error with a `?` or `let _ =` fix. `consteval.rs` checks contracts against literal arguments, struct literals and constants at compile time.
- **1.6** `effects.rs`: declared effects enforced at the first offending call with an insert-the-effect fix; private functions inferred to a fixpoint; effect parameters for higher-order functions; pure contracts and constants; `unsafe { }` required for `asm` and foreign calls; `with` handlers discharge effects; unused declared effects warn. Until the standard library has signatures, calls through `std.fs`, `std.net`, ... imply that effect.
- **1.9a** `ownership.rs`: flow-sensitive use-after-move (branches merge, diverging branches excluded, loops checked for a second iteration), no moving borrowed parameters or closure captures, `mut` arguments must be mutable places, exclusivity of overlapping place arguments including `mut self` receivers. Fixes insert `.clone()`.
- **1.7a** `sir.rs`: SSA with block parameters, printer, verifier with dominance checks. `lower.rs`: Braun et al. SSA construction, monomorphization on demand, closure lifting, copy-in/copy-out `mut` parameters, pattern decision chains, `?` with error conversion, contracts and `assert` as traps, `defer`, `break` values. Library calls stay `builtin` instructions until the core library exists (1.10). `siq sir` prints the IR.
- **1.7b** `interp.rs`: SIR interpreter with copy-on-write values, width-checked integer arithmetic, traps with call traces, recursion and fuel limits, structural `Eq`/`Ord`/`Show`/`Hash`/`Default`, and an interim set of list, string and option operations. `driver.rs` holds the shared pipeline; `siq run` and `siq test` execute programs. End-to-end tests in `tests/run.rs`.
- **1.8a** `x64.rs`: encoder for integer, memory, control-flow and scalar SSE2 instructions with REX/ModRM/SIB, shortest displacements, RIP-relative operands, labels and linker relocations. Tested byte-for-byte and by executing generated functions on the host CPU.
- **1.8b** `codegen.rs`: SIR to x86-64 for scalar code (all integer widths, `Bool`, `Char`, `Float`, calls, control flow). Block-level liveness, linear-scan allocation with callee-saved registers for values live across calls and spill slots under pressure, parallel moves for block and call arguments, width-exact overflow, division and shift traps. Differential tests run native code against the interpreter. Aggregates follow with the memory model (1.9b); float `%` uses `x - trunc(x/y)*y` until the runtime provides `fmod`.
- **1.8c** `pe.rs` writes PE32+ console executables (imports, IAT, an empty relocation block for ASLR, zero timestamps for reproducibility); `runtime.rs` emits the entry point and the `print` and `trap` routines bridging System V to the Windows x64 convention. String literals are static `[rc = -1 | len | bytes]` objects. `siq build` produces a 2 KB hello world; traps print `error: <message>` and exit with 101. Tests run the executables.
- **1.8d** `elf.rs` writes static position-independent ELF executables (one R+X segment, non-executable stack); the Linux runtime uses `write` and `exit_group` system calls with no libc. Hello world is 663 bytes. `siq build --target linux` cross-compiles from any host. CI (`.github/workflows/ci.yml`) runs the test suite and native hello world on Ubuntu and Windows.
- **1.9b-1** `rc.rs`: `dup`/`drop` insertion from instruction-level liveness after critical-edge splitting; parameter modes decide borrowing. The interpreter's shadow-count mode models copy-on-write and reports use after free, double free and leaks; `tests/rc.rs` runs structs, enums, options, results, closures, lists and early returns with zero leaks. Runtime calls now count as clobbering in register allocation.
- **1.9b-2** Runtime allocator: process heap on Windows; on Linux size-class free lists (16 B to 2 KiB) over 1 MiB `mmap` chunks, large blocks mapped individually. Zero-initialized data sections (PE `.data`, ELF bss segment) hold allocator state and a live-block counter; `--check-leaks` exits with 102 when blocks are alive at exit. Tests run an allocator stress program as a native executable.
- **1.9b-3** Native heap values: structs, tuples, enums (payload-less enums as tags, payload-less variants as static objects), closures (trampoline loads the captures; each closure carries its capture drop), lists, strings (concat, `show` for integers, booleans and chars, equality, length in code points). Generated drop function per type; copy-on-write updates in place when unique. Register allocation keeps operands read after an internal allocation in callee-saved registers. Tests run programs natively and on the interpreter with identical output and no leaks. Core list and string methods have signatures until the standard library lands.
- **1.10a** `std/core.sq`, `std/io.sq`, `std/math.sq` compiled into `siq` (`stdlib.rs`) and merged under qualified names when imported; library spans follow the user text so they never collide, and library diagnostics are filtered (errors there are compiler bugs). `@intrinsic` functions and methods lower to runtime operations; `Opt`/`Res` methods and `math` are plain Siqod. Module members resolve with spelling suggestions (E0209); a missing `!io` group is reported once. Native `panic`, `math.sqrt`.
- **1.10b** `Map[K, V]` and `Set[T]` are plain Siqod in `core`: sorted keys with binary search, so lookups are O(log n), iteration is ordered and output is deterministic. Insertion is O(n) for now; a B-tree can replace it without an API change. New list intrinsics `insert`, `remove`, `set`; native helpers for them and for string ordering. In a call, `x.f(...)` prefers a method over a field of the same name.
- **1.10c-1** `std.fs` (`read_text`, `write_text`, `append_text`, `exists`, `remove`, `create_dir`, `list_dir`; failures as `fs.Err` holding the path) and `std.env` (`args`, `get`), with `!fs` and `!env` in their signatures. Module-qualified types and patterns (`fs.Err`, `fs.Err.NotFound(p)`) resolve to the library items; unknown members are E0209. Inside a library module, its own items are written qualified, as users write them. `siq run file.sq -- args` passes arguments.
- **1.10c-2** `sys.rs`: the system interface under `std.fs` and `std.env` (read, write, exists, remove, create_dir, list_dir, args, environment) as native routines, emitted only when used. Linux uses system calls; argv and envp come from the initial stack. Windows uses kernel32 only, with UTF-16 conversion and the Microsoft C runtime's command-line rules. Error variants and sorting are Siqod, shared by both targets and the interpreter. Library modules see each other by their own names regardless of user aliases. A test runs the same file and argument program natively and on the interpreter. File text is not yet validated as UTF-8.
- **1.11** `prop` blocks lower to functions of their inputs. `prop.rs` generates values for numbers, `Bool`, `Char`, `Str`, tuples, lists, structs, enums (leaf variants at small sizes), `Map` and `Set` (sorted, distinct keys), with sizes growing over 100 cases from a seed derived from the name. Failing inputs shrink greedily (toward zero, empty, shorter, earlier field-less variants) and are reported as literals; `siq test` shows case counts, `--json` adds `cases`. Generated structs bypass invariants for now.
- **1.12** `fmt.rs`: a token-level formatter. Line breaks stay as written (they end statements); blank lines collapse to one and disappear next to braces; spacing follows per-token-pair rules with roles for unary `-`/`*` and closure bars; indentation is one level per line with open brackets, plus one for continuation lines (method chains, contract clauses, trailing operators). Comments and literals pass through. Files with syntax errors are not touched. `siq fmt [--check]`. Tests check a canonical layout, token preservation, idempotence, and that the library and examples are already formatted. No line wrapping yet.
- **1.13b** `tools.rs`. `siq fix` re-checks and applies non-overlapping patches in rounds, then formats; spelling suggestions and `todo()` placeholders are guesses, applied only with `--all` (`"safe"` in JSON). `siq ctx` prints a symbol's signature, contracts and docs plus the definitions of the types it mentions, or a type's public methods; `Type.method` and library symbols work. `siq api` lists public items of a file or `std.<module>` without bodies or private fields. `siq query type` gives the innermost expression or binding type at a position; `siq query callers` finds uses of functions and methods, including inside interpolations.
- **1.14a** Foreign calls on Windows: `@link("lib")` picks the DLL (default: the C runtime, `msvcrt.dll`); imports are grouped per DLL after the runtime's kernel32 functions and relocations remapped. Calls follow the Windows x64 convention (positional register slots for integers and floats, stack arguments above the shadow space, aligned stack); narrow C results are extended. `Ptr[T]` is a scalar address with `null`, `from_addr` (`!unsafe`), `is_null`, `addr`; built-in types resolve associated functions from the library (`Ptr.null()`, new `List.with_capacity`). Foreign names keep their spelling; built-in value names cannot be rebound. Tested against kernel32 and msvcrt, including a seven-argument call.
- **1.14b** Programs calling C link into dynamic position-independent executables (`elf::link_dynamic`): `PT_PHDR`, `PT_INTERP` (`/lib64/ld-linux-x86-64.so.2`), `PT_DYNAMIC` with `DT_NEEDED`, symbol, string, hash and `GLOB_DAT` relocation tables, a GOT bound at load (`DF_BIND_NOW`); everything else stays static and unchanged. The C runtime means `libc.so.6` and `libm.so.6`. Calls use System V (stack arguments, `al` for variadic callees). A unit test parses the produced dynamic section; a Linux test runs `labs`, `pow`, `ldexp`, `getpid` and a seven-argument `syscall`.
- **1.14c** `Ptr[T]` gains `alloc` (zeroed), `free`, `read`, `write`, `offset` for numbers, `Bool`, `Char` and pointers, laid out as in C; `Str.to_c` and `Str.from_c` copy strings across. The interpreter models raw memory as separate blocks, so out-of-bounds access, use after free and double free trap; native code uses the runtime allocator (leak checks include raw blocks). Built-in `Str` resolves associated functions. Tests compare interpreter and native runs and pass strings to `strlen`, `atoi` and `getenv`.
- **1.14d** `@layout(c)` structs get C offsets (natural alignment, or none with `@packed`), size and alignment (`TyCtx::c_layout`); fields must be numbers, `Bool`, `Char` or `Ptr` and the struct not generic (E0307). `Ptr` of such a struct allocates, offsets, reads (into a new Siqod value) and writes field by field, in the interpreter and natively. Tests check offsets byte for byte on both, and read a `SYSTEMTIME` filled by `GetSystemTime`. Structs are passed to C by pointer; by-value passing and nested C structs come later.
- **1.15a** `bench/gen`: 20 tasks stated in plain language with cases generated from reference implementations (`make_tasks.py`); programs read arguments and print one line, so Python, Rust, Go and Siqod are judged alike. `run.py` checks or compiles each solution, runs the cases and reports compile rate, pass rate and tokens per task. Siqod reference solutions pass every case (98 tokens per task) and are run by the test suite. The standard library gained what the tasks need: `Str.split`, `chars`, `parse_int`, `parse_float`, `starts_with`, `ends_with`, `replace`, `repeat`, `find`, `List.join`, `Char` classification and codes; numeric conversion `x.to[T]()` with explicit method generics.
- **spec** `spec/siqod.llms.md`: the language in one page for models: program shape, names, types, control flow, functions and parameter modes, data types and matching, traits and generics, errors, effects, contracts and tests, the standard library, foreign code, and a table of common mistakes with their fixes. Every `siqod` block is checked by the test suite and must produce no diagnostics.
- **1.15b** Tasks 21-40: primes, factorials, powers, digit sums, string reversal and casing, word statistics, averages, sorting, Collatz, Pascal's triangle, leap years, Hamming distance, acronyms. All 40 Siqod references pass (88 tokens per task).
- **1.15c** Tasks 41-60: matrices in text, ISBN and Luhn checks, base conversion, frequency, running sums, pair counting, rotation, chunking, zipping, interleaving, prime counting, perfect and Armstrong numbers. All 60 references pass (93 tokens per task).
- **1.15d** Tasks 61-80: an RPN evaluator, an account and an inventory, unit conversion, shapes, grades, coin change, clock and calendar arithmetic, tic-tac-toe, nesting depth, case conversion, number words, look-and-say, prime factors, LCM, triangles, a queue. Writing the references found two language gaps, now fixed: assignments as match arms (`Deposit(n) => balance += n`), and explicit method generics leaking into methods of the receiver chain. All 80 references pass (105 tokens per task).
- **1.15e** Tasks 81-100: binary search, inversions, maximum subarray, common prefix, edit distance, longest increasing subsequence, knapsack, coin change, grid paths, islands, shortest paths, topological order, cycle detection, Catalan numbers, n-queens, permutations, subset sum, word break, matrix product, Sudoku validation. All 100 references pass (119 tokens per task). Built-in names (`ok`, `none`, ...) as variables are now listed among common mistakes; the reference test also keeps the spec under 16k characters.
- **1.10d-1** Slices lower to `slice(x, lo, hi)` without range values and panic out of bounds (the interpreter used to clamp). String methods (`chars`, `split`, `parse_int`, `find`, `contains`, `starts_with`, `ends_with`, `replace`, `repeat`, `trim`, `upper`, `lower`) and `Char.is_digit`, `is_space`, `from_code` are now Siqod over native primitives `byte_len`, `byte_at`, `byte_slice`, `Str.join_all` and `Char.from_code_unchecked`, so the interpreter and native code run the same code; whitespace and case are ASCII. Native helpers slice strings by code point and lists with new references. Remaining native gaps in the benchmark references are list methods.
