# Demo run 1: 22 programs written by a model from a brief

Date: 2026-12-13. Status: verified and analysed; the gaps are items 9.528 to 9.543 in `docs/tasks.md`.

## What was done

A model that had never seen Siqod was given the language description (`spec/core.md`), the topic sheets, a compiler and a brief (`BRIEF.md`) asking for 22 programs in four tiers: services and data, systems programs, games and compute, libraries and security. For each program it had to write the package, tests (`test`, `prop`, `fuzz`, `--sim` where a network, clock, files or concurrency are involved), a short README, one row of a progress table and the difficulties in a friction log. The brief says a program that exposes a gap is worth more than one that passes at once. Nothing from that run is kept in the repository except six programs adopted as examples (see below) and this document.

This verification used the current compiler of the repository (not the compiler snapshot the programs were written against; the two binaries differ, and every program that was run on both gave the same results). Each package was copied to a scratch directory and run with `siq check`, `siq fmt --check` on every source file, `siq test` and `siq test --sim --sim-runs 10` (the default is 100 seeds; 10 keeps the sweep short and is enough to find a test that cannot pass under faults). The `fuzz` blocks were also run with `siq fuzz --time 5`, the `bench` blocks with `siq bench`, and the command line programs were run where a run needs no network.

## Verification table

All 22 packages pass `check`, `fmt --check` (no source file would change), `test` and `test --sim --sim-runs 10` with no warning. The line counts and test counts of the progress table are exact (the count of tests is `test` plus `prop` plus `fuzz` blocks; `matrix_lib` has two more `bench` blocks that are not counted, and `workspace` has 2 tests in the application and 6 in its libraries, which run with `siq test --deps`). The columns "check runs with errors" and "minutes" of the progress table cannot be verified afterwards.

