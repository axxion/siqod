# Verifying the optimizer's rules

The optimizer promises that it never changes what a program does, and the first trap in source order still wins (`compiler/tests/opt_traps/`). Each rule that rewrites an integer instruction is a place where that promise can break for one pair of operands out of billions, and a program-level test finds such a pair only by luck. This is the bounded-exhaustive check of the rules themselves: no solver, the rules are run on every operand pair of the small types and on the edges of the large ones, and compared with a model of the language written separately.

## What is checked

`siq selfcheck-opt` (a hidden command; `selfhost/src/optcheck.sq`) prints one line `FAIL ...` per discrepancy and `info:` lines; it prints no `FAIL` line when everything agrees. It takes a few seconds natively and changes no output of the compiler. It runs in ten parts (`siq selfcheck-opt part K`: the eight integer types, the floats, the intervals). A rule under test that traps inside the check (an interval function that overflows, an interpreter that shifts by 64) ends the process of its part, so `opt_exh.rs` runs the ten parts as ten processes and turns a part that ended with a trap into a `FAIL part K ... ended with ...` line.

1. **Constant folds.** For every integer `SBin` (16) and `SUn` (`Neg`, `BitNot`) and each of `I8 U8 I16 U16 I32 U32 I64 U64`, `opt.simplify` on constant operands: all 65,536 pairs of each 8-bit type; for the other types every pair of the edge values (the type's least and greatest, +-1, powers of two and their neighbours, 2^31 and 2^32 where the optimizer's fold limit sits) and 4,096 pairs from a fixed generator. The result must be what the model says; a fold of an operation the model says traps (overflow, division by zero, a shift outside `0..bits`) is a failure, declining is not.
2. **Identities with an unknown operand.** `x op c`, `c op x` for every constant `c` (all of an 8-bit type, the edge values of the others) and `x op x`: when `simplify` rewrites it to a constant or to a copy of an operand, the model must give that result for every `x` of the type (all of it up to 16 bits, the edge values and 256 drawn ones above), and must not trap for any of them: this catches `x % x` (traps at 0), `x / x`, `0 - x`, `x << 0` rules written for the wrong operand, and a rule that drops a trap.
3. **What may be dropped.** `opt.is_pure` (an unused instruction is removed when it says so) must be false for every operation the model says can trap for some `x`: `x / 0`, `x << bits`, an addition.
4. **Floats.** `simplify` has no float rules and must not get one: every binary operation on `F64` and `F32` constants (`-0.0`, `NaN`, infinities, a subnormal, 2^53) in every operand arrangement must come back unchanged (`x - x`, `x * 0`, `x == x` are not what they seem for `NaN`, infinities and `-0.0`). The values of the float builtins are compared in the test below.
5. **The interpreter.** The same pairs go through `interp.bin_op` / `interp.un_op`, which the differential tests take as the reference: its result and its trap message must equal the model's.
6. **Intervals.** `codegen.range_add` and `codegen.range_mul` over all pairs of intervals with bounds in -6..6 and in a set around zero, the 2^31, 2^32 and sqrt(Int.max) edges and Int.max (1,176,842 pairs): a result is a failure when it is unsound, that is, it does not contain the exact interval of the sums or products of the corners (the extremes of a sum or product are at the corners), or it is an interval where the exact result leaves +-Int.max (`Int.min` is not used, so the clamp is symmetric); every concrete pair of the window -3..3 must land inside. A result wider than the exact interval, or `none` where an interval fits, is only counted in the `info:` line (a slower loop, not a wrong one); the oracle checks the exact intervals the model expects against Python integers (`rangehash`).

The model (`ref_bin`, `ref_un`) is plain `Int` arithmetic with explicit overflow tests; it follows the interpreter's documented semantics: `+ - *` trap on overflow of the type, `/` truncates toward zero and traps at zero and at `MIN / -1`, `%` has the sign of the dividend and `MIN % -1` is 0, a shift count outside `0..bits` traps, `<<` drops bits shifted out, `>>` is arithmetic on a signed type and logical on an unsigned one, `~x` is `-x-1` or `max-x`, `-x` traps at the least value (and for any nonzero unsigned value). `U64` is tried up to `Int.max` only (the fold limit of the optimizer is 2^31, and the SIR constant is an `Int`); a `U64` result above that is marked and not compared here, and the interpreter's answers over the whole type are compared by the oracle (`u64`, below).

## The oracle

`compiler/tests/tools/opt_oracle.py` (Python, standard library only) implements the same semantics with arbitrary-precision integers, so the model is not checked by itself:

- `refhash`: `siq selfcheck-opt refhash` prints a digest of the model's results for every type and operation over the operand lists described above; the script computes the digests again in Python (the generator and the lists are specified in both places) and they must be equal.
- `u64`: `siq selfcheck-opt u64` prints the interpreter's answer (`interp.bin_op` and `un_op` with the type `U64`) for every operation on every pair of about 60 values from 0 to 2^64-1 (the edges of the type and of `Int.max`, 2^32, powers of two, drawn ones; 48,510 results, 5,357 of them above `Int.max`); Python computes each with integers (`+ - *` trap outside the type, `/ %` by zero traps, a shift count of 64 or more traps, `<<` drops the bits shifted out, `-x` traps for any nonzero `x`, `~x` is 2^64-1-x) and the lines must be equal. This covers what the model inside the compiler cannot hold.
- `magic`: `siq selfcheck-opt magic LO HI` prints the multiplier and shift of `codegen.magic` for each divisor; the script runs the sequence the code generators emit for `x / d` and `x % d` (the high half of the signed product, plus `x` when the multiplier is negative as a signed number, an arithmetic shift, plus the sign bit) and compares with the exact quotient and remainder. Every divisor to 65,536 (a reduced run: 4,096), the divisors near powers of two up to 2^31, drawn ones; dividends: every value of the 8-bit types, every value of the 16-bit types for the smallest divisors and the neighbours of every multiple of the divisor for the others, the edges of the 32-bit and 64-bit types and the neighbours of the multiples of the divisor near them, drawn values (a million per divisor class in the full run); and the signed shift sequence of the powers of two. Division of a narrower type is the 64-bit division of its sign- or zero-extended value, so the 64-bit check covers it.

## How to run

```
siq selfcheck-opt                                   # the rules: seconds
python compiler/tests/tools/opt_oracle.py --siq PATH --quick      # the oracle, reduced (about 15 s)
python compiler/tests/tools/opt_oracle.py --siq PATH magic        # the oracle, full division check (about 5 minutes)
python compiler/tests/tools/opt_mutants.py --seed SEED --work DIR # the 28 mutants (about 35 minutes with 3 builds at a time)
cargo test --release --test opt_exh                 # the same and the float builtins, in CI (about 35 s)
cargo test --release --test opt_exh -- --ignored    # the full division check (about 5 minutes; the limit of a test is 10)
```

`opt_exh.rs` also prints every float builtin of `std.math` and the float operators at special values (both zeros, infinities, `NaN`, a subnormal, 2^53 and its neighbours) from a program whose operands are constants, so the optimizer evaluates the calls when the program is compiled, and compares the interpreter with no pass, the interpreter with all passes, and native code with and without the optimizer: the bits must be equal.

## Mutants: does the check catch what it claims?

The check is run against deliberately broken copies of the compiler: `compiler/tests/tools/opt_mutants.py` holds 28 edits of `opt.sq`, `codegen.sq`, `interp.sq` and `wide.sq` (each is applied to a scratch copy of `selfhost/` and built with a seed; nothing in the repository changes). A mutant is caught when a part prints a `FAIL` line, when a part ends with a trap (reported by `opt_exh.rs` as a `FAIL part` line), when the interval line shows a change of precision (a looser but sound interval is no `FAIL`; `opt_exh.rs` asserts that both functions are exact), or when the oracle fails; the script lists which, and the Log entry in `docs/tasks.md` has the result of the last run. A new rule in `simplify` should come with a mutant of it in the same way.

## What it cannot catch

- A rule that is right for every operand pair but wrong for the program around it (a trap moved past a store, a loop pass that changes the order of two traps, `unchecked_indexing`, `sum_loop`, the passes on the control flow; the allocator has its own checker, below): those are the differential tests (`compiler/tests/opt.rs`, `native.rs`, `diff.rs`) and the fuzzer in `compiler/tests/fuzz/`, which compare whole programs. The two complement each other: the fuzzer finds a program that behaves differently and says nothing of which rule, this check finds the rule and the operand pair and says nothing of programs; a rule found wrong here should get a program in `compiler/tests/opt_traps/`.
- Operands the lists do not contain: 32-bit and 64-bit types are sampled (edges and a fixed generator), not exhaustive; 16-bit pairs are sampled; `U64` above `Int.max` is checked only for the interpreter (`u64`), not for the optimizer's rules (a SIR constant is an `Int`, and nothing folds above 2^31).
- Rules written after this check: only `simplify`, `is_pure`, the interval functions and `magic` are covered; the divisions of `loop`, `sum_loop` closed forms and the fixpoint helpers `bounded_arith` and `range_pass` of the code generator need a function to run on and are not exercised here (see `docs/tasks.md`, 6.9a).
- The code generator's own instruction selection (`divide_const`, shifts, `check_range`): the Python oracle checks the arithmetic of the sequence it emits, not the machine code. Native programs are compared with the interpreter by the test suites on each target.
- Errors the model shares with the interpreter: they are written separately, but by the same hand; the oracle repeats the semantics a third time, from `docs/design.md` and the interpreter's own words.

## Mutants of the checkers

The optimizer's rules have `opt_mutants.py`. The modules that make the language's promises have `compiler/tests/tools/check_mutants.py`: a mutant is a copy of `selfhost/` with one small edit of `typeck.sq`, `core_cap.sq`, `core_lower.sq`, `ownership.sq`, `bounds.sq`, `exhaust.sq`, `resolver.sq`, `contracts.sq`, `linarith.sq` or `rc.sq`, built with a seed (about 35 s), and it is caught when the compiler it makes behaves differently from the unmutated one on the corpus. The edits (`cmp` flips one comparison, `andor` swaps `and` and `or`, `cond` replaces the condition of an `if` by `false` or `true`, `push` deletes the push of a diagnostic that was just made, `const` moves an integer constant by one, `cont` deletes a `continue`, `ret` flips `return true` and `return false`) are drawn at random from the candidates of a module, a few of each kind, with a fixed number (`--rng`) so a run can be repeated; a candidate that does not build is replaced by the next. The corpus, in the order it runs and stopping at the first difference: **A** `siq check` of every program of `compiler/tests/diag` (the negative corpus: the E-codes, with the three renderings recorded in `tests/expect`); **E** `siq check --contracts` of the annotated programs of the fuzz generator's second pass (`fuzz/contracts.py`, seeds 1 to 40): the verdict of the prover on 100 or so contracts; **B** the programs of `tests/bounds` and `tests/lib` (what must stay accepted); **C** `siq check selfhost`; **D** for `rc`, `ownership`, `contracts` and `bounds`, native builds of 40 generated programs and their output; **S** the fast cargo tests of the module (`bounds` and `bounds_exact` for `bounds`, `contracts` for `contracts` and `linarith`, `deep`, `verify` and `places` for `rc`, ...) with the mutant as `SIQ`. A mutant that no tier catches is a **survivor**: an equivalent mutant (the edit changes no behaviour; listed with the reason in `check_mutants_equiv.txt`) or a missing negative test, and the work is to write the program that kills it (a file in `tests/diag`, recorded in `tests/expect`) and to check with `--at FILE:LINE` that it does.

```
python compiler/tests/tools/check_mutants.py --seed SEED --base BASE --work DIR --per-module 25    # a sample of each module, a few hours with 3 builds at a time
python compiler/tests/tools/check_mutants.py --list --per-module 25                             # what would be built
python compiler/tests/tools/check_mutants.py ... --control                                      # the unmutated tree: nothing may be caught
python compiler/tests/tools/check_mutants.py ... --at ownership.sq:54,bounds.sq:553             # every mutant of those lines (a new test kills it?)
```

`SEED` builds the mutants (the pinned seed), `BASE` is the compiler of the unmutated tree (its outputs are the reference: the tool does not need the recorded expectations, and the two compilers must agree on the corpus, which `--control` checks). `CHECK_MUTANTS_KEEP=DIR` keeps the compiler of each survivor, for running other tests with it. Do not edit the corpus (or the tree) while a run is going: the reference outputs are taken once at the start. The first run of this tool, 14 mutants of each of the nine modules, is in the Log of `docs/tasks.md` (9.63) with the score of each module and what each survivor became.

What it showed on that first run: the negative corpus alone leaves most of what a checker does on its edges unchecked (each comparison of a `where` bound, the boundary of a limit, what an `if` without an `else` tells about what follows), the prover's verdicts are better watched on the annotated fuzz programs (the E tier killed prover mutants that `contracts.rs` and the diag corpus did not), and a mutant that survives everything often points at a real hole: the survivor of `typeck.sq` that skipped the test of an impl's type arguments led to a program that the checker accepted and that ran a method written for `Box[Int]` on a `Box[Str]` (see the Log).

## The effect checker against a trace

The checker that the ceiling of `siq mcp` relies on (`core_cap.sq`) is also watched from the outside: `compiler/tests/fuzz/effects.py` runs generated programs on the interpreter with `SIQ_EFFECT_TRACE=FILE`, which records the host primitives that really ran, and fails when one of their effect classes is not in the set `siq check --effects` gave for `main` or the test blocks (docs/fuzzing.md, "The effect soundness oracle"). It checks the claim "the effects that happen are inside the inferred set" and not the converse (the checker may say more). What it does not see: effects of code that the interpreter does not run (`@interrupt`, `@export`, `ffi`, a re-exported library module), classes the interpreter has no primitive for, and effects that a program has only on a path the generator did not take. `effects.py mutants` builds the compiler with 81 wrong edits (the effect checker, the grant walk, the lock diff, the ceiling, the file gate of programs and tools) and holds each to the oracle, the metamorphic transforms and the suites that should notice it: of the 27 in the effect checker 23 are caught and 4 are the second guard of a rule another guard holds (docs/fuzzing.md, which also says what is known of the others). Eleven places (`t_var_*`, 9.280) hand closures and function values to functions with effect variables (`fn apply[e](f: || -> Int !e) -> Int !e`): a forwarder, a returned `!e` closure called after a `with`, a callee that keeps its argument, trait methods, aliases, two variables, a variable named like an effect (refused, E0525); a variable is never an effect, so what the oracle sees at run time must be inside what `main` performs and never a word that is not an effect.

