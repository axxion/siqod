# Differential compiler fuzzing

Siqod is meant to give the same result (standard output, exit status, the text of a trap) on every backend: the interpreter, x86-64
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
| `effects.py` | the effect soundness oracle (9.166, below): programs that hide an effect, the interpreter's effect trace against `siq check --effects` |
| `gencov.py` | grammar coverage of the generator: (parent kind, child kind) pairs made and never made |
| `swarm.py` | the swarm configuration (9.699): per seed, a feature mask and weights for the blocks and for the kinds the generator picks (below) |
| `rows.py` | (9.735, 9.797, 9.812) random programs of counted loops that read and store the rows of a list of lists, between names that hold the list, a row or a closure of a row, and calls with row indexes that are out of the list, with rows handed over as `mut` and stored at `k % m`, read and stored, or stored twice (`rows.py --siq PATH --work DIR --seeds FIRST COUNT`): the interpreter without the optimizer is the oracle for the interpreter with it, `--always-copy` and native code with and without the optimizer and with the leak check |
| `fields.py` | (9.798) random programs that write fields of structs through places with an owner of their own (`c.cur[i].f = v`, `c.flat[i].q += v`, `c.inn.big.a = v`, `c.cur[i].kids[1] = v` through a `mut` context, a `mut` list or a local), between names that hold the context, a list, an element or a closure of one, and calls with indexes out of the list (`fields.py --siq PATH --work DIR --seeds FIRST COUNT [--ref PATH]`): the interpreter without the optimizer is the oracle for the interpreter with it, `--always-copy`, native code with and without the optimizer and with the leak check, and for the compiler of `--ref` |
| `names.py` | random programs with two and more names of one struct (`let k = b`, a list that holds it, a closure, a `Shared` list, an `own` argument) that change it in place through `mut` places and calls, read it between the read of a field and its store, and in a third of the programs wait in the middle and are cancelled there (`names.py --siq PATH --work DIR --seeds FIRST COUNT [--flat] [--interp]`): the generator works out the expected lines itself, since the interpreter runs the same reference counting pass; native code with and without the optimizer, with `--check-leaks` (`compiler/tests/names.rs` runs 60 seeds) |
| `owners.py` | random programs that take values which own other values apart and build them again: a recursive enum in a `match`, optionals, tuples, closures kept in a struct, lists and maps of these, changed at any depth by functions that borrow, change and own their parameters, past `return`, `?`, `break` and `defer`; with `--waits` as tasks that wait in the middle, hold one value on 1, 2 and 8 threads and are cancelled after each number of waits; with `--boxes` over the deque, the heap, the maps, the set, `Array` and `Buf`; with `--pads` small functions that are inlined and change what they were lent, cancelled at each of their waits, where `defer`s and `with`s read the variables (`owners.py --siq PATH --work DIR --seeds FIRST COUNT [--boxed] [--split] [--wasm] [--interp] [--quarantine] [--waits] [--boxes] [--pads]`): the generator works out the expected lines itself. `--quarantine` builds with `SIQ_QUARANTINE=1` (hidden, x86-64 Windows, Linux on x86-64, AArch64 and RISC-V): `free` fills a small block with a pattern and never gives it out again, and a program that changed such a block ends with status 103 |
| `race.py`, `wrong_builds.py` | how many seeds a wrong compiler takes to be found: `wrong_builds.py` builds the compilers with one wrong edit (the mutants of `tools/opt_mutants.py` and four of its own), `race.py` runs the driver on them and says the first seed that found it |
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

`--pairwise` runs each of `interp`, `native`, `wasm`, `arm64`, `rv64` and `mac` that is listed once per pass subset of `--opt=`
(`native@3` is native code with the fourth subset). The six subsets of `PAIRWISE` in `run.py` hold every pair of the ten passes
`siq help` names in all four states, so a bug that needs one pass on and another off is run; `fuzz_diff` checks the cover
against `siq help`, so a new pass fails it until it is in the table.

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

## The effect soundness oracle (`effects.py`, 9.166)

