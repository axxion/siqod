# The compiler's own time and memory (item 9.794)

What the compiler spends compiling, measured, with the changes the numbers justified and a ranked plan for the rest. The design target (`design.md` section 14) is 100,000 lines checked incrementally in under one second; there is no incremental build, so the first question was where a full build goes. Numbers are Windows x86-64 on a shared machine (other builds were running: wall times are the minimum of 5 interleaved runs and still vary by 2 to 60 percent; memory is the peak working set of the process and is stable to 1 percent). Linux and macOS were not re-measured. Nothing here is a model: every figure is a run of this tree.

## The census: `siq check --stats` and `siq build --stats`

Hidden flags (like `--time-passes`, which keeps its table). They print on standard error, after the usual answer, one row per stage of the compiler: wall time, share, marks, and three memory columns read from the system at the end of the stage: the resident set (`held`), its peak so far (`peak`), and how much the peak grew during the stage (`grew`). The allocator of a Siqod program never returns a small block to the system, so the resident set is the program's footprint, and `grew` says which stage pushed the peak. Windows reads `K32GetProcessMemoryInfo`, Linux `/proc/self/status`; elsewhere the cells are `-`. The counters of `--time-passes` (functions, instructions, values, blocks, bytes of code) follow. Off by default: without the flag no memory is read. The stages are the ones the timer of `selfhost/src/timing.sq` already marked; `check --stats` adds `check: releases, anchors`. Test: `compiler/tests/compile_stats.rs`.

What it does not give: bytes by allocation site or by type. The allocator counts bytes asked for only in a program built to count (`siq bench`, `siq profile --allocs`) and has no live-byte count; the one census by size class (`SIQ_ALLOC_CENSUS=1`, Linux, `performance.md` section 9.732) says the compiler building itself makes 470 million blocks, 85 percent of them 64 bytes or less, and that the padding and headers are 54 percent of its small heap. A live-bytes-by-type count needs an allocator change and is plan item 5 below.

## The compiler building itself, stage by stage (`siq build --stats`, 143,909 lines, one run, 37 s)

| stage | ms | share | held MiB | peak grew MiB |
|---|---:|---:|---:|---:|
| load, lex, parse | 1,600 | 4.2% | 325 | 376 |
| link library text | 1,704 | 4.5% | 569 | 192 |
| resolve | 409 | 1.0% | 632 | 64 |
| typeck | 2,497 | 6.6% | 934 | 316 |
| effects, bounds, contracts, ownership | 3,106 | 8.2% | 940 | 5 |
| lower (SIR) | 2,498 | 6.6% | 1,112 | 160 |
| optimize | 10,171 | 27.1% | 1,284 | 172 |
| reference counts | 1,008 | 2.6% | 1,382 | 98 |
| coroutines, reach | 3,861 | 10.3% | 1,201 | 0 |
| codegen per function (5,660 functions: analysis, intervals, allocation, frame, emit) | 4,459 | 11.9% | 1,424 | 86 |
| runtime, traces | 311 | 0.8% | 1,484 | 268 |
| link, write (35.4 MB image) | 705 | 1.8% | 1,463 | 532 |
| file write and the rest | 4,894 | 13.0% | 1,461 | 0 |
| total | 37,443 | | | 2,269 peak |