## The register allocation checker

The code generator's allocator (`intervals` and `allocate` in `codegen.sq`, linear scan, no live range splitting) decides where every SIR value lives, and the emitter makes the moves between those places. A wrong answer loses a value only for the programs that happen to exercise it, so nothing but the differential tests stood behind it. `selfhost/src/regcheck.sq` is the small separate validator in the sense of CompCert (Leroy, CACM 2009: an untrusted pass and a validator that re-derives what it needs): it shares no code with `intervals` or `allocate`, takes the SIR and the answer as plain data, and does its own liveness (a backward dataflow over the blocks, block parameters defined at the entry of their block).

```
siq build FILE --verify-regs          # hidden; SIQ_VERIFY_REGS=1 in the environment does the same for every build
```

A finding stops the build before any code is written, with status 1 and a message such as `error: internal error: register allocation: fn NAME: block b7: the result v31 takes the location r6 of the operand v30 that dies there, which this instruction does not allow`: the function, the block and the values. The first function with a finding is reported (up to twelve of its findings). The code of a build with the flag is the same bytes as without it (`regcheck.rs` asserts it); the default build does not call the checker.

What it checks, per function:

1. **Domain.** An integer value is in a register the allocator may hand out (x86-64 rbx, rsi, rdi, r8, r9, r12-r15; AArch64 also r16-r24), never in rax, rcx, rdx, r10, r11 (which division, shifts, multiplication and the scratch uses of the emitter clobber: this is the check of "the clobbers at div, shift and mul") and never in a register the function reserved (r8 and r9 hold the cached element pointers of `xs[i]` in some functions); a float or a vector in an xmm register from xmm2-xmm12 (AArch64 also xmm16-23) or a slot; a slot inside the frame, two slots for a vector.
2. **Interference.** No two values that are live at the same point share a register or a slot (whichever the second value is live with is named). The result of an instruction may take the location of an operand that dies there only where the instruction is two-address (`add`, `and`, `or`, `xor` of either operand, `sub` and `mul` of the first, a unary operation, the builtins that update their first operand); a parameter that nothing reads still receives its value from the jump and is checked like the others.
3. **Calls.** A value live across a call, and an operand an instruction that allocates reads again after its call (`IStruct`, `IClosure`, ...), is in a callee-saved register (rbx, r12-r15; AArch64 also r21-r24 and xmm16-23 for non-vector floats) or a slot.
4. **Callee-saved registers.** Every one the function uses (values and the constants the AArch64 code keeps in registers) is in `saved`, `saved` holds only callee-saved registers once each; the registers the prologue really pushed (recorded in the assembler, `Asm.pushes`) are the frame pointer and `saved` in order and every epilogue (`Asm.pops`) pops them in the opposite order; the caller-saved registers the function allocates are all in the list an out-of-line call path saves (`keep_g`, `keep_x`).
5. **Constants in registers (AArch64).** No value lives in the register of a constant while the constant is held.
6. **Moves.** Every parallel move (the arguments of the function, the arguments of the edges between blocks, the arguments of the calls) is replayed on symbolic contents of the locations from the moves `mov_kind` really made: each destination must hold the original contents of its source, and nothing but destinations and the two scratch registers may be written. For the edges the moves asked for are derived again from the locations of the parameters and the arguments. A swap, a cycle broken through the wrong register, a move that is left out or made in the wrong order is found here.

What it does not look at: the instruction bytes. That an instruction that is not a call leaves the allocatable registers alone, that `save_live` stores what `keep_g` lists, that a move between two slots reads the right slot, and that the AArch64 and RISC-V forms of an instruction mean what the x86-64 form does are properties of the emitter, covered by the differential tests and the suites of each target. Two inputs are trusted, and are the code generator's tables: which instructions are calls (`inst_is_call`) and which read their operands after the call (`inst_call_inside`). "Every use reads the location of its definition" holds by construction (one location per value: there is no live range splitting, so there are no reload moves to check); with splitting the checker has to learn the moves.

**Backends.** x86-64 (Windows, Linux) is what the checker was written for. AArch64 (Linux, macOS, and by the same code iOS and Android) and RISC-V use the same allocator and the same emitter with `arm` or `rv` set, so the same checks run on them (the AArch64 domain and callee-saved sets are in `regcheck.sq`; RISC-V has the x86-64 sets), and `regcheck.rs` builds the whole corpus for `linux-arm64`, `linux-riscv64` and `macos` besides the host. WebAssembly has no allocator (values are locals of the engine): nothing to check.

**Run.**

```
cargo test --release --test regcheck                   # the corpus (every program of compiler/tests and examples/ with a fn main) for the host, linux, linux-arm64, linux-riscv64 and macos with --verify-regs; selfhost for the host and linux-arm64 with the checker on
python compiler/tests/tools/regcheck_mutants.py --seed SEED --work DIR            # the 29 mutants (about 15 minutes with 3 builds at a time)
python compiler/tests/tools/regcheck_mutants.py --seed SEED --work DIR --control  # the unmutated tree: nothing may be reported
```

**Mutants.** `regcheck_mutants.py` has 29 edits of `codegen.sq`, each a deliberate allocator or emitter bug in a scratch copy of `selfhost/`, built with the seed; it is caught when `siq build --verify-regs` on the probes (the compiler itself, then `simd.sq`, `simd_big_frame.sq`, `float_regs.sq`, `vector_regs.sq`) prints a `register allocation` error. 21 are bugs of the allocator, the moves and the frames (a register freed one position early, a spill slot given out while live, a call-clobber set short of r9, a callee-saved register not recorded, rdx handed out, liveness dropped at a block end or on back edges, a result in the register of the subtrahend, a prologue that pushes one register too few, an epilogue that restores one too few, a swap broken, the last move of an edge dropped, a register missing from the set an out-of-line call saves, the reserved registers handed out, operands read after an allocating call dying at it, a vector with one slot, a terminator's operand dead one position early, a float in an xmm register across a call, ...): all 21 are caught. One is equivalent (m23: a spill may take a caller-saved register for a value across a call; an interval that outlives one that spans a call spans it too, so no such register is ever the victim). Four more (m26 to m29, 9.422) are bugs of the hints for floats and vectors: the result of a float subtraction or of a vector operation in the register of its second operand, a float that lives across a call handed an xmm register by a hint, a block parameter given the register of its argument although another value holds it; all four are caught (the checker's rule for a float or a vector result: only the first operand of an arithmetic operation, `reuse_ok` in `regcheck.sq`). The run of 2026-12-12 was m09, m17 and m26 to m29; the other 21 were not run again. Three are bugs of emitted instructions (an out-of-line call path that skips a register it should save, a slot-to-slot move that reads the wrong slot, an entry parameter that is not moved): they survive, as said above, and stay in the list to show where the checker ends.

**Cost.** Compiling `selfhost/` with a compiler built from this tree (seed-built, medians of 5 interleaved runs on a shared machine, so about 10 percent noise): 37.2 s before the change, 35.6 s after it with the flag off, 36.0 s with `--verify-regs` (minima 28.7, 28.0 and 30.1 s). The default build does one test of a field (`Asm.trace`) per `push` and `pop` and one of `Gen.rc_on` per function, and shows no change; the flag costs a few percent.

## Secret data and the optimizer (9.158, `compiler/tests/ctcheck.rs`)