The effect checker is what the ceiling of `siq mcp` (9.119) stands on, so it needs an oracle that does not read signatures. `effects.py` makes programs that put one to three sinks (`print`, `eprint`, a clock, `rand.int`, `args()`, `env.get`, `fs.exists`, `fs.read_text`, `net.connect`, `time.sleep`, through an alias such as `use std.fs as fx` too) behind the places where an effect can hide, and compares what the interpreter really asked of its host with what the checker said.

1. **Static.** `siq check FILE --effects --json`: the effect classes of `main` and of every test block. A program the checker refuses (E0440, E0524, E0442, ..) has nothing to compare and is counted per code (a refusal is a good answer for the impls that name an effect their trait does not: the generator makes those on purpose).
2. **Dynamic.** `SIQ_EFFECT_TRACE=FILE` makes the host of the interpreter (`host.sq`: `make`, and `capturing` for the tests) append the name of every primitive it is asked to perform, before it runs (`fs.sys_read`, `io.print`, `net.sys_connect`). The script turns a name into the class its `@intrinsic` declaration in `compiler/std` carries; the two names the host shares between two modules (`net.sys_random` for `rand`, `net.sys_wall` for `time`) count as either. A fake (`with fs = fs.memory()`) never reaches the host, so it leaves no trace; a run that ends in a trap counts what ran before it.
3. **Oracle.** Every class seen must be in the static set of the entry that ran (`env` covers `env:args`, `io` covers `stdio fs env net`); the union of the test blocks is compared with one `siq test`. A class outside it is a soundness bug of the checker: the program is kept in `DIR/findings` and `reduce` shrinks it line by line while the checker still accepts it.

The places (`PLACES` in the script; `EFFECTS_PLACES=a,b` restricts a run): chains of private and `pub` functions, mutual recursion, closures local, in a struct, in a list, in a map, returned, as a parameter, as a function value; `map`, `filter`, `for_each`, `sort_by`, `fold`, `any`, `find`, `Opt.map`, `Res.map`, `unwrap_or_else`; `par_map`, `task.scope`, `spawn`; `defer`; branches and loops; `?`; user traits (`dyn`, generic bound, default method, direct); inherent, static and `mut` methods; generics; the methods of `Eq`, `Ord` (`<`, `sort`, `min`, `max`, `Set`, a `Map` key), `Hash`, `Show` (interpolation, `to_str`, in a list), `Default`, `Clone`, `Add`, `Sub`, `Mul`, `Div`, `Rem`, `+=`, `Neg`, `Index` (read and write), `Iter` (`for`), `From` (and through `?`), `CmpResult` and `Scope` (with, generic, `dyn`, left by `return`, `break` or a trap), each with the sink declared, undeclared, hidden one step further, or replaced by a body that is clean (so that the program is accepted and the call runs the impl); fakes (`fs.memory`, `time.fixed`, `net.fake`, `io.input`, `rand.seeded`) around the sink, after it, around a private call, and with a closure or function value that is made in the fake and run after it (assigned, returned, as the value of the `with`, in a struct, pushed, handed back by a function, kept by a `mut` parameter, spawned, started, in a `par_map`); `comptime` and constants; a `main` that returns a `Res`, is `pub`, or declares its effects (and under-declares them, on purpose); test and `prop` blocks (no connections or sleeps in a `prop`, which runs its body many times). Not run: `@interrupt` and `@export` functions (the interpreter does not start them), a re-export of a library module in a dependency (the interpreter stops on the module value, 9.112), `ffi` and `unsafe`.

