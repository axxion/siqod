# Differential compiler fuzzing

Siqod promises the same result (standard output, exit status, the text of a trap) on every backend: the interpreter, x86-64
native code (Windows and Linux), macOS arm64, AArch64 and RISC-V Linux, and wasm. The tests of the repository check that with
programs somebody wrote. `compiler/tests/fuzz/` checks it with programs nobody wrote: a generator makes a valid,
terminating, deterministic program from an integer seed, a driver runs it everywhere, and any backend that differs from the
interpreter (the oracle) is a bug, found by the fuzzer and reduced to a few lines. The method is that of Csmith and YARPGen
(random programs, differential execution) with EMI (Le, Afshari, Su: equivalent variants of one program, compared on the same
backend).

## Why it can work without a reference

The language has no undefined behaviour, so every program means one thing. The generator does not have to track what is
defined: overflow, division by zero, a shift out of range, an index out of bounds, a conversion that does not fit and an
`unwrap` of `none` are all defined as a trap with a message, and the trap is part of what is compared. What the generator
avoids is non-determinism (no clock, no randomness, no I/O but `print`, no order of a hash) and non-termination (every loop has a
literal trip count, recursion has a literal depth, a string that is assigned in a loop is cut to 20 characters).

## The pieces

| File | What it is |
|---|---|
| `gen.py` | the typed expression generator: `Int`, `I8`..`I64`, `U8`..`U64`, `Float`, `F32`, `Bool`, `Str`, with guarded forms of everything that traps (`if b != 0 and b != -1 { a / b } else { .. }`), conversions between all widths, floats from `NaN` to subnormals, literals at the edges (`min`, `max`, `2^k - 1`, `2^k + 1`) |
| `blocks.py`, `feat.py`, `feat2.py`, `feat3.py` | statements and feature blocks: loops, `match`, structs in lists and `setfld`, enums with guards and or-patterns, `Opt`/`Res` with `?`, closures, strings (UTF-8, slices, in-place append, byte loads), `Map`/`Set`/`Deque`/`Heap`, generics and `dyn`, copy-on-write and `mut` parameters, `Buf`, `Array`, SIMD vectors, `std.fixint`, tasks and channels, many-argument calls and results in registers, induction-variable and bounds-proof loop shapes, laws that the program checks itself (`feat4.py`: `CHECKFAIL` in the output), collections against a model of lists, `comptime` against a call, library workloads (big numbers, compression, hashes), and (in 12 % of the programs) a deliberate trap at the end, among 40 kinds with values at the edges |
| `run.py` | the driver: batches of programs per file, every backend, comparison, findings; `--emi` for the EMI variants |
| `reduce.py` | the reducer: delta debugging over statements, blocks and top-level items, then shrinking literals |
| `triage.py` | buckets the findings by backend and first differing line |
| `contracts.py` | the second pass: contracts, effect lists and asserts that hold for each program's run (`run.py --contracts`, below) |
| `gencov.py` | grammar coverage of the generator: (parent kind, child kind) pairs made and never made |
| `wsl_run.sh`, `mac_run.sh` | the remote halves of the driver: qemu in WSL, and macOS over ssh |
| `../fuzz_diff.rs` | a `cargo test` that runs seeds 1 to 200 on the interpreter and native code |

A program is a function `p<seed>`; a file holds a batch of them (default 20) and a `main` that prints `#<seed>` before
each. A trap or a crash ends the run: the driver reads the programs that finished, then starts again at the seed after the
one that stopped (`prog SEED`). So one build and a few runs per backend compare 20 programs, and a program that traps still
counts.

Per program the outcome is `(stdout, exit status, first "error:" line of standard error)`. All backends must equal the interpreter's.
A backend that refuses a program (`E0218`, wasm and SIMD) is left out for that program and counted as skipped.

## Running it

```
python compiler/tests/fuzz/run.py --siq PATH --work DIR --seeds FIRST COUNT [--batch 20] [--jobs 8]
        [--backends interp-noopt,native,native-noopt,native-threads,wasm,arm64,rv64,mac] [--emi]
python compiler/tests/fuzz/reduce.py --siq PATH --work DIR --backend native DIR/findings/seed-N.sq -o small.sq
python compiler/tests/fuzz/triage.py DIR/findings/findings.jsonl
python compiler/tests/fuzz/gen.py SEED [COUNT]      # the program text, on standard output
```