| demo | lines | tests | `test` s | `--sim` x10 s | verdict | reason |
|---|---|---|---|---|---|---|
| todo_api | 413 | 6 | 1.8 | 2.5 | acceptable | Real `std.sqlite` (create, index, transaction, reopen), a real loopback server test and a test over `net.fake` with faults; but the fault test accepts a 500 and has an `assert true` branch for a disk that refuses every write, and "mark done" reads the row first (no partial update) |
| url_shortener | 397 | 7 | 2.0 | 2.0 | acceptable | `sqlite.Kv`, a token bucket and a real graceful-shutdown test; the limiter is tested only through its function (the fake network has no peer address), the shutdown test needs a `?delay` parameter that exists only for it, two tests return early under `--sim` |
| chat | 296 | 2 | 0.8 | 0.4 | weak | Two tests only: the strict disappearance test returns under `--sim`, the "many clients" test has 6 clients and asserts that all sessions end and every line is a protocol line |
| kvstore | 384 | 6 | 0.9 | 2.3 | solid | Checksummed write-ahead log, torn tail, compaction, a property against a `Map` (100 cases), every power cut (`power_cut_at`) and injected write and sync faults; runs natively (`siq build`), the interpreter refuses open files |
| logstat | 254 | 5 | 0.3 | 0.4 | acceptable | Does what the brief says (level and hour table, JSON summary, file or stdin, offsets to UTC); a real property (the counts add up) that found `Int.min` in `abs`; small |
| jq_lite | 640 | 6 | 0.4 | 0.4 | acceptable | Query language, evaluator, pretty printer and a round-trip property; the query is a list of stages to avoid a recursive type that the language allows |
| os_sim | 614 | 8 | 0.2 | 0.5 | solid | Process table, round-robin, page allocator and a file system that lives in the device bytes only (the test clones just the bytes); invariants checked after every one of 200 seeded operations; `build --target freestanding` produces a 60,533 byte ELF (reproduced); nothing could run it on this host |
| shell | 567 | 9 | 0.2 | 0.2 | acceptable | Tokenizer with quoting and variables, pipelines, builtins, a fake process layer in a struct of functions; the real `proc` host exists but is untested |
| regex_engine | 546 | 8 | 0.2 | 0.4 | acceptable | Thompson NFA, a cost counter that shows `(a|a)*b` is linear; but the property test is vacuous: generated patterns are random words with no operator (`*`, `|`, `(`, `+`, `?` appear in none of 193 generated patterns), so the NFA is compared with the naive matcher on plain strings only; the 6 by 8 examples carry the comparison |
| minizip | 529 | 10 | 1.0 | 4.0 | solid | LZ77, canonical Huffman, CRC-32 container; round-trip property, every truncation, a huge declared length refused before allocating, two fuzz blocks (the raw one reaches 3 edges in 3 million runs, the one that builds a valid header reaches 197); output is `List[Int]`, so a 30 byte input gives 279 bytes |
| game_logic | 316 | 10 | 0.4 | 1.0 | acceptable | Fixed step, collisions, coins, goal, replay from an input text; the determinism test runs the same pure function twice and compares hashes, there is no golden hash and no stored recording |
| raytracer | 292 | 6 | 1.7 | 6.7 | acceptable | Real `task.parallel_map_range`, a test that `SIQ_THREADS` does not change the image, a golden hash, a PNG round trip; the property "every pixel is a byte" is vacuous (the type already says it) |
| synth | 240 | 7 | 6.6 | 14.2 | acceptable | Oscillators, envelope, mixer, WAV; a golden hash at 8 kHz and a no-clip property; the 44.1 kHz path of `main` is untested and the suite is the slowest of the set |
| gpu_kernel | 176 | 7 | 0.7 | 0.9 | acceptable | A histogram kernel with atomics on the software device against a plain reference, golden hash, property; a histogram, not the prefix sum the brief offered, and one kernel |
| pipeline | 292 | 9 | 0.6 | 1.0 | solid | CSV validated against a TOML schema, `par_map`, JSON out, bad rows reported (the sample run gives `3 ok, 2 bad`); a property that parallel equals serial; the line of a bad row is wrong after a quoted line break |
| bignum_calc | 184 | 8 | 0.3 | 1.0 | acceptable | Factorials, powers, decimal division, continued fractions, known values; correct and small |
| matrix_lib | 342 | 10 | 0.1 | 0.3 | acceptable | Contracts on shapes, blocked multiply equal to the plain one (property), Gaussian elimination with pivoting, a benchmark (reproduced: 300 us for 48x48); the refusal of a bad shape is not tested (a violation is a trap and the test form for it is awkward) |
| lisp | 516 | 10 | 0.2 | 0.3 | solid | Small Lisp with closures, a REPL function, a clean error for runaway recursion (a depth counter); the environment and the function value go through `List` and `Map` because the author believed recursive types are unavailable |
| crypto_vault | 657 | 11 | 54.4 | 0.5 | acceptable | Argon2, ChaCha20-Poly1305, Ed25519, hybrid X25519 and ML-KEM, tampering of every byte and every truncation; but 9 of the 11 tests return at once under `--sim` (the `--sim` pass of 0.5 s tests only the AEAD), and the container and the key blobs are home-made; a model's cryptographic design, not to be copied |
| diff_patch | 555 | 14 | 0.3 | 0.4 | solid | Myers diff, unified output, a count-driven applier, "no newline at end of file" handled; a property `apply(diff(a, b), a) == b` over generated texts and a fuzz block (286 edges in 5 s) |
| semver_resolver | 648 | 14 | 0.9 | 1.4 | solid | Versions with pre-releases, ranges, a backtracking resolver with a step cap, conflict and unknown-package errors, determinism under any order of the roots |
| workspace | 129 | 8 | 0.1 | 0.1 | acceptable | Two libraries and an application with `caps = []`; I reproduced the refusal (`E0214`, `libcore` not granted `net`) and the `siq lock` plus `siq check --locked` path; but the refusal is a transcript in the README, not a test, so nothing keeps it true |