`python effects.py mutants --seed SEED --work DIR` tests the oracle itself and the other checks a ceiling stands on (9.373): it builds the compiler from `selfhost/` with one wrong edit at a time (82 of them: 27 in `core_cap.sq` and `core_lower.sq` (an effect dropped, a fake that discharges too much, a closure or function value that escapes its `with`, the unsafe block, comptime, the callee type), 11 in `package.sq` (the grant walk: extern, a library module named alone, programs, tests and exports of a dependency, impl and trait methods), 1 in `resolver.sq` (`@intrinsic` outside the library), 8 in `lockfile.sq` (the grant diff), 8 in `ceiling.sq` (the list, the narrowing, the refusal, the fingerprint), 8 in `host.sq` and 19 in `reach.sq` (the file gate of a program and of the tools: the volume, the case fold, a component against a prefix, the names of the trust boundary, odd names, `..` above the top, links, control characters, the bidirectional controls)) and holds the result to its places: `oracle` (the seeds, above), `meta` (below) or a suite of `compiler/tests` named in `SUITES` (the ceiling corpus, `package`, the lock, the gate table, the text hygiene), run with `SIQ=` the mutant. A mutant is caught when one of its places fails; `--baseline` first holds the unchanged compiler to every place (it must pass them all); `--list` says which edits still apply to the sources. The 27 of the effect checker, Windows, 2026-12-26, 300 seeds for the oracle: 23 are caught and 4 survive, each the second guard of a rule that another guard already holds: `argument-holding-function-ignored`, `receiver-holding-function-ignored` and `kept-closure-discharged-by-with` drop the quick answer from the types (a call whose result, receiver or argument can hold a function may keep the closure), and the walk of the body of the function called still answers (without the quick answer 13 helpers that keep their closure in 13 ways are still refused; programs that only run it are judged more exactly); `primitive-as-value-not-charged` drops the charge of a primitive taken as a value, which is refused with E0536 anyway. The other 54 (the grant walk, the lock diff, the ceiling, the file gate) were last run with 9.373; 10 of them no longer apply to the sources, `--list` names them, and they have to be written again. The release gate is the count of survivors: a new edit that survives is a hole in a place or a named reason, never silence.


`python effects.py meta --siq SIQ --work DIR --seeds FIRST COUNT` is the monotonicity test (9.373): the programs of the generator whose `main` is written plainly are rewritten in five ways that keep the meaning (the body behind a generic identity function that hands back a function value, a closure called at once, a forwarder `pub fn hop[e](f: || -> () !e) !e` of a sibling module, the same through two modules, a `dyn` method whose declared effects are the inferred ones of `main`), and the set `siq check --effects` infers for the result must contain the original's (`env` covers `env:args`, `io` covers its members). A smaller set is a violation: the transform hid an effect. A program the checker refuses after a transform is counted, not a violation (a loss of precision). The language has no re-export, so the fifth rewrite is a second module rather than a re-exported name, and a helper is not moved to a sibling module (the body is, as a closure given to its forwarder). Windows, seeds 1 to 2,000: 850 programs accepted, 3,090 transforms, 0 violations, 0 refusals; `meta` is a place of the mutants `function-value-taken-is-free` (caught: the identity rewrite shrinks the set to nothing) and `callee-type-effects-dropped`. Linux has not been run.
**The fakes (9.705).** A replacement (`with net = net.fake([])`, `fs.memory()`, `time.fixed`, `rand.seeded`, `io.input`) must discharge only what it answers. The place `t_fake_tls` puts `tls.system_roots`, `tls.connect_with` and `tls.self_signed` inside the replacement of the effect they declare, and `net.fake` is also made with a route; the 4th outside review (F-004) had `tls.system_roots()` inside `with net = net.fake([])` run the real `net.sys_roots` while the check said `main: none` (14 of the first 24 seeds of that place fail on the compiler before 9.705). `python fakesweep.py --siq SIQ --work DIR` goes the other way round and makes the class and not one program: for every module of `compiler/std`, `siq api std.M` lists the public functions; each one whose parameters are plain values (`Int`, `Str`, `Bool`, `Float`, `Bytes`, empty lists, `none`, `time.Duration`) and whose declared effects include the effect of a replacement is wrapped in that replacement, and the oracle above holds it (the traced primitives inside the effects `check --effects` reports). Methods, generic functions and functions that need a value of a library type are counted and left, and so are the modules of devices and the functions that end or start a process.

First results (item 9.166): the generator found the closure that outlives its fake (a closure written inside `with fs = fs.memory() { .. }` and called after the block ran the real file system while the checker said `main: none`); the rule is now in `core_cap.sq` (`may_keep`, `holds_fn`).

## Type-level mutants: the progress test (`typemutants.py`, 9.26)

