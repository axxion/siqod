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

## What is not covered yet

See the Log entry of this item in `docs/tasks.md` for the numbers of the last run and the list of what the generator does not
make: file and network I/O, windows, GPU and audio, `asm`, `ffi` (they have tests of their own and are not deterministic
across hosts), programs that read their input, tasks with real parallelism beyond `par_map`, and anything that needs more than
one module.