Everything is in `DIR/findings`: `findings.jsonl` (one line per mismatch, build failure or program that does not compile) and
`seed-N.sq` (the program of that seed alone). The same seed is the same program on any machine with the same Python minor version.
`cargo test --release --test fuzz_diff` is the small batch for CI (`SIQ_FUZZ_SEEDS=FIRST,COUNT` for other seeds).

## From a finding to a test

1. `reduce.py` makes the program small (the interpreter's output is the oracle, so a reduction that makes the program invalid or
   the backends agree is rejected).
2. Decide who is right from the documentation (`siq topic NAME`, `docs/design.md`) or independent arithmetic (Python); the
   interpreter can be the one that is wrong.
3. The reduced program goes to `compiler/tests/fuzzfound/NAME.sq` with the expected output in `NAME.out`
   (`fuzz_found.rs` runs each on every backend that is available and compares), the generator seed is in the commit message,
   and the fix is made at the root cause in `selfhost/src` or `compiler/std`.

## The always-copy oracle

`siq run --always-copy` is the interpreter with uniqueness switched off. The normal interpreter hands a value over to a call
or an update when the value is dead afterwards (`Kills` in `selfhost/src/interp.sq`), so a unique list, string or struct is
changed in place; native code does the same with the counts of `rc.sq` and the moves of `ownership.sq`. With `--always-copy` no
value is ever handed over: every argument, `let` and `mut` write-back leaves the old value alive in its frame, so every
update finds its argument shared and works on a copy (the value semantics, with no optimisation under it). The program must
print the same, with the same trap, as the normal interpreter and as native code: a difference is an update in place of a
value that was shared (an alias that the count or the ownership analysis missed), or a liveness mistake of the interpreter.
`Ref`, `Shared` and `Atomic` are not copied (they are shared on purpose).

`run.py` has the backends `interp-copy` (optimizer on) and `interp-copy-noopt`; the oracle stays the normal interpreter, so
`--backends interp-copy,interp-copy-noopt,native` compares all three. The small batch of `fuzz_diff` and the reduced bugs of
`fuzz_found` run it too. What it covers: the blocks of `feat*.py` on copy-on-write, `mut` parameters, take and put of fields, and
write-back order. What it does not: a bug that gives the same wrong answer with and without sharing (that needs an independent reference, 9.27),
or a sharing bug that only the native runtime has and that no generated program reaches.

## Clauses that hold for the run: the second pass (`--contracts`)

The generator's own functions take lists, structs and closures, so no `requires` can describe them, and the prover of `contracts.sq`
and the checkers of effects and `!nopanic` saw only the hand-written programs. `contracts.py` is a second pass over each generated
program that adds clauses which are true for its deterministic run; `run.py --contracts` runs it first and then compares the
annotated programs on every backend as before.

1. **Helpers.** Two to five functions with primitive parameters are added to each program, with calls (printed) at top-level places:
   half of them made of the generator's guarded expressions on integers, floats, `Bool` and `Str`, half in the shape the prover
   follows (`+ - *`, `/` and `%` by constants, `abs`, `min`, `max`, `clamp`, `if`, `match` on an integer, a `for` over a range, an
   early `return`) with small literal arguments, called from a function that has nothing else, so that every call is one the prover
   sees.
2. **Observe.** Every helper that takes plain parameters is wrapped (the wrapper prints the arguments and the result, `f__o` is the
   original) and every top-level variable of `p<seed>` is printed at a few places. One interpreter run gives the argument tuples and
   results of all calls, the functions that were running when the program printed, the functions on the stack at a trap and the value of each probe.
3. **Annotate.** `assert x == v` (or a range, `len`, the bits of a float) at the probe points; `requires` as the exact set of
   argument tuples seen (up to eight) or as the range of each argument; `ensures` only where the `requires` pins the domain
   (a table of the results seen, a range, `r == a + b`, `r >= a`, `r % 2 == 0`), so that a clause that held for the calls that
   happened holds for every input the `requires` allows and a counterexample of the prover is a real one; `pub` with the effect
   list that the run showed and `!nopanic` on functions without contracts. The compiler may refuse a clause for no bug (`!nopanic` it
   cannot prove, E0513, a call with literal arguments in dead code that breaks a `requires`, E0435): the clause is dropped and
   `siq check` runs again, up to eight rounds. The count of what was dropped and why is in the statistics.