The generator only writes programs that check, so it says nothing about what the checker lets through by mistake. `typemutants.py` damages a
generated program in one place (two operands or arguments swapped, a literal or a type annotation of another type, a dropped `mut`, `own`,
effect or `requires`, an added `own`, a value used again after `own`; every third seed starts from the annotated program of the second pass) and
asks: if the checker accepts it, does it end in a value or in a documented trap, the same on the interpreter and natively? A verifier failure,
`unreachable`, an internal message of the interpreter, a crash, a hang (other than a loop the mutant changed) or a difference is a finding, kept
with its program in `DIR/findings`. `python typemutants.py --siq PATH --work DIR --seeds 1 600`; `show SEED KIND 0` prints one mutant. Cargo runs
six seeds (`fuzz_diff`). Run of 2026-12-22 (Windows, seeds 1 to 600): 3,439 mutants, 639 accepted and run, 2,800 refused, no finding in the
compiler.

## Grammar coverage of the generator

`python compiler/tests/fuzz/gencov.py FIRST COUNT [--all]` makes the programs of a range of seeds and counts the pairs (parent kind, child kind): a
node is a call of an expression or statement method of the generator or of a feature block, its kind is the first alternative the method
picked (`iexp:wadd`, `stmt:for`, `b_enum:block`). It prints how many pairs were produced, the most frequent, and the pairs never produced: a
kind of a method that was made three times or more and never made a node of a method that this method makes for other kinds. The
list is an approximation of "possible but missing" (the grammar is in the Python code, not a table), meant for choosing what to add
to the generator next.

## Swarm configuration (`swarm.py`, 9.699)