Fuzz and bench runs (current compiler): `diff_patch` fuzz 180,608 runs, 286 edges, no crash in 5 s; `minizip` raw-input fuzz 3,070,624 runs, 3 edges, the structured block 1,248 runs, 197 edges, no crash; `matrix_lib` bench 300,200 ns/op (48x48 naive) and 2,630,100 ns/op (96x96 blocked).

Totals: 7 solid, 14 acceptable, 1 weak (chat), 0 broken.

## Claims of the progress table and the programs that do not hold

No number of the table is false: every program checks, formats and passes, and the lines and tests agree. What does not hold is what some rows say by "done", and some beliefs in the friction log:

1. `workspace` is marked done, but the brief asked to "prove that a violation is refused": the proof is a pasted transcript, there is no test or recorded command, and `siq audit` and `siq sbom` do not exist (item 9.116 is open).
2. `crypto_vault`: 9 of 11 tests return early under `--sim` (`sim.active()`), so the `--sim` run, which the brief asked for, is green while it exercises the AEAD layer only; the same early return is in `todo_api`, `url_shortener`, `chat`, `kvstore`, `logstat` (15 places).
3. `regex_engine` and `raytracer` have a property test that cannot fail (the generator never produces an operator; a pixel of a PNG is always a byte). `game_logic` calls the same pure function twice in one process and compares the hashes; no golden hash is recorded, so a change that makes the step differ between builds would pass.
4. `todo_api` and `url_shortener` fault tests accept a 500 for every request and skip the body when the disk refused every write; they show that nothing traps, not that the answers are right.
5. `chat`: "many simulated clients" is 6 clients, and the strict order test does not run under `--sim`.
6. The friction log says things about the language that are wrong on the current compiler and on the snapshot: `Float.abs` does not exist (it does: `x.abs()`; only the free `abs(x)` is for `Int`), a recursive enum is refused or needs an indirection (it compiles and runs), `Big` has no `/` and `%` (it has both), "`main` has no integer return" (`fn main() -> Int` compiles and the value is dropped, which is worse; item 9.531), a `Map` can be walked with `for` (it cannot; `m.entries()`; item 9.530), and `Float.to_bits` is missing (`bits()` is in the math sheet). The effect on the programs is real: 4 programs carry a hack around a recursive type that is not needed.
7. `os_sim` says the core builds for `--target freestanding`: true (reproduced), but no evidence beyond "the build finished".

## Friction log

136 entries in 22 sections. Classes: (A) a real gap of the language or library, still true on the current compiler or taken from the note when it describes a behaviour that cannot change by reading (see "not re-run" below); (B) a gap of a sheet or a diagnostic (the thing exists or is refused with a poor message); (C) a model slip or a choice of the program that is not a gap; (D) already fixed or covered by an item of `docs/tasks.md`; (N) an observation that is not a problem (a positive remark or a property of the format).

| class | entries |
|---|---|
| A real gap | 33 |
| B sheet or diagnostic gap | 41 |
| C model slip or program choice | 29 |
| D covered by an item | 9 |
| N observation | 24 |
| total | 136 |

By program (A, B, C, D, N):

| demo | A | B | C | D | N | | demo | A | B | C | D | N |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| todo_api | 2 | 2 | 0 | 1 | 0 | | os_sim | 1 | 1 | 0 | 0 | 4 |
| url_shortener | 3 | 2 | 0 | 0 | 0 | | shell | 3 | 1 | 0 | 2 | 0 |
| chat | 2 | 2 | 1 | 0 | 0 | | regex_engine | 2 | 1 | 1 | 0 | 1 |
| kvstore | 1 | 3 | 2 | 0 | 0 | | minizip | 2 | 1 | 3 | 1 | 0 |
| logstat | 1 | 2 | 1 | 0 | 0 | | game_logic | 0 | 3 | 1 | 0 | 1 |
| jq_lite | 1 | 3 | 1 | 1 | 0 | | raytracer | 1 | 2 | 1 | 0 | 2 |
| synth | 2 | 0 | 2 | 0 | 2 | | gpu_kernel | 1 | 5 | 0 | 0 | 1 |
| pipeline | 3 | 0 | 0 | 0 | 3 | | bignum_calc | 2 | 1 | 1 | 1 | 1 |
| matrix_lib | 0 | 4 | 2 | 0 | 1 | | lisp | 1 | 1 | 2 | 1 | 1 |
| crypto_vault | 3 | 2 | 2 | 1 | 2 | | diff_patch | 0 | 1 | 3 | 0 | 4 |
| semver_resolver | 2 | 0 | 5 | 0 | 1 | | workspace | 0 | 4 | 1 | 1 | 0 |