4. **Oracles.** (a) E0518 for a clause that held, a program that does not compile after the pass, or an output that differs from the plain
   program's is a finding; (b) `interp-keep` and `native-keep` (`--opt=all,keep_contracts`: no test of a proved contract removed; the native build also runs the
   SIR verifier after every pass, `--verify`) must print what the default builds print and build without a verifier failure; (c) `negE`: a `pub` function that printed, without `!stdio`, and a function that was on the stack at
   a trap, with `!nopanic`, must be refused by the checkers; (d) `negC`: a false `ensures` (`r != v`, the result of a call) and a false
   `assert` at a probe: the prover must not say `proved` (`disproved` and `runtime` are both fine) and the program must stop at one of them.
   The findings are `prover-disproved-true-clause`, `annotation-compile-error`, `contracts-changed-output`, `checker-accepts-undeclared-effect`,
   `checker-accepts-nopanic-that-panicked`, `prover-proves-false-clause`, `false-clause-not-checked`; the variant with the wrong clause
   is saved as `seed-N.negE.sq` or `seed-N.negC.sq` beside `seed-N.sq`.

The pass is deterministic per seed (its random numbers come from the seed, the run it observes is deterministic):
`python compiler/tests/fuzz/contracts.py --siq PATH --work DIR FIRST [COUNT] [--stats]` prints the annotated programs (the statistics
and findings to standard error). It does not do loop `invariant` lines (9.32 is not built) and it does not attribute the effects other than
`!stdio` (9.25's effect trace would give the rest).

## Grammar coverage of the generator

`python compiler/tests/fuzz/gencov.py FIRST COUNT [--all]` makes the programs of a range of seeds and counts the pairs (parent kind, child kind): a
node is a call of an expression or statement method of the generator or of a feature block, its kind is the first alternative the method
picked (`iexp:wadd`, `stmt:for`, `b_enum:block`). It prints how many pairs were produced, the most frequent, and the pairs never produced: a
kind of a method that was made three times or more and never made a node of a method that this method makes for other kinds. The
list is an approximation of "possible but missing" (the grammar is in the Python code, not a table), meant for choosing what to add
to the generator next.

## What is not covered yet

See the Log entry of this item in `docs/tasks.md` for the numbers of the last run and the list of what the generator does not
make: file and network I/O, windows, GPU and audio, `asm`, `ffi` (they have tests of their own and are not deterministic
across hosts), programs that read their input, tasks with real parallelism beyond `par_map`, and anything that needs more than
one module.

## Mutated inputs, not generated programs

The generator above checks that the backends agree. `cargo test --release --test fuzz` (`compiler/tests/fuzz.rs`, `fuzz/process.rs`) checks
the other promise: no input may make the compiler or a library parser trap, hang or crash. Mutated files, deterministic from
`SIQ_FUZZ_SEED` (`SIQ_FUZZ_ITERS` of each kind), go to the front end (`siq check`, `siq fmt`), the library parsers (JSON, URL, DEFLATE,
regex, PNG, CSV, dates, HTTP, TLS records, X.509, PEM), the language server's framing, and, in `the_manifest_and_lock_readers_*`, to
`siq.toml` and `siq.lock`: `siq check`, `lock`, `semver` and `check` again are run on each mutated manifest or lock, and status 0, 1
and 2 are answers, anything else is a finding. The inputs it found stay in `compiler/tests/fuzz/corpus/KIND/` and are replayed first
(`corpus/package/`: `NAME.lock` is a lock next to a good manifest, any other file a manifest). `compiler/tests/lock_malformed.rs` is the
table of hand-made damage (doubled or orphaned `dep`, `caps` and `uses`, the format line, huge numbers, CR and LF, a byte order mark, NUL,
bytes that are not UTF-8, empty and truncated files, very long lines) that every command which reads the two files must end in a message.
The whole binary takes about eight minutes: run it alone.