`std.crypto` says that no branch, no memory index and no instruction of data-dependent time depends on a secret in the hashes, HMAC, HKDF, AES, GHASH, ChaCha20-Poly1305, X25519, the signing side of Ed25519, and ECDSA signing, ECDH and the public key on P-256 and P-384. That is a statement about the source, and an optimizer pass could turn a mask select into a branch or a table into an index. `siq selfcheck-ct FILE` (hidden; `selfhost/src/ctcheck.sq`) compiles FILE as the pipeline does and runs a taint analysis on the SIR the optimizer leaves (inlining off unless `--inline`, so that the seeds stay at function boundaries; a seed that is not in the program is a `note:` line, never silence). Seeds are the secret parameters of the functions in `default_seeds` (or `--seed NAME:INDEX`; `--only-seeds` leaves the table out). Taint flows through values, through the fields of structs, tuples and variants (one mark for each field), through block arguments and through calls (the parameters of a function are tainted when a call passes a tainted value, its result when it returns one); the length of a list is public, the answer of `crypto.equal` and of the functions in `declassified` is public, a value of an enum without payloads is public. A finding is a branch or a switch on a tainted value, a list, bytes or buffer index or slice bound that is tainted, a division or remainder with a tainted operand (so a signed division by a power of two is one: Pornin's page says some compilers lower it with a jump), a shift or rotation by a tainted amount, checked `+ - *` or negation of a tainted integer (its overflow trap depends on the data: `wrap_add`, `wrap_sub` and `wrap_mul` are the safe forms), the `==` of two lists or byte strings, and a library operation not known to take the same time for every value. Only functions a seeded function can reach are reported. `std.sha3`, `std.mlkem`, `std.mldsa` and `std.slhdsa` are in `default_seeds` too (9.683: one command covers every primitive, and a new one is listed there or it is not checked); their findings in the functions of `public_by_design` (a rejection loop, the check of a public key, the digits and indices that a signature shows, each with its reason) are printed as `public by design:` lines and not counted, `--only-seeds` shows them all, and `tests/ctcheck.rs` lists them so that a new one or a stale entry fails. The check also runs under every optimizer setting (9.682); the `memo` pass's cache is a lookup by its arguments, so a pure recursive function of a secret is reported. The first run found 101 findings in the real code (75 in `poly1305` and 16 in `chacha_block`, all checked arithmetic that cannot overflow, plus `fe_pack`, `fe_unpack` and the length counter of the hasher); the source now uses the wrapping operations there and the check reports none (`tests/ct/primitives.sq`, 0.4 s with the compile), with and without inlining. `tests/ct/mutants.sq` seeds ten leaks (a branch on a key byte, a lookup by one, `+` and `*` for the wrapping forms, a division, a shift, a rotation, a `match`, `==` of byte strings, a loop bound) that must each be reported, and two safe forms (a mask select, a wrapped sum) that must not.

What it does not cover: the machine code under SIR (the code generator is trusted to give equal instructions for equal SIR; `compiler/tests/timing/crypto_timing.sq` measures, and the loops of `ge_cswap`, `fe_mul` and `fe_sqr` were read in the disassembly: no `cmov`, no branch on the mask or the limbs, only the loop counter and the list length), the timing of `mul` and `div` on old cores, and the cache lines of a lookup (there is no lookup by a tainted index; that is what the check says). ECDSA signing, `ecdh` and `ecdsa_public` (both curves) had 133 findings in 18 functions (the Montgomery arithmetic branched on its data, `Mont.mul` and `nat_bytes` indexed by limbs, checked `+` and `*` on limbs, `nat`, `Group.point`, `der_uint` and `ecdsa_sign` branched) and have none now (9.443: masks and wrapping operations, the ladder of masked swaps over complete formulas, Fermat inversion with a public exponent; 0 findings with inlining on and off, and five mutants of the curve code that must be reported: `compiler/tests/ctcheck.rs`). The few places where a secret-derived value is made public on purpose are functions of `declassified` (`nonce_ok`, `open_zero`, `open_less`, `open_equal`, `open_list`, `open_bytes`): the retry of RFC 6979, a zero `r` or `s`, the point at infinity of an ECDH, the decoding of a peer's point, the finished signature; their own bodies are checked like any other code. Verification and the decoding of a peer's point are on public data and take a time that depends on it.

## What a proved claim rests on

A contract the compiler calls `proved` has no test in the code it writes, and a `where` bound it accepts is never looked at again, so each of them rests on something. Written down, in the order of trust:

1. **The reading of the program.** `contracts.sq` turns a function body into linear facts (a symbolic execution; what it cannot write down is an unknown of its type, `weak` says that a fact was left out), `typeck.sq` turns the comparisons of a `where` clause into constraints. A mistake here proves a statement about another program. This is checked by running: `tests/contracts.rs` and the annotated fuzz programs (`fuzz/contracts.py`) run every program as built and with every test kept (`--opt=keep_contracts`), and a proved contract that ever fails, or any difference, fails the suite.
2. **The refutation.** A claim is proved when the facts together with its negation have no integer solution. The search for that (Fourier-Motzkin elimination with gcd tightening, `refute_cube` in `contracts.sq`, `infeasible` in `linarith.sq`) is the part that used to be trusted as one routine. It is now an untrusted prover with a certificate: it can be wrong, and the certificate shows it.
3. **The checker.** `selfhost/src/proofcheck.sq` (under 200 lines, no code of the provers) re-checks a certificate. A certificate is the constraints the prover started from (as rows `c + sum k*x <= 0`, an equality marked as such) and a list of derived rows, each by one of three rules: a constraint (or the negation of an equality), a combination `ka*row a + kb*row b` with `ka` and `kb` positive, or a cut: divide a row by `g >= 2` that divides every coefficient and round the constant up (the Chvatal-Gomory cut; valid because a sum of integers times integers is an integer). It holds when the last row has no variable and a positive constant, which says `0 < c <= 0`. Nothing else is believed: not the order of elimination, not which variable was chosen, not the number of rounds.
4. **The numbers.** The checker works in 64-bit integers with a test before every sum and product, and refuses the least `Int`, so a derivation it cannot follow is rejected, never accepted. The provers' own arithmetic is checked in the same way (`cadd`, `cmul`, a coefficient above 2^40 in `contracts.sq` and above 2^30 in `linarith.sq` is "cannot tell"; the least `Int` is not used), so a refutation that overflows is `unknown`, not `proved`; a certificate the checker rejects for a size reason would be a bug of the prover and is reported like any other.
5. **The lemmas.** A refutation starts from rows, and the checker cannot tell where a row came from. The rows that say what `x / c`, `x % c`, `x / y`, `x % y`, `abs`, `min`, `max`, `clamp` and the range of a type mean are not read from the program: they are built by the functions `lemma_divc`, `lemma_divv`, `lemma_divdef`, `lemma_abs`, `lemma_minmax`, `lemma_clamp`, `lemma_shr`, `lemma_and`, `lemma_orxor`, `lemma_shl` and `range_f` of `contracts.sq`, one function for each fact, and a wrong one (a `c - 1` that should be `c`) would give a "proved" with a certificate that checks. A claim therefore rests on the prover, the checker, and these laws. Each lemma has its law in `selfhost/src/lemma_tests.sq`, run by `siq selfcheck-proofs`: the fact, built as the prover builds it, is evaluated on the operands (every value of `I8` and `U8`, `I16` over its edges, a stride and the values near zero, the edges of `I32` and `I64`, powers of two and 300 values of a fixed generator for the divisions) and must be true for what the operation really gives and, for the facts that define their result (`x / c`, `x % c`, `abs`, `min`, `max`, `clamp`, `x >> j` with `x & (2^j - 1)`, `x << j`, the definedness of a division, the range of a type), false for each neighbouring result, so a fact that is too strong (unsound) and one that is too weak (not the fact its comment says) are both found; the quotient and the remainder by a variable divisor only bound the result and the law checks the bounds they promise for a positive divisor. A new fact about an operation is added with its law, in the same change; the table of schemas is `lemma_tests.sq`, and `compiler/tests/tools/lemma_mutants.py` plants 19 wrong edits in them (`c - 1` for `c`, the two sign cases of `x / c` swapped, `1 - c` for `-c`, the case `y == -1` of the quotient dropped, `y >= 1` for `y <= 0`, ...: 8 on the division lemmas, one each on `abs`, `min` and `max`, `clamp` and the range, two on shifts, one each on `&`, `|`, `^`, and two on `<<`) and shows that every one is caught (19 of 19). The laws check the facts, not their use: that `divrem` calls the right lemma with the right terms is point 1 (the run-time oracle).
**Shifts, masks and bit tests (9.303).** With a literal shift count `j` from 0 to 30 (below the width of the type): `x >> j` is the quotient `q` of `x == 2^j * q + r`, `0 <= r < 2^j`, for every `x` of a signed or an unsigned type. There is no case for the sign, unlike `/`, which truncates: an arithmetic shift rounds down, and so does a logical shift of a value that is not negative (checked by the law over `-128..127` and `j` 0 to 7, and every `I16` and `U8` value). `x & (2^j - 1)` is that `r` for every `x` of a signed type too (two's complement gives the remainder that is not negative: `-1 & 7` is 7), and the pair is written down once for an `x` (`shr_pair`). `x << j` is `x * 2^j` where that fits the type and some value of the type where it does not (the bits shifted out are dropped: an `I8` `100 << 1` is -56 and does not stop the program). `x & y` is between 0 and `y` when `y` is not negative, and the same for `x`; `x | y` is between `max(x, y)` and `x + y` and `x ^ y` between 0 and `x + y` when both are not negative; `x & x` and `x | x` are `x` and `x ^ x` is 0 (the same linear term). A shift count that is not a literal, one above 30 or a type of 64 unsigned bits is an unknown of its type, as before. An unknown made this way has an exact definition (`Def` ops 8 to 13), so a counterexample is computed with the language's own operations and names real operands.

   **A `requires` nothing can satisfy** makes every `ensures` of its function true of no input, and the prover proves each of them, which says nothing. After the `requires` of a function are read, their facts together with the parameters' types are refuted once (one more certificate, checked like the others); when that succeeds the warning `W0014` is reported on the first clause of a minimal contradiction (a clause with the parameters' types or by itself, else the first pair of clauses) and the contracts of the function carry `vacuous` in `--json` and in the listing of `--contracts`. It has no fix: it only points. `std`, `examples` and `bench` give none; `tests/diag/w0014_vacuous_requires.sq` records the three shapes.
6. **What the certificate does not cover.** That the constraints it starts from are the program's (point 1); the `bounds.sq` proofs of `xs[i]`, divisions and `!noalloc`, which are an analysis of loops and guards and not a refutation of linear constraints (they have no certificate; the tests in `tests/bounds` and the oracles of `tests/bounds_exact.rs` watch them); the rules of the optimizer (`siq selfcheck-opt`, the first part of this file, and the passes of 9.21); `proofcheck.sq` itself, which is small enough to read and is tested by `siq selfcheck-proofs` (certificates made wrong in twenty-eight ways, and `linarith` against brute force over a box with every refutation passed to the checker).

### Running it

```
siq check --verify-proofs [--contracts] FILE|PACKAGE   # every refutation behind a verdict is re-checked; a rejected certificate is "internal error: the certificate of ... was rejected" (status 1)
siq selfcheck-proofs [RUNS [SEED]]                     # the checker on hand-made certificates, linarith (`infeasible` and `proves`, two and three variables) against brute force, the laws of the lemmas (a few seconds)
python compiler/tests/tools/lemma_mutants.py --seed SEED --work DIR   # 19 planted wrong lemmas, all must be caught (about 8 minutes)
cargo test --release --test proofs                     # both, and --verify-proofs over tests/proofs, tests/diag, tests/bounds, tests/lib and the examples
```

`--verify-proofs` is not in `siq help`. The default run records nothing: a prover that is not asked for certificates carries one integer per row (an id that is -1), and the build is as fast as before (see the Log of 9.62 for the measurement). With the flag the listing ends with `proofs: N certificates checked, M rejected`; a contract that needs several cubes (the cases of an `or`) or a `where` bound with `==` needs one certificate for each. The checked run is the one to use on a change to `contracts.sq` or `linarith.sq`; `compiler/tests/tools/check_mutants.py` has it as tier P, so a mutant of the provers that makes a proof the checker rejects is caught there.

## The determinism corpus (9.355, `compiler/tests/determinism.rs`)

The claim of the language is that the same input gives the same bytes on every backend, and the differential fuzzer (`docs/fuzzing.md`) compares one run of generated programs. The corpus is the other half: one small program for each row of the table below (`compiler/tests/determinism/*.sq`), run twice, on every backend the machine has, and judged by one routine. A program with no `.pin` file is stable: its standard output, exit status and first `error:` line must be equal on `interp`, `interp2` (a second run), `interp-noopt`, `interp-t7` (`SIQ_THREADS=7`), `native`, `native2`, `native-t1`, `native-t3`, `native-t7`, `native-t24`, `wasm` (`siq build --target wasm`, run by node) and, with `SIQ_DET_LINUX=1`, `linux`, `linux2`, `linux-t1`, `linux-t3`, `linux-t7` (`--target linux`, run in WSL under the lock of the machine), and equal to the golden file `NAME.out` beside it (`SIQ_BLESS=1` writes it; read the diff first). A test file (`sim_trace.sq`) runs as `siq test --sim --seed S --show-output` for three seeds, from two directories, with the `(N seeds, M us, ...)` timing masked. A program with a `.pin` file documents a difference: `reason:`, `differs: A B` (the two must NOT agree, so a change that removes a difference is noticed; a race is run again up to 25 times first), `equal:` and `same-error-line:` for what must still agree, `skip:` for a backend that cannot run it. Four mutants must fail the same routine (a test each): `par_reduce` cut by the thread count, a `Map` that iterates in insertion order, a program that prints a pointer, and a `libm` call in `math.sq` (a test reads the file: no `extern`, no foreign import, one primitive, `sqrt`). AArch64, RISC-V and macOS are not in this runner: the fuzz driver has them (`fuzz/run.py`) and they were not run for it.

| Row | Probe | Program | Result on interp, native (Windows), wasm; Linux x86-64 | Class |
|---|---|---|---|---|
| 1 | `Map`, `Set`, `OrdMap`, keys of `Str`, `Int`, tuple, struct, `Bool`, `Char`, `Float`, removals, past 256 keys | `map_order`, `key_kinds` | same everywhere, key order | stable |
| 2 | elementary functions of `std.math` over a grid, bits printed; a float loop sum | `math_bits` | same bits, with and without the optimizer | stable (not correctly rounded: accuracy is 9.46) |
| 3 | NaN made at run time, read back by `bits` (F64 and F32) | `nan_bits` | one canonical NaN | stable |
| 4 | float printing and parsing of edge values | `math_bits` | same | stable |
| 5 | `List.sum`, `par_reduce`, `par_map`, `parallel_reduce_range` at 1, 3, 7, 24 threads | `float_sum`, `par_helpers` | same bits at every thread count | stable |
| 6 | `parallel_map_range`, `parallel_find_first`, `par_filter` | `par_helpers` | same | stable |
| 7 | `parallel_for` whose body pushes to a shared list | none | the order changes from run to run at 7 and 24 threads: the program's own race | excluded (a data race in the program, not in the language) |
| 8 | tasks, channels, `Shared`, `yield_now`, `sleep` at the default | `tasks_channels` | same everywhere, run to run, if the sleeps are further apart than the clock jitter (see the note) | stable |
| 9 | the same program at `SIQ_THREADS` 7 | `tasks_channels.pin` | the order of the log differs (real threads); `--sim` does not cover real threads | differs, pinned |
| 10 | `fs.list_dir` of names with case, digits, `_`, space, a non-ASCII letter | `fs_list_dir` | sorted bytewise | stable (wasm has no `std.fs`: skipped) |
| 11 | `env.args()`, `env.get` of an unset name | `env_args` | same | stable |
| 12 | `rand.seeded`, `time.fixed`; unseeded `rand` and the wall clock | `rand_time_fixed`; `unseeded_rand.pin` | seeded: same; unseeded: differs run to run | stable; differs by effect, pinned |
| 13 | stack depth of a recursion | `stack_depth.pin` | the depth at which it traps differs (interpreter between 10 thousand and 100 thousand frames, native between 100 thousand and 1 million, wasm over 1 million); the first `error:` line is the same | differs, pinned (host limit, 9.360) |
| 14 | `List.with_capacity` of a size no machine has | `alloc_capacity.pin` | below 2^40 elements lazy in the interpreter and `out of memory` natively and in wasm, where host RAM decides; from 2^40, `out of memory` everywhere (9.629) | differs below 2^40, pinned (host limit, 9.360) |
| 15 | `Ptr.alloc`, `Ptr.addr` | `ptr_addr.pin` | synthetic in the interpreter, a real address natively; needs `!unsafe` | differs, pinned |
| 16 | `Buf.new`, `List.with_capacity` contents | `buf_zero` | zero filled | stable |
| 17 | a child writing both streams, apart and merged, 3 calls | `proc_output.pin` | native: equal, merged output in program order; the interpreter and wasm refuse to start a program | stable native; not available elsewhere |
| 18 | `net.resolve("localhost")` | none | `["127.0.0.1"]`; real DNS cannot be tested here | not testable |
| 19 | `Show` of a closure and of a `Shared` | none | `.show()` of a closure is E0425 (9.360e); identity cannot leak by printing | not testable |
| 20 | `--sim` seeds twice, with `SIQ_THREADS=7`, `--no-opt`, from another directory | `sim_trace` | same, with the timing masked | stable |
| 21 | `--sim` of a built program | `compiler/tests/sim_native.rs` | built without `siq build --sim`: `sim.active()` is false; built with it: the seed's run, the same output and trace hash as the interpreter (7.8a) | same on Windows and wasm, Linux x86-64 and AArch64 (qemu) |
| 22 | AArch64, RISC-V, macOS | `determinism` and `sim` on the Mac, `hosts.sh` for Linux AArch64 (9.555) | macOS and Linux AArch64: same as the rest, interpreter and `--sim` (section 9.555 below); RISC-V: not run | stable on macOS and AArch64; RISC-V not measurable (the compiler does not build for it) |
| 23 | `task.spawn_thread` jobs: results by `join` and by `poll`, an `Atomic` and a `Shared` the jobs share, a `Str` list result; the same under `--sim` (the job runs at the call, its draws are the seed's) | `spawn_thread`, `spawn_thread_sim` | same everywhere and at every thread count: native runs the jobs on real threads, the interpreter and wasm at the call | stable |
| 24 | `task.job_pool` jobs: 40 jobs through 1, 3 and 40 workers give the same results (by `join` and by `poll`), the first-in first-out order of one worker, an `Atomic`, a `Shared` and a `Str` list result; the same under `--sim` (the job runs at the submit, its draws are the seed's) | `job_pool`, `job_pool_sim` | same everywhere and at every thread count: native runs the jobs on worker threads, the interpreter and wasm at the call | stable |

A finding of the first run: tasks that `task.sleep` for times 1 ms apart wake in an order that follows the real clock, and on a loaded machine the interpreter gave two orders for one program (`tasks_channels.sq` as the probe had it). The corpus program sleeps 30 ms apart; the sleeps of a real program are a source of order like any wall clock (under `--sim` the clock is virtual and the order is the seed's).

Run it: `SIQ=PATH/siq cargo test --release --test determinism` (about 2 minutes on one Windows machine; the interpreter, native and wasm parts), and `SIQ_DET_LINUX=1` adds the WSL part (about 6 minutes more, because every program is built for Linux and run five times).

## `--sim` run twice and the trace hash (9.356, `compiler/tests/sim.rs`)

`siq test --sim` prints a 64-bit trace hash on every line of a simulated test (the hash of the seed given or failing; for a sweep the chain of all of them; `"hash"` in `--json`) and on the replay line, with the generator version: `run it again with siq test --sim --seed 20 (generator 4, trace 3fa9c1d27be04e55)`. The hash folds in every decision of the run in order: each draw with its bound and answer (`sim.draw`: the scheduler, latency, every fault), each clock read, each virtual sleep, each random read, and each call that went to the host with its answer (a file read from a real disk, when allowed, is in it by content; a line printed by its length only; the captured text is compared as text). `--verify` runs every seed a second time in a second interpreter (made once for the file and reset between runs: a runner costs 2 to 3 ms, and one for each seed cost more than the runs) and compares the hashes, the number of entries, the printed text and the verdict; a difference prints the number of the first entry that differs, both entries and both hashes. `--trace FILE` writes the log, one entry a line. What the audit cannot see: state inside the interpreter that two runs of the same seed make alike (both interpreters ran the same earlier seeds), and anything the test reads that does not pass through a host call (in the interpreter every read of a clock, a random source, a file, a socket or the environment is a host call).

| Check | Result |
|---|---|
| `--verify` over 1,000 seeds of `race.sq` "one step" and "save keeps trying", and seeds 1 to 4 of `trace.sq`, `threads.sq`, `loopback.sq` | silent (no difference) |
| a test that keeps a counter in a real file (`--sim-allow fs --verify`; without the allow the first read ends the test, see below) | caught on seed 1: `not reproducible: entry 1 is host call fs.sys_read ...` |
| the same without `--verify` | passes all 10 seeds: the leak is invisible to a single run |
| a scheduler that draws once more (`skip=sim.draw(eligible)` followed by another `sim.draw`, in a copy of the library) | the golden hashes move (`compiler/tests/sim/golden_hashes.txt` holds 12: 4 seeds of `trace.sq`, one of them 2^62 + 1, 4 of `loopback.sq`, 4 of `race.sq`; the test needs one to move) |
| the 12 golden hashes on Linux x86-64 (a `siq` built with `--target linux`, run in WSL) | the same 12 hashes as on Windows, and `--verify` silent on `trace.sq` seed 7 |
| seeds 1 and 1 + 2^32 | two runs (one when the generator kept 32 bits); 2^63 - 1 is a seed; 2^63 is refused |
| cost of `--verify`, 2,000 seeds of `race.sq` "one step", this machine (the compile of about 0.5 s not counted) | 1.3 to 1.9 times the time of the plain run (three measurements of 2,000 seeds each, on a machine shared with other work: compile 0.5 s, plain 0.8 to 1.3 s, with `--verify` 1.3 to 1.7 s) |

The golden hashes are the contract that a stored seed means the same run: they may change only with `GENERATOR` in `selfhost/src/simhost.sq` bumped in the same commit (the test says so). Version 1 was xorshift32 over the low 32 bits of the seed; version 2 is splitmix64 over all 63 bits, and the hash itself is new; version 3 (2026-12-24) added the places of `--sim-race` between the `Shared` and `Atomic` operations of a program, and the number is part of the hash, so every golden hash moved with it.

## Overlapping steps under `--sim` (9.664, `compiler/tests/sim.rs`, `compiler/tests/sim/race_tasks.sq`)

**The gap.** The scheduler of `std.task` is Siqod code shared by every back end. A native program with `SIQ_THREADS` above 1 runs steps of different tasks at the same time and takes the scheduler's word (`sys_take_word`) at each of its operations, so another thread can run between any two of them. The interpreter runs one step at a time, so a plain `--sim` never cancels a task in the middle of its step, never closes a channel while a receiver is parking, never lets a deadline fall between "looked at the capacity" and "queued". Five races of that kind were found by outside tools and by native stress runs, none by `--sim` with 1,000 seeds (9.632: a cancel during a step left the task in a waiting list, a deadline left its sender in a channel's list, a cancelled step's frame was released outside the scheduler, which gave a false deadlock and a shared cancel flag; 9.650: a bounded channel looked at its room and queued in two holds).

**The model (`--sim-race`, `sys_overlap` in `compiler/std/task.sq`).** Every place where a step takes the scheduler (`sys_state`: each operation of a step, and the one that notes its end) is a place where another thread may have run since the step let go. With `siq test --sim --sim-race` a seed decides, at each such place (one time in five, while fewer than 3 steps are nested and fewer than 2,000 have been put in), to run one round of the work loop of another thread there and then, on the same stack: `sys_pick`, the very code of `sys_work` (the same choice among the ready tasks by the seed, the same rule for task 0, the same deadlock test), then `sys_run`, a whole step of that task. That step takes the scheduler at its own places, which may run a third step inside it. When no task is ready, a coin may let time pass in the running step: the virtual clock goes to the first timer if it is within 20 ms (a slow step, not a stall of every thread) and that timer's task is made ready and taken. The model is a pool (`SIQ_THREADS` above 1: any thread takes any task but task 0 on its pinned thread), whatever `task.pool` says. The cancel flag is one word of the program that the scheduler's hold does not guard (`sys_release_frame`), so it is a place of its own (`sys_race_point`), skipped while the scheduler is held. A step that overlaps shows no new interface: tests are the same `test` blocks, the failure line says `--sim-race --seed N`, and `--verify` runs the run twice as before.

**Locks.** A thread that needs a lock another holds waits for it; a step run on this one stack cannot. So no step is put inside one that holds a `Shared` lock (`sim.draw(-5)` counts them, in the interpreter, native and `wasm`; nothing is drawn), and nothing of the library may take the scheduler while it holds the word of a fake: `std.net` did (the task's own number, asked between `net.taken` and `net.put` in `accept` and `read`), and the step that ran there took the held word and was given the 1 in it for a network (`field access on Unit`, `invalid memory access`). A word of a fake that holds no value (0, or 1 while it is held) now stops the program with a message in place of being followed (`compiler/tests/sim/race_fake.sq`, `fake_escape.sq`). The same word is why a handle of a fake kept after its block has an answer of its own (`accept` fails, `port` is 0).

**Between the cell operations of the program.** Until 2026-12-24 only the scheduler's takes were places: the model was made the smallest that uses the real unlock points, for the races of `std.task` itself, so a `get` followed by a `set` (or `load` then `store`) with no wait between them passed `check`, `--sim` and `--sim-race` and lost updates on threads. A build for the simulation (and `siq test --sim --sim-race` on the interpreter) now puts a call of `task.sys_cell_point` before each call of a method of `Shared` and each `Atomic` operation of the program's own files (`selfhost/src/racepoints.sq`, after `comptime` and before the optimizer, the same for the interpreter, native and `wasm`; without the flag the call returns at once). There the seed may run a whole step of another task (one time in five, nested 3 deep, 2,000 in a run, a budget of its own). No time passes there: with a place at every operation a clock that could move would fire timers that no slow step reaches. A place is skipped while any `Shared` lock or the scheduler's word is held (a step run on this stack cannot wait for it: the rule that stopped earlier correct programs). The library's own files have no places, so a fake's word is never held where one is; a race that lives inside a library type is not reached this way. `compiler/tests/sim/cell_races.sq` (three lost updates that `--sim` passes and `--sim-race` finds within 100 seeds) and `cell_ok.sq` (the whole forms, 300 seeds). Measured on Windows, 100 seeds: a test that is mostly `Shared` and `Atomic` operations takes about 4 times as long with the flag (47 ms to 181 ms).

**The lock order (`siq test`, `--sim`; `selfhost/src/lockorder.sq`).** A step is never cut while it holds a lock, so no seed finds two locks taken in opposite orders: the interpreter runs one thread and both orders pass. `siq test` records, for each `Shared` taken while others are held, the task and all it held, and fails the test at the take that closes a cycle (2 to 4 locks) of takes by different tasks that can run at the same time and share no third lock. Not reported: one task in both orders, a common outer lock, and two takes that a chain of spawns, joins (or scope ends), channel messages or `close` puts in sequence (a bounded channel also orders a receive before a later send, so one used as a lock counts). The check errs towards silence there: any earlier send orders any later receive of the channel. A flag orders too: a task that reads an `Atomic`, or finishes a hold of a `Shared` (the queue of a `Hub` is one), is after the tasks that wrote it before, whether or not it looked at what it read (a counter both tasks bump can so hide a cycle in the one schedule that runs). A `Shared` passes order on where a hold ends, never at the take, and the locks of the cycle itself pass none (so a program whose only order is a value kept in one of those locks is still reported). Not known to it: locks of jobs and threads started with `spawn_thread` (they run at the call, as their spawner), and native builds (`siq test --native` does not check). `compiler/tests/sim/lock_order.sq`.

**Nothing changes without the flag.** `sim.draw(-2)` (new, answered by the host, no draw and no trace entry) says whether the flag is on; natively and in wasm it is the constant -1, and the scheduler keeps the answer in `Sched.race`, so a run without the flag takes the same decisions in the same order: the 12 golden hashes of 9.356 are unchanged, and the four lines with `|race` in `golden_hashes.txt` pin the traces of the new mode (the same on every host). The decision of the opt-in is a flag and not an attribute `@sim(race)`: the same `test` blocks run both ways (CI can run the whole suite with and without it), and the cost is only paid by who asks: one draw at each place, and the steps that overlap are steps that would have run anyway (the 17 tests of `race_tasks.sq`, 300 seeds each: 5.9 s plain, 5.7 s with the flag, Windows).

**What it finds (the acceptance test).** `a_simulation_with_overlapping_steps_finds_the_races_native_threads_found` takes the current `task.sq` and puts each old fault back as an edit of its text (every anchor exactly once): (1) no `sys_detach` at the end of a cancelled step, (2) no unlink of the senders in `sys_detach`, (3) the release of the cancelled step's frame outside the scheduler with the step already counted out (the false deadlock), (4) the same release with the step still counted (the shared cancel flag, which only the place of `sys_race_point` reaches), (5) `sys_send_wait` and `sys_send` in two holds, and (6) 1, 2, 3 and 5 together with the release of (3) and (4), which is `task.sq` before 9.632 and 9.650 (checked once against `git show fb7f0be9^:compiler/std/task.sq` with the model's edits applied: the same results). The test uses `--std` on the compiler under test (the library is read from the directory; there is no scratch compiler per file). For each: `--sim` with 300 seeds passes (the old simulator missed it); `--sim --sim-race` with 300 seeds fails on `race_tasks.sq` (17 `test` blocks: the 15 variants of `tests/cancel/race_variants.sq`, among them the bounded channels with bounds 1, 3 and 2 and 16 senders, and the two supervised ones); the failing seed replays to the same failure text and trace hash; on the fixed code 300 seeds pass and `--verify` is silent. Measured on Windows (the first failing seed of each test that fails): (1) 9 of 17 tests, seeds 1 to 39; (2) 3 tests, 1 and 2; (3) 11 tests, 3 to 235; (4) 5 tests, 2 to 97; (5) 3 tests, 2 to 4; (6) 14 tests, 1 to 74.

**What it covers, and what it does not.**

| | |
|---|---|
| covered | the interleavings of the critical sections of `std.task` that native threads reach by taking the word between two operations: cancel, deadline, close, join, scope, channels (bounded too), `select`, timers, the cancel flag |
| covered, nested only | overlap is strictly nested: the injected step runs to its end before the interrupted one goes on. Two steps that each cross a place while the other is in the middle of its own (A1 B1 A2 B2) are not reached; the faults above all need only A1 B A2 |
| places | the scheduler's takes inside a step, the cancel flag, and before each `Shared` method and `Atomic` operation in the program's own files (below; not the library's own, and not between the take and the put inside a `Shared` method); not the work loop's own takes between steps, not an operation in the middle of a computing step (a task is cut only where it takes the scheduler, as natively it is only at a wait that it can be cancelled) |
| not modelled | the memory order of atomics and of the plain words the threads share (the model is sequentially consistent: a stale read, a store seen late, a torn word), the real time a step takes (a step takes none unless the clock coin lets 20 ms pass), the number of threads (any number is the same pool), a thread waking another (`sys_wait`, `sys_wake_idle`), `spawn_thread` and job pools (run at the call), I/O threads and sockets |
| known imprecision | every model thread is worker 0 for the frame's test of the cancel flag (`worker + 1`), so a frame of an injected step sees the flag set by the interrupted one as its own; a trap of an unsupervised injected step inside a supervised step is told as a failure of the supervised one (the program ends either way); a step with a long deadline (over 20 ms) is never expired by a slow step |

The model does not prove the scheduler race-free: it is a search that finds what it reaches, replayable by seed. A fix that is only right for the interleavings it reaches is still wrong; the native stress runs of 9.632 and 9.650 stay.

## Litmus tests of `Atomic` on real hardware (9.691, `compiler/tests/litmus.rs`, `compiler/tests/litmus/litmus.sq`)

**What it is.** Four shapes written in Siqod over `Atomic`, run on real threads (`task.spawn_thread`) by a native program: store buffering (SB: `x=1; r1=y` against `y=1; r2=x`), message passing (MP: `x=1; y=1` against `r1=y; r2=x`), load buffering (LB: `r1=y; x=1` against `r2=x; y=1`) and independent reads of independent writes (IRIW: four threads). Each iteration is fenced by a spin barrier made of `Atomic.add` and `Atomic.load` (two barriers: the cells are cleared between them), so both threads start their few accesses within a few nanoseconds of each other; the results are kept in a list of each thread and counted after the join. `Atomic` is sequentially consistent, so the outcome SC forbids (SB: both loads 0; MP: flag 1, data 0; LB: both loads 1; IRIW: the readers disagree on which write came first) must be seen 0 times in 10 million iterations (`SIQ_LITMUS_ITERS`): `an_atomic_litmus_test_never_shows_a_forbidden_outcome`. The same four shapes over plain loads and stores of raw memory (`Ptr.read_volatile` and `write_volatile`: one machine instruction each, no ordering) are the control: store buffering MUST show on every real machine, so a count of 0 there fails `the_plain_control_shows_store_buffering_so_the_test_can_fail` (the test can fail). The runner skips a machine with fewer than 4 processors and any target without a native back end; the interpreter cannot run it (a thread runs to its end at its call, the barrier would wait for ever).

**Results, 10 million iterations each (forbidden outcomes; 2026-12-17).**

| machine | SB over `Atomic` | MP | LB | IRIW | control SB (plain) | control MP | control LB | control IRIW |
|---|---|---|---|---|---|---|---|---|
| x86-64, Windows, 24 processors | 0 | 0 | 0 | 0 | 410,445 | 0 | 0 | 0 |
| x86-64, Linux (WSL), 24 processors | 0 | 0 | 0 | 0 | 896,414 | 0 | 0 | 0 |
| AArch64, the Mac, 8 processors (shared, loaded) | 0 | 0 | 0 | 0 | 3,051,578 | 330,225 | 0 | 0 |

**What the control shows, and what it does not.** Store buffering shows on all three machines and message passing on the AArch64 one (x86-64 keeps stores in order, so MP over plain accesses shows nothing there, as the architecture says). Load buffering and IRIW were not seen with plain accesses on any machine in 10 million iterations (the Arm architecture allows them for plain accesses; they were not observed here): their `Atomic` rows say that nothing forbidden was seen, and that is all they say. Only SB (all three machines) and MP (the Mac) are shown to be able to fail. RISC-V has no hardware here (`qemu` is a translator and cannot show weak ordering), so its rows of the table in `docs/design.md` section 7 are read from the code and the manual's mappings, not run. The Linux AArch64 target was built, not run. Linux and the Mac ran a binary cross-built by `siq build --target linux` and `--target macos` (the runner itself ran on Windows).

**The mutant.** A copy of the compiler whose `Atomic.store` is a plain store (the `xchg` of x86-64 and the exclusive loop of AArch64 replaced by one `mov` or `str`) was built and the suite run with it: store buffering over `Atomic` appeared 336,524 times (Windows) and 1,470,945 times (the Mac) in 10 million iterations, and message passing 11,418 times on the Mac; the real compiler shows none. So the suite sees a broken lowering of `store` on both architectures. The mutant was not kept.

## The AArch64 and RV64 encoders against the assembler (9.712 to 9.715, `compiler/tests/encoders.rs`, `selfhost/src/enc.sq`, `compiler/tests/regs_probe.rs`)

**What it is.** Both back ends are translations of the x86-64 stream (`x64.sq`) into words built by `a64.sq` and `rv64.sq`. The interpreter knows no encodings, so a wrong field that happens to give the right value on the programs run is invisible to the fuzzer. GNU `as`, `objdump` and `llvm-mc` (WSL Ubuntu or a Linux host) are the second oracle: a row is one call of an encoder and the text of the same instruction; the words must be equal, `objdump` must decode them and its text must assemble to the same word. The golden files keep the words, so `siq test` in `selfhost/` checks the encoders on every machine with no tool.

**Counts, 2026-12-18.**

| check | values | result |
|---|---|---|
| AArch64 rows (`a64.golden`) | 3,043 (2,944 words, 99 logical immediates refused by both) | 0 mismatches, 2,768 decoded and assembled again |
| RV64 rows (`rv64.golden`) | 787 | 0 mismatches, 687 assembled again |
| translation rows (`x64.golden`) | 332 (542 words, decoded and run) | 0 mismatches |
| logical immediates, 64 and 32 bit | 100,000 (29,710 accepted, 70,290 refused by both) | 0 |
| `fmov` immediates | 19,966 (2,195 constants) | 0 |
| RV64 `li` | 100,000 (412,729 words decoded and run) | 0 |
| RV64 `hi20`/`lo12` | 25,003 offsets | 0 (finding: no 20-bit high part above 0x7FFFF7FF, `rv64.auipc_reach`) |
| AArch64 constants | 100,000 (264,536 words) | 0 |
| AArch64 load, store, `lea` displacements | 20,000 each (46,613, 46,613, 45,512 words) | 0 |

**Not covered.** RV64 memory orderings cannot be observed under qemu (its translation does not reorder as RVWMO allows): they follow the tables of the manual and are checked by reading. Timing and UNPREDICTABLE forms other than `stlxr` are not tested. The register probe of the C calls (`regs_probe`) passes under qemu-aarch64 and on the Mac; RV64 has no C calls.

## A simulated test and the real world (9.357, `compiler/tests/sim.rs`)

Under `siq test --sim` the host of the run answers the clocks, the sleeps, the random bytes and `sim.draw` itself, passes printing and the capture of output, and ends the test at any other host call that reaches the real world: `fs` (`fs.*`, `net.sys_file`), `net` (`net.*`, `task.sys_poll` with sockets), `env` (`env.*`, standard input) and `proc`. The message names the effect, the call, the function of the library it came from and its first argument when that is a text, never a content: `simulated test touched the real fs: fs.sys_read("secret.txt") (from fs.read_text, fs.read_bytes); put it behind fs.memory() ...`. `--sim-allow fs,net,env,proc` or `[sim] allow = ["fs"]` in `siq.toml` lets the calls through (and into the trace hash). Tests: refusal and pass with the allow list, no content in the message, pass without `--sim`, `env` and `net`, a bad list (status 2), the manifest, `--verify` and `--sim-allow` without `--sim` (status 2). `proc` has no test: the interpreter cannot start a program (`std.proc` answers `Unsupported` before the host), so the name is accepted for a host that can, and checked by nothing yet. No `--sim` test of the repository (`compiler/tests/sim`, `examples/sim`, `par`, `rand`, `cli`) touched the real world: none changed.

## The fakes against the world they stand for (9.548, `compiler/tests/fake_vs_real.rs`, `compiler/tests/fake_vs_real/`)

`--sim` and the tests of a program are only as good as `fs.memory()`, `net.fake` and `time.fixed` are like the disk, the sockets and the clock. One program (`fake_vs_real/src/{files,netrows,timerows}.sq`, run by `main.sq`) holds the operations as rows: the file system on a directory of the disk and on `fs.memory()`; the network on loopback sockets and on `net.fake` with no faults; time on the real clock with short sleeps and on `with time = time.fixed(..)`. Each row prints a property of the result (the variant of the error, the bytes in all, `ok`), never a path, an address or the segments the real stack used; the runner prints `NAME, real, fake, same|DIFF`. A pair that differs is fixed in the fake, or pinned in `expected_differences.txt` with a host (`any`, `windows`, `unix`) and a reason; the test fails for a difference that is not pinned and for a pin that matches none.

| Host | Rows | Equal | Pinned | How |
|---|---|---|---|---|
| Windows 11 x86-64, interpreter | 152 | 131 | 21 | `cargo test --test fake_vs_real` |
| Linux x86-64 (WSL), interpreter | 152 | 135 | 17 | the program run by `siq run` there (the compiler cross-built for Linux); the cargo test was not run on Linux |
| macOS | not run | | | 9.555 |

**Fixed (12): the fake or the real call was wrong.** The memory file system now refuses what a disk refuses: a part of a name over 255 bytes (`NameTooLong`), `create_dir` over a file (`Exists`), `list_dir` and `remove_dir` of a file (`NotDir`), a rename of a file over a directory (`IsDir`), of a directory over a file (`NotDir`) and over a directory with entries (`NotEmpty`). `net.fake` now refuses a connection to an address that nothing listens at (`Refused`, was `NotFound`), and answers `accept` on a closed listener and a read or write on an end closed here with `Other` (was `Reset`; `is_fatal` is true for `Other`, so a loop around `accept` ended on a real listener and spun on a fake one). And the real `fs.create_dir` answered `ok` for a path that is a file on Linux (Windows said `Exists`): it now checks. A first version also made a write, an append and a rename into a directory that is not there fail with `NotFound`; it broke the examples and the SQLite tests, which write `a/journal` into an empty memory file system, so it was withdrawn and the three rows are pinned: the documented model is that a directory exists once made or once a file lies in it.

**Pinned (the pins of the file).** The fake's implicit directories (three rows, above); Windows answers `Denied` for the renames over a directory, replaces a file with a directory and reports a name of 300 bytes as `NotFound`, and a refused loopback connect with a 500 ms limit ends as `Timeout` (Windows retries it for about two seconds); the interpreter on Linux has no byte-range locks; `net.fake` does not resolve the host of `listen` and has no UDP (`udp_bind` is `Unreachable`; the 11 UDP rows are pinned, a model of UDP is item 9.748). (The row for `task.sleep` under `time.fixed` was pinned until 9.730 made `time.fixed` reach the scheduler; it is a pair now.)

**Mutants.** `a_damaged_fake_turns_a_row_red` runs the table against six damaged copies of the library (`create_dir` that stops refusing a file; a write past the end that writes nothing; a write after a shutdown that goes through; a read on a closed end that is not refused; the end of a stream not reported; a sleep that does not move the clock) and each turns its row red: one per area at least. The mutant the item names, a datagram delivered twice, needs a model of UDP and waits for 9.748.

**What it does not show.** That the fake is right where no row looks; the rows are a floor, and every difference that 9.554 finds becomes a row. That a fake agrees with the real world in timing (a real sleep is short and a property, not a measure). A peer that resets (`SO_LINGER`) and a name that does not resolve are not rows: the first has no call in the library, the second needs the network.

## The `--sim` goldens and the corpus on other hosts (9.555)

`--sim` is the interpreter, so one seed should give one trace hash on every host. The 12 lines of `compiler/tests/sim/golden_hashes.txt` and the corpus of 9.355 were run on each host that has a compiler (2026-12-16, the tree of this commit; Linux and the Mac ran the tree one commit earlier, which differs only in tests and notes).

| Host | How | Goldens (12) | Corpus (interpreter and the other backends of the host) | Result |
|---|---|---|---|---|
| Windows 11 x86-64 | `cargo test --test sim --test determinism`; and every golden line and every corpus program with a golden file run by a script | 12 of 12 equal | 15 of 15 programs with a golden equal, the others pinned | equal |
| macOS, Apple Silicon | `cargo test --release --test sim --test determinism` with the compiler built on the Mac from a recent seed | 25 tests of `sim.rs` pass, among them the golden test | 6 tests of `determinism.rs` pass (interpreter, native, wasm where the host has them, the four mutants) | equal |
| Linux x86-64 (WSL) | 2026-12-22: `hosts.sh` with the compiler cross-built by `siq build selfhost/src/main.sq --target linux` | 19 of 19 equal (the file has grown from 12 lines) | 16 of 16 programs with a golden equal (interpreter), 8 pinned or without one | equal |
| Linux AArch64 under qemu | 2026-12-22: the same, `--target linux-arm64`, under `qemu-aarch64-static -L /usr/aarch64-linux-gnu` | 19 of 19 equal | 16 of 16 equal (interpreter), 8 pinned or without one | equal |
| Linux RISC-V | none | none | none | not measurable: the compiler itself does not build for `linux-riscv64` (`E0218`: its sources use `extern "c"` and `Ptr.of`, which a RISC-V static image has not), so no interpreter runs there; programs built for it are compared by the fuzz driver only |

What this settles: on Windows, macOS and Linux (x86-64 and AArch64) the same seed gives the same trace hash and the corpus the same output, no difference. What it does not: RISC-V (a gap, not a skip: the compiler would have to be built for it first), and the qemu run stands for the semantics of AArch64, not for its timing. A run on 2026-12-22 first showed 4 differing hashes on Linux: `hosts.sh` did not read the `|race` field of the golden file (`--sim-race`); it does now. Item 9.555 stays open for RISC-V only.

## Cross-platform sweep (2026-12-11)

Many changes had been verified on Windows only or on part of the suites, so every test binary of `compiler/tests` (142) was run one at a time (`cargo test --release --no-fail-fast --test NAME`, the compiler named by `SIQ`) on the tree of commit f9575511, on three systems: Windows 11 x86-64, Linux x86-64 (Ubuntu 24.04 in WSL, GNU binutils 2.42, node 18) and macOS 27 on Apple Silicon (shared machine, default `kern.ipc.somaxconn` of 128 and 256 open files per process, node 26). On each system the compiler was built by `bootstrap/bootstrap.sh` (`bootstrap.ps1`) from the pinned seed of 557ed90 (the macOS seed file checked against `bootstrap/seeds.sha256`): stage 2 equals stage 3 everywhere. A suite that failed was run again alone, then the cause was read. The first run on Linux and macOS used the tree unchanged; Windows ran after the fixes below, and the three suites that are red on all systems were also run on Windows before the fixes as the control.

**First run (before any fix):** Windows 1 suite red (`android`, a hang, below; `audio_win`, `bounds_exact` and `window` red in the control), Linux 5 suites red, macOS 8 suites red. Passing tests: Windows 1,256, Linux 1,255, macOS 1,242 (the counts differ where a test is only for one system). **After the fixes:** Windows 142 of 142 suites green, Linux 142 of 142, macOS 139 of 142 (`cli`, `native`, `opt`, all three for one cause, items 9.266 and 9.267 in `tasks.md`, both fixed on 2026-12-12: see the second run).

### The red tests

| Test | Systems | Cause | What was done |
| --- | --- | --- | --- |
| `audio_win` `a_dependency_needs_the_audio_capability`, `window` `a_dependency_needs_the_ui_capability_to_open_a_window` | all | Since the lock ceiling (9.113) a dependency granted a capability the lock does not record is refused until `siq lock --accept-caps`; the two tests granted `audio` / `ui` and checked at once | the tests write the lock first |
| `bounds_exact` (both tests) | all | 9.93 made a call of a closure that was just made a direct call: a closure called where it is made (also one that captures) is free, so `!noalloc` accepts it and the bench no longer counts its allocation; the table still expected a refusal and the old counts. A Mac run also read 3.06 allocs/op for 3 (the tolerance was 0.05) | the refused closures are now passed to a function that is not inlined, the counts follow, the tolerance is 0.2 |
| `hashes` `the_sha_instructions_are_encoded_as_the_reference_disassembler_reads_them` | Linux, macOS | the image has no section headers, so GNU `objdump -d` prints nothing (`objdump has no cpuid`); the `objdump` of macOS is LLVM's and prints other text | `-D -b binary -m i386:x86-64`, and the comparison is made only when `objdump --version` says GNU |
| `fuzz_found` (wasm backend) | Linux | node 18 has no `WASI.getImportObject()`; every wasm case ended with status 134 | `wasm_node.mjs` uses `wasi.wasiImport` when there is no `getImportObject` |
| `mcp` (8 tests) | macOS | the scratch directory is under `/var/folders`, a link to `/private/var`; the server's root is the real path of its working directory, so a path given as `/var/...` is outside the root | `common::tmp_base` gives the real name on macOS |
| `android` | Windows with a device | the example `netplay_echo/src/server.sq` serves until it is stopped; the test ran it on the device and on the interpreter (35 minutes lost, then a 600 s kill). The Linux, macOS and RISC-V tests already skip `server` | `android.rs` and `ios.rs` skip it too; the suite is green on the device (9 tests, 8 minutes) |
| `native` `network_options_backlog_and_write_parts`, `opt` (`net_options.sq` under every pass setting), `cli` `run_prints_what_was_recorded_on_the_programs_of_the_repository` | macOS | `net_options.sq` needs a backlog of 300 and macOS cuts it to `kern.ipc.somaxconn` (128): `connections kept in the backlog 128 failed 172`; `net_idle.sq` needs more than 256 open files (green with `ulimit -n 8192`) and, in the interpreter only, prints `woke in the order they waited false` in about two runs of three while the native program prints `true` | fixed 2026-12-12: 9.266 (the harness raises the open-file limit and leaves `net_options.sq` out where the system's listen limit is below 1,024) and 9.267 (the wake-up order was the program's assumption that a write has arrived, not the scheduler; the second run below) |

No other test was red on any system, and none was a flake after the first run except the 3.06 allocs/op above. Not run anywhere in the sweep: what needs a host that none of the three has (a booted Android device on Linux and macOS, an iOS simulator, PostgreSQL where the suite cannot find `SIQ_PG_BIN`, a GPU where the suite cannot open one): such a test prints `skipped:` and passes, as it does in every run.

### The second run on macOS (2026-12-12)

The tree of b8bb4641 with the changes of 9.266, 9.267 and the `F_FULLFSYNC` call, on the same Apple Silicon Mac (a shared machine, the shell's 256 open files, `kern.ipc.somaxconn` 128, nothing changed on it), every test binary one at a time with `cargo test --release --no-fail-fast --test NAME` and the compiler built by the harness from the pinned seed of 557ed90 (`SIQ_SEED`); a log per suite. The repository had 167 test binaries by then (142 at the first sweep): **163 suites green at the first run, 4 red, 1 of the 4 green on a rerun, 3 red for causes older than these changes (9.417 to 9.419):**

| Suite | First run | After | Cause |
| --- | --- | --- | --- |
| `cli` | 31 ok + 1 red | 32 of 32 | `api_ctx_and_query_answer_what_was_recorded`: the recorded text of `api std.fs` (the comment of `sync_full`) was blessed after the run had started; the rerun on the final tree is green, and so is `run_prints_what_was_recorded_on_the_programs_of_the_repository` (9.266 and 9.267 at work) |
| `web` | 17 ok + 1 red | red | `programs_print_in_a_browser_what_the_interpreter_prints`: `lib_compound_once_d.html` never finishes in the browser (`the browser did not finish (twice)`). The same file on Windows, with the compiler of this tree and with one built from b8bb4641, and on a second Mac run (killed by a lost ssh connection): not a loaded machine, not one of the changes of the day; filed |
| `bench` | 7 ok + 1 red | red | `allocations_and_bytes_per_operation_are_counted`: `make 100` takes 6 allocations, the test expects 7. The same on Windows, and on a compiler built from b8bb4641 itself, so it is not one of the changes of the day (the compiler of the pinned seed gives 7): a change of list growth since the first sweep, filed |
| `intervals_scale` | red | red | `liveness_grows_with_the_size_of_the_function`: 23.6 ms at 800 and 89 to 92 ms at 1,600 (the limit is three times the larger of the small one and 20 ms: 71 ms); the same on a compiler built from b8bb4641, so not from the changes of the day; the first sweep had it green: filed |

The five suites asked for by name ran their native rows on the Mac (the harness runs them): `traps` 7, `determinism` 6, `fake_threads` 4, `relay_gaps` 9, `sqlite` 30 and 1 ignored (the 1.1 GiB test); all green. `native` 113, `opt` 30 and `macos` 6 are green with no change of the machine: `net_options.sq` is left out of the runs by the harness where the listen limit is below 1,024 (the line `skipped:` says so), the open-file limit is raised by the harness, and `net_idle.sq` is run in full (20 runs of the interpreter and 20 of the native program, all `true`). Passing tests over the 167 suites of the first run: 1,413 (4 red tests, 3 ignored).

Linux x86-64 (WSL Ubuntu, stage 2 = stage 3 of this tree): `fs_handles` 8, `native` 115, `cli` 32 green. Windows: `fs_handles` 8, `primitives` 5, `spec` 7, `native` 116, `regcheck` 4, `opt` 30 and `cli` 31 of 31 (the whole suite once more after the bless) green; `bench` and `web` red as above.

### Every suite

Each cell is the number of passing tests of the suite on that system (a note says when the first run was red). The first line of a pair of numbers that differ is a test that exists for one system only.

| Suite | Windows | Linux | macOS | Notes |
| --- | --- | --- | --- | --- |
| android | 9 (first run 1 red, green after the fix) | 9 | 9 | W: the server example ran on the device for ever; fixed (skip). Linux and macOS have no device, the device tests skip |
| art | 69 | 69 | 69 |  |
| art_tools | 7 | 7 | 7 |  |
| art_watch | 5 | 5 | 5 |  |
| audio | 7 | 7 | 7 |  |
| audio_win | 3 (control before the fix: 1 red) | 3 (first run 1 red, green after the fix) | 3 (first run 1 red, green after the fix) | lock needs --accept-caps; fixed in the test |
| bench | 8 | 8 | 8 |  |
| bench_gen | 4 | 4 | 4 |  |
| bidi | 5 | 5 | 5 |  |
| bigint | 5 | 5 | 5 |  |
| bits | 6 | 6 | 6 |  |
| bootstrap | 2 | 2 | 2 |  |
| bounds | 9 | 9 | 9 |  |
| bounds_exact | 2 (control before the fix: 2 red) | 2 (first run 2 red, green after the fix) | 2 (first run 2 red, green after the fix) | closures that are called where they are made are free since 9.93; table updated, allocs/op tolerance 0.2 (macOS read 3.06 for 3) |
| cbor | 5 | 5 | 5 |  |
| ceiling | 6 | 6 | 6 |  |
| cheader | 7 | 7 | 7 |  |
| cli | 31 | 32 | 32 (31 ok + 1 red at the first sweep) | macOS: net_options.sq and net_idle.sq (9.266, 9.267), green after both |
| codegen_regs | 4 | 4 | 4 |  |
| compound_once | 1 | 1 | 1 |  |
| constgen | 10 | 10 | 10 |  |
| contracts | 16 | 16 | 16 |  |
| corpus | 2 | 2 | 2 |  |
| coverage | 17 | 17 | 17 |  |
| deep | 5 | 5 | 5 |  |
| deque | 5 | 5 | 5 |  |
| diff | 12 | 12 | 12 |  |
| dispatch | 4 | 4 | 4 |  |
| dyn_trait | 9 | 9 | 9 |  |
| editions | 11 | 11 | 11 |  |
| effect_ceiling | 7 | 7 | 7 |  |
| elemfld | 6 | 6 | 6 |  |
| examples | 2 | 2 | 2 |  |
| expect | 1 | 1 | 1 |  |
| f32 | 6 | 6 | 6 |  |
| fenv | 1 | 2 | 2 |  |
| ffi_abi | 1 | 1 | 2 |  |
| ffi_open | 3 | 3 | 3 |  |
| first_try | 18 | 18 | 18 |  |
| fixint | 12 | 12 | 12 |  |
| flatlist | 7 | 7 | 5 |  |
| float_order | 5 | 5 | 5 |  |
| floattext | 3 | 3 | 3 |  |
| fma | 2 | 2 | 2 |  |
| fp | 9 | 9 | 9 |  |
| freestanding | 3 | 3 | 0 |  |
| freestanding_riscv64 | 4 | 4 | 4 |  |
| fs_handles | 8 | 8 | 8 |  |
| fs_links | 2 | 2 | 2 |  |
| fuzz | 12 | 12 | 12 |  |
| fuzz_blocks | 9 | 9 | 9 |  |
| fuzz_diff | 5 | 5 | 5 |  |
| fuzz_found | 1 | 1 (first run 1 red, green after the fix) | 1 | Linux: node 18 has no WASI.getImportObject; wasm_node.mjs falls back |
| fuzz_native | 9 | 9 | 9 |  |
| gfx | 8 | 8 | 8 |  |
| gpu | 38 | 38 | 38 |  |
| h2 | 13 | 13 | 13 |  |
| hashes | 7 | 7 (first run 1 red, green after the fix) | 7 (first run 1 red, green after the fix) | Linux: GNU objdump needs -D -b binary on an image with no sections; macOS: its objdump is LLVM, only GNU objdump is compared |
| heap_check | 5 | 5 | 5 |  |
| hof | 7 | 7 | 6 |  |
| hot_reload | 6 | 6 | 6 |  |
| http_server | 11 | 11 | 11 |  |
| i18n | 3 | 3 | 3 |  |
| input | 13 | 12 | 13 |  |
| input_evdev | 1 | 3 | 1 |  |
| intparse | 6 | 6 | 6 |  |
| ios | 4 | 4 | 8 | macOS ran with SIQ_IOS_SIMULATOR=none (no simulator started); Linux and Windows run the 4 that need no Mac |
| jpeg | 3 | 3 | 3 |  |
| kdf | 5 | 5 | 5 |  |
| lang_gaps | 8 | 8 | 8 |  |
| lightgpu | 2 | 2 | 2 |  |
| linux_arm64 | 8 | 8 | 8 |  |
| linux_riscv64 | 5 | 5 | 5 |  |
| lock_ceiling | 8 | 8 | 8 |  |
| lock_frozen | 2 | 2 | 2 |  |
| lock_malformed | 3 | 3 | 3 |  |
| lsp | 8 | 8 | 8 |  |
| macos | 2 | 2 | 6 | the sixth (macOS only) sees the calls of `sync_full` with an inserted library (9.231) |
| map_range | 4 | 4 | 4 |  |
| mathfn | 6 | 6 | 6 |  |
| mcp | 26 | 26 | 26 (first run 8 red, green after the fix) | macOS: /var is a link to /private/var; the scratch directory is now given by its real name |
| native | 114 | 113 | 113 (109 ok + 2 red at the first sweep) | macOS: network_options_backlog_and_write_parts (somaxconn 128), net_idle needs more than 256 open files (9.266, 9.267), green after both |
| native_flush | 15 | 15 | 15 |  |
| netplay_pong | 3 | 3 | 3 |  |
| ogg | 3 | 3 | 3 |  |
| opt | 30 | 30 | 30 (29 ok + 1 red at the first sweep) | macOS: net_options.sq, every pass setting (9.266), left out where the listen limit is below 1,024 |
| opt_exh | 3 | 3 | 3 | 1 ignored (the full division check, run by hand) |
| package | 41 | 41 | 41 | 1 ignored |
| pair_mut | 3 | 3 | 3 |  |
| par | 5 | 5 | 5 |  |
| parsefloat | 2 | 2 | 2 |  |
| pe_manifest | 3 | 2 | 2 |  |
| pg | 7 | 7 | 7 |  |
| places | 3 | 3 | 3 |  |
| platformer | 6 | 6 | 6 |  |
| proc_capture | 3 | 3 | 3 |  |
| profile | 8 | 8 | 8 |  |
| proofs | 4 | 4 | 4 |  |
| prop | 4 | 4 | 4 |  |
| quadratic | 6 | 6 | 6 |  |
| rand | 7 | 7 | 7 |  |
| ranges | 4 | 4 | 4 |  |
| rational | 6 | 6 | 6 |  |
| rc | 10 | 10 | 10 |  |
| repair | 16 | 16 | 16 |  |
| repro | 3 | 3 | 3 |  |
| robust | 1 | 1 | 1 |  |
| run | 12 | 12 | 12 |  |
| save | 5 | 5 | 5 |  |
| shipped | 21 | 21 | 21 |  |
| signals | 5 | 6 | 6 |  |
| sim | 8 | 8 | 8 |  |
| simd | 5 | 5 | 5 |  |
| slotmap | 6 | 6 | 6 |  |
| sorting | 4 | 4 | 4 |  |
| source_text | 5 | 5 | 5 |  |
| spec | 6 | 6 | 6 |  |
| sqlite | 12 | 12 | 12 |  |
| std | 63 | 61 | 61 |  |
| steam_lib | 0 | 1 | 1 |  |
| str_append | 4 | 4 | 4 |  |
| task | 13 | 14 | 13 |  |
| text_speed | 6 | 6 | 6 |  |
| toml | 5 | 5 | 5 |  |
| tools | 6 | 6 | 6 |  |
| trust | 6 | 7 | 7 |  |
| tz | 7 | 7 | 7 |  |
| tzif | 8 | 8 | 8 |  |
| ui_spike | 3 | 3 | 3 |  |
| unicode | 10 | 10 | 10 |  |
| vec32 | 6 | 6 | 6 |  |
| verify | 4 | 4 | 4 |  |
| vulkan | 1 | 1 | 1 |  |
| vulkan_window | 2 | 2 | 2 |  |
| wasm | 13 | 13 | 13 |  |
| wasm_flush | 2 | 2 | 2 |  |
| web | 18 | 18 | 18 |  |
| web_fake | 15 | 15 | 15 |  |
| window | 15 (control before the fix: 1 red) | 16 (first run 1 red, green after the fix) | 16 (first run 1 red, green after the fix) | lock needs --accept-caps; fixed in the test |
| words | 4 | 4 | 4 |  |
| ws | 8 | 8 | 8 |  |
| zstd | 5 | 5 | 5 |  |

## What `Secret` guarantees and what it does not (9.516, 9.520 to 9.522, `compiler/tests/secret.rs`, `compiler/tests/releases.rs`)

**The claim.** A `std.secret` `Secret[T]` is never written by the library: not by a formatter (`"{x}"`, `show`, `print`, `log.*`, a panic or trap text, the failure text of `siq test`, `siq bench`), not by an encoder (`json`, `cbor` through JSON, `toml`, `save_json`, a derived `Json`: a compile error `E0428`), and it has no `Eq`, `Ord` or `Hash` (`E0428`; `equal` and `equal_text` compare in constant time and release nothing). Evidence: the canary table of 9.515 sends one text through 24 formatter rows and 10 process channels with a plain carrier (every one leaks) and with a `Secret` (none does), on the interpreter and natively, and five mutants of `secret.sq` each change what the tests compare.

**What kind of claim.** Explicit secrecy, in the sense of the literature on taint tracking (Schoepe, Balliu, Pierce and Sabelfeld, 2016): the value does not flow to a sink through the library's own code. It is not noninterference, and no core calculus or machine-checked proof of that exists for Siqod; until one does, the word is not used for the language in a claim (a test reads the public files: `the_word_noninterference_is_never_a_claim`). A branch on the revealed value, its length, a trap it causes and its timing are not covered, and `equal` and `equal_text` are an oracle: they count no release, so a loop of guesses finds a short value with `secret.releases()` at 0 (pinned by `equal_is_an_oracle_and_counts_no_release`). Memory scrubbing is 9.488 and is gated by 9.487; constant time is `siq selfcheck-ct` (9.158) and 9.486; each has its own words. A program that calls `reveal` holds a plain value and may print it.

**A release is counted and is never a machine fix (9.520).** One table (`selfhost/src/releases.sq`) lists the library functions that hand a protected value out: `Secret.reveal`, and the unescaped tag `[[raw x]]` of a template literal. `siq check --json` (and the `check` tool of `siq mcp` with `format` `json`) ends the object of each file with `"releases":{"count":N,"files":[{"file","count"}],"sites":[{"file","line","col","what"}]}`, `count` 0 for a program with none (the object is then just `{"count":0}`), so a host can set a ceiling by count. Limits: a release written as a tag inside a template file read at run time is not in the source and is not counted; a program that calls `reveal` through a name the checker did not resolve to the library method is not counted (none is known). No fix of any diagnostic writes a name of the table: `no_fix_of_the_checker_writes_a_name_of_the_table` scans every fix producer of the checker's source, and `no_fix_text_of_the_diagnostic_corpus_names_the_table` runs `siq check --json` over the diagnostic corpus and the refusals of `Secret` and reads every `with` text; a mutant that adds a release to a fix is caught by `a_fix_that_writes_a_release_is_caught`. Decision: the count of `check` is the interface; a package that calls `reveal` is not listed in `siq check --effects` or the lock summary, because a release is not an effect (an effect is an action on the world, 9.523 d) and the lock records effects.

**What a record file may hold (9.521, decided inside 9.364).** The journal of `siq run --record` (built: 9.364 step 1, `siq topic record`) keeps the answers of host calls (`net` reads, `env`, `rand.bytes`, file reads) in the clear, in a private file. Reason: a replay must serve the same bytes, and a scrubbed record cannot repeat a failure that depends on a secret's value (a signature that fails to verify); the compiler cannot tell which bytes of a read are secret; a `Secret` is made after the host answered, so what the record holds is what the host said. The topic says it is private and that sampling is not a privacy control. What exists is the trace of `siq test --sim`: it holds the order of decisions and the kinds of host calls and, for a call, a 64-bit fingerprint of its answer; `what_a_host_call_answered_is_not_in_the_simulation_trace` seeds a canary from `env`, `net.fake` and `rand.bytes` and finds none in the trace, the output or the errors. A fingerprint can confirm a guess of a short value. The record-file half is `a_secret_read_from_env_and_net_is_in_the_private_journal_and_in_no_output` in `compiler/tests/record.rs`: the canary of `env` and of a socket is in the journal in the clear (the file is mode 0600 where the system has modes) and in no output, error or replay output.

## The text path gives the same bytes on every target (5.6f10, audit of research #13, `compiler/tests/textdet.rs`, `compiler/tests/textdet/`)

The research report on the font and text stack asks for no floating point in the text core, because FMA and a reordered sum can change a glyph from one architecture to the next. Siqod's rule is different: `Float` is IEEE double, the compiler never fuses or reorders a floating-point operation (the order of every sum is the order of the parentheses in the source) and the only libm-free primitive is `sqrt`, which IEEE makes exact. Nobody had checked the text path against that rule. The package `compiler/tests/textdet` is the check: it draws every glyph the four faces map (Inter Regular, Inter SemiBold, Noto Sans Hebrew, Noto Sans: 523, 523, 33 and 514 glyphs, the code points the cmap of each gives below U+D800) at 11, 14, 18, 32 and 72 pixels with `Canvas.text` (a quarter-pixel phase that changes from glyph to glyph, dark ink over a light ground with alpha blending in the encoded space, and once at 14 pixels in the linear space), reduces each cell to a SHA-256, and prints one SHA-256 of the cell digests for each face and size, plus 24 lines (a Latin, Greek and Cyrillic line with kerning pairs, a Hebrew and Latin line in left-to-right, a right-to-left and a first-strong paragraph, at the five sizes and once in the semibold face in the linear space) drawn the way `ui_paint` draws them (the bidi order, a face for each run) with the pen width in thousandths of a pixel. 48 lines, `compiler/tests/textdet/expected.txt`.

**What was run (2026-12-18, the tree of the commit that adds this section): the 48 lines are byte-for-byte the same on** the interpreter (all 48; the 16th-glyph sample of `expected_quick.txt` also under `cargo test`), native Windows x86-64, native Linux x86-64 (Ubuntu in WSL), Linux AArch64 and Linux RISC-V (RV64GC, `siq build --target linux-arm64` and `linux-riscv64`, run under qemu-user 8.2.2 in WSL), macOS AArch64 (the Mac, a binary built with `--target macos` on Windows and run natively on Apple Silicon) and `wasm` (node 26 WASI). The same cross-build run of the gallery of `std.ui` (`compiler/tests/ui/src/gallery.sq check`, 90 pictures of every widget in three themes at 1x and 2x, the text cells of them included) gave the CRC-32 lines of `compiler/tests/ui/expected.txt` on Windows, Linux x86-64, AArch64, RISC-V (qemu) and the Mac (not on `wasm`: the gallery writes files). `compiler/tests/textdet.rs` holds the lines as a test: the interpreter, the host's native build, `wasm` and, on a Linux host with qemu-user, AArch64 and RISC-V.

**Every `Float` operation between the outline in the font and the blend** (`compiler/std/gfx.sq`; everything after the last row is integer: the cells and spans of `spans`, `blend_run` and `paint_span`, and the 256-entry sRGB-to-linear table, which is a list of integer constants, `div255`):

| # | Where | Operations | Why it is the same everywhere |
|---|---|---|---|
| 1 | `ft_f2` (composite scale, shear) | `Int` to `Float` of an `i16`, divide by 16384.0 | an exact conversion, a division by a power of two |
| 2 | `Transform.then` (a composite child, depth at most 6) | 8 multiplies, 4 adds, as `(a*b + c*d) + e`: the parentheses fix the order | no fused multiply-add (the compiler never makes one), so each product and sum is rounded once |
| 3 | `ft_outline`, simple glyph: `Transform.apply` of the identity | `(1.0*x + 0.0*y) + 0.0` for each point | exact: a product by 1.0 or 0.0 and a sum with 0.0 do not round |
| 4 | `ft_contour` (an off-curve pair has an implied on-curve point) | `(a + b) * 0.5` | one rounded add, then an exact halving |
| 5 | `ft_spans`: `k = size / upem`, the transform `{a:k, d:-k, e:phase*0.25}`, `Float` to `Int` of `size*16 + 0.5` | divide, negate, multiply by 0.25, multiply, add, truncate | single rounded operations; the key is an integer |
| 6 | `flatten`: `Transform.apply` of every point | `(k*x + 0.0*y) + e`, `(0.0*x + (-k)*y) + 0.0` | as 2 and 3 |
| 7 | `flat_quad`: second difference, length, count of pieces | `x0 - 2.0*x1 + x2` (left to right), 2 multiplies, 1 add, `sqrt`, a divide by `4*tol`, `sqrt`, compare, truncate, a compare (`segments`: at least 1, at most 500, NaN is 1) | `sqrt` is correctly rounded by IEEE on every target (a machine instruction, never a library call: a test reads `math.sq`); the rest are single operations |
| 8 | `flat_quad`: the points of the curve | `t = i / n`, `u = 1.0 - t`, `((u*u*x0 + 2.0*u*t*x1) + t*t*x2)` for x and y, then `fx` | the order is fixed by the parentheses and the left-to-right rule; no fusing |
| 9 | `fx` (to 24.8 fixed point): `v*256.0 + 0.5`, a range clamp, `Float` to `Int` truncation, a compare to floor | one multiply, one add, compares | a power-of-two scale and one rounded add; the only place a Float becomes an Int in the outline path, and it is the same truncation on every target |
| 10 | `flat_cubic` (`CFF` is not read, so only a path built by hand gets here, not a glyph) | as 7 and 8 with the cubic's second differences | same reasons |
| 11 | `place`: pen and phase | `r.1[i].to[Float]() * k` (a multiply), `x + that`, `* 4.0`, `floor` | single operations; `floor` is an exact operation |
| 12 | `Canvas.text`: the origin | `Transform.apply(x, y)` of the canvas's moved transform, `(oy + 0.5).floor()` | as 3 |
| 12a | `ui_paint.text`: where the baseline goes | `px = size * scale`, `Font.ascent`/`descent` = `asc * size / upem`, `base = f(y) + (f(h) - (asc + desc)) / 2.0 + asc`, `f(v) = v * scale` | single operations in the written order; `base` becomes `oy` of row 12 |
| 13 | `measure`, `x_at`, `index_at`, `wrap` (not drawing, but layout) | `u.to[Float]() * k`, sums of those, compares | the same single operations |

**What the equal hashes show and what they do not.** The test cannot prove that no target ever fuses an operation (it is 7 x 48 lines of evidence on about 9,500 glyph drawings, not a proof); it shows that the rule held for every outline, size and quarter-pixel phase of the shipped faces, and the hashes will move if a change to the code generators or the library makes one target round differently. The qemu runs are user-mode emulation (soft-float for the RISC-V and AArch64 floating-point instructions, which is IEEE by construction), not silicon: the Mac is the only AArch64 hardware run. Not run: iOS, Android, a RISC-V board, an AArch64 Linux machine, Windows on Arm. The rewrite of the rasterizer into fixed point that the report asks for is not needed for determinism; it might still be wanted for speed on in-order cores (9.756 holds the measurement that decides it).

## Holes of the effect checker, found and closed

A ceiling (`siq run --ceiling`, `siq mcp --allow`, the grants of a dependency) is as strong as the effect checker and the classes of the primitives it reads. Each hole found in them is listed here with the test that pins it. The rule: a new hole adds a row and a permanent place in the generator of `compiler/tests/fuzz/effects.py` (or in the corpus of `compiler/tests/common/ceiling_cases.rs`); `compiler/tests/claims.rs` fails for a row whose test does not exist.

| Date | Item | Class | The hole and its closure | Test |
|---|---|---|---|---|
| 2026-12-11 | 9.112 | hidden effect | a private function, a closure, a trait object, a generic, `defer`, `comptime` or a constant performing an effect the signature does not say: charged to the public function (E0440, E0442, E0443) | `hidden_effects_of_a_dependency_are_refused` |
| 2026-12-11 | 9.112 | entry point nobody calls | the test blocks, `@interrupt` and `@export` functions of a dependency: held to its grant | `a_test_block_of_a_dependency_stays_inside_its_grant` |
| 2026-12-11 | 9.119 | handler | a trait impl naming an effect its trait does not (E0524), `with io` discharging more than input, a closure that outlives its `with` (9.166) | `the_adversarial_corpus_is_refused_under_a_narrow_ceiling` |
| 2026-12-11 | 9.279 | effect variable | a type variable named like an effect, a function value given to a function with an effect variable (E0525) | `effect_variables_are_judged_by_what_their_arguments_perform` |
| 2026-12-11 | 9.163 | argument injection | an argument that starts a second command on Windows or begins with `-` | `an_argument_cannot_start_a_second_command` |
| 2026-12-11 | 9.365 | wrong resource | a file read declared `!net`, and primitives named directly under `with net = net.fake(..)`: a file is `!fs`, the primitives only the library needs are `pub(pkg)` and `!unsafe` for others | `a_dependency_cannot_reach_the_system_through_a_primitive_of_another_resource`, `internal_primitives_are_not_reachable_from_user_code`, `every_primitive_of_std_has_a_row_with_the_effect_of_its_resource` |
| 2026-12-11 | 9.366 | gate parity | the file gate of a program weaker than the gate of the tools (names of the trust boundary, odd names) | `one_gate_for_the_files_a_program_opens_and_the_paths_a_tool_is_given` |
| 2026-12-11 | 9.366 | link | a link or junction inside the root followed by a program | `a_program_does_not_follow_a_link_inside_the_root` |
| 2026-12-11 | 9.366 | dependency outside the root | a `path` dependency outside the root loaded by the tools | `a_path_dependency_outside_the_root_is_refused` |
| 2026-12-11 | 9.367 | empty setting | an empty `SIQ_EFFECT_CEILING` read as no ceiling | `a_blank_ceiling_variable_never_opens_the_server` |
| 2026-12-11 | 9.368 | check and run | the sources read twice, a file changing in between | `a_source_changed_between_the_check_and_the_run_is_refused` |
| 2026-12-12 | 9.372 | nested server | a second `siq mcp` started from inside a program of the first, asked for a wider `--allow`: the launch ceiling is now in the environment of the programs, where `SIQ_EFFECT_CEILING` only narrows | `a_nested_server_is_held_to_the_ceiling_of_the_first` |
| 2026-12-18 | 9.522 | claim | the words about `Secret`: explicit secrecy, not noninterference; a release is counted by `siq check` and is never a machine fix | `nothing_leaks_from_a_secret_on_the_interpreter`, `no_fix_of_the_checker_writes_a_name_of_the_table`, `the_word_noninterference_is_never_a_claim` |
| 2026-12-27 | with | library call | a library module that calls the system itself (`tz`, `mmap`, `asset_fs`, `steam`) inside `with fs = fs.memory()` or `with net = net.fake(..)`: such a call was not counted as one the replacement leaves unanswered, so the program was reported without the effect; it is charged now, through an impl of a trait of the library too, and `asset_fs.Notifier.open`, `mmap.map` and the zone file of `tz` ask for the replacement first | `a_library_module_that_calls_the_system_is_not_answered_by_the_fake`, `a_replaced_disk_has_no_notices` |
| 2026-12-27 | option | unread ceiling | a `--ceiling` that a command took without a word and held nothing to (`siq build`, `siq fuzz`), an empty one read as no ceiling, a second one in place of the first, `siq mcp --allow=LIST` or an `--allow` with no value read as no ceiling: each is refused before anything runs, and so is an option `build`, `test`, `fuzz` or `mcp` does not know | `a_ceiling_is_never_taken_and_not_held`, `an_option_mcp_does_not_know_never_opens_the_server` |

## The trust chain (6.3, `bootstrap/verify-chain.ps1`, `bootstrap/chain.sha256`, `docs/seed-release.md`)

**The question.** No second compiler checks the one in Siqod: it builds itself (stage 2 = stage 3, `compiler/tests/bootstrap.rs`), but a compiler that carries a defect forward reproduces itself too (Thompson, "Reflections on Trusting Trust"). The classic answer is diverse double-compiling (Wheeler): compile the same source with two independent compilers and compare. The repository has one independent implementation, the Rust compiler frozen on 2026-11-15 in `bootstrap/rust/` (1.8 MB of Rust, no dependencies, built by `rustc`).

**What the Rust compiler can still do (measured 2026-12-18).** It reads the language of the day it was frozen. It builds `selfhost/` of the first commit after the freeze (`9286989`, the first seed: stage 1 = stage 2 = stage 3 = the pinned file, for all four systems) and of the next 91 commits (to `dc763445`, 2026-11-17); the 92nd (`26fce5da`, 6.1k) uses a local named `ok`, and locals that share a name with a module item, which the Rust compiler refuses (`E0201`, `E0205`). The tree of the second seed (`d67c533`) is 5 errors in 3 places of 2 files away: renaming those three locals (`bootstrap/bridge/d67c5332.patch`, 7 changed lines) lets the Rust compiler build stage 1, and stage 2 and stage 3, which compile the commit as it is, are the pinned seed byte for byte on all four systems. The tree of the third seed (`557ed90`, 94 errors in 18 files: functions of the library and rules it has never heard of) and every later one is out of its reach; the HEAD of 2026-12-18 shows 55 errors in the first pass over 23 files.

**The chain** (`chain.sha256`; `verify-chain.ps1` on Windows, `verify-chain.sh` on Linux and macOS):

| Link | Commit | Built by | Compared with |
|---|---|---|---|
| 0 | `9286989`, the first seed | the Rust compiler | the pinned files of 4 systems |
| 1 | `d67c533`, the second seed | the Rust compiler, stage 1 from the tree with the 7-line patch | the pinned files of 4 systems |
| 2 | `557ed90`, the third seed | link 1 | the pinned files of 3 systems and the unpinned `siq-linux-arm64` |
| 3 | `a599253a`, a bridge (no release): the last commit that link 2 builds (the next one uses `std.proc.run`, which the seed's library lacks) | link 2 | the hashes the chain wrote the first time |
| 4 | `852f38f77`, a bridge (no release): the first commit whose compiler builds itself in half the memory (1,455 MiB of commit instead of 3,040 on Windows). Link 3 needs about 3.6 GiB to build the sources of 2026-12-26 and passes the 4 GiB heap limit where it builds them for macOS; this link builds them in 1.8 GiB | link 3 | the hashes the chain wrote the first time |
| tree | the working tree | link 4 (`-Tree`) | stage 2 = stage 3 |

Each link is three stages as `bootstrap.ps1` does them (stage 1 by the compiler of the link before, stage 2 by stage 1, stage 3 by stage 2; stage 2 and 3 must be equal), the other three systems' files are cross-built by stage 2, and every hash must be the recorded one. The script stops at the first link and file that differ, names the recorded and the rebuilt hash and says that every link before matched. The sources are `git archive COMMIT selfhost`, never the working tree. A new seed or bridge is added with `-Add COMMIT` (`docs/seed-release.md`); `the_chain_manifest_agrees_with_the_pins_and_the_history` (`compiler/tests/repro.rs`) keeps the manifest, the pins and the history consistent without the hour a rebuild takes.

**What it proves.**
1. The three published seeds, and every pinned file of them, are what the sources of their commits give, starting from a compiler that is not a Siqod executable. At links 0 and 1 that is Wheeler's check proper: an independent implementation (different language, different code generator) and the seed make the same bytes of the same source, so a defect that lives only in the executables of those seeds would show as a divergence.
2. Past link 1 the chain is a rebuild of each link from the one before it: the Rust root is only the start. Reaching the root is by induction (a compiler that reproduces the sources' meaning compiles the next commit into what that commit's source says), so the claim is "this binary is the product of this commit's source and the Rust root", not "a second compiler agrees": nobody else compiles `557ed90`.
3. The cross-built files are the native compiler's: for the four systems the hashes of stage 3 are equal whether the system's own compiler or the Windows one builds them (`bootstrap.rs`, and the macOS and Linux runs of `docs/tasks.md` R.2g).

**What it does not prove.** That the sources are honest (the chain ties binaries to sources; reading the sources is review); that `rustc`, the linker, the processor or the operating system are (they are the root: a defect in the Rust compiler's own code that is also the same defect in the seed is not a divergence); that a miscompilation that all links share is absent (the differential tests below look for those); that a bridge is a release (a bridge is a commit nobody published: its hashes are what the chain made when it was recorded, and the only check is that they come out again); anything about the AArch64 Linux file of the third release, which no machine has run (`docs/seed-release.md`).

**When the chain breaks.** A link whose compiler cannot build the next release's tree (the language moved, or the sources have grown until the link is `out of memory`) needs a bridge: the last commit it builds (found by trying commits in order, binary search is enough: the language only grows) built first, its hashes recorded with `-Add`. A commit whose sources use what its own compiler introduced, so that no earlier compiler can read it, needs a bridge patch for stage 1, as `d67c533` does: the smallest renames, applied to stage 1 only, so that the commit's own stage 2 and 3 are the commit.

## Reproducible builds: what was checked and what depends on what (6.3, 6.3d)

The same commit built twice gives the same bytes when only the place, the time and the environment differ. Checked on 2026-12-18, Windows and Linux (the Windows-built Linux compiler, WSL Ubuntu; the Mac was not run for this item):

- The programs `hello`, `shapes` and `tasks` of `compiler/tests/repro/` for the 20 targets and flags of `repro.rs` (`the_build_does_not_depend_on_the_directory_the_clock_or_the_environment`): the second build in a directory four levels deep with a name that shifts every offset, an old modification time on the source, `TZ=Pacific/Kiritimati`, another user and computer name, `LANG` and `LC_ALL` set to Turkish, the `PATH` reversed, other `TEMP`, `TMP`, `HOME` and `USERPROFILE`, `SOURCE_DATE_EPOCH`, `SIQ_THREADS=3`, 2.2 seconds later than the first. Same bytes, for the source given by an absolute path too. The same by hand on Linux for 39 builds (all four systems' targets, `-g`, wasm, `--lib`) and on Windows with the pdb, and for a package built by `siq build` in two places.
- The compiler itself: the stages of the chain are built in different directories each time (`SIQ_CHAIN_DIR`, the Rust compiler's `target`, `selfhost/target/bootstrap`) and every stage 3 equals the one recorded from the maintainer's machine, for four systems.
- By reading: there is no clock, random number, user name or host name in a path that writes an output (`env.get` is read for the switches of the tools and tests in `build.sq`, `SIQ_ANDROID_KEY` and `HOME` for the APK key; nothing for the executables), the PE time stamp is 0, `fs.list_dir` returns names sorted by bytes (`compiler/std/fs.sq`), so the order of modules of a package is the same on NTFS and ext4.

What does depend on something, by design: (1) **an APK is signed by a debug key made from random numbers on each machine** (`apk.sq`, `~/.siq/android-debug-key`, or `SIQ_ANDROID_KEY`): the bytes of an APK are the same only under the same key (the tests fix it; the `.so` of `--lib` has no signature and is the same everywhere); a release key is the user's. (2) **`-g` records a relative source path as it was given** (`siq build sub/p.sq -g` says `sub/p.sq`). An absolute one is named from the root of its package, or by its file name when it is in none (`package.debug_name`), so no byte says where the sources were, and `siq build /abs/dir/p.sq -g` is the same everywhere; a debugger that is started elsewhere is told the directory (`directory /abs/dir` in gdb). Without `-g` no path is written. (3) The switches `SIQ_FLAT_LISTS`, `SIQ_LAYOUT_SEED`, `SIQ_LAYOUT_FN`, `SIQ_LAYOUT_HDR`, `SIQ_ALLOC_CENSUS`, `SIQ_NO_REGRET`, `SIQ_VERIFY_REGS` and `SIQ_AGG_MUTANT` change the code the compiler writes, on purpose (the measurement harness of 9.192 and the mutants); a release build must not have them set.

## Translation validation and cross-checks: what each catches

Siqod has no verified compiler, and no second one. What stands in for it is a set of checks that compare the compiler with something other than itself (another back end, a model, an assembler, a proof checker). One table, with what each can find and what it cannot:

| Check | Where | What it catches | What it cannot |
|---|---|---|---|
| The three back ends agree (interpreter, native with the optimizer on and off, 1 and 8 threads, wasm, AArch64 and RISC-V under qemu, macOS arm64) on generated programs: output, status and the text of a trap | `compiler/tests/diff.rs`, `fuzz_diff.rs`, `fuzz_found.rs` (reduced bugs), `docs/fuzzing.md` | A miscompilation or runtime defect that differs between back ends; an optimizer rule that changes a result; a trap that is worded differently | An error all back ends share (the front end, the model of an operation in `lower`), a construct the generator does not write (`NOT_GENERATED`) |
| EMI variants (dead code added to a program must not change its result) | `docs/fuzzing.md`, `emi_corpus.py` | An optimizer that treats dead or unreached code wrongly | What the variants do not reach |
| `--always-copy` oracle | `docs/fuzzing.md` | A wrong uniqueness or in-place decision (a value changed through another name) | Copies that are all wrong the same way |
| The SIR verifier after every pass | `selfhost/src/verify.sq`, `compiler/tests/verify.rs` | A pass that breaks the structure of the IR: use before definition, a bad branch argument, a type that does not agree, a reference count that does not balance | A pass that writes valid IR with another meaning |
| The register allocation checker (translation validation after CompCert) | `selfhost/src/regcheck.sq`, `--verify-regs`, `compiler/tests/codegen_regs.rs` | A value lost, two live values in one place, a clobbered register: checked from the allocator's answer, sharing no code with it | The instructions chosen, anything after the allocation |
| Every integer rule of the optimizer against a model, over whole small types and edge values; the model against Python | `siq selfcheck-opt`, `compiler/tests/opt_exh.rs`, `compiler/tests/tools/opt_oracle.py` | A wrong fold, identity, range or magic number for some pair of operands | Rules on floats and aggregates beyond the cases listed above |
| Proof certificates re-checked by a small checker; `linarith` against brute force with its imprecision counted and mutants of it (`mutants_of_the_prover_are_noticed`); the lemmas against brute force; 19 planted wrong lemmas | `siq selfcheck-proofs`, `--verify-proofs`, `proofcheck.sq`, `lemma_mutants.py` | A verdict `proved` without a valid derivation; a lemma that is false | That the facts started from are the program's (point 1 of "What a proved claim rests on") |
| Exhaustiveness and reachability of `match` against every value of small types (random matches over `Bool`, `I8`, enums, `Opt`, `Res`, tuples, with ranges, or-patterns and guards) | `compiler/tests/exhaust_oracle.rs`, `SIQ_FUZZ_RUNS`, `SIQ_FUZZ_SEED` | A `match` that misses a value without a finding, a witness that is covered, an arm called unreachable that can fire | Integer types are unbounded to the check: a match whose ranges cover all of `I8` is reported as non-exhaustive (counted, not failed) |
| The encoders against an assembler | `compiler/tests/encoders.rs`, `x86_encoding.rs`, `regs_probe.rs` | A wrong machine-code encoding on x86-64, AArch64 or RISC-V | The choice of instruction |
| The determinism corpus: one program for each row of the probe table, twice, on every back end and thread count | `compiler/tests/determinism.rs` | Nondeterminism: a result that depends on the run, the back end or the number of threads | A difference nothing in the corpus reaches |
| Constant time after the optimizer | `siq selfcheck-ct`, `compiler/tests/ctcheck.rs` | A secret that reaches a branch, an index or a variable-time instruction in the SIR the code generator gets | The machine code below SIR |
| The fakes against what they stand for | `compiler/tests/fake_vs_real.rs` | A simulated file system or network that behaves unlike the real one | |
| The same bytes on every host: the recorded builds of the pinned seed on Windows, Linux and the Mac; the compiler under test twice, in another place, time and environment | `compiler/tests/repro.rs`, `expect/builds.txt` | A build that depends on the host, the directory, the clock or the environment | A deterministic error |
| Stage 2 = stage 3 for four systems | `compiler/tests/bootstrap.rs`, `bootstrap/bootstrap.*` | A compiler that does not reproduce itself | A defect that does |
| The chain from the frozen Rust compiler to every seed | `bootstrap/verify-chain.*`, `bootstrap/chain.sha256` | A seed or bridge that is not the product of its commit's source and the root (section above) | See "What it does not prove" |
| A seed release against the manifests and the source | `bootstrap/verify-seed.*`, `docs/seed-release.md` | A file that is not pinned, not in the chain, not stage 3 of its commit, or not what the compiler writes for its system | |
| Not done: a metamorphic suite of the front end (renamings, weakening, reordering that must not change a diagnostic or a result) | item 9.71 | | |

## The weekly fuzz line

`python compiler/tests/fuzz/metrics.py --siq PATH --work DIR [--seeds 200] [--emi 100] [--backends interp-noopt,native,native-noopt]` runs the program generator for N seeds and N EMI variants on every backend and prints one line, to append here by hand:

```
DATE seeds=N first=F emi=N backends=B findings=K generator_errors=E seconds=S swarm=1
```

`findings` are the mismatches, build failures and violated laws (a `CHECKFAIL` line); `generator_errors` programs the generator got wrong. One known false alarm: an `emi-mismatch` whose only difference is the number in a variable name in the text of a trap (`assertion failed: z39 == 1` against `z38`, seed 17): the dead code of the variant shifts the names.

## ARM64 hardware (2026-12-26, an ARM64 Windows laptop, 8 processors)

**Windows on ARM64** (`windows-arm64`, the tree of `1feb8a0ca`, before the fix below). The compiler cross-built on x86-64 Windows built `selfhost/` twice on the laptop, both times to the cross-built bytes. `cargo test --test windows_arm64` with the run test on the laptop passed (run again with the fixed compiler; nothing else was); the 19 `--sim` goldens were equal on the interpreter and 15 natively (the other 4 need `--sim-race`, whose failure containment `windows-arm64` refuses with `E0526`); 196 native runs of the programs with a golden printed it and 13 more ended in the trap their golden names, three builds are the documented refusal of C callbacks (`E0218`) and one program needs macOS; the four `Atomic` litmus shapes showed no forbidden outcome in 10 million iterations each, and the plain control showed store buffering and message passing.

**Linux on AArch64** (`linux-arm64`, WSL2 on the same laptop, 6 GB: the first AArch64 Linux machine the compiler ran on). The tree of `1feb8a0ca` did not work there at all: the drop of a recursive type widened an address from 48 bits with a sign extension, the heap is above 2^47, and `siq check` of a three-line program faulted (qemu on x86-64 keeps addresses low and never showed it). The fault came with the recursion-free drop of 2026-12-24, after the last qemu run; the published seeds are older and were not run here. Fixed in the code generator and held by `the_drop_queue_widens_addresses_with_zeros` (`compiler/tests/linux_arm64.rs`), which reads the image. With the fix the compiler builds itself to the cross-built bytes; `compiler/tests/sim/hosts.sh` gives 19 of 19 hashes and 16 of 16 corpus outputs; `bootstrap` (after it was changed to take `linux-arm64` as the host's own executable), `linux_arm64`, `deep_drop` (which left AArch64 Linux out until now), `litmus`, `regs_probe`, `codegen_regs`, `corpus`, `determinism`, `diff`, `fuzz_diff`, `fuzz_native`, `native`, `run_native`, `sim`, `sim_native`, the SIMD, task, process, file, socket, number and optimizer-pass suites pass (several of them only with a larger `SIQ_TEST_LIMIT`: the machine is slow). `opt` compares two runs of a window program that answers differently under WSLg; its native comparison passes without `DISPLAY`.

**Open on that machine.** `traps`, `the_corpus_has_the_pinned_rows`: failed in both runs with rows that differ from run to run (`q01_shared_lock_reader` on wasm both times, which prints as recorded when run alone; in the first run also interpreter rows), not diagnosed. `native_test`: `compiler/tests/shape_ar` asserts 60 s of wall time and the interpreter took 72 s; the comparison stops there, so the packages after it were not compared. Not finished within 25 minutes and not repeated: the two `corpus_has_no_findings` tests of `regcheck`, `the_interpreter_sees_no_difference` of `opt`, and one test of `flatlist`. Not run: `opt_exh`. `check_ptr`, `net_close` and `rc_reuse` have no test for this host.