A generator that draws every construct from one distribution makes programs that all look alike: a feature that is rare in the
distribution is rare in every program, and two features that crowd each other out (a block of floats and a block of strings) do so
every time. Swarm testing (Groce et al., ISSTA 2012; YARPGen does the same with its generation policies) gives each test its own
configuration: a random subset of the features switched off, the rest at random weights. `swarm.py` makes a `Profile` from the seed
alone, from a random stream of its own (the generator's stream is not touched), so a seed is still one program on every machine with
the same Python minor version.

| What the profile draws | How |
|---|---|
| the feature blocks (`blocks.py`, `feat*.py`) | 13 groups (`generics`, `closures`, `tasks`, `mutparams` for `mut` parameters and aliasing, `loops`, `match` and enums, `optres` for `Opt`/`Res`, `strings`, `floats`, `structs`, `collections`, `bits`, `lib`); a group is off for about 40 % of the seeds, else its weight is 1 to 5; a block's weight is its group's times the number of times it stood in the fixed list; the number of blocks is 1 to 6 |
| the kinds picked inside a block or an expression | every `pick` of three or more words (`wadd`, `shl`, `for`, `match`, `strapp`, `shadow`, ..) is weighted by a weight per word for the whole program: off (3 %) for 10, 25 or 40 % of the words, else 1 to 9 |
| the types | the chance of `Float` (5, 70 or 95 %) and of `F32` (0, 40 or 80 %) |
| shadowing | the weight of the new statement `shadow` (a new `let` or `var` of a name of the same scope, same type, made from the old value) |

`SIQ_FUZZ_SWARM=0` gives the fixed distribution of before (the programs of a seed from before 9.699); `gencov.py`, `race.py`,
`metrics.py` and the driver take the variable from the environment. Not in the swarm: effects (the generator has no effect block; `effects.py` is its own generator, and the helper functions of
`contracts.py` come from `Gen` objects that draw profiles like any other), and the length of a program (a
swarm program has 50 % more nodes, 57,588 against 37,725 in 2,000 seeds, because the number of blocks is drawn wider).

What it measured (9.699, Windows, a machine with the load of many other jobs, so the times are not given; the counts are):

1. **Coverage of the grammar** (`gencov.py 1 2000`): pairs (parent kind, child kind) produced 2,406 fixed, 2,506 swarm (+4 %); produced
   fewer than 10 times 1,930 and 1,787; the list of pairs never produced is the same 427 in both (they are the unreachable ones of the
   approximation, not gaps of the weights). With the same number of nodes (1,310 swarm seeds against 2,000 fixed) swarm has 2,367
   pairs, 1.6 % fewer: the swarm does not make more kinds of node, it makes more different programs out of the same kinds. So
   "coverage gaps shrink" is **not** shown by this measure; the other one is.
2. **Seeds to find a wrong compiler** (`race.py`: 200 seeds on `interp-noopt` and `native` against the compiler built with one edit of
   `opt_mutants.py`; `first` is the seed number from the start of the range, in brackets the number of the 200 seeds that find it):

   | mutant | seeds 1-200 fixed | swarm | seeds 10001-10200 fixed | swarm |
   |---|---|---|---|---|
   | m01 | none | none | - | - |
   | m03 | 15 (12) | 2 (6) | 14 (6) | 9 (12) |
   | m04 | 2 (106) | 3 (104) | - | - |
   | m05 | 83 (2) | none | 29 (3) | none |
   | m08 | none | none | - | - |
   | m09 | 1 (190) | 1 (180) | - | - |
   | m10 | 4 (10) | 9 (17) | 14 (19) | 5 (17) |
   | m11 | 8 (41) | 2 (37) | 3 (41) | 8 (35) |
   | m12 | 11 (14) | 24 (12) | 9 (13) | 8 (13) |
   | m13 | 1 (200) | 1 (200) | - | - |
   | m14 | none | none | - | - |
   | m16 | 5 (15) | 8 (18) | 60 (4) | 20 (24) |
   | m17 | 4 (61) | 3 (86) | 2 (86) | 5 (83) |
   | m22 | 1 (190) | 1 (179) | - | - |
   | m23 | 18 (13) | 2 (13) | 7 (6) | 36 (13) |
   | m24 | none | none | - | - |
   | m25 | none | 35 (2) | - | - |
   | m26 | none | none | - | - |
   | m27 | 4 (9) | 2 (9) | 14 (8) | 5 (6) |
   | m28 | 68 (6) | 2 (6) | 14 (6) | 33 (9) |

   Not found by either in 200 seeds: m01, m08, m14, m24, m26 (and m02, m06, m07, m15, m18, m20, m21 in 300 seeds, an earlier run): the
   generator does not make their operands (`x <= x` on floats, a shift by exactly the width folded, ..); the exhaustive checks of
   `selfcheck-opt` find them. Over the mutants both found, the mean seed of the first find went from 10.9 to 4.6 (range 1, 13 mutants) and from 15.2 to 14.3 (range 2, 9 mutants); the number of seeds that find a bug is the same in range 1 (869 and 869) and 10 % higher with the swarm in range 2 (192 and 212); m05 was found by the fixed distribution only (both ranges), m25 by the swarm only (range 1). So the swarm is no worse and finds earlier, by a margin that one run cannot separate from noise. One run per cell: the noise of a first seed is large (a bug found by 6 seeds in 200 can
   come at 2 or at 68), so read the means and the counts, not a single cell. The two runs are not the audit's 3 runs of 500 seeds
   (the machine could not give that); they are 20 and 10 mutants.

The `fuzz_diff` suite (200 seeds, interpreter against native code, and the contracts pass) stays green with the swarm programs. One
generator fault the swarm exposed was fixed: a bare `U64` literal above `Int` printed in `"{..}"` was an `Int` literal that does not
fit (`show_stmt` now binds it to a typed `let` first).

## EMI over the corpus, driven by the coverage tally (`emi_corpus.py`, 9.700)

`--emi` of `run.py` puts dead-by-construction blocks into GENERATED programs and compares the program with its variant. `emi_corpus.py`
is Orion (Le, Afshari, Su, 2015) on programs somebody wrote: each program of `compiler/tests/lib` (or of `--dir`, or the generator's
`--gen FIRST COUNT`) runs once under `siq test --coverage --lcov` (the tally of 7.20; `main` is called by an added test block), the
lcov file says which lines never ran and which way of a one-branch `if` was never taken, `siq parse` says where the statements and
blocks are, and a variant deletes some of the statements that did not run, or the body of the arm that was not taken, or changes a
literal, an operator or a comparison in them. The output cannot change. A variant is run by the compiler under test (`--under`, on its
interpreter and natively, optimizer on, `--backends`) and must print what the original printed on the oracle (the interpreter without the
optimizer); when it does not, the oracle runs the variant too, and a variant it prints something else for is `spurious` (the profile
was not the whole run, or a deleted `let` left a name unbound; about 20 percent), not a finding. Same seed, same variants.

What was run (Windows, loaded machine): of the 184 programs of `compiler/tests/lib`, 44 have something that did not run (400 sites:
statements and untaken arms); 104 ran entirely (the tests are written for full coverage), 21 have no `main()`, 15 do not run alone.
The control (`--control`: the 44 unchanged on interpreter with and without optimizer and native code) agrees on all 44, and 100 variants
on the unchanged compiler gave 0 findings. Seeded wrong builds (`wrong_builds.py`, `--stop`, 300 variants, interpreter and native): found
`m17` (a 3-way compare says less for equal) at variant 4, `m03` (`0 - x` rewritten to `x`) at variant 2, `m16` (`1 * x` to the wrong operand)
at variant 176; not found in 150 to 300 variants (interpreter only, the programs that the mutant already breaks left out by `--control`):
`m09`, `m10`, `m27`, `d01` to `d04` (the code that cleans up after a branch that never runs: jump threading through an empty block, folding
of a branch with one target). Honest reading: these are the peephole mutants that the plain corpus also shows (the control was not run on them
without `--control`, so the share that only a variant shows is not measured), and the audit's mutants of dead-code elimination and range analysis
are NOT found: variants differ from the program only where it does not run, so a wrong rule can show only through what the optimizer concludes
about the live code from the code around it, and with the interpreter as an oracle everything a program shows is also shown by the plain
differential run. This differs from `--emi` of `run.py` in the programs (corpus, not generated), the choice of what to delete (the profile,
not dead-by-construction blocks) and in mutating dead code.

## Coverage-guided fuzzing of the compiler's own front end (`frontend/`, 9.701)

The compiler is a Siqod package, so `siq fuzz` can drive its own lexer, parser and type checker. `fuzz/frontend/` is a package that
depends on `selfhost/` by path (`caps = ["env", "fs", "net", "io"]`, granted to the dependency) with three `fuzz` blocks over a `Str`:
`lexer` (`lexer.lex_range`), `parser` (`parser.parse_module`) and `typeck` (`typeck.dump`: parse, link the library, resolve, check; the
library is `SIQ_STD`). A `fuzz` block builds there without a change to `selfhost/`; `front.check_over` does not (it pulls in `unsafe` and `ffi`
through the whole driver), hence `typeck.dump`. `python frontend/run.py --siq PATH --work DIR [--blocks ..] [--time S] [--selfhost DIR]` copies the
package, points it at `--selfhost` (a scratch copy with a planted fault, say), seeds the corpus with the programs of `fuzz.rs`'s
`program_seeds()` and runs `siq fuzz`; `--inputs DIR --time 0` replays a directory and prints its edges. `frontend/blackbox.py` is the
baseline, a Python port of `fuzz.rs`'s mutator and loop (batches of 20 to `siq check` and `siq fmt`), keeping its inputs. The edge counters are the
interpreter's (hashed block-to-block edges of everything `parse_module` runs, lexer and parser).

Measured (Windows, interpreter, a machine shared with many jobs: 8 to 12 executions a second against 120 to 220 when it is quiet):

| | inputs | edges |
|---|---|---|
| the 292 seed programs alone | 292 | 3,840 |
| black box (the port of `fuzz.rs`), 10 minutes, 4 jobs | 1,160 | 6,237 |
| `siq fuzz parser`, 10 minutes (the seeds, then guided) | 7,328 | 6,542 |

So the guided run reaches 5 percent more edges of the lexer and parser, and the guided run needed one process where the black box used four. The margin
is small because the black box mutates the same seeds with the same dictionary, and the load cut the guided run to a tenth of its speed. A fault planted
in a scratch copy of `selfhost/src/parser.sq` (an index one past the end when a function type has three parameters or more, no seed has one) was found at
execution 131, 15 seconds (8 execs/s), and cut down to 17 bytes (`fn\0g(f:|I,t,t|->I`). Two other plants did not fall within the time: a lookahead past
the end in `kind_at` (the parser never looks ahead at the end: an equivalent fault) and a `\u` at the end of a string in the lexer (61,344 executions, 2 minutes).
No real crash was found in 10 minutes of `parser`, nothing was changed in `selfhost/`.

## What is not covered yet

What the generator does not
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