What was re-checked on the current compiler (and on the snapshot, where the snapshot matters): `Float.abs()` works and `abs(Float)` is E0400 with a fix that truncates; `Set` and `Map` in `for` are E0419; recursive enums work; `Big` has `/` and `%`; `fn main() -> Int` drops its value on the interpreter and natively; `print` with two arguments is E0404; `json` has no pretty printer; `Channel` has no `try_send` or `is_closed`; `Bytes.of` takes `List[Int]` only; `Ref.new` does not exist; `Request.remote_addr()` is empty over `net.fake`; `csv.parse` has no line numbers; a package without `src/main.sq` works when its root is `src/lib.sq`; the unreferenced effect in a dependency is seen by `siq lock` and `siq check --locked` only; `siq audit` and `siq sbom` do not exist; `siq run` of the kvstore refuses open files. Not re-run: the GPU notes, the sqlite and csv API notes (read from the library source instead), the `--sim` fault notes of `fs.memory()`, and the crypto notes on the parameters that trap (read from the source).

### Classes by what they are

Class A, 33 entries, in 15 gaps (each has an item): per-test control of the simulation (6 programs), bytes building and byte order (4), `for` over `Set` and `Map` (1), `main` returning `Int` (1), a closed channel (1), a JSON pretty printer (1), a peer address on the fake network (1), a partial `sqlite` update (1), CSV line numbers (1), a typed TOML read (1), `cli` help as a value (1), `decimal` gaps (1), `std.semver` (1), `siq run` for programs with files or processes (2), traps in crypto parameters (1). Left without an item as too small or already near an item: `gpu.read_u32s`, an in-place mutable cell (`Ref`), `Buf[Float]` to `Bytes`, a `Char` range type, a quoting helper for shell programs, a `Set` of keys that have `Eq` and `Hash` but no `Ord`, `par_map` called from a synchronous function (near items 9.279 to 9.285), a structure-aware fuzz prefix.

Class B, 41 entries, is the largest and the cheapest to fix: the sheets do not say that recursive types work (4 programs), where `Float.abs`, `Float.bits` and `std.vec` are (4 programs), that `print` takes one value, the `fs.memory()` faults under `--sim` (2 programs; the two sheets disagree), how `bench` prints `1 x 188`, the GPU sheets (5 notes: the 16 byte `Store`, atomics on the untyped pipeline, workgroup limits, buffer usage bits, the `@shader` wording), what a copy of a handle does (`Buf`, a `sqlite` handle captured by a handler). Item 9.543 collects them.

## The ranking of the gaps

By the number of programs that hit them:

1. The simulation cannot be controlled per test (9.528): 6 programs plus 2 more through the `fs.memory()` sheet conflict; 15 early returns.
2. Recursive types believed unavailable (9.543 a): 4 programs hacked around a language feature that works.
3. Floats: `abs`, `bits` and `vec` not found, with a wrong machine fix (9.543 b): 4 programs.
4. Bytes cannot be built or read by words (9.529): 4 programs (a compressor, a vault, a file system, a mixer).
5. `print` with two arguments (9.543 c) and the braces of a JSON literal, which item 9.400 (open) names: 3 programs each.
6. The interpreter refuses files and processes (9.541): 2 programs, and the first command a person types.
7. Single gaps with a clear fix: `for` over a set (9.530), `main -> Int` (9.531), closed channel (9.532), JSON pretty (9.533), the peer address (9.534), the partial update (9.535).

## The vision areas