Reading: the front end (through ownership) is 25 percent of the time and 940 MiB; the middle (lower, optimize, reference counts) 36 percent; codegen 12 percent. The peak is not where the live set is largest: 1.4 GiB are live when codegen ends, and the last two stages add 800 MiB of transient copies of the image, which is a `List[Int]` of 35.4 million elements (8 bytes a byte: 283 MiB a copy). The last row is mostly the operating system: the write of the 35 MB executable is one `WriteFile` call (the library's `write_at`; there is no chunking and no flush per write) and takes 0.4 to 1.2 s on a quiet disk, up to 5 s while other builds write, and copying the same file with `cp` takes 1.0 to 2.1 s here (see the section on the image as bytes below). A second run on a quieter moment took 29.6 s with the same shape.

`siq check` of the compiler (new code, 8.2 s): load, lex, parse 15%, link library text 21%, resolve 5%, typeck 30%, effects 14%, bounds 7%, ownership 4%, releases 3%; 955 MiB peak, 327 MiB of it held after parsing the compiler's 143,909 lines (2.4 KB a source line).

## What was wrong, found with the sampling profiler (`siq profile --folded` of the compiler checking itself)

Before the change, 68 percent of `siq check` of the compiler was the effect check (`effects.analyze`), and 62 percent `reaches_raw` alone. Three causes, all quadratic:

1. `effects.reaches_raw` asks whether a function reaches a raw primitive by a depth-first search over the calls, and kept its memo in the walker. A walker is made for every function (and for every closure), so each function searched the whole graph below it again, with a `List[Str]` for the functions seen (a linear `contains` at every edge: 20 percent of the time by itself). The memo is now one table shared by all walkers (`Cx.raw_memo`, a `Shared[Map]`: the answer depends on the program only), the seen set is a map, and a search that finds a primitive memoizes every function on the way to it, not only the first.
2. `ast.walk` and `ast.walk_block` threaded their list through the recursion as `out=walk(x,out)`; a list passed by value is copied by the first push, so each node copied the whole accumulator (17 percent of the check; `sha256_compress` is one function of thousands of expressions). `walk_into` and `walk_block_into` take it as `mut` and append in place; `walk` and `walk_block` keep their signatures.
3. `Cx.module_of` looked at every item of the program for each type path it lowered (a quarter of what was left after 1 and 2). It is now memoized per module being read and name (`Cx.module_memo`, reset where `collect` sets the items).

Outputs are identical (the stage 1, 2 and 3 compilers have one hash).

| measured (Windows, minimum of 5, same inputs) | before | after |
|---|---:|---:|
| `siq check` of the compiler (143,909 lines) | 35,419 ms, 945 MiB | 8,990 ms, 954 MiB |
| `siq build` of the compiler by itself | 57,172 ms, 2,259 MiB | 51,699 ms, 2,269 MiB |
| `siq check` of `bench/ai-written/mandelbrot.sq` | 1,807 ms | 359 ms |
| `siq build` of mandelbrot | 2,246 ms | 634 ms |
| `siq check` of `examples/kvstore` / `siq build` | 602 / 942 ms | 348 / 733 ms |
| `siq check` / `siq build` of the `std.ui` test package (gallery) | 896 / 2,578 ms | 592 / 2,105 ms |
| `siq check` of a hello world | 102 ms | 88 ms |

Mandelbrot (item 9.792): the outlier was the effect check, 73 to 80 percent of its compile (2.4 to 3.9 s of 3 to 5 s), because it calls `hash.sha256_bytes`: `use std.crypto` brings `sha256_compress` and its siblings (rounds written out, thousands of expressions each) and causes 1 and 2 above made each of them cost seconds. Any program that touches `std.crypto` paid it. It is now 173 ms (18 percent), and mandelbrot is within 1.5 times of the median program. The self-build gains less (10 percent) because optimize, codegen and the 35 MB write are the larger part of it.

## Where the memory goes, and what each idea would do to it

The stage table gives the live set: 325 MiB parse, 190 library text, 64 resolve, 316 typeck, 160 SIR, 172 optimizer, 98 reference counts, then the image copies. Data structures in `selfhost/src`:

- The syntax tree and tokens (`ast.sq`, `lexer.sq`): each node is a boxed `Expr{kind,span}`, its `ExprKind` payload, and a `Span{lo,hi}` object (a `Span` per expression, statement and identifier). Counted in `typeck.sq` (9,281 lines): 28,637 `Expr`, 57,734 `Span`, 13,989 `Ident`: 3.1 `Expr` and 6.2 `Span` a line.
- The library is parsed again in every compile: `link library text` is 41 MiB of the 87 MiB of `siq check examples/kvstore`, and 90 to 250 ms of a ten-line program.
- Side tables of the type checker keyed by source position (`typeck.Ck`: `expr_types`, `uses`, `method_targets`, `method_modes`, `try_convs`, `closures`: `Map[Int,...]`, one entry per expression or name), 316 MiB.
- `sir.Func` (values, instructions, blocks: 681,844 values, 628,141 instructions, 136,166 blocks in the self-build) and the optimizer's copies of them.
- The output as `List[Int]`, a word a byte (`codegen`, `pe.link`, `elf`, `macho`): done, 9.806 (the section on the image as bytes).

| idea from the outside report | what the data says (estimates, upper bounds) |
|---|---|
| intern pool for names | `Ident` names are about 1.5 a line, a few MiB in all: under 1 percent of the peak. Not where the memory is. |
| struct of arrays, `u32` indices, `Span` packed in the node | the 890,000 `Span` objects of the compiler (32 bytes each) are 28 MiB, 9 percent of the parse stage and 1.2 percent of the peak; the boxed nodes and tokens are the rest of the 2.3 KB a line. Worth doing for allocation count (time), not for the peak. |
| drop the syntax tree after SIR | the tree, the tokens and the library text are about 520 MiB of the 1.4 GiB live at codegen (37 percent): a peak of about 1.7 GiB instead of 2.27. An attempt to let go of the function bodies of `cx.items` before codegen changed neither the held nor the peak (2,265 against 2,269 MiB): the tree is held by something else (the loader's result, the lowering tuple). It needs a holder analysis first. |
| free per-phase data earlier | the typeck tables (316 MiB) are dead after the checks; same holder question. |
| share identical strings and types | not measured: there is no count of type nodes. |
| image as bytes, not words | done (9.806): the peak of the self-build fell from 2,269 to 1,392 MiB, outputs byte for byte the same (the section below). |
| finer size classes (9.734) | 54 percent of the small heap is padding and headers (`performance.md`): about 270 MiB of 1.1 GiB. |
| function-level parallel codegen | per-function codegen is 12 percent of the self-build wall time (4.5 s of 37): at most 4 s saved on 8 cores. The optimizer (27 percent) is the larger target, and the front end (28 percent) is not per function. |
| export-data summaries, query-based incremental | the front end of the compiler is 9.3 s of 37 and `check` is 8 s: an incremental `check` that redoes only changed functions and their users is the way to the section 14 row; nothing smaller reaches it. |

## The image as bytes (item 9.806)

The code the compiler emits and the executable it links were `List[Int]`: a word a byte, 283 MiB for the 35.4 MB image of the compiler, and several copies at once. The audit of every place the image is a list or is copied (`selfhost/src`):

| place | what it did | now |
|---|---|---|
| `x64.Asm.code`, filled byte by byte by every emitter (x86-64, AArch64 and RISC-V all go through `Asm`) | a `List[Int]` that doubles: at 2^25 elements the list reallocated to 512 MiB, so `codegen: runtime, traces` peaked at 1,737 MiB with 268 MiB of growth | `bytes.ByteVec`, a `Buf[U8]` with a length that doubles: 35 MB, 64 MB at most while it grows |
| `pe.link`, `elf.link_*`, `macho.link`: `var image=code` and the first patch | a copy of the whole list (283 MiB), and the output list `o` grew by doubling beside it (up to 512 MiB) | one patched copy of the packed code (35 MB) and one output buffer made at its final size (`ByteVec.vec_room`), handed over as `Bytes` without a copy |
| `pe.guid`, the UUID and the page hashes of `macho.link` | `sha256.hash(List)` copies the list and pads it | `std.crypto.sha256` of `Bytes` (same digest) |
| `write_output` and `write_beside` | `Bytes.of(list)` (35 MB) after the list | take `Bytes`; `executable*` return `Bytes` |
| wasm, Android and iOS images, `elf.rebase` | small | kept as they were behind a conversion (`Bytes.of`, `to_list`): the Android and iOS builds hand a list to the apk and bundle writers |

The writer path: `siq build` writes the file beside the output and renames it (`write_beside`: one `File.write_at` of the whole `Bytes`, which is one `WriteFile` of up to 1 GiB on Windows and one `pwrite64` loop elsewhere). It never was per element or per small chunk. The 4.3 s of the first measurement was the operating system while other builds were writing: a new stage row, `write the output file` (`timing.WRITE`), now shows it apart from the gaps of the compiler. Measured on this box (shared, other builds writing): 1.2 s in the self-build at its quietest, 4.2 to 6.2 s in five interleaved runs on a loaded disk; a 30-line program that writes the same 35 MB with the same `write_at` took 0.4 to 1.0 s at the quiet moment and 3 to 6 s in the loaded one, and `cp` of the file 1.0 to 2.1 s. So the write is the disk and the virus scanner, not the compiler: nothing in it is per element or per chunk, and the bytes written cannot be fewer (the output is the same). The "under one second" the plan hoped for holds on a quiet disk only.

Measured (Windows, `siq build --stats` of the compiler by itself; the compiler built from the tree before and after, the same sources, outputs identical):

| | before (List[Int]) | after (ByteVec) |
|---|---:|---:|
| peak resident | 2,269 MiB | 1,392 MiB |
| held after codegen emit | 1,424 MiB | 1,256 MiB |
| `codegen: runtime, traces`, peak growth | 268 MiB | 0 |
| `link, write`, peak growth | 532 MiB | 0 |
| `link, write` (time, minimum of 5 interleaved runs, box busy) | 621 ms | 367 ms |
| `codegen: emit` (minimum of 5) | 2,266 ms | 2,409 ms |
| total (minimum of 5, runs vary 31.8 to 85 s with the load of the box) | 31.8 s | 30.6 s |

The peak is now at `reference counts` (1,392 MiB, before the code is generated): what is left is the live set of the front end and the middle (9.809).

Identical outputs: 45 files of the matrix (`hello`, `nbody`, `fasta`, `regex_redux` and `examples/kvstore` for Windows, Linux x86-64, Linux AArch64, macOS and wasm; `-g` for four targets with the program database; `--lib` for the DLL, the shared object and the dynamic library; `freestanding`, `linux-riscv64`, `freestanding-riscv64`, `uefi-x86_64`, `x86_64-none` with `-g` and `--base`; Android x86-64 and AArch64 executables; iOS device and simulator executables), and the compiler itself for Windows, Linux x86-64, Linux AArch64 and macOS: the SHA-256 of every file is the same from the compiler built before and after. Stages 1, 2 and 3 of the new tree (stage 1 built by the previous compiler, `bin/siq.exe`) have one hash, and a Linux compiler built from the tree builds the same Linux, AArch64, macOS and `-g` images as the one built from the old tree (checked under WSL, where the host differs from Windows only in the paths the debug information names).

## Plan, ranked by the data (each item has a gate a run can answer)

1. **Library without re-parsing (9.805).** `link library text` is 21 percent of `siq check` of the compiler, 47 percent of the memory of a small program and the floor of every compile (90 to 250 ms). Parse and check only the library modules a program reaches, or keep the parsed library in a cache keyed by the hash of its text. Gate: `siq check` of hello world under 60 ms (Linux, quiet) and `link library text` under 10 MiB for `examples/kvstore`.
   *Done in part (2026-12-19).* The library text is no longer parsed whole: `stdlink.sq` keeps a library function or inherent method only when its name is written by the program, by a kept part of the library, or is in `stdroots.sq` (the names the compiler calls itself, held current by `compiler/tests/std_roots.rs`), and parses the module with the rest turned into blanks (the offsets stay, so spans, diagnostics and docs are those of the whole text). The ranges come from a map per module that `siq stdsrc` writes into `stdsrc.sq` (`stdindex.sq`), so a compile does not parse to find them. A program with errors is checked again against the whole library (the near-name notes), and `--std DIR`, `api` and completion see all of it. Options 2 (lazy parsing) and 3 (a serialised tree) were not needed for the time gate: a serialised tree allocates the same nodes and cannot cut the memory, and the checks after the parse (resolve, typeck, effects, ownership) are 75 percent of what a small program costs, which only leaving functions out cuts. Measured on this Windows box (busy, minimum of 7 to 9 interleaved runs, process CPU time): hello world check 78 to 31 ms, kvstore 328 to 219 ms; `link library text` grew 14.1 to 10.2 MiB (hello) and 41.5 to 28.8 MiB (kvstore); the peak of kvstore 87.5 to 60.1 MiB. Open: the memory gate (10 MiB) needs a closure keyed by type for the `impl` blocks of `core` (the numeric families, SIMD, `Shared`, `Buf`, `Ptr` are about a third of `core`) and fewer names shared across modules; the compiler's own check names the whole library in the strings of `stdsrc.sq`, so it leaves nothing out.
2. **The image as bytes (9.806), done.** Peak 2,269 to 1,392 MiB for the self-build, outputs identical, stage 2 equal to stage 3 (the section on the image as bytes).
3. **Type checker and name lookup (9.807).** Typeck is 30 percent of `check` now; `item_pkg` and `module_of` still test `contains(".")` on every item, and `stdlink.mentions` scans the whole program text once for each of about 150 library names (7 percent of the profile after the first two fixes). Gate: `siq check` of the compiler under 5 s on this machine, no row of the profile above 10 percent but typeck.
4. **Optimizer time (9.808, with the optimizer's own owner).** 27 percent of the self-build (7.8 to 10 s) and the second largest memory growth; profile it as this item profiled the effect check (look for a copy per node first). Gate: `siq build` of the compiler under 40 s with outputs equal.
5. **Live bytes by type in the allocator, then drop the tree (9.809).** Count live bytes by size class and by the type tag in a program built for it, answer which holder keeps the syntax tree and the typeck tables, and let them go after lowering. Gate: a table of the top 15 types by live bytes at the peak in this file, and a peak of the self-build under 1.5 GiB. After this, per-function content-hashed caching of the checks (9.121 owns the per-file cache) is the route to the section 14 row: the target is a one-line edit of `selfhost/src` checked in under 2 s, or the row is rewritten with the measured rate (244 microseconds a line before this change, 62 after for `check`) and an incremental target a test holds.