| area | programs | what they say |
|---|---|---|
| operating system | os_sim, shell | The core builds for `--target freestanding` with no change and the file system lives in the device bytes only; nothing runs it here. The shell needs a status for `main` (9.531) and effects on struct fields (9.284 covers it) |
| web and services | todo_api, url_shortener, chat | HTTP, SQLite, a rate limiter and a graceful shutdown work; the tests are held back by the simulation (9.528, 9.534), a closed channel (9.532) and the update of a row (9.535) |
| mobile | none | The brief asked for none; no evidence either way |
| games and graphics | game_logic, raytracer, synth, gpu_kernel | Fixed step and replay, a parallel ray tracer that is identical for any thread count, a WAV synthesizer and a GPU kernel on the software device all work; the floats were the friction (9.543 b), and tests of a slow render cost 100 seeds (9.528) |
| libraries rewritten | jq_lite, regex_engine, minizip, diff_patch, semver_resolver, lisp, bignum_calc, matrix_lib | The strongest result: eight libraries and tools of 180 to 650 lines each, checked, fuzzed or property-tested; the friction is in sheets (recursion) and in missing bytes building (9.529) |
| crypto | crypto_vault | The library has what a vault needs (Argon2, AEAD, Ed25519, X25519, ML-KEM); the program had to design the container and the key files; traps on bad parameters (9.542), no key container type and no scrubbing (9.487, 9.488) |
| concurrency | chat, pipeline, raytracer | Tasks, scopes, channels, `par_map` and `parallel_map_range` worked at once; the traps of a closed channel (9.532) and `par_map` needing an async caller are the two rough edges |
| simulation | kvstore, chat, todo_api, url_shortener | The strongest part: power cuts, injected faults and a deterministic network found real mistakes in the programs; its weakness is control per test (9.528) and the contradicting sheets |

## What it says about readiness

A model with no prior knowledge wrote 22 programs, about 9,000 lines, and every one checks, formats and passes its tests; by its own record the longest took 80 minutes, 20 of 22 an hour or less, and the number of `check` runs with errors was 0 to 2. The sample is one model and one brief. The language held up where it is meant to: library code, data formats, simulation and parallel code. The gaps that cost time are not of the type system: the sheets (a feature that works was described as absent), the control of the simulation per test, building bytes, and a diagnostic fix that does the wrong thing (`abs` of a `Float`). The tests the model wrote are mostly honest but have two weak spots to expect from models: properties whose generator cannot reach the interesting inputs (the regex property), and early returns under `--sim` that make a run green without testing.

## Adopted as examples

Six programs are adopted as packages in `examples/`: `diff_patch`, `semver_resolver`, `kvstore`, `matrix_lib`, `bignum_calc` and `pipeline`. They pass `check`, `fmt --check` and `test` on the current compiler in under two seconds, hold no machine path and no name, and their recorded outputs are in `compiler/tests/expect/cli` (`test.txt`, `fmt.txt`, `queries.txt`). Not adopted although solid: `lisp`, `minizip`, `jq_lite` and `regex_engine` (each routes a recursive type through a list, a hack a reader would copy; adopt after 9.543 a and 9.529 and a rewrite), `os_sim` (two files, its `main` needs `pkg.os`, which the single-file recordings of the examples do not support), `crypto_vault` (54 s; a home-made container), `raytracer` and `synth` (a PNG and a WAV written, slow under `--sim`), `chat`, `todo_api`, `url_shortener` (sockets). `kvstore` is the one program among those six whose `main` cannot run on the interpreter (it needs `siq build`; 9.541).

## Items added

9.528 to 9.543 in `docs/tasks.md`: per-test simulation control, bytes building and byte order, `for` over `Set` and `Map`, `main -> Int`, closed channels, a JSON pretty printer, the fake network's peer address, partial `sqlite` update, CSV line numbers, a typed TOML read, `cli` help, `decimal` gaps, `std.semver`, `siq run` for files and processes, trap-free crypto parameters, and the sheet and diagnostic gaps.
