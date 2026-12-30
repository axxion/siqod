# Performance

This file is a log of measurements, oldest first. Numbers are true of the build and the machine named where they stand; the newest sections are at the end.

## Where it stands (2026-12-28)

- **Run time against Rust**, 34 pairs of small programs with the same work and output, geometric mean of speed relative to `rustc -O` (1.00 = equal): 0.93 on an x86-64 PC, and on an Apple M1 0.68 to 0.79 before the AArch64 work of that day and 0.95 after it. Single programs are still several times slower (see the sections on AArch64 and on the gaps).
- **Memory** (2026-12-18, ten benchmark programs against their Rust twins): lower or close on most, much higher on `regex_redux` at that date.
- **Not there yet:** there is no incremental build (a full check of 143,771 lines took 35 s).

## First measurements (2026-10, against Python)

`bench/perf/run.py` compiles each workload natively and compares it with the same program in Python (best of three; Windows, this machine, 2026-10):

| workload | Siqod | Python | speedup |
|---|---|---|---|
| nested loops, 16 M iterations | 0.042 s | 1.44 s | 35x |
| `fib(32)` | 0.025 s | 0.31 s | 12.6x |
| 5 M small structs allocated and freed | 0.060 s | 1.08 s | 18x |
| 200 000 formatted strings | 0.022 s | 0.18 s | 8.3x |
| word counts over 300 000 words | 0.191 s | 0.24 s | 1.2x |
| sort 300 000 integers | 0.219 s | 0.36 s | 1.6x |

Three changes came out of measuring:

- **Allocator.** Windows called `GetProcessHeap` and `HeapAlloc` per object. It now uses size-class free lists over 1 MiB `VirtualAlloc` chunks, as Linux always did: 3.3 times faster on allocation-heavy loops.
- **Fields updated in place.** `self.items.push(x)` loaded the field (one more reference), so the push saw a shared list and copied it: quadratic, 60 000 pushes took 9.7 s, and `Map.insert` over 5 000 keys 8.3 s. A field load that is followed by a consuming update and a store back (`take_field`/`put_field`) now takes the reference over when the struct is unique and copies only when it is shared: 0.06 s and 0.19 s. The take stands right before the change, so the other arguments see the whole struct, and it leaves its answer in the field: a static object where the reference was taken over. The store goes by that and not by a second look at the count, which the change itself can have altered (`compiler/tests/names.rs`).
- **Interpreter.** It copied a list on every `push` because every value stayed referenced by its slot. Arguments that nothing reads afterwards are now handed over: building a 200 000-element list takes 1.2 s in a debug build instead of minutes.

The interpreter still copies on field updates (it is for checking, not for speed), and an object that dies is not yet reused for the next allocation of its size.

## Scaled workloads

`bench/perf/scaled.py` runs the programs of `bench/perf/scaled/` (0.5-3 s each) as Siqod native code, Rust `-O` (`rustc -O`, where an equivalent `.rs` exists), Node and Python (only where tractable), prints medians of 5 runs (3 for Python) and subtracts the start of an empty program of each system (about 10 ms for Siqod and Rust, 50 ms Node, 70-110 ms Python). Seconds, this machine, 2026-10 (the Rust versions use `black_box` so that loops are not folded away; `set` is still vectorised in part):

| workload | Siqod | Rust -O | Node | Python | Siqod / Rust |
|---|---|---|---|---|---|
| `fib(40)` | 0.703 | 0.208 | 0.837 | - | 3.4x |
| 40000x4000 loop `(i*j)%7` | 0.902 | 0.219 | 0.253 | - | 4.1x |
| sort 3 M integers | 1.747 | 0.176 | 0.823 | 3.97 | 9.9x |
| counts over 3 M words (5 003 distinct) | 1.319 | 0.620 (BTreeMap) | 0.421 | 0.897 | 2.1x |
| 20 M `push` | 0.279 | 0.075 | 0.282 | 1.274 | 3.7x |
| 20 M `set` | 0.203 | 0.014 | 0.020 | 1.201 | 14x |
| 50 M index | 0.125 | 0.038 | 0.058 | 4.668 | 3.3x |

This table is historical: it is the state before the performance work that the sections below record (P.1 onwards), not the speed of the compiler today.

### P.1: `push` and `set` without the result tuple

Interleaved before/after runs of the same executables (best of 9, includes about 10 ms start; the machine was loaded by other processes, so only the ratios mean something):

| workload | before | after | speedup |
|---|---|---|---|
| 20 M `push` | 0.599 | 0.309 | 1.9x |
| 20 M `set` | 0.452 | 0.237 | 1.9x |
| sort 3 M integers | 2.057 | 1.130 | 1.8x |
| counts over 3 M words | 1.305 | 1.233 | 1.06x |
| index, loop, `fib(40)` | unchanged | | |

The gain is about half of what the analysis predicted (3-4x for push/set, 2.5x for sort): the tuple is gone, but each call still goes through a runtime helper with its own frame, stores and checks, and the sort still copies back through `set` on every pass.

### P.3: standard-library rewrites

Interleaved before/after runs (best of 9, loaded machine, on top of P.1): sort of 3 M integers 1.029 s to 0.614 s (1.68x), counts over 3 M words 1.332 s to 0.708 s (1.88x). Since P.0 the sort is about 2.9x faster (2.06 s to 0.61 s under similar load) and counts about 2x; the analysis expected 2.5x for the sort from P.1 alone. Still 7x behind Rust `-O` on the sort (per-element bounds and overflow checks, no inlining) and 1.1x on counts, where hashing and allocation of the words dominate.

### P.6: inlining and scalar replacement

Interleaved runs of the same sources compiled with the P.5 passes only (A) and with all passes (B); median of 11, minimum in brackets, the start of an empty program (8 ms) subtracted; the machine was shared with other builds, so differences of a few percent are noise (identical hot loops, only the code around them moved, differ by up to that much):

| workload | A | B | speedup |
|---|---|---|---|
| 200 M iterations of `p = step(p)`, a struct per iteration (`scaled/alloc.sq`) | 1.529 s (1.522) | 0.564 s (0.562) | 2.71x |
| 10 M `m.get(k).unwrap_or(0)` over 5 000 keys (`scaled/mapget.sq`) | 0.573 s (0.568) | 0.548 s (0.543) | 1.05x |
| fib(40) | 0.409 s (0.407) | 0.409 s (0.406) | 1.00x |
| 160 M iterations of `(i*j)%7` | 0.142 s (0.141) | 0.141 s (0.140) | 1.01x |
| sort 3 M | 0.368 s (0.362) | 0.361 s (0.356) | 1.02x |
| counts 3 M words | 0.476 s | 0.488 s | 0.98x |
| push, set, index | | | +-5% (noise) |

`alloc` is the one that moves: the loop-carried struct becomes two integer parameters, the allocation, the field loads and the reference counting vanish (the loop is now 0.57 s against Rust `-O` 0.52 s for the same 200 M iterations). `mapget` gains little because the binary search in `Map.find` (a loop, not inlined) is the cost; `counts` builds the map in the library `counts`, which the pass leaves alone. fib is recursive and `loops` has no calls, so there is nothing to do.

Compiler: compiling the 31 000 lines of `selfhost/` takes 1.0 s with the Rust compiler (0.8 s with the P.5 passes, 0.7 s without), the binary grows from 3.4 MB to 4.1 MB, and the Siqod compiler built this way compiles itself in 5.6 s (6.1 s with the P.5 build), 6.7 s with all passes switched on in the run itself. Two traps on the way, both from reference counting: inlining a call that sits between `x = field s.i` and `set_field s.i = y` (the in-place update pattern) made the Siqod compiler 60 times slower, and unlimited growth of big straight-line functions (`emit_windows` 2 400 to 5 900 instructions) made it 15 times slower to compile; `update_hulls` and the size limits in `opt.rs` are the cure.

### P.6e: fields of the elements of a `List[Struct]` read and updated in place

The program that decides whether Siqod is a numeric simulation language is the classic n-body one: five bodies in a `List[Body]` (a struct of seven `Float`s), `b[i].vx -= dx * b[j].m * mag` in a double loop, 5 M steps. An independent benchmark found it 12-26x slower than Rust, C and Go (Siqod 4.9 s, Rust 0.19 s on Linux) while plain numeric loops are within 1.2x. The same shape is particles, bodies, chip-simulator state, ECS-like columns and matrices of structs.

**Audit (before any change).** Five shapes, native, Windows x86-64, CPU time of the best of 7 runs, nanoseconds per iteration of the inner loop: `ps[i].x += ps[i].vx * dt` and the same for `y` (two updates; `s1`, 20 M iterations) 20 ns; the pair loop `b[i].vx -= dx * b[j].m * dt; b[j].vx += dx * b[i].m * dt` over three-field bodies (`s2`, 9.9 M iterations) 22 ns; three updates of a struct of three floats in a list of 1 M (`s3`, 20 M) 30 ns; a `List[(Float, Float)]` rebuilt with `ps[i] = (p.0 + k * p.1, p.1)` (`s4`, 20 M) 8 ns; `cs[i].n += i` on a struct with an `Int` and a `Float` (`s5`, 20 M) 9.4 ns; n-body 5 M steps 6.2 s (125 ns per pair update). `siq sir` and the machine code of a Linux `-g` build (objdump in WSL) say where it goes:

- (a) **A read is an `index`, a `field` and a `drop`.** `index` takes the pointer from the list slot and a reference to the element (`cmp [rc], 0; jl; add [rc], 1`), the field is one load, the `drop` is `cmp [rc], 1; jle; sub [rc], 1`: no struct is copied, but 7 instructions of reference counting and a second bounds check surround every load. The n-body pair update has about 30 such list operations.
- (b) **An update is `index`, `set_field`, `List.set`, `drop`, and it allocates.** The element has two owners while `set_field` runs (the list slot and the local), so `set_field` takes its copy branch: 64 bytes allocated, 7 words copied, the old element loses a reference; `List.set` then calls the runtime helper (the list is unique, the old element is released by its drop function, which frees it). Six updates per pair update are six allocations and six frees.
- (c) The reference counting, allocation and helper calls of (a) and (b) are most of the machine code of `advance` (it is less than half as long now).
- (d) **Bounds checks**: one for each `index` and each `List.set` (two per update). The loop pass proved none of them: its prover wants `xs[i]` with `xs` the very value `xs.len()` was taken of, and here the list is a loop-carried value that every store replaces by a new SSA value; the start of `for j in i+1..n` is not a constant.
- (e) **`math.sqrt` is not a call**: `codegen.sq` emits `sqrtsd` for the intrinsic (and the arm64 and riscv64 forms of the same instruction through the assembler), the `x >= 0` precondition is not in the loop. Nothing to do. `abs`, `floor`, `ceil`, `min` and `max` are library functions written with comparisons (`if self < 0.0 { -self } else { self }`): lowering them to `andpd`, `roundsd` or `minsd` would change bits (`abs(-0.0)` is `-0.0` here, `ceil(-0.5)` is `0.0`, and the instructions disagree with each other on NaN and signed zero between x86-64, arm64 and riscv64), so they stay as they are (P.6f).
- (f) **No register for a float that lives across a call, and a `drop`, a `set_field` and a `List.set` count as calls** (`inst_is_call`): every `dx`, `dy`, `dz`, `mag` of the n-body loop sat in a frame slot, and every operation read it from there.

**What changed** (`opt.sq` pass `elemfld` and `elem_cse`, run with the `sroa` pass bit and not for `--target wasm`; `codegen.sq`, `rc.sq`, `interp.sq`, `noalloc.sq`; no new syntax and no change of the library or the language):

1. `s = xs[i]` whose uses are all reads of scalar fields (`Int`, `Float`, `Bool`, `Char`) becomes one `List.fld.K(xs, i)` per field, at the place of the `index` (so the trap stays where it was): the bounds check, one load of the element pointer, one load of the field. No reference is taken. `xs[i].f = y` (the adjacent `index`, `set_field`, `List.set` of the assignment, for a scalar field of any struct, 9.798) becomes `xs2 = List.setfld.K(xs, i, y)`: when the list has one owner and the element has one owner the field is stored where it is; otherwise (the list is shared, the element is in two slots or kept in a local, a thread shares it) an out-of-line path builds the copy of the element with the field replaced (a reference taken for each field that is not a scalar) and puts it in with the helper of `List.set`, exactly the copies the old sequence made. `rc.sq` knows `List.setfld` takes its list over; the interpreter does the same on its values; `!noalloc` counts it as an allocation site.
2. `elem_cse`, within a block: a read of the field of the element that an earlier read or store of the same element and field already gave is that value (a store of other fields in between does not matter, the reads follow the chain of `setfld` steps back; a store of the same field at the same index value forwards the stored value; at another index value it stops the search, because the two indexes may be equal), and an index that an earlier access of the same list has checked needs no check (`List.fldu`, `List.setfldu`). This is all done on SSA values, so a list value that is still live (a copy) or an index that is the same value is exact, and `xs[i]` against `xs[j]` with `i == j` at run time is handled by never assuming they differ.
3. A store whose list came out of an earlier store to the same element of the same list, with nothing between that could have shared them (only arithmetic, field reads, `sqrt`, other stores) and no later use of the older list value (so no reference is taken), is `List.setfldr.K`: the element pointer and the store, no check at all.
4. The loop pass proves `i < len(xs)` for the induction variable, as before, now when the list in the body is a later value of the same list (the length of a `setfld` result, and of a block parameter whose arguments all have the length of one list, is that list's: `len_root`) and when the counter starts at an expression that is never negative (`nonneg`: constants, lengths, sums, counters that only grow by constants, so `for j in i+1..n`). Its `index` and the new field operations then lose their check.

**Results** (Windows x86-64, shared machine, CPU time of the best of several runs, same sources, the previous compiler against this one):

| workload | before | after | per inner iteration |
|---|---|---|---|
| `s1` two field updates, 20 M iterations | 406 ms | 31 ms | 20 ns to 1.5 ns |
| `s2` pair updates of 3-field bodies, 9.9 M | 219 ms | 31 ms | 22 ns to 3.1 ns |
| `s3` three updates of a 3-float struct in a list of 1 M, 20 M | 609 ms | 125 ms | 30 ns to 6 ns |
| `s4` a `List[(Float, Float)]` rebuilt by `ps[i] = (...)`, 20 M | 156 ms | 156 ms | 8 ns, unchanged (P.6g) |
| `s5` `cs[i].n += i` (Int field), 20 M | 188 ms | 16 ms | 9.4 ns to 0.8 ns |
| n-body, 5 M steps | 6.17 s | 0.69 s | 125 ns to 14 ns per pair update |

N-body one step at a time (500 k steps, CPU ms; Rust `-O` 31): baseline 516, loads and in-place stores 109, with `elem_cse` 78, with the unique stores and the bounds proof 78 (the resolution of the clock is 16 ms). At 5 M steps: with `elem_cse` 922, with `setfldr` 719, with the bounds proof 688 (wall clock on a quiet machine 726 ms against Rust 242: **3.0x**; it was 6.2 s against 0.2 s here, 30x; on Linux 6.0-10 s before and 0.75 s after against Rust 0.22 s, 3.5x; on macOS arm64 5.5 s before and 0.70 s after against Rust 0.23 s, 3.0x; the benchmark that found it measured 26x on Linux). The interpreter (`siq run`, `siq test`) has shortcuts for the two operations like the ones of `index` and `List.set`: 200 000 iterations of two updates take 141 ms of CPU with the previous compiler and with this one (the generic path of a builtin was 3-4x slower, found by timing it). The output is bit-identical (`Float.bits` of both energies, 5 M steps: `-4628112441805714397`, `-4628112154650784330`, equal to the previous compiler's): no reassociation, no fused multiply-add, the same operations in the same order. The cost that is left is in the machine code of the loop, 100 instructions per pair update against about 35 in Rust: `mov rdx, [list + i*8 + 24]` before each of the 19 accesses (the element pointer is not kept), the first store of each of the two bodies still checks the reference counts, and every float that is live across those two stores (`dx`, `dy`, `dz`, `mag`, `dt`) is in a frame slot (the store has an out-of-line path that calls, so the allocator treats it as a call): P.6f.

Everything else: the 37 `bench/perf` and `bench/perf/scaled` programs are the same executables, byte for byte, with both compilers except `deep_places`, `gfx`, `heap`, `sdf`, `slotmap` and `zstd`, which have a `List[Struct]` somewhere: their best times differ by -2% to +1.3% (`sdf` 10.9 s against 10.7 s of CPU time, medians of 5; `gfx` 1.49 against 1.51 s; the machine was shared). Compiling the 107 000 lines of `selfhost/` takes the same CPU time (median of 3: 44.9 s with the previous compiler, 42.0 s with this one, on a shared machine), the compiler binary grew by 89 KB (20.45 to 20.54 MB: the new passes and code), the same sources compiled by this compiler are 41 KB smaller than compiled by the previous one (20.58 to 20.54 MB), and stage 2 of the bootstrap equals stage 3 with the pinned seed.

**What was not done, and why.** `math.sqrt` was already one instruction (e). `abs`, `min`, `max`, `floor`, `ceil` to machine instructions would change results (above). Scalar replacement of a whole struct value loaded from a list (step 4 of the plan) is covered for the shape that matters (the same field of the same element is read once per block); keeping the fields of `b[i]` in registers across the inner loop needs an alias proof that `b[j]` is another element (`j > i` from the loop start) and a write-back when the loop ends: P.6g. Elements with `Str`, `List` or struct fields and tuple elements (`s4`) still take the old path; the copy of the element needs a reference per heap field.

### P.5: SIR optimizer (constant folding, trivial block parameters, branches, CFG, dead code)

Interleaved runs of the same sources compiled with `--no-opt` (A) and with the optimizer (B); median of 7, the start of an empty program (10 ms) subtracted, quiet machine, 2026-10:

| workload | A | B | speedup |
|---|---|---|---|
| fib(40) | 0.407 s | 0.407 s | 1.00x |
| 160 M iterations of `(i*j)%7` | 0.175 s | 0.140 s | 1.25x |
| sort 3 M | 0.438 s | 0.372 s | 1.18x |
| counts 3 M words | 0.492 s | 0.473 s | 1.04x |
| push 20 M | 0.093 s | 0.096 s | 0.97x |
| set 20 M | 0.026 s | 0.022 s | 1.20x |
| index 50 M | 0.044 s | 0.044 s | 0.99x |

The prediction (10-20%) held only for loops and sort. The lowering already produces tidy code for the hot loops, and what the passes remove (a jump to the next block, a constant, an empty block) the backend was already handling (immediates, fall-through branches), so the gain is where a loop-carried value never changed (`n`, `step`: fewer block parameters, fewer moves). The compiler's own binary shrinks from 3.87 MB to 3.32 MB (-14%); the optimizer costs about 0.1 s of the 0.7 s the Rust compiler needs for the 31 000 lines of `selfhost/`, and compiling the Siqod compiler with itself still takes about 5.6 s.

### P.2, P.4 and division by constants: backend peepholes

Interleaved runs of the same sources built by the compiler before P.2 (A) and after P.2, P.4 and the constant division (B); median of 7 runs, the start of an empty program subtracted, quiet machine:

| workload | before | after | speedup |
|---|---|---|---|
| fib(40) | 0.697 s | 0.411 s | 1.70x |
| 160 M iterations of `(i*j)%7` | 0.315 s | 0.175 s | 1.80x |
| sort 3 M | 0.597 s | 0.440 s | 1.35x |
| push 20 M | 0.126 s | 0.095 s | 1.33x |
| set 20 M | 0.096 s | 0.026 s | 3.65x |
| index 50 M | 0.098 s | 0.044 s | 2.24x |
| counts 3 M words | 1.188 s | 1.019 s | 1.17x |

Step by step (each against the one before): P.2 alone gave fib 1.86x, loops 1.46x, sort 1.17x, set and index about 1.27x, push and counts 1.0-1.1x (fib and the loops were predicted at 1.5-1.8x and about 2x: fib met it, the loop did not because `idiv` stayed). P.4 added set 2.5x, push 1.41x, sort 1.21x, counts 1.18x; division of signed (and narrow unsigned) values by a constant from 2 to 2^31-1 by multiplication added loops 1.33x and index 1.69x. Not done: loop rotation (the back edge costs the same number of taken branches), reusing an operand's register for the result and block-parameter coalescing (the allocator still gives every result a fresh register, so loops keep a `mov` per carried value; P.12), inline `insert`/`remove`, inline `set` for lists of heap values. fib is still about 1.9x and the loop about 1.2x behind Rust `-O` (measured in the same run: fib 0.215 s, loops 0.153 s).

### P.9: radix sort for `List[Int]`

Interleaved runs of the same program (`scaled/sort.sq`: 3 M pseudo-random integers below 2^31 built with `push`, sorted, two reads) compiled by the compiler before (A) and after (B); median of 9, minimum in brackets, the start of an empty program (10 ms) subtracted; Rust `-O` builds of `scaled/sort.rs` (`sort`, stable) and the same with `sort_unstable` for reference:

| | total | without start |
|---|---|---|
| Siqod A (merge sort) | 0.369 s (0.366) | 0.359 s |
| Siqod B (radix sort) | 0.099 s (0.095) | 0.089 s |
| Rust -O `sort` | 0.099 s (0.096) | 0.089 s |
| Rust -O `sort_unstable` | 0.068 s (0.065) | 0.058 s |

4.0x faster, level with Rust's stable sort and 1.5x behind its unstable one. The 3 passes over 24 MB (11-bit digits, 2048 counters that fit the L1 cache) are about 30 ms; the rest is building the list and the copy that `sorted` makes.

### P.12 and P.7: register hints, frameless functions, loop pass

Interleaved runs of the same sources compiled by the compiler before these two (A, commit 91ab266, the build before this work) and after (B); median of 21 (41 for `fib`), minimum in brackets, the start of an empty program (10-20 ms) subtracted; the machine was shared with builds, so differences of a few percent are noise:

| workload | A | B | speedup |
|---|---|---|---|
| `fib(40)` (`scaled/fib.sq`) | 0.424 s (0.409) | 0.385 s (0.372) | 1.10x |
| 160 M iterations of `(i*j)%7` | 0.151 s (0.136) | 0.146 s (0.137) | 1.03x |
| 100 000 sums of a 1 000-element list with `for i in 0..xs.len()` (`scaled/scan.sq`, new) | 0.065 s (0.062) | 0.041 s (0.040) | 1.6x |
| 10 M `m.get(k).unwrap_or(0)` | 0.569 s (0.556) | 0.463 s (0.452) | 1.23x |
| 200 M `p = step(p)`, 20 M `push`, 20 M `set`, 50 M index, counts over 3 M words | | | +-5% (noise) |

Against Rust `-O` (`scaled.py`, median of 9): `fib(40)` 0.389 s against 0.209 s (1.9x; it was 1.9x too at the start of this work, 0.41 against 0.22), the 160 M loop 0.132 against 0.101 (1.3x), 50 M index 0.035 against 0.031, `alloc` 0.566 against 0.521, `mapget` 0.462 against 0.311. `scan` is 0.04 s against about 0.003 s: Rust vectorises the sum, which Siqod does not (P.12b).

What moved and what did not:

- **`fib` is down by only 10% although the recursive path shrank from 31 to 24 instructions and the leaf path from 15 to 12.** The cost is the call, the return and the pushes and pops of two callee-saved registers on every call, including the leaf calls that need none of it; the work in between is small. Getting the rest means shrink-wrapping and not saving registers on the leaf path (P.12b), not fewer moves. **Corrected on 2026-12-10:** the cost named here was removed later (2.7b2 below: a leaf call is `cmp`, `b.ge`, `mov`, `ret`, `fibcalls` 1.27x -> 1.10x of Rust on the M1), and what is left of the gap is not the call sequence: `rustc -O --emit=asm` of `fibcalls.rs` has one `call` in `fib`, because LLVM turns the call `fib(n-2)` into a loop with the sum in an accumulator (`leaq -2(%rdi), %rcx; addq %rax, %rsi; cmpq $3, %rdi; ja`), which halves the calls and keeps the add free of an overflow test that Rust does not have in `-O`. Measured on x86-64 Windows (2026-12-10, best of 15, the start included): 0.428 s against Rust 0.365 s, 1.17x. The follow-up is item P.12c (self tail call to a loop for the last call of a function, with the overflow trap of the sum kept, and dead-argument elimination).
- **The loop benchmark is unchanged although its inner loop lost four moves.** Its time is the multiplication, the magic-number division and the dependency chain through the sum; and, to the point, the first version was 30% slower for another reason: the loop's branches had moved to different places relative to 32-byte lines (probably the decoder or branch-predictor effects of a branch near a 32-byte boundary; not investigated further). Padding the loop header to 16 bytes made it level again; 32 bytes gave the same. Code position alone can change a tight loop by that much, so differences below 5% between builds of this compiler mean nothing.
- **Loop rotation (P.2b) was tried** (the loop test moved behind the body, a jump into it from the entry): 0.146 s to 0.143 s on the loop benchmark, nothing elsewhere. Not adopted.
- **Overflow checks of counters**: the machine code of `add rsi, 1; jo trap` is one never-taken branch. With the check removed for every `x + 1` (not kept in the compiler, only to measure) the loop, `scan` and `index` benchmarks ran the same to the millisecond. P.7b stays open for the other reasons it was on the list (it would make other analyses possible), not for speed.
- **`scan` and `mapget` gain from the loop pass.** `for i in 0..xs.len() { t += xs[i] }` is the add and the load: the bounds check is gone and the list header is not touched. `Map.find` is a binary search in a loop; its loads of the field and the length move out of the loop.

Compiler: the Rust compiler still builds the 31 000 lines of `selfhost/` in 1.2 s; the Siqod compiler built by it compiles them in about 7 s on a loaded machine (6-7 s before), so the new pass costs nothing noticeable.

### P.8: hash tables for `Map` and `Set`

Interleaved runs of the same programs compiled by the compiler before (A: sorted arrays, 8 size classes in the allocator) and after (B); median of 9, the start of an empty program (10 ms) included; Rust `-O` with `std::collections::HashMap` (SipHash) for reference (the older `counts.rs`/`mapget.rs` use `BTreeMap`, kept):

| workload | A | B | Rust HashMap |
|---|---|---|---|
| counts over 3 M words (5 003 distinct, `scaled/counts.sq`) | 0.538 s | 0.270 s | 0.447 s (`counts_hash.rs`) |
| 10 M `Map.get` over 5 000 keys (`scaled/mapget.sq`) | 0.479 s | 0.124 s | 0.087 s (`mapget_hash.rs`) |
| 1 M random inserts, 1 M lookups (`scaled/mapbuild.sq`) | minutes (quadratic) | 0.221 s | 0.161 s |
| 1 M ascending inserts, 1 M lookups | 0.126 s | 0.208 s | |
| 300 000 maps of 5 text keys | 0.091 s | 0.095 s | |
| 30 000 maps of 60 random keys | 0.131 s | 0.158 s | |
| 50 000 text keys, 1 M lookups | 0.305 s | 0.058 s | |
| 300 keys, 10 M lookups | 0.181 s | 0.074 s | |
| the Siqod compiler compiles itself (`selfhost/`) | 7.97 s | 4.96 s | |

The first two beat or approach Rust: counts is 1.65x faster than `HashMap` (the words are short and SipHash is slow on them), `Map.get` was 1.4x slower when this was measured (the loop is 10 M lookups on 5 000 integer keys that fit the cache: the cost was the bounds and overflow checks of the probe, the reference counts of the three lists it touches and the hash, about 9 ns against 7; the later stages of 2.7b1 below brought it to 1.1-1.3x, and the number depends on the machine and on the Rust version: x86-64 Windows with Rust 1.100 gives 0.098 s against 0.080 s, 1.2x, on 2026-12-10, where an independent measurement on another x86-64 Windows machine gave 0.85x). Building a big map by ascending keys is the case that lost: the sorted array appended in O(1) and the table pays a hash, a probe and the rehash at every doubling (about 100 ns per insert at a million entries, most of it cache misses); a map stays a sorted array while it has fewer than 256 entries, which keeps the many small maps of the compiler as fast as before (60 random keys: 1.2x). Two things found with a sampling profiler (a Python script that suspends the process, reads `rip` and maps it to the labels of the compiler): in a medium-map benchmark 67% of the time was `rt.free` and `rt.alloc`, the allocator mapping and unmapping every block over 2 KiB, which hurts any program with lists over 256 elements; the size classes now go up to 64 KiB. The compiler benefits most from that (8.0 s to 5.0 s for the self-compile, of which the maps are a small part). And the inliner's growth budget was used up by straight-line calls before it reached the call in the hot loop of a small `main`, so the lookup was a call with a heap-allocated `Opt` per iteration; calls in loops go first now.


**Colliding keys (9.287).** The hash of text is a plain multiply-add and the same on every run, so keys that collide on purpose made inserts into one run of the table cost n^2/2 probes: 16,384 such `Map[Str, Int]` keys, put and get, took 1 078 ms against 2 ms for ordinary keys (32,768: 3 882 ms against 5 ms; 4x per doubling). The table now counts the distance of a new entry from its home slot (one subtraction and one compare per insert of a new key) and, past 128 slots, which no honest hash reaches (about one insert in 10^11 at this load), turns into an AA tree on the order of the keys (the table list keeps the links, an odd length marks it): 16,384 colliding keys now take 7 to 15 ms and 32,768 take 18 to 32 ms (about 3.5x the ordinary keys, 2.3x per doubling), the same for `Set`, for integer keys and for keys with an `Eq` of their own (hash 0). A keyed hash was not chosen: it needs a per-process key, and the only source the library has (`net.sys_random`) links the network runtime into every program that uses a `Map` (23 040 to 35 328 bytes for a program that puts one key), the order of a map does not depend on the hash, and the tree needs no secret, behaves the same on the interpreter, under `--sim` and on every target, and also covers keys whose hash the program chose. Cost on the ordinary path (windows x86-64, minimum and median of 21 interleaved runs, a noisy machine: the same unchanged sorted-map code moved by 4 percent): `mapget` 1.03, `mapbuild` 0.99 (median 1.04), `counts` 0.94 (median 1.06), `counts_hash` 1.01, `set` 0.98, `grid_set` 1.01, `wordcount_iter` 0.98, `json_parse` 0.95, `json_typed` 1.02, beat-rust `lookup` `tick_map` 0.99 and `hdr_map` 1.04. Not covered: an attacker who stays just under the limit costs up to 128 probes per operation (a few times the cost of a lookup), not n.
### P.11: constant calls at compile time, caches for pure recursive functions

Interleaved runs of the same programs compiled before (A) and after (B); median of 5, the start of an empty program (10 ms) included:

| workload | A | B |
|---|---|---|
| `fib(40)` (`scaled/fib.sq`; the program is a constant now, with the argument unknown at compile time it is the cache: 0.012 s) | 0.402 s | 0.010 s |
| `fib(40, "x")` with a text parameter that keeps the cache away (`scaled/fibcalls.sq`) | 0.402 s | 0.402 s |
| longest Collatz chain below 300 000, `collatz(n, steps)` with two parameters | 0.146 s | 0.063 s |
| 16 M calls of a two-parameter function that never repeats its arguments (the worst case) | 0.044 s | 0.063 s |

The Rust column of `scaled/fib.rs` is 0.21 s, so the plain `fib` row no longer says anything about the cost of a call: `fibcalls` does. The cache costs a hash (about 15 instructions), a call counter, three or four loads and, on a miss, a miss counter and four stores per call: a function whose arguments never repeat was 4x slower (0.062 s to 0.25 s for the 16 M calls above). So the table counts calls and misses and switches itself off when the hit rate stays below an eighth (after about 32 768 calls): what is left is the test of the flag at every call, 1.4x in this worst case. The Collatz function above, whose `(n, steps)` pairs repeat only occasionally, is faster anyway because the chains of neighbouring starting numbers merge. The pass leaves alone everything it cannot show to be pure, so a function that prints, reads a file, takes a list or text, or whose result is not an `Int` runs as before.

### 2.7b: AArch64 on an M1 (macOS 27)

`bench/perf/scaled.py` on the M1 (medians of 7, the start of an empty program subtracted), the macOS executables against Rust `-O`. Before: the translator as 2.7 left it; after: the pending stack pointer with paired pushes and pops, three-operand forms, multiplications without unused flags, division by constants with `smulh`/`msub`, `cset`, one load per reference count tested and decremented, loop tests repeated at the back edge, and lists that grow with `mremap` (item 2.7b).

| workload | Siqod before | Siqod after | Rust -O | before / Rust | after / Rust |
|---|---|---|---|---|---|
| alloc | 0.924 | 0.704 | 1.076 | 0.9x | 0.7x |
| counts | 0.218 | 0.209 | 0.427 | 0.5x | 0.5x |
| counts_hash | 0.210 | 0.206 | 0.208 | 1.0x | 1.0x |
| fibcalls | 0.864 | 0.397 | 0.312 | 2.8x | 1.3x |
| index | 0.068 | 0.047 | 0.100 | 0.7x | 0.5x |
| loops | 0.254 | 0.161 | 0.098 | 2.7x | 1.6x |
| mapbuild | 0.127 | 0.140 | 0.054 | 2.6x | 2.6x |
| mapget | 0.145 | 0.131 | 0.412 | 0.4x | 0.3x |
| mapget_hash | 0.143 | 0.131 | 0.096 | 1.5x | 1.4x |
| push | 0.094 | 0.051 | 0.033 | 3.1x | 1.6x |
| scan | 0.058 | 0.058 | 0.006 | 4.9x | ~10x |
| set | 0.025 | 0.017 | 0.007 | 1.9x | 2.5x |
| sort | 0.058 | 0.051 | 0.065 | 0.9x | 0.8x |

`fib` is cached by `memo` and not listed. `set` and `scan` run for a few milliseconds of Rust time, so their ratios move by a factor of two between runs; Rust vectorises `scan` (P.12b). Instruction and cycle counts (`/usr/bin/time -l`) show where the time went: `fibcalls` took 2 700 M cycles for 7 298 M instructions (a serial chain of x28 updates, about eight per call) and takes 1 280 M for 6 635 M; `push` touched 433 MB of pages (26 440 reclaims, the copies of every doubling) and touches 167 MB, as Rust does; `loops` went from 31 to 21 instructions per iteration (Rust 8). What remains is in the code generator rather than in the translation: `mapbuild` keeps values in frame slots because only the five x86-64 callee-saved registers exist for it, `push` and `set` keep a list's length in memory, and a loop's test sits at its top.
### 2.7b (second part): registers, constants, bounded arithmetic and one-instruction calls on the M1

`bench/perf/scaled` on the M1, the macOS executables of the compiler before the second part ("old") and after it ("new", which also has the R.4c-R.4i commits of the same day) alternated with Rust `-O` in one run, medians of 7 with the start of an empty program subtracted. The machine was shared (load average above 20), so the times move by 10-20%; the instructions retired (`/usr/bin/time -l`, the least of the runs, millions) do not.

| workload | old | new | Rust -O | old / Rust | new / Rust | instructions old | new | Rust |
|---|---|---|---|---|---|---|---|---|
| alloc | 0.712 | 0.709 | 1.091 | 0.65x | 0.65x | 4 812 | 2 612 | 2 415 |
| counts | 0.195 | 0.190 | 0.434 | 0.45x | 0.44x | 3 054 | 2 933 | 5 505 |
| counts_hash | 0.195 | 0.189 | 0.212 | 0.92x | 0.89x | 3 053 | 2 933 | 3 865 |
| fibcalls | 0.403 | 0.394 | 0.312 | 1.29x | 1.26x | 6 635 | 5 641 | 3 058 |
| index | 0.049 | 0.037 | 0.101 | 0.48x | 0.37x | 1 211 | 711 | 914 |
| loops | 0.183 | 0.133 | 0.109 | 1.67x | 1.22x | 3 372 | 1 612 | 1 294 |
| mapbuild | 0.177 | 0.136 | 0.068 | 2.58x | 1.99x | 1 045 | 964 | 389 |
| mapget | 0.144 | 0.125 | 0.425 | 0.34x | 0.29x | 1 539 | 1 368 | 2 323 |
| mapget_hash | 0.154 | 0.137 | 0.107 | 1.44x | 1.28x | 1 539 | 1 368 | 808 |
| push | 0.054 | 0.034 | 0.037 | 1.48x | 0.93x | 489 | 369 | 261 |
| scan | 0.065 | 0.032 | 0.005 | 13x | 6.6x | 814 | 714 | 117 |
| set | 0.021 | 0.013 | 0.010 | 2.2x | 1.4x | 551 | 311 | 274 |
| sort | 0.062 | 0.052 | 0.078 | 0.79x | 0.66x | 1 004 | 894 | 667 |

Per iteration, `loops` went from 21 instructions to 10 (Rust 8): no `mov`/`movk` of the magic number and of 7, no overflow test of `j + 1`, and no `smulh` beside the `mul` of the bounded `i * j`; `set` from 27 to 16 (the `% 1000` constants in registers, no test of `i + 1`, no moves of the list at the back edge); `push` from 24 to 18; a call of `fibcalls` is a `bl`, the return address stored by the first `stp` of the callee. More registers alone changed nothing measurable (`mapbuild` 0.142 s -> 0.138 s): its loops were not spilling where it counts. What is left in `mapbuild` is in the code it is given rather than in the translation: a `put` takes about 790 instructions and a `get` about 160 (Rust about 200 per operation with SipHash), spent on reference counts of every field read of `self`, the copy-out tuple a `mut self` method allocates per call, bounds and uniqueness checks per table access, and three lists per entry (2.7b1).
### 2.7b1: building maps

`bench/perf/scaled` with the compiler before each stage and after it alternated in one run (medians of 7 or 9, the start of an empty program subtracted), against Rust `-O`; instructions retired on the M1 (`/usr/bin/time -l`, millions). Windows and Linux (WSL 2) are x86-64 on the same machine.

**Stage 1, borrowed loads.** A field, tuple part or payload read while its aggregate holds it no longer takes a reference of its own (`rc::borrowed_loads`): no `dup` at the load and no `drop` after its last use, five instructions each on x86-64, about four on AArch64.

| workload | M1 before | after | instructions | Windows before | after | Linux before | after |
|---|---|---|---|---|---|---|---|
| mapbuild | 0.114 (1.96x) | 0.106 (1.81x) | 986 M -> 860 M | 0.161 (1.26x) | 0.146 (1.14x) | 0.188 (1.41x) | 0.171 (1.29x) |
| mapget | 0.120 | 0.110 | 1 367 M -> 1 021 M | 0.103 | 0.095 | 0.107 | 0.096 |
| mapget_hash | 0.120 (1.19x) | 0.109 (1.08x) | 1 367 M -> 1 021 M | 0.103 (1.43x) | 0.096 (1.33x) | 0.105 (1.56x) | 0.092 (1.37x) |
| counts | 0.206 | 0.195 | 2 972 M -> 2 792 M | 0.216 | 0.211 | 0.271 | 0.254 |

The other workloads are unchanged (their hot loops read no fields). Rust `-O` in the same runs: mapbuild 0.058 s on the M1 (393 M instructions), 0.128 s on Windows, 0.133 s on Linux.

**Stage 2, pairs in registers.** A function whose every `return` builds a two-part tuple (the copy-out of a `mut self` method, or any pair of integer-class values), called only directly and taken apart by its callers, returns the parts in rax and rdx (x8 and x2) instead of a tuple on the heap: per `m.put(k, v)` no allocation, no stores into the tuple, no `dup` of the map taken out of it and no release of the tuple. The M1 was shared with other builds (load average about 20), so its times move by 10%; its instruction counts do not.

| workload | M1 before | after | instructions | Windows before | after | Linux before | after |
|---|---|---|---|---|---|---|---|
| mapbuild | 0.246 (1.74x) | 0.225 (1.59x) | 853 M -> 754 M | 0.146 (1.14x) | 0.130 (1.02x) | 0.174 (1.27x) | 0.160 (1.18x) |
| counts | 0.550 | 0.489 | 2 795 M -> 2 477 M | 0.211 | 0.195 | 0.256 | 0.257 |
| counts_hash | 0.658 | 0.581 | 2 784 M -> 2 466 M | 0.404 | 0.365 | 0.292 | 0.257 |

The others are unchanged within the noise. The Siqod compiler itself returns most of its `mut self` results this way.

**Stage 3, checks and the table.** Three changes. The table of a `Map` is made zeroed in one go (`List.zeros`: an allocation and a store per word, against a `push` of about 20 instructions per word; at a million entries the tables made on the way hold 8 M words, which was a fifth of all instructions of `mapbuild`). A `take_field`, `put_field` or `set_field` of a struct made earlier in the block by a literal or a field update needs no uniqueness test (`unique_updates`: such a struct has one reference), which leaves the four field updates of an insertion one test. And `Int` arithmetic whose operands have known ranges needs no overflow test (`bounded_arith`): constants, lengths, `x & m` for `m` from zero up, `x >> k`, `x % c`, and sums, differences and products of those, which covers the hash of an integer key and the table arithmetic. M1 on a quiet machine (load below 3), medians of 11:

| workload | M1 stage 2 | stage 3 | instructions | Windows stage 2 | stage 3 | Linux stage 2 | stage 3 |
|---|---|---|---|---|---|---|---|
| mapbuild | 0.100 (1.62x) | 0.089 (1.45x) | 766 M -> 543 M | 0.113 (0.96x) | 0.103 (0.87x) | 0.339 (1.24x) | 0.318 (1.17x) |
| mapget_hash | 0.113 (1.13x) | 0.114 (1.14x) | 1 021 M -> 939 M | 0.095 (1.30x) | 0.093 (1.27x) | 0.110 (1.39x) | 0.104 (1.32x) |
| counts | 0.183 | 0.184 | 2 474 M -> 2 455 M | 0.192 | 0.194 | 0.426 | 0.399 |

Windows and Linux shared the machine with other test runs this time (the Linux times are about twice those of the earlier stages; only the ratios in one run mean something). From the start of 2.7b1 to here, `mapbuild` against Rust `-O`: M1 1.95x -> 1.45x (983 M -> 543 M instructions; Rust 395 M), Windows 1.32x -> 0.87x, Linux 1.59x -> 1.17x (same runs as above, first column the compiler before stage 1).

**Stage 3b.** Ranges for block parameters (the hull of what their edges pass, assumed and then checked, so `p = (p + 2) & mask` in a probe loop keeps the range of `mask`), the masks of `Map.reindex` and `Set.reindex` written so that their range is known, one test of the table instead of two per `Map` update, and `Set.reindex` with `List.zeros` too. Instructions on the M1 (millions, stage 3 -> 3b, the machine loaded): `mapbuild` 574 -> 557, `counts` 2 478 -> 2 418, `counts_hash` 2 455 -> 2 423, `sort` 894 -> 881; the other workloads within 0.3%. Times on the M1 in one run (load average falling from 20 to 7, medians of 15): `mapbuild` 0.121 s with the compiler before stage 1 (965 M instructions), 0.087 s after stage 3 (542 M) and after 3b (523 M), Rust `-O` 0.062 s (388 M): 1.96x -> 1.41x.

### 4.1: tasks as state machines

`bench/tasks/ring.sq` on Windows (x86-64): `pingpong R` bounces a number between two tasks over two channels (two switches per round trip); `ring N R` starts N tasks in a chain of channels, each passing a number on, and sends R numbers through it (N x R hops; a hop is a receive, a send and a switch). Before: tasks on fibers (`tasks.rs`, 1 MiB stacks, at most 1024 tasks, wakes scanning every task); after: frames and the Siqod scheduler of `std.task`. Memory is the process's peak working set and peak commit (from `GetProcessMemoryInfo`) with every task waiting in `recv`.

| measure | fibers | state machines |
|---|---|---|
| ping-pong, per switch | 57 ns | 236 ns |
| ring of 100 tasks, per hop | 202 ns | 200 ns |
| ring of 1 000 tasks, per hop | 1 556 ns | 201 ns |
| ring of 100 000 tasks, per hop | (1 024 tasks at most) | 312 ns |
| 1 000 waiting tasks: peak working set / commit | 9.2 MB / 1 043 MB | 4.4 MB / 1.6 MB |
| 100 000 waiting tasks: peak working set / commit | | 60.5 MB / 62.2 MB |
| memory per task | about 6 KB touched, 1 MB committed | about 0.6 KB |

A switch costs four times the fiber switch: every suspension rebuilds the frame of each level of the waiting task (a new enum variant, and for a closure level a closure and a `Next`), and the scheduler's state goes in and out of its word around each operation (4.1e, below). Waking is no longer a scan of every task, so the cost per hop does not grow with the number of tasks; a task costs its frames and its entries in the scheduler's lists instead of a stack.

Interpreters (`siq run`, `selfhost run`; the same programs, smaller): before, every task was a thread holding a baton (Rust) or a native task (Siqod) and every switch woke every thread.

| measure | Rust interpreter before | after | Siqod interpreter after |
|---|---|---|---|
| ping-pong, per switch | 9.1 us | 28.9 us | 49.5 us |
| ring of 200 tasks, per hop | 988 us | 32 us | 54 us |
| ring of 3 000 tasks, per hop | not run (every switch wakes 3 000 threads) | 32 us | 54 us |

The interpreters now run the scheduler as SIR, so a switch interprets a few hundred instructions where a thread handoff used to be one condition variable; the cost no longer grows with the number of tasks. Two interpreter changes made that so: a `drop` lets go of the value's slot (a frame's fields stay unique once it is dropped), and `take_field`, `set_field` and `put_field` take a dying struct over as calls already did, instead of leaving a copy that kept its lists shared (every update of a scheduler list copied it).

### R.4g: waiting for sockets in the scheduler

`bench/tasks/http.sq R C`: a server task and C client tasks in one program, each client sending R requests one after another over the loopback interface, a connection per request (`http.get`). Before, a task waiting for a socket yielded and then polled its socket for up to 20 ms, so tasks waiting for different sockets took turns polling; after, the run loop polls every waiting socket at once (`task.sys_poll`), blocking only when no task is ready, and on Linux and macOS connecting does not block.

| requests a second | before | after |
|---|---|---|
| Linux (WSL 2), 1 client x 1 000 | 5 621 | 11 959 |
| Linux, 4 clients x 250 | 6 866 | 14 972 |
| Linux, 16 clients x 100 | 6 904 | 15 295 |
| macOS (M1), 1 / 4 / 16 clients | | 5 979 / 9 864 / 13 335 |
| Windows, 1 client x 1 000 | 1 806-1 993 | 2 011-2 019 |
| Windows, 16 clients x 100 | 1 792-2 215 | 1 725-2 122 |

On Windows the loopback connection itself takes most of the 0.5 ms of a request, so the scheduler changes nothing measurable there; a non-blocking connection waited for with `WSAPoll` cost about 0.3 ms more per connection (1 310 requests a second), so `connect` still waits on Windows.

### R.4n: connecting and resolving on Windows without blocking

The same benchmark on Windows, the binary that connects blocking and the one that does not interleaved, three runs each: 1 client x 1 000, 2 919-3 199 requests a second blocking against 2 687-3 016 not blocking; 16 clients x 100, 3 217-3 400 against 2 984-3 508. The 0.3 ms that R.4g measured has shrunk to about 0.03 ms (the scheduler has since learned to wait for many sockets in one `WSAPoll`), which buys a connection that no longer stops every task: connecting to an address that does not answer (`10.255.255.1`) with a limit of 500 ms gives `Timeout` after 514 ms while another task sleeping 1 ms at a time takes 40 turns (the blocking connect, still in the Rust interpreter, stops the program for 21 s and gives `Unreachable`). A refused loopback connection still takes Windows 2 s, now without stopping the other tasks.

Names: the library's own resolver (hosts file, then DNS over a non-blocking UDP socket) answered `example.com` in 10-30 ms, `github.com` in 9-14 ms and `nonexistent.invalid` (not found) in 19-28 ms, letting another task run meanwhile. `GetAddrInfoW` takes about as long the first time (6-24 ms, measured through Python's `getaddrinfo`) but answers again from the system's cache in under 1 ms, which the library does not have: each `net.resolve` asks the DNS server again.

### R.4o: HTTP keep-alive and a task per connection

`bench/tasks/http.sq R C [keep]` now serves with `serve` (a task per connection) where the server task used to answer one request at a time (`next`); with `keep` each client sends its requests on one kept connection (`http.client()`). The binary before R.4o and after, interleaved, three runs each (ranges), requests a second:

| | before | after, a connection each | after, `keep` |
|---|---|---|---|
| Linux (WSL 2), 1 client x 1 000 | 8 177-13 242 | 7 848-11 090 | 27 747-39 203 |
| Linux, 16 clients x 100 | 14 391-15 738 | 12 415-13 978 | 44 121-46 022 |
| macOS (M1), 1 client x 1 000 | 8 894-11 540 | 10 914-13 153 | 15 849-16 553 |
| macOS, 16 clients x 100 | 18 522-18 655 | 29 309-30 481 | 29 392-31 271 |
| Windows, 1 client x 1 000 | 3 074-3 154 | 2 793-2 975 | 24 165-24 500 |
| Windows, 16 clients x 100 | 3 193-3 217 | 3 192-3 377 | 25 640-26 950 |

Serving connections in tasks helps where the server was the bottleneck (16 clients on macOS); on Linux a task per connection costs about 10% with a connection per request (a spawn, a frame and a scope entry each); kept connections help most where connecting is expensive (Windows, about 0.3 ms a loopback connection). With one kept connection a request costs a round of the scheduler on each side, about 60 us on the M1.

### R.4q: compression

The first megabyte of `compiler/src`, best of five runs, against Python's zlib (C) at level 6:

| | size | deflate | inflate |
|---|---|---|---|
| `std.compress`, Linux (WSL 2) | 238 169 | 40 ms | 9 ms |
| zlib, Linux | 238 094 | 18.8 ms | 2.5 ms |
| `std.compress`, Windows | 238 169 | 38 ms | 8 ms |
| zlib, Windows | 238 094 | 24 ms | 2.2 ms |

Inflate pays most for writing the output one `push` at a time (a bounds and uniqueness check each) and for copying a match byte by byte.

### V.3: integer sums and text searches with SIMD

`bench/perf/scaled` (`scaled.py`, medians of 9 with the start of an empty program subtracted), the compiler before V.3 against the one after it and Rust `-O` in the same runs. `scan` sums a list of 1 000 `Int`s 100 000 times with `for i in 0..xs.len() { t += xs[i] }` (now `List.sum_from`); `find` (new) splits a 670 KB text on a rare word 300 times (`Str.split`, so `find_byte`).

| workload | before | after | Rust -O | before / Rust | after / Rust |
|---|---|---|---|---|---|
| scan, Windows | 0.101 s | 0.009-0.017 s | 0.008-0.011 s | 5.5x | 1.2-1.5x |
| scan, Linux (WSL 2) | | 0.022-0.029 s | 0.021-0.025 s | | 1.1-1.2x |
| find, Windows | 0.346 s | 0.104-0.162 s | 0.017-0.031 s | 15.7x | 5-7x |
| find, Linux (WSL 2) | | 0.31-0.34 s | 0.043-0.051 s | | 7x |

On x86-64 the sum runs four `paddq` and four `por` per eight elements after the first element moves the address to a multiple of 16 (without that step every fourth load crossed a cache line and `scan` was 1.6x Rust); Rust's loop has no `por` because its sum may wrap. On AArch64 the lanes are added with `uqadd`, which costs nothing beyond the add. The search is held back by the code around the comparisons (V.1a: every vector operation through xmm0/xmm1) and by checking each place of the first byte one byte at a time; Rust's `split` uses `memchr` and the two-way algorithm.

### R.4s: cryptography and TLS 1.3

Primitives of `std.crypto`, one run each (1 MB of data; a single operation for the keys), against OpenSSL 3.0.13 (`openssl speed`, Linux, with AES-NI and AVX2):

| | Windows | Linux (WSL 2) | macOS (M1) | OpenSSL, Linux |
|---|---|---|---|---|
| SHA-256, 1 MB | 10.8 ms | 9.9 ms | 26 ms | |
| SHA-384, 1 MB | 10.5 ms | 10.8 ms | 7.1 ms | |
| ChaCha20-Poly1305 seal, 1 MB | 15.6 ms | 29 ms | 10.0 ms | 0.4 ms |
| AES-128-GCM seal, 1 MB | 22 ms | 33 ms | 17 ms | 0.25 ms |
| AES-256-GCM seal, 1 MB | 26 ms | 31-61 ms | 20 ms | |
| X25519 | 2.8 ms | 2.5 ms | 2.3 ms | 0.036 ms |
| ECDSA P-256 sign / verify | 9.0 / 6.6 ms | 10 / 8.8 ms | 7.0 / 6.0 ms | 0.025 / 0.07 ms |
| ECDSA P-384 verify | 21.5 ms | 17.3 ms | 13.0 ms | |

So the symmetric ciphers run at 30-100 MB/s, 40-100 times below OpenSSL's vector code, and the public-key operations 70-110 times slower (30-bit limbs in `Int`s with bounds-checked list accesses; no 64x64->128 multiplication). Over TLS (Linux, the client of `std.tls` against `openssl s_server` on the loopback interface, a P-256 leaf under a P-384 intermediate and an RSA-2048 root): a handshake takes 24 ms with X25519 and 36 ms when the server asks for P-256 by a HelloRetryRequest (8 ms for a self-signed RSA-2048 certificate); OpenSSL's `s_client` takes 5 ms a connection, process start included. Receiving 50 MB: 896 ms with AES-128-GCM and 704 ms with ChaCha20-Poly1305 (56 and 71 MB/s), against 249 and 284 ms for `s_client`, where `s_server` bounds both. Public sites (Google, Cloudflare, Wikipedia, Let's Encrypt) take 72-215 ms a handshake from each platform, most of it the network. Reading the root store takes 2-6 ms (146 PEM certificates on Ubuntu, 150 in the macOS keychain, 123 in Windows' stores). **Constant-time AES (6.4, 2026-11-29)**: AES and GHASH no longer index a table with a key or data byte (bit planes of four blocks with the Boyar-Peralta S-box, GHASH from 64-bit products), so AES-GCM is slower: 1 MB seal 41 ms with AES-128 (24 MB/s) and 50 ms with AES-256, against 13 and 15 ms with the tables, same machine and compiler (Windows, Ryzen 9 5900X, one run each; ChaCha20-Poly1305 10 ms). The client offers ChaCha20-Poly1305 first, so a TLS connection uses AES-GCM only where the server prefers it.

### 4.1e: task switches

`bench/tasks/ring.sq` on the M1, the binary before 4.1e and after interleaved in one run (the machine was shared, so ranges over five runs):

| measure | before | frames in place | and `Again` |
|---|---|---|---|
| ping-pong, per switch | 175-187 ns | 121-133 ns | 106-114 ns |
| ring of 1 000 tasks, per hop | 152-173 ns | 117-133 ns | 100-117 ns |

Where the time went, from smaller programs on Windows: a send and a receive in one task (no switch) took 132 ns and take 88 ns once the scheduler's helpers stopped returning tuples (`mut` parameters); two levels of functions that may wait but do not, 43 ns, then 21 ns; taking the scheduler's state out of its word and back, 2 ns. Each level of a waiting task cost a start frame, a frame per suspension and a result frame, and each closure level a closure and a `Next` per step; now one frame per call, rewritten in place, and nothing per step while the frame stays in its word.

### R.3a: `--target wasm`

`bench/perf/scaled` on Linux (WSL 2, x86-64): the native executable against the module compiled ahead of time by wasmtime 25 (`wasmtime compile`, then `run --allow-precompiled`, so Cranelift's compile is not timed), best of three wall-clock seconds, the same output. wasmtime's start costs about 9 ms (`empty`), which dominates `fib` (a constant since P.11).

| workload | native | wasm | ratio |
|---|---|---|---|
| alloc | 0.618 | 0.710 | 1.15 |
| counts | 0.371 | 0.680 | 1.83 |
| counts_hash | 0.361 | 0.537 | 1.48 |
| fibcalls | 0.508 | 0.831 | 1.64 |
| index | 0.058 | 0.102 | 1.76 |
| loops | 0.208 | 0.326 | 1.57 |
| mapbuild | 0.214 | 0.333 | 1.55 |
| mapget | 0.102 | 0.166 | 1.64 |
| mapget_hash | 0.123 | 0.173 | 1.40 |
| push | 0.114 | 0.381 | 3.34 |
| scan | 0.068 | 0.101 | 1.50 |
| set | 0.025 | 0.050 | 2.05 |
| sort | 0.128 | 0.185 | 1.44 |
| empty | 0.002 | 0.011 | |

Before the fast paths now inlined (a product of two 32-bit values without the runtime's check, `push` and the `set` of a scalar in place), `loops` was 2.6x, `set` 4.3x and `sort` 2.8x; before structured control flow every jump went through the `br_table` of a dispatch loop. `push` stays slowest: a growing list is copied (natively `mremap` moves its pages), and 20 M pushes copy 40 M words. Tasks (`bench/tasks/ring.sq`): a ping-pong switch 95 ns natively, 188 ns in the module; a hop in a ring of 1 000 tasks 95 and 163 ns. Hello world is a 17 KB module (the whole runtime is always included).

### 5.6c2: `Buf[T]` against raw memory

`bench/perf/buf.sq`: a 1920x1080 frame of `U32` pixels (2 073 600 elements, 8.3 MB) filled with one value and copied from another frame by plain loops (`for i in 0..b.len() { b[i] = c }`, `dst[i] = src[i]`), through `Buf[U32]` and through `Ptr[U32]` (`p.offset(i).write(c)`); microseconds per frame, the best of 40 rounds, three runs (the machines were running test suites: the spread is theirs).

| | fill, `Buf` | fill, `Ptr` | `Buf` / `Ptr` | blit, `Buf` | blit, `Ptr` | `Buf` / `Ptr` | `copy_from` |
|---|---|---|---|---|---|---|---|
| Windows, x86-64 | 2 073-2 977 | 2 155-3 139 | 0.94-0.97x | 1 935-3 086 | 2 545-3 521 | 0.62-1.10x | 1 207-1 238 |
| Linux (WSL 2), x86-64 | 2 796-3 145 | 1 637-2 051 | 1.36-1.82x | 3 012-3 158 | 3 196-3 437 | 0.91-0.94x | 1 201-1 361 |
| macOS, M1 | 1 173-1 253 | 1 927-2 062 | 0.60x | 1 154-1 306 | 2 670-2 853 | 0.43-0.45x | 504-539 |

The exit criterion of 5.6c2 (within 2x of the `Ptr` loops) holds everywhere; on the M1 the `Buf` loops are the faster ones (the `Ptr` loop computes `p.offset(i)` each turn). A store through a `Buf` is the owner test (`cmp [b], 1`), the bounds test and the store; a read in a counted loop over the buffer's own length loses its bounds test like a list's (so the blit, whose `Ptr` version computes two addresses, is as fast or faster). The fill is where the two tests show: 5.6c2b hoists them out of the loop. `copy_from` moves a word at a time (6-7 GB/s on the desktop, 16 GB/s on the M1): the form to use for rows and frames. Both loops are far from memory speed (1.4 ns per pixel on the desktop): SIMD compositing is 5.6d4.

### 5.6c2e: a buffer stored into through fields

`bench/perf/buf_nested.sq`: a frame of `U32` pixels filled by a loop in a method (`for i in 0..self.px.len() { self.px[i] = c }`), one field deep, two (`self.image.px[i] = c`) and three (`self.layer.image.px[i] = c`), and by `fill_buf(mut self.image.px, c)`; microseconds per frame, the best of the rounds, Windows, x86-64. Before the change every store through two fields copied the frame, so only a small frame (192x108, 83 KB) could be measured on it.

| | one field | two fields | three fields | `mut self.image.px` call |
|---|---|---|---|---|
| 192x108, before | 58 | 1 607 650 | 1 580 139 | 104 |
| 192x108, after | 41 | 89 (2.2x) | 121 (2.9x) | 33 |
| 1920x1080, after | 3 904 | 8 751 (2.2x) | 11 687 (3.0x) | 3 179 |

The copy is gone (a fill of 20 736 pixels went from 1.6 s to 89 microseconds). What is left is the loop's own cost: each store takes the buffer out of the structs and puts it back (5.6c2f), which is why `std.gfx.Canvas` keeps its pixels one field deep.

### 5.6d1: the reference renderer, strips and compositing

`bench/perf/gfx.sq`: shapes on a 1920x1080 surface, the strips of each (flatten, cells and the sweep into spans: `gfx.flatten` and `gfx.spans`) and then the compositing of the spans with one colour (`Canvas.blend_span`); microseconds, the best of 7 rounds, two runs on each system (the machines were running test suites). Every system gives the same pixel (4291320360 and 4274411815 at the middle of the surface), as the goldens of `tests/gfx` say for the scenes.

| shape | spans | strips, Windows | Linux | M1 | composite, Windows | Linux | M1 |
|---|---|---|---|---|---|---|---|
| full screen, opaque | 1 080 | 58 | 69-71 | 52-127 | 1 412 | 1 424-1 437 | 1 138-2 526 |
| full screen, 50% | 1 080 | 68 | 71-76 | 52 | 6 584 | 6 547-6 663 | 7 228-7 338 |
| rounded rectangle 1200x800, opaque | 2 555 | 121 | 109-181 | 71-72 | 691 | 692-1 477 | 585-586 |
| rounded rectangle 1200x800, 50% | 2 555 | 127 | 112-118 | 71 | 3 299 | 3 124-3 177 | 3 353-3 356 |
| circle r=400, opaque | 3 752 | 215 | 180-181 | 133-134 | 426 | 397-400 | 343-344 |
| 1 000 circles r=8, opaque | 75 000 | 4 498 | 4 565-4 603 | 4 385-4 393 | 1 103 | 1 050-1 189 | 961-967 |

Against the budgets of `docs/ui-design.md` §10: strips for a big shape are far inside the 3 ms for 10% of the surface (they cover the edges only: 0.1 ms for a rectangle of 46% of the surface); a screen of a thousand small shapes is 4.5 ms (4.5 microseconds a circle of radius 8: the lists of cells and edges are built and dropped for each), over the budget by half, and is a task for 5.6d4. The composite of the damage (10% of the surface, translucent: 0.66 ms) is far inside the 4 ms; a whole translucent frame is 6.6 ms (3.2 ns a pixel against 0.7 ns for the opaque store, which is `Buf` loop speed, `docs/performance.md` 5.6c2), and at 4K four times that: the SIMD of 5.6d4 has to take it to the budget. A first version of the canvas kept its pixels two fields deep (`self.image.px`) and took 3 s for the full-screen fill (item 5.6c2e).

### 5.6d4: the reference renderer against the budgets of §10

**Compositing** (`bench/perf/gfx.sq`, 1920x1080, microseconds, the best of 5 rounds, Windows, the machine running two test suites: the numbers of two builds are compared in the same runs). Compositing two channels at a time (a word of four 16-bit lanes holds two pixels) against channel by channel:

| fill of the whole surface or of a shape | channel by channel | two channels at a time |
|---|---|---|
| full screen, 50% | 6 544 | 4 016 |
| rounded rectangle 1200x800, 50% | 3 127 | 1 962 |
| linear gradient, full screen | 25 866 | 19 872 |
| layer at 50% (a rounded rectangle and a circle) | 18 802 | 11 915 |
| round-rect clip mask, 50% over the whole surface | 20 608 | 18 564 |
| linear light, 50% full screen | 23 190 | 19 830 |
| full screen, opaque (stores) | 1 430 | 1 446 |

The opaque fill is the `Buf` store loop (0.7 ns a pixel, `docs/performance.md` 5.6c2: the owner test and the bound of every store; 5.6c2b). Shadows: a 400x250 shadow with a blur of sigma 12 from 91 543 to 5 584 us (the sum of the error functions moved out of the pixel loop, and the inside of a large shape one span). Left as they were: the radial gradient (69 ms for 2 M pixels: a square root and the inverse transform per pixel), the pattern read bilinear (90 ms: four reads and sixteen multiplications per pixel), a stroke of a curve of 1 000 segments (34 ms: the outline is built in lists of floats).

**Scenes of the shape of an interface** (`bench/ui/gfx_scenes.sq` by `siq ui bench`; strips = flatten, cells and spans of the fills; composite = the rest of the frame; damage = a rectangle of 10% of the surface drawn as tiles of 64 pixels; cores = `gfx_par.image` in bands of 64 rows; microseconds; the best of 5 rounds and, for the columns that do not depend on the threads, the least of the four runs with 1, 2, 4 and 8 threads; Windows, x86-64, 24 hardware threads, the machine running two test suites, so the numbers with threads are the least that the machine would give):

| scene | commands | spans | strips | composite | frame (1 thread) | 10% damage | all cores: 2 / 4 / 8 threads |
|---|---|---|---|---|---|---|---|
| list of 24 cards with shadows, 1080p | 169 | 8 688 | 412 | 76 314 | 76 726 | 12 227 | 62 687 / 40 970 / 26 305 |
| dashboard of 48 cards, gradients, strokes, 1080p | 430 | 76 600 | 3 870 | 15 622 | 19 492 | 3 563 | 20 396 / 14 182 / 13 273 |
| 2 000 small shapes, 1080p | 2 000 | 130 000 | 5 386 | 5 198 | 10 584 | 2 113 | 14 307 / 13 767 / 7 937 |
| list, 4K | 169 | 18 504 | 714 | 255 020 | 255 739 | 41 362 | 169 442 / 100 830 / 99 227 |
| dashboard, 4K | 430 | 204 830 | 8 985 | 60 620 | 69 605 | 11 016 | 49 332 / 54 284 / 39 211 |
| 2 000 small shapes, 4K | 2 000 | 265 000 | 9 520 | 22 126 | 31 646 | 6 922 | 36 105 / 31 915 / 24 234 |

**Linux (WSL 2 on the same machine, running a test suite of its own and Windows's: every number is slower than Windows's by what the load took)**, the same programs, `bench/perf/gfx.sq` in microseconds: full screen opaque 2 027, 50% 5 572, rounded rectangle 50% 3 286, linear gradient 28 552, radial gradient 71 956, pattern nearest 44 637, pattern bilinear 132 401, clip mask 19 466, linear light 26 074, layer at 50% 27 497, stroke of a long curve 63 061, shadow 5 629. The scenes:

| scene | strips | composite | frame (1 thread) | 10% damage | all cores: 2 / 4 / 8 threads |
|---|---|---|---|---|---|
| list, 1080p | 537 | 113 985 | 114 522 | 17 271 | 81 477 / 52 538 / 42 402 |
| dashboard, 1080p | 4 231 | 25 320 | 30 353 | 3 763 | 32 847 / 28 161 / 20 116 |
| 2 000 small shapes, 1080p | 8 269 | 10 673 | 20 325 | 2 591 | 27 270 / 21 073 / 17 771 |
| list, 4K | 783 | 326 107 | 327 091 | 47 273 | 252 838 / 171 020 / 145 092 |
| dashboard, 4K | 10 961 | 74 824 | 85 785 | 11 924 | 110 172 / 77 902 / 68 559 |
| 2 000 small shapes, 4K | 9 467 | 33 669 | 44 229 | 7 690 | 70 803 / 53 567 / 49 166 |

**macOS, M1 (8 cores, a quiet machine: the numbers of the cleanest run)**, `bench/perf/gfx.sq` in microseconds: full screen opaque 3 159, 50% 6 910, rounded rectangle 50% 2 407, linear gradient 14 263, radial gradient 39 261, pattern nearest 25 490, pattern bilinear 68 959, clip mask 11 322, linear light 16 734, layer at 50% 12 081, stroke of a long curve 13 852, shadow 3 018; 1 000 circles of radius 8: strips 4 346, composite 2 700. The scenes (every thread count measured separately; the columns that do not depend on it are the least of the four runs):

| scene | strips | composite | frame (1 thread) | 10% damage | all cores: 2 / 4 / 8 threads |
|---|---|---|---|---|---|
| list, 1080p | 387 | 67 096 | 67 483 | 11 678 | 40 596 / 22 284 / 18 914 |
| dashboard, 1080p | 3 735 | 15 601 | 19 343 | 3 410 | 12 969 / 8 328 / 8 334 |
| 2 000 small shapes, 1080p | 5 236 | 5 601 | 11 000 | 2 101 | 8 678 / 5 430 / 4 768 |
| list, 4K | 721 | 249 605 | 250 326 | 40 978 | 155 899 / 93 617 / 68 543 |
| dashboard, 4K | 8 103 | 61 518 | 69 667 | 11 081 | 46 939 / 28 345 / 23 640 |
| 2 000 small shapes, 4K | 9 651 | 21 097 | 30 748 | 5 924 | 25 552 / 17 073 / 14 742 |

At 1080p four threads take the dashboard from 19 to 8 ms (2.3 times), eight threads the small shapes from 11 to 4.8 ms (2.3 times) and the list from 67 to 19 ms (3.6 times: the scene with the most work per band scales best); more threads than four give the dashboard nothing.

**Against the budgets**: strips for 10% of a 1080p surface in 3 ms on one core: met (the strips of the whole dashboard, 48 cards with outlines and bars, are 3.9 ms, so a tenth is 0.4 ms; two thousand small shapes 5.4 ms); composite and present at 4 ms for the damage on the CPU: met for the dashboard (3.6 ms, strips included) and the small shapes (2.1 ms), not for the list (12 ms: all of it is the blurred shadows, which cover 24 times 1 900 by 70 pixels at 26 ns a pixel); a frame of 16.6 ms for 1 000 nodes at 60 Hz: met for 2 000 small shapes on one thread (10.6 ms), for the dashboard from two threads (20 ms on one, 14 on four), missed by the list (76 ms; 26 ms on eight threads); at 4K every scene takes three to four times its 1080p time on one thread and meets no frame budget without threads; with eight threads the small shapes (14.7 ms on the M1, 24 ms on the loaded Windows machine) meet it and the dashboard (23.6 ms on the M1) comes near. On the M1 (quiet) the dashboard meets the 60 Hz frame at 1080p from two threads (13 ms) and the small shapes on one (11 ms). The tasks for what misses are 5.6d4a to 5.6d4d.

### 2.7b2: AArch64 code from the code generator

`bench/perf/scaled` on the M1 through `ab.py` (the macOS executables of the compiler before and after each stage alternated with Rust `-O` in one run, medians of 9 with the start of an empty program subtracted, instructions retired from `/usr/bin/time -l`, the least of the runs, millions). The machine was quiet (load average about 2).

**Stage 1: frames, `cbz`, one-instruction calls of the runtime.**

| workload | before | after | Rust -O | before / Rust | after / Rust | instructions before | after | Rust |
|---|---|---|---|---|---|---|---|---|
| alloc | 0.689 | 0.689 | 1.066 | 0.65x | 0.65x | 2 612 | 2 612 | 2 415 |
| counts | 0.168 | 0.163 | 0.423 | 0.40x | 0.39x | 2 387 | 2 359 | 5 515 |
| counts_hash | 0.167 | 0.164 | 0.213 | 0.79x | 0.77x | 2 388 | 2 360 | 3 875 |
| fibcalls | 0.386 | 0.387 | 0.305 | 1.27x | 1.27x | 5 641 | 4 979 | 3 058 |
| index | 0.037 | 0.036 | 0.098 | 0.37x | 0.37x | 711 | 711 | 914 |
| loops | 0.115 | 0.114 | 0.096 | 1.20x | 1.19x | 1 612 | 1 612 | 1 294 |
| mapbuild | 0.080 | 0.077 | 0.054 | 1.47x | 1.42x | 530 | 522 | 393 |
| mapget | 0.104 | 0.103 | 0.408 | 0.25x | 0.25x | 940 | 916 | 2 323 |
| mapget_hash | 0.103 | 0.103 | 0.097 | 1.07x | 1.06x | 940 | 916 | 810 |
| push | 0.035 | 0.033 | 0.034 | 1.04x | 0.97x | 376 | 376 | 267 |
| scan | 0.008 | 0.007 | 0.003 | 2.55x | 2.34x | 128 | 116 | 117 |
| set | 0.011 | 0.011 | 0.007 | 1.56x | 1.48x | 311 | 311 | 274 |
| sort | 0.042 | 0.042 | 0.067 | 0.63x | 0.62x | 877 | 877 | 671 |

A call of `fib` lost the `sub` and `add` of x28 (two of 17 instructions), without a change in time: they did not wait on anything. The `cbz` of the probe loops gives `mapget` 2.6% fewer instructions; the calls of runtime helpers with one `bl` (instead of `adr`, `str`, `bl`) about 1% in `counts`. Taken separately (same method, s1 -> s2 -> s3 in two runs): the frames alone gave all of `fibcalls`, `cbz` gave `mapget` and `scan`, the calls `counts`.

**Stage 2: leaf exits, floats in d8-d15, `.debug_frame`.** Same method, stage 1 against stage 2:

| workload | stage 1 | stage 2 | Rust -O | stage 1 / Rust | stage 2 / Rust | instructions stage 1 | stage 2 | Rust |
|---|---|---|---|---|---|---|---|---|
| alloc | 0.700 | 0.704 | 1.085 | 0.65x | 0.65x | 2 612 | 2 612 | 2 415 |
| counts | 0.160 | 0.160 | 0.426 | 0.38x | 0.38x | 2 320 | 2 321 | 5 505 |
| counts_hash | 0.161 | 0.161 | 0.211 | 0.76x | 0.77x | 2 327 | 2 327 | 3 865 |
| fibcalls | 0.395 | 0.342 | 0.311 | 1.27x | 1.10x | 4 979 | 3 985 | 3 058 |
| index | 0.038 | 0.038 | 0.100 | 0.38x | 0.38x | 711 | 711 | 914 |
| loops | 0.117 | 0.117 | 0.098 | 1.19x | 1.20x | 1 612 | 1 612 | 1 294 |
| mapbuild | 0.077 | 0.078 | 0.056 | 1.38x | 1.39x | 510 | 509 | 389 |
| mapget | 0.104 | 0.104 | 0.415 | 0.25x | 0.25x | 916 | 916 | 2 323 |
| mapget_hash | 0.104 | 0.106 | 0.097 | 1.08x | 1.09x | 916 | 916 | 810 |
| push | 0.034 | 0.035 | 0.035 | 0.97x | 0.98x | 369 | 370 | 262 |
| scan | 0.008 | 0.009 | 0.004 | 2.37x | 2.41x | 116 | 116 | 117 |
| set | 0.012 | 0.012 | 0.008 | 1.57x | 1.57x | 311 | 311 | 274 |
| sort | 0.042 | 0.042 | 0.067 | 0.63x | 0.63x | 872 | 872 | 667 |

Half the calls of `fib` are leaves (`n < 2`): they are `cmp`, `b.ge`, `mov`, `ret` now instead of ten instructions with two pairs saved and loaded, so `fibcalls` runs 13% faster with 20% fewer instructions. No other workload has a leaf exit or a float across a call; their differences are within the noise (the times of `mapget_hash`, `scan` and `push` move by 2-10% between runs of the same binary). From the start of 2.7b2: `fibcalls` 1.27x -> 1.10x of Rust (5 641 M -> 3 985 M instructions).

Tried and dropped: without the 16-byte alignment of loop headers on AArch64 (the `nop`s before a header run whenever the code falls into it), `mapget` and `mapget_hash` retire 2% fewer instructions but take 2-3% longer, `mapbuild` and `scan` too; the alignment stays.

### 5.1: threads

`bench/parallel/run.py`: each workload of `bench/parallel/` compiled once and run with `SIQ_THREADS` at each count, median of five runs, seconds and the speed-up against one thread. `coarse` maps 64 pieces of arithmetic of 3 M steps each (`par_map`); `primes` tests the numbers below 3 M by trial division (`par_filter`, uneven parts); `strings` builds and splits strings for 20 000 words the threads share (allocation and atomic counts); `fine` maps and reduces 4 M integers with a few instructions each (`par_map`, `par_reduce`), so the parts' slices, results and concatenation show. Windows, AMD Ryzen 9 5900X (12 cores, 24 threads), idle:

| workload | 1 thread | 2 | 4 | 8 | 24 |
|---|---|---|---|---|---|
| coarse | 0.550 s | 0.286 s (1.92x) | 0.155 s (3.54x) | 0.085 s (6.48x) | 0.037 s (14.9x) |
| primes | 0.518 s | 0.296 s (1.75x) | 0.170 s (3.04x) | 0.098 s (5.26x) | 0.072 s (7.22x) |
| strings | 0.121 s | 0.092 s (1.32x) | 0.062 s (1.96x) | 0.047 s (2.57x) | 0.032 s (3.76x) |
| fine | 0.223 s | 0.194 s (1.15x) | 0.172 s (1.30x) | 0.171 s (1.31x) | 0.177 s (1.26x) |

The M1 (8 cores: 4 performance, 4 efficiency), the same programs built for `macos`, medians of five runs; the machine was shared with other work (load average 14 falling from 45), so the counts above 2 are uneven:

| workload | 1 thread | 2 | 4 | 8 |
|---|---|---|---|---|
| coarse | 0.911 s | 0.458 s (1.99x) | 0.253 s (3.60x) | 0.162 s (5.61x) |
| primes | 0.665 s | 0.266 s (2.50x) | 0.257 s (2.59x) | 0.154 s (4.33x) |
| strings | 0.131 s | 0.082 s (1.61x) | 0.087 s (1.51x) | 0.071 s (1.86x) |
| fine | 0.246 s | 0.173 s (1.42x) | 0.178 s (1.38x) | 0.149 s (1.65x) |

On the M1 a task switch on one thread takes 109-140 ns per ping-pong switch against 70-152 ns before 5.1 (a ring hop 111 ns against 65-88 ns), 121-182 ns on 2 threads and 169-183 ns on 8.

`coarse` scales with the cores until the parts (four per thread) get short; `primes` less, as its parts are uneven (the last numbers cost most) and the results are put together on one thread; `strings` pays atomic counts on the shared words and the allocation of every string (per-thread free lists, so no lock); `fine` is the cost of the parts themselves: building the list, the slices and the concatenation of the results run on one thread and take most of the time.

Task switches (`bench/tasks/ring.sq`, the same machine): with one thread a ping-pong switch takes 85 ns against 77 ns before 5.1 (the scheduler's per-thread bookkeeping and the tests of whether threads run), a hop of the ring of 1 000 tasks 75 ns as before. On several threads every step takes the scheduler's lock twice, so fine-grained switching gets slower: 135-140 ns per ping-pong switch on 2 threads and 175-450 ns on 24, a ring hop 90-330 ns on 2 and 400-880 ns on 24. Programs made of many small steps run faster with `SIQ_THREADS=1`; work stealing with per-thread queues (5.1c1) is what would take the lock off their path.

Single-thread code is unchanged in speed (5.1a): the scaled workloads of `bench/perf/scaled` within 0.98-1.03 of before, interleaved medians of seven runs, and the compiler building itself in 8.73 s against 8.86 s (medians of five).

### 5.1c3: one thread by default

Decision of 2026-11-16 (`docs/design.md` section 7): plain tasks run on one thread in the interpreter's order, and only `par_map`, `par_filter`, `par_reduce` (and `task.pool(n)`, `SIQ_THREADS=n`) use the pool. What had to hold: the speed-ups of the data-parallel helpers did not change, and plain task programs are not slower. Windows (Ryzen 9 5900X, 24 threads), the compiler before the change and after, built in the same run and run interleaved, nine runs per cell, **the minimum** in seconds. The machine was shared with the test suites of three other jobs (Windows, WSL and other work) all through, so the medians scatter by 30-60% and the speed-ups of the table of 5.1d, taken on a quiet machine, were not reproduced by either compiler: only the comparison between the two columns of one run counts. `bench/parallel/run.py` takes `--threads 1,2,4,8,d` now (`d`: `SIQ_THREADS` not set, what a program does by default: before, every task on 24 threads from the start of the program; after, one thread, and the 24 for the parts of the helpers, started when the first helper runs).

| workload | threads | before | after |
|---|---|---|---|
| coarse | 1 | 0.648 | 0.638 |
| coarse | 4 | 0.233 | 0.225 |
| coarse | 8 | 0.158 | 0.136 |
| coarse | default | 0.083 | 0.094 |
| primes | 1 | 0.882 | 1.006 |
| primes | 4 | 0.345 | 0.383 |
| primes | 8 | 0.414 | 0.422 |
| primes | default | 0.398 | 0.487 |
| strings | 1 | 0.385 | 0.536 |
| strings | 4 | 0.291 | 0.150 |
| strings | 8 | 0.189 | 0.218 |
| strings | default | 0.169 | 0.206 |
| fine | 1 | 0.402 | 0.403 |
| fine | 4 | 0.267 | 0.264 |
| fine | 8 | 0.265 | 0.274 |
| fine | default | 0.355 | 0.541 |

The helpers run the same parts on the same threads, so the cells agree to the scatter of the machine (the cells with one thread run the same code before and after and differ by up to 40% between two runs of the same binary here). The default column is where a difference could be real: the 23 threads are made at the first call of a helper instead of at the start of the program, and the main thread takes any task while the others take the parts; an earlier run of the same comparison, when the machine was less loaded, gave 0.090 against 0.074 (`coarse`), 0.339 against 0.382 (`fine`), 0.182 against 0.177 (`primes`) and 0.138 against 0.144 (`strings`).

Task switches (`bench/tasks/ring.sq`, minimum and median of nine interleaved runs, ns per switch or hop; the machine was as loaded as above, so the absolute numbers are twice those of 5.1d):

| case | before, default (24 threads) | before, `SIQ_THREADS=1` | after, default (1 thread) | after, `SIQ_THREADS=1` |
|---|---|---|---|---|
| pingpong | 416 / 537 | 311 / 520 | 206 / 294 | 187 / 343 |
| ring of 1000 | 267 / 792 | 172 / 305 | 176 / 418 | 190 / 382 |
| ring of 10 | 425 / 616 | 188 / 354 | 208 / 428 | 209 / 468 |

A plain task program is about twice as fast as it was by default (the default was the pool, whose lock costs 150-250 ns per step) and as fast as with `SIQ_THREADS=1` before, to the scatter of the medians.

### 5.6c6: tasks that can be cancelled

A program that starts tasks has a test at the top of each step function of a frame, `g$step` and `g$lazy` (the compiler adds it, with `g$cancel` for each function that waits, to programs that contain `task.sys_set_cancel_flag`, which the spawn of any task refers to through `sys_release_frame`): it loads the thread's cancel flag (a word of the data area) and branches past the cancelling code when it is 0, which it always is when nobody cancels (a second test, of the thread's number, only follows a nonzero flag). Measured with the compilers before and after 5.6c6 in the same run, interleaved, fifteen runs, minimum / median ns per switch or hop (`bench/tasks/ring.sq`, the machine loaded as above):

| case | 5.1c3, default | 5.1c3, `SIQ_THREADS=1` | 5.6c6, default | 5.6c6, `SIQ_THREADS=1` |
|---|---|---|---|---|
| pingpong | 178 / 203 | 175 / 195 | 178 / 207 | 178 / 192 |
| ring of 1000 | 183 / 203 | 181 / 199 | 166 / 187 | 176 / 195 |
| ring of 10 | 205 / 232 | 201 / 251 | 198 / 216 | 195 / 222 |

No difference beyond the scatter. Programs that start no task have no scheduler and no change.

### 5.6c5f: `Mat4 * Mat4` on fixed arrays

`std.vec`'s `Mat3` and `Mat4` hold `Array[Float, 9]` and `Array[Float, 16]` instead of a list, and their products are written entry by entry from 32 locals (`compiler/tests/art/tools/gen_vec.py`; the same operations in the same order, so the goldens are identical). `bench/perf/art.sq`, native Windows, ns per call through a closure (about 9 ns of loop), best of 5 rounds of 200,000; the same source built with the compiler before (lists, a loop with `push`) and after, interleaved runs:

| line | before | after |
|---|---|---|
| `mat4 translation` (building the left matrix) | 20.5 | 20.5 |
| `mat4 translation * mat4` | 132 | 68 |
| product alone (difference) | about 112 | about 48 |
| `rotation_y(x) * m * v` (two products and a sin and cos) | 333 | 195 |
| `mat4 * vec4` | 26 | 28 |
| `mat4 inverse` | 191 | 178 |

A product allocates one object (its result) where the list version grew a list by `push` per entry; the 430 ns of the first measurement was not reproduced on this machine (the same line measured 333 ns here). A constant index is a field read, so the 32 locals cost nothing; with the indexes written inside the sums (`a[r] * b[c*4] + ...`) the product was about 82 ns, loads from the object being the difference. A variable index (`m.at(c, r)`, a loop over the elements) calls a small function of the array type that switches on the index.

### 5.11c: `std.sdf`

`bench/perf/sdf.sq` (`siq build bench/perf/sdf.sq -o sdf`): evaluations of the distance per microsecond at 200,000 varying points, best of 5 rounds, native Windows, one thread, the loop that makes the point (about 11 to 22 ns of every figure) included. The machine was busy with other builds, so the two runs below differ by up to 40%: the second run is the quieter.

| object | evaluations per us (run 1 / run 2) | ns |
|---|---|---|
| point only (the loop) | 44 / 93 | 22 / 11 |
| sphere | 34 / 57 | 30 / 18 |
| ellipsoid | 22 / 32 | 45 / 31 |
| box | 21 / 40 | 48 / 25 |
| rounded box | 25 / 40 | 40 / 25 |
| capsule with two radii | 21 / 28 | 48 / 35 |
| cylinder | 26 / 40 | 38 / 25 |
| cone | 19 / 27 | 52 / 37 |
| torus | 28 / 40 | 35 / 25 |
| hexagonal prism | 18 / 24 | 54 / 42 |
| plane | 41 / 68 | 25 / 15 |
| sphere, translated and rotated | 19 / 29 | 54 / 34 |
| smooth union of a sphere and a box | 12 / 18 | 83 / 55 |
| 20 primitives, a smooth-union chain (spheres, rounded boxes, capsules, ellipsoids, each moved) | 0.88 / 1.24 | 1136 / 807 |
| the same, `hit` (distance and material) | 0.58 / 0.73 | 1730 / 1362 |
| the same, `normal` (6 distances) | 0.17 / 0.21 | 5836 / 4777 |
| the same, `grad` (analytic) | 0.28 / 0.28 | 3622 / 3620 |
| sphere with noise displacement (`perlin3`) | 5.2 / 6.1 | 191 / 163 |

A node of the tree costs about 20 ns (the recursion, the field reads and the call). The first version passed a `Vec3` down the recursion and took 1282 ns for the 20 primitives; the same recursion on three floats (no point built on the way down) took 1045 and 952 ns in two runs, the translate-and-rotate case went from 82 to 44 ns. A 96 by 96 by 96 grid of the 20-primitive object (cell 0.05, blocks of 4x4x4 with one sample deciding) takes 85 to 150 ms on one thread and 23 to 43 ms on all cores of this machine (`task.par_map` over the layers of blocks; the same bytes). A flat compiled program, with no pointer to chase per node, would be faster still; it is not written because the tree is also what bounds, gradients and materials walk.


### 5.11d: `std.surf`

The budget of `docs/art-design.md` A4: the forge-like scene (twelve objects of `compiler/tests/art/src/forge.sq`, two lights) at about 240,000 elements bakes in under 5 s on 8 cores `[measure]`. `examples/art/forge_surfels` has the measurement (`siq build src/forge_surfels.sq -o forge`, then `SIQ_THREADS=n forge bench [CELL]`); native Windows, a 12-core 24-thread Ryzen 9 5900X that other builds shared, cell 0.05, medians of the runs made:

| work | elements | 1 thread | 8 threads | all (24) |
|---|---|---|---|---|
| surfels: sample, de-duplicate, attributes | 257,404 | 1.0 to 1.4 s | 0.51 s | 0.57 s |
| surfels: bake (AO, sky, up, two lights) | 257,404 | 2.9 s | 0.75 to 0.9 s | 0.67 to 0.74 s |
| mesh: grid, vertices, triangles | 278,602 vertices, 557,172 triangles | 1.2 s | 0.5 to 0.6 s | 0.64 to 0.74 s |
| mesh: bake | 278,602 | 3.3 s | 0.9 to 1.1 s | 0.8 s |
| surfels, sample and bake together | 257,404 | 4.3 s | 1.3 s (200,000 elements/s) | 1.2 to 1.5 s |

So the whole scene is under 5 s even on one core, and about 1.3 s on 8; the scaling is 3.3 times on 8 threads, not 8: the objects are shared by every task, and the atomic reference counts of the shared values are a cache line each core fights for (see 5.1: "strings pays atomic counts on the shared words"). The first version kept the objects' boxes as a list of `Aabb` structs and took one count per box and per distance: the bake of the yurt's 81,000 surfels took 1.2 s on one thread and 3.6 s on eight; the boxes as a flat list of numbers (no count to take) made it 1.2 s and 0.33 s. The rest of the bake is the cost of the distances: about 60 scene distances per element (5 probes, two shadow marches and one for each light, up to 32 steps each), most of them pruned to one or two objects by the boxes. A bake per element is 10 us on one thread, the sampler 4 to 5 us. Not done, and the places to look: `F32x4` lanes for the marches (four rays at once), a cheaper gradient for the projection (three central differences of the nearest leaf instead of the whole tree walked seven times), and the shared counts (a per-task copy of the scene).

Found on the way: `task.par_map(xs, |x| f(sdf, x))` written as the free function with a closure that captures an `sdf.Sdf` makes the checker of this compiler loop without end (the method form `xs.par_map(|x| ...)` is fine, and `std.sdf` itself uses the free form in a method with `self`); `std.surf` uses the method form.


### 5.11e: `std.art`

The baker of `docs/art-design.md` A5. `examples/art/bake_sheet` has the measurement (`siq build src/bake_sheet.sq -o bake`, then `SIQ_THREADS=n bake bench`); native Windows, the 12-core 24-thread Ryzen 9 5900X that other builds shared, the forge scene at cell 0.05 (257,404 surfels, two lights), a frame of 212 x 210 art pixels at 12 pixels a metre (424 x 420 samples at the 2x resolution), the mean of the 8 directions, medians of the runs made. A direction is `render` (project the surfels, bin them into bands of 16 sample rows, draw tilted ellipses with a depth test, one task per band) and `look` (2 x 2 samples to one art pixel, one task per 8 rows):

| work (per direction) | 1 thread | 8 threads | all (24) |
|---|---|---|---|
| `render`, 257,404 surfels | 60 to 65 ms | 35 ms | 49 ms |
| `look`, pixel (palette vote in OKLab, rim) | 233 to 256 ms | 59 ms | 58 ms |
| `look`, gouache (ramp, world-space brush, edge rules, paper) | 37 to 46 ms | 8 to 9 ms | 27 ms |
| a direction in the pixel look, together | about 300 ms | about 95 ms | about 105 ms |
| a direction in the gouache look, together | about 105 ms | about 45 ms | about 75 ms |

The 8 directions of the forge scene in one look therefore take about 0.8 s (gouache 0.4 s) on 8 threads after the 1.2 s that sampling and baking the scene takes once (5.11d), and 2.4 s (gouache 0.8 s) on one thread after 4.1 s. The 64-frame character sheet (`sheets.figure_walk`: the figure of `figure.sq`, 8 poses of a walk times 8 directions, 48 pixels a metre, cell 0.02, frames of 70 x 112, surfels sampled and baked for each pose, all frames included): gouache 1.3 s on 8 threads (20 ms a frame) and 3.7 s on one (57 ms a frame); pixel look 2.0 s on 8 threads (31 ms a frame) and 4.4 s on one (68 ms a frame). `docs/art-design.md` gives A5 no number of its own (A8's 4 ms for the deferred light at 640 x 360 is another piece of code), so these are the first measurements, not a check against a budget. Nothing here is optimized yet.

Where the time goes, and the places to look: the pixel look calls `pick` four times for every art pixel, and each call converts the lit colour and the surface's colour to OKLab (`powf` and `cbrt` of `std.math`, three of each, twice) and walks 32 palette colours, which is why it is five times the gouache look; the surface's OKLab colour could be kept per material, and the lit colour's could come from a table; `render` projects and bins the surfels on one thread before the tasks start; the fragments and band buffers are `Buf[F64]` (`F32` records, after 5.9g0a, would halve the memory traffic). The scaling on 8 threads is 3.3 to 4.2 times, for the reason of 5.11d (shared values and their reference counts) and the serial stages.

Found on the way: the checker loop of 5.11d (`task.par_map(xs, |x| f(sdf, x))` with a closure that captures an `sdf.Sdf`) was the `Send` check of the captured values (`ownership.sq`, `is_send`): an enum whose variants hold the enum again (`sdf.Sdf` has about thirty variants, most with two or three `Sdf` fields) was walked in every order down to its depth limit of 8. A type met again on the way down is now taken as being checked (`seen`), so the walk is linear; the method form had skipped the check only because it is not a `task.par_map` item. Regression test: `a_closure_capturing_a_recursive_enum_checks_in_task_par_map` in `compiler/tests/art.rs`.


### 5.11f: `std.plane`, `std.atlas`, `std.asset`

The planes, the packer and the `.sqa` container of `docs/art-design.md` A6. `examples/art/bake_sheet` has the measurement (`siq build src/bake_sheet.sq -o bake`, then `bake asset-bench`): a synthetic container of 300 objects in 8 directions, 2,400 frames, each an RGBA albedo plane and a 16-bit depth plane of 32 x 32 (4,800 planes, 14.7 MB of samples; flat areas, a gradient, a rim, as a sprite is), native Windows, one thread, the 12-core Ryzen 9 5900X that other builds shared (so a run varies by a third).

| work | raw (no zlib, no filter) | zlib with the best filter |
|---|---|---|
| file size | 15.07 MB | 1.37 MB (11 times smaller) |
| write (samples to bytes, filter, deflate, CRC-32, index) | 270 ms (54 MB/s of samples) | 2.7 to 4.3 s (3 to 5 MB/s: the deflate of `std.compress` and four filter passes over the first rows of each plane) |
| `asset.load`: index, SHA-256 of the file and every CRC-32 | 255 to 280 ms | 57 to 62 ms |
| `asset.open`: header and index of 2,400 frames and 4,800 planes | 1 ms | 2 ms |
| region of the 300 objects, the 2,400 albedo planes decoded, one thread | 27 to 37 ms | 127 to 250 ms |
| the same on all cores (`Asset.load_u8`, 8 threads) | 9 to 22 ms | 49 ms |
| the same with the 2,400 depth planes too (4,800 planes), one thread | 48 to 65 ms | 280 to 555 ms |

The exit "a region of 300 objects loads in under 50 ms" is met as follows: the index of the region (2,400 frames) opens in 1 to 4 ms, and the 2,400 albedo planes read in under 50 ms stored raw on one thread (27 to 37 ms, 9 to 22 ms on 8) and in 49 ms zlib-compressed on 8 threads. It is not met for every plane of a compressed region on one thread (130 to 250 ms for the albedo planes, 280 to 555 ms with the depth planes), and 50 ms is only just met for all 4,800 raw planes on one thread. A zlib container is 11 times smaller and each 32 x 32 plane costs 50 to 100 us to read (the inflate is 150 MB/s of output, then the unfilter 3 ns a sample); the intended use is to decode the planes a frame needs when it needs them (a plane at a time, the index stays in memory), or `load_u8` on all cores. The SHA-256 is 80 MB/s (13 ms a MB) and makes `load` of a raw 15 MB file 260 ms; `open` skips it and each plane is still checked by its CRC-32 (1 ms a MB). Plane operations: `Plane.par_map` cuts the rows into bands of 16 and puts them together in order, the same bytes as `map` for any thread count. Not optimized: the unfilter and the `U16` and `F32` conversions are loops of one sample at a time (the `U8` forms are specialized), and the deflate is the one of `std.compress` (R.4q: twice zlib's time).

### 5.11g: `std.sprite`

The compositor of `docs/art-design.md` A7. `examples/art/village_frame` has the measurement (`siq build src/village_frame.sq -o village`, then `SIQ_THREADS=1 village bench`): frames of 320 x 180 (the pixel look, 16 pixels a metre) and 640 x 360 (the gouache look, 32 pixels a metre), 400 sprites at random places (some outside the frame) and depths, composed with `sprite.draw_many` (the stable nearest-first sort and the culling included) and with `sprite.draw` in the order given, over an empty frame (cleared before the timer); the best and the median of 101 runs, native Windows, one thread, the 12-core Ryzen 9 5900X that other builds shared (a run varies by a tenth).

| sprites | frame | solid pixels in all | pixels written | `draw_many` best / median | `draw` in the order given, median |
|---|---|---|---|---|---|
| 400 walker layers (about 100 solid pixels each) | 320 x 180 | 40,200 | 22,857 | 0.44 / 0.45 ms | 0.65 ms |
| 360 walker layers, 30 anvils, 10 hearths | 320 x 180 | 73,880 | 37,383 | 0.59 / 0.60 ms | 0.85 ms |
| 400 walker layers (about 356 solid pixels each) | 640 x 360 | 142,600 | 92,842 | 1.37 / 1.40 ms | 1.6 ms |
| 360 walker layers, 30 anvils, 10 hearths | 640 x 360 | 272,920 | 146,158 | 1.87 / 1.91 ms | 2.25 ms |

The budget "400 sprites at 320 x 180 under 3 ms on one core" is met with a factor of 5 to 7, and the gouache frame of 640 x 360 with a factor of 1.5 to 2. The cost is about 10 ns per solid pixel of a sprite (a drawn pixel, a pixel hidden by something nearer, and the rows' empty edges which the row spans skip), so 3 ms holds roughly 300,000 solid pixels; 400 sprites of 750 solid pixels (a large character) would be at the edge. `draw_many` is faster than the order given because the nearest sprites are drawn first and what is behind them is rejected by one compare (before any plane is copied). What was tried: pixel stores in place of the per-plane copies for short runs made a frame 2 to 3 times slower (the eleven stores of a pixel through the frame's struct cost more than seven `copy_from` calls even for runs of 8), so runs are copied plane by plane; no SIMD (`U8x16` copies are what `copy_from` does already, and the depth test is on `U16`, which has no vector type). `Frame.pixels` (the albedo as the window's pixels, 3 by 3) and `window.put_pixels` take about 3 ms of the 3.7 ms a frame takes in `examples/art/village_win` on a 960 x 540 window, which is a window cost and not the compositor's (0.7 ms there).

### 5.11h: `std.light`

The deferred lighting of `docs/art-design.md` A8. `examples/art/village_frame` has the measurement (`siq build src/village_frame.sq -o village`, then `SIQ_THREADS=n village lightbench`): the flat village (no light in the albedo, a walker in the frame, three villagers' worth of sprites composed) lit by `light.render_serial` and `light.render`, the best of 30 runs per cell, native Windows, the 12-core 24-thread Ryzen 9 5900X **that other test suites kept at 80 to 100% load all through** (so the medians scatter by a half: the table gives the best of two runs of `SIQ_THREADS=8` and the one-thread column of the better run). `noon` is the sun with shadows, `dusk` the sun at 17:30 low with long shadows and the forge, `rain` rain with puddles, streaks and the forge, `8 lamps` the dusk with seven torches more. Output is pixels at zoom 1.

| frame, look | noon | dusk, forge | rain, forge | dusk, 8 lamps |
|---|---|---|---|---|
| 320 x 180, pixel look, one thread | 18.5 ms | 21.7 ms | 33.2 ms | 28.4 ms |
| 320 x 180, pixel look, 8 threads | 3.8 ms | 5.0 ms | 7.0 ms | 12.0 ms |
| 320 x 180, gouache, one thread | 22.4 ms | 24.1 ms | 34.3 ms | 27.8 ms |
| 320 x 180, gouache, 8 threads | 3.8 ms | 5.1 ms | 7.3 ms | 11.8 ms |
| 640 x 360, gouache, one thread | 90 ms | 96 ms | 137 ms | 111 ms |
| 640 x 360, gouache, 8 threads | 14.4 ms | 20.2 ms | 24.6 ms | 43 ms |

Scaling of the 320 x 180 pixel look at noon, one run, threads 1, 2, 4, 8: 18.5, 11.2, 6.6, 3.8 ms (4.9 times on 8).

**The budget of A8, 4 ms at 640 x 360 on 8 cores, is missed:** 14 ms for a clear noon in gouache (3.6 times over), 20 to 25 ms with a forge or rain and 43 ms with eight lamps. It is met only by the plainest frame at the lower resolution, 320 x 180 at noon (3.8 ms); with the forge lit or rain falling the same frame takes 5 to 7 ms and with eight lamps 12 ms. `docs/art-design.md` says to drop the art resolution before changing the look: the numbers above are that (the same gouache look at 320 x 180 is a quarter of the work); even there the budget needs about a third off for dusk and rain and a half off for eight lamps. Where a noon frame of 320 x 180 in the pixel look goes on one thread (differences of runs of the same code with parts left out): about 7 ms for reading the planes, the world position, the ambient light and the pixels (with the upscale), 5 ms for the sun's shadow march (14 samples a pixel) and 5 ms for the palette vote and the rim; a lamp in reach adds its own 5 samples a pixel. The cost per pixel is 320 ns (noon, pixel look) to 580 ns (rain). The per-pixel work is branches and table lookups of one pixel at a time and **SIMD (`F32x4`, `U8x16`) and `F32` were not attempted**: they are untried, not ruled out, and the way to the missing factor would be them for the ambient and the lamps' sums, a shadow pass at half resolution and a cache per material of what is constant for it.

What was found on the way, and is in the code: (1) the vote of the palette. `art.pick` takes 3.3 us a call (six `powf`, six `cbrt`, 32 palette entries); `light.vote` takes the sRGB to linear from a table of 256 and the cube root from two tables of 1,025, walks the palette in the order of lightness from the nearest outward and stops where the lightness alone is farther than the best so far (the same vote: 2,981 of 3,000 random colours agree, the rest are ties at the table's precision), and a per-band cache keyed by the lit colour, the surface colour and the pull answers a repeated colour: 320 ns a call without the cache, a pixel look 2 times faster with it. (2) **Reading shared values by every task.** A band that reads the frame's own planes, the tables and the palette (all shared with every other task) for every pixel got no speed from 8 threads (the pure arithmetic of the same loop scaled 5 times and a loop that read the planes and nothing else 7 times; the passing of the shared structs to the per-pixel functions was the difference). Each band now copies what it reads, the rows it lights and the row above and below of each plane, the whole depth plane (the shadows look anywhere: 115 KB at 320 x 180; since 2026-11-21 the plane is read in place, see below) and the tables and lists (60 KB), and works on its own copies: 1.0 times became 4.9 times on 8 threads (the measurements are noisy: the same code on the same machine gave 1.0 to 2.3 times in a run made while the machine was saturated). (3) The same pixels on every thread count and every target: hashes of the lit frames in both looks are equal on the interpreter (hand-made frames and the coarse village), native code at 1, 2 and 8 threads and `wasm`; the golden contact sheets `compiler/tests/art/golden/light_pixel.png` and `light_gouache.png` are equal on 1 and 8 threads.

### 5.11k: `siq art` and the asset cache

`siq art bench bench/art/stages.sq` times the stages of the art pipeline with `std.bench`'s `Config` (the program makes its set-up, the anvil of the forge scene sampled and baked, once; each stage is one op). The numbers are one thread on the development machine (Windows, x86-64, native, optimized), `SIQ_THREADS` unset, the anvil at a spacing of 0.04 m and 16 art pixels a metre, the camera of one direction (a sprite of about 40 by 45 art pixels):

| stage | median | allocations per op |
|---|---|---|
| field: 4,096 distances of the anvil | 0.78 ms | 3 |
| surfels: sample the anvil (`surfels_serial`) | 23.7 ms | 551,000 |
| light bake (AO, sky, lamp visibility, `bake_serial`) | 18.8 ms | 86,600 |
| raster: the planes of one direction (`render_serial`) | 0.97 ms | 10,600 |
| look: pixel (`look_serial`, palette vote) | 3.9 ms | 111,900 |
| look: gouache | 0.62 ms | 16,300 |
| sprite: 100 sprites composed at 320 x 180 (`sprite.draw`) | 4.2 ms | 241 |
| light pass: 320 x 180 (`light.render_serial`) | 10.6 ms | 1,100 |

The two stages that dominate an object (surfel sampling and the light bake, 42 ms of the 80 ms that one object and its 8 directions add up to in the pixel look) are what the content-hashed cache saves; sampling makes 551,000 allocations an op, the first place to look for speed. The spread (`mad`) of every line is under 3% of the median except the parallel forms, which on this small scene are not faster than their serial forms (one thread by default, and a stage of 1 ms has nothing to split; a forge-sized scene is in the sections above). The pixel look takes six times the gouache look here, and the compositor's 4.2 ms includes the copy and clear of a 320 x 180 frame in each op; neither was investigated.

**The cache.** `examples/art/shot_scene` renders a yurt (the largest object of the forge scene) through `asset_fs.Cache`; the program, built once, run twice (the file of the first run is the whole bake from 8 directions: surfels, light, 8 sprites with 8 planes each, zlib-compressed and hashed):

| level (spacing, art pixels per metre) | baked | from the cache | container |
|---|---|---|---|
| 1 (0.05 m, 12) | 890 ms | 52 ms | 104 KB |
| 2 (0.03 m, 20) | 1,670 ms | 60 ms | 196 KB |
| 3 (0.02 m, 32) | 3,360 ms | 80 ms | 686 KB |

A hit reads the file and checks its SHA-256 and every plane's CRC-32 (the 50 to 80 ms is that, the start of the process and the PNG written; the bake is 17 to 42 times that). The key is the SHA-256 of the format, the salt (the hash of the whole library, so a new compiler invalidates it) and the parts the program names (object, level, look, size and the source of `forge.sq`), so changing one object's parameters bakes that object alone.

**The cache of baked sprites (5.12x).** `asset_fs.Cache.fetch(parts, opts, || sprite.pack(sprites))` and `sprite.unpack(asset, dirs)` keep the cels of what `art.bake` and `art.bake_batch` give, one container for each call (`examples/art/bake_cache`: three props of the camp, 8 directions each through `art.bake_batch`, native, Windows, this machine under load, 2026-12; the key holds the prop, the level and the digest of the source, the salt is the generator's version):

| level (spacing, art pixels per metre) | baked and written | from the cache | files |
|---|---|---|---|
| 1 (0.05 m, 12) | 3,653 ms | 23 ms (159 times) | 3 files, 178 KB |
| 3 (0.02 m, 32) | 6,364 ms | 113 ms (56 times) | 3 files, 941 KB |

The planes (the CRC-32 of the albedo and the depth of every cel) are the same on the run that bakes and on the run that reads. What a hit costs is the SHA-256 of the file and the CRC-32 of every plane (the checks that make a damaged file a miss) and the inflate of the planes; a scene that takes 25 s to bake (the camp) reads back in under a second. The test `compiler/tests/art/src/cache_props.sq` (interpreter) holds the same bits and a read that is 3 or more times faster on a small bake.

### 6.10d: `siq bench` and `siq profile`

`siq bench` times the `bench "name" { ... }` blocks of a program; `siq profile` samples a whole program. How to read their output is in `spec/topics/bench.md` and `spec/topics/profile.md`; this is what they cost and what they found.

**`siq bench`.** A bench of `sum_to(1000)` (a loop of `i * i % 7`) reports 874 ns/op; the same loop timed by a program of its own over 2 million calls gives 875 ns/op (the test `a_bench_of_a_known_loop_matches_the_same_loop_timed_directly` allows 0.6 to 1.6 times). The same bench with the loop made twice as long is `+98.8% regression` against the saved baseline, and the same program against its own baseline is `same` (`compare_tells_a_deliberate_slowdown_from_the_same_program`, in a test run beside 30 others). A `List` grown by 100 `push` calls is 6 allocations and 4,096 bytes per operation on every system (7 and 4,160 before 9.15, when `[]` was an allocation of its own).

**What the profiler costs.** The poll is one decrement of a counter in memory and a branch on its flags at the entry of a function that calls something or has twelve instructions and at the head of a loop; the sample (the clock, then once a millisecond the frames of the stack) is out of line. The same program built plainly and with `siq profile`, best of 7 runs, Windows, this machine, 2026-11:

| program | plain | profiled | overhead |
|---|---|---|---|
| counts over 3 M words (`bench/perf/scaled/counts.sq`) | 250 ms | 270 ms | 8% |
| sort 3 M integers | 131 ms | 143 ms | 9% |
| 200 M struct allocations in a loop | 617 ms | 629 ms | 2% |
| a loop of `s += i % 7`, 300 M turns (3 instructions a turn) | 292 ms | 331 ms | 13% |
| `fib` of 40 in tiny recursive calls (`fibcalls.sq`) | 426 ms | 567 ms | 33% |
| the village of 5.11h in a hidden window, 24 threads, per frame | 8.9 to 9.5 ms | 9.1 to 9.7 ms | about 3% |

Programs of real work (data structures, the lighting of a frame) are inside the 10% target; a loop of three instructions pays 13% and a program of nothing but calls of a few instructions a third. A program with threads keeps one counter a line for each thread (chosen by the stack pointer): measured as 3% above, where a single shared counter made two busy threads take 2.6 times as long (every poll was a cache miss, and a count written by two threads without a lock was lost so often that the profiler saw almost nothing). `--allocs` adds two locked adds to each allocation (with threads) or two plain ones. Sampling is about 1,000 a second for every thread that runs; a profile of the village (25 threads, 12.6 s with the baking) has 43,000 samples.

**A profile of the village (the compositor of 5.11g and the lighting of 5.11h).** `examples/art/village_win`, `siq profile --json src/win_main.sq --hidden --auto --frames 700` (the scripted walk through the hours and the weather in a window that is not shown). It reports 42,377 samples over 25 threads in 12.5 s (3,379 a second: the pool's 24 workers and the main thread each sampled for a millisecond of their own running), the baking of the village at the start and 700 frames after it, and the frame times of the loop: p50 16.66 ms (the frame is paced to 60 a second; the lighting takes 7.8 ms, composing the sprites 0.35 ms, the window and the rest 1.5 ms), p95 17.16 ms, p99 17.46 ms, max 19.05 ms. The functions with the most self time, as the optimizer left them (inlined calls are credited to the function they were inlined into: `Float.floor` is in `art.byte` and `light.vnoise`):

| function | self | total | what it is |
|---|---|---|---|
| `light.shadow` | 27.7% | 27.7% | the screen-space march of one pixel's shadow: up to `n` steps along the light's direction through the depth buffer (`dep`), a read, two conversions and three compares a step; called from `light.pixel` |
| `art.byte` | 12.8% | 12.8% | a float to a byte (`(x * 255 + 0.5).floor()` clamped), called from `light.pack` and `light.pixel` four times a pixel |
| `light.band` | 8.9% | 86.7% | the rows of a band and the stores of the pixels: the loop that calls `light.pixel` |
| `light.ihash` | 6.0% | 6.0% | the integer hash of the noise and the jitter, called from `light.pixel`, `light.jit` and `light.streak` |
| `light.vnoise` | 5.2% | 5.2% | value noise of the clouds and the rain (four hashed corners and a `floor`) |
| `vec.smoothstep` | 5.4% | 5.4% | called from `light.pixel`, `light.cloud_cover` and `light.vote` |
| `sdf.Sdf.d3` | 6.2% | 7.3% | the signed distance field of the scene, almost all of it in the baking at the start |

`std.sprite` is not on the list: its compositor (`sprite.blit`, `sprite.flush`) has 18 of the 42,377 samples, 0.35 ms of a 9.7 ms frame. With the inliner off (`--opt=fold,params,branch,cfg,dce,sroa,loop,pure,memo`, every function kept apart) the same run credits 20% to `Float.floor` itself (a call from `art.byte` 4,229 times, `light.vnoise` 3,430, `light.pixel` 899), which is the number to read as "the floor is in everything", not as a cost of the release build.

**Ideas for the village, in the order of the profile (tried 2026-11-21; what came of each is in the paragraph after this one):** (1) `light.shadow`: a depth-buffer march of a fixed number of steps for every pixel; skip it for pixels that face away from the light (the dot product is already computed), stop at the first step that can no longer be nearer (the depth buffer's maximum over a block as a second, smaller `Buf[U16]` lets a ray jump a block), take fewer steps for pixels far from the light's reach and let the `Float` to `Int` conversions of the step positions be one `cvttsd2si` each by keeping `px`, `py` in fixed point; four rays at a time with `F32x4` (the village is a native program; only `std.gfx` avoids vectors because of `wasm`) is the large win. (2) `art.byte`: `(x * 255 + 0.5).floor().to[Int]()` clamped: a clamp first and `to[Int]()` of `x * 255 + 0.5` (truncation is the floor for a non-negative value) needs no `floor` and no second conversion; four calls a pixel in `light.pack`, and the pixel can be packed in 16-bit lanes with the SWAR of `std.gfx`. (3) `light.ihash` and `light.vnoise`: the hash of a cell is recomputed for the four corners of every lookup, and the next pixel hits the same cells; a table of hashed values per layer, or the noise of a layer that changes once a frame rendered once into a small `Buf[Float]` and sampled, would take most of the 11%. (4) `light.band`: the stores of a pixel (`light.pack` makes the `U32`, `art.write_px` stores four bytes) should be one `U32` store. (5) `vec.smoothstep` is a function of three arguments called per pixel for the same edges: the cloud cover and the vote could use a table of 256 entries indexed by the integer input. (6) The pool's workers: the profile shows each of the 24 at 3 to 5% of the samples while the frame waits for the window, so they run (spin, or poll for work) when nothing is left; sleeping after a few empty looks (`task.sys_pause`) frees the cores for the rest of the machine and keeps the profile of a frame to the work of the frame.

**The village after the ideas of the profile (2026-11-21).** `examples/art/village_frame` has the tools: `lightbench REPS LOOK CELL ZOOM` (the table above; `LOOK` 0 pixel, 1 gouache at 320 x 180, 2 gouache at 640 x 360, `CELL` the variant, `ZOOM` the window's 3), `lighthash` and `zoomhash` (a hash of every lit cell, on all cores and serial, which must agree) and `lightdump DIR` (every cell as a PNG, to count the pixels that differ between two versions). The machine was the same shared one (25 to 90% load from other jobs while measuring), so the table is the best of 2 rounds of 40 runs: the one-thread column repeats within 3%, the 8-thread one within about 15%.

| frame, look | noon | dusk, forge | rain, forge | dusk, 8 lamps |
|---|---|---|---|---|
| 320 x 180, pixel look, 1 thread, before / after | 18.3 / 12.3 ms | 21.5 / 16.3 ms | 32.8 / 25.8 ms | 28.1 / 22.3 ms |
| 320 x 180, pixel look, 8 threads | 8.5 / 2.7 ms | 5.6 / 5.6 ms | 7.9 / 5.2 ms | 14.0 / 8.0 ms |
| 320 x 180, gouache, 1 thread | 22.0 / 14.5 ms | 24.5 / 15.9 ms | 34.6 / 23.9 ms | 28.2 / 18.9 ms |
| 320 x 180, gouache, 8 threads | 4.4 / 2.4 ms | 4.8 / 3.8 ms | 8.9 / 5.5 ms | 16.0 / 9.6 ms |
| 640 x 360, gouache, 1 thread | 88.9 / 57.6 ms | 97.4 / 63.0 ms | 138 / 94.4 ms | 111 / 74.3 ms |
| 640 x 360, gouache, 8 threads | 14.8 / 10.4 ms | 17.8 / 14.0 ms | 23.0 / 17.1 ms | 40.4 / 29.9 ms |

The profile of the sampler is not a guide at the level of a function (it takes a sample where a function starts and where a loop begins again, which puts the time of straight-line code on its neighbours): what each part costs was found by leaving it out. A noon frame of 640 x 360 in gouache, one thread, 88 ms: 7 ms the planes, the output and the loop; 10 ms the normal's decode and the world position; 31 ms the sun (22 ms of it the shadow march, 14 samples a pixel); 36 ms the look (15 ms the brush, 5.5 ms the paper noise, 2 ms the outline); the lamps of the eight-lamp frame 15 ms. In order of the ideas:

(1) **`light.shadow`.** The skip of pixels that face away from the light and the stop at the first full shadow were already in (`ndl > 0` guards the call, `occ >= 1` ends the loop). Stopping where the ray has climbed over the highest depth of the frame (a scan of the plane in `prepare`, a break in the march; bit-identical) was never taken at the village's 14 samples: 0 to 3%, not kept; testing the position against the frame's size in floats before converting was slower (36.7 against 33.5 ms for 230,400 rays in a stand-alone copy of the march). What costs is the two checked `Float` to `Int` conversions and the float chain of a step (about 14 ns a step in the stand-alone copy), so the march now runs in **16.16 fixed point**: a position is in 1/65536 pixel and a depth in 1/65536 metre, a step is three multiplications and shifts, and only the share of a sample that does block is worked out in floats: **26.1 to 11.0 ms for the same 230,400 rays (2.4 times)**, 14% of a frame. This one is **not bit-identical**: a sample that lies within 1/65536 of a pixel edge falls on the other side of it, and a shadow edge moves by that sample. In the village frames 0 to 0.05% of the pixels differ (3 to 97 of 230,400 at 640 x 360, 0 to 30 of 57,600 at 320 x 180; none in the hand-made test frames), the hashes of `tests/art/expected_light*.txt` and the golden sheets `light_pixel.png` and `light_gouache.png` (3 and 69 of 354,288 pixels differ from the old ones) were recorded again, and the new ones are equal on the interpreter, native at 1, 2 and 8 threads and `wasm` (integer arithmetic, the same everywhere). SIMD was not tried: `I32x4` and `I64x2` have no multiply and no shift (`+ - & | ^` only) and nothing gathers, so a march of four rays in fixed point is scalar work in the lanes; a march of two rays in `F64x2` that keeps the float results would still read the depth of each lane by itself, and each lane leaves the loop at another step; at 5 ns a step the scalar integer march is not a thing a vector pays for.

(2) **`art.byte`** clamps first and truncates (`x * 255 + 0.5` below 0 gives 0, from 256 gives 255, else one conversion; no `floor`): same bytes, about 3% of a frame. `light.pack` already makes one `Int` of its three bytes; packing in 16-bit lanes gains nothing over that.

(3) **`light.vnoise`** takes the floor of each coordinate from one conversion (the truncation, minus one when it went above): same noise, about 3%. `light.ihash` is five integer operations and a table of its values would be a load of the same cost; a noise rendered once per frame into a small `Buf[Float]` and sampled changes the values (the lattice is already a table of 4,096 values and the noise is a function of the world place, not of the pixel's), so it was not done.

(4) **The stores of a band** were already one `U32` per pixel (`light.pack`; `art.write_px` belongs to the baker). What was in the way: (a) **a `Vec3` per step of the look**. `siq profile --allocs` shows 5.9 heap allocations and 520 bytes a pixel in gouache (`light.v3` and `art.ramp` made six `Vec3` for each pixel): the look and the ramp work on three floats now (the same operations in the same order, **same pixels**) and a lit frame makes no allocation per pixel: 12% of a frame on one thread. (b) **The depth plane copied by every band** (460 KB 45 times a frame at 640 x 360, to get and fill): a band reads the frame's plane (nobody writes it; passed on as a `Buf`, not as a struct of them, it costs no more on 8 threads than a copy did): 8% on one thread. (c) **The zoom.** The window lights at zoom 3, and a band of 8 rows is then 92 KB to allocate and hand over: 320 x 180 in gouache took 8 ms on 8 threads at zoom 3 against 3 ms at zoom 1 (the 2 MB copy of the join was 1 ms of it). The bands are not upscaled any more, the join writes the output once: 3.5 ms at zoom 3. Hashes of zoom 1 (all 21 cells) and zoom 3 (noon, dusk, rain) are the same before and after. (d) **The order of the bands.** `par_map` gives each task a run of neighbours, and the rows near the lamps cost most: the bands are lit in an interleaved order (0, 8, 16, ... 1, 9, ...) and put together by band, which took the eight-lamp frame on 8 threads from 43.6 to 34.5 ms in an A/B run (rain 31.8 to 29.1 ms).

(5) **`vec.smoothstep`** was not touched: a call takes 10 ns, a gouache pixel makes one or two (at most 4% of a frame), and a table of 256 entries indexed by the input gives other values (a band or a palette vote can move by one step), which would be a re-record for no gain worth it.

(6) **Idle pool threads.** A window that is paused (no frame is made: `village_win` has `P` and `--pause-after N` now) used **44% of a core** (+2.19 s of CPU in 5 s, 24 threads) while a single-thread run used none: each idle thread looked at the scheduler every millisecond. Changing the backoff while frames are made did not change the CPU of a run (about 20 s in 300 frames for 7.5 s of lighting on one thread: the work of a frame spread over 24 threads on 12 cores, not the polling between frames). A thread that has found nothing for a third of a second now looks every 4 ms and after three seconds every 16 ms: **4% of a core while paused** (+0.27 s in 5 s, +0.66 s in 15 s), no change in the frame times of a running window (light 5.2 ms in both). The price: the first work after three idle seconds is started by the thread that asks for it, and the others join at their next look, at most 16 ms later. A real wake (a futex, `WaitOnAddress` or an event, signalled by whoever puts a task in the queue) would make that zero and the idle cost zero; it needs a runtime primitive on every target and was not attempted. Both were done afterwards (items 5.1c2 and 5.2): the polling is gone for the idle threads, which now sleep on a wake count (`WaitOnAddress`; Linux and macOS poll here, and sleep on the wake count since 5.2c below) that `task.sys_put` signals when a task is ready, so on Windows the first work after any idle time starts on every thread at once and the idle cost is 0.00 to 0.03 s of CPU in 10 s with 8 and with 24 threads (0.00 to 0.45 s before; the timer's resolution is 16 ms), the first `par_map` after 4 s of idleness takes as long as the first one ever (6 ms, against 6 to 22 ms); and `village_win` hung because the main task, which owns the window, could run on another thread of a pool (a window call from the wrong thread waits for the owner to pump): task 0 now stays on the thread of the window (`task.sys_pin_main`, called by `window.open`).

**Where the budget stands.** 640 x 360 in gouache on 8 threads: noon 10.4 ms (the budget is 4), dusk with the forge 14.0 (8 wanted), eight lamps 29.9 (12 wanted): all three still missed, by 2.6, 1.8 and 2.5 times. 320 x 180: gouache at noon 2.4 ms and at dusk 3.8 ms are inside 4 ms, the pixel look at noon 2.7 ms too; rain (5.2 to 5.5 ms), the pixel look at dusk (5.6 ms) and eight lamps (8.0 to 9.6 ms) are not. The window (320 x 180, zoom 3, the default pool of 24 threads) takes 5.2 ms to light a frame, as its title says (it took 6.4 to 6.9 ms). The next steps, by what is left in the 57 ms of one thread at noon: the sun's shadow (11 ms), the brush (15 ms: two value noises of four table reads each, four divisions, and the checked conversions), the normal's decode (10 ms; a memo of the last normal was tried and gained nothing), the paper noise (5.5 ms, three hashes a pixel); and the runtime's own cost of a checked `Float` to `Int` conversion and the stack slot for every value, which is what made the integer march 2.4 times faster and would make a fixed-point brush and noise (not bit-identical either) the next of the same kind. Below that only a smaller art frame, or lighting half the pixels of the frame in a checkerboard and filling the rest from their neighbours, would reach 4 ms at 640 x 360.

**The third round (2026-11-23): shared objects, bands, a fixed-point brush and the checker option.** Same tools (`village_frame`: `lightbench REPS LOOK CELL ZOOM [checker]`, `lighthash [checker]`, `lightdump DIR [checker]`), same machine (12-core Ryzen 9 5900X, native Windows, `SIQ_THREADS=8`), **a shared one**: `Win32_Processor.LoadPercentage` read between the runs (`Get-Counter` does not find its counter on this system's language) was 65, 42 and 59% for the first round of the 640 x 360 rows and 7, 3 and 6% for the second. Each cell is the best of 30 runs, and the table gives the minimum of the two rounds of one sitting, the old build (`before`, the head of 2026-11-22) and the new one interleaved; the minima are the numbers of the quiet round, the other round was 20 to 100% slower on 8 threads (one thread: 3 to 6%). The code is in `compiler/std/light.sq`.

| 640 x 360, gouache | noon | dusk, forge | rain, forge | dusk, 8 lamps |
|---|---|---|---|---|
| one thread, before / after | 57.2 / 53.2 ms | 62.4 / 58.5 ms | 95.5 / 92.1 ms | 73.8 / 70.1 ms |
| 8 threads, before / after | 10.4 / 8.1 ms | 13.8 / 11.1 ms | 21.7 / 14.5 ms | 31.4 / 12.0 ms |
| one thread, with `with_checker(true)` | 36.2 ms | 39.7 ms | 61.5 ms | 47.4 ms |
| 8 threads, with `with_checker(true)` | 6.5 ms | 6.9 ms | 10.2 ms | 8.0 ms |
| budget | 4 | 8 | - | 12 |

| 320 x 180, 8 threads, before / after | noon | dusk, forge | rain, forge | dusk, 8 lamps |
|---|---|---|---|---|
| gouache | 2.7 / 2.3 ms | 4.1 / 2.5 ms | 6.2 / 6.8 ms | 9.3 / 3.2 ms |
| pixel look | 3.0 / 2.6 ms | 4.9 / 4.6 ms | 5.2 / 4.5 ms | 8.0 / 5.0 ms |
| window: gouache, zoom 3, 24 threads | 2.2 / 2.1 ms | 4.1 / 2.3 ms | 5.5 / 3.8 ms | 6.8 / 2.8 ms |

**Where the budget stands: in the plain look dusk with the forge is 11.1 ms (8 wanted, missed 1.4 times), noon 8.1 ms (4 wanted, missed 2 times) and eight lamps 12.0 ms (12 wanted: at the line, it was 31.4 ms). With the opt-in checker look dusk (6.9 ms) and eight lamps (8.0 ms) are inside the budget and noon (6.5 ms) is not (1.6 times over).** The 4 ms of noon at 640 x 360 needs about 30 ms of one thread's work and a perfect scaling (the plain frame is 53 ms, the checker's 36 ms) and is not reached by what was tried.

(1) **Shared heap objects read per pixel (the large finding).** The 8-lamp frame took 74 ms on one thread and, on 8 threads, 31 ms: threads 1, 2, 4, 8, 12 gave 79.5, 51.3, 27.8, 30.1 and 31.0 ms, 4 threads as fast as 12. The bands copy every table and list they read (`solo`), but a list of structs holds the *same* objects in the copy: `p.lamps[k]` (an `Lamp` of 11 floats) and `p.rgb[pick]` (a `Vec3`) took and gave back a count on a heap object that every thread shared, for every pixel and every lamp: an atomic operation on a cache line that moves between cores. The lamps are one `Buf[F64]` (11 numbers each) now and the palette's colours another (3 each): **8 lamps on 8 threads 30.1 to 11.8 ms (one thread unchanged, 74 to 76 ms), dusk with the forge 13.8 to 11.1, rain 21.7 to 14.5 ms, and the pixels are the same** (the hash of every one of the 21 cells of the village equal before and after; in the pixel look, which reads the palette per pixel, 8 lamps 8.0 to 5.0 ms). A lit frame makes no allocation per pixel (`siq profile --allocs`: 8 more lit frames made 10,262 more allocations and 89 MB, 1,280 and 11 MB a frame of 230,400 pixels: the copies and outputs of 45 bands).

(2) **Bands for the threads that are there.** `par_map` makes four parts for each thread and gave 23 parts of two bands of 8 rows (2.6 ms each at 640 x 360) at 8 threads: three rounds and a tail. A band is now `ceil(h / (4 * threads))` rows, at least 8 and at most 16 (`task.sys_threads()`; **only the speed depends on it, never the pixels**): 30 bands of 12 rows at 8 threads, 23 of 8 rows at 24 threads (the window), one band for each part. Noon at 640 x 360 on 8 threads 10.4 to 8.1 ms together with (1). The window's configuration (320 x 180, zoom 3, 24 threads), old and new build interleaved three times: 8 lamps 6.8 to 7.5 ms before and 2.8 to 3.1 after, dusk 4.1 to 4.4 and 2.3 to 2.8, noon 2.2 to 2.4 and 2.0 to 2.5. (A first cut with a minimum of 4 rows made 45 bands of 4 rows for 24 threads, half again the rows copied for nothing; one run of it in the quiet round was worse, 9.8 ms, and the minimum went back to 8 for the final build.) A band's own copy of the depth plane in place of the shared one was tried again: no faster (66 to 68 ms on one thread, 13 to 15 on 8), so the plane stays shared.

(3) **The brush in 16.16 fixed point (not bit-identical).** The brush was 12.5 ms of the 58 of one thread at noon (left out: 47.9 ms). `light.brush` now has no float to integer pair for the floors and no compare: a position is one conversion in 1/65536 cell (`+ 2^30`, a multiple of the lattice's period, makes the truncation the floor), the smoothstep and the mixes are integer products and shifts, and the lattice is a `Buf[Int]` of the same integers 0 to 1023. **Noon 58 to 53.5 ms on one thread, the brush about 8 ms.** 0.002% of the pixels differ from the float brush (3 to 5 of 230,400 at 640 x 360 in every cell, 0 to 3 of 57,600 at 320 x 180, none in the pixel look, the hand-made frames and the coarse village), by at most 45 in a channel, where a band's `floor` falls on the other side of an edge. Re-recorded: 4 of the 6 gouache lines of `tests/art/expected_light_full.txt` and `golden/light_gouache.png` (7 of 354,288 pixels, at most 39 in a channel); `light_pixel.png` and every other line are byte for byte what they were. Equal on the interpreter (hand-made frames and coarse village, unchanged), native at 1, 2 and 8 threads and `wasm`. No Python mirror covers `std.light` (the mirrors in `compiler/tests/art/tools` are the surfels, noise, fields, the bake's `art.brush` and the like, all untouched), so none needed an update. The byte tables of the planes (a byte as 0 to 1 and as -1 to 1, the same products) take 0.5 ms and are bit-identical.

(4) **Not done.** The paper noise (4.5 ms of 58: two integer hashes a pixel, five integer operations each, no float to integer pair to take out) and the normal's decode (a square root and a division; a memo of the last normal gained nothing on 2026-11-21) were left. The accounting by leaving parts out, noon, one thread, 53 ms: 12 ms the planes, the decode, the world position, the loop and the pack; 15 ms the sun (11 of them the shadow march); 25 ms the look (8 the brush, 4.5 the paper noise). The 8-thread time does not scale by 8: noon is 6.5 times faster on 8 threads in the quiet round (53.2 against 8.1 ms).

(5) **The checker option (`Scene.with_checker(true)`: an explicit, opt-in look; off by default, and the default pixels are not touched by it).** A pixel on an odd square of the chessboard (`x + y` odd) that continues the surface of its left neighbour (same material; albedo within 10 and normal within 2 in each byte; depth within the outline's reach of the left, right, upper and lower pixels) is not lit and given the look: it takes the left pixel's colour. Everything else is lit as ever, so the even squares and the edges are the plain frame's. In the village at 640 x 360 at noon 76% of the odd pixels (38% of the frame) are copied; the lit frame takes 36 ms of one thread instead of 53 (0.68 times) and the rows above. The look changes: strokes, paper grain and the edges of shadows repeat across pairs of pixels, which at 640 x 360 reads as the stroke of a coarser brush (compared side by side at 2 times zoom: outlines, silhouettes and the ground's colours are not touched). It is the same bytes for every thread count and every target (the `checker` lines of `tests/art/expected_light*.txt` on the interpreter, native at 1, 2 and 8 threads and `wasm`; the property test of `light_props.sq`: every pixel on an even square is the plain frame's, every odd pixel is the plain frame's or its left neighbour's).

### 5.12e: `std.netplay` and UDP

`bench/netplay/bench.sq` (`siq build bench/netplay/bench.sq -o nbench`, then `nbench`): one reliable ordered channel, one direction, 20,000 messages of 64 bytes (5,000 of 1,000), a native Windows program on the development machine (one thread, `send_rate` 4 MB/s, the default).

| path | messages a second | bytes a second | datagrams |
|---|---|---|---|
| simulator, clean network | 667,000 | 42.7 MB | 2,571 |
| simulator, 10% loss and 100 ms of jitter | 165,000 | 10.6 MB | 2,857 |
| simulator, clean, messages of 1,000 bytes | 78,000 | 78 MB | 5,238 |
| UDP loopback, messages of 64 bytes | 65,000 | 4.2 MB | 1,372 |
| UDP loopback, messages of 1,000 bytes | 3,900 | 3.9 MB | 5,000 |

The simulator numbers are the protocol alone (coalescing 8 to 20 messages in a datagram, a CRC-32 each way, the queues, the acknowledgements); on the loopback interface the large messages are held at the 4 MB/s of `send_rate` and the small ones by the system's calls and the polling of two peers (the loop does not sleep). The interpreter runs the 10,000-message exchange at 10% loss in about 15 seconds (`tests/shipped/netplay_sim.sq`: 40 seconds for all ten scenarios, one second natively); the encryption scenario takes 17 seconds of it in the interpreter (ChaCha20 and Poly1305 in Siqod); an X25519 takes 0.4 s there.

### 5.9g1b: the forge-like scene on `gpu.soft`

`compiler/tests/gpu/src/time_main.sq` (`siq build src/time_main.sq -o forge_time`, then `SIQ_THREADS=n forge_time [RUNS]`) draws the scene of `docs/gpu-design.md` section 4 as the golden test does: 5,992 surfels (a ground of 1,120 and 4,872 baked from twelve distance-field objects), 64 instanced characters, a 128 by 128 shadow map, a lit picture of 320 by 180 (about 12,700 triangles and 25,500 vertex stage runs in each of the two passes, 74,000 runs of the fragment stage in the main pass); it prints the bake of the surfels on one thread (3 ms) and the rest: buffers, both passes, and the read back of both pictures. The budget of `docs/gpu-design.md` section 6 is **under 50 ms at 320 by 180 on 8 cores**.

Native Windows, the 12-core 24-thread Ryzen 9 5900X **that other sessions kept at 94 to 100% load all through** (so the runs scatter by a factor of three and 8 threads were not faster than 2: the figures are the minimum of 20 to 30 runs, which is the least wrong estimate and not an idle machine's):

| threads | draw and read back (best of 30) |
|---|---|
| 1 | 85 ms |
| 2 | 88 ms |
| 4 | 107 ms |
| 8 | 93 ms |

**The budget is missed**: 93 ms with 8 threads against 50 ms (1.9 times over) on this loaded machine, and 85 ms on one thread (1.7 times). What is known: the passes are parallel (the vertex stage in chunks of 32 instances, the fragment stage in bands of 16 rows; before the vertex stage was made parallel it was a serial 35 ms in each pass and 8 threads gave 150 ms against 200 ms for one), so on an idle machine the 8 threads should take the scene under the budget (the parallel part would need to scale by 1.7 for that), but that is an expectation and was not measured. Why it is slow at all: a stage is a closure that gets a `FragIn` with a list of `Vec4` and gives a list, so each of the 74,000 fragments of the main pass builds a handful of small lists and vectors, and the vertex stage runs 51,000 times in all with a `Vec3` frame built each time; nothing was profiled finer than the two passes. Not tried: binning primitives by band (each band now walks all of a pass's primitives), caching the 32-bit words of storage buffers between draws, and the compiled shaders of 5.9g2, which remove the allocations (the shaders become native code on `gpu.soft` too).

### 5.9g2: what the forge-like scene spends, and what the stages cost

The question of 5.9g2c is whether shaders compiled to flat native code (no `FragIn` with lists of `Vec4`, no `Binds` decoding on every call) take the scene of 5.9g1b to its budget. Before designing the flat calling convention, `siq profile` (a sampling profiler built into `siq`: the program is built with a poll at function entries and loop heads, about 850 samples a second) ran `time_main.sq` 60 times on one thread (`SIQ_THREADS=1`), Windows, the same machine:

| function | self | with callees |
|---|---|---|
| `gpu.Binds.mat4` | 11.4% | 24.3% |
| `gpu.render_band` | 11.3% | 49.6% |
| `aset[Array[F32, 16]]` (the 16 stores that `mat4` made into a matrix) | 10.8% | 10.8% |
| `gpu.Binds.find` (the linear search of a binding in a list of tuples) | 9.1% | 9.1% |
| `F32.floor` | 5.8% | 5.8% |
| `gpu.cmp_pass`, `Vec4.mul`, `write_px`, `addr`, `unorm_byte`, `quantize`, `interp`, `Binds.vec4`, `Map.find[Int, SV]` (the vertex cache) | 1.9% to 4.0% each | |

Two things follow. The time is mostly the rasteriser's own machinery (the band loop, depth and blend, quantising, interpolating, the vertex cache), not the closures of the shaders; what the stages do cost is the reading of bound buffers. And the profiler is not neutral: the same program took 139 ms a scene profiled and 91 ms built plainly, the polls weighing most on call-heavy code, so the shares of small functions that are called often (`aset`, `find`, `mat4`) are overstated. The profile is a guide to where to look, not a measure of what a change saves.

**What was changed** (`compiler/std/gpu.sq`, bytes of every golden unchanged: `gpu` 11 of 11): the bound resources of a draw are a dense table indexed by binding (`Binds.find` was a search through `(binding, resource)` pairs, copying a pair with reference counts at each step), and `Binds.mat4` builds its `Mat4` from a literal of 16 loads where it filled an `Array` by 16 stores. Measured with the two programs interleaved (`forge_time 15`, the median of 15 scenes of each, three rounds, the least of them; the machine at 15% load):

| threads | before | after |
|---|---|---|
| 1 | 87 ms | 82 ms |
| 8 | 94 ms | 75 ms |

The budget of `docs/gpu-design.md` section 6 (under 50 ms at 320 by 180 on 8 cores) is still missed, 1.5 times over. A second profile after the change has no `mat4` or `aset` left in the top of the list; the largest items are the band loop (11%), `F32.floor` (8.4%), `Binds.find` (5.6%), the vertex cache (5.4%), `cmp_pass` (5.1%), `Vec4.mul` (4.3%).

**A correction to 5.9g1b.** That section expected that on an idle machine 8 threads would bring the scene under the budget. The measurement here, at 15% load, does not show it: before the change 8 threads took 94 ms and one thread 87 ms (no gain from threads), after it 75 against 82. The passes are parallel in their bands, but the vertex stage, the per-band walk of every primitive of the pass (no binning) and the join of the band buffers are not; the expectation stands unmeasured and the scene is not under 50 ms on any thread count measured.

**What this says about compiled shaders.** The share of the stage functions and what they call (the `Binds` reads, the `Vec4` and `Vec3` operations, the allocation of `FragIn` and the lists) was 12% to 35% in the two profiles, with the profiler's bias towards calls in the larger figure. Even if a compiled shader cost nothing, the 87 ms of one thread would still be 57 to 77 ms by that reading, so 5.9g2c cannot expect the budget from shaders alone; it has to carry the flat `frag_px` with it (an `FragIn` that is a record of scalars, one `Binds` read per resource and not per call, binning of primitives by band, the vertex cache as an array), and the measurement has to be repeated with it. This is an attribution from a biased sampler, not a measurement of a compiled path; none exists yet.

### 5.9g2c: the rasteriser's machinery, the threads, and the compiled shaders that were not written

`compiler/std/gpu.sq`, the forge-like scene (`compiler/tests/gpu/src/time_main.sq`: 320 by 180, 12 distance-field objects as 5,992 surfels, 64 instanced characters, a 128 by 128 shadow map). Windows, Ryzen 9 5900X (12 cores, 24 threads), with other sessions' builds and tests on the machine all the time. The program is the one of 5.9g1b: the median of 15 scenes (a scene is the bake of the surfels, the buffers, the shadow pass, the main pass and both read-backs). **Before** is the build of the tree at 3e582c8, **after** the one of this change, built from the same package and run interleaved (before on one thread, after on one thread, before on 8, after on 8, in each round), 24 rounds; the table gives the least of the 24 medians and their median, in milliseconds. The load (`(Get-CimInstance Win32_Processor).LoadPercentage`, one sample after each round) was 5 to 66% in those rounds (about 28% on average).

| threads | before: least / median | after: least / median | after as a share of before's least |
|---|---|---|---|
| 1 | 80 / 92 | 66 / 69 | 0.83 |
| 8 | 81 / 88 | 33 / 44 (a quarter of the rounds at 44 or less) | 0.41 |

An earlier round of the same comparison, at 0 to 20% load and one build before the last two changes of this task, gave before 78 / 81 on one thread and 75 / 80 on eight, after 63 / 64 and 42 / 44. **The budget of `docs/gpu-design.md` section 6 (under 50 ms at 320 by 180 on 8 cores) is met on this machine, with a small margin (44 ms in the middle, 33 at the best), and not by more than that: 4, 6, 8, 12 and 24 threads all give 44 to 45 ms** (one thread 63 to 66, two 51 to 54; six rounds of an after build). Before, 8 threads were no faster than one, as 5.9g2 had measured. The phases of the scene, the least of 12 scenes of the build after this change, with before in brackets (the same program with the two passes in two submits): setup 4.0 ms (4.1), the shadow pass 13.2 (15.6) on one thread and 7.5 to 8.7 (15.5) on eight, the main pass 46 (59) and 30 (47.7), the read-backs 1.0 (3.8). The 4 ms of setup are the scene's own (the bake of the surfels and the byte conversion of its buffers).

**What was changed.** Every golden is as before: the 55 checksums of the 31 scenes equal on the interpreter, natively at 1, 2 and 8 threads (also with `--check-leaks`) and on `wasm`, the three golden PNGs byte for byte, and the 28 SPIR-V modules unchanged (the edits of `Mat4.mul_vec` and `Binds` did not move one byte).

1. **The primitives are tables of numbers, not objects.** A prepared triangle was a `Prim` of 40 fields with three lists of `Vec4`; it is now a row of 16 integers, a row of 16 floats and `3 * varyings * 4` floats, in the lists of a `Chunk` (one chunk for each 32 instances), binned per band of rows inside the task that made the chunk (a band visits only the primitives its rows touch; before, each band walked all of them). The edge functions are stepped along a row (exact integers; `l = e / area` is still a division) and the top and left rule is `e >= lim`; the varyings are interpolated straight into the `Vec4`s the stage gets, in the order of operations of before (`(a * q0 + b * q1) + c * q2` for each component); `FragIn` carries no `dx` or `dy` lists unless the pipeline asks for derivatives; a colour of one `Rgba8` target without blend and with the full mask is looked up in a table of the 256 values (`unorm_byte` truncates where it floored: its argument is at least 0.5); and the state of the draw (depth, stencil, bias, the fragment stage) is read once for the draw and not for each fragment.
2. **What the threads share is read without a count.** This is the large finding, as in 5.11h (`light`): a count on an object that two threads reach is an atomic operation, and an element of a list of objects, a struct field, a closure or a `Buf` taken out of a list each costs one on every read. A microbenchmark of 16 tasks that each read one shared element a million times: 72 ms on one thread and **567 to 644 ms on eight**; the same reads of a flat `Buf[F32]`, `List[Int]` or `List[F32]` in a field: 50 ms on one thread and 10 to 16 on eight. So `Binds` keeps the words of all its buffers in one `Buf[F32]` (the bytes in one `Buf[U8]`), with the offset and length of each binding in lists of integers (a copy made when a draw is prepared, as `words_of` made one anyway), and builds a matrix from them (a list of `Mat4` prebuilt for the small buffers was tried and replaced: it is a list of objects); the textures and samplers are copied for each band (`Binds.solo`, up to 65,536 values each; larger ones stay shared); the sources of the vertex stage are copied for each chunk; and the stage closures, the bound resources and the tables are taken out of the draw once for a band or a chunk and not for each fragment or vertex.
3. **The rest**: one parallel map for all the draws of a pass (a wait for the tasks of the threads for each draw cost more than the work of a small draw); bands of 8 rows (were 16; the bytes do not depend on it, and it is kept because the 16 by 16 target of a test now spans two bands, not for a speed that was measured on the last build); the vertex cache an array indexed by a slot numbered once for the draw (not a map for each instance; the count of vertex stage runs, and so the timestamps, are the same); the attributes of a draw whose buffers all step per vertex fetched once; a triangle that needs no clipping goes to `setup` without the polygon lists; the five `outside` tests in one function; the read-back of `Rgba8` and the 32-bit formats without a test for each channel (2.2 to 1.0 ms).
4. **A bug found and fixed.** `Buf.copy_from(at, src, lo, hi)` takes the end of the range, and the band buffers were copied with the count: `b.copy_from(0, orig, y0 * w * n, rows * w * n)`. A pass that loads a target (`LoadOp.Load`, the depth and the stencil too) kept the first band only, and from the third band on the range ended before it began and trapped (`index out of bounds`). Since 5.9g1 no test drew a loaded target of more than 16 rows, which is why no golden showed it (none changed). The new test `Load keeps every band of a tall target, colour and depth` fails on the library of before, and the 16 by 16 test of 5.9g1 fails with 8-row bands on it, which is how it was found.
5. **`gpu.soft_reference()`**: the rasteriser of before, kept as it was (every band walks every primitive object, the edge functions at every pixel, the vertex cache a map, nothing hoisted out of the fragment), for `tests/gpu.rs` (`the_plain_rasteriser_and_the_fast_one_draw_the_same_bytes`: all 31 scenes through both devices, 55 byte arrays equal at 1, 2 and 8 threads, built with `--check-leaks`). **It compares** the bands, the fragment path, the vertex cache and the primitive tables. **It does not compare** what the two share: `Binds` (the flat tables, the matrices), `setup` with the viewport and cull state, `quantize`, the read-back and the copy of a loaded target (item 4); those are covered by the goldens (recorded before the change, drawn independently by the numpy mirror `compiler/tests/gpu/tools/golden_gpu.py` to the bit) and by the shader tests of `soft_tests.sq`.

**The floor, and why it is not understood.** With the passes timed from inside (a scratch copy of the library that kept `task.sys_now()` in the device's tick counter; not committed), the scene on 1 and on 8 threads is: shadow pass: the preparation of the primitives (the vertex stage, `setup`, the tables and their bins) 11.5 and 8.0 ms, the bands 2.0 and 2.2; main pass: preparation 15.2 and 13.2, bands 30.5 and 17.5; the serial part of the preparation (the bound resources) is 0.33 ms. So **the preparation of the primitives does not scale** and the bands scale by 1.7. Stubbing out the filling of the tables (`pack`) makes the preparation scale (shadow 11 to 3.4, main 16.6 to 9.3 ms, one and eight threads), stubbing `setup` too more so; the vertex stage with nothing kept scales. A microbenchmark of 32 tasks that only fill a list of 100,000 floats gives 18 ms on one thread and 8 to 13 on eight (11 and 11 to 12 with `List.with_capacity`, a `Buf` 8 and 4 to 9): memory written once does not scale here either. **A hypothesis, not a finding**: the tables of a pass are 7 MB, made by the worker threads and freed by the thread that joins them (a block freed on another thread joins that thread's free lists, `docs/design.md`), so the workers take fresh pages from the system again and again, and the page faults of one process queue on one lock on Windows. What would test it: the same tables reused from one pass to the next, one table of varyings for each vertex instead of each triangle (a strip's two triangles share two vertices), 32-bit integer tables. Separately: `task.par_map` over 23 parts of about 0.1 ms (2.2 ms in all) takes 2.2 ms on 8 threads as on one in most runs and 0.9 ms in one run in eight, whatever the serial work before it (0 to 10 ms); the pool's threads sleep in `WaitOnAddress` and seem to be woken late or not at all for short work (`task.sq`, `sys_idle` and `sys_wait`). That is the scheduler's (5.1c1) and was not touched; it is a guess about the cause too. The main pass of the scene took 14 ms on 8 threads in some rounds and 30 in others with the same binary within the hour (the phase figures above, the 25 ms scene of one quiet moment and the 33 ms best of the table are the fast case), so the 8-thread medians of the table are those of a loaded machine and not the best.

**The compiled shaders, the other half of 5.9g2c, were not written.** What a compiled fragment stage could save at most, measured by replacing the stage of the scene with `gpu.color(f.v[1])` (no `Binds` read, no `normalize`, no shadow lookup) in a scratch copy of the package: the scene on one thread 65.4 to 54.4 ms (17%), on eight 41.9 to 33.2 (8.7 ms); the vertex stages are of about the same size. That bound is a fifth of the scene, less than the machinery gave, and the scene is under its budget without it. What it would need: `gpu.soft` takes the stages as closure values (`|FragIn, Binds| -> FragOut`) and a closure has no identity from which to find a compiled body, so a pipeline would need a new field (a compiled stage next to the closure) or the language a function identity; the shader IR of 5.9g2b is made by the compiler (`selfhost/src/shaderir.sq`, from the typed tree) and would have to be written out as Siqod or SIR that `siq build` links into the program, which touches the lowering that another change is rewriting and has to build with the pinned seed; and the allocation of `FragIn` and its lists is the stage interface itself, which a compiled body does not remove unless `gpu.FragIn` changes. The closure path was made cheaper instead (the items above). Left open: a flat entry point for each stage, if a game needs the last fifth.


### 5.2c: `par_map` over short parts, and what idle pool threads do

Reported from the forge-like scene of 5.9g2c (the preparation of the primitives did not scale from 4 to 24 threads) and from a microbenchmark: `par_map` over about 23 parts of 0.1 ms often took on 8 threads what it took on one. `bench/parallel/short_parts.sq` and `short_parts.py` measure it: `par_map` over N parts of 20, 100 or 500 microseconds (a busy wait on the clock) at 1, 2, 4, 8 and 24 threads, called back to back (each run makes five calls and the first is dropped) and after 1 s and 3 s of sleep; for each call the time of the whole call, the time its first part waited to start, the last start, and how many parts started within 20 microseconds of the first (threads awake). Windows, 24 logical processors (12 cores), the machine at 1 to 20% load by other sessions during the runs (`(Get-CimInstance Win32_Processor).LoadPercentage` before and after each table); **before** is the pinned seed's compiler (the library at 7c18a7c), **after** the tree of this change built from the same seed; the two builds alternate in each round (`short_parts.py --siq before,after`), 20 runs, and the tables give the least and the median of all calls, in microseconds.

| parts x us, threads | before: least / median | after: least / median | ideal |
|---|---|---|---|
| 32 x 100, 8 | 443 / 1,622 | 418 / 424 | 400 |
| 16 x 100, 8 | 246 / 1,114 | 215 / 222 | 200 |
| 64 x 100, 8 | 882 / 6,410 | 816 / 825 | 800 |
| 16 x 500, 4 | 2,389 / 7,944 | 2,005 / 2,007 | 2,000 |
| 32 x 500, 8 | 2,527 / 14,977 | 2,016 / 2,024 | 2,000 |
| 8 x 20, 8 | 47 / 58 | 35 / 45 | 20 |
| 64 x 20, 8 | 230 / 467 | 177 / 186 | 160 |
| 32 x 100, 24 | 329 / 395 | 231 / 271 | 200 |
| 64 x 20, 24 | 197 / 392 | 125 / 197 | 60 |
| 64 x 100, 24 | 550 / 701 | 357 / 399 | 300 |
| 32 x 500, 24 | 1,520 / 3,013 | 1,026 / 1,069 | 1,000 |
| after 1 s idle, 32 x 100, 8 | 479 / 543 | 438 / 480 | 400 |
| after 1 s idle, 32 x 100, 24 | 454 / 1,062 | 280 / 351 | 200 |
| after 3 s idle, 32 x 100, 24 | 613 / 1,155 | 326 / 397 | 200 |

The table is of the build before the wake of two (below); the final build (with it) was measured again in the same way when the machine was at 60 to 93% load, and its least values are within 10% of the column: 423 (32 x 100, 8 threads), 217 (16 x 100, 8), 820 (64 x 100, 8), 236 (32 x 100, 24), 136 (64 x 20, 24), 361 (64 x 100, 24), 248 after 1 s of sleep and 271 after 3 s (32 x 100, 24); its medians are inflated by that load. One thread takes 3,202 (32 x 100), 1,282 (64 x 20) and 16,003 (32 x 500) in both. The scaling efficiency of the least (the time of one thread over threads times the time of the call): 32 x 100 on 8 / 24 threads 0.90 / 0.41 before, 0.96 / 0.58 after; 64 x 100 on 24 threads 0.48 before, 0.75 after (12 cores with two threads each: the second half of the 24 adds a fifth of a core each). **The median is the finding**: before, between a third and a half of the calls on 8 threads took what one or two threads take (64 x 100 on 8 threads: median 6,410, one thread 6,402; 32 x 500: 14,977 against a least of 2,527), so a program that took the least of a few calls saw the speed-up and one that took the median did not.

**Where the time went, with the measurement of each.**

1. **The pause phase of the idle loop (the cause of "8 threads as slow as one").** A thread that found nothing to do gave the processor away 64 times, then slept ten times 0.1 to 1 ms (`sys_pause`, a `Sleep`), and only then slept on the wake count (5.1c2). A call that began while the other threads were in those ten sleeps was done by the thread that made it: `Sleep` is rounded to the timer tick, 15.6 ms here (a loop of 200 `time.sleep(10 ms)` takes 3.4 s), so the ten sleeps kept a thread deaf to work for tens of milliseconds after every gap of the program longer than a few microseconds. With the pause phase taken out (the first change tried; nothing else was changed for that measurement) the 40 back-to-back calls of 32 x 100 on 8 threads took 440 to 515 microseconds in 40 of 40, where about 15 of 40 had taken 3.2 ms.
2. **Idle threads against the scheduler's lock.** The 64 looks of an idle thread each took the scheduler's word, so with 24 threads 23 of them kept the one thread that had work from getting it: with the pause phase out and nothing else, 8 parts of 20 us on 24 threads took 256 us (53 on 8 threads). An idle thread now reads the wake count (`sys_wake_gen`, a plain load) and takes the scheduler only when it changed: 48 us (the least of 20 runs; 59 before).
3. **A part is four rounds of the scheduler.** Starting a task, taking it, storing its result and ending it each take the word, one structure that every thread moves between cores: 64 empty parts take 4 microseconds on one thread, 18 on two, 28 on four, 75 on eight and 300 on 24 (about 4.7 us a part, serial). That is the ceiling of parts shorter than about 5 us times the threads (100 us on 24 threads): 64 x 20 us on 24 threads took 300 us in a first build with the pause phase out, 125 now. `par_map`, `par_filter` and `par_reduce` do not make a task for each part any more: `task.sys_par_parts` starts at most one task per thread, and each takes the next part from an `Atomic` counter until none is left; the results of the parts are put in order by their numbers. One thread (`SIQ_THREADS=1`, the interpreter) makes a task for each part as before. A prototype in a program of its own (`spawn` and `Atomic.add`) measured it first: 64 x 20 us on 24 threads 127 to 162 against 251 to 388; the other rows within 5%.
4. **Not measured as causes**: the latency of the wake itself (the first part starts 12 to 40 us after the call, after any idleness), the allocation of the closures of the parts, the chunking (four parts per thread and one element per part for lists up to that, unchanged), and the reference counts of shared objects (the parts of the benchmark read and write numbers only; they were the large finding of 5.9g2c and may be part of why the forge scene still scales less than the machine allows).

**The forge-like scene** (`compiler/tests/gpu/src/time_main.sq`, median of 9 scenes, three rounds, before and after interleaved, the machine at 96 to 100% load by other sessions, so read the shape and not the milliseconds; one thread 133 ms is twice what 5.9g2c measured on a quiet machine; measured with the build of the first change, the pause phase out and the counter for parts, before the spin was bounded by time): 4 threads 60 to 71 before, 51 to 53 after; 8 threads 55 to 60 before, 38 to 41 after; 24 threads 49 to 56 before, 31 to 34 after; one thread 132 to 135 in both.

**What an idle thread does now, and what it costs.** It reads the wake count (`sys_wake_gen`) up to `task.SPIN` (100) times, giving the processor away between the reads, then sleeps on it (`WaitOnAddress`, a futex, `__ulock_wait`) until whoever makes a task ready (two sleepers, and each that takes a task wakes two more, see Linux below), the end of the last running step or the end of the program (every sleeper) wakes it (`sys_put`). The spin is by count and not by the clock: a version that stopped after 100 microseconds by `task.sys_now` made every `freestanding` program refuse the scheduler (`has no operating system`: the scheduler's code is in them, and a clock read is a system call there; 6 of the suite's tests failed), and measured the same on Windows (the gap sweep, 24 threads, 32 x 100 us: 252 to 264 against 283 to 287 microseconds median after a 10 us gap, equal after 100 us and more). **A program that sleeps or whose window is paused costs nothing**: 10 s after a `par_map`, 0.00 to 0.22 s of CPU on 8 and on 24 threads in both builds, the median 0.00 (4 runs each, `GetProcessTimes`; 0.00 to 0.03 s was recorded for 5.2). **A frame loop that calls `par_map` each frame costs more than before on many threads**, because every call wakes the 23 sleepers (the old pause phase had them deaf, which is the bug above) and they find nothing to do when the call is small: 200 frames of a `par_map` over 64 trivial elements and a 10 ms sleep (3.4 s) used a median of 0.05 to 0.06 s of CPU on 8 threads and 0.08 to 0.34 s on 24 before, 0.03 to 0.11 and 0.59 to 0.61 s after (8 rounds in each of two batches, the spread of the machine's load is as large as the difference on 8 threads): about 0.3 and 2.5 ms of CPU a frame. A build with no spin at all used 0.06 and 0.70 s, so the spin is a small part of it and the wake of everyone the rest. A frame whose parallel work takes milliseconds does not notice; a frame loop of tiny `par_map`s on 24 threads does (25% of a core at 100 frames a second).

**Linux and macOS.** Linux (a futex, `FUTEX_WAIT_PRIVATE` on the wake count; x86-64, and through the shim AArch64 and RISC-V, which keeps the arguments of futex; run on x86-64 in WSL2 with 24 vCPUs, other work on the host) now sleeps idle threads too. 32 x 100 hot, alternating with the old build, three rounds, 10 calls each: 8 threads 511 to 614 before, 421 to 469 after (one call 678); 24 threads 269 to 455 before, 248 to 265 after in most calls (some at 345 to 575 while the Windows suite ran on the same host); after 1 s of sleep, 8 threads 847 to 1,082 before and 449 to 561 after, 24 threads 534 to 767 before and 306 to 567 after (most 330 to 415); one thread 3,220 to 3,290 in both. Ten seconds asleep after a `par_map` used 0.57 s of CPU on 8 threads and 1.82 s on 24 before (the polling), 0.01 and 0.25 s after. 150 runs of a pool program under `--check-leaks` (300 scopes with a task and a join and 300 `task.sleep(1)` on 8 threads, output piped) ended without a leak. **What the first version did on 24 threads of this VM**: the call took 5.0 to 7.0 ms (a constant) in most processes, 15 to 25 times the old build, with 23 threads awake and the parts starting late (median start 736 us). Not the spin (the count, the clock, none at all: 6.5 ms), not the scheduler's word (waiting for it with a 20 us `nanosleep` instead of `sched_yield`: the same), but the wake: one futex call that wakes 23 sleepers takes the thread that makes it milliseconds on this VM (every sleeper is an interprocessor interrupt to a halted vCPU), and the main thread makes it at the end of the call as well. Waking two sleepers in a put (`FUTEX_WAKE` of 2) made the same call 255 microseconds: each thread that takes a task and leaves more ready wakes two more, so the wakes are made by many threads at once. The scheduler now does that (`task.sys_wake_idle(all)`): everyone is woken for the end of the last running step, the end of the program and tasks that only some threads may take (task 0, the plain tasks of a program without a pool), two for tasks that any thread may take; Windows and the Mac do not change (the same table, within the noise: a wake there is cheap). macOS (`__ulock_wait` and `__ulock_wake`, the code of the attempt of 5.2 that was taken out because 5 to 35 of 100 runs of a pool program ended with `memory leaked`): the same 150 runs under `--check-leaks`, 0 leaks, and 0 of 50 with the build of the old seed, which polls. That the scheduler race of 4379ea2 (the closures a spawner still held) was the cause of the old leaks is the likely reading of 0 against 5 to 35, not something that was shown (the old code was not run again). On a quiet Mac (load 1.6 on 8 cores, 4 performance and 4 efficiency) 32 x 100 hot on 8 threads takes 430 microseconds against 510 before, on 4 threads 810 against 860, on 2 threads 1,615 in both (measured before the wake of two); at the load of 90 to 380 the Mac had at the start of the runs 8 threads gave 1.1 to 3.2 ms in both builds, which says nothing about either.

**Open.** A frame loop of tiny `par_map`s on 24 threads still costs the CPU of waking threads that find nothing (the wake of two spreads it, it does not remove it: a part that is one element of a few instructions does not need 24 threads, and the library does not know that); with 24 threads the sleepers come up over 100 to 150 microseconds, so 32 parts of 100 us after a second of sleep take 280 us where 200 would be ideal; the scheduler stays one lock for the plain tasks (5.1c1: per-thread queues and stealing), whose ceiling is about 5 us a task with many threads; Android and the iOS app still poll (the idle threads look after pauses of a millisecond and more; the iOS app is the macOS program and does not import the private `__ulock_wait`); the 24-thread behaviour was seen on one VM only and not on bare metal Linux.

### 5.11i: the art pipeline in a window, at the display's rate

`examples/art/village_win` (the sprite compositor of A7, the deferred light of A8 with the sun, shadows, the forge's fire, rain and the look, and the window of 5.6h1) runs a scripted 600-frame walk (`--auto --frames 600`, the hour, the weather, the forge and the look change by the frame number) and prints what the program read of the frame times through `window.frame_cpu_us()` and `window.frame_us()` and kept in a `time.FrameStats` (`siq topic window`): for each frame the *work* (from the start of the frame to the end of the callback: compose, light on all cores, the readout glyphs, `put_pixels`; before the wait for the display) and the *frame* (start to start, which is the display's interval when the work fits). Windows 11, the 12-core 24-thread Ryzen 9 5900X (other sessions may have been running), GTX 1050 Ti (not used: this is the CPU renderer), a 60 Hz display (`DwmFlush`), native build, all threads, hidden windows (a visible window gave the same within 0.5 ms of work: 3.1, 7.8 and 10.7 ms for rows 1, 3 and 4, 5.5 ms for row 2); milliseconds, median (95th percentile) over the 599 frames after the first. `640 x 360` and `1280 x 720` are the window's surface; the window is not at 1:1 on this machine (the display is at 300% and the window is DPI-aware, `--verify` says so), so the system stretches the surface to the client area and that cost is in the work.

| window | art frame, zoom | work, median (p95) | work, worst | frame, median (p95) | frame, worst |
|---|---|---|---|---|---|
| 640 x 360 | 320 x 180 (pixel), zoom 2 | 3.0 (3.7) | 5.6 | 16.7 (16.7) | 17.3 |
| 1280 x 720 | 320 x 180 (pixel), zoom 4 | 5.1 (6.5) | 7.9 | 16.7 (16.8) | 17.3 |
| 640 x 360 | 640 x 360 (`--fine`, finer village), zoom 1 | 8.3 (11.4) | 13.1 | 16.7 (16.8) | 24.4 |
| 1280 x 720 | 640 x 360 (`--fine`), zoom 2 | 10.3 (12.7) | 14.9 | 16.7 (16.8) | 26.5 |

The run draws the same three villagers for each size; the pixel art frame has 16 pixels a metre and the `--fine` one 32 (a walker 56 pixels tall). The work includes the clock and (with `--hud`) the frame-time readout drawn with `std.glyph` and the `put_pixels` of the picture; it was not split further. Every size makes the display's rate (60 frames a second, the median frame 16.7 ms, 95th percentile at most 0.1 ms over) with the work at 18% to 62% of the interval. The worst frames of the `--fine` rows (24 to 33 ms over several runs) are slipped refreshes: the work of the worst frame was at most 16 ms, so the loop's wait missed a refresh; the cause (the first frames of a run, a pool wake-up, the compositor) was not determined, and how many frames slipped was not counted (the 95th percentile is within 0.4 ms of the interval, so under 5% of them). They are what to watch if a program needs a steady 60 Hz, and `window.frame_us()` shows them to the program. On one thread (`SIQ_THREADS=1`) the same frames take 21 ms of work at 640 x 360 (pixel art, 37 frames a second: the display is missed) and 22.5 ms at 1280 x 720 (pixel art; 34 frames a second); the finer village on one thread takes 83 ms at 1280 x 720 (12 frames a second). The lighting is the part that uses the cores: on 24 threads the light pass (`std.light`, line 1 of the program's output) takes 2.5 to 3.2 ms for the 320 x 180 art frame (output 640 x 360 and 1280 x 720) and 6.8 to 7.2 ms for the real 640 x 360 art frame of `--fine`, with rain, snow, the forge's fire and both looks in the script, so A8's budget of 4 ms for the deferred light at 640 x 360 is met for the upscaled pixel look and not for the 640 x 360 art frame with this scene's lights. A program that wants 60 Hz on a machine with few cores has to choose the smaller frame, which is what `--zoom` and `--fine` are for.

The state of the script is the same on every run: the line `state: 600 frames, 640 x 360, villager 2.75 4.35 dir 0, 10.0 s, crc 4194800124` is printed by every run of that size on that script, hidden or visible, with or without the readout (the CRC is of the picture before the readout is drawn; the rules run in steps of 1/60 s from a `time.Stepper` fed exactly one step a frame by `--auto`). The test `the_village_window_demo_checks_and_runs_hidden` in `compiler/tests/art.rs` runs it three times and compares; where there is no desktop the program prints `no window` and the test passes with that. What is not measured: a display of 120 Hz or more (the loop's timer fallback is fixed at 60 a second, `frame_pace` in `std.window`; `DwmFlush` follows the compositor), the latency from a key to the picture, and the GPU path of A9 (the same scene through `std.vulkan` is 5.9g3 and its own section).

**After 5.6h1: the 1:1 surface (2026-11-27).** The table above is for a surface the system stretched (the display is at 300%: a 640 x 360 surface was shown over 1920 x 1080 device pixels). `village_win` now makes the client area exactly the picture's size in device pixels (`window.set_client_size`, `window.follow_client_size(true)`; `--zoom N` is N device pixels to an art pixel, with none a window gets 3 times the display's scale and `--auto` stays 3), so nothing is stretched and `--verify` says `the system's picture matches the surface` (visible window, `PrintWindow` equal to the surface; before: `the window is not at 1:1`). The state line and its CRC are the same as before on every size (`960 x 540 ... crc 4198753984` for 40 frames at the default zoom; the script and the picture are unchanged). Measured back to back with the old build (a copy of the program from before this change, same compiler, hidden windows, 600 frames, three runs of each, 24 threads, 60 Hz, nothing else running); work in ms, median (95th percentile), the three runs' range for the median:

| size | art frame | before (stretched) | after (1:1) | after: light, compose, rest (one run) |
|---|---|---|---|---|
| 640 x 360 | 320 x 180, zoom 2 | 4.4 to 4.6 (5.6 to 5.7) | 3.1 (3.8 to 4.0) | 2.46, 0.23, 0.5 |
| 1280 x 720 | 320 x 180, zoom 4 | 5.5 to 6.6 (7.1 to 8.3) | 5.3 to 5.5 (6.4 to 7.5) | 3.1, 0.23, 2.0 |
| 640 x 360 | 640 x 360 `--fine`, zoom 1 | 8.2 to 8.8 (10.1 to 12.0) | 8.3 to 8.5 (11.4 to 12.2) | 6.82, 0.78, 0.5 |
| 1280 x 720 | 640 x 360 `--fine`, zoom 2 | 11.2 (13.8 to 14.3) | 11.2 to 12.0 (13.7 to 15.3) | 8.29, 0.80, 2.3 |

The frame is 16.7 ms (95th percentile at most 17.0) at every size both ways, 59 to 60 frames a second; the worst frames of the `--fine` rows (27 to 33 ms, a refresh that slipped) are the same before and after, so the slipped refreshes are not the stretch's doing. A visible window gives the same within 0.3 ms (3.3, 5.5, 8.3 and 11.7 ms). **The surface did not change the work**: the three larger rows are equal within the spread between runs, and the one that moved (640 x 360 pixel, 4.5 to 3.1 ms) is not safely the surface's: the 5.11i run of the stretched surface above measured 3.0 ms for it, so the machine's state in between explains as much as the stretch; the work, as the window measures it, ends with the callback, and what the system does with the surface afterwards is not in it. **A8's 4 ms light budget at 640 x 360 is met** for the pixel look (light pass 2.46 ms for a 320 x 180 art frame shown at 640 x 360, 3.1 ms at 1280 x 720; with the compositor 0.23 ms and the rest the whole work is 3.1 ms) **and is not met** for a real 640 x 360 art frame (`--fine`): its light pass is 6.8 ms (8.3 ms with the picture at 1280 x 720), 1.7 times the budget, with the scene's rain, fire and the look. The time goes to the light pass in every row (58 to 84% of the work: 2.46 of 3.1, 6.82 of 8.12 ms at 640 x 360; 3.1 of 5.3 and 8.29 of 11.4 ms at 1280 x 720; this is the program's own timing of `light.render`, not a profile of its stages), the compositor is 0.2 to 0.8 ms, and the rest (the clock drawn with `std.glyph`, the canvas, the CRC at the last frame, `put_pixels`) is 0.5 ms at 640 x 360 and 2.0 to 2.3 ms at 1280 x 720, which grows with the picture's pixels (not split further). To bring the `--fine` light under 4 ms the light pass itself must get cheaper (`siq art bench` times it as the stage `light pass`); more threads do not exist on this machine. Where the pass spends its time, and what was tried, is in the section after this one.

### 5.11h and 5.11i again: where the 640 x 360 light pass goes, and what bounds it (2026-11-27)

The window's light pass for the real 640 x 360 art frame (`village_win --fine`) is 6.8 ms on 24 threads against A8's 4 ms. This round looked for what costs what, tried the byte-identical changes the profile suggested, and **changed nothing in `std.light`: none of them moved the frame time by more than the noise, and the budget is not met.** What follows is the measurement, the list of what was tried, and what bounds the pass.

**Method.** The machine is the 12-core 24-thread Ryzen 9 5900X of the sections above, native Windows, `Win32_Processor.LoadPercentage` 2 to 17% in the sittings that give the headline numbers. Other sessions' work on this machine slows a run by up to 70% for a second or two at a time, and for a while that looked like cliffs in the generated code (a condition added to an `if` that is never true "made a frame 70% slower" and the same source was fast the next minute); every number below is the minimum over several processes, or a mean of per-frame minimums, with the builds compared interleaved. The tools are scratch copies of `examples/art/village_frame` (the `lightbench` of 5.11h, a mix of the 600 frames of the window's `--auto` script rendered back to back, and cells with parts of `light.pixel` switched off by a scene seed in a scratch copy of the library); none of it is committed. The *script mix* is every tenth frame of the script (60 frames: the hour runs 8 to 128, rain, snow, the forge on two frames of three, the look changes every 25 frames), each rendered at 640 x 360 by `light.render` (best of 4) or `render_serial` (best of 3).

**The pass in numbers** (milliseconds, 640 x 360, 230,400 pixels):

| | |
|---|---|
| script mix, one thread | 85 to 95 (about 390 ns a pixel) |
| script mix, 8 / 12 / 24 threads | 11.8 / 7.5 to 7.7 / 6.5 |
| the same in the window (`--fine --auto`, 600 frames), 8 / 24 threads | 19.0 / 9.8 (its village is heavier: sampled frames take 110 ms on one thread and 9.0 to 9.6 on 24) |
| pixel look, dusk with the forge, one thread, then 4 / 8 / 12 / 16 / 24 threads | 61, then 16.7 / 8.9 / 6.55 / 6.17 / 5.74 (speed-up 3.7 / 6.9 / 9.3 / 9.9 / 10.6) |
| a constant pixel (the floor: prepare, the bands' copies, `par_map`, the join) | 1.6 on one thread, 0.5 on 24 |
| to the end of the normal's decode, to the world position, with no shadow, lamp, weather or look | 9.8, 11.9, 19.0 (noon, pixel look, one thread) |

A pause of 8 ms between frames (none, a sleep, a busy wait: 6.7, 6.8, 6.7 ms on 24 threads, one run each) does not change the 24-thread time, so the wake-up of the pool is not what the window pays; at 8 threads it adds 1 to 3 ms (10.3, 13.4, 11.5). Rendering the same frame twice in a row in the window gives 9.8 and 10.2 ms, so the window's 9.8 ms against the 6.5 ms of the mix is the content of its frames (20% more work on one thread) and a scaling of 12 against 14 times, not a cold start.

**What each stage costs** (one thread, milliseconds saved by switching the stage off in a scratch copy, minimum of 3 processes of 6 runs; the stages do not add up to the frame, a frame always has the floor above and the parts overlap in the processor):

| 640 x 360, one thread | frame | sun's shadow march | palette vote | cloud shadows | puddles and wet ground | rain streaks | wet highlight | fog | outline rim | lamp's shadows |
|---|---|---|---|---|---|---|---|---|---|---|
| pixel look, noon | 46 | 12.9 | 1.9 | 0 | 0 | 0 | 0 | 0 | 2.5 | 0 |
| pixel look, dusk, forge | 60 | 13.2 | 12.8 | 0 | 0 | 0 | 0 | 0 | 2.4 | 1.0 |
| pixel look, rain, forge | 98 | 13.4 | 13.9 | 10.1 | 14.5 (wet in all 15.3) | 3.9 | 3.8 | 1.9 | 3.6 | 3.4 |
| gouache, noon | 53 | 13.3 | | | | | | | | |
| gouache, dusk, forge | 58 | 11.6 | | | | | | | | |
| gouache, rain, forge | 93 | 13.8 | | 9.5 | 8.0 (wet in all 16.8) | | 3.1 | 2.4 | | 1.9 |

(Empty cells are stages that save under 1 ms or were disturbed by a load burst in the sitting and are not given. The look pass as a whole, from a frame lit with `art.flat()`: about 15 ms for the pixel look and 24 ms for gouache at noon.) The one stage that is the same everywhere is the sun's march, 11.6 to 13.8 ms: 14 samples for each of the 230,400 pixels at about 4 ns, integers already. Nothing else is above 15 ms, and removing the march altogether would leave noon at 33 ms on one thread (3.1 ms on 24 threads at the best scaling seen) but dusk at 47 ms and rain at 84 ms (4.4 and 7.9 ms).

**What was tried, each against the build before it, with the hashes of every lit cell (`lighthash`, `lighthash checker`) equal:**

| change | result | kept |
|---|---|---|
| the depth plane passed to `pixel` as a parameter and not read through the band's `Strip` (a shared object: every `bd.dep` takes a count) | 24 threads, six cells: equal within 0.4 ms; one thread 0 to +4% | no |
| `@inline` on `light.mix`, `clampf`, `luma`, `ihash`, `jit`, `pack`, `art.byte`, `vec.smoothstep` (`light.pixel` has over 1,500 instructions, so `opt.sq` inlines nothing into it unless marked: 12 calls of `light.mix` and 11 of `clampf` stay calls in the optimized SIR) | one thread, six cells, minimum of 3: -1.5 to -5.7% in one run, -3.6 to +2.6% for the build that has private `@inline` copies of `byte` and `smoothstep` instead; script mix on 24 threads 6.43 to 6.65 against 6.52 and 6.54 | no |
| `u`, `v` and the first two terms of the world position once per column and row (two divisions and six multiplications less for every pixel, the same sums in the same order) | pixel look, noon / dusk / rain, one thread: 45.4 / 58.8 / 94.5 against 44.0 / 59.2 / 95.7 ms for the same build without it: none | no |
| the vote's cache from 1,024 to 4,096 slots | 45.5 / 59.5 / 95.7 against 44.9 / 60.0 / 97.4: none | no |
| bands of 4 or 2 rows on 24 threads (90 and 180 bands) | script mix 6.3 to 6.6 against 6.4 to 7.0 for 8 rows: inside the noise | no |

A microbenchmark of a loop that reads `p.m.a[i]` through two struct fields against `a[i]` of a local `Buf` takes 2.8 ns either way (also built with the inliner off), so the counts on objects only one thread reaches cost nothing worth finding; it is the objects several threads share that cost (5.11h, 5.9g2c). What is left is the code the compiler makes for a function of this size, about 390 ns for each pixel. Three things in the compiler were read for it (not disassembled; there is no disassembler here) and none of them is changed from the library: `opt.sq` puts nothing into a function over 1,500 instructions unless the callee is marked `@inline`; `codegen.sq` `allocate` is a linear scan with one interval for each value, and a float that lives across any call is kept on the stack because every xmm register is caller-saved on x86-64; a `Buf` index is always checked (55 index operations in the optimized SIR of `light.pixel`).

**Levers that change the pixels (measured, not applied).** The existing opt-in `Scene.with_checker(true)` and fewer shadow samples, on the script mix on 24 / 8 threads: plain 6.5 / 12.0 ms; checker 4.8 / 7.3; 8 samples instead of 14 6.3 (24 threads only); checker with 8 samples 4.6 / 6.9; checker with 6 samples 4.6. They bring the 24-thread mix close to 4 ms but not under it, they change the picture (the checker's goldens exist since 5.11h; the other change would need its own), and a byte-identical change is what the task asked for.

**The bound.** 4 ms for the script mix needs, at the scaling measured for it (13.8, 11.8 and 7.6 times on 24, 12 and 8 threads), about 55 ms of one thread's work a frame on 24 threads where it is 85 to 95 (40% less), 47 ms on 12 threads and 30 ms on 8. Spread over a dozen stages of which the largest is a seventh of the frame, with the per-pixel code at about 390 ns, that is not within what source-level changes to `std.light` gave in five attempts, and the changes that would give it are in the compiler (registers for floats across calls, inlining into large functions, unchecked indices where a loop proves the bound, vector instructions for `F64` with integers), or are changes to the picture that need a Python mirror of `std.light`, which does not exist (the goldens of 5.11h are recorded from the library itself). **A8's 4 ms is therefore missed at 640 x 360 (`--fine`): 6.5 ms for the script mix on 24 threads, 9.8 ms in the window, 11.8 and 19 ms on 8 threads; it is met by the pixel look at 320 x 180 shown at 640 x 360 (2.5 ms).**

### 5.11h and 5.11i, what the compiler made of the light pass, and what was changed in it (2026-11-27)

The round before this one inferred, without a disassembler, that the 390 ns a pixel of `light.pixel` were the compiler's. **The disassembly confirms it, and shows that the biggest cost was one the inference did not name.** The x86-64 code of a Linux build with `-g` (symbols; `siq build X.sq --target linux -g`, then `objdump -d` in WSL `Ubuntu`: the Windows machine has no disassembler, and the code is the same one the Windows target emits apart from the calling convention) was read for `light.pixel` and for `bench/perf/lightlike.sq`, a program that has the shape of the pixel function (30 stages of `jit`, `smooth`, `mix`, `clampf` and a `pack` over a function of about 1,600 instructions, `Buf` reads at computed indices, floats live across the calls).

**What the code was** (static counts of `light.pixel` in `village_frame`, instructions in the function, before / after the changes below):

| | before | after |
|---|---|---|
| instructions | 4,481 | 3,914 |
| `call` | 76 | 44 |
| `movsd` between xmm registers | 1,337 | 0 |
| stores and loads of floats at `[rbp-x]` | 508 | 407 |
| `setcc` (a comparison made into a value) | 43 | 10 |

- **Nothing inlined into a function over 1,500 instructions** (`opt.sq`, `BIG`): 12 `mix` and 11 `clampf` stayed calls. Confirmed.
- **A float that lives across a call is on the stack** (`allocate`: every xmm register is caller-saved): about 400 `movsd [rbp-x]` remain in `light.pixel` after the changes, each one a store or a reload. Confirmed; not changed (below).
- **Every `Buf` index is checked** (`cmp [buf+8], idx` and `jae`, and a `jo` after every integer `+` and `*`): confirmed, not changed.
- **Every float operation went through xmm0 and xmm1**: `fbin` loaded both operands into xmm0 and xmm1, operated, and stored xmm0, so `d = x * y` was `movsd xmm0,x; movsd xmm1,y; mulsd xmm0,xmm1; movsd d,xmm0`, a constant was `mov rax,imm; movq xmm0,rax; movsd d,xmm0`, a conversion `cvtsi2sd` into xmm0 and a copy, and every `movsd` between registers merges into the destination's old value, so each copy waited for the last write of its register. The pixel function is a few thousand of these.
- **A float comparison was made into a value and then tested**: `ucomisd; seta; movzx; mov; test; jne`, where the integer comparisons already branched on the flags.
- A field load was `mov rcx,obj; mov rax,[rcx+off]; mov d,rax` and a widening integer conversion `mov rax,x; mov d,rax`.

**What was changed** (`selfhost/src/codegen.sq` for x86-64 only; AArch64 and RISC-V keep their code, they have other registers and flags; `selfhost/src/opt.sq` for every target):

1. `d = x op y` for `+ - * /` is computed in the result's register: `movaps d,x; op d,y` (`op d,y` alone when `d` is `x`'s), through xmm0 only when `d` is `y`'s register and not `x`'s (the order of the operands is kept: for two NaNs the result is the first operand's, so a commutative swap would change bits). `fload`, `fstore` and the register moves use `movaps` (the whole register) and a constant, `cvtsi2sd`, `sqrt` and the float-to-float conversions write the result's register.
2. `<`, `<=`, `>`, `>=` of floats that decide the branch at the end of their block branch on the flags of `ucomisd` (`a`, `ae` after `b > a`, `b >= a` turned around: an unordered result is false in each of them, so NaN takes the else edge as before); `==` and `!=` need two flags and stay values.
3. `x = field s.i` that takes no reference loads straight from the object's register into the result's, a widening integer conversion that cannot fail (`U8` to `Int`, `I32` to `Int`) is a move into the result's register.
4. **A function over 1,500 instructions takes the small helpers it calls** (`BIG_CALLEE` in `opt.sq`: a callee over 40 instructions still stays a call there, `@inline` as before; the eligibility rule of the other functions, 12 instructions or 40 in a loop, is the same; the growth cap of one and a half times and 40 instructions is unchanged). The reasoning of the old limit, that such functions are straight-line code that runs once, does not hold for the per-pixel function of a renderer, and the compile time did not move (the bootstrap of the compiler: 105 s before, 91 s after; the optimizer still converges: the second run changes nothing, `the_optimizer_converges`).

**Measured**, the build before and the build after back to back, same machine (12-core 24-thread Ryzen 9 5900X), minimum over several processes, quiet except for bursts of other sessions' work. `lighthash` gives the same hash for every lit cell, the window's CRC of the last picture is the same, `float_regs.sq` prints the same on the interpreter and natively.

| | before | after |
|---|---|---|
| `bench/perf/lightlike.sq`, ns a pixel (640 x 360, one thread) | 810 | 470 (-42%) |
| 640 x 360 gouache, noon, one thread / 24 threads, ms | 53.2 / 4.9 | 37.6 / 3.5 |
| dusk with the forge | 57.8 / 5.2 | 41.0 / 3.7 |
| rain with the forge | 92.0 / 7.9 | 58.3 / 5.5 |
| dusk, eight lamps | 69.7 / 6.2 | 50.1 / 4.6 |
| 320 x 180 pixel look, noon / dusk / rain, one thread | 12.7 / 16.6 / 26.2 | 9.4 / 11.9 / 17.7 |
| 320 x 180 gouache, noon / dusk / rain, one thread | 13.5 / 14.8 / 23.5 | 9.6 / 10.5 / 14.9 |
| `village_win --fine --auto --hidden --frames 600` (zoom 3), ms to light, 24 threads, three runs each | 9.89, 9.76, 9.78 | 7.92, 7.80, 7.83 |

The cells are those of `village_frame lightbench 8` (the script mix of 5.11h was a scratch tool and was not rebuilt: the mean of the four 640 x 360 cells is 68 ms on one thread before and 47 ms after, 6.0 and 4.4 ms on 24 threads). Of the codegen changes alone (before the inlining), `lightlike` went from 1,047 to 730 ns a pixel at 40 stages; the inlining then took it to 641.

**Where this leaves A8's 4 ms at 640 x 360 (`--fine`):** the noon cell is 3.5 ms on 24 threads (met), dusk with the forge 3.7 (met), rain 5.5 and eight lamps 4.6 (not met), and the window's light pass 7.8 ms (it has the rain, the fire and the looks of the script, and the compose and the upscale). Still above 4 ms for the heaviest cells and the window.

**Left in the compiler** (each a place where the disassembly shows cost; none was touched, they are bigger or riskier): floats live across the calls that remain are stored and reloaded (407 accesses at `[rbp-x]` in `light.pixel`; the allocator is a linear scan with one interval for a value, and a float that crosses any call is on the stack for its whole life, even when the call is on a rare path; a split interval or a callee-saved xmm convention for Siqod's own functions would fix it, and the Windows and System V conventions for foreign calls need care); `Buf` indices are checked and every integer `+` and `*` has a `jo` (the checks the optimizer can prove away in loops do not cover straight-line code in a function of this size); `art.byte` (25 instructions) and `vec.smoothstep` (27) are over the 12-instruction limit of the callees that are inlined outside loops, so they stay calls (`@inline` on them was measured before this round as -1.5 to -5.7%; not retried); constants are made with `mov rax,imm64; movq xmm,rax` at every use (a constant pool addressed from the instruction pointer would be one load); a float used as the second operand of an operation is loaded into xmm1 first when it is on the stack (`op xmm, [mem]` would do); `a == b` and `a != b` of floats make a value.

**Tests**: `compiler/tests/codegen_regs.rs` (the answers of `lib/float_regs.sq`, NaN and values live across calls included, the same on the interpreter and natively; and a count in the image of a Linux build of a program and of the same with two more copies of its functions: no added `ucomisd` followed by a `setcc`, no added register-to-register `movsd`; with the compiler before, the first count was 8 higher and the second many) and `opt.rs` `small_callees_are_inlined_into_big_functions` (a caller over 1,500 instructions loses its calls of `lerp` and `clampf` and keeps its call of a 60-instruction callee). `bench/perf/lightlike.sq` is the benchmark.

**A further round on the leftovers (2026-11-27)**: three of the six were done, measured one at a time against the build before (`lighthash`, `zoomhash`, the checker hashes and the window's CRC, 3162892118 over 120 frames, equal; the cells of 640 x 360 gouache, minimum of six runs, quiet machine):

1. **Float constants from a pool** (`runtime.pool_label`, emitted with the strings at the end of the code): a constant is `movsd xmm, [rip+x]` (zero: `xorps`) instead of `mov rax, imm64; movq xmm, rax`. 2. **A float on the stack as the second operand is read there** (`op xmm, [rbp-x]`, `x64.sse_sd_m`) instead of being loaded into xmm1 first. 3. **Straight-line float arithmetic of up to 40 instructions is inlined anywhere** (`float_leaf` and `SMALL_FLOAT` in `opt.sq`: only constants, operations and conversions, no loop, no call; `art.byte` has 25 and `vec.smoothstep` 27; the growth cap is unchanged).

| | before | after |
|---|---|---|
| noon / dusk / rain / eight lamps, one thread, ms | 37.5 / 41.0 / 58.6 / 50.5 | 36.6 / 39.6 / 57.1 / 49.3 (-2.3 to -3.5%) |
| the same on 24 threads, ms | 3.65 / 3.82 / 5.40 / 4.56 | 3.50 / 3.67 / 5.14 / 4.49 (-1.5 to -5%) |
| `bench/perf/lightlike.sq`, ns a pixel | 467 | 427 (-9%) |

Taken apart: 1 and 2 alone gave `lightlike` 467 to 400 ns (-14%) and nothing measurable on the light cells on one thread (38.3 against 38.0 ms at noon; 24 threads 4.3 to 3.7 in one run, within the noise of the shared machine); 3 on top gave the light cells -3 to -4% on one thread and made `lightlike` slower again (400 to 430 ns: its `byte` calls are inlined three times in a `pack` and the registers run out). So the pool and the memory operand are what the synthetic function shows and the inlining is what the real pass shows; the real pass is therefore dominated by something else (the bounds and overflow checks and the floats stored across calls, see below), and none of the three moves it much. Not done: the floats across calls (a split interval is an allocator change with a measured ceiling of the spill traffic, and the pass did not move when the constants and operand loads went), the checks in straight-line code, `==` of floats. **Tests**: `codegen_regs.rs` `float_constants_are_loaded_not_built` (a count of `mov rax, imm64` + `movq` in the image of a program and of the same with two more copies of the functions: 2 more with the old compiler, none with the new one) and `opt.rs` `float_arithmetic_leaves_are_inlined_up_to_forty_instructions` (fails on the old compiler).

### 5.11h, A8 at 8 threads: why a machine is 2 to 4 times slower than the 24-thread run, and what was changed (2026-11-28)

A8 wants `std.light` at 640 x 360 in 4 ms on 8 cores. The author of the game measured 10 to 17 ms; the 24-thread numbers of the sections above were 3.5 to 5.3. This round measured where the difference comes from before changing anything. Machine: native Windows, a 12-core 24-thread Ryzen 9 5900X, other sessions' work on it (`LoadPercentage` 10 to 94% during the runs: every number is the least over several processes, the worst is in brackets where it is given). `bench/art/light_threads.py` is the tool (it builds `examples/art/village_frame`, runs `village_frame lightbench REPS 2 -1 ZOOM MODE` for each thread count and, with `--mask`, pinned to logical processors); `lightbench` has the six set-ups now (noon, dusk with the forge, night, rain, snow, dusk with eight lamps) and the modes `par` (no one-thread render beside it), `into` and `gap`.

**Threads** (`SIQ_THREADS=n`, 640 x 360 gouache, zoom 1, the build before this round, least of 15 renders in the least of 3 processes, ms; the speed-up is of noon):

| set-up | 1 | 2 | 4 | 8 | 24 | 8 on 4 cores with 2 threads each (mask `0xFF`) |
|---|---|---|---|---|---|---|
| noon | 37.9 | 19.3 | 10.4 | 5.46 (6.68) | 4.50 | 9.45 |
| dusk with the forge | 41.5 | 20.8 | 11.3 | 5.94 | 4.53 | 9.83 |
| night | 43.0 | 21.8 | 11.7 | 6.13 | 4.90 | 10.14 |
| rain | 57.9 | 29.6 | 15.9 | 8.25 | 6.38 | 13.98 |
| snow | 47.6 | 24.6 | 13.1 | 6.86 | 5.59 | 11.73 |
| dusk, eight lamps | 51.4 | 25.7 | 13.9 | 7.37 | 5.86 | 11.79 |
| speed-up of noon | 1 | 1.97 | 3.66 | 6.9 | 8.4 | 4.0 |

**What the difference is.** (1) **Cores, not threads.** The scaling is good (87% of the ideal on 8 cores, 98% on 2 and 92% on 4), and a thread on a hyper-threaded core adds little: noon on four cores with one thread each is 10.3 to 10.5 ms, on the same four cores with two threads each 9.45 (+9%). A machine with four cores and eight threads, which many call "8 cores", runs this pass in 9.5 (noon) to 14 ms (rain), which is the 10 to 17 ms reported. The code is a long run of independent float and integer work that keeps one thread busy at roughly 3 instructions a cycle (an estimate from the counts below: there are no counters here), so the second thread of a core has little to fill. (2) **The window's frames are heavier than the cells and have a serial section.** `village_win --fine --auto --hidden --frames 600` (zoom 3, so the picture is 1920 x 1080, the script's rain, snow and fire, the villagers) reports the light pass at 16.3 ms with 8 threads on four cores, 12.8 on eight cores (`0x5555`), 11.9 on 8 threads unpinned and 9.2 on 24, with 1.0 ms of compose in each; the cells at zoom 1 are 9.5, 5.5 and 4.5. The part that does not scale is the join: the upscale by `zoom` and the new buffer, one thread, 2.4 to 3.0 ms at zoom 3 whatever the threads (a frame of nothing, `lightbench` on a scratch copy of the library whose pixel returns at once: 0.47 ms at zoom 1 and 3.0 at zoom 3 on 8 threads, 0.6 and 3.4 on 24). (3) **Not the cause**, each measured: the pool going to sleep between frames (an 8 ms sleep before each render: 5.35 to 5.8 ms against 5.47 to 5.49 without it: the wake of 5.2c is fast), band imbalance (bands of 6 and of 16 rows instead of 12, on 8 threads: 5.36 and 5.67 ms against 5.30, least of 3 runs; the work per band is balanced by the `spread` order, and the round before measured 4 and 2 rows on 24 threads), the per-band copies of the tables (`solo`: all of it costs 0.07 to 0.1 ms on one thread and 0.04 to 0.07 on eight; without it, with the tables shared by the bands, the frame takes 2 times as long on 8 threads and 4 on 24, the atomic counts of 5.9g2c), and a serial part in `prepare` (it is microseconds).

**What a fresh buffer costs.** `Buf.new(1920 * 1080)` of `U32` takes 1.4 ms (the system's zeroed pages, touched by one thread), a fill of it 1.85 ms (`bench` program of the round, 0.9 ns an element), and `light.render` makes the output of its join anew each frame. **Changed: `light.render_into(mut out, frame, cam, scene)`**, the same pixels written into a buffer the program keeps from frame to frame. The pixels are those of `render` (the test `render_into writes the pixels of render...` compares at zoom 1 and 3, twice into one buffer), and the golden frames, `lighthash`, `lighthash checker` and `zoomhash` are unchanged (`render` is the same code with the join split in two: `join_into` and `join_spread`). The gain is the 1.4 ms of the buffer and a little of the join: a frame of nothing 0.47 to 0.29 ms at zoom 1 and 3.0 to 1.5 at zoom 3 (8 threads); the lit cells, 8 threads, zoom 3, least of 4 processes: noon 7.63 to 6.34 ms, dusk 8.22 to 6.87, night 8.34 to 6.95, rain 10.51 to 9.13, snow 9.12 to 7.74, eight lamps 9.55 to 8.32 (-1.2 to -1.4 ms each); on four cores with two threads each (`0xFF`): noon 11.97 to 10.46, rain 16.57 to 15.02, eight lamps 14.16 to 12.89. At zoom 1 it saves the 0.18 ms.

**What the pixel costs, and why nothing moved the 8-thread numbers at zoom 1.** The disassembly of the march (`light.shadow`, a Linux `-g` build read in WSL) is 55 instructions for each sample on the path where nothing blocks: eleven of them `jo` after an integer `+`, `-` or `*`, ten loads of a loop value from the stack, four compares for the screen's bounds and one for the plane's. A pixel is perhaps 2,500 instructions at noon (an estimate) and the 14 samples are a third of the time (13 ms of the 37), the rest is a flat run: no stage above a seventh of it (the table of the round before). Tried, each against the build before with `lighthash`, `lighthash checker` and `zoomhash` equal, minimum of several processes: (a) **the normal's decode as a pass over the row** into a buffer of floats (the sqrt and the division of 230,400 pixels in a tight loop instead of in the long function): noon 36.9 to 36.4 ms, no change; (b) **the march with a prefilter** (a sample can only block above a depth worked out once for the ray: `d <= threshold` skips the depth arithmetic) **and `wrap_add`/`wrap_mul` for the position** (no `jo`): one thread, 5 rounds, noon / dusk / night / rain / snow / eight lamps 36.6 / 39.7 / 41.2 / 57.2 / 46.0 / 49.8 against 36.0 / 41.6 / 41.2 / 58.5 / 45.3 / 51.5 ms: nothing outside the noise, kept out; (c) **the upscale in the band tasks** (each returning its band at the zoom, the join only copying): zoom 3 on 8 threads 8.15 to 8.27 ms against 7.5 to 7.8, slower, the per-band blocks are `VirtualAlloc`ed and the output block still is; (d) **bands of 4, 6 and 8 rows**: no change (above). **What would move the 8-thread numbers, estimated and not done:** each of the three open items of the compiler (floats kept in registers across calls: about 8% of the instructions of a pixel are stack traffic of floats; the overflow checks of `+ - *` that a range of the operands proves away, 3 to 5%; the bounds of the `Buf` indices, 4%) is a few percent of the frame by the counts above, about 10 to 15% together, and the code then still needs 25 to 50% less work on eight cores to be at 4 ms. The changes that give that change the picture (fewer samples, a shadow for every second pixel, the checker look which exists: dusk 7.3 against 11.8 on the script mix on 8 threads) or keep state between frames (the shadow of the sun for a still sun and a depth plane that changes in small places is the pass's one third and is the same bytes frame to frame), neither of which is a change to `light.pixel` that leaves the goldens as they are.

**Where this leaves A8** (640 x 360 gouache, zoom 1): on 24 threads noon and dusk with the forge are 3.5 and 3.7 ms in the quiet sittings of 5.11h (4.5 and 4.5 in this one, under load) and the other four 4.9 to 6.4; on 8 cores none of the six is at 4 ms (5.5 to 8.3 ms: 27% less work for noon, 52% less for rain would do it); on four cores with eight threads none is near (9.5 to 14 ms); the window at zoom 3 is 11.9 ms on 8 threads and 9.2 on 24 (`render_into` takes 1.2 to 1.4 ms off the cells at zoom 3; the window demo has not been changed to use it). A program that draws the lit frame at zoom 1 and scales it in the presenter has no 1.5 to 3 ms of upscale and fresh buffer.

### 5.11h, A8 at 8 threads: state kept between frames, `light.render_cached` (2026-11-29)

Round 2 of the budget (4 ms at 640 x 360 on 8 real cores). Round 1 left a gap of 27% (noon) to 52% (rain) of the work with nothing in `light.pixel` that moved it, and named the one thing that could: keeping from frame to frame what does not change. This is that, with the exactness the goldens ask for (the pixels of `render`, byte for byte, whatever the cache held).

**What is kept.** `pixel` is split in two halves that do the work of the one function in the same expressions and the same order (`pix_s` and `pix_d`, in `light.sq` after `join_spread`; `pixel` itself is not touched, so `render`, `render_serial` and `render_into` are the code and the speed they were). The **static half** is what does not depend on the time or on the colours of the sun, the sky and the lamps: the normal and the world place, the sun's `ndl * shadow` (the march of 14 samples, the third of the pixel), each lamp's share with its shadow (5 samples), the snow and puddle terms, the ambient factor, the gouache's brush and the edge rules (the outline of the pixel look). It is stored for each pixel as 4 to 12 floats (7 MB at noon, 9 MB at dusk with the forge, 22 MB with eight lamps, for 640 x 360) in a band's own buffer. The **dynamic half** is the rest: the colours of the lights, the cloud's shadow (it drifts with the time), the flicker, the snow's sparkle, the rain's streaks, the gouache's tones and the palette vote. `light.Cache` holds the last frame's seven planes (the buffers of the frame, not copies: a refcount), the scalars the pixels depended on (`sig_of`, the static ones in `ssig_of`, the palette in `psig_of`, the lamps' list), and for each band its pixels, its static half and its palette-vote cache. `light.render_cached(mut cache, mut out, frame, cam, scene)` then: compares the planes with the last frame's, exactly, 16 bytes at a time with `U8x16` (a table of the first and last column that differs in each row, for the six planes and for the depth), and gives each band to a task that decides: (1) the band **as it was**, if the scene's scalars, the lamps that reach it (colour too) and its columns' inputs are the same: its last pixels; (2) else **the dynamic half again** for the columns that need it (all of them when a colour, a cloud or a flicker moved, the columns of the change when only the planes did) and **the static half again** only for the columns whose planes, or whose depth along a shadow's ray, changed; (3) a band whose static inputs (camera, the sun's direction and shadow settings, snow, wet, the look's kind, a lamp's place) differ from the last frame's is lit by `band`, as `render_into` does, and stores nothing: a scene that changes every frame (the sun moved by `at_hour` at each call) pays a compare of the planes and nothing else; a band that is the same for two frames then makes its static half once (that frame costs about 25% more) and keeps it. The columns that a changed depth reaches are worked out with the geometry of the march: for the sun, a changed pixel `Q` is found from the pixels `Q - t * V` (`V` the ray's whole length, `t` up to 1.2: the march's steps and its jitter), a diagonal strip, for each changed row; for a lamp at `L`, from the pixels on the line from `L` through `Q`, beyond `Q` (the last fifth of the march, past `L`, too) and within the lamp's radius; the checker look's odd squares copy the pixel to their left, one more column. The state of the loop: `Cache` is a plain value, so `var cache` in the closure written as the argument of `window.frame_loop` works (`E0483` only stops closures that are kept), and a closure that is kept holds it in a `Shared` and takes it out for the frame (the test `render_cached works in a frame loop` has both).

**Exactness, tested.** `light_props.sq` (interpreter, in the suite of `art`): a walk of 36 steps, twice, over 48 x 32 and 40 x 24 frames, each step one or two random edits of seven kinds of patch of the frame (nearer and farther depth, nothing drawn, albedo, normal, ao, sky and emissive, ids), the hour, the weather (clear, rain, snow, clouds, wet with fog), lamps (added, recoloured, moved, removed), the look (flat, pixel, gouache), checker and zoom, the camera's scale, and `Cache.clear`; after each step `render_cached` equals `render_serial`; a test of a patch of depth at the top of the frame that shades pixels far below it; the frame loop in both forms. The tests found two real bugs (the checker toggled while the static half was kept; the copy-left column of the checker look at the edge of a recomputed span), and a native run (a scratch program made from the same code, `render_walk`) of 48 walks of 50 steps over frames of 160 x 96 and 203 x 117 and of 240 walks of 60 steps over 96 x 64 and 130 x 90 equals `render` at every step; `village_frame cachecheck [LOOK]` does the same on the village, still and walking, for every set-up (0 pixels differ in 14 and 14 cells at 320 x 180 and 640 x 360). `lighthash`, `lighthash checker` and `zoomhash` are unchanged, as are the golden frames.

**Before and after** (640 x 360, gouache, zoom 1, 8 threads on the 12-core machine, other sessions' work on it; `bench/art/light_threads.py --mode MODE --start S`, the median frame after the first of 40 renders, the least of 3 processes, ms; `moving at the fire` is the villager walking from 13 m of her round, which passes a metre from the forge's fire, `moving far` from 0 m, 13 m from it; `cold` is the cache emptied before each frame):

| set-up | `render_into` | cold | still | moving far | moving at the fire |
|---|---|---|---|---|---|
| noon | 5.04 | 5.15 | **0.21** | **0.86** | 0.91 |
| dusk with the forge | 5.59 | 5.69 | **2.32** | **2.90** | 6.60 |
| night with the forge | 5.79 | 5.88 | **2.32** | **2.91** | 6.57 |
| rain | 7.88 | 8.07 | **3.60** | 4.49 | 9.04 |
| snow | 6.14 | 6.26 | **3.15** | **3.83** | **3.89** |
| dusk, eight lamps | 6.92 | 7.04 | **2.75** | **3.85** | 8.37 |

On four cores with two threads each (mask `0xFF`, the "8 cores" of a laptop):

| set-up | `render_into` | cold | still | moving far | moving at the fire |
|---|---|---|---|---|---|
| noon | 8.93 | 9.39 | **0.28** | **0.90** | **0.85** |
| dusk with the forge | 9.53 | 9.60 | **3.56** | 4.47 | 8.99 |
| night with the forge | 9.90 | 10.19 | **3.52** | 4.24 | 9.37 |
| rain | 13.71 | 13.86 | 5.73 | 7.29 | 13.44 |
| snow | 11.14 | 12.54 | 4.95 | 6.08 | 5.58 |
| dusk, eight lamps | 11.50 | 11.75 | 4.12 | 5.64 | 11.64 |

Bold is under 4 ms. The worst of the three processes is within 6% of the least in most cells (the others: still snow 4.22, cold rain 10.99, cold snow 10.51, moving eight lamps at the fire 10.20: another program's work on the machine); `lightbench` also prints the worst frame of a run, 7 to 12 ms: the first frame after a change makes the static half. **What this says.** (1) **With a still camera, a still sun and fixed lamps, A8's 4 ms is met on 8 cores for all six set-ups** (0.2 ms to 3.6 ms), with the fire flickering and the clouds and rain moving, and on four cores with two threads for noon, dusk and night (and eight lamps at 4.1). (2) **With a villager walking away from the lamps it is met for five of the six** (rain, whose clouds and streaks make the dynamic half the larger share, is 4.5). (3) **The worst case is unchanged from round 1, plus 2%**: a cache that is cold, or that never hits because the camera or the sun moves in every frame, costs the 5.0 to 8.1 ms of `render_into` and the compare of the planes (0.1 ms; `cold` above); the cache never makes that case worse than that by more than the 25% of the one frame that makes a static half, and a band that is not the same twice does not make one. (4) **A sprite next to a lamp, or in a long shadow, costs more than not caching** (6.6 to 9.0 ms against 5.6 to 7.9 with the walker at the fire): the pixels from which the lamp's rays cross the sprite's old and new places are a wedge that fills most of a band's columns, the static half of each is made again, and the split costs 25% over the one function. A refresh of only the shadows of those pixels (the march and the geometry of a lamp's share, not the brush or the albedo) would be the next step; it is not done. (5) **At zoom 3** (the window's 1920 x 1080) the join, which is not cached, is 1.4 ms: still noon 1.55, dusk 3.63, rain 4.88, snow 4.45, eight lamps 4.05, against 6.4, 7.0, 9.2, 7.5, 8.3 for `render_into`; a program that presents at zoom 1 and scales in the presenter has none of it. (6) **Hours**: `at_hour` moves the sun at every call, so a program that moves the hour every frame has a cold cache; one that rounds the hour to a minute (or to the 16th of an hour) has the sun fixed for the minute, and the static half is made again once.

**Tried first, not kept.** (a) **An early out of the sun's shadow** (the depth plane in tiles of 8 x 8 with the greatest depth and the least that is drawn, so that a receiver tile whose rays cannot meet anything above the ray's depth plus the bias takes 1.0 without the march; byte-identical, the hashes equal): no tile is clear on the village, because the ground rises by more than the bias (0.05 m) within the 8 rows of a tile, so that the receivers' own tile fails the test. One thread noon 36.3 to 38.9 ms (the two passes of tiles), 8 threads 5.4 to 5.7. (b) **The memory of the shadows inside `pixel`** (a parameter for the cache, checks of a flag around the march, writes of the result): the uncached frame 5.04 to 6.1 ms; five unused parameters alone made it 5.66: `pixel` is at the size where one more value live across a call tips the allocator (the "cliffs" of 5.11h); with the memory carried in the buffer `pixel` already has, and the flag read from its length, 5.10 (+1.4%); and then the cache's own two-halves design replaced all of it and `pixel` went back to the one of round 1 (the `rained` and `empty_px` it calls were moved out of it: 5.03 / 5.03). (c) **`@inline` on `ramp_part`** (the one call left in the gouache look that the profile shows, 8% of its samples): no change in `still` or in `render_into`.

**The compiler items of the task** (floats kept in registers across calls, bounds and overflow checks proven away or hoisted, `==` and `!=` of floats as values): **not started**. The reasoning, with the profile of this round (`siq profile`, `lightbench ... still`): the samples of a cached `still` run (the run is a third lighting and the rest baking the village) are in `pix_d` (6% self, 30% with what it calls), `ramp_part` 8%, `vnoise` 5%, `cloud_cover` 2%, `ihash` 2% and the diff of the planes 4%: a flat run again, no function above a tenth of the lighting; `x64.sq` gives xmm registers to no value that lives across a call (AArch64 has d8 to d15 for them), and a callee-saved set for xmm on x86-64 means a calling convention that Windows has (xmm6 to xmm15) and the System V one does not, which is a change in the allocator, the prologues, the FFI and runtime entries, that has to be proved byte-identical on every target by the differential tests; the estimate of round 1 (10 to 15% of the cold frame, 3 to 5% for the overflow checks) is the size of the gain, and the cached half of the work does not need it for 4 ms. It stays open (item 5.11h).

### 5.9g3: frame times on Vulkan

`examples/vulkan_cube` draws a lit, textured cube (36 indices, one draw) and 64 of them in one instanced draw (matrices, normal matrices and tints in storage buffers read through `instance_index`, a texture, a depth buffer; the camera sways, so the 64 matrices are written every frame) straight into the swap chain (`begin_frame`, `end_frame`, two frames in flight, a buffer for each slot) and into a picture of its own (`render`, which submits and waits for the fence). `cube spv --bench 1000` opens a window, sets its client size to 1920 by 1080 (the program prints the size of the swap chain: 1920x1080, 3 images, `B8G8R8A8_UNORM`), makes the swap chain `IMMEDIATE` (no wait for the blank), and for each scene and target draws 60 frames to warm up and then 1000 timed ones, in batches of 20 (the window's loop waits for the display between batches, so the window keeps answering; the first frame of a batch counts from the start of the batch, not from that wait). The figure is the time from the end of one frame call to the end of the next, so with two frames in flight it is the cost of a frame in a steady stream (the larger of what the CPU and the GPU need), not the latency of one. Machine: NVIDIA GeForce GTX 1050 Ti, driver 581.57 (Vulkan 1.4), Windows 11, the display at 300%. Two runs, milliseconds (first run / second run); the last column is the GPU time of the pass from timestamps (`d.enable_timing`, `d.gpu_time_ns`: the top of the pipe at the start of the pass to the bottom at its end, a clear of colour and depth and the draws, for the frame that used the slot before, so it can include a wait for the swap chain image; the 2 ms or so of the slowest frames of the last two rows are the system's, not the card's):

| scene and target | mean | median | 95th percentile | slowest | in the frame call (CPU) | the pass on the GPU |
|---|---|---|---|---|---|---|
| 1 cube, swap chain | 0.204 / 0.205 | 0.212 / 0.212 | 0.256 / 0.249 | 0.465 / 0.568 | 0.153 / 0.153 | 0.091 / 0.091 |
| 64 cubes, swap chain | 0.296 / 0.296 | 0.296 / 0.294 | 0.382 / 0.392 | 0.672 / 0.620 | 0.284 / 0.284 | 0.062 / 0.062 |
| 1 cube, own picture, waited for | 0.205 / 0.202 | 0.198 / 0.195 | 0.233 / 0.235 | 2.160 / 2.167 | 0.204 / 0.202 | |
| 64 cubes, own picture, waited for | 0.316 / 0.316 | 0.309 / 0.306 | 0.369 / 0.372 | 2.716 / 2.227 | 0.316 / 0.316 | |

The same program before the timestamps were added gave means of 0.188 / 0.189 ms (cube) and 0.272 / 0.274 ms (64 cubes) into the swap chain and 0.188 and 0.285 ms into a picture of its own; the rows that take no timestamps moved by as much between the two sets of runs (0.185 to 0.205 and 0.28 to 0.316), so the spread from one set of runs to another is about 0.02 to 0.03 ms and the cost of the timestamps is within it. The program is the limit, not the card: the pass needs the GPU 0.06 to 0.09 ms and the frame takes 0.2 to 0.3 ms, so the frame is the CPU's (the call itself takes 0.15 and 0.28 ms); for the 64 cubes that is probably the 64 matrices multiplied in Siqod each frame, which was not measured by itself.

The pass takes the GPU 0.06 to 0.09 ms at this size for these scenes, so the card has most of the 8 ms to spare for them; what a scene with the forge's work costs it is measured in 5.9g3d below. The first frame of a run, and any frame that allocates (a resize makes a new swap chain, views and framebuffers), is slower than these. The `render` rows include making and destroying a render pass and a framebuffer in every call, which `end_frame` does not do (it makes them once for a swap chain). With the swap chain at `FIFO` (the example's default) a frame takes the refresh interval of the display, as for any program.

### 5.9g3d: the forge-like scene on Vulkan

The scene of `docs/gpu-design.md` section 4 (the one `gpu.soft` draws in 5.9g1b and 5.9g2: 5,992 surfels, a ground of 1,120 and twelve distance-field objects, drawn as strips of four vertices from a storage buffer, 64 instanced characters whose model matrices and tints are storage buffers read through `instance_index`, a shadow map from one directional light compared with a 2 by 2 filter, a lit picture) drawn by `std.vulkan` from the SPIR-V of the same shader functions (`compiler/tests/vulkan/src/forge.sq`, a copy in `examples/vulkan_cube/src`). `cube spv --forge 1000 [W H SM [apart]]` opens a window of that client size, makes the swap chain `IMMEDIATE` (3 images), and draws 60 warm-up frames and 1000 measured ones as the cube does (batches of 20, two frames in flight, a slot of buffers for each). A frame of the program is what a game would do: the 64 characters bob, so their 64 matrices are made in Siqod each frame and written to the buffer of the frame's slot (`write_host`), the shadow pass (`d.render`: depth only, its own render pass and framebuffer, submitted and waited for), then the lit pass straight into the swap chain (`begin_frame`, `end_frame`). Nothing is cached between frames that a moving scene would have to redo. The camera and the light are the scene's (the same projection at 16:9 at any size); the shadow map is the scene's 128 by 128 and, as the larger map a 1080p picture would use, 1024 by 1024. Machine as above (GTX 1050 Ti, driver 581.57, Windows 11, the display at 300%), with other sessions' builds and tests running on the same machine; two runs of 1000 frames, milliseconds (first run / second run):

| picture, shadow map | mean | median | 95th percentile | slowest | in the frame call (CPU) | the lit pass on the GPU | the shadow pass call |
|---|---|---|---|---|---|---|---|
| 1920x1080, 128x128 | 0.457 / 0.449 | 0.451 / 0.445 | 0.492 / 0.474 | 0.674 / 1.303 | 0.445 / 0.438 | 0.219 / 0.215 | 0.212 / 0.208 |
| 1920x1080, 1024x1024 | 0.519 / 0.518 | 0.515 / 0.514 | 0.554 / 0.548 | 0.769 / 0.918 | 0.507 / 0.507 | 0.218 / 0.218 | 0.275 / 0.274 |
| 640x360, 128x128 | 0.353 / 0.374 | 0.335 / 0.366 | 0.460 / 0.477 | 0.735 / 0.721 | 0.341 / 0.361 | 0.041 / 0.041 | 0.110 / 0.117 |
| 640x360, 512x512 | 0.365 / 0.378 | 0.347 / 0.370 | 0.457 / 0.477 | 0.654 / 0.649 | 0.353 / 0.366 | 0.043 / 0.043 | 0.120 / 0.125 |

**The exit's time is met by a wide margin: 0.45 to 0.52 ms a frame at 1920 by 1080 (about 2,000 frames a second) against the 8 ms of the exit, and 0.35 to 0.38 ms at 640 by 360** (16 to 18 times and 21 to 23 times under). The lit pass takes the GPU 0.22 ms at 1080p (timestamps) and 0.04 ms at 640 by 360; the shadow pass is not timed by the GPU (its call, 0.2 to 0.28 ms at 1080p, is the recording, the submit and the wait for the fence, so the shadow pass itself takes the GPU less than that), and the rest of the frame is the program: 64 matrices made in Siqod and written, the draw lists, the calls. The frame takes longer than the two passes need on the card (0.22 ms and less than 0.2), so it is the program's, as the cube's was, and the time hardly moves with the picture size or the shadow map (a 1024 by 1024 map costs 0.06 ms more at 1080p). The same scene at 320 by 180 takes `gpu.soft` 33 to 44 ms on 8 threads (5.9g2c: the least and the median of 24 rounds): a frame on the card at 1080p, with 36 times as many pixels, takes 70 to 100 times less. A frame also shows the picture it should: the last frame of each run is captured from the swap chain and compared with `gpu.soft`'s picture of the same matrices (the run prints it; below).

**How the pictures compare** (`compiler/tests/vulkan`, 320 by 180, the scene's 128 by 128 shadow map, the colour of the picture and the shadow map read back):

| | channels that differ | largest | pixels over 2/255 | over 8 | over 32 | shadow map |
|---|---|---|---|---|---|---|
| the scene as the corpus has it | 6,412 of 230,400 | 62 | 611 of 57,600 (1.1%) | 611 | 1 | 1,439 of 16,384 depths, largest 763 steps of 2^-24 |
| the ground's quads 0 to 3 mm apart | 4,661 of 230,400 | 81 | 3 of 57,600 | 3 | 2 | 1,435 of 16,384, largest 959 |

The pixels that differ by more than 2/255 in the scene as it is are the ground's: its 1,120 quads are 0.6 by 0.6 m squares in one plane with their centres 0.35 and 0.4 m apart, so each pixel is covered by up to four quads at **the same depth**, and which of two coplanar surfels wins the `Less` test is decided by rounding in the interpolated depth, which the hardware and `gpu.soft` do differently (the colours of two neighbouring surfels of the checker differ by 28/255, which is what the 611 pixels show: 140,133,115 where the other has 112,106,92). It is a z-fight, not an error of either device, and the same scene would flicker from frame to frame on one GPU with a moving camera. With the quads of the ground 0 to 3 mm apart (four heights in a 2 by 2 pattern, so that neighbours never tie; 1 mm is above the rounding of the depths, and invisible) 3 pixels of 57,600 are over 2/255: pixel centres on the silhouette of an object or on the edge of a shadow that one device covers or compares and the other does not (the shadow map's 1,435 of 16,384 depths differ by at most 959 steps of 2^-24, 5.7e-5). At 1920 by 1080 the capture of the last frame gives 46,181 of 2,073,600 pixels over 2/255 for the scene as it is (2.2%: the ties are a larger share of the picture) and 109 (0.005%; 82 over 8, 22 over 32, largest 155) with the ground apart; at 640 by 360 3,774 of 230,400 (1.6%). **So the readback is within 2/255 of `gpu.soft` for all but silhouette and shadow edge pixels, and for ties of coplanar surfels, which the two devices order differently: the exit's "within 2/255" holds as 99.995% of the pixels, not of every pixel.** The test (`compare.run_all`) checks the corpus scene at no more than 2% of the pixels over 2/255 and the separated one at no more than 12 of 57,600, a shadow map within 1,024 steps.

What the scene needed that `std.vulkan` had: nothing new. Strips with no vertex buffer, storage buffers read by `instance_index` and `vertex_index`, a depth-only pass, a depth image sampled with a comparison sampler in the next pass (the shadow map: the pass moves it to the read layout; a map for each frame slot, since a frame in flight still reads it when the next frame's shadow pass starts), a swap chain pipeline and `end_frame` were all there. Not needed by this scene and not in `std.vulkan`: compute pipelines (the corpus's compute scenes are not on Vulkan), storage images, MSAA, indirect draws, timestamps for a pass other than `end_frame`'s.

### 5.6c8a: the interpreter (`siq run`, `siq test`) (2026-11-28)

The interpreter (`selfhost/src/interp.sq`) is a program of the compiler: every SIR instruction is a loop turn of native code that boxes its result (`Rv`), so it is a few hundred times slower than the native program, and tests, goldens and examples run on it all the time. `bench/interp/` has six programs that the interpreter takes 0.3 to 1.8 s for, each printing a checksum that the native program prints too (`powershell -File bench\interp\run.ps1 -Siq PATH -Runs 5` compares them; "interp" includes the 65 ms the compiler needs to start and check). Windows, this machine, 2026-11, best of 5; the instruction counts are the interpreter's own (`fuel`):

| program | what | SIR instructions | before | after | speedup | instructions a second before / after |
|---|---|---|---|---|---|---|
| `gfx_fill` | `std.gfx` canvas 320x240: fills, circles, a rounded rectangle, an image draw | 6.6 M | 0.78 s | 0.29 s | 2.7x | 9.3 M / 30 M |
| `buf_pixels` | `Buf[U32]` fill, blit and blend, 3 rounds of 65 536 pixels | 14.0 M | 1.55 s | 0.31 s | 5.0x | 9.4 M / 57 M |
| `float_pixel` | a per-pixel function of small float helpers (`lightlike`'s shape), 192x128 | 13.4 M | 1.22 s | 0.45 s | 2.7x | 11.7 M / 35 M |
| `list_int` | `List[Int]` push, reads, a sieve, a prefix sum, 200 000 elements | 14.3 M | 1.57 s | 0.39 s | 4.0x | 9.5 M / 44 M |
| `calls` | `fib(30)` (with a list argument, so that `memo` does not fold it), `ack(2, 300)`, a tree walk | 20.1 M | 1.84 s | 0.84 s | 2.2x | 11.3 M / 26 M |
| `str_build` | `Str` appends, `show`, `join`, `byte_at`, `byte_slice` | 3.9 M | 0.69 s | 0.25 s | 2.7x | 6.3 M / 21 M |

Native, the same programs take 5 to 9 ms (`str_build` 0.17 s: its strings are still big blocks for the allocator); the interpreter was 145 to 290 times slower on the first five and is 43 to 91 times now. Two real workloads (the output of every one is byte-identical to before: the recorded lines, the PNG):

| workload | before | after | speedup |
|---|---|---|---|
| `siq run src/headless.sq` in `examples/platformer` (the test `the_headless_run_gives_the_recorded_lines_on_the_interpreter`) | 7.6 s | 1.45 s | 5.2x |
| `siq run src/art_main.sq` in `compiler/tests/art` (the Python mirrors of `std.art` on the interpreter) | 18.3 s | 5.8 s | 3.2x |
| `siq run src/walk_sheet.sq strike DIR` in `examples/art/walk_sheet`: 64 frames of 40x72 baked from a skinned rig (`strike_pixel.png`) | 170 s | 56 s | 3.1x |

**Where the time went (the profiler, `siq profile src/main.sq run PROGRAM`: the compiler profiles itself running the program).** Before: 45% of `buf_pixels` and 35 to 40% of the others was the name of the builtin, not the work: every `IBuiltin` ran `raw_name.split(".")` twice (`pure_blocked`, the vector lanes), six `starts_with`, `canonical`, then a `match` over some 60 strings in order, and `X.to` (every `to[Int]()`, `to[Float]()`) is the default arm at the end, after all of them; `convert` built the type's text (`cx.show`) before it looked at the value. Another 35% was the arithmetic: `bin_op` to `int_op` to `int_add` to `fit_small` to `types.int_bits` and `is_signed`, three `Res` values and a handful of calls for one `add`. The rest: `Map.find` for the dead-argument table at every call, a list of `RUnit` pushed one by one for every frame, a list made for every jump's arguments, and the `Str.find_byte` of the lexer.

**What was changed** (all in the interpreter, and one line of the lexer; the compiler's own code uses nothing new):

- One *plan* for each function, made the first time it is called (next to the table of dead arguments that was there): for every value a small code, its operands, the range of its integer type and, for a constant, its value. `run` looks at the code first and does the common instructions in a few lines, without the `Res`: constants (the value is made once), integer and float operators (the same results, checked against the range of the type of the first operand; anything unusual (a result out of range, an operand `RBig`, a shift out of range, a division by zero or by a negative number) goes to the code that was there, which makes the error), `index`, `len`, `List.set`, `Buf.set`, `List.push`, `Str.byte_len`, `Str.byte_at`, `Bytes.byte_at`, the integer and `Float` conversions `to`, `wrap_add`, `wrap_sub`, `wrap_mul`, `Float.bits`, `Float.from_bits`, `math.sqrt`, tuples, structs and variants, a field, the tag of a variant, `take_field`, `put_field`, `set_field`, `dup`, `drop`, unary operators, and `U64` bit operations with values above the largest `Int`. A shortcut that takes a value out of its slot (the last use of a list that `Buf.set` is going to change in place) looks first whether it can finish, and puts the value back when it cannot, so the general code sees what it saw before and uniqueness (the copy on write) is the same.
- The shortcuts are in a function of their own (`fast_step`), not in `run`: the compiler gives every value of a function a slot of its frame, the frame of `run` stays on the stack for every interpreted call, and with the shortcuts in it `trap_deep.sq` (10 000 calls deep) overflowed the compiler's own stack before the interpreter's limit; the test `run_prints_what_was_recorded_on_hand_written_programs` found it. Only the constants stay in `run`.
- Every `IBuiltin` keeps its name after `canonical`, whether none of the special cases of the name applies (`plain`), and the types of its arguments, so that the other builtins skip the prefix checks and the lists.
- The plan table is a list by function, not a `Map`; a frame starts as a copy of a blank frame; the arguments of a jump of up to three values go to the parameters of the target without a list.
- `convert` builds the name of the type only when it reports an error.
- `Lexer.string` (the front end of `siq run`: 0.75 s of the platformer's 2.4 s at that point) appended a character at a time to a text it copied each time; it takes the characters up to the next one that needs a look together (`siq lex` of all 328 source files of the repository prints what it printed).

Every instruction still counts one unit of fuel, in the same order, so the budget of `comptime` and of the pure functions the optimizer runs ends where it did; the traps, their messages and their traces are the code that was there. Left: calls cost about 350 ns (the argument list, the frame, the `Res`) and make the `calls` program the slowest; every result of an operator is a new box (`Rv.RInt`), and the loop turn is about 20 ns; a compare that only a branch reads could skip its box; the next level is a flat form of the SIR (arrays of numbers and a frame of unboxed words) in place of the tree of values.

### C21: `std.png` decode speed (a game's 20 MB of startup data)

The game decodes its sprite sheets and textures at the start and found `png.decode` slow. `bench/png` holds the measurement: `gen.sq` writes deterministic PNGs from integers only (the same bytes on every machine and compiler), `decode.sq` decodes a directory REPS times (best, median and worst of the runs, the CRC-32 of every decoded pixel, then all files at once with `task.par_map`, then the references), `stages.sq` splits the time of one decode (CRC, inflate with its Adler-32, the rest), `one.sq` decodes one file once (for the interpreter and other targets). **The set** (`main`): five images of 1024 x 1024, 21 MB of RGBA and 21 MB of filtered rows in 11.6 MB of files: a sprite atlas (discs, cards, dithered patches, grain; RGBA 8-bit, each row the best of the five filters), a smooth texture with grain (RGB 8-bit), the atlas as RGBA 16-bit, the atlas as a palette image with the filters cycling None, Sub, Up, Average, Paeth by row, and the atlas interlaced (Adam7). `kinds` has 512 x 512 images of the rest (gray 1, 8 and 16 bit, gray with alpha, RGB 16-bit, palette 4-bit, RGB Adam7, noise, and the atlas again in 8 KB `IDAT` chunks, as art tools write them). Every image decodes to the same pixels before and after (the CRC-32 of all the pixels, 14 images), PngSuite (170 files, `tests/png`) and the interpreter agree.

**Where the time went** (`siq profile`, before; the profile samples at function entries and loop heads, so its percentages are a guide): `compress.decode_block` and `Bits.decode` and `Bits.fill` 43% (a List[Int] of the output with a `push` a byte, a `fast` table of 9 bits, a struct reader of the bits, a match copied a byte at a time), `png.decode` itself 20% (a `cur` and a `prev` row copied for every row, five filters in one `match` for every byte), `png.sample` and `png.byte_of` 18% (two calls for every channel of every pixel), the CRC-32 of the chunks 7% (one table lookup a byte) and the Adler-32 7%. The references on this machine (21 MB): `Buf.copy_from` 5 ms (what a pass over the memory costs), a checked byte loop 16.5 ms (0.8 ns a byte: the floor of any loop of this language that touches each byte), `compress.adler32` 13.3 ms, `hash.crc32_bytes` 35 ms. An inflate in C runs at 300 to 500 MB of output a second (45 to 70 ms for these 21 MB) and an unfilter at about a nanosecond a byte, so a decode that is as good as C is 70 to 100 ms on one core; this one is at 209.

**What changed** (all in `compiler/std`; the pixels and the errors are the same). `compress`: the output is a `Buf[U8]` of the size the caller expects (`compress.unzlib_buf(data, size)`, which also gives the buffer without a copy; `unzlib`, `inflate` and `gunzip` keep their types), grown by doubling when the stream is longer; the bits of the input are in locals in the loop of a block, refilled four bytes at a time; one lookup of 10 bits in a `Buf[U16]` for every code (the longer ones by the puff walk), the literals that follow a literal decoded without another refill; a match is copied 16 bytes at a time with `U8x16` (from 16 bytes or more back as it is, from a shorter distance by the pattern in doubling steps, a run of one byte by a splat; on `wasm`, which has no vectors, a byte loop: `Int.simd_ok()`); the fixed codes are built when a block first uses them; `adler32` takes eight bytes at a time (no faster: see below) and `hash.crc32_bytes` uses the eight tables of "slicing by 8" for 2,048 bytes or more (35 ms for 21 MB became 14). `png`: the inflated rows are unfiltered where they are (no `cur`, no `prev`; Up with 16 bytes at a time, Sub, Average and Paeth with the bytes of the left pixel kept in locals for 3 and 4 bytes a pixel, Paeth from three differences with the two common cases first), and a row becomes RGBA by one loop for each of the colour types and depths that games use (RGBA, RGB, gray, gray with alpha and palette at 8 bits, and 16 bits, tRNS colours and the depths of 1, 2 and 4 bits take the general loop); `png.decode_all(files)` decodes a list on the threads of the program with `task.par_map`.

**Windows, native, one thread** (`SIQ_THREADS=1`; this machine, 24 threads, otherwise idle; best of 9 runs of each image with the median and the worst in the output of `decode.sq`, three rounds with the old and the new program alternating, the table is the second round; the best of the nine repeats within 2% from round to round and within 1% for the new program):

| image (file bytes) | before | after | times |
|---|---|---|---|
| `atlas_rgba8` (1,700,249) | 78.9 ms (53 MB/s of RGBA) | 32.4 ms (130 MB/s) | 2.4 |
| `texture_rgb8` (2,104,947) | 62.6 ms | 31.2 ms | 2.0 |
| `atlas_rgba16` (5,295,439) | 182.0 ms | 95.4 ms | 1.9 |
| `atlas_pal8` (567,805) | 25.3 ms | 13.0 ms | 1.9 |
| `atlas_adam7` (1,974,395) | 89.6 ms | 40.3 ms | 2.2 |
| **the five, one after the other** | **427 to 438 ms** (best of the rounds' sums) | **209 to 212 ms** | **2.05** |
| the same, `par_map` on 1 thread | 431 to 451 ms | 210 to 212 ms | |
| `par_map` on 2 threads | 228 to 231 ms | 108 to 111 ms | |
| `par_map` on 8 threads | 183 to 187 ms | 96 ms | 1.9 |

The `kinds` set (512 x 512, the best of 9, before / after in ms): the atlas in 8 KB `IDAT` chunks 80.2 / 33.0 (as fast as in one chunk: 78.9 / 32.4), noise 22.5 / 10.0, RGB 16-bit 33.0 / 14.8, RGB interlaced 15.5 / 8.2, gray 16-bit 11.6 / 5.4, gray with alpha 10.0 / 4.2, gray 8-bit 6.0 / 3.0, palette 4-bit 4.0 / 2.9, gray 1-bit 2.4 / 2.0 (the depths under 8 bits and the colour keys of `tRNS` take the general loop for the rows, which only gained from the faster inflate: 15 to 30%); all nine together 185 / 83 ms.

**The same programs on Linux** (WSL 2 Ubuntu, the Linux seed, stage 3 of each tree; the machine was otherwise idle but WSL is a virtual machine, so these are for comparing the two columns): one thread 515 ms before, 233 ms after (2.2 times); `par_map` on 8 threads 223 and 106 ms; the `kinds` 211 and 93 ms. The files `gen.sq` writes on Linux are the same bytes as on Windows and every image decodes to the same CRC-32 on both.

**The interpreter** (`siq run bench/png/one.sq -- FILE`, one run of each, the five images of the set): 13.6, 11.6, 29.6, 4.0 and 14.6 s before, 7.0, 7.5, 19.3, 2.4 and 8.1 s after (the sum 73 s and 44 s, 1.7 times; `atlas_rgba16` takes 19 s: the interpreter runs the same code about 200 times slower than native, the vector operations as single steps). The same pixels come out (the CRC-32 of every image was compared); a game's tests on the interpreter should decode small images.

**The targets.** Under 0.5 s on one core: the set was already inside it (0.43 s), now 0.21 s. A game whose "20 MB" are 20 MB of files (the set's files are 11.6 MB for 21 MB of RGBA, a ratio of 1.8) is 1.7 times the set: 0.36 s on one core after (0.74 s before, which is the slowness that was reported). Under 0.15 s on 8 cores: before not met (0.18 to 0.19 s), now met for the set at 0.096 s. What limits it: `png.decode_all` (and `par_map`) spread whole images over the threads, so the time is the largest image's, 93 to 95 ms for the 8 MB the 16-bit atlas inflates to, plus 2 ms for the others (2 threads 0.11 s, 8 threads 0.096 s: the other four images need 116 ms in all): a single 1024 x 1024 sheet of that kind does not go below its own 0.09 s, because an inflate is a chain (each code starts where the last one ended) and an unfilter needs the row above. A game that has one big atlas would have to cut it in pieces (separate files) to use more cores, or decode it a frame earlier in a task.

**What is left of the time** (one thread, the set, `stages.sq`): inflating 106 ms (the Adler-32 14 of it), unfiltering about 63, the rows to RGBA 8, the CRC-32 of the chunks 8, and about 30 for the rest (the 21 MB of output cleared, the chunk bytes copied for the CRC, the bytes of the chunks joined). An inflate costs about 13 ns a symbol here (3.5 million literals and 3.7 million matches of 4.7 bytes on the average in the set): the copy of the matches (with the vector it is 6 ms of the 106), the table lookup chain (1.7 ns a lookup in a loop of nothing else) is not where it goes either; it is the number of instructions of a symbol with a checked byte read for each of the four bytes of a refill, a range-checked `to[U8]` and a checked store for each literal and four tables read for each match. `U8x16` has no shuffle and no widening, so Sub, Average and Paeth stay scalar (the filter of a byte needs the byte to its left, and the vector of 16 would need the 4 lanes of a pixel in 16-bit lanes: `I32x4` has neither a multiply nor a shift of lanes by a variable). The cost of a checked loop over the bytes (0.8 ns a byte, 16.5 ms for the 21 MB) is what the scalar parts pay, three to four times that for Paeth (about 3 ns a byte). Tried and not kept: a 12-bit table (more to fill for every block, the same time), the literals that follow a literal without a refill (kept: no change in time, no cost), a copy of a match with the doubling pattern against byte steps for the short distances (kept: the copies are 6% of the time), the early outs of Paeth (kept: 1 ms), an unrolled Adler-32 (kept: no faster than the loop, 13 ms for 21 MB either way: the checked loads are the cost).

**Why no flag that skips the checksums.** The CRC-32 of every chunk (7.7 ms of the 209 for the set) and the Adler-32 of the pixels (14 ms, in the inflate) are 10% of the time together; the default is that a damaged file is an error (`Checksum`), as the PNG specification asks of a reader that reports corrupt files, and a `decode_unchecked` would give a game that reads files it shipped itself 10% for a mode that cannot tell a truncated download from a good one. Not added.

**Tests.** `std.rs` `png_reads_the_suite_and_writes_what_it_reads` (PngSuite: 170 files, native and a sample on the interpreter), `native.rs` `deflate_gzip_and_zlib` (now with overlapping matches of every short distance, the CRC-32 and the Adler-32 against their definitions on 20 KB, and `unzlib_buf` with a size too small, right and too large, native and interpreter) and `png_decode_all_matches_decode` (`compiler/tests/lib/png_all.sq`: RGBA, RGB, gray and palette images, a damaged file, `decode_all` and `decode` the same, native and interpreter, and on `wasm` under node, run by hand and by `wasm.rs`: the vector code is behind `Int.simd_ok()`, so `wasm` takes the byte loops (found by compiling it for `wasm` first: `U8x16` is `E0218` there)), the whole `cargo test` on Windows (666 passed, 0 failed, with the pinned seed; the two recorded outputs `run_repo.txt` and `queries.txt` were re-recorded for the two new programs and the two inference variables more that linking `task` into `std.png` adds) and on Linux (WSL Ubuntu, `cargo test --release`: 669 passed, 0 failed), the bootstrap with the pinned seed (stage 2 = stage 3) and the regenerated `stdsrc.sq` and `topicsrc.sq` (a compiler built from the tree writes the files it was built from).

### 5.12p and 5.12q: `art.bake_batch` and the sub-pixel placement (2026-11-29)

`bench/art/batch.sq` (`siq build bench/art/batch.sq -o batch.exe`, `SIQ_THREADS=n ./batch.exe [fine]`), native Windows, 64 characters (8 poses of a made-up character, each in 8 yaws, gouache look, one `Surfels` of 1,171 or 4,759 samples a pose), best of three rounds, milliseconds for all 64:

| frame, threads | `art.bake` in a loop | `art.bake_batch` | `art.render` in a loop | `art.render_batch` |
|---|---|---|---|---|
| 36 x 66 (32 px/m), 1 | 85 | 91 | 54 | 55 |
| 36 x 66, 2 | 61 | 58 | 41 | 39 |
| 36 x 66, 8 | 57 | 33 | 42 | 27 |
| 52 x 96 (48 px/m, `fine`), 1 | 188 | 201 | 123 | 130 |
| 52 x 96, 2 | 136 | 120 | 97 | 77 |
| 52 x 96, 8 | 107 | 61 | 87 | 47 |

One `art.bake` of a small sprite has a handful of bands, so a loop of them uses a few cores for a few hundred microseconds at a time and waits at the end of every stage. The batch is one parallel stage over the projections of all jobs, one over all their bands, one over the gather and one for the look: 1.7 to 1.9 times a loop at 8 threads, 1.1 times at 2, and 5 percent slower at one thread (the extra pass of pairs and parts). It does not scale to 8 times: the stages are short, and a 52 x 96 frame is 1.5 MB of samples that the gather copies once. The bytes of every job are those of `art.bake` (a property test, `compiler/tests/art/src/free_props.sq`, and the hashes of `expected_free.txt` on every target and for 1, 2 and 8 threads). A batch is baked in runs of jobs whose pictures (`w * h * 384` bytes each) stay under 64 MiB, so its memory does not grow with its length; `art.sheet` uses it for the directions of each pose.

`Cel.shifted` (a cel of 36 x 66 moved by a quarter pixel: a pass over its planes, 0.07 ms; 52 x 96: 0.145 ms) makes `sprite.draw_at` of 400 sprites in a frame of 320 x 180 cost 29 ms (60 ms for the larger cel) against 2.3 ms (3.4) for `draw`; `sprite.Shifts.of(cel, smooth)` makes the 16 moved cels once and `Shifts.draw` costs what `draw` does (2.5 ms and 3.6 ms), so keep the shifted cels of anything that is drawn often.

### 6.3b4a: a call through `dyn Trait` (2026-12-05)

A `dyn Trait` is a closed enum over the types the program made one and a method is a function that switches on the variant and calls the method of each type (design 3.6; no table, no pointer). `bench/perf/dyn_calls.sq` runs the same three types and the same work (`step`: a few integer operations on a running value, 90 million calls in all) four ways, on x86-64 Windows, three runs: a generic function over the known type (`static`, monomorphized, inlined: 103 to 130 ms, 1.1 to 1.4 ns a call), the same calls through `List[dyn Op]` round robin (`dyn`: 566 to 604 ms, 6.3 to 6.7 ns), a hand-written `if k == 0 ... else if` chain over the same three operations (`match`: 295 to 431 ms, 3.3 to 4.8 ns) and a list of closures (`closure`: 989 to 1,169 ms, 11 to 13 ns). So a call through a `dyn` costs the switch and one direct call that was not inlined (about 5 ns over the static call, 2 ns over the best hand-written branch chain, half a closure call), the price of keeping the three types behind one name; where one type is known at a call site use a generic `[T: Op]`. Building one makes an enum value like any enum with a payload, and copying one is a reference-count increment like any aggregate. The result is the same on the interpreter, native, wasm and the AArch64 and RISC-V targets because they run one lowered program; a trait with `k` types costs one function with `k` arms per method that is called, and a trait nothing converts costs nothing.

### 7.6: `std.slotmap` (2026-12-05)

`bench/perf/slotmap.sq` runs the same work on a `SlotMap[Int]` and on a `Map[Int, Int]` (a counter makes its keys), 200,000 values and 10 rounds, native on Windows x86-64 (Ryzen 9 5900X, a quiet machine, least of five runs, ms; `Map` in brackets): insert 6 (12), 2,000,000 gets 17 (20), 2,000,000 updates 45 (52) (`update(k, |v| v + 1)`, and `m[k] = m[k] + 1` after a `contains`), ten rounds of removing every other value and inserting a new one (1,000,000 removes and inserts) 46 (89), ten walks over all the values 17 (151), and 20,000 structs that hold a list changed ten times each 11 (9). The same program under load from other sessions gave insert 7 to 16 (14 to 31), get 22 to 72 (46 to 162) and update 82 to 144 (231 to 387), so the ratios are the figures to read: a lookup costs about what a `Map`'s does (an index into a list and a comparison of generations against a hash probe), a change of membership half, a walk a ninth. **In place or copied** (probed first): a closure's parameter is a borrow, so `m.update(k, |b| { var c = b; c.tags.push(1); c })` copies the list in `b` on every call (a 200,000-element list, 20,000 changes: 6.5 s, 325 us a change; the same holds for any closure, `|own T|` and `|mut T|` closure types do not parse); `var b = m.replace(k, placeholder).unwrap()`, `b.tags.push(1)`, `m.set(k, b)` takes the value out (the slot's reference goes, so the list has one owner) and changes it in place: 1 ms for the same 20,000 changes, also with the map a field of a struct that a function takes as `mut w: World` (200,000 spawns through it 45 ms, 40,000 changes of one body's list 3 ms). `update` is therefore for numbers and small structs, and the topic says where `replace` and `set` are for. **Holes**: `values()` and `keys()` walk the slots, skipping the empty ones by the parity of the generation (the `Opt` in the other list is not read for them: 6 to 10 ms a walk before that, 1.3 ms after, for 10,000 values in 1,000,000 slots; a list of the same values 0.01 ms), the reason for not having a dense map (`docs/design.md`, 7.6). **Same bytes everywhere**: `compiler/tests/slotmap.rs` runs the named cases and two runs of 40,000 pseudo-random calls checked against a model with no slots (full generation range, and slots retired after four values) on the interpreter, natively on 1, 2 and 8 threads, on wasm under node, and on linux-arm64 and linux-riscv64 under qemu where it is there; the lines (`compiler/tests/slotmap/expected.txt`) are the same on all. The interpreter takes about 8 s for them.

### 7.18: closures with `mut` parameters (2026-12-06)

`bench/perf/slotmap.sq` got a `big` step: one list of 200,000 numbers inside a container, changed 2,000 times, native on Windows x86-64 (ms, measured on a loaded machine, so read the ratio: `update` took 686 ms on a quiet run and 1,300 to 1,600 ms with the test suite running; every `mut` form took under 1 ms in both). **Before**: `SlotMap.update`, `Shared.update` and `Map.update` hand the closure a borrow, so `|v| { var w = v; w.set(i, ..); w }` copies the list on each call: 686, 718 and 694 ms (about 340 us a change). **After**: `SlotMap.edit`, `Shared.lock` and `Map.edit` (`|mut v| v.set(i, v[i] + 1)`) take the value out of its slot (or the cell, or the entry, which keeps the `default` there) and hand it to the closure owned and unique, so the change is in place: 0 ms, the same as `replace` and `set` by hand. A `mut` closure called with a value that is not unique copies it first, as any `mut` argument does; nothing else sees the change. The ordinary steps of the benchmark (insert, get, update of numbers, churn, walks) did not move. Still copying: `bump(mut rows[0])` on a list element (643 ms for 2,000 calls with a 200,000-element element), the deep place projection.

### 7.19: deep places in place (2026-12-06)

`bench/perf/deep_places.sq`: 2,000 small changes of one element of 200,000 numbers, native on Windows x86-64 (ms; one line per run, the machine shared with other sessions, so the ratio is the figure). **Before**: `bump(mut rows[0])` 627, `mut rs[0].tags` 598, `rows[0].push(i)` 567, `rs[0].tags.push(i)` 561, `g[i % 4][5] += 1` on rows of 200,000 622, `a[0][0][1] += 1` 604, `m[1].push(i)` with `bump(mut m[1])` on a map value 1,404 (the second is not accepted before, replaced by `m[1].set(..)`), the method `rs[0].add(i)` with `mut self` 659: every change copied the element (0.3 ms for 200,000 words). **After**: 0 in every column (under 1 ms for the 2,000 changes, 1 to 3 ms on the interpreter, built from the same sources); the checksums of the two programs are equal. The same holds for the usual smaller shapes: `grid[i][j] += 1` on 1,000-wide rows was 1 us a change in copying and is now the cost of the placeholder (an empty list made and dropped); `m[k].push(x)` over a list that grows to 20,000 took 1,220 ms (quadratic) and takes 0 ms. Not changed: a store through one field or a path of fields (already `take_field`), elements that are numbers or structs of numbers (a copy of a few words), enums, arrays and buffers in the path (no placeholder, loaded and stored as before).

### 7.11: `std.deque` (2026-12-06)

`bench/perf/deque.sq` runs the same work on a `Deque[Int]` and on a `List[Int]`, native on Windows x86-64 (Ryzen 9 5900X, two runs, ms, N = 200,000; the list column in brackets). A queue in waves of 1,000 pushes and 1,000 pops (what a breadth-first search does): 4 (46 to 48 for `remove(0)`; a list that only moves a head index and never frees is 0 ms, since the optimizer sees through it, and holds every value until the end). N pushes and then N pops: 9 (87 to 89 for a list a tenth the size, so about 100 times as much per value at N). 1,000,000 pushes and pops at the back, a stack: 42 to 55 (14 for `push` and `pop` of a `List`: the ring pays for the `Opt` around each value, the mask and the check for a full buffer, about 2 to 4 ns more for each call, so a stack is a `List`'s job). A window of 100 over 5,000,000 values (push at the back and pop at the front): 105 to 106 (267 to 271 for `remove(0)`, a move of 100 values each). N pushes at each end and 2N reads by position: 15 to 17 (173 to 175 for a list a tenth the size that `insert(0, x)`). So the deque is the right structure whenever a program takes from the front, and a `List` stays the better stack.

### 7.11: `std.heap` (2026-12-06)

`bench/perf/heap.sq` runs the same work on a `Heap[Int]` and on a `List[Int]`, native on Windows x86-64 (Ryzen 9 5900X, two runs, ms, N = 200,000 pseudo-random values; the list column in brackets). A heap sort (N `push`es into a smallest-first heap and N `pop`s): 60 to 70 (13 to 19 for `sorted()`: the library's sort is the tool for sorting everything, the heap is for taking from the front while values keep coming). The 100 greatest of N values by a min-heap of 100 and `push_pop`: 1 (6 to 81 for sorting all of them; the heap does no more than one comparison for most values). An event queue of 50,000 values and 50,000 rounds of "take the smallest, put two later ones in, take the smallest again" (150,000 queue operations): 20 to 21 (5,313 to 5,374 for a sorted list with `remove(0)` and a binary search and `insert`, each a move of tens of thousands of values; about 250 times as much). `from_list` of N values: 4 (6 to 8 for N `push`es). So a priority queue by a sorted list is quadratic and a heap is not, and a heap sort loses to `sorted()` by about four times.

### 7.11: `std.cbor` (2026-12-06)

`bench/perf/cbor.sq` encodes and decodes one document both as CBOR and as JSON: 50,000 records of an id, a text, a float, a list of three and a nested object of three fields, as a `json.Value` and its `cbor.Value` (`from_json`), native on Windows x86-64 (Ryzen 9 5900X; the ranges are two runs on a machine that was also compiling). CBOR is 4,440,239 bytes and JSON 6,907,373 (64%). `cbor.encode` (the deterministic form: every map is written to lists of its own and sorted by the bytes of its keys) 113 to 252 ms (17 to 39 MB/s of output), `json.print` 194 to 451 ms (15 to 35); `cbor.decode_strict` 81 to 216 ms (20 to 54 MB/s) and `decode` 100 to 214 ms, `json.parse` 275 to 382 ms (18 to 25). So a document is written in about 0.6 times and read in about 0.4 to 0.6 times the time of JSON, and is a third smaller; the reader is not fast in absolute terms (the native code still makes a `Value` node per item), and the bytes of an item go through `Bytes` indexing (`data[at]` checks the bound).

### 7.11: `std.zstd` decode (2026-12-06)

`bench/perf/zstd.sq` decodes the same data from a zstd frame (libzstd 1.5.7, level 3, checksum on) and from a gzip file (zlib's default), native on Windows x86-64 (Ryzen 9 5900X, least of three runs, a machine that was also running tests). `t`: 8,000,002 bytes of random words (a skewed choice of 200 words), zstd 2,279,114 bytes and gzip 2,320,056: `zstd.decompress` 143 to 150 ms (53 to 55 MB/s of output), `compress.gunzip` 56 to 63 ms (126 to 142 MB/s). `m`: 4,002,433 bytes of random runs, skewed bytes and repeated text, zstd 2,151,947 and gzip 2,137,888: 125 ms (32 MB/s) against 48 ms (83 MB/s). So the decoder costs about two and a half times what `gunzip` does on the same data, and the frame is about the same size at the default level (zstd's gain is in the levels above it and in the speed of the encoder, neither of which is here). The time goes in the literals (the Huffman table is one `List[Int]` lookup and a bit-stream method call a symbol) and in the match copy (one byte at a time through `Buf` indexing, the way an overlapping match must be copied); a block-wise copy for matches that do not overlap (`copy_from` of the buffer from itself) and a bit reader that keeps its state in locals instead of a struct are the two changes that would close part of the distance, and neither is done. The decoder does not allocate by the size a frame declares: the output buffer doubles as blocks are made.

### 7.11a: `std.zstd` decode, faster (2026-12-06)

`bench/perf/zstd_data.js` makes the two files the same way every time (`node zstd_data.js DIR`: a fixed xorshift seed, libzstd 1.5.7 at level 3 with the checksum, zlib's default gzip), `bench/perf/zstd.sq` decodes them (`siq build bench/perf/zstd.sq -o zb`, `zb t.zst t.gz`), native on Windows x86-64 (Ryzen 9 5900X, the least of five alternating runs of the old and the new decoder on the same machine, a machine that was also running other work). `t`: 8,000,003 bytes of words, zstd 1,817,228 bytes and gzip 1,732,425; `m`: 4,001,577 bytes of runs, skewed bytes and repeated text, zstd 1,451,563 and gzip 1,463,969. Before (the decoder of 7.11, a bit-stream method call a symbol, `List[Int]` tables, a byte a time for every copy): `t` 61 to 62 ms (129 to 131 MB/s of output), `m` 35 to 38 ms (105 to 114 MB/s), `gunzip` 26 ms and 17 to 18 ms. After: `t` 24 to 25 ms (320 to 333 MB/s), `m` 16 to 17 ms (235 to 250 MB/s): 2.5 and 2.2 times faster, and faster than `gunzip` (297 to 307 and 222 to 235 MB/s) on the same data. What changed: the bit streams of the sequences and of the Huffman literals are read with their state (`acc`, `n`, `idx`) in locals and no call or allocation a symbol (a refill takes four bytes at once, past the start of the stream it loads zeros, and a stream was short exactly when `n` is less than the zeros loaded, so no per-read check); the FSE tables are one `Buf[Int]` each with the next-state bits, the next-state base, the extra bits and the base value of the code in one number (a state is one load), the Huffman table a `Buf[U16]`; the predefined tables are built once, not for every block; literals and matches are copied 16 bytes at a time with `U8x16.load_buf` and `store16` (as `compress.gunzip` does: the copy of the match from the output itself is not `copy_from`, which would copy the whole buffer, for the buffer would have two owners; a short offset repeats its pattern in steps that double; where `Int.simd_ok()` is false, wasm, a byte at a time), the output has 16 bytes of slack for it and starts at the size the header says as far as the data could make it (8 bytes for each byte of data, else it doubles); raw blocks and raw literals are `copy_from`; and the checksum is `hash.xxh64_range` over the output in place (no copy of it). Without the checksum `t` is 4 ms faster than with it (the 8 MB of hashing is a sixth of the time now).

`zstd.Decoder` (the streaming decoder, 7.11a) on `t` (the quiet machine, least of three): `decompress` 25 to 27 ms (296 to 320 MB/s); `feed` in pieces of 64 KiB 44 to 50 ms (160 to 181 MB/s) and of 4 KiB 46 to 57 ms (140 to 173 MB/s); without the checksum, in 64 KiB pieces, 36 to 44 ms. The extra is the pieces joined with the bytes that wait, the output cut into `Bytes` for the caller, and the running `hash.Xxh64` fed with a copy of each block's bytes (hashing the shared buffer itself would make the buffer shared and so copied at the next block).


**Two `mut` parameters and no result (7.9b2).** `((), a, b)` is returned as the pair `(a, b)` in rax and rdx (`codegen.sq`, `pair_lead`). `siq bench` on a loop that calls a function with two `mut` `Buf[Int]` of 4 elements 1000 times (and one more call in 10 through a second function; Windows x86-64, loaded machine, 500 ms): before 15358 ns/op, 1012.03 allocs/op, 64769 bytes/op; after 10382 ns/op, 2.02 allocs/op (the block's own two buffers), 129 bytes/op: one tuple of three less per call (0.5 us a call with a 4-element loop). The compiler building itself (`siq build` of `selfhost/`, stage 3 against the 7.9b compiler, two runs each): 37.6 and 26.4 s before, 27.1 and 25.9 s after (the first of each pair is a cold run on a loaded machine); the compile-time cost of the decision is a second scan of the call's block per call of a pair function, which is below the noise. The compiler's own two-`mut` functions use the pair when the compiler that builds it is the new one (stage 2 and stage 3 are the same bytes).

### 7.18a: closures with `own` parameters (2026-12-07)

`bench/perf/own_closures.sq`, native on Windows x86-64 (ms, one run of three, the machine shared with other sessions, so the ratio is the figure; the three runs differed by under 10 percent). **Before** (a closure's parameter is a borrow, so a collection it changes is copied: `|acc, x| { var w = acc; w.push(x); w }`): `fold` building a list of 30,000 elements 1,003 to 1,053 (quadratic), `Shared.update` of a list of 200,000 numbers, 2,000 changes 613 to 655, `Map.update` 581 to 640, `map` over 2,000 lists of 20,000 numbers that each get an element 77. **After** (`fold_owned`, `Shared.update_owned`, `Map.update_owned`, `map_owned` with `|own ...|` closures that do the same changes): 0 in every column (under 1 ms), the checksums equal, also under `--check-leaks` (no leak reported). The closure's function owns the parameter, the caller's last use hands the value over, so the list has one owner and `push` and `set` are in place; a value that is still held elsewhere is copied by the change, as before (`closure_own.sq`: the copy taken earlier is unchanged).

### 7.28a: `s += x` in a loop (2026-12-08)

Windows x86-64, a loop of appends of 10 bytes (`s += "abcdefghij"`), milliseconds. **Before** (a text was copied at every step): 10,000 appends 343, 20,000 1,518, 40,000 6,499, 80,000 32,980 (exponent about 2.1); the interpreter alike (376, 1,570, 7,377 for 10,000, 20,000, 40,000). **After** (`Str.append`: in place when the text is unique and its allocator block has room, twice the length when it is full): natively 100,000 appends 2, 1,000,000 27, 4,000,000 110 (linear; final text 40 MB, peak working set 67 MB); the interpreter 100,000 2, 200,000 5, 800,000 20. `s = s + a + b` and `o.text += x` (a field) take the same time as `s += x` (`tests/lib/str_append_scale.sq`: 4,000,000 appends of 9 bytes 89, 106 and 168 ms). `s = x + s` (a prepend) and `m[k] += x` (a map value) still copy the text at each step. `bench/perf` (best of 5, base against new compiler): no workload moved by more than the noise of the machine (`own_closures` +3%, `slotmap` -5%, `sdf` -1%, `strings` 0.088 to 0.042 s); an executable is 512 bytes larger (the helper). The compiler builds itself in the same time within the noise (28 and 71 s with the old compiler, 34 and 54 s with the new, on a loaded machine).

### 7.31: `std.crypto` hashes, MACs and ciphers (2026-12-08)

An independent benchmark found SHA-256 of a 500 MiB file at 3.9 s in Siqod on Linux (about 127 MB/s) against 0.27 to 0.44 s for hashlib, Go, Rust and Node. **Audit** (`bench/perf/crypto_speed.sq`: megabytes a second on 1 KiB, 64 KiB and 64 MiB; `siq profile`; the code of `sha256_blocks` as `siq build --target linux -g` and `objdump` show it): 100% of the time was `sha256_blocks`, and in it, for each block, a list for the 64 words of the schedule, the constants and the state read and written through lists with a bounds test on every access, four tested byte loads for a word, every 32-bit rotate as two shifts, an `or`, a mask (`mov ecx, 0xffffffff; and rax, rcx`) and a `mov` of the value through `rcx`, every sum with an overflow test, and the eight variables of the round moved one place each round (with five of them in the frame): about 130 instructions a round. `chacha20` spent 74% of its time in the loop that pushed one output byte at a time (the block itself 14%, Poly1305 12%). `Bytes` was not copied by `crypto.sha256` (it reads the bytes in place: the peak resident set of the 500 MiB file below is the file's size, 511,872 KB, before and after).

**What changed.** (1) The rounds are written out (`compiler/tests/tools/gen_crypto.py` writes them between marks in `compiler/std/crypto.sq`): the state and the 16-word window of the schedule in local variables, the constants as immediates, the words read straight from the bytes into the arguments of the compression function, no list inside a block; the sums are not masked in the rounds (only the low 32 bits of a word matter to `+ ^ & rotr32`; the schedule words are masked as they are made because `>>` reads their high bits). The same for SHA-512 and BLAKE2b (the 12 rounds with the message words of RFC 7693's table in the calls). `chacha_block` and the loops of `salsa8` and `argon2_p` use the rotates, and `chacha20` XORs a 32-bit word at a time. (2) New `Int.rotr32(n)` and `Int.rotr64(n)` (intrinsics: the interpreter, native x86-64 `ror`, AArch64 `orr .., ror` and `rorv`, RISC-V shifts, wasm `i32.rotr` and `i64.rotr`; `compiler/tests/lib/rotates.sq` checks every constant count and counts the compiler does not know on each of them), and in the code generator: `x & 0xffffffff` is a 32-bit `mov` (one instruction instead of three), `wrap_add` and `wrap_sub` of 64 bits are the two-address `add` and `sub` (they went through `rax` and `rcx`), and a value in the frame is loaded straight into the register of a rotate. (3) On x86-64, natively, SHA-256 uses the SHA instructions of the CPU (`sha256rnds2`, `sha256msg1`, `sha256msg2`: `runtime.sq` `emit_sha_helpers`, found by `cpuid` once and kept in the data area; emitted only in a program that hashes, and not for AArch64 or RISC-V, which use the portable code; the new encodings were read back with `objdump` and `hashes.rs` keeps the bytes of each kind of instruction it uses). `crypto.use_hardware(false)` switches them off. The portable code was not made faster by writing the Sigma functions as nested rotates (12% fewer instructions, 5% slower) or by sharing `a ^ b` between rounds (no change): fewer instructions did not help, and why is not known (a block takes about a thousand cycles, more than the 6 to 8 cycles of the round's chain times 64 explain; the frame traffic of the 24 live words is the suspect).

**Linux x86-64** (WSL on the Ryzen 9 5900X of the other tables, one core, the machine loaded by other work, so each figure is the best of two runs; before is the compiler of `main` of the same day): MB/s for 1 KiB / 64 KiB / 64 MiB.

| primitive | before | portable code now | with the SHA instructions |
|---|---|---|---|
| SHA-256 | 131 / 149 / 145 | 237 / 270 / 280 | 1,387 / 2,403 / 2,305 |
| SHA-384 | 143 / 187 / 175 | 253 / 346 / 335 | |
| SHA-512 | 138 / 147 / 144 | 256 / 344 / 323 | |
| BLAKE2b | 73 / 102 / 83 | 339 / 429 / 419 | |
| HMAC-SHA256 | 87 / 145 / 138 | 171 / 274 / 280 | 613 / 2,234 / 2,319 |
| ChaCha20-Poly1305 `seal` | 113 / 72 / 62 | 147 / 84 / 77 | |
| ChaCha20-Poly1305 `open` | 107 / 69 / 72 | 146 / 87 / 83 | |
| AES-128-GCM `seal`, `open` | 24 / 22 / 17, 22 / 20 / 19 | 24 / 22 / 19, 24 / 22 / 23 | |

The scalar SHA-256 is 1.8 times what it was (the target was 3 times, 400 MB/s: **not met**; SHA-512 is 2.3 times, also short of it; BLAKE2b is 4.2 times: met), and with the instructions it is 16 times (2.3 GB/s, above the 1.1 to 1.8 GB/s the benchmark found for the other languages, which use these instructions too). `crypto.sha256` of a 500 MiB random file (`fs.read_bytes`, then the hash; the file read in 0.4 to 0.6 s): 7,966 ms before, 285 ms after (1.8 GB/s), 511,872 KB at the peak both times; the digest is `sha256sum`'s. macOS arm64 (a Mac with an M-series chip; portable code only): SHA-256 113 / 220, SHA-512 156 / 351, BLAKE2b 82 / 468, HMAC-SHA256 111 / 219, ChaCha20-Poly1305 `seal` 114 / 150 (64 KiB, before / after). Windows x86-64, the same machine: SHA-256 from 146 to 264 portable and 2,200 with the instructions. The KDFs, 64-bit Windows: PBKDF2-SHA256 with 600,000 iterations 937 to 399 ms, PBKDF2-SHA512 with 210,000 iterations 628 to 199 ms, Argon2id 64 MiB 3 passes 498 to 421 ms and scrypt `n = 32768` 341 to 343 ms (one run each on a loaded machine, so read both as unchanged within the noise; the memory walk, not the rounds, is what they spend).

**Checked.** Every digest, MAC and ciphertext is the same bytes as before and as Python's hashlib, hmac and `cryptography` (OpenSSL): `compiler/tests/hashes` prints 627 lines (every length from 0 to 300 around the blocks of SHA-256, SHA-512 and BLAKE2b, the NIST strings, a million `a`, one MiB of data in one piece and in pieces of 4,093 and 65,537 bytes, HMAC keys of 0 to 200 bytes, PBKDF2, HKDF, ChaCha20 with counters, Poly1305, ChaCha20-Poly1305 and AES-GCM with and without associated data, and the same digests with the SHA instructions on and off) identically on the interpreter (the cheap lines), natively, on wasm (node), on linux-arm64 and linux-riscv64 under qemu, and on macOS arm64; the 1,555 checks of `slow/crypto_edge.sq`, the vectors of `slow/crypto.sq`, the 347 cases of `tests/kdf`, the timing test of `slow/timing/crypto_timing.sq`, and the TLS and HTTPS loopback tests are unchanged and pass. **Constant time:** no branch and no memory index depends on a key or a message anywhere that had none (the rounds are the same instructions in every round; `sha256rnds2` and its kind take the same time for every input); AES is the same bit-plane circuit as before (there is no S-box table to make worse); `crypto.equal` is untouched.

**Left.** AES-NI, PCLMULQDQ and the SHA2 instructions of AArch64 (macOS, Linux) behind the same kind of switch (item 7.31a); loads of 32 and 64 bits from `Bytes` in one instruction (`bswap`) for the SHA input, ChaCha20 and Poly1305 (by the instruction counts a tenth of their time; not measured); a streaming hash of a file (item F-08, `std.fs` has no chunked read); `std.hash.sha256_bytes` is still its own code (it copies the data to a list: use `crypto.sha256`).

### P.7a: AArch64 float loops (2026-12-09)

An independent cross-language benchmark found float loops on macOS (Apple M1) 7x slower than on x86-64 against Rust and C. The AArch64 code is the x86-64 instruction stream translated one instruction at a time, and on x86-64 the code generator had a fast path for float arithmetic in registers that AArch64 did not take: each `a op b` went through two scratch registers (`fmov d0, a; fmov d1, b; fmul d0, d0, d1; fmov dst, d0`), each constant through a general register (`mov x8, #bits; fmov d0, x8; fmov dst, d0`) and each loop test through `fcmp; cset; mov; tst; b.ne`. Now `a op b` in registers is one three-operand instruction, a constant is `fmov d, #imm` (the 256 values it holds: 1.0, 2.0, 4.0, 0.5, ...) or one move from a general register, and a branch on `<`, `<=`, `>`, `>=` is `fcmp` and one conditional branch (the conditions already turn NaN into false). No fused multiply-add is made (`fmul` and `fadd` stay two instructions), so the bits are the same on every target.

Apple M1 (shared, load about 2), same programs as the benchmark (`w05_mandelbrot`, `w04_spectral`, `w03_nbody`), wall time of one run, best of three, a compiler built before and after; the benchmark's Rust and C numbers are from its own run on the same Mac:

| program | before | after | Rust | C |
|---|---:|---:|---:|---:|
| mandelbrot 2048 x 2048, 50 iterations | 700 ms | 300 ms | 417 ms | 156 ms |
| spectral-norm 3000 | 540 ms | 330 ms | 328 ms | 405 ms |
| n-body | 700 ms | 390 ms | 208 ms | 241 ms |

(The benchmark measured 1,397, 1,124 and 5,382 ms with an older compiler; the n-body part is 7.15 and P.6e.) The inner loop of mandelbrot went from about 70 instructions to about 30. What is left is two moves per iteration for the loop-carried values and the conversions of the loop index.

Checked: `compiler/tests/opt/float_loops.sq` (arithmetic in both operand orders, constants that an `fmov` immediate holds and that it does not, every ordering comparison against NaN, infinities and signed zeros, a fused loop test) prints the bits of its results; the interpreter, x86-64, AArch64 under `qemu-aarch64` (Linux) and the real Mac print the same bytes; the three benchmark programs print the same digests on x86-64 Linux, AArch64 under qemu and the Mac.

### 7.27b: the interpreter's cost of a task (2026-12-09)

`siq run` of 10,000 tasks that each send on a shared channel and wait for an answer on their own (the benchmark's W15 shape), processor time of the process, best of four, startup (0.17 s) included:

| tasks | before | after |
|---|---:|---:|
| 10,000 | 1.11 s | 0.81 s |
| 40,000 | 4.22 s | 2.89 s |

Without startup that is 1.47 and 1.50 times faster (94 to 64 microseconds a task). Where the time went (the interpreter run under `siq profile`, 1,116 samples): 40% in taking the names of library operations apart (`builtin` split each name at every call to find out whether it was a task, `Shared` or vector operation: every operation of the scheduler is one), the rest in the interpreter's own loop. The class of a name is now found once for each call site; the arms of the table of task operations are ordered by use (a name is found by comparing with the arms in turn); and `sys_put` no longer scans the first eight ready tasks to see whether other threads could take them when no thread was ever started (that scan was 3.8 of 16 million interpreted steps for 10,000 tasks). Steps per task are about 1,700 to 1,300; what is left is the scheduler's work itself (15 `sys_state`/`sys_put` pairs a task, each boxing the whole scheduler) and about 50 ns for each step of the interpreter. The order of the tasks is the same (`sim`, `task`, `std` and the recorded outputs are unchanged). The 3x target was not reached.

### 7.27c: 100,000 tasks on Windows (2026-12-09)

The cross-language benchmark measured the W15 program (100,000 tasks, a round trip on channels each) at 27.7 s wall and 21.4 s of processor time on Windows against 0.1 s on Linux and macOS, with a compiler from before 7.27. With the present compiler: 0.107 s wall on a quiet machine, and 0.09 to 0.11 s while 24 busy loops (one a processor) ran. The measurement predates the fix of 7.27 (the walk of the whole ready queue before every step, which made 100,000 tasks seconds natively on every system); it was not shown that the idle path (`SPIN`, `sys_wait`) was reached at all: the waiters are tasks of one thread, and the idle path is for threads. `compiler/tests/task.rs` `answered_tasks_scale_linearly_natively` times this shape at 25,000 and 100,000 tasks (the best of three each) and fails when 4 times the tasks take more than 8 times as long.

### 7.32a: JSON, one pass for `json.decode` and a faster `json.parse` (2026-12-09)

An independent benchmark (W12: a 48 MB array of 400,000 objects, the sum of one member) found the generic `json.parse` at 1.42 s on Linux against 0.47 s for Rust's `serde_json::Value` (3.0x), and said a typed `json.decode[List[Item]]` was no faster (0.845 s). **Audit** (`bench/perf/json_parse.sq`, `siq profile --folded`, `siq sir`): the parser was a struct with `mut self` methods, so every call of a method with a loop (not inlined) returned a heap pair `((), Parser)`, and every `peek` loaded the text, took a reference and dropped it; `string` collected the pieces in a list and joined them (an allocation and a copy for every string, escaped or not); every key of every object was a new text; `Value.get` destructured a tuple (two references) for each member; `Bytes.is_utf8` (inside `fs.read_text`) decoded every byte through a tuple; `decode` built the whole `json.Value` tree (492 MB for this text, 638 MB peak) and then converted it, with a path text built for every element.

**What changed** (`compiler/std/json.sq`, `core.sq`; the compiler only got the dispatch of the new intrinsic). (1) The scanners are functions of `(text, i)` that return an `Int`: `skip_ws`, `str_end` (16 bytes at a time with SIMD for the closing quote, a backslash or a control character), `int_end`, `scalar_end`; a string without escapes is one slice, an integer of up to 18 digits is read from the bytes without a slice, `true`, `false` and `null` are compared in place, and the containers read these scalars in their own loops; anything else (floats, escapes, long integers, every error) goes through the old methods, so the errors and their positions are the ones of before. (2) Keys: an array of objects with the same keys shares one text for each key (a cache of the keys of the first 16 members of the first 8 levels, compared with the bytes of the text). (3) `Value.get` compares the length first and reads the member without destructuring. (4) `Bytes.is_utf8` skips 16 ASCII bytes at a time. (5) `Str.parse_float` handles a mantissa of at most 2^53 and a power of ten up to 22 with one multiplication or division (Clinger's exact case) and leaves the rest to the long arithmetic. (6) `json.print` adds each part of the output to one text in place (`out = out + lead + key + ":"`: one append for a member's name, one for its value; it made a list of pieces and joined it). (7) `json.decode[T]` reads the text in one pass for the type: the new intrinsic `json.read_at[T](text, pos, depth)` (lowered like `from_at`, to `json.int_read`, `list_read`, `struct_read`, ...) gives the value and the position after it; a struct finds the start of each field's value while it skips every member (the members of the text that the type does not name are validated and skipped, the first of a repeated name counts, the order does not matter), and then reads each field where it starts; no `json.Value` and no path text is made. Anything the pass does not read (a syntax error, a value of the wrong shape, a float where an `Int` is expected, a character, an enum, a map with keys that are not text) makes `decode` read the text again through `json.parse` and `json.from_value`, which gives exactly the error it gave before (`tests/lib/json_fast.sq`: 511 texts, valid and wrong, on every kind of type, 0 different from the old library, whose output is `json_fast.out`).

**Windows x86-64** (the machine was shared with other work; best of 9 runs, CPU milliseconds in brackets; Rust 1.100 `-O`, `serde_json` 1.0 with `Value` and with a `#[derive(Deserialize)]` struct holding `value` only):

| 48 MB, 400,000 objects | before | after | Rust |
|---|---|---|---|
| `json.parse` + sum (generic) | 784 ms (766) | 346 ms (344), 2.3x | 495 ms (484) |
| `json.decode[List[Item]]` (typed) | 838 ms (828) | 123 ms (109), 6.8x | 73 ms (62) |
| peak working set, generic / typed | 638 / 681 MB | 492 / 64 MB | 375 / 55 MB |

The generic parse is 0.7 of Rust's `Value` parse (the goal was 1.5x); the typed decode is 1.7x of Rust's derived one, not the 1.2x aimed at: of its 123 ms, 23 are `fs.read_text` (read and validate), a bare scan that skips every member (`skip_value` of the whole text) takes 45, and the rest is the member names, the list of field positions and the `Res` and pair that each `read_at` returns (`@inline` removes them for the leaves of a record). `bench/perf/json_typed.sq`, `json_parse.sq` and `gen_text_inputs.py` are the benchmark. `tests/text_speed.rs` keeps the ratios (N against 4N is linear for `parse`, `decode`, `print`; a typed decode of one field is at least 1.5 times as fast as the tree; the typed decode of whole records is faster than the tree and its conversion) and the equality of results on every backend. Linux x86-64 (WSL, the input on a Windows drive, best of 5): generic 1,301 to 760 ms (peak 634 to 488 MB), typed 1,424 to 366 ms (677 to 60 MB). `json.print` of the 48 MB tree: about 0.5 s (it was 1.1 s); the appends are the cost (about 12 for each object).

### 7.32b: formatting 1M lines (2026-12-09)

The same benchmark (W10: a million `"line {i}: {i*i%1000000007} {i%97}"` joined with line feeds, then an FNV hash of the bytes) was 262 ms on Linux against 83 ms for Rust, 170 MB against 26 MB. **Audit** (`bench/perf/fmt_lines.sq` with a clock around each part; `siq sir`; `emit_show_int`, `emit_concat`): the lines 75 to 100 ms, `join` 42 to 130 ms, the hash loop 60 ms. `emit_concat` already makes one allocation of the exact size for all the parts of an interpolation, so the cost is in the parts: each integer is shown into a text of its own (an allocation, a division by 10 with `div` for every digit, a copy) and freed after the concatenation; and `join` pushed `"{x}"` for each element, which for a text was a one-part `concat`, that is a copy of every element, before it built the list of pieces.

**What changed.** (1) `"{x}"` of a text is that text and `"{n}"` of a number is its `show` (`lower.sq` `string`): no one-part `concat` (a copy). This took the copy of every element out of `List[Str].join`. (2) `emit_show_int` divides by 10 with a multiplication (the high half of `n * 0xCCCCCCCCCCCCCCCD`, shifted by 3) instead of `div`. Only the x86-64 helper changed; the arm64, riscv64 and wasm helpers divide with their own instructions, and the output is the same on all (`tests/lib/fmt_text.sq`, whose output was recorded with the compiler before: every width of integer, the extremes, `{s}`, `join`).

**Windows x86-64** (best of 9, a shared machine): 191 ms to 159 ms (Rust `-O` 80 ms: 2.0x; the goal was 1.5x), peak working set 173 MB to 112 MB (Rust 28 MB; the goal of 3 times the 25.7 MB of output is not met: the million line texts are 43 bytes in the 64-byte class of the allocator, 64 MB, and the list of pieces of the join is 16 MB). Parts: lines 100 to 75 ms, join 130 to 42 ms, hash 60 ms. Linux x86-64 (WSL, the input on a Windows drive, best of 7): 256 ms to 198 ms, peak 169 MB to 108 MB. **Not done:** interpolation with one allocation and the digits written straight into the result (a builtin that the arm64, riscv64, wasm and interpreter backends would each need), a 48-byte size class, `join` without the list of pieces, and the bounds check of `bs[i]` in the hash loop (the loop pass knows `List.len` and not `Bytes.len`: an `index_unchecked` for bytes touches the interpreter, `codegen`, `wasm` and the optimizer's lists of builtins), which is a quarter of the Rust gap. `tests/text_speed.rs` keeps the equality of the output on every backend and the linearity (250,000 against 1,000,000 lines).

### 7.32c: word count of 50 MiB, `split_iter` and `lines_iter` (2026-12-09)

The benchmark (W09: 52 MB of text, 9,074,076 words, 5,000 distinct; `split("")`, an ordered `Map` counts, the top ten) took 1.09 s on Linux against 0.55 s for Rust and 673 MB against 191 MB. **Audit** (peak working set polled while it ran, `bench/perf/wordcount_list.sq` and `wordcount_iter.sq`): the program keeps `words`, the list of all the words of the text, alive to the end because it prints `words.len()`: each word is a text of its own (a 16-byte header and the bytes, in one block of the allocator, and an 8-byte slot in the list), 9 million of them, which is the 693 MB; no change of `split` (a list with the exact capacity, a cheaper `Map`) can bring a program that holds the list under 250 MB, and the counting itself (`counts[w] += 1`, the hash of a text and one probe) allocates nothing.

**What changed.** `Str.split_iter(sep)` and `Str.lines_iter()` (`compiler/std/core.sq`: a struct `Pieces` that implements `Iter[Str]`, found by `for piece in text.split_iter(sep)`; the pieces, their order and the whitespace and `\r` rules are those of `split` and `lines()`, checked on 162 cases in `tests/lib/split_iter.sq`) give the words one at a time, and each is freed after its turn. `spec/topics/text.md` says so.

**Windows x86-64** (best of 7, shared machine): the list version 802 ms and 693 MB peak (the same as before the change: 693 MB), `split_iter` 544 ms and **54 MB** (Rust `-O` with a `HashMap`: 542 ms, 312 MB; the ordered map of Siqod keeps the same output as before). **Linux x86-64** (WSL, the input on a Windows drive, best of 5): the benchmark's program 2,328 ms and 673 MB, with `split_iter` 1,324 ms and 50 MB. `tests/text_speed.rs`: linearity of the list, the iterator and `lines_iter` (250,000 against 1,000,000 words), the iterator not slower than the list, and the equality of the pieces on every backend.

### P.13a: float lists, stores that are not calls, shared sub-expressions (2026-12-10)

An independent cross-language benchmark (x86-64 Windows, Rust `-O`) found four float programs behind Rust: `matmul_f64` (512 x 512 on `List[Float]`) 21x, `spectral_norm` 2.6x, `nbody` 2.6x, `fannkuch_redux` 2.1x. The four programs are in `bench/perf/float/` with their Rust twins.

**Audit (before any change), `siq build --target linux -g`, objdump.** (1) Every `xs[i] = x` on a `List[Float]` was `call list_set`: the inline store of `List.set` excluded floats, and a call made the register allocator keep every live float in a frame slot. (2) `xs[i]` on a `List[Float]` was `mov rax, [..]; movq xmm, rax`. (3) The out-of-line paths of `List.setfld`, `List.set` count as calls for the allocator (`builtin_kind` 1), so in the n-body pair loop 22 floats lived in frame slots. (4) `c[row + j] = c[row + j] + ...` computed `row + j` twice (two overflow tests), checked the index twice and loaded `b` from a frame slot. Measured, all four reproduced.

**Changes** (`codegen.sq`, `opt.sq`; no new syntax, no library or language change):

1. `List.set` of a non-reference element is one inline sequence for floats too: reference count test, bounds test, `movsd [list + idx*8 + 24], xmm`, the slow path out of line. `index` of a `List[Float]` loads into the xmm register of its result (`Buf[Float]` the same), without the trip through a general register.
2. The out-of-line paths of `List.set` (non-reference elements) and `List.setfld` (`Cold.CoCallKeep`, `setfld_slow`) save the caller-saved registers the function allocates (a 16-byte multiple on the stack, `save_live`) and restore them before they store the result, so the instruction is no call for the allocator (`builtin_kind` 0): the floats and integers of the loop stay in registers, and the cost is on the path that was already a call. Nothing else changes in the path: same helper, same traps.
3. `opt.cse` (new pass, run where `elem_cse` runs, not for wasm): within a block an `IBin`, `IUn`, `len` of a list and `index` of a `List` with a scalar element on the same operands as an earlier one is that one's value. The earlier one ran first, so a trap is taken there with the same message; an element read is the same value because a list value never changes (an update in place consumes the value). `Buf` is excluded (its copies share memory).
4. `List.set` after an `index` of the same list value and index value in the block has no bounds test (the length of a list value is fixed): `Gen.checked`.

**Results** (Windows x86-64, shared machine, best of 9 wall times including about 20 ms of process start, same sources; the compiler of the previous commit against this one; Rust `-O` is the `.rs` twin):

| program | before | after | Rust | ratio before | ratio after |
|---|---:|---:|---:|---:|---:|
| `matmul_f64` 512 | 558 ms | 194 ms | 33 ms | 17x | 5.9x |
| `nbody` 5 M steps | 703 ms | 433 ms | 279 ms | 2.5x | 1.55x |
| `spectral_norm` 2000 | 437 ms | 222 ms | 178 ms | 2.5x | 1.25x |
| `fannkuch_redux` | 354 ms | 300 ms | 173 ms | 2.0x | 1.7x |

The bits are those of Rust and of the old compiler (`4718374456118806216`; `-4628112441805714397 -4628112154650784330`; `4608417414589810198`; `73196 38`). The n-body pair loop has no stack access left; the inner loop of the matrix product went from about 38 to 20 instructions. The 8 `bench/perf/scaled` programs whose code changed (`counts`, `counts_hash`, `find`, `mapbuild`, `mapget`, `mapget_hash`, `set`, `sort`) are within noise (best of 40: `set` 23.8 / 25.0 ms, `find` 109.7 / 100.3 ms, `mapget` 112.5 / 108.9 ms).

**Not done, precisely.** (a) The element pointer of `b[i]` is still loaded for each field (19 loads of 100 instructions in the n-body pair loop): needs a value for the pointer that lives while nothing stores to the list (a builtin `List.eptr`, a field load from it, and the interpreter's counterpart) or a two-entry register cache in the code generator with a reload at the join of the out-of-line store path: P.13b. (b) `c[row + j]` keeps its test and the overflow test of the sum: a counted loop whose index is an invariant plus the counter needs `row >= 0 and row + n <= len(c)` before the loop and a copy of the loop without the tests (the loop is the only one to run when the test holds, the original when it does not, so a trap keeps its place and its message); the block parameters of the exit need one more parameter for each value the loop gives out: P.13c. (c) Two-wide SSE2 loops (`mulpd`, `addpd`; never a fused multiply-add; the lanes of an element-wise loop are independent, so the bits are the scalar ones; a reduction keeps its sequential order and is not vectorized) for loops over `List[Float]` and `Buf[Float]` whose iterations do not depend on each other: it needs P.13c first (the test before the loop is what proves the range of the paired access), and an alias proof between the lists written and read (the same SSA value, or a `mut` list against a plain one, are the cases that matter): P.13d. (d) The spill choice of the linear scan is still the farthest end: `b` of the matrix product, used only in the inner loop, still sits in a frame slot while `a`, used outside it, holds a register.
### P.13b and P.13c: the element pointer in a register, loops over `xs[row + j]` without tests, and what was tried and rejected (2026-12-10)

Items (a) and (b) of the "Not done" of P.13a. Items (c) (two-wide SSE2, P.13d) and (d) (the spill choice) are not done; (d) was tried and rejected, below.

**P.13b: the element pointer of `xs[i]`** (`codegen.sq`: `elem_ptr`, `keeps_elem_ptrs`, the `ec_*` fields). Within a block, the address of the element `xs[i]` of a `List` of structs, loaded for the first field read or store, stays in a register the allocator does not use (two pointers at a time, keyed by the list value and the index value) for the next `List.fld` and `List.setfld` of the same element. It is valid while the list is not grown, replaced or shared and the element is not replaced: a store whose list or element has another owner takes its out-of-line path, which copies the element and hands the cache the new pointers; anything but the accesses of `keeps_elem_ptrs` ends the entries. The n-body pair loop loaded the pointer 19 times in 100 instructions. The loop test is also repeated at the back edge on x86-64 (`go`): a loop header that is only a comparison and a branch takes its test along, so an iteration has one taken branch instead of two; the header's own copy stays for the entry. Two rules limit it: a loop whose body block divides integers by anything but a constant power of two does not take the test along (`(i * j) % 7` in `bench/perf/scaled/loops.sq`, a multiplication by the reciprocal, ran 28% slower with the repeated test, found by the gate below; three other integer loops, `& 7`, `(i + j) % 7` and `% 8`, ran 10 to 17% faster; why the first one loses is not established, it is not the alignment of the loop), and a header that branches back to itself is not rotated (`go` would not end).

**P.13c: loop versioning** (`opt.sq`: `version_loops`, `version_loop`, the second stage of `optimize_with`). An innermost counted loop (`for j in 0..n`, the counter from zero up, a constant positive step, no other exit) whose body reads or writes `xs[j]` or `xs[inv + j]` / `xs[j + inv]` with `inv` set outside the loop gets, before it, one test: `n >= 0`, `n <= len(xs)`, `inv >= 0`, `inv <= len(xs) - n` (the subtraction is `Int.wrap_sub`, which is the mark that a function is versioned already) for each pair of list and `inv`, at most four pairs. When it holds, a copy of the loop runs with `index_unchecked` and `Int.wrap_add` (no bounds test, no overflow test of the sum); when it does not, the original loop runs and traps where and how it always did (same index, same message, same output before it). The list of the test is the value that enters the loop (a list carried through the loop by `List.set` is the same root), so a store in the loop cannot change the length. Values the loop gives out are parameters of the exit block of both copies. A loop that must save fewer than two checks an iteration is left alone: the swap loop of `fannkuch_redux` (`perm[i]`, `perm[k - i]`, three or four iterations) lost 4% with one check gone and a test before every entry.

**Results** (Windows x86-64, a process pinned to one core at high priority, best of 21 wall times including about 4 ms of process start, interleaved; the compiler of `origin/main` before the change against the compiler after; Rust `-O` is the `.rs` twin, measured earlier on this machine):

| program | before | after | Rust | ratio before | ratio after |
|---|---:|---:|---:|---:|---:|
| `matmul_f64` 512 | 166 ms | 106 ms | 29 ms | 5.7x | 3.6x |
| `nbody` 5 M steps | 418 ms | 357 ms | 260 ms | 1.6x | 1.4x |
| `spectral_norm` 2000 | 221 ms | 208 ms | 172 ms | 1.3x | 1.2x |
| `fannkuch_redux` | 274 ms | 269 ms | 148 ms | 1.9x | 1.8x |

(An earlier quiet run of the same sources: matmul 158 to 101 ms, nbody 402 to 349, spectral_norm 215 to 197, fannkuch_redux unchanged.) The bits of the four programs are the old ones and Rust's. The inner loop of the matrix product has no bounds test and no overflow test left (two loads, `mulsd`, `addsd`, the store, the counter, the repeated test).

**The gate.** Every workload of `bench/perf/scaled` (15) and `bench/perf/float` (4), the compiler of `origin/main` against the compiler after the change, interleaved, best of 21, one core, high priority: no workload is more than 3% slower except `find` (below). The first attempt of this change failed the gate twice, which is why the two rules above exist: `loops` +28% (the division rule) and `fannkuch_redux` +4.7% (the versioning rule). Read with care: on a shared machine, best-of-9 wall times differed by 30% between runs of one binary (`fibcalls` +/-30%, `mapget_hash` -47%, with byte-identical programs for `fib` and `fibcalls`); only pinned, interleaved, best-of-21 numbers were used. No instruction counts were available (`perf` is not installed in the WSL distribution).

**`find` is a layout effect that is in the old compiler too.** `scaled/find` (95 ms before) measured 130 ms after, with the SIMD loop of `Str.find_byte` instruction for instruction the same in the old and the new code. Adding unrelated `print` calls at the end of `find.sq` (nine variants) moves the program between 95 ms and 139 ms with the old compiler (`97 139 133 95 133 132 100 133 131`) and between 85 ms and 150 ms with the new one: a cliff of about 40% that depends on where the code and data of the program end up (not on loop headers: aligning them to 32 bytes and replacing the padding by long no-ops changed nothing; the cause is not established, the alignment of the string data in the heap is the first suspect). It is not caused by this change and not fixed by it.

**Rejected: loop depth in the spill choice (item (d)).** Three variants of a loop-depth-weighted spill priority in the linear scan were built and measured. None helped `matmul_f64` (`b` of the product stays in a frame slot while `a` holds a register, and the inner loop was no faster for it), and one (the one that spills the current interval) made `find` about 40% and `spectral_norm` about 20% slower. Reverted; nothing of it is in the tree. What would help instead is not a better spill choice but fewer live values in the inner loop (an unchecked `List.set`, constant offsets as in `xs[j + 1]`, the `inv - j` shape of `fannkuch_redux`).

**Checked.** `compiler/tests/opt/elem_ptr.sq` (the pair loop of an n-body program with some part shared, the same index twice in one expression, `i == j` at run time, an element kept in a local while the list is updated), `compiler/tests/opt/loop_version.sq` and `opt_traps/loop_version_*.sq` (the cases that trap: `row` negative, one past the end, the count past the end, the list written in the loop, an overflowing `row + j`, a shared list) and `opt.rs` (the versioned shape, the loop that is not versioned, with and without the passes); equal on the interpreter and native with and without the optimizer.

### 7.35a: `sort_by`, `sort_by_mut`, `sort_cmp` without the copy-back (2026-12-10)

`sort_structs` (500,000 `Item { key, val }`, `xs.sort_by_mut(|a| a.key)`), found 8.6x behind Rust `-O`: `sort_by_mut` called the copying `sort_by` (a merge sort of positions in `List[Int]`s that `push` every element of every pass) and then wrote the 500,000 elements back with `list_set`, each a runtime call with a `dup` and a `drop`. Now `sort_by` computes the keys once, sorts the positions in flat buffers and gathers the elements once; `sort_by_mut` is `self = self.sort_by(key)` (a list that is already in order is not touched at all); `sort_cmp` keeps its merge (the same sequence of comparator calls as before, so even an inconsistent comparator gives the old result) on two `Buf[Int]`s instead of `List[Int]`s. For `Int` keys of 1,024 elements or more the positions go through a stable LSD radix sort (P.9) over (key, position) pairs: when the bits that differ between the keys and the bits of a position fit in 62 bits (keys below 2^41 for a million elements) a pair is one number, the key above the position, and two buffers carry the three passes; wider keys use four buffers. The branch is chosen when the program is lowered (`Int.int_keys`, `Int.key_int`: the type of the key is `Int`), so other key types (text, floats, tuples) go through the merge sort of positions and no program pays for the radix code. The permutation is applied by one gather into a new list and not by cycle-following with `set`: the element of a `List[Struct]` is a pointer, a `set` of it is the runtime call with the two reference-count updates, and the gather needs one `dup` per element (a random access to the object, which is what remains of the time).

Windows x86-64, best of 21 (the start of an empty program, 10 ms, included), Rust `-O` 1.100 with `Vec<Item>::sort_by_key`; peak working set:

| workload | before | after | Rust -O | after / Rust |
|---|---|---|---|---|
| `sort_structs` 500,000 structs by an `Int` key | 149.7 ms, 49.1 MiB | 61.8 ms, 45.3 MiB | 23.7 ms, 19.0 MiB | 2.6x, 2.4x |
| `sort_by` 300,000 `Int` keys (31 bits) | 42 ms | 8 ms | | |
| `sort_by` 300,000 text keys | 320 ms | 295 ms | | |
| `sort_by` 300,000 `Float` keys | 51 ms | 43 ms | | |
| `sort_by` 300,000 tuple keys | 219 ms | 208 ms | | |
| `sort_by` of a list in order (300,000) | 20 ms | 8 ms | | |

What is left in `sort_structs`: 15 ms is building the 500,000 structs, about 15 ms the radix passes over the 4 MB pairs, about 25 ms the gather (a random access to each of the 500,000 boxed 32-byte structs for its reference count; Rust moves 16-byte structs). The memory is the boxed structs (20 MiB with the list against Rust's 8 MiB); getting below 1.5x of Rust needs lists of structs stored inline, which this change does not do. The test `compiler/tests/sorting.rs` sorts inputs with many ties, sorted, reversed, all equal, empty and of one element, with keys of eight types, 100,000 elements, with the sorts of the library and with the merge sorts they replace (copied into the program), and stops at the first order that differs; the lines are the same on the interpreter, natively, on wasm and under qemu (arm64, riscv64).

### 7.35b: `parse_float`, and what `Float.to_string` costs (2026-12-10)

**`parse_float`**: `parse_float` over 1 M strings (8 samples: `3.141592653589793`, `-0.000123456789`, `6.02214076e23`, ...) was 3.3x behind Rust in the independent analysis. Audited first: all eight samples take the exact fast path already (mantissa below 2^53, power of ten within 22: one multiplication or division), so the Eisel-Lemire algorithm would not move this benchmark; the cost was the code around the fast path. The disassembly of `parse_float_quick` showed the digit loop at about 55 instructions a character, with twelve loads and stores of the frame in it (six loop-carried variables: `i`, `m`, `digits`, `scale`, a point flag and a flag for a digit seen); `parse_float` was one big function, so each call went through the runtime to allocate the `Opt[Float]` and `unwrap` freed it; `pow10_exact` was a call. Now: `parse_float` is a small `@inline` function (the quick path, else `parse_float_long`, the former code with long arithmetic), so the `Opt` of `parse_float(...).unwrap()` is scalar-replaced and there is no allocation; the scanner is three short loops (integer digits, fraction digits, exponent digits) with two or three live variables each, the digit is `b & 15` after the range test of the byte, the accumulation is `wrap_mul`/`wrap_add` because the test `m > 900719925474099` before each digit keeps `m` below 2^53 (the overflow tests could never fire), and `pow10_exact` is `@inline`. The results are the same: 10,000,960 strings of twelve shapes (short integers, up to 15 digits, mantissa below 2^53 with exponents within 22, 16 to 25 digits, large and small exponents, the neighbourhood of the subnormals, the decimal text of random doubles, midpoints between two doubles with a digit more or less, runs of 9 and 0, leading and trailing zeros, odd exponent forms, malformed text; `compiler/tests/tools/gen_floats.py`) give the bits of Python's `float()`, and `none` where Python refuses or the language does (`inf`, `nan`, `1_000`, spaces); `compiler/tests/parsefloat.rs` runs a checked-in sample of 6,096 of them on the interpreter and natively. Windows x86-64, best of 31, the start of an empty program (about 10 ms) included, Rust `-O` 1.100:

| workload | before | after | Rust -O | after / Rust |
|---|---|---|---|---|
| `parse_float` 1 M strings (`bench/perf/parse_float.sq`) | 45.4 ms | 29.8 ms | 18.9 ms | 1.6x (was 2.4x) |

What is left is the loop in the checked byte reads (two compares and a branch per byte), the overflow-checked counters and the `jo` after each `sub`: about 24 instructions a character. Getting under 1.2x needs eight bytes at a time (the multi-byte loads of item 3 on `Str`, a SWAR conversion of eight digits). Not done: Eisel-Lemire for mantissas of 16 digits and more or exponents beyond 22: those still go through `parse_float_long`, which is exact and slow: 200,000 strings of 17 to 19 digits take 777 ms, 3.8 microseconds each (Rust about 30 ns), and every double that another program printed with its shortest round-trip digits has 16 or 17 of them. It needs a 64 x 64 -> 128 bit multiplication (four 32-bit products, no intrinsic is needed) and a table of 128-bit powers of five (651 entries, written by a script in `compiler/tests/tools`), which is P.14b.

**`Float.to_string` (and `"{x}"`)** measured, because the task said to: 1 M floats (a third random bit patterns, a third `i * 0.37`, a third `n / 1000.0`) take 5,370 ms against Rust's `{:?}` 85 ms, 63x, with identical text (the total length of the 1 M strings is the same). Per float: 13.5 microseconds for a random bit pattern, 1.3 to 2 microseconds for `0.37 * i`, `n / 1000.0` and whole numbers. `shortest_digits` is the Steele and White (dragon) algorithm on lists of 32-bit limbs: every digit is three multiplications by 10, a subtraction loop, two comparisons and an addition, each building a new `List[Int]`. This is the largest gap of the three items and it is not fixed here: it needs Ryu or Grisu3 with the present code as the exact fallback (the output must be identical on 10^7 random floats), which needs the same 64 x 64 -> 128 bit multiplication as Eisel-Lemire (an intrinsic with the `mulq`/`umulh`/`mulhu` of the three targets, or four 32-bit products). Recorded as item P.13.

**Corrections of earlier numbers** (measured on x86-64 Windows, Rust 1.100, best of 15, the start included): `Map.get` (10 M lookups, `scaled/mapget_hash.sq`) 0.098 s against Rust `HashMap` 0.080 s, 1.2x (the P.8 text said 1.4x slower; the analysis measured 0.85x on its machine; the ratio moves between 0.85x and 1.4x with the machine and the Rust version, the P.8 and 2.7b1 sentences now say so); `fibcalls` 0.428 s against 0.365 s, 1.17x, and the cause is LLVM's loop for `fib(n - 2)` (see the correction in P.12 above).

### P.14b: `Float.to_string`, `parse_float` and text written into one buffer (2026-12-10)

**What changed.** (1) `Float.to_string`, `F32.to_string` and `"{x}"` are Schubfach: one 64 x 64 -> 128 bit multiplication (`float_mul_hi`, four 32-bit products, so every backend and the interpreter have it) of the scaled boundaries by a table of 126-bit approximations of powers of ten (`float_powers`, 667 entries for 10^-324 to 10^342, shared with `parse_float`, written and verified against exact integers by `compiler/tests/tools/gen_float_table.py --check`, a test in `compiler/tests/floattext.rs`), then the shortest digits in the interval and the point placed like Rust's `{:?}`. The old dragon code stays in `compiler/tests/floattext` as the reference. (2) `parse_float` takes the quick path of P.14a, then Eisel-Lemire (`float_el`, same table) for 16 digits and more or exponents beyond 22, falling back to the exact long arithmetic (`parse_float_exact`) only when the 128-bit product does not decide the rounding. (3) `Bytes.hex`, `hash.hex`, `Int.radix`, `base64.encode_bytes`/`decode_bytes`, `url.encode`/`decode` and the ASCII mappers write into one `Buf[U8]` and end with `text_unchecked` instead of building one `Str` per character; `hex` and the base64 decoder read a table with one byte per class rather than a chain of range tests.

**Equality with what was there.** Float text: the old reference and the library agree on the special values, the neighbours of every power of two and of ten, and 11,449,000 random floats of five kinds in five chunks (`check.sq N STRIDE SEED`), `Float` and `F32`, on the interpreter and natively; 0 differences. Ties: two shortest candidates equally close are resolved as before (the larger digit); Python's `repr` rounds them to even, so about 1 float in 10,000 differs from it in the last digit (the text sheet says so). `parse_float`: 10,000,960 strings (`gen_floats.py`, ten chunks) equal to Python's `float()`, 0 differences, the checked-in sample runs in `compiler/tests/parsefloat.rs`. Hex, base64, url and radix: identical output to the old library on random bytes of every length 0 to 300 and on 4 MiB, error texts of the decoder included.

| workload (Windows x86-64, best of 7 to 15, start included) | before | after | Rust -O | after / Rust |
|---|---|---|---|---|
| 1 M floats to text (`scaled/floattext.sq`) | 5,558 ms | 215 ms | 182 ms | 1.2x |
| 1 M `parse_float`, 17 to 19 digits, exponents -300 to 300 (`scaled/parselong.sq`) | 7,452 ms | 162 ms | 93 ms | 1.7x |
| 4 MiB hex + base64 + decode (`scaled/hexb64.sq`) | 584 ms, 591.6 MiB | 90 ms, 24.5 MiB | 56 ms, 25.6 MiB | 1.6x, 0.96x |

Phases of the 4 MiB bench (inside the program, best of 15): `hex` 28 ms with the branchy digit test, 11 ms with the table; `base64.encode_bytes` 8 ms; `decode_bytes` 42 ms with the chain of range tests, 18 ms with the table. Peak memory is the three outputs (8 MiB hex, 5.6 MiB base64, 4 MiB decoded) plus the input. Audited and left as they are: `Str.upper`/`lower` (blocks of 64 KiB through `map_block`), `Str.repeat`, `join_all`, `replace` (chunks of 8,192 parts joined as they come): no per-character allocation. What is left: the digit loops read bytes with a bounds test each (P.14c, multi-byte loads), and `Float.to_string` of random bit patterns is dominated by the 17-digit generation, not by allocation.

### P.15: more registers and other spill victims for the x86-64 allocator, both rejected (2026-12-11)

Items 9.41 and 9.42. The theory was that portable SHA-256 trails Rust because x86-64 has 9 allocatable registers (24 live words). Both experiments were built, measured and reverted; nothing of them is in the tree.

**Offline bound (9.42).** Maxlive of the integer intervals, and of those across calls, against the spills, for every function of the compiler (4,099 functions) and of the benchmarks (47): the hot functions need 22 to 31 integer registers at once (`sha256_compress` 29, `sha512_compress` 29, `chacha_block` 25, `poly1305` 31, `fannkuch` 27), so no spill rule can keep them in 9 registers; only 2 spilling functions (3 values) have Maxlive at most 9 and at most 5 values across calls. 656 functions have Maxlive at most 9 and still spill, because their values across calls may only use the 5 callee-saved registers: a different limit, not a victim choice.

**9.41, more registers.** (a) r10: its scratch uses in the code generator (the second operand register of `List.setfld`, the closure trampoline, `prof.sys_frame`) go to r11 on x86-64; the cold paths save it with the other caller-saved registers (`save_live` follows the allocator's list). (b) rcx and rdx as well: an interval may take them when no instruction between its start and its stop uses them (`cd_safe`: constants, integer `+ - & | ^`, comparisons, shifts by a constant, `Int.rotr32/64` by a constant, 64-bit `wrap_add`/`wrap_sub`, multiplication but the unsigned 64-bit one; those emit code in rax, r11 and the registers of the operands; every other instruction counts as using both); a call's second result in rdx (`pair.*`) is protected from the call to its use; the extra registers are chosen last. Same sources, one pinned core, interleaved, medians (minimum in brackets) of 11-15 runs:

| program | base | r10 only | r10, rcx, rdx |
|---|---:|---:|---:|
| SHA-256 twice and SHA-512 of 64 MiB, portable | 719 ms | 0.983x | 0.920x (0.918x in the whole-set run) |
| ChaCha20-Poly1305 seal of 16 MiB | 132 ms | 0.984x | 0.889x to 0.959x |
| `fannkuch_redux` | 258 ms | 1.010x | 1.044x |
| `spectral_norm` | 199 ms | 1.009x | 1.037x |
| `nbody`, `matmul_f64`, `collatz`, `sort_structs` | | within 2% | within 2% |
| 15 of `bench/perf/scaled` | | | within 2%, `mapget` 0.95x, `parselong` 0.97x |

`sha256_compress` went from 884 to 598 frame accesses (of 3,595 instructions) and 12 more registers' worth of the schedule stays in the frame; the speed-up is 8%, not the 1.2-1.6x of the item: the 16 words of the schedule window do not fit in 12 registers either, and the loop is not limited by the loads. So the register count is not what keeps the portable SHA-256 at a third of Rust's speed (the rest is not found: the rotates are `mov` and `ror` of two operands where Rust uses the three-operand `rorx`, which is one candidate). The two losses are layout: the hot loops of `spectral_norm` and `fannkuch_redux` have the same instructions except one `mov`, and the padding before the loop header changed (14 `nop`s executed at every entry of the short inner loop of `fannkuch_redux`). Rejected: a gain of 4 to 11% on code that only runs where the CPU has no SHA instructions, against a class of silent bugs (any emitter that uses rcx or rdx as a scratch must be on the clobber side; the whitelist is audited by hand) and two regressions.

**9.42, the spill victim.** The rule today spills the active interval that ends last. Tried, each built into the compiler and measured on SHA-256, ChaCha20, `spectral_norm`, `nbody`, `fannkuch_redux`, `matmul_f64`, `sort_structs`, `collatz`, `find`, `mapget` (the machine was shared with other builds: medians varied by 30%, so only minima are used): (1) the interval whose next use is farthest; (2) the one with the fewest uses; (3) the one with the smallest sum of 10^depth over its uses and its definition (depth from the back edges of the block order); (4) that sum per unit of remaining length; (5) the count of uses per unit of remaining length. Minima against the base compiler: (2) and (3) make SHA-256 40% and 70% slower (742 ms to 1,056 and 1,032 ms); (1) and (4) are within 3% everywhere; (5) gives SHA-256 3%, `fannkuch_redux` 9%, `mapget` 3% and `find` 27% faster, but `find` is the layout cliff of P.13b (the code is the same SIMD loop) and the run to run noise of the others was of the same size, so it is not a win that can be told from noise. As P.13b found for the loop depth alone, the allocator does not split live ranges: a spilled interval lives in the frame from its definition, so any rule weighs a whole interval, and the choice matters little when the function needs three times the registers it has. What would help is live-range splitting (the interval in a register around the inner loop, in the frame outside it), which is not an experiment of this size.

### 9.56: word-wise runtime helpers (2026-12-11)

`copy_bytes`, `str_eq` and `str_cmp` moved and compared one byte per turn. Now: 8 bytes a step with the last word again, 4-byte pairs for 4 to 7 bytes, bytes for up to 3; `str_eq` and `str_cmp` return at once for one object; an `eq` against a literal of up to 16 bytes is the length and immediate words in line (x86-64 and AArch64; RISC-V keeps bytes). Interleaved A/B against the compiler before the change (15 runs each, order alternating, medians; the machine was shared): text micro program (join, `== "lit"`, `<`, `starts_with`, 600,000 rounds) 47.0 to 32.6 ms (-31%); `strings.sq` 10.1 to 9.1 ms (-10%); `fmt_lines.sq` 146.5 to 136.0 ms (-7%); `wordcount_list.sq` 233 to 227 ms (-3%); `wordcount_iter.sq` 187 to 184 ms (-1.4%); `maps.sq` 24.7 to 25.0 ms and `json_parse.sq` 294 to 296 ms (noise); compile of `selfhost/` 24.66 to 23.08 s (-6.4%, 7 runs). Scaled programs without texts: -2% to +3.5% in both directions with spreads of 10 to 30% of the median (`loops` +2.4%, `floattext` +3.5%, `counts` +1.9%, `hexb64` -11%, `find` -1.6%): the code of the runtime moved, the programs did not change. **Rejected on the way:** a word loop with the overlapping last word for the small cases of `str_eq` (a tail of 1 to 7 bytes after a loop): it needs the start of the text in a register, the pair of 4-byte words is as fast and needs none. The word compare of `str_cmp` ends in the byte loop at the first word that differs, not in a byte swap and a compare of words: the swap is one more instruction on x86-64 and a software sequence on RISC-V, and the byte loop runs at most 8 turns there.

### 9.57: bit operations as instructions (2026-12-11)

`popcount`, `leading_zeros`, `byte_swap` and `reverse_bits` were Siqod code; they are builtins now (x86-64 `popcnt` when the CPU has it, `bsr`, `bswap`; AArch64 `cnt`, `clz`, `rev`, `rbit`; wasm `popcnt`, `clz`; RISC-V and the reversals on x86-64 and wasm in generic code). Interleaved A/B against the compiler before the change, 7 runs, medians, 30 M draws of an LCG and one operation each (the loop alone is 32 ms in both): `popcount` 62.9 to 38.9 ms (the loop and the call included: 1.0 to 0.23 ns an operation), `leading_zeros` 196.4 to 54.2 ms (5.5 to 0.75 ns), `byte_swap` 165.2 to 56.4 ms (4.4 to 0.8 ns), `reverse_bits` 1073 to 59.5 ms (35 to 0.9 ns), `rotate_left` 54.1 to 55.0 ms and `trailing_zeros` 45.5 to 46.0 ms (no change: the shift pair of the old `rotate_left` was already as fast as `ror` in this loop, `trailing_zeros` was an intrinsic). `bench/perf/bits.sq` (all five operations in two loops of 20 M, 64 and 32 bits): 1,146 to 186 ms (6.1x). The library programs that could use them do not: `crypto_speed.sq` 10.17 to 10.09 s and `zstd.sq` within noise. With the CPU instructions switched off (`crypto.use_hardware(false)`): 74.0 ms against 56.1 ms for the old Siqod body (a call of the routine, not inlined code); the same digests.
**Not done:** `lzcnt` (behind the feature test: the `bsr` form is four instructions, `lzcnt` would save three; measured 0.75 ns an operation without it), Zbb on RISC-V (the base has none; a later item may test `riscv_hwprobe`), `rotate_left` of 8 and 16 bits as `rol` (no use found), the SIMD `popcount` of a list (9.94-like loop idioms).

### P.16: waiting in the scheduler costs nothing per turn: timers in a heap, sockets with epoll (2026-12-11)

Item 9.58, found by reading `task.sq` and then measured: the timers were two unsorted lists (`timers`, `until`) that every scheduling turn scanned for the first time and rebuilt, the waiting sockets were two lists that every turn handed to `poll` (copied into an array by the runtime, scanned by the kernel, scanned again for the answer) and rebuilt when one was ready. A server with N idle connections paid O(N) for every turn of every other task.

**The benchmark** (`bench/tasks/idle.sq`, native): `conns N R` holds N idle TCP connections (a task for each on the server side, waiting with a 30 s limit) and runs R round trips of one other connection beside them; `timers N R` holds N tasks that sleep 30 s and runs R round trips of two tasks over channels. Round trips a second, medians of three runs, the binary before and after interleaved (Linux is WSL 2; Windows is Windows 11):

| waits | Linux before | Linux after | Windows before | Windows after |
|---|---:|---:|---:|---:|
| `conns` 100 | 11,811 | 34,396 | 13,804 | 14,802 |
| `conns` 1,000 | 1,143 | 31,826 | 950 | 974 |
| `conns` 10,000 | 239 | 40,739 | | |
| `conns` 20,000 | 272 | 37,524 | | |
| `conns` 3,000 | | | 95 | 113 |
| `timers` 300 | 147,867 | 566,628 | 209,234 | 1,923,890 |
| `timers` 30,000 | 1,160 | 481,322 | 1,190 | 1,754,384 |
| `timers` 100,000 | 379 | 763,604 | | |

The last version (below) on Linux, one run each, `conns` 10 / 100 / 1,000 / 10,000: 39,452 / 44,198 / 44,590 / 45,448 a second (25 to 22 us a round trip, flat in N); on Linux `conns` 10,000 was 4,182 us a round trip before.

**What changed.** (1) Timers are a binary heap of (time, number of the wait, task) kept in three lists, with the heap place of each task, so a wait is put in and taken out (woken by a socket, `unpark`, cancelled) in O(log n) and the first time is the top. The heap is indexed, not lazy: a connection that reads in a loop with a 30 s limit would leave a dead entry for each read until its time came. Tasks of equal times wake in the order they started waiting, as the stable sort they replace did. (2) Waits for sockets: the place of each task in the two lists (`ipos`), a wait taken out by moving the last one into its place, and a number for each wait (`iseq`): what is ready is sorted by it, so tasks wake in the order they started waiting as before, though the lists are no longer in that order. Per socket the tasks waiting for it are a chain (`fdh`, `inx`) with counts of readers and writers, so `sys_wake_socket` (a close) looks at the waiters of that socket and not at all of them. (3) epoll for native programs on x86-64 Linux: three intrinsics, `task.sys_epoll_new`, `sys_epoll_arm` (EPOLLONESHOT: `EPOLL_CTL_MOD`, `ADD` when the socket is not known) and `sys_epoll_wait` (the runtime routines `epnew`, `eparm`, `epwait` of `netsys.sq`, raw system calls; at most 256 events, and the scheduler asks again for a full answer so that all that are ready wake together, in the order of their waits). A wait arms its socket once; an event is delivered once; a socket that nobody waits for any more is not armed again. The interpreter, `wasm`, and every other target (Windows, macOS, the arm64 and riscv64 Linux ones, Android, iOS, freestanding) answer -1 from `sys_epoll_new` and go on polling, so their order of wake-ups and their output are those of the interpreter. (4) epoll is used only while at least 64 tasks wait for sockets (and until fewer than 24): with a few waits one `poll` over all of them is cheaper than a call to arm each wait and a call to wait, and the one-shot numbers below stay where they were. (5) Closing a connection or a datagram socket wakes the tasks that wait for it (`Conn.close`, `Udp.close` call `sys_wake_socket`, as `Listener.close` did): `poll` reports a closed descriptor, epoll forgets it. A socket the system refuses to watch (closed by another thread between the failed read and the wait) wakes its waiters at the next look, as `poll` would have.

**The order of wake-ups and `--sim`.** Unchanged: ready sockets first, in the order the tasks waited, then times, in the order of the times, those of one time in the order they waited. The tests `net_idle.sq` and `task_timers.sq` check it (300 sockets written to in the reverse order; sleepers started in turn; 40 waits given the very same moment), equal on the interpreter, which polls, and natively, which uses epoll on Linux. `sim.draw` and the clock are read as before (the clock is read when there are timers, at the same places).

**What it did not do then** (macOS, the other Linux targets and Windows came later: "The Windows runtime waits with socket notifications" at the end of this file). Windows: `WSAPoll` stays and is linear in the sockets (the table above: 113 round trips a second with 3,000 idle connections, which is the system call; IOCP, or the `AFD` poll that `wepoll` uses, is not done). macOS: `kqueue` is not done (no Mac seed here: nothing was run). Linux on arm64 and riscv64, Android: `poll` (`epoll_wait` is not in the table of those system calls, `epoll_pwait` is). With other threads the scheduler still copies the waiting sockets before it polls (epoll: nothing to copy). The `fdh` table has an entry for every socket number below 1,048,576 that was waited for.

**One-shot numbers do not move** (R.4g, R.4o; `bench/tasks/http.sq`, requests a second, medians, before and after interleaved; Windows 3 runs, Linux 3 runs and, for the two kept-connection lines, 8): Windows 1 x 1,000 1,736 / 1,722; 4 x 250 2,232 / 2,207; 16 x 100 2,065 / 2,162; kept 4 x 250 22,773 / 22,254; kept 16 x 100 22,183 / 21,601. Linux 1 x 1,000 8,139 / 8,509; 4 x 250 9,541 / 8,969; 16 x 100 9,834 / 9,991; kept 4 x 250 (8 runs) 38,342 / 37,629; kept 16 x 100 (8 runs) 39,568 / 40,230. A first run with epoll for every wait was 6 to 14% slower on the kept lines; that is what the threshold of 64 is for.

### P.17: no Nagle stall for pieces written one after another: `TCP_NODELAY` on every connection (2026-12-11)

Item 9.60. No TCP option was ever set, so a program that writes a response in pieces (the `http` streaming path: `Exchange.start`, then `Writer.write`, then the end of the chunked body; HTTP/2 writes a HEADERS frame and DATA frames one by one; `tls` writes the records of one call together) sends the second small segment only when the peer has acknowledged the first, and a peer that delays its acknowledgements (Linux: about 40 ms) makes every such response take that long. The benchmarks of R.4g and R.4o cannot show it: their server answers with `send`, one write for the head and the body, and a connection per request.

**Reproduced first** (`bench/tasks/stall.sq R [one]`, native, one kept connection, a server that answers through `serve_stream` with `start`, two `write_text` and `end`, a client that reads it, time of one request): Linux (WSL 2) before the change, 3 runs of 200 requests, median 43,995 / 43,996 / 43,998 us; the same server answering with `send` ("one"): 29 us. After: 51 / 51 / 49 us for the three-write response (29, 30, 30 us for `send`). Windows before: 75 / 98 / 75 us, after: 75 / 75 / 75 us; the Windows loopback has no stall to remove (the test only keeps it from appearing).

**What changed.** `net.connect` and `Listener.accept` set `TCP_NODELAY` on every connection (`sys_opt`, level 6, option 1: the same numbers on Linux, macOS and Windows; a failure is ignored, the connection works with Nagle's algorithm on); `Conn.set_nodelay(false)` turns it back on for a writer that sends a stream in tiny pieces and does not mind the delay. `Conn.write_parts(parts)` writes a list of `Bytes` in one `write` (put together first, so no `writev` or `WSASend` with several buffers: one copy, one system call, one segment where it fits); no function of the library needed it (every one-shot path, the `ws` frame, the `tls` records and the `pg` messages were already one write), it is for the code of a program that writes a head and then a body. `net.listen_with(host, port, net.ListenOptions { backlog, reuse_port })`: the backlog was a constant 128 in the three runtimes of `netsys.sq` (Linux `listen`, Windows `listen`, macOS `listen`); it is now the `Bytes` that `sys_listen` gets (28 bytes of address, then the backlog and the flags as 4 bytes each; 0 is 128), and above 200 Windows is given `SOMAXCONN_HINT` (the negated number; a plain 1,024 is cut to 200 there: 300 loopback connections that nobody accepted stopped at the 200th). `reuse_port` sets `SO_REUSEPORT` before the bind on Linux (a second listener on the port: `ok`; without it `InUse`); Windows and macOS do not set it (a second bind fails with `InUse`).

**One-shot numbers do not move** (R.4g, R.4o; `bench/tasks/http.sq`, requests a second, medians, before and after interleaved): Linux (8 runs each, before = the tree of 9.58 alone): 1 x 1,000 8,760 / 8,902; 4 x 250 10,400 / 10,364; 16 x 100 11,718 / 11,359; kept 4 x 250 37,257 / 36,539; kept 16 x 100 36,679 / 33,162 (the runs of one binary on that line range from 24,856 to 38,943: a shared machine). Windows (8 runs on the first two lines, 4 on the others): 1 x 1,000 3,316 / 3,142; 4 x 250 3,627 / 3,542 (two more `setsockopt` for each connection that a request makes; each binary's own runs spread from 3,074 to 3,448 on the first line); 16 x 100 3,696 / 3,490; kept 4 x 250 26,779 / 26,511; kept 16 x 100 26,812 / 28,290. The changes are inside the spread of the runs, except possibly the 2 to 5% of the connection-per-request lines on Windows.

**Not done.** `writev`, `sendmsg` and `WSASend` with several buffers (a copy in `write_parts` instead); `sendfile`; socket buffer sizes; a reuse-port accept per thread of the library itself (the option is there, a program starts its listeners); the macOS runtime has the backlog change but was not run (no Mac seed on this machine).

### 9.61: `match` and comparison chains as one dispatch (2026-12-11)

A `match` was a chain of tests: every arm loaded the tag again (`cse` is block-local), compared it and branched, so the arm of the 20th variant paid 20 compare-branch pairs, and a `match` on texts called the text compare once per arm (`keyword()` of the lexer: up to 45). `TSwitch` existed, but only the state machines of `coro.sq` made one. The new pass `dispatch` (in `opt.sq`, run with `branch`) finds a run of tests of one value, each on the failing edge of the one before and nothing but the test (pure instructions) in between, and makes it one `switch`: tags of an enum (the tag loaded again in each arm is one subject), integers and characters against constants, from three tests on; the first of two equal constants decides, and a `match` that is exhaustive loses its last test (the default was `unreachable`). A run of four or more texts is a switch on the length, then (three or more of one length) on the first byte, then the one text compare. Nothing that can trap is skipped (the test blocks hold only constants, tags and compares) and no test is moved past another. The code generator turns up to four distinct constants of a `switch` into compares in turn as before and more into a binary search over the sorted constants (leaves of three compares); a constant that does not fit 32 bits goes through `rcx` (the old chain cut it to 32 bits, which no program had met, because the state machines only use small tags).

Interleaved A/B against the compiler before the change (15 runs each, alternating, medians with minima in brackets; Windows x86-64, a shared machine):

| program | before | after | |
|---|---:|---:|---:|
| `bench/perf/keywords.sq` (the 45-arm `keyword()` of the lexer, 6 M identifiers, a third of them keywords) | 666.7 ms (656.6) | 145.7 ms (143.0) | 4.6x |
| `bench/perf/scaled/dispatch.sq` (24-variant enum interpreter, 150 M steps) | 1,068 ms (852) | 526 ms (426) | 2.0x |
| `strings.sq`, `fmt_lines.sq`, `maps.sq`, `json_parse.sq`, `wordcount_list.sq`, `wordcount_iter.sq` | | | within +-5% at the medians, +-3% at the minima (noise: the code of the runtime and the library has no run of tests of this shape) |

The keyword function in steps (7 to 21 runs, same machine): chain of 45 compares 760 ms, switch on the length only 228 ms, length then first byte 150 ms. The compiler grows by 1.2 percent (22.9 to 23.2 MB, the pass is 400 lines). The compile time of `selfhost/` is not moved: three interleaved series of 5 to 7 runs on a busy machine (single runs between 33 and 106 s) could not tell it, and a fourth of 9 runs on a quieter one gave medians of 34.9 s before and 34.1 s after, minima 30.6 and 32.0 s (the pass costs one scan of the terminators of a function a round).

**Rejected, with numbers.** A jump table on x86-64 (the value less the lowest constant, one unsigned compare for the default, `lea` of the table, `movsxd`, `add`, `jmp rax`, the 32-bit distances after the jump; dense constants only, at most three slots a constant, five constants or more): on the 24-variant interpreter 1.13x (median) and 1.08x (minimum) slower than the binary search, 1.06x and 1.08x slower on a program of 48 instructions that repeats (a predictable one); the dependent loads and the five extra instructions cost more than the two or three well predicted compares of the search, and the table keeps its range check. Built, measured and removed; AArch64, RISC-V and wasm `br_table` were not tried (the x86-64 result is the reason not to start there). **Not done:** a switch on `Str` first characters beyond one byte, the same dispatch for `Opt`/`Res` of two arms (below the three tests), a decision tree over the nested patterns of a tuple.

### 9.67: one-compare range tests (2026-12-11)

`x >= lo and x <= hi` with constant bounds was two compare-branch pairs (the SIR has no unsigned compare on `Int`; only the checks of lists and `byte_at` used the one-compare form). Now, in the code generator before the blocks of a function are emitted (`range_plan` in `codegen.sq`): a block that ends in a `branch` on an integer compared with a constant bound, whose true edge leads to a block that holds only constants and the compare of the same value with the opposite bound and that nothing else enters, both failing to the same block (empty jump blocks looked through), no edge arguments, becomes `lea r11,[x-lo]; cmp r11,hi-lo; jbe` (`cmp x,hi` when `lo` is 0), the second block and its own jump-only failing block are left out. Bounds within 2^30 either side of zero, `lo <= hi`, `hi - lo` under 2^31, unsigned types with `lo >= 0` (so the identity `lo <= x <= hi  <=>  x - lo <=u hi - lo` holds in the 64 bits the registers hold for every width); any of `>=`, `>`, `<=`, `<`, either bound first. The comparisons cannot trap and nothing is between them, so what runs is the same. Not done for the target of a back edge (the loop test is repeated at the end of the loop by `go`), for the first block of a function with an early leaf exit, and in profiled programs. All three targets use it (`lea`, `cmp` and `jcc` of the portable assembler); the machine code of `ranges.sq` shrinks by 1.7 percent on x86-64, 1.2 percent on AArch64 and 2.1 percent on RISC-V.

Interleaved A/B against the compiler before this change (21 runs, alternating, medians with minima in brackets; the machine was quiet this time):

| program | before | after | |
|---|---:|---:|---:|
| `bench/perf/charclass.sq` (a purpose-built micro: digit and letter ranges, white space and punctuation runs, 26 M bytes) | 209.4 ms (207.6) | 193.8 ms (192.6) | -7.4% |
| `fmt_lines.sq` | 144.7 ms (138.0) | 143.1 ms (135.5) | noise |
| `json_parse.sq` (31 runs; 21 runs gave 304 to 314 ms, 1.03x) | 330.3 ms (292.1) | 320.7 ms (295.2) | noise (0.971x median, 1.011x minimum) |
| `keywords.sq` (no ranges in it) | 144.4 ms | 144.6 ms | noise |
| `siq lex` of 10 MB of the compiler's own sources and the library (1.8 M tokens, one process) | 605 ms (510) | 562 ms (513) | noise (spread 510 to 1,180) |
| compile time of `selfhost/` (9 runs) | 30.7 s (27.0) | 30.3 s (27.8) | 0.985x median, 1.03x minimum: no change |

The item named `siq lex`, `json_parse.sq` and the self-compile as the measures: none of the three moves measurably (the lexer's own tests are in small functions that return a `Bool`, `is_digit` and `is_alpha`, and its time is mostly building the tokens). The gain shows where a loop is made of such tests (`charclass.sq`), about 7 percent.

**Rejected, with numbers.** The second half of the item, a run of `x == c` on at most six constants within a span of 64 as a bit mask. Built on top of the dispatch of 9.61 (all the cases of a `switch` to one block, four or more, span under 64): `lea r11,[x-lo]; cmp r11,span-1; ja default; mov rcx,r11; mov rax,mask; shr rax,cl; and eax,1; jnz target` (a shift and an and, not `bt`: the assembler has none and the variable shift is the portable form), against the compares in turn: `charclass.sq` 292.6 against 293.4 ms (1.002x median, 1.009x minimum, 21 runs): the six-compare chain of the punctuation and the eight-constant chain of the operators are compare-and-branch pairs that are well predicted here and take one micro-op each, the mask test is eight instructions with a dependent chain (an explanation, not measured further). Built, measured and removed. **Not done:** the value-producing `and` (a function returning `b >= 48 and b <= 57` that is not inlined makes two branches and a join of a `Bool`; a range test as a value needs `setbe` and a pattern in the SIR), the `or` form (`x < lo or x > hi` is one test with the failing edges swapped).

### 9.20 S0: what flat storage of structs in a `List` would gain (2026-12-11)

**Setup.** `bench/perf/flat.py` runs four workloads in three forms interleaved (A B C A B C ..., 11 rounds): the program as a user writes it (`List[Struct]`, one heap object per element), the same program written by hand on flat buffers (`<name>_flat.sq`: `Buf[Int]` and `Buf[Float]` with a stride, so it pays the bounds test and the copy-on-write check of every access, and the generic code the compiler would generate for a flat list does not), and the Rust twin (`rustc -O`). The outputs are bit-identical in all forms (the checksums are printed and compared by the script). Windows x86-64, a shared machine: the minimum of 11 runs is used (the medians are 3 to 20% above and noisier), peak working set read after the process ends.

| workload | boxed `List[Struct]` | hand-flat | Rust | boxed / Rust | flat / Rust |
|---|---|---|---|---|---|
| `sort_structs` 500,000 `Item { key, val }`, `sort_by_mut(\|a\| a.key)` | 63 ms, 45.3 MiB | 31 ms, 22.3 MiB | 25 ms, 20.6 MiB | 2.5x, 2.2x | 1.24x, 1.08x |
| `nbody` 5 M steps, 5 bodies of 7 `Float`s (`float/nbody.sq`) | 346 ms | 740 ms (`Buf[Float]`, stride 7) | 261 ms | 1.32x | 2.8x |
| `rows` 1,000,000 `Row { id, age, dept, salary, active }`: 10 update passes, 10 filter-and-group scans (`for r in rows`), one stable sort by age | 202 ms, 87 MiB | 124 ms, 49 MiB | 114 ms, 63 MiB | 1.78x, 1.4x | 1.09x, 0.78x |
| `particles` 1,000,000 `P { x, y, vx, vy }`, 40 update steps, one read-only pass | 235 ms, 72 MiB | 182 ms, 34 MiB (`Ptr[Float]`, no tests: 169 ms) | 89 ms, 37 MiB | 2.65x, 1.9x | 2.05x (1.9x), 0.9x |

**Reading.** (1) Workloads that move or scan whole elements gain clearly from a flat layout: `sort_structs` 2.0x in time and 2.0x in memory (the gather no longer touches 500,000 separate objects for their reference counts, and an element is 16 bytes instead of an 8-byte pointer plus a 32-byte object), `rows` 1.6x and 1.8x. These are the cases the item was written for, and the memory halves in all three. (2) `nbody` gains nothing: the pair loop is already 1.3x of Rust with the boxed list since P.13b (the element pointer stays in a register, the bounds proof and the in-place stores), and the by-hand flat version on a `Buf` is 2.1x slower than the boxed one because every field access is a bounds-tested `Buf` access with a computed index. The target for a flat `List[Struct]` is therefore to keep exactly the code of `List.fld.K` and `List.setfld.K` (a checked base pointer, a constant offset) and not to turn field accesses into `Buf` indexing. (3) `particles` shows the limit of the layout alone: flat gives 1.3x in time and 2.1x in memory, and even a `Ptr` with no tests stays 1.9x behind Rust (which keeps the loop in vector registers; the same loop in `matmul_f64` is P.13d's subject), so the rest of that gap belongs to vectorization and to the width of the loads (9.110 columns), not to boxing. (4) The sort numbers of the "what is left" paragraph above are confirmed: the boxed `sort_structs` is 2.5x of Rust and 2.2x in memory (it was 2.6x and 2.4x).

Decision: S0 shows a clear gain (1.6 to 2.0x and half the memory) for sorting, scanning and memory-bound record workloads, no gain for n-body and a modest one in time for particles. S1 is worth doing, but it is not a change of a size that can be landed correct on every target in one session, so S1 is not in this change; the design below is.

**The code that exists (what S1 has to change).** A `List[S]` is a header (`rc` at 0, `len` at 8, `cap` at 16) and `cap` slots of 8 bytes from offset 24, each a pointer to a heap object (`rc` at 0, the fields at `8 + 8k`; a struct of scalars, as `codegen.sq` `list_fld` reads it). Lowering instantiates every generic per type (`lower.sq`: methods are instantiated on demand per type substitution), so the element type is known at every `List` operation, in the library code too (`sort_by`, `gather`, `windows`, `==`, `Show`). The optimizer already has the right hooks: `elemfld` turns `xs[i].K` and `xs[i].K = y` into `List.fld.K` and `List.setfld.K` and `elem_cse` (`opt.sq`) turns the adjacent stores into `List.setfldr.K` (no check at all), and `sroa` replaces a struct that does not escape by its fields. The runtime has typed per-element drop (`drop_label(elem)`) and share loops; `emit_list_push`, `list_set`, the `==` helper, `concat` and `slice` are written for pointer slots.

**Design of S1 (scalar-only structs).** Flat means: a type `S` is flat when every field is `Int`, `Float`, `Bool`, a fixed-width integer or `F32` (and nested structs of those, which lower to their fields in order), no `Str`, `List`, `Map`, `Option` of a heap value, closure or enum with a payload. The rule is a pure function of the type (`flat_elem(ty)`), taken in the lowerer and passed to the back ends as part of the list builtin (`List.push.f`, or a layout argument), never decided at run time, so a program cannot observe it except by speed and memory.
1. Layout: the same 24-byte header, then `len * 8n` bytes (`n` fields, one 8-byte slot each; narrow fields stay 8 bytes in S1 so that `List.fld.K` is the same `mov` at `24 + 8 * (i * n + k)` and the field offsets are those of the boxed object minus 8). No per-element header, no pointer slot. `List.zeros`/`with_capacity`/growth/`concat`/`slice`/`gather`/`insert`/`remove`/`pop`/`swap`/`reverse`/`==`/hash/`Show` get a stride; a flat copy is a `memcpy`, the drop of a flat list is one `free` with no loop (the largest saving for `sort_structs`, which today drops 500,000 objects).
2. Semantics: copy-on-write stays at the level of the list (`rc` of the header); an element has no identity and no count, so value semantics hold by construction and the case "an element kept in a local while the list is updated" (a hazard of P.13b's element pointer) cannot exist. A read that needs a whole struct (`let p = xs[i]`, `for p in xs`, a call `f(xs[i])`, a closure that captures an element, a pattern `match xs[i]`) materializes a fresh boxed struct (an allocation: the caller copies, the callee never borrows; no new language rule and no user-visible borrow) and `sroa` removes the allocation whenever the struct is only read field by field (the common loop). `xs[i] = S { .. }` and `xs[i].k = y` are field stores with no allocation (the boxed layout allocates and releases an object for the first). A `Buf[S]` is not part of S1 (its slots are bytes of the element type; it needs a layout in the runtime type of `Buf`).
3. Targets: native x86-64 first (`codegen.sq` `list_fld`, `list_setfld`, `emit_list_*`, `rc.sq` `List.setfld` effects), then the other native targets (AArch64 `a64.sq`, RISC-V `rv64.sq`; how much of the list code they share with `codegen.sq` was not audited in S0, it is the first thing S1a does) and `wasm.sq` (`list_change`), which in S1 keeps boxed elements. The interpreter and wasm keep boxed elements in S1 and must print the same: the layout is invisible to the language, so `compiler/tests/native.rs`, `opt.rs`, `wasm.rs`, `diff.rs`, `fuzz_diff.rs`, `rc.rs`, `places.rs`, `bounds.rs` and the always-copy oracle already compare the two, and each new golden test must use only operations that exist on both. Because lists cross the foreign-function and the runtime boundary (`List` arguments of `extern`, `Show`, `json` over `List[Struct]` written in the library), anything that is not lowered per type (a `dyn` call, an `extern` signature) must refuse or convert at the boundary: the first step lists them by grepping every `IBuiltin("List.` and `emit_list_` use.
4. The tests that must exist before the layout is switched on (golden, every backend): element update (`xs[i].f = v` on a shared and on a unique list), `for p in xs` while the list is changed after the loop, push, pop, `swap`, `insert`, `remove`, `sort_by` with equal keys and a stable result, slicing and `concat`, `==`, `Show`, `hash`, `match` on an element, a closure that captures an element, growth (the list reallocates while a materialized element is alive), a list shared by two owners with one writer (copy of the whole payload, then the update), `--always-copy`, and a differential fuzz over lists of flat structs. A flag-guarded `--flat-lists` build that is off by default is how it lands in stages; the flag goes away when the whole equivalence set is green with it on.
5. S1 splits into: S1a flat element predicate and typed list builtins, boxed everywhere (the plumbing, no behaviour change); S1b native x86-64 for `index`, `List.fld`, `List.setfld`, `push`, `set`, `pop`, growth and drop with the materialization and `sroa`; S1c the remaining runtime helpers (`concat`, `slice`, `gather`, `==`, hash, `Show`) and the library paths (`sort_by` gathers with the stride); S1d AArch64 and RISC-V; S1e the guarded flag removed after the full suite on Windows, Linux and macOS. The expected gain is the table's flat column minus what the generic code adds, about 1.5 to 2x on `sort_structs` and `rows`.

**Not done.** Everything of S1, S2 (heap fields) and S3 (`swap` as an intrinsic). The by-hand flat programs are an upper bound that contains costs a compiler-generated layout would not have (the bounds test on each `Buf` access) and omits costs it would have (materialization when an element is passed whole).

### 9.20 S1a: audit of every place a flat list element touches, and the golden tests (2026-12-11)

S1a changes no compiler code. It answers the question S0 left open (what has to change, in what order, with what safety net) and builds the net: `compiler/tests/flatlist.rs` with the programs in `compiler/tests/flatlist/`. Two findings change the S0 design and are first.

**Corrections to the S0 design.**
1. *Nested structs are not flat.* A field of struct type is a pointer to its own heap object (`codegen.sq` releases it with `release(8+8*k, ft)`; `c_read` builds nested objects one by one), so `flat_elem(S)` is: every field is `Int`, a fixed-width integer, `Float`, `F32`, `Bool` or `Char`, at least one field, no `@layout(c)` struct (it crosses the C boundary as an object), and nothing else. Nested structs and tuples of scalars are the first extension (S2), they need a recursive layout. The S0 sentence "nested structs of those lower to their fields in order" is wrong for the code as it is.
2. *No typed builtins are needed.* The back end sees the list type at every list instruction (`self.f.ty(args[0])`, `elem_ty`, `elem_heap`), so the layout is a pure function `flat_elem(elem_ty)` called where `elem_heap` is called today; `index`, `List.set`, `List.push`, `List.insert`, `List.remove`, `List.fld.K`, `List.setfld.K` keep their names and operands. The lowerer, `rc.sq` (ownership of operands does not change: an element operand is consumed, an `index` result is owned) and `ownership.sq` need no change in the first step. What S1a was to be (typed builtins, boxed everywhere) is therefore only the predicate and the flag, which belong to S1b; S1a is the audit and the tests.

**Targets.** AArch64 and RISC-V share all of the element code with x86-64: `a64.sq` and `rv64.sq` are encoders only, the code generator is `codegen.sq` over `x64.Asm`, whose `arm` and `rv` modes translate each x86-64 instruction (`mem_indexed(base, index, 8, 24)` and `imul_rri` included), and the runtime helpers of `runtime.sq` are written with the same assembler. So one change of `codegen.sq` and `runtime.sq` serves all three; the work of S1d is not code but proof (the translation of a scaled index with a computed stride, the qemu and Mac M1 runs). `wasm.sq` has its own list code (`list_change`, memory offsets 24 and 8) and the interpreter has its own; neither is touched, both stay boxed (`opt.WASM` already keeps `elemfld` off for wasm; the interpreter runs the same optimizer with no flag).

**Everything that reads or assumes the element pointer** (line numbers of `d2d8189a`; "risk" is what goes wrong if this one site is missed, which for a layout that is per type is always corruption, so the unit of landing is all sites at once behind the flag):

| site | assumes | change | risk |
|---|---|---|---|
| `codegen.sq` `index_list` (8041) | slot is a pointer, `dup_inline` takes a reference | flat: allocate an object of `n` fields, copy the row, no count to take | medium: the allocation clobbers caller-saved registers inside a path the register allocator treats as a plain load; `checked` pairs and `index_unchecked` stay |
| `list_fld`, `elem_ptr`, `ec_prune`, `keeps_elem_ptrs` (7816-7890, 2010-2040) | element pointer loaded from `lr + 8*i + 24`, field at `+8+8k`, the R8/R9 cache holds it | flat: row address `lr + 24 + 8n*i` (an `imul` or a `lea` pair), field at `+8k` (no object header); the cache keeps the row address, same lifetime | medium: stride is not a scale factor of 1, 2, 4 or 8 except for `n = 1` |
| `list_setfld`, `setfld_slow`, `Cold.CoSetFld` (7893-7995) | in place only if list rc is 1 and element rc is 1, else copy the element and `List.set` it | flat: only the list test; the slow path is `unique` (copy of the list) then the store; no element allocation, no element release | low, and it gets simpler |
| `"list"` literal (7000), `List.with_capacity`, `List.zeros` (7005-7030) | `24 + 8*cap` bytes, one pointer per element | `24 + 8*n*cap`; `zeros` fills `n*len` words; a literal copies the fields of each element value and frees the temporary | low |
| `List.push` inline path and `h.list_push` (7169-7195; `runtime.sq` `emit_list_push`, 1826) | `heap` flag, one store at `lr + 8*len + 24`, `dup_inline` | flat: copy `n` words, free the (consumed) element object; the helper takes the stride in place of the heap flag | medium: growth `max(4, 2*len)` slots is in elements, the byte size is `8n*cap` |
| `List.insert`, `List.remove`, `List.set` and the helpers `h.insert`, `h.remove`, `h.set`, `h.unique` (`runtime.sq` `emit_list_helpers`, 1974-2150; `codegen.sq` 7196-7240) | `heap` flag; slots moved or copied one word at a time with a per-element share/drop | the same loops over `n*len` words; `remove` builds a fresh object from the row it takes out; `set` writes the row and drops nothing; `unique` copies `n*len` words and runs no share loop | medium: four helpers with the same copy loop, each with a frame that keeps the flag at a fixed offset |
| list drop and share (`codegen.sq` 5398-5410 share, 5591-5610 drop) and the `emit_drop`/`share_label` pair | loop over the elements when `is_heap(et)` | `is_heap(et) and not flat_elem(et)`: a flat list is one `free` (this is the saving for `sort_structs`) | low, and `--check-leaks` proves it |
| `h.list_slice` (`runtime.sq` 1356) | copies pointers, shares each | copies rows | low |
| `eq` of two lists, `h.list_eq` | only for scalar and `Str` elements: `codegen.sq` 554 refuses it for any other element, so a list of structs goes through the library `Eq for List[T]` (`index` per element) | none; add an assertion that `flat_elem` is false for the element | none |
| `List.sum`, `sum_from`, `vlist` (SIMD lane lists, 6504-6620) | lists of `Int`, `Float` and lane types only | none | none |
| `Str.join_all`, `concat`, `sys.sq` list builders, argument lists | lists of `Str` | none | none |
| `extern` and `@export` signatures (`codegen.sq` 554 region, `cabi.sq`) | a list crosses only if its element is scalar or `Str` | none (a list of structs cannot cross) | none |
| `opt.sq` `elemfld` (2713), `elem_cse` (2897), loop versioning and bounds proofs (4339-4600), `cse` key of `index` (3076) | names `index`, `List.set`, `List.fld.K`, `List.setfld{,u,r}.K`, `List.len` | none: the passes see no layout | none |
| `opt.sq` WASM guard and the interpreter | `elemfld` is skipped on wasm; the interpreter has `List.fld`/`List.setfld` (`interp.sq` 1501, 1804, 1829) | the flag is a pass bit set only for x86-64 family native targets; wasm and interpreter stay boxed | low |
| `noalloc.sq` (the proof of `!noalloc` over the SIR the optimizer leaves) | a whole-element `index` builds nothing (it takes a reference); only `IStruct`-like instructions are sites | **soundness**: a flat `index` that escapes allocates at run time and the proof would not see it; the rewrite of an escaping `index` into `n` row reads and an `IStruct` must happen before the proof, so that it is refused or removed by `sroa`, never silent | high: this is the one place where a wrong layout is a wrong proof, not a crash |
| `profmode.sq` `ALLOCS`, `--check-leaks`, `bench` allocation counts and recorded numbers | counts of objects | counts change when the flag is on; the recordings are blessed once, after reading the diff | low |
| `rc.sq` `mutating_builtins`, `operand_modes`, `take_fields` (44-460) | `List.setfld` mutates its list operand; struct operands may be moved field by field | unchanged names, so unchanged; re-read `take_fields` once with the flag on | low |
| `lower.sq` `for x in xs` (3337), `xs[i] = e` (1194), nested updates (1389-1447), `index`/`List.set` emission | builtins by name | none | none |

**Library paths** (all generic code over `T`, instantiated per element type, so they run on a flat list through `index`, `push` and `set` with no change): `reverse`, `sort_cmp`/`sort_by` family (the `Buf[Int]` order and `gather`, 1700), `windows`, `chunks`, `take`/`drop`, `+`, `times`, `filter`, `map`, `zip`, `enumerate`, `unique`, `contains`, `index_of`, `Eq`, `Ord`, `Hash` (`hash_items`), `Show`, `json` derive. They are correct for free and slow at first: `gather` and `plus` do `push(out, self[i])`, which on a flat list is an allocation, a copy of `n` words and a free per element, worse than the boxed `dup`. Before the flag is the default a pass must fuse `push(xs, index(ys, i))` and `set(xs, j, index(ys, i))` into one row copy (`List.copyrow`), and this is also what keeps `sort_by` from regressing. `elemfld` already turns a whole element whose every use is a field read into `List.fld.K` reads, so `for r in rows { r.age }` allocates nothing.

**The split, in an order that keeps `main` green.** A layout is chosen per type, so partial landing of the element sites is not possible; what can be staged is where the layout is on.
- **S1b (x86-64 native, flag `--flat-lists`, off by default).** `flat_elem` in `tyctx.sq` or `codegen.sq`, false when the target is not x86-64 family (`x64.Asm` with `arm` or `rv` set: the flag has no effect on Mac M1 and on `linux-arm64` until S1d); every site of the table above at once, in `codegen.sq` and `runtime.sq`; `h.unique`, `h.set`, `h.insert`, `h.remove`, `h.list_slice`, `h.list_push` take a stride; golden tests `compiler/tests/flatlist.rs` run once with the flag on (Windows and Linux x86-64) and once off, equal to the recorded `.out`; `--check-leaks`; the fuzzers (`fuzz_diff`, `elemfld`) with the flag. The interpreter and wasm unchanged. Gate to leave S1b: the whole equivalence set green with the flag on, on Windows and Linux x86-64.
- **S1c (what makes it correct and fast; still off by default).** The rewrite of an escaping `index` on a flat list into row reads plus an `IStruct` (so `noalloc.sq` and `sroa` see it), `List.copyrow` fusion for `gather`, `+`, `slice`-like loops, `sort_by` on `sort_structs` measured against the S0 numbers (target: 1.5x or better and half the memory), `rows` and `particles`; the recordings of allocation counts blessed with the diff read.
- **S1d (AArch64 and RISC-V).** The predicate accepts the translated targets; proof by the golden tests under qemu (`linux-arm64`, `linux-riscv64`, flag on), the Mac M1 native run, and the Linux and Mac suites; the translation of the stride `imul` and of `mem_indexed(.., 8, 24)` with a register stride is checked in `x64.sq` first.
- **S1e (default).** The flag becomes the default, then is removed, after the full suite on three operating systems; `docs/performance.md` numbers re-measured.

S1b was not started in this session. Reasons from the audit: the change is about twenty sites in two files that must agree on the layout, any missed one corrupts memory and shows only on some target, the proof in `noalloc.sq` needs the S1c rewrite before the flag can be public, and the full verification (three operating systems, two compiler stages) is larger than what remains of a session after the net is built. The net is what S1b needs first.

**The golden tests (`compiler/tests/flatlist/`, run by `compiler/tests/flatlist.rs`).** Five programs, recorded output made by the interpreter of the unchanged compiler (`.out`; a program that ends in a trap ends the file with `trap: MESSAGE`):
- `alias.sq`: `let b = a; b[1].x = ..; b[2] = ..` and the other way round, a struct copied out of a list then changed (both sides), `push(a[0])` then an update of one of the two slots, an element kept in a local across 50 pushes (growth), a callee that updates its copy (`bump_copy`) and one that updates through `mut`, two owners with one writer in a closure, tuple swap `(s[0], s[2]) = (s[2], s[0])`, a swap through temporaries including `i == j` and the whole list reversed that way, in-place field updates on a unique and on a shared list, narrow fields (`Bool`, `Char`, `F32`, `U8`, `I16`, `Float`) in a seven-field struct, a five-field struct, and loops that read later elements after earlier writes and write while iterating the list.
- `order.sq`: `push`, `pop` (empty and not), `insert` (front, middle, end), `remove`, `reverse`, `sort_by`, `sort_by_mut` (stability with equal keys; the source kept), descending key, `sort_cmp`, `sorted_by` with a tuple key, slices (independent copies, empty, whole), `+` of two slices, `take`, `drop`, `windows`, `chunks`, `filter`, `map`, `zip`, `enumerate`, `contains`, `index_of`, `==` of lists and slices, `Show` of lists and of derived structs, `sorted`/`unique` and `hash_of` of `@derive(Hash)` structs, lists of lists of structs with an inner update and a push into one row, a list of lists of items, a 20,000 element list with a `sort_by_mut` checked for order and stability and a checksum, `clear`, `pop` to empty.
- `floats.sq`: a 5x5 table of `==` over structs with NaN and `-0.0` fields (a NaN struct is unequal to itself, `0.0 == -0.0`), `==` and `Int.hash_of` of lists, `bits()` of `-0.0` kept through a copy and an update, `F32` fields (rounding at 2^24, `-0.0`, `*`, `+=`), `sort_by` on a `Float` key with NaN, `-0.0` and ties (NaN last, stable), `max_by` and `min_by`, closures that capture an element and a whole list (the later update does not reach them), a list of closures over elements, `match` on `kind(cs[i])` and on a field.
- `trap_index.sq`: an out-of-bounds update after correct ones in a shared-list program (the other owners are printed before the trap), the message `index 3 out of bounds for length 3`.
- `trap_div.sq`: a division by zero between the stores of one update of an element of a shared list and in a 1,000-element list (`1 10 5 0` and `2333 700` printed first, then `division by zero`).

Checked and recorded equal: the interpreter (optimized, `--no-opt`, `--always-copy`, `--always-copy --no-opt`) and native Windows x86-64 (`--check-leaks --verify`, `--no-opt --check-leaks`) and wasm (node) by `cargo test --test flatlist`, 5 tests; on Linux (WSL Ubuntu, the pinned Linux seed, whose compiler has no `--always-copy`) by hand: interpreter optimized and `--no-opt`, native with and without the optimizer and with `--check-leaks`, `linux-arm64` and `linux-riscv64` under `qemu-aarch64-static` and `qemu-riscv64-static`, wasm under `wasmtime`, all five programs equal to the `.out`. A trapping program must end in a non-zero status on every back end; wasm and qemu are compared on stdout only (the trap text differs by back end). Not in the net yet and to be added with S1b: a differential generator over lists of flat structs (the `elemfld.rs` generator already draws `List[V]` updates and runs natively and on the interpreter, so it is the S1b fuzz with the flag on), a list sent to another task (the share loop of a flat list is empty), and the Mac M1 run.
### 9.59: the floating-point environment after a foreign call (2026-12-11)

Nothing in the compiler read or wrote MXCSR or FPCR, so a library reached by `ffi` (or a driver behind `audio`, `gpu`, `vulkan`) could leave flush-to-zero, denormals-are-zero or another rounding mode set and the program computed other bits than the interpreter, without a word. Test first (`compiler/tests/fenv.rs`; the program computes `1e-310 + 1e-310`, `5e-324 > 0`, `1e-300 * 1e-20`, `sqrt(1e-310)`, `1 / 3` and `0.1 + 0.2` from a value read at run time, before and after a call of the C runtime that changes the environment): with the compiler before the change on Windows x86-64, after `_controlfp_s` with flush and denormals-are-zero the line was `0.0 false 0.0 0.0 0.3333333333333333 ... 0.0 false 0.0` (subnormals gone, `5e-324 > 0` false), and with the rounding mode upward `1 / 3` printed `0.33333333333333337`; on macOS arm64 `fesetround(FE_UPWARD)` did the same, also inside a callback that the library calls with the mode set. Now: the control register is set to the default at the start of the program (before `main`, in the Windows, Linux, macOS and Android entries), after every foreign call (slot calls, `@fnptr` calls, calls with `@layout(c)` structs by value, which includes `ffi.open`) and at the entry of an `@export(c)` callback. In line it is `sub rsp, 8; stmxcsr [rsp]; mov r11d, [rsp]; add rsp, 8; and r11d, 0xFFC0; cmp r11d, 0x1F80; jne cold` (the mask drops the status flags; r11 and the stack word are the only things touched, the result registers are kept), and the cold stub is `ldmxcsr` of 0x1F80 and a jump back; AArch64 is `mrs x16, fpcr; cbnz x16, cold` with `msr fpcr, xzr` in the stub. RISC-V has no foreign calls (a static image) and `wasm` no environment, so nothing is emitted there.

**Cost.** A foreign call of `labs` in a loop of 20 million (Windows x86-64, best of 9 rounds, four alternating runs): 1.31 ns before, 5.48 ns after, 4.2 ns for the `stmxcsr` (it is slow, about 15 cycles with the store forward). A program with no foreign call has the three instructions at the start and nothing else. **Tests:** Windows x86-64 (flush plus denormals-are-zero, rounding up, both), Linux x86-64 in WSL and macOS arm64 (`fesetround`, and a C library built with `cc` that leaves the rounding upward and calls back), each failing with the compiler before the change (checked on Windows and macOS) and passing after. Not tested: Linux AArch64 (no qemu here; the instructions are those of macOS), Windows ARM.

**Not done, on purpose.** The environment the library set is not given back to it (its code after the call runs with the default); threads Siqod starts take the creator's environment, which is the default; the x87 control word is not touched (Siqod arithmetic is SSE2 only).

### 9.65: hardware counters in `siq bench` and `siq profile` (2026-12-11)

`siq bench` prints, next to the time, the median per iteration of instructions retired, cycles (and IPC), branch misses and cache misses; `siq profile` prints the same for the whole run; `--compare` goes by instructions when both sides have them. New library module `std.perf` (`Counters.open`, `read`, `overhead`): Linux (x86-64 and AArch64) `perf_event_open` for the thread and the threads it starts, user space only, one counter each, `PERF_FORMAT_TOTAL_TIME_ENABLED | RUNNING` so a counter the kernel shared is scaled; macOS `proc_pid_rusage` (`ri_instructions`, `ri_cycles` of `rusage_info_v4`: no rights needed, no misses); Windows `QueryProcessCycleTime` (cycles only: the retired-instruction counter needs a driver); elsewhere, and where the call is refused or the processor has no counter unit, `n/a` with a note on standard error (`perf_event_open is not allowed (kernel.perf_event_paranoid, ...)`, `the processor's counters are not there (a virtual machine without a counter unit)`). The readings are taken just outside the timed stretch of a batch and the cost of two back-to-back readings (the least of five pairs) is subtracted. No new dependency, and no C library on Linux: the calls are made by a new builtin `perf.sys_call` (a raw system call; the first version went through libc `syscall`, which made every profiled or benchmarked Linux program dynamically linked, and a dynamically linked Linux program runs its tasks on one thread by design, so the two threads of the profile test became one and `par_map` would have been benchmarked serially). The shim of AArch64 Linux got the pair 298 to 241.

**Acceptance (A/A on one binary).** `sum of 1000` (`sum_to(1000)`, 19 instructions a turn) in WSL2, whose kernel has a counter unit here: two runs, 19022 and 19022 instructions an iteration, 152024 and 152023 for the loop of 8000, while the times of the two runs were 1133.9 and 1124.5 ns (min 1081 and 1085, p95 2026 and 1173) and 8923 and 8931 ns, and the third run against the saved baseline said `-1.8% same (by instructions +0.0%)` and `-7.7% same (by instructions +0.0%)` for time changes the old rule would have judged with intervals. On macOS arm64: 13025 and 13025, 104027 and 104034 instructions (0.007%), IPC 4.38. A loop eight times as long has 8.0 times the instructions on both. The verdict rule: both sides with instructions, `regression` when the count grew by more than 2% (the A/A difference is below 0.1%), `improvement` when it fell by more than 2%, otherwise `same`; without them the interval rule of 9.48.

**Limits.** Only user-space instructions are counted (`exclude_kernel`), so a benchmark that spends its time in the kernel (files, sockets) shows its user part; a counter the processor cannot place with the others at once (four counters on a core with fewer programmable ones, or the watchdog taking one) is scaled and approximate; Windows has no instruction count, so a Windows run compares by time as before. The profiled build has the poll of every function and loop head in its counts, so `siq profile`'s instructions are above the plain program's (not measured how much).

### 9.20 S1b: flat rows for lists of scalar structs on x86-64, behind `--flat-lists` (2026-12-11)

Built: a `List[S]` whose struct `S` has only scalar fields keeps its elements as rows of the list when the flag is on. The flag is internal and off by default: `siq build --flat-lists` (not in `siq help`), or `SIQ_FLAT_LISTS=1` in the environment (so that a test suite runs with it). It is for x86-64 Windows and Linux; every other target (AArch64, RISC-V, macOS, iOS, Android, freestanding, wasm) and the interpreter stay boxed, the predicate is false there. With the flag off the compiler's output is unchanged: the images for `windows`, `linux`, `linux-arm64`, `linux-riscv64`, `macos`, `wasm` and `freestanding` built before and after are byte for byte the same (`cmp`), and with `--flat-lists` only `windows` and `linux` differ from them.

**Layout.** `tyctx.sq` `Cx.flat_words(t)` is the number `n` of fields of a struct that is not `@layout(c)`, not a coroutine frame, has at least one field and only `Int`, fixed-width integer, `Float`, `F32`, `Bool` and `Char` fields (0 otherwise: nested structs, tuples, enums, `Str`, lists are not flat, S2). A list keeps its 24-byte header (count, length, capacity) and holds `8n` bytes a row from `list + 24`, row `i` at `list + 24 + 8*n*i`; the words are the fields in order, what the struct object has after its count, `F32` as a double, `Bool` and `Char` as words. Length and capacity count rows. A row owns nothing, so a flat list is one block: its drop is one `free`, its share (to another thread) marks only the list, and a copy of it is a copy of words.

**Where the code is (all in one change, a layout is per type).** `codegen.sq`: `elem_flat`/`flat_of` (the predicate at each list instruction), `index` (a whole element is read into a new object: `alloc`, then the `n` words; `builtin_kind` 2, a call whose operands are read after it), `List.fld.K` and `List.setfld.K` (the same access shape as boxed, `elem_load` gives the row address `list + 8*n*i` in the register the R8/R9 cache keeps, the field is at `+24+8k`; a store needs only the list to be unique, a shared list goes to `setfld_slow`, which calls `fl_unique` and stores in the row), the `list` literal (`24+8nm` bytes, the fields of each element object are copied in and the objects released), `List.with_capacity`, `push` and `set` (in place when the list is unique and the index in range: `n` words from the element object; `set` is not a call for the allocator, its out-of-line path keeps every register), `insert`, `remove` (the removed row becomes a new object), `slice`, and the drop and share loops (skipped). `runtime.sq` `emit_flat_helpers`: `fl_unique`, `fl_push`, `fl_insert`, `fl_remove`, `fl_set`, `fl_slice`, written only for a flat build (separate from the helpers the boxed lists use, which are not touched: this is why the flag-off output is identical); copies move 32 bytes at a time. The lowerer, `rc.sq` (element operands are borrowed, an `index` result is owned: a new object is owned), `ownership.sq`, the optimizer (`elemfld`, `elem_cse`, loop versioning see only `List.fld.K` and `index`) and the interpreter need nothing.

**`!noalloc`.** `noalloc.sq` `prove_flat`: a whole-element `index` of a flat list is a site (`E0511`, "a whole element of a list of structs is read here"). The proof made at check time knows no flag, so `lower.sq` makes a second one for a flat build: over the program with every pass (`--no-opt` too, so `xs[i].x` stays a finding only where it is not reduced to a field read), only these sites. `siq check` never sees the flag. This is one reason the flag stays internal: `!noalloc` code that reads a whole element of a list of structs is refused by a flat build.

**Verification (all with the flag on unless said).** Windows: `cargo test --release --test flatlist` (7 programs: the five of S1a, `rows.sq` with every operation on structs of 1, 2, 3 and 7 fields on unique and shared lists, `tasks.sq` with lists captured by tasks, sent through channels, returned and updated by the receiver on 1, 2 and 8 threads; native with and without the optimizer, `--check-leaks --verify`; the `!noalloc` test), also with `SIQ_FLAT_LISTS=1`; `--always-copy` interpreter and wasm equal. Suites with `SIQ_FLAT_LISTS=1`: `native` (114 tests; in an earlier run `a_connection_knows_its_peer` and `network_options_backlog_and_write_parts` failed, and they failed the same with the flag off and with the unmodified compiler, so they are the host's network, and they passed in the final run), `opt`, `bounds` (no re-blessing), `rc`, `places`, `std`, `corpus`, `expect`, `diff`, `fuzz_diff`, `elemfld` (also 300 generated programs), `task`. Differential fuzzers (interpreter without the optimizer is the oracle; natives `native`, `native-flat`, `native-flat-noopt`, tasks on 1 and 8 threads): `compiler/tests/fuzz/run.py` with the new backends `native-flat` and `native-flat-noopt`, seeds 1 to 1000 on Windows (run twice, before and after the last change) and on Linux (WSL) no difference (only the programs that trap on purpose, as before); `compiler/tests/fuzz/flatops.py`, new: random operation sequences on lists of structs of 1 to 6 scalar fields of every kind with aliases (push of a literal and of an element read from a list, insert, remove, pop, set, field updates, swaps, slices, `+`, reverse, `sort_by_mut`, clear, a callee that changes its copy, a closure that captures a list), `--check-leaks`, 800 programs on Windows and 450 on Linux, no difference. The compiler built with `--flat-lists` (the whole of `selfhost/`, many lists of structs) builds the compiler again and writes the same bytes as the compiler built without it; it builds the compiler in the same time (33.6 s against 32.5 s, minima of 7 interleaved runs).

**Numbers** (`bench/perf/flat.py`, which has a `lists` column now: `<name>.sq` built with `--flat-lists`; Windows 11, minima and medians of interleaved runs on a shared machine, ms and peak working set):

| workload | boxed (today) | `--flat-lists` | hand-flat on `Buf` (S0) | Rust |
|---|---:|---:|---:|---:|
| `sort_structs` | 65.7 ms, 45.3 MiB | **31.4 ms, 22.4 MiB** | 31.1 ms, 22.3 MiB | 24.5 ms, 20.6 MiB |
| `rows` | 188.3 ms, 87.2 MiB | **155.5 ms, 87.2 MiB** | 118.9 ms, 49.0 MiB | 104.5 ms, 62.8 MiB |
| `particles` | 211.5 ms, 72.0 MiB | **131.3 ms, 51.2 MiB** | 180.6 ms, 33.6 MiB (`Ptr` 166.8) | 74.5 ms, 37.3 MiB |
| `nbody` | 342.8 ms, 3.2 MiB | **314.7 ms, 3.2 MiB** | 736.7 ms, 3.2 MiB | 260.9 ms, 4.7 MiB |

(Minima of 15 interleaved runs; the medians are within 3 percent of the minima in the flat column, `sort_structs` 33.7, `rows` 158.1, `particles` 135.7, `nbody` 315.9. The boxed column is the same compiler without the flag.)

**Library paths that got slower** (200,000 structs of four `Int` fields, each 20 times, ms, minima of 15 interleaved runs, boxed then flat): `+` 51 -> 86 (1.7x), `reverse` 34 -> 40 (1.2x), `filter` 18 -> 58 (3.2x), `map` 40 -> 69 (1.7x), `sorted_by` 22 -> 26 (1.2x), a copy of a shared list followed by one field update and a slice 24 -> 35 (1.5x), a `for p in xs` that reads two fields 3 -> 2 and one that copies the element first 3 -> 2. The causes are the two the S1a audit named. A whole element read is an object now (an allocation, `n` words and a free for each element of `filter`, `map`, `reverse`, `+` and the gather of a sort, where boxed code took a reference), and a copy of a shared list moves `n` words a row instead of one pointer: 6.4 MB against 1.6 MB here, which is page faults and memory bandwidth, not the loop (the copy loop of the helpers moves 32 bytes at a time; it was a word loop first and the time did not change). The fix is S1c: the rewrite of an `index` whose only uses are field reads or a `push`/`set` into one row copy (`List.copyrow`) and of an escaping `index` into row reads plus a struct that `sroa` can remove. This is the "gather and `+` must not be slower than boxed" condition of the S1a plan, and it does not hold yet: the flag stays internal.

**What the numbers say.** `sort_structs` (the sort, with its gather and the compares through `index`) is at the hand-flat figure of S0 in time and memory. `particles` is faster than both hand-flat forms (`Buf` and `Ptr`) of S0, and `nbody` is 8 percent faster, so there is no regression there. `rows` gains 1.2x, not the 1.6x of the hand-flat program, and its peak memory does not fall: measured by taking the sort out of the program, the 1,000,000 pushes alone peak at 72.0 MiB boxed and 63.2 MiB flat (the doubling list holds the old and the new block at the last growth, 21 MB and 42 MB flat), and with the `sort_by_mut` both go to 87.2 MiB (its `gather` makes a second list while the first is alive). The hand-flat program sorts in place; an in-place permutation of a unique flat list, or a gather that frees the source as it goes, is S1c.

**Rejected variants** (1 and 4 were built and measured, 2 and 3 were turned down on paper). (1) One set of list helpers with a stride argument in place of the `fl_*` ones: it changes the code of every program, flag off included (the boxed loops would test the stride), and the flag-off output must not change. (2) An `index` of a flat list without an allocation (a reference into the list): the list may be changed while the element is held (value semantics), and `rc.sq` assumes an `index` result is owned. (3) Treating a whole-element read as an allocation in the proof at check time for every build: it would reject programs that boxed code accepts. (4) A word loop for the copies in `fl_unique` and `fl_slice`: replaced by 32 bytes a step, no change in the copy benchmark (memory bound).

**Open.** S1c (the rewrite and the row copy above; then `filter`, `map`, `reverse`, `+` and the sort gather must not be slower than boxed before the flag can be public), S1d (AArch64, RISC-V, macOS: the predicate is false there and the golden tests, flag on, equal on `linux-arm64` and `linux-riscv64` only as boxed code, the executables are identical to the flag-off ones; the Mac M1 run and the translation of the scaled `imul` are not done), S1e (default), S2 (nested structs, `Str`, lists in rows), S3. Not run with the flag: the macOS and AArch64 suites, `freestanding` and `android-x64` (the predicate is false there too), the Linux `cargo` suites (Linux: the golden programs on 1 and 8 threads, `run.py` and `flatops.py`, with the compiler built from the pinned Linux seed).

### 9.20 S1c: elements go into flat lists where they are made, and the go/no-go for the flag (2026-12-11)

Built (all behind `--flat-lists`, x86-64 Windows and Linux; with the flag off the images of `windows`, `linux`, `linux-arm64`, `linux-riscv64`, `macos`, `wasm` and `freestanding` of 8 programs, 53 images, are byte for byte what the unmodified compiler writes; the compiler built with the flag builds the same compiler bytes as without it).

1. **Row copy** (`rc.flat_fusions`, `codegen.fused_put`, `fused_slow`). A whole element read of a flat list (`index`, `index_unchecked`) that the next instruction puts into a flat list (`List.push`, or `List.set` with it as the element) and whose only other use is the `drop` after it is never built: the bounds check stays where it was, the row is copied to the row it goes to (in place when the list is unique and has room or the index is in range), and the object is made only out of line for the helper that grows or copies the list (and freed after). The same holds for a struct that is built right before the `push` or `set` (`xs.push(P { .. })`, `xs[i] = P { .. }`): its fields are stored into the row. The operands the element is made from are read at the instruction that puts it (`intervals` gets them as extra uses).
2. **`opt.flatrows`** (a pass of the flat build only, after `elemfld`): a whole element read that `elemfld` could not turn into field reads (its result goes somewhere as a whole) becomes `List.fld.0` / `List.fldu.K` reads and a struct built from them; an element that the next instruction puts into a list and nothing else uses stays as it is for the row copy. `sroa` then splits the struct where it travels through a loop or a join, and `IField` of it is the field. A loop that carries a struct and builds it from the elements read (`acc = P { x: acc.x + c.x, .. }` with `c = xs[i]`) has no object at all: 157 ms boxed, 118 ms flat of S1b, 22 ms now (1,000,000 rows, 20 passes, the filling of the list included). The pass is in the optimizer's rounds, so `opt.run_checked` keeps the `FLAT` bit now; `--opt=all,flat` shows what a flat build optimizes (`siq sir FILE --opt=all,flat`).
3. **`!noalloc`**. The proof for a flat build is over the program with every pass and the new pass (`lower.sq`), and a struct that is left of a whole element read counts as the read (`E0511`, "a whole element of a list of structs is read here"): `noalloc.prove_flat` takes the `IStruct` of a flat element type as a site, except where the row copy builds no object. What disappears: two elements that meet in a variable (`let b = if c { xs[1] } else { a }`, test `mid` in `flatlist/noalloc.sq`), a struct carried in a loop. What stays refused, rightly: an element that goes to a call that is not inlined (`whole`), and a struct carried through a join that `sroa` cannot split (`best = c` in an argmin loop: the join block's parameter is not built by a constructor; the boxed build does not split it either). `push` and `set` of a `List` are refused in `!noalloc` code at check time anyway, so the row copy never matters to the proof.

**Tests.** `compiler/tests/flatlist`: `fuse.sq` (row copies and struct fields into rows on 1, 2, 4 and 6 fields with floats, `F32`, `Bool`, `Char`, narrow integers, growth, shared lists, the same list as source and destination, spills, loops that carry a struct, snapshots), `trap_fuse.sq` and `trap_fuse_set.sq` (a read out of bounds and a `set` out of range in a fused instruction), `noalloc.sq` with `mid`; all 10 programs print the interpreter's lines natively with and without the optimizer, `--check-leaks`, on 1, 2 and 8 threads (Windows; Linux by hand on 1 and 8 threads), also under `SIQ_FLAT_LISTS=1`. `fuzz/flatops.py` has five new operations (a struct carried through a loop, an element pushed and read again, a struct built from two elements pushed and set, a map loop, a list read and written at once).

**Verification (flag on).** Windows: suites `flatlist native opt bounds rc places std corpus expect diff fuzz_diff elemfld task` all green, no re-blessing (`bounds` unchanged); `fuzz/run.py` backends `native native-flat native-flat-noopt native-threads` seeds 1 to 1000 (the findings are only the 108 programs that trap on purpose, `oracle-trap`, as before), `flatops.py` 800 programs, no difference. Linux (WSL, compiler built from the pinned Linux seed): the same `run.py` 1000 seeds, `flatops.py` 450 programs, the 10 golden programs flag on and with `--no-opt`, `--check-leaks`, 1 and 8 threads, no difference. Not run: the Linux and macOS `cargo` suites, macOS and AArch64 (the predicate is false there), the Mac M1.

**Numbers** (Windows, interleaved, minima of 15; `bench/perf/flat.py` and 200,000 four-field structs, 20 passes each, ms including about 10 ms of building the list; boxed / S1b flag / now):

| path | boxed | S1b | S1c |
|---|---:|---:|---:|
| `xs + xs` | 47.4 | 93.8 | **50.4** |
| `reversed` | 27.2 | 52.2 | **30.5** |
| `sorted_by` | 163.6 | 161.5 | **140.6** (faster than boxed) |
| `filter` | 38.5 | 75.9 | 78.7 |
| `map` | 52.1 | 79.6 | 82.5 |
| copy of a shared list, a field update, a slice | 29.8 | 38.9 | 38.6 |

(The S1b column is the compiler of S1b measured in a first interleaved run of 7, boxed of that run within 5 percent of the column's.) The S0 workloads: `sort_structs` 71.6 / **26.9** / hand-flat 30.0 ms and 45.3 / 22.4 / 22.3 MiB, `rows` 188.7 / **130.9** (S1b 155.5) / 120.0 ms and 87.2 / 87.2 / 49.0 MiB, `particles` 210.7 / **123.3** / 177.1 ms and 72.0 / 51.2 / 33.6 MiB, `nbody` 343.0 / **313.4** / 733.0 ms.

**What is not at boxed speed and why.** `filter` and `map` still build an object for each element: the closure is called through `call_indirect` with the element as an argument, and the object has to exist for the callee (it may keep it, so a stack object or a view into the row would not be safe); boxed code lends the pointer it has. `map` has a second object per element, the result of the closure, which boxed code moves into the list and flat code copies and frees. About 9 ns for the allocator pair is what the 4 million elements of the benchmark pay. The fix is not in the layout: it is calling a known closure directly (an `ICallIndirect` of an `IClosure` constant is not turned into a call today, and the loops of the library are not inlined), which would help boxed code as much; or a read-only analysis of the closure's parameter (the callee never duplicates, stores or returns it) that lets the caller pass a stack copy. The copy of a shared list moves 4x the bytes (32 against 8 per element, 6.4 MB against 1.6 MB here) through a fresh mapping, so it is page faults and bandwidth (1.3x); the allocator cannot change in a flag-off-identical build.

**`rows` and the peak memory (not changed).** The peak of 87.2 MiB is the same boxed and flat by coincidence of two different causes. Flat: 1,000,000 rows of 32 bytes are 33.5 MB; the last doubling holds the old block (16.7 MB) and the new one (33.5 MB) at once, and `sort_by_mut` (`let s = self.sort_by(key); self = s`) holds the list and its gather (33.5 + 33.5 MB) plus the `Buf` of positions and keys. An in-place sort of a unique flat list (follow the cycles of the permutation with `set` of a row read, which the row copy now makes free of allocations, one temporary element per cycle) would take the peak to about 50 MiB, the hand-flat figure; it needs `sort_by_mut` to take the list by `mut` and the positions by `mut`, which changes the library code for boxed builds too, so it is left for a change of its own with its own measurement.

**Go / no-go.** Sound: yes, by the evidence above. Fast: on the record workloads (`sort_structs` 2.7x, `rows` 1.4x, `particles` 1.7x less time, and half the memory on the first) and on `+`, `reversed`, `sorted_by` and the loops that carry a struct, yes; on `filter`, `map` and the copy of a shared list no: 2.0x, 1.6x and 1.3x slower than boxed. So: NO-GO for making the flag the default and for documenting it. Needed first: direct calls of known closures (or the read-only parameter analysis) for `filter`/`map`/`any`/`sort_by` keys; then S1d (AArch64, RISC-V, macOS and the Mac M1 run of the goldens and suites), S1e (default), S2, S3.

### 9.20 S1e: the audit for the default, what was fixed, and why the default stays off (2026-12-16)

**Question.** Make flat storage of plain-data structs in `List` (`--flat-lists`, S1b and S1c) the default on every native x86-64 target (and AArch64 and the interpreter where the layout shows), or say exactly what blocks it. The beat-rust re-measurement of the same day (section 9.183 above) is the reason: `rows` 3.65 of the better Rust twin (2.6 with the flag) and `particles` 3.29 (1.95).

**What the flag covers, and what it does not (audit).** The predicate is `Cx.flat_words` (a struct of 1 to 8 scalar fields, not `@layout(c)`); the sites are those of S1a (codegen: index, `fld`, `setfld`, literal, `with_capacity`, push, insert, remove, set, slice, drop, share; runtime: the `fl_*` helpers; `noalloc.sq`; `opt.flatrows`; `rc.flat_fusions`). Covered: x86-64 Windows and Linux (`codegen.flat_target`). Not covered, and plainly so: AArch64 Linux and macOS and RISC-V (the translated targets share the list code through `x64.Asm`, but `target_passes` takes the flag out, so the images are the boxed ones: on the Mac the images of `rows.sq` built with no flag, `--flat-lists` and `--no-flat-lists` have the same SHA-256), `wasm`, `freestanding`, `uefi-x86_64`, `android-x64` and the interpreter (boxed; nothing in a program can tell, the golden programs print the same on all of them). A struct field that is a struct, `Str`, `List` or any heap type is not flat (S2); the elements of a `Buf` are scalars already; a `List` of tuples, an `Opt` of a struct or a `Map` value that holds a struct keeps an object, which is the cost of every path in the table below that is above 1. FFI and `@layout(c)` structs are unaffected (they are not `flat_words`).

**Run with the flag on.** `SIQ_FLAT_LISTS=1` for the whole `cargo test` world of Windows (182 suites: `native std spec examples corpus sim determinism fuzz_native fuzz_diff bounds opt map_text bytebuf` and every other suite that builds a program, `--verify`, `--verify-regs` and `--check-leaks` in `verify`, `regcheck`, `native`, `flatlist`), with the compiler of the start of the day (the flag as it was), again with the flag as the default (a build of the middle of the day), again with the compiler before the last two changes of the allocator (all 182 each time), and the 24 main suites (`flatlist native bounds rc places std corpus elemfld task hof fusion determinism map_text bytebuf opt expect diff sim verify spec examples job_pool heap_check fuzz_diff`) with the last compiler, built on the tree after the rebase on main. Findings, all with causes, none in the layout: (1) `a_long_queue_keeps_its_order` of `job_pool.rs`: the program printed `queued 3001` when the main thread's 3,000 submits were faster than the start of the worker (a race of the test: 7 of 30 runs on the unchanged compiler, 26 of 30 once the allocator was faster); the program waits now until the worker has taken the first job (`compiler/tests/job_pool/long_queue.sq`), 30 of 30. (2) `h2`, `mcp`, `sim`, `traps`, `intervals_scale`, `job_pool` (churn) failed in the first runs under a load of three suites at once and passed alone, with and without the flag (timing limits: 3,200 blocks in 3 times the time of 1,600, a program that must be killed after 2 s, 10,000 writes in 4 s; a `siq test` child that a killed test left running for three hours was found and ended). Linux (WSL, compiler built from the pinned seed, stage 2 = stage 3): `flatlist native opt bounds rc places std corpus expect diff fuzz_diff elemfld task hof fusion sim determinism map_text bytebuf spec examples verify regcheck` green with the flag, `fuzz/run.py` backends `native native-flat native-flat-noopt native-boxed native-threads` 1,000 seeds (149 findings, all `oracle-trap`, programs that trap on purpose), `flatops.py` 450 programs, no difference; `fuzz_native` `the_native_program_counts_the_edges_the_interpreter_counts` ran into its 600 s limit on Linux with the flag and without (923 s with `SIQ_FLAT_LISTS=0`): the machine, not the layout (it takes 380 to 610 s on Windows). The Mac (the compiler cross-built for macOS by the compiler of the day, run before the rebase on main, the default build): `flatlist hof fusion native opt elemfld rc bounds places task determinism` green, twice.

**What the audit found slower than boxed, and the fixes (all in this change, each with a test).**
1. *Filter and the read of an element that a test decides to keep* (`structs4` 1.5 times boxed, `chain_struct` 1.26): `xs.filter(..)` read the element, built the struct for the closure and pushed it on one path only; the object was built for every element. `opt.sink_flat_reads` moves a whole element read without a bounds check (when the list is only read in the function) and the struct made of the fields of one to the instruction that puts it into a list (`List.push`, `List.set`), also within a block (`let t = xs[i]; xs[i] = xs[j]; xs[j] = t` is four loads and four stores now, no object): `structs4` 1.54 to 0.54, `chain_struct` 1.26 to 0.50, `swap` 1.64 to 0.98. Test `compiler/tests/flatlist/sink.sq`.
2. *Fresh pages for every big list* (a list that is built by push, doubled and dropped over and over: 1.6 times boxed, `b1`): a block above the 64 KiB of the size classes was a new mapping (`VirtualAlloc`, `mmap`) every time, and a row is four times a pointer, so lists and their doublings are four times as big and take four times the page faults. The allocator of x86-64 Windows and Linux keeps freed large blocks in a cache (`runtime.sq` `lc_*`: 8 slots, blocks of up to 10 MiB, 16 MiB in all, the oldest goes first; a request is rounded up to a quarter of the power of two below it so that the lists whose capacity follows their length ask for the same few sizes; not cleared, nothing relies on fresh pages; the accounting of the heap limit and of the live blocks is that of the program's blocks, the lock is a word that `xchg` takes when threads run). It helps boxed code as much: building 100,000 four-field structs by push 200 times 362 to 148 ms boxed and 600 to 73 ms flat, a `Map` of lists that are copied on every insert (`mapbuild`, quadratic in the program's own code) 9,490 to 2,250 ms boxed and 16,557 to 850 ms flat. Test `compiler/tests/flatlist/lcache.sq` (sizes that repeat, sizes that evict, above the limit, dirty blocks dropped and a `Buf` that must be zero, eight tasks at once).
3. *Insert and remove in the middle* (`popins` 3.7 times boxed): the rows moved one word per loop. `fl_insert` and `fl_remove` move 32 bytes at a time now: 3.7 to 1.3 (it is four times the bytes of boxed pointers, as in any array of structs).
4. Tests that were racy are fixed as above (`long_queue.sq`).

**Measured, same compiler, flat against boxed** (Windows x86-64, Ryzen 9 5900X shared with other builds and suites: A/A of 15 interleaved rounds, minima, with the A/A of the row; the requirement of 2 percent was not reachable on this machine at any time of the day, so each ratio is the minimum of 15 and the quietest of two or three sittings; equal checksums everywhere, `bench/perf/flat.py` as the harness, `ab.py` in the notes of this section for the rest):

| workload | boxed ms | flat ms | flat / boxed | A/A | peak MiB boxed / flat |
|---|---:|---:|---:|---:|---|
| `sort_structs` (500,000 `Item`, `sort_by_mut`) | 87.3 | 35.9 | 0.41 | -3.9% | 49.6 / 34.7 |
| `sort_by` (`hof`) | 471.4 | 171.0 | 0.36 | +4.7% (a loaded sitting) | 49.6 / 34.7 |
| `rows` (1,000,000 rows, `bench/perf/flat`) | 271.8 | 161.0 | 0.59 | -0.6% | 95.6 / 102.4 |
| `particles` | 449.4 | 265.0 | 0.59 | -0.5% | 80.2 / 63.1 |
| `nbody` | 423.1 | 438.7 | 1.04 (1.00 in the sitting before) | +2.6% | 3.2 / 3.2 |
| `structs4` (`filter`, `map`, 4 fields) | 65.8 | 35.7 | 0.54 | +2.4% | 30.4 / 29.4 |
| `chain_struct` | 205.9 | 104.9 | 0.51 | -2.0% | 43.9 / 31.5 |
| `filter_int`, `map_cap`, `fold_any` (no struct in a list: the same code, so the spread of this sitting) | 39.1 / 49.5 / 83.6 | 41.2 / 50.5 / 78.9 | 1.05 / 1.02 / 0.95 | +5.9 / -3.2 / +1.1% | equal |

Operations on a list of 200,000 four-field structs (`ops` programs, 20 passes each, in the loaded sittings of the day: the range of flat / boxed over two to four sittings of 15 rounds, each ratio of minima; the rows in bold are slower than boxed):

| operation | flat / boxed | operation | flat / boxed |
|---|---:|---|---:|
| `+` (concat) | **1.3 to 1.5** | `reversed` | 0.46 to 0.76 |
| copy of a shared list, two field updates | **1.4** | `slice` | 0.68 to 0.84 |
| `enumerate` (a list of `(Int, V)`) | **1.25 to 1.5** | `sort_by`, `sorted_by` | 0.36 / 0.99 to 1.02 |
| `zip` (a list of `(V, V)`) | **2.1 to 2.2** | `filter` and `map` | 0.33 to 0.54 |
| `push` and `pop` of 100,000 | **1.2 to 1.4** | `fold`, `any`, `count` | 0.64 to 0.74 |
| `remove` and `insert` in the middle of 1,000 (was 3.7) | **1.3 to 1.5** | index loop, `for x in xs` | 0.78 / 0.72 to 0.81 |
| `==` of two lists | 0.52 to 0.60 | a call with an element | 0.69 to 0.94 |
| swap of two elements (was 1.64) | 0.69 to 0.98 | `chunks` | 0.51 to 0.58 |
| build by push (100,000) | 0.60 to 0.62 | group into a `Map` of lists | 0.32 to 0.38 |

**Self-compile** (the compiler built flat and built boxed by the same compiler, then each compiles `selfhost`, interleaved with an A/A copy; two sittings): 27.0 s against 30.3 s in the quiet one and 39.6 s against 45.0 s (A/A -3.7 percent) in the loaded one, so the flat compiler compiles 11 to 12 percent faster; 31,977,984 against 31,975,936 bytes (2,048 more: the helpers of the rows); the peak working set of the compile is the same, 1,845 MiB (2,037 MiB before the last rebase). A program is 1 to 1.5 KiB larger with the flag. Stage 2 = stage 3 at every bootstrap of the day, on Windows and on Linux.

**Go / no-go: NO-GO for the default.** Everything that the list asks for is green (the whole world on Windows, the main suites on Linux and the Mac, the fuzzers, the goldens, leaks, traps, copy semantics, FFI), and the layout wins big where the S0 workloads said it would (`sort_structs` 2.4 times faster, `sort_by` 2.8, `chain_struct` 2, `rows` 1.7, `particles` 1.7, a third less memory for the sorts and the particles), but the rule of this item is that a default is not slower anywhere beyond noise, and these are (the bold rows): `zip` 2.2, `enumerate` 1.5, `pop` 1.2 to 1.4, a copy or `+` of a list of 200,000 rows (the block of the copy is over `LC_KEEP`, the pages are four times as many as boxed) 1.3 to 1.5, insert and remove in the middle 1.3 to 1.5, and the peak memory of `rows` is 7 percent higher than boxed (the cache keeps up to 16 MiB). The first three are the object that a row becomes when it goes into a tuple or an `Opt` (one allocation more for each element than boxed code, which keeps the pointer): they need S2-like work (a tuple or `Opt` of a flat struct that holds its fields, or `zip` and `enumerate` that fuse into the loop that reads them, 9.322), or a `pop` that returns the row to its reader without an object. Nothing is wrong in the layout: no failing test, no divergence of the output. The switch is built and tested (`FLAT_BY_DEFAULT` in `selfhost/src/build.sq`, false; `--no-flat-lists` and `SIQ_FLAT_LISTS=0` for boxed, `--flat-lists` and `SIQ_FLAT_LISTS=1` for flat, `SIQ_FLAT_LISTS=default` builds as the default will: a program that the flat proof of `!noalloc` refuses (E0511) falls back to boxed elements instead of failing, test `a_whole_element_read_is_an_allocation_for_noalloc_with_flat_lists`), so turning the default on is one constant, the re-run of the world with `SIQ_FLAT_LISTS=default` and the measurement of the rows above.

### 9.20 S2: the rows that blocked the default, measured again, and what was built (2026-12-17)

**Question.** The default stays off because of six rows (`zip`, `enumerate`, `pop`, copy or `+` of 200,000 rows, insert and remove in the middle, the peak memory of `rows`). Re-measure them, find the cost at the instruction level, fix them in order of gain, run the world with the flag, and flip `FLAT_BY_DEFAULT` only if none is slower than boxed beyond noise.

**Costs found** (dumps of `siq sir`, `gdb` on a Linux build, page-fault counts of `/usr/bin/time`).
- `zip` and `enumerate`: the call is a library function with a loop that builds a list of pairs; for each element flat code reads whole elements (an object each: allocation, four-word copy), a tuple object, a push, and the loop that reads the list frees all three; boxed code makes one object and two reference-count increments.
- `pop`: the inlined `List.pop` ends in a join block whose parameter is an `Opt` (an object), `List.remove` returns a pair object holding the element, and flat code builds a third object from the row; the helper `fl_remove` is a generic call (bounds, `fl_unique`, `alloc`, word loop, `result_pair`).
- Copy of 200,000 rows: not the memcpy. A Linux run had 633,610 minor page faults against 3,945 and 2 s of system time: the cache of freed large blocks (S1e) was full of the old halves of the doubled list that had built the rows, a new 6 MiB block did not fit under its limit and was refused, so every copy was a fresh mapping (`gdb` on `mmap`/`munmap`: one pair per copy). A list made with `with_capacity` had none of it.
- Peak of `rows`: `sort_by_mut` was `let s = self.sort_by(key); self = s`, a second list of 33 MB next to the first.
- Insert and remove in the middle: rows move 32 bytes at a time; 1.1 to 1.14 times boxed on 1,000 rows, which is four times the bytes of pointers.

**Built** (each a commit with a golden, in `compiler/tests/flatlist/`).
1. `opt.pair_fuse` (S2a): `for (a,b) in xs.zip(ys)` and `for (i,x) in xs.enumerate()`, and any use of the pair list by `len` and `index_unchecked` only, read the source lists: the length is the shorter length without a branch, element `i` is the tuple of the two reads, which `sroa`, `elemfld` and `flatrows` take apart. Not done when the source is consumed (changed) after the call. Boxed code gains as much. Golden `pairs.sq`.
2. `List.permute` (S2d): `sort_by_mut` follows the cycles of the sorting permutation in the list (one element held per cycle). Golden `sortmut.sq`.
3. Copy capacity and the cache (S2c): a copy of a flat list has a quarter more rows (was twice), and when a new large block does not fit, the cache gives up its largest block and takes the new one (it refused it before; the first version of the change took the rotor's slot and raised the peak, the largest block does not).
4. `vsplit` makes a placeholder for the payload of a variant that does not have it (a struct of defaults, a tuple, an empty list), and `opt.thread_cond` (S2e) skips a block whose only work is a test of constants that its predecessors pass: the join of `if empty { none } else { some(x) }` after inlining (`pop`, `first`, `last`, `get`, any function of a program written so) no longer makes an `Opt`. The entry edge of a loop header is left alone (found by the `opt` suite: unrolling looks for it), unsigned 64-bit constants are compared as unsigned (found by fuzz seed 83, kept as `fuzzfound/thread_unsigned_compare`). Golden `pops.sq`; the wrong builds `pairmut_len`, `pairmut_idx` and `thrmut` (refused unless `SIQ_ALLOW_VEC_MUTANT=1`) are caught by `pairs.sq`.
5. `opt.flat_pops` (S2e): with the flag, `remove` of a flat list whose element is dropped or read by fields becomes the field reads (`index`, before the row goes, so the trap is the same) and `List.drop_at` (`fl_drop_at`: no pair, no object). Goldens `pops.sq`, `trap_remove.sq`.

**Measured** (Windows x86-64, a busy machine, interleaved rounds, minima of 7, cpu time = user + kernel; A/A within 3 percent unless noted; `ob`/`of` the earlier compiler with and without the flag, `nb`/`nf` the compiler of this change; ratios to `ob`; equal output everywhere):

| workload (list of 200,000 four-field structs unless said) | `of` | `nb` | `nf` |
|---|---:|---:|---:|
| `for (a,b) in xs.zip(ys)` | 1.50 | 0.25 | **0.25** |
| `for (i,x) in xs.enumerate()` | 1.60 | 0.20 | **0.20** |
| `pop` until empty, push again (100,000) | 1.06 | 0.70 | **0.22** |
| `clear` (remove of the last element) | 1.32 | 1.04 | **0.39** |
| copy of a shared list, one field update | 2.00 | 0.93 | **0.29** |
| `xs + ys` | 1.05 | 1.09 | 1.05 |
| `remove(500)` then `insert(300)` of 1,000 rows | 1.08 | 1.03 | **1.11** |
| `xs.zip(ys).map(..).sum()` (the pair list is built) | 1.43 | 1.00 | **1.43** |
| `xs.enumerate().map(..).sum()` | 1.75 | 1.25 | **1.75** |
| a pair list that is kept | 1.60 | 1.00 | **1.60** |

Peak working set (`bench/perf/flat.py`, flat / boxed MiB): `rows` 102.4 before, 76.6 now (boxed 95.6); `particles` 63.1 / 63.9 (80.2); `sort_structs` 34.7 / 26.5 (49.6).

**What still blocks the default.** (1) A list of pairs that is built (`zip(..).map`, `enumerate().filter`, a pair list that is stored): 1.4 to 1.75 times boxed. Each element is two row objects and a tuple that the flat code allocates and frees where boxed code increments counts. The cure is a flat tuple: a tuple whose parts are flat structs keeps their words in its own object, a whole-element read that goes into a tuple is a row copy, and a part read as fields is a field read of the tuple (the same step `rc.flat_fusions` took for `push`). It is a new layout for tuples in the code generator, `noalloc`, the helpers and the leak check: not started. (2) Insert and remove of a whole element in the middle: 1.1 times (a row is four pointers; the cost is the bytes moved). (3) A list that grows past 100 MB by pushes (20 million rows: 1.35 times; the doubled blocks are copied and faulted in, boxed code grows a pointer array a quarter of the size). (4) AArch64, RISC-V and macOS take the flag out (`target_passes`): the Mac and Linux AArch64 images are the boxed ones; nothing of S2 ran flat there (the optimizer passes `pair_fuse`, `vsplit`, `thread_cond` and `permute` do run there, boxed).

**Decision.** `FLAT_BY_DEFAULT` stays `false`: rows 1 to 3 above are slower than boxed beyond noise. The six rows of the audit: `zip` and `enumerate` as loops, `pop`, copy, and the memory of `rows` are fixed (faster than boxed); `+` is equal; insert and remove in the middle is 1.1 and the pair list that is built is the open one.

**Safety.** Windows, with the compiler of the middle of the work, the 29 suites `native std opt rc flatlist fusion elemfld hof bounds places corpus expect sim determinism fuzz_diff fuzz_native map_text verify regcheck spec examples diff task heap_check job_pool bytebuf closure_caps par_parts traps` three times (no flag, `SIQ_FLAT_LISTS=1`, `SIQ_FLAT_LISTS=default`) found two faults of `thread_cond` (fuzz seed 83 in `fuzz_diff`, the unrolling test of `opt`), both fixed and kept as tests; the other failures were limits of time under load (`fuzz_native` takes 750 s, a timing line of `traps`, an offline Android device). With the final compiler (stage 2 = stage 3 from the pinned seed, twice) the three configurations ran `native`, `bounds`, `flatlist`, `fusion`, `fuzz_found`, `fuzz_diff`, `cli`, `std`, `elemfld` and others again: green, but `corpus` (`corpus/library/std_formats.sq` is out of date against `compiler/tests/lib/std_formats.sq` since 9.666, not by this change) and the last of the `opt` suite, which a loaded machine did not finish in time. `compiler/tests/fuzz/run.py` 1,000 seeds on six backends (interpreter, native with and without the optimizer, flat and boxed), `flatops.py` 400 programs: no difference. Linux (cross-built compiler, WSL): `flatlist fusion opt native std elemfld fuzz_found fuzz_diff` green except `std` `library_modules_have_no_diagnostics` (the compiler was built before the library was regenerated) and the wrong-build test with `thrmut` on `pairs.sq` (now on `pops.sq`). The Mac (cross-built compiler, the passes of this change run there on boxed lists): `flatlist fusion opt native elemfld fuzz_found` green. Not run: the whole `cargo test` (360 suites), AArch64 Linux, RISC-V, wasm suites beyond those inside `flatlist`.

### 9.20 S2b: the pair list that a combinator reads, and what flat tuples would still be for (2026-12-18)

**Built.** `opt.pair_inline`: a call of `List.map`, `filter`, `fold`, `any`, `all`, `count` or `for_each` whose list is the only-used result of `zip` or `enumerate` is inlined (the combinator is a loop of the library and was never inlined), so the pair list is read by `len` and `index_unchecked` only, `pair_fuse` removes it, and the closure is a known closure called directly. No new layout: a tuple is still an object where it is stored or passed on. The golden `pairs.sq` has the combinator forms; stage 2 = stage 3; `fuzz/run.py` 1,000 seeds (interpreter, native, native without the optimizer, flat and boxed): no difference.

**Measured** (Windows, interleaved minima of 9, wall time, ratios to the boxed build of the compiler of main before this step; the machine was shared):

| workload (200,000 four-field structs) | main flat | this boxed | this flat |
|---|---:|---:|---:|
| `xs.zip(ys).map(..).sum()` | 1.13 | 0.24 | 0.13 |
| `xs.enumerate().filter(..).map(..).sum()` | 1.41 | 0.22 | 0.30 |
| `xs.zip(ys).fold(..)` | 1.20 | 0.27 | 0.16 |
| a pair list that is kept (`keep = xs.zip(ys)`) | 1.41 | 0.96 | **1.53** |
| `sort_structs`, `rows` (the in-place `sort_by_mut`) | 0.39 / 0.61 | 0.94 / 1.10 | 0.48 / 0.81 |

The std.ui frame of `demos/editor` (`siq bench`, allocations per run of one frame plus the warm-up): 54,434 before, 53,446 now: its allocations are not pair lists, so this step does not touch them. `nbody` is unchanged (1.05 boxed, 1.15 flat of Rust's twin, noise of 10 percent). The in-place `sort_by_mut` (S2d) costs time: the sorts of flat rows take 20 to 30 percent longer than with a second list (random reads and writes against sequential writes) for a third less memory; they are still 2 times faster than boxed.

**What is left and the decision.** A pair list that is stored or returned is an object per pair holding two row objects (flat 1.5 times boxed); that, and the allocations of `std.ui` (variants and tuples that live a short time inside functions that `sroa` cannot see through), need the flat-slot replacement of tuples and small variants (a local tuple or variant of at most four words that is not address-taken lives in registers or in the frame, also across a call by a result in registers) and, for stored pair lists, a flat tuple layout. That is the layout work of the research report (R48): niche only at 0, direct tag on ties, never silent boxing, a switch to turn it off (`--no-niche`), `Buf` and `@export(c)` layouts explicit. It was not started: it touches the code generator, the register allocator, `rc`, `noalloc` and the helpers, and needs its own differential suite on the interpreter and the three targets. `FLAT_BY_DEFAULT` stays false; the rows still above boxed are the stored pair list (1.5) and insert or remove of a whole element in the middle (1.1).

### 9.20 S2f: flat lists and flat tuples are one switch, the second optimization of a flat build is gone, and why the default stays off (2026-12-25)

**The build time.** The compiler built with both layouts took 1.4 to 1.5 times as long, and the full optimizer run that follows `opt_flat.flat_tuples` was named as the cause. It is not: `--time-passes` puts a quarter of the build in the flat proof of `!noalloc`, which optimizes the whole program a second time whenever the word `noalloc` is anywhere in the text (in the compiler it is in messages and comments only). The proof now runs only when a function or a block of the lowered program carries the mark (`noalloc.any_marked`, the test the proof at check time already had); without a mark it had nothing to look at. Self-build, CPU time and peak memory: flat with tuples 135.6 and 135.5 s and 1,961 MB before, 97.5 and 105.7 s and 1,645 MB after; flat without tuples 103.2 and 101.1 s, boxed 99.1 and 92.0 s, both 1,645 MB. So a flat build still takes about 6 percent more than a boxed one, and the run after `flat_tuples` is below the noise: no lighter cleanup was made. A program that does have `!noalloc` code still pays for the proof.

**One switch.** `--flat-lists`, `SIQ_FLAT_LISTS=1` and `SIQ_FLAT_LISTS=default` lay out the tuples too; `SIQ_FLAT_TUPLES=0` leaves them out, for comparisons. Lists alone would bring back the stored pair list that is 1.6 times slower than boxed.

**An element that only some branches use** (`opt.sink_flat_structs`). `for x in xs{if x.age>y.age{b=some(x)}}` built an object for every element. The struct is now built in each block that uses it, when no block that uses it can be reached again from another (or from itself) without passing the read: no run builds more objects than before. Golden `branches.sq`, and a test of where the struct is built.

**Measured** (Windows x86-64, shared machine, interleaved, minima of 4 or 5, cycles of the process, ratios to boxed; two copies of the boxed program differ by up to 1.25 in the worst row; lists of 1,000 to 500,000 structs of four fields unless said):

| workload | flat, before the sinking | flat, now |
|---|---:|---:|
| growing one list of 20 million rows | 0.58 (783 against 1,389 MB) | |
| `sort_by` on two fields | 0.44 (31 against 22 MB) | |
| `sort_structs`, `rows`, `particles` | 0.56, 0.62, 0.60 | |
| a kept `enumerate` | 0.28 | |
| a kept `zip` | 0.78 | 0.73 |
| `map` to a new struct | 0.55 | |
| `nbody`, `List[(Int, Int)]`, a sieve on `List[Bool]`, reads of `Map[Int, S]` | 0.93 to 0.99 | |
| the best element in an `Opt` | 0.91 | 0.91 | 7 / 15 / 15 | 0.76 | 0.91 | 9 / 19 / 17 |
| an element given to a function that is not inlined | 0.91 | 0.92 | 7 / 15 / 15 | 0.86 | 0.85 | 9 / 19 / 17 |
| the same, a function that calls itself | 0.86 | 0.87 | 7 / 15 / 15 | 0.80 | 0.81 | 9 / 19 / 17 |
| `clear` | 0.69 | 0.70 | 3 / 5 / 5 | 0.66 | 0.67 | 5 / 7 / 7 |
| `xs + ys` | 0.46 | 0.47 | 26 / 32 / 32 | 0.35 | 0.34 | 28 / 36 / 34 |
| copy of a shared list, then one change | 0.23 | 0.23 | 13 / 16 / 16 | 0.27 | 0.21 | 15 / 21 / 18 |
| `for (i,x) in xs.enumerate()` | 1.00 | 0.99 | 7 / 15 / 15 | 0.67 | 0.73 | 9 / 19 / 17 |
| a kept `enumerate` | 0.21 | 0.22 | 15 / 29 / 29 | 0.21 | 0.21 | 17 / 33 / 31 |
| `enumerate().map(..).sum()` | 0.61 | 0.61 | 9 / 16 / 16 | 0.45 | 0.44 | 11 / 21 / 18 |
| `filter`, 300,000 rows | 0.48 | 0.52 | 19 / 24 / 24 | 0.36 | 0.42 | 22 / 30 / 26 |
| `filter` that keeps nearly every row | 0.58 | 0.60 | 13 / 16 / 16 | 0.45 | 0.54 | 15 / 21 / 18 |
| group into `Map[Int, List[S]]` | 0.94 | 0.94 | 18 / 21 / 21 | 0.95 | 0.96 | 20 / 24 / 22 |
| growing one list of 8 million rows | 0.31 | 0.36 | 245 / 551 / 551 | 0.27 | 0.30 | 247 / 565 / 552 |
| 20 million rows | 0.27 | 0.36 | 612 / 1375 / 1375 | 0.26 | 0.30 | 613 / 1389 / 1376 |
| 1,000 results of a `filter` that keeps 1 in 200, all held | 0.83 | 0.82 | **20** / 16 / 12 | 0.99 | 1.02 | **22** / 16 / 14 |
| `map` to a new struct | 0.29 | 0.30 | 13 / 29 / 29 | 0.19 | 0.20 | 15 / 34 / 31 |
| update of `Map[Int, S]` | 0.85 | 0.85 | 1 / 1 / 1 | 0.81 | 0.99 | 3 / 3 / 3 |
| `remove` and `insert` in the middle of 1,000 rows | 0.92 | 0.93 | 1 / 1 / 1 | **1.51** | 0.84 | 3 / 3 / 3 |
| `nbody` | 0.92 | 0.92 | 1 / 1 / 1 | 0.95 | 0.93 | 3 / 3 / 3 |
| `particles` | 0.85 | 0.86 | 32 / 70 / 70 | 0.70 | 0.67 | 34 / 80 / 72 |
| `pop` until empty, push again | 0.67 | 0.67 | 4 / 8 / 8 | 0.56 | 0.54 | 6 / 11 / 10 |
| `rows` | 0.68 | 0.69 | 55 / 85 / 85 | 0.57 | 0.61 | 57 / 96 / 87 |
| `sort_by` on two fields | 0.62 | 0.63 | 16 / 18 / 18 | 0.42 | 0.37 | 19 / 22 / 20 |
| make and sort 100,000 rows of eight fields | 0.52 | 0.53 | 9 / 16 / 16 | 0.25 | 0.31 | 11 / 19 / 18 |
| `sort_structs` | 0.48 | 0.49 | 16 / 43 / 43 | 0.47 | 0.43 | 19 / 50 / 45 |
| elements into one of two lists | 0.49 | 0.49 | 16 / 17 / 17 | 0.45 | 0.38 | 18 / 21 / 19 |
| swap of two elements | 0.65 | 0.65 | 4 / 8 / 8 | 0.81 | 0.85 | 6 / 11 / 10 |
| `for (a,b) in xs.zip(ys)` | 0.89 | 0.90 | 13 / 29 / 29 | 0.34 | 0.35 | 15 / 33 / 31 |
| a kept `zip` | 0.38 | 0.38 | 26 / 42 / 42 | 0.32 | 0.33 | 28 / 47 / 44 |
| `map` of a kept `zip` | 0.31 | 0.31 | 27 / 44 / 44 | 0.24 | 0.27 | 29 / 48 / 46 |
| `zip(..).map(..).sum()` | 0.39 | 0.39 | 15 / 30 / 30 | 0.29 | 0.32 | 17 / 34 / 32 |
| 2,000 lists of 20 rows with four fields, all held | 0.91 | 0.93 | 5 / 5 / 5 | 0.80 | 0.83 | 7 / 7 / 7 |
| the same, 130 rows | 0.80 | 0.80 | 32 / 32 / 32 | 0.43 | 0.46 | 34 / 34 / 34 |
| the same, 300 rows | 0.78 | 0.77 | 63 / 69 / 69 | 0.51 | 0.59 | 57 / 68 / 68 |
| the same, 600 rows | 0.90 | 0.89 | 126 / 137 / 137 | 0.53 | 0.58 | 104 / 124 / 124 |
| the same, 1,100 rows | 0.89 | 0.88 | 157 / 230 / 230 | 0.56 | 0.54 | 136 / 216 / 216 |
| the same, 140 rows with two fields | 0.66 | 0.67 | 16 / 34 / 34 | 0.33 | 0.38 | 19 / 36 / 36 |
| the same, 70 rows with eight fields | 0.96 | 0.96 | **32** / 26 / 26 | 0.71 | 0.70 | **34** / 28 / 28 |
| 40 lists of the same 50,000 elements, two fields | 0.96 | 0.96 | **32** / 20 / 20 | 1.01 | 1.03 | **36** / 25 / 24 |
| the same, four fields | 1.00 | 1.01 | **64** / 20 / 20 | **1.39** | **1.41** | **67** / 25 / 24 |
| the same, eight fields | **1.07** | **1.08** | **127** / 24 / 23 | **1.91** | **1.88** | **129** / 28 / 27 |

The log program of one million lines (`List` of a struct with two `Str` fields) uses 345 MB in either layout and the time differs by less than a tenth: a struct with a `Str` is not flat. `List[Bool]` and lists of small integers are not packed by this layout.

**Decision: `FLAT_BY_DEFAULT` stays `false`.** The bold rows are everyday code and 1.5 to 3 times slower, in every run. What they need: a parameter that takes a row by its fields or by a pointer into the list (a function that is not inlined gets an object made for the call), and for lists that grow, fewer fresh mappings (the two lists of the split fault in about 4,000 pages at each pass, because blocks of a growth of 3 MB of rows do not stay under `LC_CAP`; about 40 percent of the difference is time in the system). Rows of more than four words might stay boxed: not tried. The flag still names more targets than x86-64 (`codegen.flat_target`), so a default needs a run of each of them, or a list of its own.

**Tests.** `compiler/tests/fuzz/flatops.py` made no list of pairs, so the flat tuples had no random test: it now keeps lists of `(Int, S)` and `(S, S)` (made by `enumerate` and `zip`, changed by a push, a store, a remove, an alias, a slice) and uses elements in some branches only. Windows: 524 of its programs and 400 of `fuzz/run.py` (interpreter, flat with and without the optimizer, boxed) with no difference; `flatlist`, `opt`, `opt_bisect`, `opt_exh`, `fusion`, `hof`, `static_kernels`, `trap_frames`, `bounds`, `bounds_exact`, `wasm`, `pass_bits`, `spec`, `expect`, `cli`; stage 2 = stage 3; the compiler built with flat lists and tuples builds the same bytes of a boxed compiler as the boxed one. Linux x86-64: 200 programs of `flatops.py` and the goldens `branches`, `tuples`, `pairs`, `rows` and `tasks` on 1 and 8 threads with the leak check. Four programs built without the flag are the same bytes as before for Windows, and for `linux-arm64`; three of them for wasm (the fourth does not build there). Not run: the whole `cargo test`, the whole tree with the flag on, a flat program on macOS, AArch64 or RISC-V, `--lib` with flat lists. By reading only: a struct with `@layout(c)`, or with a field that is no plain scalar (`secret.Secret` holds a closure), is never flat (`Cx.flat_struct_words`).

### 9.20 S2g: rows that hold texts (2026-12-26)

**What is flat now.** With `--flat-lists`, a `List` of a struct of at most eight fields, each a scalar or a `Str` and at least one a `Str`, holds the fields as rows (`Cx.str_row`). Before, one `Str` field kept the whole list boxed. The row owns a reference to each of its texts; the texts themselves stay objects of their own. A tuple with such a struct in it, and a struct with a list, a map or another struct, stay boxed.

**How.** The scalar helpers are untouched. `runtime.sq` has a second family (`fs_push`, `fs_insert`, `fs_remove`, `fs_set`, `fs_slice`, ...), emitted only into a program that has such a list. They read the element and reference its texts before they copy, grow or release anything, so an element that is a row of the same list is safe. A list that goes to another thread marks the texts of its rows as shared, as it did for its objects; a task that copies a shared list and finds itself the last owner releases the rows of the old one. A read of a text by field (`xs[i].name`) is borrowed from the list as an element is, and an element built only to be stored goes into the row without an object.

**Measured** (Windows x86-64, interleaved, minima of 15, of 9 for the two logs; cycles of the process, ratio to boxed, peak committed memory; two copies of the boxed program differ by at most 0.02; 200,000 rows of `{Int, Str, Int, Str}` unless said). The flag before this change is boxed for these programs: 0.96 to 1.02 in every row.

| workload | flat against boxed | memory, flat against boxed |
|---|---:|---:|
| `map` to a new struct | 0.42 | 34 / 34 MB |
| a field update in place, `xs[i].name = t` | 0.52 | 27 / 19 MB |
| growing one list of 5 million rows | 0.62 | 317 / 403 MB |
| make 300,000 rows of eight fields, two of them texts, and sort them four times | 0.90 | 69 / 58 MB |
| `sort_by_mut` on a text, `sort_by` on a computed key | 0.94, 1.01 | 32 / 25, 44 / 39 MB |
| a loop that reads two fields | 1.07 | 27 / 19 MB |
| `filter` that keeps nearly every row | 1.17 | 27 / 22 MB |
| an element given to a function that is not inlined | **1.39** | 27 / 19 MB |
| copy of a shared list, then one change | **1.45** | 35 / 23 MB |
| `remove` and `insert` in the middle of 1,000 rows | **1.47** | 2 / 2 MB |
| swap of two elements | **1.99** (1.08 for a row of four `Int`) | 14 / 10 MB |
| elements into one of two lists | **2.18** | 35 / 22 MB |
| `bench/perf/flat/log_rows.sq`, a log of one million lines | 0.93 | 329 / 357 MB |
| the same log, its lines taken from `lines()` | 0.96 | 316 / 357 MB |

The program behind the 345 MB of S2f is not in the repository; `log_rows.sq` is a new one of the same shape. It saves 8 percent (11 with `lines()`), not more, because most of its memory is the texts, and each of them is still an object of its own. Ten of the other thirteen programs take more memory than boxed, not less: a row of four words is 32 bytes for each place of the capacity where a pointer was 8, so a list with room to grow, or a second list of the same elements, costs more. Texts stored inside the row, or a slice of the log in place of a copy, is what would lower the log further: not tried.

**Decision: `FLAT_BY_DEFAULT` stays `false`.** The bold rows are everyday code. Three of the shapes were slow with scalar rows already (S2f); the swap is slow only with texts, where each text of the two rows has a reference taken and one given up. A default needs a row passed to a function without an object, cheaper growth, and a swap that moves its rows.

**Tests.** Goldens `texts.sq` (aliases, a change of one row, a text shared by rows, a row put into its own list), `text_tasks.sq`, `trap_text.sq` and `trap_text_mid.sq` (a trap after rows were copied); the traces of the store, `insert`, `remove` and the field update; `contain/k06_text_rows.sq` (420 contained traps in changes of a shared list leave its other owner whole); `flatops.py` makes structs with `Str` fields. Eight faults put into the helpers one at a time (a reference not taken, not released, not shared between threads, ...) are all found by these goldens; two were not at first, and `text_tasks.sq` got a part for each. Windows: 450 programs of `flatops.py` with no difference. Linux x86-64, and `linux-arm64` and `linux-riscv64` under qemu: the goldens and 100 programs, with and without the optimizer, with the leak check. The compiler built with `--flat-lists` writes the same bytes as the boxed one. Without the flag, 200 programs for seven targets are the same bytes as before (1,317 images). Not run: a flat program on macOS (built only), real ARM or RISC-V hardware.

### 9.20 S2h: an element goes to a function by its fields, rows move without an object, and which rows still block the default (2026-12-29)

**An element given to a function** (`opt_row.sq`, `opt.row_args`). `f(xs[i])` of a flat list read the fields, built an object for them, called and dropped it. A function that only reads a struct parameter now gets a copy that takes the fields, one parameter each, in the place of the struct, and a call whose argument is a struct made on the spot goes to the copy. "Only reads" is: fields, one store of the whole into a list, or an argument in the place of such a parameter (a greatest fixpoint, so functions that call themselves or each other count). The fields are values, not a pointer into the list. A borrowed row would be one register whatever the width, but every growth, write and drop of the list while the callee runs would have to be excluded, through closures, tasks and aliases, and a mistake there is a silent wrong result; with values there is nothing to exclude. The copy starts by building the struct from its parameters again, so its body means the same whatever it does with it: the rule for "only reads" decides what is gained, not what is right. The original stays for function values, tasks, methods behind `dyn`, exports and callers that hold an object. Not taken apart: a `mut` parameter, more than 12 fields read in all parameters of a function (six integers and eight floats go in registers, the rest on the stack), functions with vectors or assembly. The test of the index stays where the element was read, also when the callee never looks at the first field.

**Rows that move.** `remove` whose element is used as a whole reads the row and lets it go by `List.drop_at`; `insert` is `List.insert_at` (no pair of `()` and the list), and a struct made for it is written into the row from the stack. The exchange `let t=xs[i]; xs[i]=xs[j]; xs[j]=t` of rows with texts is `List.swap_rows` (`opt.flat_swaps`): the words change places and no text is counted; the two tests of the indexes stay where the reads were.

**Growth and the cache of freed blocks.** A full list grew to twice what it needed, not twice what it had: 4, 10, 22 rows and on, 393,214 places for 200,000 rows where a list of pointers takes 262,144. It doubles its capacity now. The cache holds 128 blocks, 48 MiB, blocks of up to 20 MiB in a flat build (8, 16 and 10 before and without the flag): two lists that grow side by side, or a hundred groups, found nothing in it and faulted their pages in again at each pass. On Windows the pages of an old block above the limit of the cache go back while it is copied (9.793); that limit is the one of the build.

**Measured.** Cycles of the process, minima of 7 interleaved runs, ratio to the boxed build; "before" is the flat build of the compiler before this change. M1: two copies of the boxed programs differ by at most 0.03. Windows x86-64: other work kept the machine at full load and two copies differ by 0.1 and more in some rows (marked `~`: 0.2 and more), so only large differences mean something. Lists of 200,000 rows of four words unless said.

| workload | M1 before | M1 now | x86-64 before | x86-64 now |
|---|---:|---:|---:|---:|
| an element given to a function that is not inlined | 1.28 | 0.92 | 1.35 | 0.86 |
| the same, a function that calls itself up to eight deep | 1.85 | **1.07** | 1.50 | 0.89 |
| the same with texts | 1.37 | 0.93 | 1.14 | 0.83 |
| elements into one of two lists | 1.63 | 0.60 | 2.27 | 0.79 |
| the same with texts | 1.13 | 0.82 | ~3.26 | ~**2.44** |
| the same with texts, 20,000 rows | 1.48 | **1.51** | 1.22 | **1.26** |
| `filter` that keeps nearly every row | 1.54 | 0.85 | 1.27 | 0.60 |
| the same, 300,000 rows | 1.22 | 0.97 | 1.04 | 0.78 |
| the same with texts | 0.83 | 0.70 | ~1.93 | ~**1.51** |
| `remove` and `insert` in the middle of 1,000 rows | 1.56 | 0.91 | 1.14 | 0.98 |
| the same with texts | 1.58 | 0.93 | 1.19 | 0.95 |
| swap of two elements | 0.67 | 0.66 | 0.84 | 0.98 |
| the same with texts | 1.52 | 0.87 | 1.52 | 0.85 |
| copy of a shared list, then one change | 0.26 | 0.24 | 0.30 | 0.23 |
| the same with texts | 0.73 | 0.71 | ~2.55 | ~**2.42** |
| the same with texts, 20,000 rows | 2.27 | **1.65** | 1.80 | **1.55** |
| group into `Map[Int, List[S]]` | 0.99 | 0.94 | 1.13 | **1.07** |
| `for (a,b) in xs.zip(ys)` | 0.89 | 0.89 | 0.38 | 0.39 |
| `for (i,x) in xs.enumerate()` | 1.01 | 1.00 | 0.77 | 0.77 |
| a kept `zip` | 0.64 | 0.39 | ~0.66 | ~0.31 |
| `map` of a kept `zip` | 0.51 | 0.33 | 0.59 | 0.28 |
| `zip(..).map(..).sum()` | 0.40 | 0.39 | 0.38 | 0.40 |
| `enumerate().map(..).sum()` | 0.67 | 0.66 | 0.35 | 0.31 |
| a kept `enumerate` | 0.23 | 0.23 | 0.17 | 0.20 |
| growing one list of 8 million rows | 0.67 | 0.53 | 0.65 | 0.53 |
| 20 million rows | 0.55 | 0.64 | 0.52 | 0.65 |
| `xs + ys` | 0.71 | 0.49 | 0.76 | 0.34 |
| `pop` until empty, push again | 0.69 | 0.68 | 0.55 | 0.57 |
| `clear` | 0.80 | 0.78 | 0.73 | 0.74 |
| `map` to a new struct | 0.33 | 0.32 | 0.28 | 0.27 |
| the same with texts | 0.56 | 0.56 | 0.46 | 0.49 |
| update of `Map[Int, S]` | 0.84 | 0.84 | 0.91 | 0.95 |
| the best element in an `Opt` | 0.91 | 0.91 | 0.66 | 0.65 |
| `sort_by` on two fields | 0.66 | 0.64 | 0.66 | 0.64 |
| make and sort 100,000 rows of eight fields | 0.71 | 0.57 | ~0.76 | ~0.51 |
| sort by a text | 0.98 | 0.97 | ~1.07 | ~**1.17** |
| a loop that reads two fields, with texts | 1.04 | 1.04 | 0.56 | 0.55 |
| `rows` | 0.71 | 0.71 | 0.63 | 0.62 |
| `particles` | 0.90 | 0.89 | 0.57 | 0.56 |
| `sort_structs` | 0.51 | 0.49 | 0.33 | 0.45 |
| `nbody` | 0.92 | 0.92 | 0.91 | 0.93 |
| `log_rows` | 0.98 | 0.97 | 1.05 | **1.17** |

Peak memory, flat against boxed, MB (footprint on the M1, working set on Windows): `rows` 75 / 85 and 77 / 96, `particles` 64 / 70 and 66 / 80, `sort_structs` 25 / 43 and 27 / 50, 20 million rows 1,058 / 1,375 and 1,060 / 1,389 (782 before, and 0.55 of the time instead of 0.64 on the M1: the capacity is a power of two now, which is a bad fit for that length, where the old growth happened to end close to it), `split` 23 / 17 and 25 / 21, `filter` of 300,000 rows 36 / 24 and 38 / 30, `group` 34 / 21 and 34 / 24, rows with texts 1.05 to 1.2 times boxed.

**Decision: `FLAT_BY_DEFAULT` stays `false`.** The bar is 5 percent in every line and 7 percent of memory, and it is not met. Rows of scalars miss it in two places: a function that calls itself with the element (1.07 on the M1, where two copies of one program are equal to 0.002, so this is real) and the groups on x86-64 (1.07, within the noise there); their memory is above boxed in the lists that grow by pushes side by side or are left over from a filter. Rows with texts miss it clearly: a copy of a shared list, a `filter` that keeps nearly everything and the split count two texts for each row where a boxed element is one count. On the M1 that shows for lists that fit in its caches (20,000 rows: 1.5 to 1.65), on x86-64 at every size. The loop over the texts of a copied list now takes them a column at a time (1.4 against 2.1 times the instructions of boxed), which is what could be done in place; the rest needs a row that owns one count for all its texts, or texts inside the row. The other way is a default for rows of scalars alone, with texts boxed as before S2g; it still needs the recursive call accepted or made faster, and the memory of `filter`, `group` and `split` looked at.

**Tests.** Goldens `rowargs.sq`, `moves.sq`, `trap_rowarg.sq`, `trap_swap.sq`, `trap_move.sq` (recursion, two functions in a ring, more fields than registers, the list changed, emptied, grown and replaced by the callee, texts that outlive their element, function values, closures, `dyn`), a test of the forms in the SIR, one of blocks whose pages went back, `evict.sq` with more freed blocks and bytes than the cache holds, `last_owner.sq` (tasks that copy one list at the same time, where the last one gives up the old rows; it and `evict.sq` also run on six threads), a program near its heap limit that needs every block of the cache back, rows of 600 and 4,200 words put in by `insert`, the wrong build `rowmut`. `flatops.py` hands elements to functions that read, store or destroy, moves them and exchanges them.

### 9.20 S2i: rows of scalars as a layout of their own, and what a recursion over elements costs (2026-12-29)

**The switch says which rows.** `--flat-lists=scalars` (`SIQ_FLAT_LISTS=scalars`): structs and tuples of scalars are rows of the list, a struct that holds a text is an object as in the boxed layout. `--flat-lists` (`SIQ_FLAT_LISTS=1`) is both kinds, as before. `SIQ_FLAT_LISTS=default` does what the default would do: scalars, and boxed elements where `!noalloc` code of the program is refused with rows. For a program without texts in rows the first two are the same bytes. `FLAT_BY_DEFAULT` is `false`.

**A struct in the frame of the caller (`struct.frame`).** `row_args` gives a function the fields of a struct in the place of the struct. In a function that calls itself every field is a value that lives over the call, so a level of the recursion took a word for each: with 12 fields 8 MB of stack ended after 52,000 calls instead of 516,000. A function in a cycle of calls takes the struct as before now where the fields would make its frame larger, and the caller outside the cycle builds the struct in its own frame, with a count of -1 (the count of the static objects, which nobody changes), so nothing is allocated or freed. A callee may keep nothing of it: the parameter is only read, the same rule as for the fields. Not for a function that waits, because the frame it is called from is gone when it goes on, and not for a struct with texts, whose references would need an owner; a function with such a struct in its frame is not made a loop by the tail call pass.

**A new element at each level (`opt.whole_rows`).** `f(xs, xs[k], n - 1)` inside `f` reads the row as a whole again when the fields would be what lives over the call: one object, freed when the call is back.

| calls until 8 MB of stack are used (Windows), 12 fields | boxed | rows before | rows now |
|---|---:|---:|---:|
| the element goes down unchanged (read after the call, in a ring of two, as the last thing) | 512,561 | from 43,209 | 512,561 |
| a new element at each level | 252,833 | 26,976 | 157,844 |

The second line is 48 bytes a level against 32 whatever the number of fields. The time of the recursive call of S2h against boxed: 0.88 on the M1 (1.07 before) and 0.75 on x86-64.

**`!noalloc`.** `row_args` left out a callee that promises `!noalloc`, so `f(xs[i])` was refused when `f` had the bound and accepted when it had none. It does not matter now. What code with the bound may do with boxed elements and still not with rows of scalars, because the element is needed as an object that lives longer than the read: keep the best element so far over a loop (`best = p`), give an element back whole, also through a recursion, and `xs.get(i)` or `xs.last()` taken apart by a `match`. The message names the place; the test `what_noalloc_code_may_do_with_an_element` holds the list.

**Tests.** `frames.sq` (twelve fields and more, rings, elements that change, functions that wait, tasks, texts, `own` parameters, a call that hands over one struct or the other), `trap_frame.sq`, depth against boxed, the layouts by their images. `compiler/tests/tools/flat_mutants.py` builds the wrong compilers for the rules of S2h to S2j by name and says which program notices; three edits change no result, and it says why. The four loads after the release of a text in `fs_drop` are each needed on one system at least: rdi and r9 on both, rdx on Windows, rsi on Linux.

### 9.20 S2j: room before a loop, blocks that are full, and rows of scalars against the bars of a default (2026-12-29)

**Room before the loop (`opt_room.sq`, pass `room`).** A list that grows is copied each time it is full, and while it is copied both blocks are there. For a loop `i < n` with a step of one and no way out but its head, and a list that is empty before it:

- a push on every way round: `List.room(n)` before the loop, so the list has at once what it holds at the end;
- a push on some ways round (a `filter`, the elements put into one of two lists): `List.room_upto(n)`, and `List.trim` on the way out of the loop, which moves a list that uses less than half of a large block into one of its size.

Room is no part of what a list is, and every push tests it as before, so a wrong number of rounds can cost time or memory and not change a result. Where the number is 0 or less, over the limit or there is no memory (`rt.try_alloc`), the list starts empty and grows as it did; nothing is reported. Limits: 1 GiB for the first kind; for the second at least 64 KiB, because only a block of its own has pages that cost nothing until they are written, and at most 256 MiB or a sixteenth of the heap limit. A program at a limit of 32 MiB that fills a list of 24 MB ends in "out of memory" without the room and runs with it. On Windows the room counts against what the system has promised (commit) until the list is trimmed, not as used memory.

It is on in a build with rows and off in one with boxed elements, whose images are the same as before; `SIQ_ROOM=1` gives it to a boxed build, `SIQ_ROOM=0` takes it from one with rows.

**Blocks that are full (`runtime.double_rows`, rows only).** A power of two of rows and the two headers, 40 bytes, are just more than a size class, so up to 64 KiB half of each block was never used. A list takes what fits in its block now, and goes from 16 KiB to 64 at once: a hundred groups that grew side by side left as much behind in small blocks as they held. (The first version, `3d9f59344`, went from 4 KiB to 16 at once too. A page of the M1 is 16 KiB, so 2,000 lists of 130 rows with four fields that are all held took 1.47 times boxed there, and 70 rows with eight fields 1.84 times.)

**Measured.** Scalar rows (`--flat-lists=scalars`) against boxed elements; "with room" is the boxed build with `SIQ_ROOM=1`. Cycles of the process, minima of 7 (M1) and 9 (Windows x86-64) interleaved runs. Two copies of the boxed program differ by 0.004 in the median on the M1 (at most 0.07), and by 0.04 on x86-64, which had other work (ten programs by 0.1 to 0.24). Bold: over 1.05 in time or 1.07 in memory.

| workload | M1: time to boxed | to boxed with room | MB: rows / boxed / boxed with room | x86-64: time to boxed | to boxed with room | MB: rows / boxed / boxed with room |
|---|---:|---:|---:|---:|---:|---:|
| the best element in an `Opt` | 0.91 | 0.90 | 7 / 15 / 15 | 0.71 | 0.86 | 9 / 19 / 17 |
| an element given to a function that is not inlined | 0.92 | 0.92 | 7 / 15 / 15 | 0.88 | 0.87 | 9 / 19 / 17 |
| the same, a function that calls itself | 0.85 | 0.86 | 7 / 15 / 15 | 0.77 | 0.80 | 9 / 19 / 17 |
| `clear` | 0.69 | 0.70 | 3 / 5 / 5 | 0.69 | 0.67 | 5 / 7 / 7 |
| `xs + ys` | 0.48 | 0.49 | 26 / 32 / 32 | 0.35 | 0.31 | 28 / 36 / 34 |
| copy of a shared list, then one change | 0.21 | 0.22 | 13 / 16 / 16 | 0.23 | 0.21 | 15 / 21 / 18 |
| `for (i,x) in xs.enumerate()` | 0.99 | 1.00 | 7 / 15 / 15 | 0.78 | 0.70 | 9 / 19 / 17 |
| a kept `enumerate` | 0.21 | 0.22 | 15 / 29 / 29 | 0.20 | 0.21 | 17 / 33 / 31 |
| `enumerate().map(..).sum()` | 0.59 | 0.61 | 9 / 16 / 16 | 0.58 | 0.64 | 11 / 21 / 18 |
| `filter`, 300,000 rows | 0.47 | 0.49 | 19 / 24 / 24 | 0.30 | 0.42 | 22 / 30 / 26 |
| `filter` that keeps nearly every row | 0.56 | 0.56 | 13 / 16 / 16 | 0.41 | 0.53 | 15 / 21 / 18 |
| group into `Map[Int, List[S]]` | 0.92 | 0.92 | 17 / 21 / 21 | 0.91 | 0.94 | 20 / 24 / 22 |
| growing one list of 8 million rows | 0.30 | 0.36 | 245 / 551 / 551 | 0.25 | 0.27 | 247 / 565 / 552 |
| 20 million rows | 0.27 | 0.36 | 612 / 1375 / 1375 | 0.25 | 0.27 | 613 / 1389 / 1376 |
| 1,000 results of a `filter` that keeps 1 in 200, all held | 0.83 | 0.82 | **20** / 16 / 12 | 0.90 | 0.96 | **22** / 16 / 14 |
| `map` to a new struct | 0.30 | 0.30 | 13 / 29 / 29 | 0.15 | 0.16 | 15 / 34 / 31 |
| update of `Map[Int, S]` | 0.84 | 0.84 | 1 / 1 / 1 | 0.98 | 0.86 | 3 / 3 / 3 |
| `remove` and `insert` in the middle of 1,000 rows | 0.92 | 0.92 | 1 / 1 / 1 | 0.77 to 1.41 (see below) | | 3 / 3 / 3 |
| `nbody` | 0.92 | 0.92 | 1 / 1 / 1 | 0.91 | 0.96 | 3 / 3 / 3 |
| `particles` | 0.84 | 0.82 | 32 / 70 / 70 | 0.67 | 0.61 | 34 / 80 / 72 |
| `pop` until empty, push again | 0.67 | 0.67 | 4 / 8 / 8 | 0.60 | 0.57 | 6 / 11 / 10 |
| `rows` | 0.69 | 0.75 | 55 / 85 / 85 | 0.64 | 0.69 | 57 / 96 / 87 |
| `sort_by` on two fields | 0.54 | 0.55 | 17 / 18 / 18 | 0.44 | 0.50 | 19 / 22 / 20 |
| make and sort 100,000 rows of eight fields | 0.53 | 0.48 | 9 / 16 / 16 | 0.19 | 0.19 | 11 / 19 / 18 |
| `sort_structs` | 0.43 | 0.47 | 16 / 43 / 43 | 0.35 | 0.38 | 19 / 50 / 45 |
| elements into one of two lists | 0.44 | 0.45 | 16 / 17 / 17 | 0.47 | 0.65 | 18 / 21 / 19 |
| swap of two elements | 0.64 | 0.63 | 4 / 8 / 8 | 0.89 | 0.83 | 6 / 11 / 10 |
| `for (a,b) in xs.zip(ys)` | 0.83 | 0.82 | 13 / 29 / 29 | 0.28 | 0.32 | 15 / 33 / 31 |
| a kept `zip` | 0.36 | 0.36 | 26 / 42 / 42 | 0.30 | 0.31 | 28 / 47 / 44 |
| `map` of a kept `zip` | 0.32 | 0.30 | 27 / 44 / 44 | 0.26 | 0.24 | 29 / 48 / 46 |
| `zip(..).map(..).sum()` | 0.34 | 0.34 | 15 / 30 / 30 | 0.31 | 0.31 | 17 / 34 / 32 |
| 40 lists of the same 50,000 elements, two fields | 0.95 | 0.96 | **32** / 20 / 20 | 0.97 | 0.97 | **36** / 25 / 24 |
| the same, four fields | 0.99 | 1.01 | **64** / 20 / 20 | **1.09** | **1.12** | **67** / 25 / 24 |
| the same, eight fields | **1.08** | **1.10** | **127** / 24 / 23 | **1.33** | **1.38** | **129** / 28 / 27 |

`filter`, group, split and the 20 million rows, which were 1.3 to 1.6 times boxed or larger than before in S2h, are under boxed now, also under boxed with the room.

**What misses, and stays.** *The same elements in many lists.* With boxed elements 40 lists of the same 50,000 structs hold one object for each struct and 40 pointers to it; with rows each list has its own copy. The memory is up to the number of words of the struct times boxed: 1.6, 3.1 and 5.4 for two, four and eight fields on the M1. Reading all of them misses the caches more often: 1.07 with eight fields on the M1, and on x86-64 1.09 to 1.39 with four and 1.33 to 1.95 with eight in runs under different load. That is the layout and nothing that growth or room can change; the results of a `filter` that are all kept while their source is are the everyday case. A default needs an answer to it: accept it, a limit on the width of a row, or a way to ask for objects.

*`remove` and `insert` on x86-64*: runs of one and the same work gave 0.77 to 1.51 times boxed with compilers that differ in helpers this program does not run; it is 0.92 on the M1. In the run of the table the boxed program with `SIQ_ROOM=1`, which gives room only to the list that is filled at the start, took 1.79 times the boxed one. Where the code comes to lie is the likely cause, and the two loops that move one word at a time in `list_insert` and `list_remove` the likely place; neither was measured alone, so it counts as a miss.

*Many short lists of wide rows.* 2,000 lists of 70 rows with eight fields, all held, take 1.2 times boxed on both systems (32 and 34 MB against 26 and 28): 4.5 KB of rows in blocks of 8 KiB. Boxed elements waste less, because only the list of pointers has a block with room.

**The limit of the heap.** The smallest `SIQ_HEAP_LIMIT` with which a program ends (MiB, x86-64, before the change from 4 to 16 KiB was taken back; boxed / boxed with room / rows without room / rows with room): split 18.6 / 17.9 / 19.0 / 18.0; `filter` of 300,000 rows 31.5 / 29.0 / 41.0 / 35.0; group 22.5 / 21.8 / 18.9 / 17.9; 1,000 held results 15.2 / 12.8 / 20.0 / 19.5; six tasks that each put 200,000 rows into two lists 20.4 / 20.5 / 22.1 / 16.0. The room does not raise it for rows; rows need more than boxed for `filter` and for the held results.

**Tests.** `taken.sq` (lists of rows in the fields of a struct, taken out and put back under other names, also over a wait), `room.sq` and `a_loop_whose_rounds_are_counted_gets_room_for_its_list` (which loops get which kind), `room_before_a_loop_lowers_the_most_memory_and_is_given_back` (limits, `--check-leaks`, a loop with 2^63 rounds that ends in a trap), `flatops.py` with functions that fill lists in ten ways up to 9,000 times and builds of both layouts with the room, `progcheck.sq` with the passes `room` and `whole_rows` alone, and mutants of the room and of the trim in `flat_mutants.py`. The drawn programs of `progcheck.sq` do not notice two wrong rules (room for a list that is not empty, a whole row with its fields in another order); the goldens do. `many_lists_that_are_held_take_the_next_block_only` keeps the growth.

### 9.93 and 7.9d2: calls of known closures are direct, and library functions get a copy for the closure (2026-12-11)

**What was slow.** `xs.filter(|x| ..)`, `map`, `fold`, `any`, `all`, `count` and the other combinators of `List` call their closure argument through `call_indirect` in a loop: an indirect call per element, the closure object built at the call site, and with `--flat-lists` an object per element for the callee (the finding of 9.20 S1c). `opt.sq` never turned a call of a closure value that is made in the same function into a call, and the loops of the library are not inlined into the caller (P.6d), so the closure stayed a value.

**Built (`opt.sq`, no new syntax in `selfhost`).**
1. **Fold of `call_indirect`** (`simplify`): a call of a value that is an `IClosure` is an `ICall` of the closure's function with the captures first, as its parameters are (7.9d2). The code generator's limits on closure values (5 integer arguments of the call, 6 integer or 8 float parameters of the target with the captures, no SIMD vector: `closure_regs`) are kept: a program that is refused with the optimizer off (`closure_six_args.sq`, `closure_seven_args_rejected.sq` in `tests/heap`) is refused with it on, which the `opt` suite checks.
2. **`specialize`** (run for each function after `inline_into`, callees first): a call of a function that is finished, not recursive, at most 160 instructions and calls that parameter (`calls_param`, also through a function it is given to, depth 3), with an argument that is an `IClosure` of a function of at most 40 instructions without a loop, gets a copy of the callee (named as the callee, one for each callee and set of closure functions, `Spec.keys`). In the copy the closure parameter is replaced by its captures (parameters, in place) and the closure is built in the first block, so the fold above makes the call direct and `inline_into` takes the closure's function into the loop; the copy is optimized and recorded before the caller goes on, and calls inside it are specialized too (depth 3). The closure at the call site has no use left and is removed. The budget is 2000 instructions plus a sixteenth of the program, except in the functions `!noalloc` code reaches (the proof must not depend on the rest of the program).
3. **`call_info`**: a closure's function is a successor of the function that makes it, so it is finished (optimized, sized) before it is inlined or given to a copy.
4. A second round of `inline_into` when the fold removed an indirect call (the direct call is inlined if the callee is small).

**Numbers** (Windows, interleaved, minima of 15, `bench/perf/hof.py`, 1,000,000 Ints or 500,000 structs, ms; before / after, boxed; with `--flat-lists`):

| program | boxed | `--flat-lists` |
|---|---:|---:|
| `filter_int` (closure without captures) | 71.9 / **50.3** | 68.0 / **46.7** |
| `map_cap` (3 captures) | 74.1 / **50.6** | 68.6 / **47.1** |
| `fold_any` (`fold`, `any`, `all`) | 142.2 / **63.0** | 139.8 / **61.5** |
| `chain_struct` (filter, map, fold over structs) | 92.1 / **75.7** | 107.9 / **87.6** |
| `sort_by` | unchanged | unchanged |
| `structs4` (the `filter` and `map` of 9.20 S1c, 4 fields) | 64.2 / **56.7** | 124.6 / **87.5** |

Cost: compiling `selfhost` with the compiler before and after (the same sources, minima of 7): 24.99 s -> 24.33 s (-2.7 percent, not a cost; the cause was not looked into), the compiler it writes 24,294,400 -> 24,259,584 bytes (-0.14 percent). stage 2 = stage 3. `!noalloc`: `o.map_or(0, |x| x + 1)` and `o.is_some_and(|x| x > 4)` are accepted by the exact check now (the closure is called directly and has no object; `tests/hof/noalloc.sq`); a closure that captures is still refused by the check of `bounds.sq` at the source (`E0511`, unchanged: that rule is on the text, not on the optimizer's output).

**What is still not at boxed speed.** `--flat-lists` `filter` and `map` of 4-field structs: 87.5 ms against 56.7 boxed. The closure is inlined into the loops now and the element object of the call is gone where the closure reads fields only; what is left was not taken apart (the result struct of `map` is built and moved into the list), the S1c go/no-go stays NO-GO for the default (2.0x -> 1.5x slower than boxed on this program).

**Not done, and why.** (1) `sort_by` and its key: the copy of `sort_by` is made but `int_order` (about 250 instructions, over the limit of 160) is not copied, so the key stays an indirect call there; the key is called once per element beside a radix sort of 4 passes and the sort measures the same before and after, so a bigger limit was not tried. (2) The constant and dead-parameter halves of item 9.93 (same constant at every call, parameters every caller gives a constant) are not built. (3) Recursive callees (a quick sort with a comparator) are not copied. (4) A closure that is not made at the call site (a parameter of the caller, a field, a list element) is not known: copies are not made for the caller's own closure parameter, only for the function it is given to once the caller itself has a copy.

**Tests.** `compiler/tests/hof` (`known.sq`: captures of every kind, named functions, a closure that changes what it captures, wrappers inlined twice, a closure given on through two layers, two closure parameters, escapes into a struct, a list and the result, recursion, nested combinators, `sort_by` on both paths, `sort_cmp`, floats, packed captures, a closure too big to copy, `Opt` helpers, a trap inside `map`; `owners.sq`: `mut` and `own` parameters, `Map.edit`, `Shared`, `par_map`, tasks, a trap in a sort key; `noalloc.sq`; `direct.sq` checks the shape of `main` in `siq sir --opt=all`): interpreter with and without the optimizer and with `--always-copy`, native with and without the optimizer, `--check-leaks`, with `--flat-lists` on 1, 2 and 8 threads, wasm. `tests/bounds.rs` case 12 now names a capturing closure.

### 9.15 and 9.16: an unboxed `Deque` ring, and one static empty list (2026-12-11)

**Measured first** (Windows x86-64, Ryzen 9 5900X, shared machine, the least of 15 interleaved runs, ms; `bench/perf/scaled/*.sq` with a Rust twin `-O`: `VecDeque`, `Vec<Vec<i64>>`). `deque_queue` (20,000,000 `push_back` and `pop_front` in waves of 1,000, summing what comes out): Rust 41, Siqod 416 (10x). `deque_bfs` (breadth-first search of a 2000 x 2000 grid, 4,000,000 cells, a `Deque[Int]` queue and a `List[Int]` of distances): Rust 40, Siqod 110 (2.8x). `grid_set` (`g[i][j] = g[i][j] + r + 1` on 1,000 x 1,000, 5 rounds, so 5,000,000 stores) and the same with 40 rounds (`gbig`, the build and the final sum are the same): Rust 15 and 33, Siqod 74 and 531 (5x and 16x).

**Why** (read from `siq sir`). (1) `Deque[T]` kept `List[Opt[T]]`: every `push_back` built an `Opt` object (`variant Opt.0(v)`: an allocation of 24 bytes, freed when the slot was overwritten), every `pop_front` built another for its result and a tuple for the `(Opt, Deque)` pair of a `mut self` call that is not inlined, and the `none` that a pop wrote was a static object but cost a `set` and a drop. (2) `g[i][j] = v` is the deep place of 7.19: the row is loaded, a placeholder `[]` goes into its slot (a 24-byte allocation: `builtin list()` with no operands), the row is changed, and the row is put back by a second `set`; and `List.set` of an element that is itself a heap object was never done in line: every one of the three sets of the statement was a call of the runtime helper with the drop function of the element (`call_rt_gen(h.set...)`), so the allocation was not the main cost: with the sentinel alone, `gbig` went from 523 to 499 ms (7%).

**Built.**
1. **One static empty list** (`runtime.sq`: `Strings.nil`, `nil_label`, written by `emit_strings` as `[rc = -1 | len = 0 | cap = 0]`; `codegen.sq`: `builtin list()` with no operands is `lea rax, [that]` and allocates nothing). A count of -1 is immortal (`IMMORTAL_MIN`): `dup` and `drop` skip it (also for an object shared between threads, nothing is written), and every change of a list is made on a copy when its count is not 1, so the first `push`, `insert` or `set` of a list that still is `[]` makes the list that is changed (the helpers `unique`, `list_push` and the others take the copy path that a shared list takes; `release_copied` keeps -1). A `[]` of a program or of the library, the placeholders of deep places and the default value of a `List` allocate nothing and are never freed (a list that is made empty by `List.with_capacity(0)`, `pop` or `clear` is still its own object). The interpreter and wasm are unchanged (wasm still allocates for `[]`: the same values, one allocation more).
2. **`List.set` of a heap element in line** (`codegen.sq`, the `else` branch of `"List.set"`): for a unique list, an index in range, and an old element that has other owners (count above 1) or is immortal (the placeholder), the old element loses a reference, the new one gains one and the store is made in line (`dup_inline` for the new element); the last owner of the old element, a shared list, an index out of range and an element shared between threads go to the helper, before anything was changed (`CoCallKeep`). The `Cold` kind `CoDrop` keeps `IDrop` of an immortal object from calling the drop function: `cmp [r], 1` was true for -1, so dropping the empty list after a `set` called the drop function of the type each time.
3. **`Deque[T]` on a list of `T`** (`compiler/std/deque.sq`): `buf: List[T]` of the ring length plus one: a spare value after the ring (the first value that was pushed into the buffer, or the one that was pushed when it grew) is what a slot that holds no value holds, so a slot is never an `Opt` and a push is a store; a pop writes the spare into the slot it empties, so the popped value is the only owner of its object (a change of it is in place) and the ring keeps nothing alive but the spare; `cap` (the ring's length, 0 while there is no buffer) and `want` (what the buffer will have: `with_capacity`, or what `clear` gave back) make the buffer come with the first value (a deque from `new()` owns nothing). `capacity()`, the growth (0, then 4, then doubling), `==`, `Hash`, `Show` and every result are as before (`tests/deque`, with one more case: values that are lists, popped and changed). Not kept in the buffer: `clear` now gives the buffer back (the capacity stays) instead of writing `none` into every slot.

**After** (same machine and method, the least of 15 interleaved runs). `deque_queue` 416 to 198 ms (Rust 41: 5.0x). `deque_bfs` 110 to 57 ms (Rust 40: 1.4x). `deque_str` (`Deque[Str]`, 3,000,000 strings through waves of 1,000, `bench/perf/scaled/deque_str.sq`; the Rust twin builds each text with `format!` and measures 315 ms, which says nothing about the queue) 134 to 112 ms. `grid_set` 74 to 34 ms (Rust 15: 2.2x), `gbig` 531 to 193 ms (Rust 33: 5.8x). `bench/perf/deque.sq` (one run each, loaded machine): queue of waves 6 to 2 ms, N pushes then N pops 10 to 3, a stack of 5N 58 to 26 (a `List` 14 to 15: the ring still pays the mask and the spare), a window of 100 over 25N 107 to 54, both ends 30 to 9. The scaled benchmarks that do not use either (`alloc`, `push`, `mapbuild`, `mapget`, `find`, `scan`, `sort`, `set`, `counts`, `index`) are within 1% of the old compiler (the least of 7 runs).

**Tests.** `compiler/tests/lib/empty_list.sq` (with `empty_list.out`; it is one of the programs every backend suite runs, so it also runs in `opt`, `wasm`, `diff`, on linux-arm64 and linux-riscv64 under qemu and is recorded in `expect/cli/run_repo.txt`): `==`, `Show`, `sorted`, `reversed`, slices, `+`, `map`, `sum`, `first`, `max` of an empty list, empty lists as `Map` keys and `Set` members, the first change of a value that holds the empty list never reaching the others (`push`, `insert`, a copy), lists of empty lists and deep places (`g[1].push`, `g[2] = ..`, `g[0] = g[2]`), structs with empty lists, a grid updated in place, and eight tasks that push to copies of the same empty list; `native.rs` `the_empty_list_is_one_static_object` runs it with `--check-leaks` and on 2, 4 and 8 threads, `siq run --always-copy` and `--flat-lists` give the same lines.

**Tried and not kept.** (a) **Leave out the spare write of a pop** (the slot keeps the popped value): `deque_queue` 190 against 204 ms (7%), but a popped value would share its object with the slot (a change of it copies) and stay alive until the slot is overwritten, one value per slot instead of one value; not worth it. (b) **`@inline` on the `Deque` methods**: no change with the inliner as it is (205.8 and 205.8 ms): a function over the limits is still not taken into a caller that is small (`inline_into` stops at one and a half times the caller's size and 40 more, and `deque_queue`'s `main` is tiny: `push_back` is taken in, `pop_front` stays a call that returns a tuple and an `Opt`). (c) **Letting `@inline` callees past that limit** (`cur+s+2>cap and not callee.inline` in `opt.sq`): `deque_queue` 206 to 109 ms and `deque_bfs` 110 to 58 ms, but `parse_float_natively` (1,500 calls of the `@inline` `Str.parse_float` in one `main`) then ran the compiler out of memory; a limit by the callee's size would be a change of the inliner for everyone, left to a task of its own. (d) **A two-stack deque** (a reversed front list and a back list: every value is a plain `List` element, `pop` moves the value out): not built; the ring keeps `d[i]` O(1) with one mask and the spare costs one store.

**Stays open.** The grid store is 5.8x behind Rust: the statement is still an `index` (a count up), a placeholder `set`, the change and a put-back `set`, each with its counts, where Rust does one store; an update of `g[i][j]` that checks `g` and `g[i]` for count 1 and stores through them would be a few instructions (the deep places of 7.19 in `lower.sq`). A `Deque` method that is not inlined returns its `((), Deque)` or `(Opt, Deque)` pair as a heap tuple (P.6c); `List.with_capacity(0)` still allocates. wasm allocates for `[]`.

### 9.183 and 9.184: the `beat-rust` suite, and what the runtime checks cost (2026-12-11)

`bench/beat-rust/` is the suite of 9.183: eight classes, 29 variants, each a Siqod program written as a user would write it (`NAME.sq`) and two Rust twins that use `std` only (`NAME.rs`, idiomatic; `NAME_tuned.rs`, hand-tuned: arenas, structure of arrays, a word-at-a-time hasher, an enum in place of a vtable, fixed-cut threads). The harness `run.py` builds Siqod with `siq build` and Rust with `rustc -O` (edition 2021, nothing else), runs every form of a variant interleaved (A B C ... A B C), 15 rounds after one untimed round, and reports the minimum (and the median and spread in `--md` output), the peak working set, the ratio of the minima, the checksum of every form (they must be equal: any difference fails the run) and an A/A column, a copy of the Siqod executable run in the same rounds (its minimum should be within 2 percent of the original). Three forms are extras: `pipe_collect.rs` (a `collect` after every stage, the shape of Siqod's list methods), `reduce_partials.rs` (one partial sum per thread: its bits change with the thread count, so it is timed and not compared) and `--flat-lists` for class 6. `python bench/beat-rust/run.py --smoke` runs one round of a hundredth of the size of every variant (`compiler/tests/beat_rust.rs` does it with the compiler under test, about half a minute; without `rustc` the harness runs Siqod only and says so). `gen_lookup.py` writes the three programs of class 1 (the key lists and the perfect-hash tables are generated; the compiler's keyword set of 9.189 is not one of the sets yet: header names and tickers only). The POSIX branch of the harness (`wait4` for the peak memory, which reads `ru_maxrss` of a child that inherits the harness's own 14 MiB: under 14 it is a floor) ran in the Linux smoke below.

**Machine and method.** Windows 11, x86-64, AMD Ryzen 9 5900X (24 hardware threads), 48 GB, `rustc 1.100.1 -O`, the compiler built by `bootstrap/bootstrap.ps1` from this tree (stage 2 = stage 3). The machine was shared with other jobs the whole time: a first pass of the harness, with the compiler that was installed at the time, had spreads of 20 to 90 percent in classes 1 to 5 and A/A differences up to 18 percent, and was thrown away; the table below is the second pass, where the A/A column is within 2 percent for 26 of 29 variants (the 3 marked `*` are noise of the same size as a difference one would want to read). Minima of 15. The timing table is Windows only. Linux under WSL (Ubuntu, the compiler built from this tree by the pinned Linux seed, stage 1) ran the smoke round of all 29 variants with equal checksums in every form; no timing table was made there (the numbers of a WSL guest that other jobs share are not minima of anything).

Columns: minimum wall time in milliseconds of the whole process (the program builds its data, so the time includes it), Rust idiomatic and tuned, ratios of minima (above 1.0 means Siqod is slower), `Siqod / better` is the one that counts (9.183: a ratio is a pass only against the BETTER twin), peak working set in MiB (Siqod / the smaller of the Rust two), the A/A difference.

**Class 1: static lookup (header names, tickers)**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| hdr_match | 53.4 | 48.1 | 46.7 | 1.11 | 1.14 | 1.14 | 3 / 4 | +1.4% |
| hdr_map | 293.4 | 103.3 | 39.4 | 2.84 | 7.45 | 7.44 | 3 / 4 | -0.2% |
| hdr_phash | 115.8 | 28.8 | 28.4 | 4.02 | 4.08 | 4.08 | 3 / 4 | +0.1% |
| tick_match | 72.9 | 35.3 | 35.4 | 2.07 | 2.06 | 2.07 | 3 / 4 | +2.0% |
| tick_map | 407.0 | 89.6 | 36.6 | 4.54 | 11.12 | 11.13 | 4 / 4 | -0.1% |
| tick_phash | 94.2 | 27.5 | 26.6 | 3.43 | 3.54 | 3.54 | 4 / 4 | +0.6% |

**Class 2: short texts (43-byte lines, short keys)**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| lines | 174.2 | 237.2 | 35.8 | 0.73 | 4.87 | 4.86 | 4 / 4 | +0.4% |
| keys | 118.8 | 260.6 | 32.5 | 0.46 | 3.66 | 3.66 | 13 / 7 | +0.0% |

**Class 3: dyn and closure dispatch**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| dyn3 | 118.5 | 328.9 | 76.3 | 0.36 | 1.55 | 1.55 | 3 / 4 | +0.9% |
| dyn12 | 135.8 | 334.7 | 73.8 | 0.41 | 1.84 | 1.84 | 3 / 4 | +0.5% |
| clos3 | 302.1 | 324.5 | 75.9 | 0.93 | 3.98 | 3.98 | 3 / 4 | +0.1% |

**Class 4: persistent tree and AST rewrite**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| bst | 305.9 | 706.4 | 102.2 | 0.43 | 2.99 | 2.99 | 157 / 62 | +5.5%* |
| ast | 231.1 | 205.5 | 85.4 | 1.12 | 2.71 | 2.71 | 83 / 44 | -1.2% |

**Class 5: multi-pass pipelines (1M elements)**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| chain | 143.1 | 22.7 | 25.0 | 6.30 | 5.72 | 6.29 | 27 / 11 | +0.9% |
| maps | 204.6 | 22.8 | 21.9 | 8.97 | 9.34 | 9.35 | 26 / 11 | +0.6% |
| flat | 691.9 | 126.6 | 123.8 | 5.47 | 5.59 | 5.59 | 42 / 11 | +1.1% |

**Class 6: cache-bound records**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| rows | 191.5 | 106.8 | 53.1 | 1.79 | 3.61 | 3.60 | 87 / 18 | +0.1% |
| particles | 219.5 | 84.6 | 67.2 | 2.59 | 3.27 | 3.27 | 72 / 34 | -0.5% |

**Class 7: deterministic parallel float reduction (10^7)**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| 1thr | 868.7 | 176.8 | 168.2 | 4.91 | 5.16 | 5.16 | 80 / 80 | -0.4% |
| 2thr | 662.9 | 108.5 | 105.4 | 6.11 | 6.29 | 6.29 | 81 / 80 | +0.3% |
| 4thr | 424.1 | 86.3 | 79.5 | 4.91 | 5.33 | 5.33 | 81 / 80 | +7.2%* |
| 8thr | 503.7 | 107.4 | 105.0 | 4.69 | 4.80 | 4.80 | 82 / 80 | +3.1%* |
| 24thr | 386.5 | 94.3 | 89.9 | 4.10 | 4.30 | 4.30 | 84 / 81 | +0.3% |

**Class 8: control: dense float loops, fib, SHA-256 (Siqod should lose)**

| variant | Siqod ms | Rust ms | Rust tuned ms | Siqod / Rust | Siqod / tuned | Siqod / better | MiB Siqod / Rust | A/A |
|---|---|---|---|---|---|---|---|---|
| matmul_f64 | 102.3 | 29.3 | 28.4 | 3.49 | 3.60 | 3.60 | 9 / 10 | -0.3% |
| saxpy | 238.2 | 64.2 | 43.6 | 3.71 | 5.46 | 5.47 | 5 / 6 | -0.6% |
| dot_f64 | 82.7 | 75.6 | 75.3 | 1.09 | 1.10 | 1.10 | 19 / 19 | -0.7% |
| dot_i64 | 105.9 | 67.4 | 60.7 | 1.57 | 1.74 | 1.74 | 19 / 19 | +0.5% |
| fib | 371.0 | 209.3 | 209.3 | 1.77 | 1.77 | 1.77 | 3 / 4 | +0.5% |
| sha256 | 64.2 | 58.4 | 53.0 | 1.10 | 1.21 | 1.21 | 4 / 5 | +0.8% |

**Reading the table, without a claim that is not in it.** Against the better Rust twin Siqod is slower in all 29 variants: 1.1 to 1.2 times in `dot_f64` (a float sum cannot be reordered, so Rust does not vectorise it either: 1.10), `hdr_match` (1.14) and the portable `sha256` (1.21); 1.5 to 2.1 in the `dyn` loops (3 and 12 types: 1.55 and 1.84), `dot_i64`, `fib` and `tick_match`; 2.7 to 6.3 in the trees, the text work, the closure list, the perfect hash, the cache-bound records, the reductions, `matmul_f64`, `saxpy`, `flat` and `chain`; 7.4 to 11.1 in `hdr_map`, `maps` and `tick_map` (Siqod's ordered `Map` against a `HashMap` with a cheap hasher; against the default SipHash `HashMap` it is 2.8 and 4.5). Nothing of this is a win and none is claimed. Against the IDIOMATIC twin Siqod is faster in `dyn3` (0.36), `dyn12` (0.41), the persistent tree (`bst`, 0.43, against `Rc` and `make_mut`; 157 MiB against 62), `keys` (0.46), `lines` (0.73) and the closure list (0.93), and 1.17 and 1.22 times SLOWER than Rust with a `collect` after every stage in `chain` (143 ms against 122) and `maps` (205 against 167; the A/A of both is under 1 percent, so this is a difference), 0.55 in `flat` (692 against 1262; the `flat_map` allocates a list per element in both). That is the useful reading for 9.186 and 9.187: in this dependent chain a `Box<dyn Trait>` step costs Rust 8.2 ns, Siqod's switch 3.0 and an enum written by hand 1.9 (caution: 8.2 ns is high for a predicted indirect call, the item expected 1.5 to 3 ns, and Siqod's own closure call lands at 7.6 ns, so the 0.36 against `Box<dyn>` may be this machine's cost of rotating indirect targets through `i % m` and not a general result); the persistent tree is 2.3 times faster than `Rc::make_mut` and 3.0 times slower than an arena with an ownership watermark. The control class is where it was expected: `matmul_f64` 3.6 (`rustc` vectorises the inner loop, Siqod does not and keeps its test of the bounds out of it already by P.13c), `saxpy` 5.5 (see 9.184 below), `fib` 1.77 (LLVM's loop, as P.12c says), `sha256` 1.21, `dot_i64` 1.74 (integer sum vectorised in Rust), `dot_f64` 1.10.

**Class 6, `--flat-lists`** (second column of the item): `rows` 128.9 ms against 191.5 boxed (Rust tuned 53.1), `particles` 131.0 against 219.5 (Rust tuned 67.2): the flat layout takes both from 3.6 and 3.3 times to 2.4 and 1.9 times of the better Rust twin.

**Class 7, determinism.** Siqod `par_reduce` and the two fixed-cut Rust twins give the same bits with 1, 2, 4, 8 and 24 threads (`4722117940090876456`); the per-thread-partials twin gives five different results (`...532`, `...546`, `...492`, `...448`, `...455`) and the same time as the tuned twin (174.0, 105.3, 76.8, 115.3 and 88.7 ms): reproducibility costs Rust nothing measurable, and the 4 to 6 times of Siqod are not the cut (the cause was not profiled here; the candidates are the slice `xs[lo..hi]`, which copies, and the closure call per element). Scaling 1 to 24 threads: Siqod 869 to 387 ms (2.2 times), Rust tuned 168 to 90 (1.9 times: 80 MB read 20 times, a loop that the memory bandwidth bounds).

**Memory.** Peak working set is within 1.0 to 1.3 times of the smaller Rust twin in the lookups, the dispatch, the reductions and the control class; 1.9 times in `keys` (13 against 7 MiB), 2.5 in `bst` (157 against 62 MiB), 1.9 in `ast` (83 against 44), 4.8 in `rows` (87 against 18: the boxed rows), 2.1 in `particles`, 2.4 in `chain` and `maps` (a list per stage, 27 MiB against 11) and 3.8 in `flat` (42 against 11). (`--flat-lists` was not measured for memory: the harness reports it only for the default build.)

**What this changes in the plan.** Nothing is closed or opened by one table, but the numbers the later items asked for are now there: 9.185 (fusion): at 1M elements `chain` is 5.7 times of the hand loop and 6.3 of the iterator chain (`maps` 9.4 and 9.3), far over the 1.3 of its acceptance, so unless the other sizes (10^3, 10^5, 10^7) and the interpreter say otherwise the rewrites of 9.95 are to be built; the `collect` form is 122 ms (`chain`), 167 (`maps`) and 1262 (`flat`), so Siqod is at 1.2 and 1.2 of it and 0.55; 9.186 (`dyn`): at 1.55 and 1.84 of the better twin and 0.36 and 0.41 of `Box<dyn>`, step 2 (inline small arms) has a target of 1.0 against the enum and not against the vtable; 9.187: `bst` is 0.43 of the `Rc` twin (passes its first bound) and 2.99 of the arena (a `Box` clone twin was not written: the arena is the stricter one); 9.188 to 9.190: the lookup class is the number to start from (`match` 1.1 to 2.1 of Rust, the hand perfect hash 3.5 to 4.1: the hand hash is 2.5 times (20 keys) and 4.3 times (100 keys) faster than Siqod's own `Map` but slower than Siqod's own `match` in both sets (116 against 53 ms, 94 against 73), so the 9.189 rule, which asks for 1.5 times faster than the better of `Map` and `match` AND at most 1.0 of Rust `match`, is not met by the hand-written form: `match` is the faster) and the short-text class (`lines` 4.9 and `keys` 3.7 of the tuned twin, 0.73 and 0.46 of the idiomatic one).

**9.184, the cost of the checks as a number.** `SIQ_BENCH_UNCHECKED=bounds|overflow|both` in the environment of `siq build` (never in `siq help`; selfhost `build.sq`, `codegen.sq` `left_out`, `tyctx.Cx.unchecked`; a few lines in four files) leaves the list-bounds tests (`trap_vals_if` with the template `index %1 out of bounds for length %2`), the integer overflow tests (every `trap_if` with the text `integer overflow`) or both out of the code generator. Everything else is as before and the default build is the same code (the test is one comparison of the field with 0 per trap emitted). `siq build` prints `warning: SIQ_BENCH_UNCHECKED=...: this build leaves out its ... tests and is for measuring the cost of the tests only, never to run` on standard error; the build is refused with `--check-leaks` and `--verify-regs`, for the targets other than the x86-64 ones and for a value other than the three; `siq test` refuses to start with the variable set (`compiler/tests/beat_rust.rs` checks all of it, and that `siq help` does not name it). What it does not cover: the fixed arrays' check (`Array.oob`, the compare is in the lowered code), the tests inside the runtime's helpers (`rt.*`, the `sum` of a list, `Str` slicing) and WebAssembly and AArch64, and the banner is printed by `siq build` and not by the executable (a program that is started later says nothing). Minima of 15, interleaved, the four builds of each program (checked, no bounds, no overflow, neither) in the same rounds; two passes (the second over classes 1, 2, 6 and 8); `checked / no-checks` is the check tax of the table (above 1.0: the checks cost that much):

| variant | checked ms | no bounds | no overflow | neither | tax, pass 1 | tax, pass 2 |
|---|---|---|---|---|---|---|
| hdr_match | 51.3 | 51.6 | 51.6 | 52.7 | 0.97 | 0.97 |
| hdr_map | 292.1 | 295.2 | 318.1 | 307.3 | 0.95 | 0.94 |
| hdr_phash | 117.0 | 119.9 | 118.1 | 119.1 | 0.98 | 1.01 |
| tick_match | 73.7 | 70.5 | 72.8 | 71.0 | 1.04 | 1.06 |
| tick_map | 525.7 | 439.8 | 490.4 | 466.0 | 1.13 | 0.97 |
| tick_phash | 133.5 | 152.5 | 151.5 | 135.3 | 0.99 | 0.99 |
| lines | 290.3 | 279.4 | 321.1 | 334.1 | 0.87 | 1.02 |
| keys | 147.6 | 129.2 | 127.6 | 151.0 | 0.98 | 1.12 |
| dyn3 | 126.6 | 149.5 | 130.7 | 121.8 | 1.04 | - |
| dyn12 | 140.0 | 143.9 | 139.7 | 136.7 | 1.02 | - |
| clos3 | 309.7 | 323.7 | 321.4 | 317.4 | 0.98 | - |
| bst | 312.4 | 323.5 | 311.4 | 319.6 | 0.98 | - |
| ast | 212.8 | 208.5 | 215.2 | 209.5 | 1.02 | - |
| chain | 134.7 | 137.5 | 138.7 | 136.6 | 0.99 | - |
| maps | 194.1 | 191.1 | 187.4 | 186.8 | 1.04 | - |
| flat | 695.7 | 675.0 | 661.6 | 680.3 | 1.02 | - |
| rows | 195.4 | 193.8 | 230.1 | 194.7 | 1.00 | 0.86 |
| particles | 221.7 | 222.8 | 224.5 | 225.6 | 0.98 | 1.03 |
| 1thr | 860.6 | 885.4 | 852.0 | 848.3 | 1.01 | - |
| 2thr | 656.8 | 662.0 | 613.8 | 657.7 | 1.00 | - |
| 4thr | 452.9 | 439.9 | 470.9 | 424.8 | 1.07 | - |
| 8thr | 414.8 | 405.9 | 415.5 | 393.0 | 1.06 | - |
| 24thr | 385.0 | 381.9 | 379.8 | 381.5 | 1.01 | - |
| matmul_f64 | 101.6 | 102.5 | 101.8 | 101.9 | 1.00 | 1.00 |
| saxpy | 236.6 | 194.4 | 235.7 | 194.7 | 1.21 | 1.20 |
| dot_f64 | 82.1 | 82.0 | 82.0 | 81.9 | 1.00 | 1.01 |
| dot_i64 | 105.2 | 102.7 | 102.2 | 103.3 | 1.02 | 1.04 |
| fib | 374.5 | 374.2 | 373.6 | 374.8 | 1.00 | 1.00 |
| sha256 | 65.0 | 65.0 | 64.6 | 64.5 | 1.01 | 1.00 |

**Reading the tax.** The whole suite is within the noise of the machine (A/A of 2 to 7 percent, single cells of 10 to 13 percent that the other pass does not repeat: `tick_map`, `lines`, `keys`, `rows`) except one cell that both passes agree on: `saxpy` runs 197 ms without the bounds tests and 237 ms with them (1.20, 1.21), all of it from the bounds (`no overflow` 239, `no bounds` 197): the two loops of 100,000 `y[i] = a * x[i] + y[i]` keep a test and a branch per element that the loop of `matmul_f64` lost to P.13c. The overflow tests cost nothing that can be read anywhere (every `no overflow` cell is within the noise of the checked one, the largest 1.06 in `tick_match` and 0.95 to 1.06 in the lookups), which agrees with P.12 (a never-taken `jo` is free on a counter machine). Applying the rule of 9.184 as written: no, it is not under 5 percent on every class (`saxpy` 1.20, and the noisy 1.06 to 1.13 cells cannot be told from 1.0 here) and it is over 10 percent on 1 workload of 29, not on three, so neither the closing nor the 'first' branch applies to the suite. What follows, for the suite alone: P.7b and 9.91 (range work for the overflow tests) are not worth their size, since the overflow tests cost nothing measurable in any of the 29; 9.107 (widening with thresholds) has one workload to win, `saxpy`, and what it would recover is the 40 ms of the bounds tests: of the 5.5 times of the better Rust twin 1.2 is the tests and 4.5 is SIMD (without any test the loop is 197 ms against Rust's 44, fused and vectorised), so 9.107 is cheap value for one loop shape and no step to the Rust column (SIMD and the fused loop are the rest); and the decision for the remaining workloads (`bench/perf`, `bench/perf/scaled`, `bench/perf/float`, hardware counters of 9.65 for the number of tests executed) is open: they were not run through the switch in this pass, only the suite. Items 9.107, 9.91 and P.7b are left as they are until that table exists.

**Not done in this pass.** The Linux timing table (the smoke ran); the A/A under 2 percent on a quiet machine for the four marked rows; `bench/perf`, `scaled` and `float` through the check switch; the counts of tests executed; a `Box`-and-clone twin of the persistent tree; the interpreter column of 9.185 (native only here); the Mac run.

### Independent reproduction, expert twins and 14 further programs (2026-12-11)

An independent audit ran the `beat-rust` suite and 14 further programs against a snapshot of the compiler and sent its reports (numbers and sources). Every figure below was measured again with the compiler built from main (stage 2 equal to stage 3), `rustc -O`, interleaved rounds, minima of 15, an A/A copy in the same rounds, on a Windows machine that other processes kept at 25 to 68 percent load (rows with `|A/A|` over 2 percent are marked noisy and the noisy ones were repeated). All checksums are equal in every form.

**The suite against 9.183.** The ratios of 9.183 hold within the noise of that machine on the rows named below. The audit's snapshot gave class 5 `chain` 10.52, `maps` 16.49 and class 7 `1thr` 6.44; the compiler of main gives `chain` 6.64, `maps` 9.28, `flat` 6.54 and `1thr` 5.25 (5.19 in a second run), where 9.183 has 6.29, 9.35, 5.59 and 5.16: the difference was the snapshot machine (the rows that allocate 8 MiB lists again and again slowed with the Rust `collect` twin too), not the compiler. Class 1 is better than in 9.183 (`hdr_match` 0.82 against 1.14, `tick_match` 1.34 against 2.07, the dispatch of 9.61 and 9.67); the other rows: `lines` 4.90 (4.86), `keys` 3.63 (3.66), `dyn3` 1.69 (1.55), `dyn12` 1.77 (1.84), `clos3` 4.13 (3.98), `bst` 2.73 (2.99), `ast` 2.67 (2.71), `matmul_f64` 3.47 (3.60), `saxpy` 4.35 (5.47), `dot_f64` 1.10, `dot_i64` 1.76, `fib` 1.79, `sha256` 1.20. Rows with a noisy A/A in this run (`rows` 4.88 against 3.60, `particles` 3.78 against 3.27, `2thr` 7.74 against 6.29, `8thr` 6.27 against 4.80) are not a finding either way.

**Expert twins (`STEM_x.rs`, `STEM_x.sq` in `bench/beat-rust/`).** The audit rewrote one program per class further, std only, with equal checksums: the Rust twins use one contiguous query arena and a fused table (class 1), a pre-sized map with a stack line buffer (2), a wrap-around index in place of `i % m` (3), an iterative insert with a stack path and 16-byte nodes (4), four-way unrolled fused loops (5), cache tiles over 2048 particles (6); the Siqod programs use packed keys (2), parallel `List[Int]` arenas (4), fused `for` loops (5), `Buf[U8]` columns with a counting sort (6) and a hand-cut `task.scope` in place of `par_reduce` (7). `run.py` builds them as the forms `rust-x` and `siq-x` and prints, besides the ratio of 9.183 (unchanged: it still divides by the better of `rust` and `tuned`), the ratio against the best Rust form including `rust-x`. Siqod as written / that best Rust: `hdr_phash` 3.69, `tick_phash` 5.00, `lines` 6.46, `keys` 3.87, `dyn3` 2.03, `dyn12` 2.16, `bst` 3.31, `ast` 3.07, `chain` 10.22, `maps` 9.45, `flat` 6.54, `particles` 5.01, `1thr` 5.25 (class 7 and class 8 gain nothing from the expert Rust twin). The Siqod twins: `lines` 92 ms against 183 (3.26 of the best Rust), `keys` 80 against 122, `bst` 272 against 359, `chain` 36 against 153 (2.42), `maps` 33 against 215 (1.43), `flat` 178 against 866 (1.35), `rows` 162 against 291 (2.71), `1thr` 218 against 966 (1.18), `24thr` 100 against 424 (1.21). So the fair baseline stays the hand-tuned twin of 9.183 (what an author writes in a day), the expert twin is the ceiling (the gap would be 1.0 to 1.7 times larger in classes 1 to 6), and about half of the large class 5 and class 7 gaps is the library form (`map`, `filter`, `par_reduce` as lists and closures), not the code generator: items 9.321 and 9.322.

**Fourteen further programs (`bench/perf/gaps/`, each with a Rust twin and `run.py`).** Siqod / Rust (minima of 15, main; the audit's snapshot in brackets): `g13_revcomp` 6.74 [6.60] (a 256-entry `Array[U8, 256]` table: every lookup is a call of `aget` with a 256-way `switch`, 9.318), `g14_deque_window` 2.45 [3.53] (the unboxed `Deque` of 9.15 and 9.16 took 25 percent off, the methods are still calls that return a pair, 9.320), `g11_base64` 2.27 [2.31] (fill 37 ms, encode 35, decode 70 of 141, Rust whole: 61, 9.323), `g08_nbody` 2.08 [2.11] (9.324), `g06_sieve` 1.77 [1.74] (`Int.to` of a constant not folded in the marking loop, 9.319), `g10_fannkuch` 1.62 [1.62], `g04_sort_strings` 1.66 [1.75] (9.326), `g09_spectral_norm` 1.12 [1.14], `g02_json_codec` 1.11 [1.20], `g01_str_format` 1.05 [1.14], `g07_mandelbrot` 1.01, `g03_map_str_keys` 1.00, `g05_binary_trees` 0.20 [0.19]: Siqod is five times faster than `Box<Node>` (44 ms against 220). `g12_file_io` (64 MiB written and read) is the disk and not the compiler: 1.11 on a slow scratch disk (6.7 s against 6.0 s), the snapshot run had 1.95 on a fast one. The checks are not the cause of any of these: built with `SIQ_BENCH_UNCHECKED=bounds` and `both` (9.184) `g04`, `g06`, `g08`, `g10`, `g11` and `g13` stay within 10 percent of the checked build.


### 9.351 and 9.352: `Array[T, N]` at a variable index is one compare and one indexed access; integer conversions of constants fold (2026-12-11)

**Reproduction** (`siq sir`, the compiler before). `lut[b]` on an `Array[U8, 256]` was `call aget[Array[U8, 256]](v26, v58)`: a function per array type with two checks and a 256-way `switch`; an `Array[U8, 4]` read inline became a four-way switch; the store `aset` the same (it did not build at N = 4096: out of memory). `1.to[U8]()` stayed `builtin Int.to` in the loop of the sieve.

**What changed.** `lower.sq` emits `Array.at(a, i)` (and `Array.set(a, i, x)` for a scalar element); `codegen.sq` compiles them as `cmp i, N; jae trap; [obj + 8 + 8 i]` (the store tests `rc == 1` and stores in place, else copies the N words, the original loses a reference as in `set_field`), for x86-64, AArch64 and RISC-V through the one emitter; `wasm.sq` and `wasm.wat` (`arr_unique`), `interp.sq` too. The trap text is the one of a list index and is never left out by `SIQ_BENCH_UNCHECKED`, as before (the array's check was `Array.oob`); the `in aget[...]` line of the trace is gone. `opt.sq`: `conv_const` (an integer conversion of a constant both types hold is the constant, all the way to the 64-bit bounds; a constant that does not fit is left to trap), a constant index folds to `tuple_get` or `set_field`, and `array_expand` (before `sroa`) turns `Array.at` of an array that `sroa` can split (a constructor or a loop parameter built so on every edge, N up to 8) back into the switch, unless the array was built outside the loop that reads it.

**Numbers** (Windows x86-64, shared machine, minima of 15 interleaved runs, `bench.py` of the audit's twins in `gaps/`):

| program | before | after | Rust |
|---|---|---|---|
| revcomp (`g13`, 32 MiB, 256-entry table) | 577.4 ms | 155.2 ms | 82.7 ms |
| sieve (`g06`) | 38.2 ms | 40.2 ms | 23.5 ms |
| base64 (`g11`) | 141.2 ms | 143.4 ms | 60.0 ms |
| file I/O (`g12`) | 1,846.8 ms | 2,341.9 ms | 1,641.9 ms |
| four-value table in a hot loop (200 million) | 0.32 s | 0.25 s | |

revcomp goes from 6.98 times Rust to 1.88. The conversion fold did not move the sieve, base64 or file I/O: the conversion was an inline range test, not a call, and the time of those loops is in `Buf.set` (the owner test and the bounds test) and the checks; file I/O is bound by the disk and its spread is larger than the difference. Control rows: the executables of 14 `beat-rust` programs (fib, dot, saxpy, sha256, matmul, lookup, text, tree, particles, reduce, dispatch, idot, rows, pipe) are byte for byte the same with both compilers (only `rows_x` uses an array), so no row can have changed; a full timing run of the suite on the shared machine moved by up to 2 times in both directions on those same bytes, which is what the host's noise is.

**Rejected or not done.** (1) *`Array.at` always, with no `array_expand`*: a local table of four values built per call went from 0.32 s to 1.30 s (an object allocated for each call where the switch had kept the values in registers); `array_expand` fixes it. (2) *`array_expand` for every array, also one built outside the loop*: revcomp's table of four bases in the generating loop went from 0.14 to 0.28 s (a four-way switch on a random index mispredicts; a load does not); hence the rule that a table built outside the loop that reads it stays an object. (3) *Two SIR checks (`ge`, `lt`) plus an unchecked load*, as the old function had: two branches for what one unsigned compare does. (4) *The check as `trap_vals_if`*: it is left out by the bench switch for list indexes; the array's was never, so the label and `jcc` are used. (5) *`Array.set` for a heap element*: the old element would be released and the new referenced inside the builtin; it stays the call of `aset`. (6) *Hoisting a conversion out of a loop*: a narrowing that can trap must not move above the loop test, so only the constant case is folded; a conversion that cannot trap (`U8.to[Int]`) is one instruction. (7) *Unchecked `Array.at` for `for x in a`*: not measured, 9.353.

**Equivalence.** Goldens `compiler/tests/array_index.rs` (interpreter of the compiler before against the interpreter, native, `--no-opt` and `-g` of this one, 15 failing indexes per program and 17 failing conversions); `compiler/tests/fuzz/arrayops.py` 1,040 seeds. One finding that is not from this change: on Windows a native `--no-opt` build of a very large `main` crashes with an access violation, with the compiler before as well (9.354).

### 9.330 to 9.334: the speed of the self-hosted compiler (self-compile of `selfhost/`, 113,797 lines)

**What was measured.** `siq build --time-passes` (hidden, 9.330) prints the table of the stages of a build on standard error and `bench/compile/ab.py` runs
`siq build` in one frozen tree (`git archive` of the commit before) with each compiler in turn, interleaved, and reports the minimum, the median and the
table of the run with the least wall time. All the compilers produce the same bytes from the same tree (sha256 `94fea810...` in every run of every
compiler below, with the option on and off: it changes nothing in the output). The machine is shared and was loaded unevenly (single runs went from 17 s
to 188 s while the tests of other work ran), so the minimum of five interleaved runs is the figure and an A/A pair (the same executable under two
names) shows the noise: 0.5 to 9 percent in these runs. There are no instruction counts on Windows (`siq profile --json` has cycles only); the Linux
run in 9.65 is open.

| compiler, tree frozen at the commit before | minimum of 5 | A/A copy | minimum of the one before |
|--|--|--|--|
| after 9.331 (line tables) | 30.2 s | 33.6 s | 33.4 s (9.330) |
| after 9.332 (one lowering unless `!noalloc`) | 34.4 s | 37.9 s (loaded) | 37.9 s (9.331) |
| after 9.333 (intervals on bit sets) | 21.1 s | 23.0 s | 23.8 s (9.332), 27.1 s (before all) |
| after 9.334 (`pair_gets` index), quieter machine | 16.3 s | 16.9 s | 17.5 s (9.333), 23.6 s (before all) |

Before all four items and after them, in the same interleaved run: **23.6 s and 16.3 s, 31 percent less** (a loaded run: 27.1 s and 21.1 s without 9.334,
22 percent less). The stages of the last run (milliseconds, minimum run; the rows add to the total by construction: each is the time between two marks):

| stage | 9.333 | 9.334 |
|--|--|--|
| load, lex, parse / library text / resolve / typeck | 1130 / 1310 / 305 / 1800 | 1055 / 1141 / 341 / 1940 |
| effects, bounds, contracts, ownership | 242 / 366 / 51 / 259 | 245 / 341 / 51 / 258 |
| lower, optimize, reference counts, coroutines | 1234 / 3558 / 658 / 1670 | 1254 / 3505 / 663 / 1407 |
| codegen: reach and checks / analysis / intervals / allocation / frame / emit / runtime | 934 / 706 / 283 / 141 / 148 / 1541 / 152 | 515 / 259 / 282 / 136 / 151 / 1547 / 165 |
| link, write, output file | 381, 607 | 380, 452 |
| total | 17,472 | 16,221 |

What each item did (shares of the folded profile in the item are predictions; these are the measured rows):

- **9.331** `sir.line_of` is two binary searches (the file by `lo`, the line by the starts of its lines) and `Lw.locate_at` counts a line from one table of
  the line feeds of the text (made at the first `assert`). A/B in a loaded run: 33.4 s to 30.2 s (-9.4 percent; asked: 10; predicted 12 to 14). The scan
  is kept as `sir.line_of_scan` and `siq selfcheck-lines` (run by `compiler/tests/linetables.rs`) compares them on every position of files of 1, 2 and
  100,000 lines, one thousand files, empty files, files that touch and gaps. The parts of a program are in the order of the text and do not overlap
  (`package.sq` joins them), which the file search relies on.
- **9.332** `check_items` proves `!noalloc` by lowering the whole program a second time. `bounds.check_all` now says whether anything carries the bound (a
  function or method that declares it, with a trait's bound for an impl method, a `noalloc { }` block or a closure where a `!noalloc` function type is
  expected) and the proof runs only then; no mark means no finding, so the diagnostics cannot change. `lowerings of the program` in the table: 2 before,
  1 now for the compiler itself; `compiler/tests/noalloc_gate.rs` checks 1 for the word in a comment and a text and 2 for a function, a block and a
  closure. A/B (loaded): 37.9 s to 34.4 s (-9.0 percent; predicted 8 to 9); the row of the proof was 2.2 to 3.3 s. Rejected: **reusing the build's
  lowering for the proof.** The proof's lowering sets `prove_all` (it also lowers the methods nothing calls), leaves `os_*`, `no_simd`, `cover_all`
  and `proved` unset and always runs the optimizer with every pass and without `--flat-lists`, and it runs inside `check_items`, before the main
  lowering exists (`siq check` has none): a shared lowering would not be the same program. The proof of `--flat-lists` (`src.contains("noalloc")` in
  `program_items_counted`) still tests the text; it is off by default.
- **9.333** `codegen.intervals`: liveness on words of 62 values (flat `List[Int]`, block `b` at `b * words`), gen and kill sets built in one pass, the
  interval of a value from the set bits of each block, `crosses_call` by a binary search in the sorted call positions, the old per-value `uses` lists
  replaced by a running maximum. The sweep order of the old code is kept (the solution of the dataflow is unique, so the order does not matter).
  `intervals_scan` is the old function; with `--verify-regs` (and `SIQ_VERIFY_REGS=1`) both are made and a difference is reported as a register
  allocation error: `compiler/tests/regcheck.rs` (the corpus of tests and examples on x86-64, AArch64 Linux and macOS and RISC-V, and the compiler
  itself) is clean. The row went from 2.9 s to 0.28 s; a function of 1,500 `if`s and 1,500 values live to its end took 14.8 s in this step and 0.34 s
  now (3,000: 0.47 s); `compiler/tests/intervals_scale.rs` keeps the growth under 3 times for twice the size. A/B: 23.8 s to 21.1 s (-11 percent; asked 8).
  Not done: a worklist (the sweeps are few), and 9.56's bit helpers (plain `Int` words are used; bit 63 is never used, since `Int` arithmetic traps).
- **9.334** `pair_gets` looked at the whole function for each call of a pair function; `PairIdx` is made once per function. `reach, checks` 934 to 515 ms
  and `analysis` 706 to 259 ms (those rows hold `pair_returns` and `native_form`'s scan), 17.5 s to 16.3 s (-7 percent; asked 2). `List.contains[Int]` was not looked at in
  a profile.

**How the clock gets into pure code, and the rejected ways.** The stages are functions without `!time`, and a public function has to declare every effect it
performs. `timing.sq` makes the clock a closure in the driver (`build.cli`, which has `!time`) and hands it down as a field of a `Timer` value (`mark`,
a function type with no effects); `lap` and `count` test `on` first. Rejected: threading `!time` through the callers (20 call sites of the front end,
the code generator and the checker, across files other work is editing; the effect list would then say `!time` for every `siq check`); a
sampling thread that reads an `Atomic` stage number (the compiler calls C, so on Linux it runs on one thread); and running the build to a stage and
subtracting (three to five builds for one table). **The closure is a hole to know:** the language does not charge a stored closure's effects to the
function that calls it through a field, which is why this passes the effect check. If a later change makes a function type carry its effects (9.279
to 9.285), `timing.start` and `Timer.mark` need an effect parameter or the `!time` path above.

**Open.** Per-pass rows of the optimizer (`optimize` is one row: 9.339 owns them), `--time-passes=json` and `=functions`, the counters of 9.330 for
passes that change nothing, instructions retired (Linux, 9.65), a table of allocations by site (9.338). `other (output file, gaps)` is mostly the write
of the 27 MB file (0.4 to 4 s by what the disk and the scanner of the system do). The three rows after the front end (`after lowering`, `after front end`,
`render warnings`) are 0.1 s together: the release of the checker's state is not what that time was. Left on the list: `optimize` 3.5 s, `typeck` 1.9 s,
`emit` 1.5 s, `coroutines` 1.4 s (9.335), `lower` 1.3 s, library link 1.1 s (9.336).


### 9.378 and 9.379: host to card transfers, and lighting a G-buffer that stays on the card (2026-12-11)

**Question.** A game that draws its G-buffer with `std.vulkan` read it back (`read_image`) and lit it on the host, and lit it on the card only from planes uploaded each frame. `read_image` of 960 by 540 took 300 ms (2 MiB) and 1.2 s at 1080p; `write_image` 3 to 41 ms.

**Where the time went** (GTX 1050 Ti, Windows, driver 581.57; `std.time` around the steps in a copy of the library): the loop over the mapped bytes was all of it. Creating a 2 MiB buffer 5 us, destroying it 1 us, an empty submission and fence wait 190 to 260 us, the copy command and its wait 0.3 ms. A write into write-combined staging memory was 3 ms against 1 ms into cached memory.

| Step (2 MiB unless said) | Before | After |
|---|---|---|
| `read_image` `Rgba8` 960x540 | 300 ms | 1.4 ms |
| `read_image` `Depth32F` 960x540 | 300 ms | 1.2 ms |
| `write_image` `Rgba8` 960x540 | 3 to 10 ms | 0.65 ms |
| `read_image` `Rgba8` 1920x1080 (8 MiB) | 1197 ms | 5.0 ms |
| `read_image` `Depth32F` 1920x1080 | 1219 ms | 4.6 ms |
| `write_image` `Rgba8` 1920x1080 | 11.3 ms | 3.2 ms |

Best of 5 to 8 runs in one process; the machine is shared with other work, single runs vary by 30 percent. Loops tried on plain memory for the readback (2 MiB, `Buf[U8]` result): a byte at a time 1.6 ms, eight stores a word 1.6 ms, `Buf[U32]` filled in 0.7 ms but its `to_bytes` 2.5 ms, one `Buf[U64]` of the whole frame plus a second buffer 2.3 ms in place (page faults of 4 MiB of fresh memory), a 1 KiB scratch plus `store16` 1.5 ms: the last is used. A block copy intrinsic would leave only the bus and the allocation (item 9.380).

**`render_images`** (1920 by 1080, best of 30 frames, each waits for the card): noon without shadows 2.1 ms, with shadows 5.5 ms, night with two lamps 5.5 ms, from four images on the card; the same frames with `upload` of the planes (8 MiB written each frame) and `render` 12.0, 13.4 and 13.5 ms. The bytes are equal on 28 scenes.

**Many point lights (C40, `std.lightgpu`, 9.381)**: 1920 by 1080, torches of 4 m spread over the screen, GTX 1050 Ti shared with other work (load 30 percent from other programs), best of 14 runs of 10 frames, render + submit + wait, the frame with no light 4.0 to 4.2 ms.

| lights | 48 px a metre | 72 px a metre |
|---|---|---|
| 1 | 4.4 ms | 4.6 ms |
| 16 (before: 6.2 and 7.0) | 5.2 | 6.0 |
| 64 | 6.1 | 8.1 |
| 256 | 10.0 | 15.5 |

Packing the scene (head, lamps, tile lists, `to_bytes`) on the CPU, in microseconds for 16, 64 and 256 lights at 48 and 72 px a metre: tiles of 32 px 75, 153, 608 and 90, 305, 1086 (tiles of 16 px: 340, 800, 2000 and 430, 1240, 3900; a `List[F32]` with `gpu.f32s` before: up to 8 ms). Tiles of 64 px were the same on the card as 32. The lights beyond the 16th have no shadow march; the cost of a light is about the pixels its circle covers (a lamp of 4 m covers 12 percent of the frame at 72 px a metre).

### 9.389: background transfers (C44, `d.upload_async`, `d.write_image_async`; 2026-12-12)

**Question.** A game streams 64 m world chunks; `upload` and `write_image` submit and wait for the fence, so the frame that asks for a chunk stalls. The acceptance: 256 MB in the background while a loop of 60 frames with a small draw runs, no frame more than 2 ms longer than the same loop without the upload, the data right at the end.

**Program.** `examples/vulkan_cube/src/stream.sq`, `cube spv --stream 256 60 2048 2048 reserve [fallback]`: a window of 1280 by 720, a spinning lit cube drawn straight into the swap chain (`begin_frame`, `end_frame_labelled`, vsync off; the window loop is paced by the display at 16.7 ms), 30 warm-up frames and 60 measured frames without an upload, then 16 calls of `upload_async` of 16 MB (one a frame) while the same loop runs until `transfers_pending() == 0`, then each buffer is `take`n, read with `read_buffer` and compared whole. Per frame: the time from before `begin_frame` to after `end_frame` (the host copy of the transfers runs inside `begin_frame`, so it is in this figure; a first version of the program started its clock after `begin_frame` and reported 0.2 ms: wrong), the time between two frames, and the GPU time of the pass (`Shown.gpu_ms`, 9.386). GTX 1050 Ti (driver 581.57, Windows), shared with other programs, so single runs differ (a run with the machine busy had baselines of 4 ms and 20 ms at the 95th percentile and is not used): it has a copy-engine queue family (family 1, granularity 1) next to the graphics family 0; the transfers use it.

| Four runs, transfer queue, memory reserved | Without the upload | With it |
|---|---|---|
| mean of the frame call | 0.46 to 0.49 ms | 0.95 to 1.10 ms (+0.5 to +0.6) |
| 95th percentile | 0.59 to 0.73 ms | 1.34 to 1.49 ms |
| slowest | 0.9 to 4.9 ms (outliers) | 1.6 to 1.8 ms |
| GPU time of the pass | 0.035 ms | 0.036 ms (slowest 0.05) |

So a frame pays about 0.6 ms for the step (2 MiB of host copy, the chunk's staging buffer, fence, command buffer and submit) and no frame was 2 ms above the slowest frame without the upload (the figure `stream.sq` prints). 256 MB take 130 frames (120 MB a second at 60 frames a second; `set_transfer_budget` trades the speed against the frame). The first version had 1 MiB chunks, 2 MiB steps (two chunks a step), and the buffer made in the call: frames of 3 ms (+2.7); the buffer is now made when its first chunk is due and a step that gets a new block of memory ends there, and the chunk is 2 MiB (one chunk of staging, fence and submit a step). Memory reserved with `d.reserve_buffer_memory` and `reserve_staging` at load time: a new block (`vkAllocateMemory` and the map of 16 MiB) took 1.5 ms here and 5 to 11 ms on a busy machine, so unreserved the frame that starts a 16 MB buffer is 0.5 to 2 ms (up to 11 ms) longer. A program that streams chunks of a megabyte or two carves them from 16 MiB blocks and meets a block every eight or so.

**The graphics queue** (`simulate_no_transfer_queue(true)`: what a device with one family does), three runs: the mean of the frame call 1.3 to 1.8 ms against 0.4 to 0.9 without (+0.6 to +1.1), the slowest 2.7 to 3.5 ms with the upload against 0.7 to 1.7 (one run +2.1 ms, over the 2 ms; one run +1.8), the GPU time of the pass the same except one frame of 0.23 ms in run 1; the gap between frames follows the display. The copies share the queue with the frames and the transfer family does not, so the transfer queue is the one to use where the device has it.

**Not measured.** The path under a validation layer (none on Windows).

### 9.321 and 9.322: list pipelines are one loop, and `par_reduce` does not copy its parts (2026-12-11)

**Reproduction** (compiler of main, `bench/beat-rust/run.py`, minima of 9 interleaved runs, a shared Windows machine). Class 5 (`pipe.sq`, 30 rounds over 1,000,000 integers): `chain` (`map`, `filter`, `sum`) 167.1 ms, `maps` (`map`, `map`, `filter`, `map`, `sum`) 246.3 ms, `flat` (`flat_map`, `filter`, `sum`) 779.6 ms; against the better Rust twin 7.24, 10.94 and 6.21 times. The hand-fused Siqod twin (`pipe_x.sq`) takes 36.7, 32.8 and 171.4 ms. Class 7 (`reduce.sq`, `par_reduce` of 10^7 floats, 20 rounds) 1111 ms at one thread (4.80 times Rust), 971, 1003, 425 and 384 ms at 2, 4, 8 and 24 threads; the hand-cut twin 259 ms at one thread.

**Root causes** (read in `siq sir --no-opt`, and with a copy of `par_reduce` in a user program):
- Class 5: `xs.map(f).filter(g).sum()` is three calls and two lists of 8 MiB each. The loop of `List.map` is not slow (the closure is a direct call after 9.93, the push has its room); the cost is writing and reading the lists, 8 MiB each, which do not stay in the cache (the Rust `collect` twin pays the same: 135 and 191 ms). Bounds and overflow checks are not in it (the hand-fused loop has them all and is 4.5 times faster).
- Class 7: `par_reduce` folded `xs[lo..hi]`, a copy of the slice (80 MB a round at 10^7 floats: page faults and a copy) of every part, then folded the copy with a call of the closure per element. A user copy of the loop with the slice (`xs[lo..hi].fold(init, f)`) took 1300 ms for 20 rounds against 330 ms for the loop over the index range with the same closure; so the slice is four fifths of the time. The call of the closure per element costs nothing at one thread (the add is the chain of 4 cycles, the call is hidden behind it).

**What changed.**
- `opt.sq`, `fuse` (a new step before the inliner and `specialize`, for every function; `--opt=...,nofuse` turns it off): a chain of `List.map` and `List.filter` calls in one block, each result used only by the next call, ending in one of them or in `List.sum` (Int, Float), `List.count`, `List.fold`, `List.any` or `List.all`, every stage given a closure that is made in the function (`IClosure` of a known function), every element a scalar, becomes one call of a new function `F$fuseN`: one loop over the source, the closures called in turn on the element (a closure function with its captures first, the form of `specialized`), the inliner and the loop passes do the rest. The closures stay made and are dropped after the call; the drops of the lists in between are removed. The new function has its own copy of the closures' captures as borrowed parameters.
- What is seen is kept. A closure may be arithmetic only (constants, `+ - * / % & | ^ << >>`, comparisons, `-x`, `not`, no call, no memory, no loop: so no effect). The stages then run element by element instead of list by list, which can change which trap comes first when two stages may trap: the chain is fused only when the traps of all stages have one text (the overflow of `+`, `-`, `*` and `-x` of one integer type has one text; a division, `%` or shift by something that is not a constant of the right range is its own class) or when one stage alone can trap; `any` and `all` stop early, so the stages before them must not trap at all. A closure that prints, changes a variable, calls anything, indexes or has a loop keeps the chain as it was written. The rule is looser than 9.95 and 9.185 asked ("at most one stage may trap"): with that rule neither `chain` nor `maps` fuses (the multiplication and the sum both overflow); the traps that are told apart by their text are the ones kept apart. One change can be seen: the trace of a trap in a fused chain has no `List.map` or `List.filter` frame and may name the other stage (the text and the exit status are the same). The test `compiler/tests/fusion.rs` fixes this with four trapping programs.
- `task.sq` (the `par_*` functions only): `par_map`, `par_filter` and `par_reduce` run the loop of a part over the index range of the shared list (`par_map_range`, `par_filter_range`, `par_fold_range`), no copy of a slice. The cut (`par_chunk`, 1024 parts at most), the order of the parts and the association are untouched, so every result has the bits it had (`compiler/tests/par_parts.rs`: the recorded lines were made by the compiler before, for 12 sizes around the edges of the cut, on 1, 2, 3, 7 and 24 threads).
- `compiler/tests/fuzz/feat6.py`: a block of pipelines (1 to 4 stages of 18 arithmetic closures and 10 tests with captured scalars, every consumer, floats, shared intermediates, chains in loops, elements that overflow or divide by zero); `feat6` is twice in `BLOCKS`.

**Numbers** (Windows x86-64, minima of the interleaved runs of `run.py`, 9 to 21 runs, the ratio is Siqod / the better Rust twin of the same run; the machine was loaded by other processes by 20 to 60 percent).

| row | before | after (lowest and highest of 5 runs of `run.py`) | ratio before | ratio after | hand-fused twin |
|---|---|---|---|---|---|
| class 5 `chain` | 167.1 ms | 34.6 to 37.3 ms | 7.24 | 1.39 to 1.49 | 36.2 to 51.1 ms |
| class 5 `maps` | 246.3 ms | 28.9 to 39.7 ms | 10.94 | 1.27 to 1.47 | 31.2 to 44.3 ms |
| class 5 `flat` | 779.6 ms | 599.4 to 800.0 ms | 6.21 | 4.70 to 5.55 | 171.4 to 188.6 ms |
| class 7 `1thr` | 1111.3 ms | 194.9 to 224.6 ms | 4.80 | 1.15 to 1.26 | 194.9 to 258.7 ms |
| class 7 `2thr` | 971.1 ms | 215.9 to 324.8 ms | 6.42 | 1.9 to 2.8 | 135.2 to 168.5 ms |
| class 7 `4thr` | 1002.9 ms | 135.2 to 202.9 ms | 7.38 | 1.3 to 2.3 | 105.1 to 294.0 ms |
| class 7 `8thr` | 425.5 ms | 102.9 to 168.6 ms | 5.83 | 1.24 to 1.76 | 95.1 to 184.0 ms |
| class 7 `24thr` | 384.2 ms | 95.6 to 132.4 ms | 4.73 | 1.08 to 1.32 | 93.1 to 110.3 ms |

The spread between the runs is the machine: a layout benchmark of another agent ran on it for part of the time (the A/A column is marked noisy in half of the rows, the spread of a row went up to 282 percent); the lower end of a range is the run with the least load. Everything else in the suite is untouched: the executables of 17 of the 19 programs of `bench/beat-rust/*.sq` (all of classes 1 to 4, 6 and 8) and of 86 of the 87 programs of `bench/perf/` are byte for byte the same with the compiler before and after (`pipe.sq` and `reduce.sq` change, as intended; `sdf.sq` links `std.task`, whose three private helpers it now holds), so no control row can have moved.

`chain` and `maps` are at the loop written by hand (the siq-x column) and under the asked 2.5 in every run. Peak working set 27 and 26 MiB down to 11.

**Not done, and why.** (1) `flat`: the fused function takes the `filter` and the `sum` (one list less), but `flat_map` is not a stage: its closure returns a new list per element (`[x, x + r]`, a heap object each: 30 million of them), and that allocation, not the lists in between, is the time. Fusing it needs the optimizer to see that a list literal that is only read is a few registers (scalar replacement of lists, 9.45's neighbour); the item stays open for `flat` at 2.0. (2) `par_reduce` at 2 and 4 threads (1.3 to 2.8 against the asked 1.5, the worst of them under load): with the closure called per element through a pointer the two-thread run does not get faster than one thread (user copy of the structure of `reduce_x.sq` with `f` a closure parameter: 224 ms at 2 threads against 144 ms for the same loop with `acc += xs[i]`, in the cache as well, so it is not the memory); at 1 thread, 8 and 24 it is within 1.3. The closure is reached only through its capture in the closure of the part, in the closure of the scope, in the closure of the thread (four levels, `SPEC_DEPTH` is 3), and `main`'s call is not specialised for `par_reduce` as an `!async` function (its frame is built by the caller). That is optimizer work of its own (a closure made with a known closure as a capture gets a copy; the async frames to be looked through): not done here. (3) A chain whose closures are not arithmetic (a call of a function, a `Str`, a list element, a struct) keeps the lists: a call can have effects, and the order of effects and traps between stages is the language's, which the stage-by-stage loop gives.

**Rejected variants.** (a) Fusion while lowering (`lower.sq`) on the syntax: it would fuse with `--no-opt` too, so the comparison of the optimizer on and off could not see it, and it has no information on traps and effects of a closure body. (b) The rule of 9.95 (at most one stage that can trap): neither `chain` nor `maps` fuses. (c) Fusing `map`, `filter` and `sum` into new library functions (`map_filter_sum`): a function for every shape. (d) A lazy `Iter` type returned by `map`: changes the type of `xs.map(f)` that programs bind and print.

**Equivalence.** `compiler/tests/fusion.rs` (6 programs: every consumer, floats, captures, shared intermediates, empty lists, chains in loops and with a call as source, closures that print and change a variable, four that trap; the interpreter without the optimizer is the record; with the optimizer with and without `nofuse`, `--always-copy`, native with `--check-leaks --verify`, without the optimizer, `--flat-lists` on 1 and 2 threads, wasm, the dump counts the fused functions); `fuzz/feat6.py` (`b_pipe` only): 1,500 seeds on the first compiler and 1,200 on the last (with the division-then-overflow templates added), each on the interpreter, native, native without the optimizer and native `--flat-lists`: no difference (a fifth of the programs trap on the oracle, and the others agree with it); the same fuzz on a compiler whose `fuse_order_ok` is always true finds 14 differences in 400 seeds, so the generator does reach the order of traps. Suites run on the final compiler (stage 2 equal to stage 3 from the pinned seed): `opt`, `opt_exh`, `std`, `native`, `diff`, `rc`, `noalloc_gate`, `heap_check`, `task`, `par`, `bounds`, `bounds_exact`, `fuzz_diff`, `fuzz_found`, `flatlist`, `hof`, `fusion`, `par_parts`.

### 9.321 rest: a closure made with a known closure as a capture (2026-12-12)

The rest of 9.321 (`par_reduce` at 2 and 4 threads at 1.3 to 2.8 of the better Rust twin, 1.5 asked). Compiler before: `main` of 2026-12-12 (`4e4b09e0`); after: the same tree with the change below. Windows x86-64, a shared machine.

**Root cause, confirmed, and not the one that was guessed.** The guess was a depth (`SPEC_DEPTH` 3 against four nested captures) and the `!async` frame of `main`'s call. Neither is it. `siq sir bench/beat-rust/reduce.sq` (the dump holds the specialised copies after the coroutine transform; they keep the name of the function they copy) shows `main` calling a copy of `sys_par_parts` that holds `xs` and `init` and no closure, and a copy of the scope closure (`sys_par_chunks.closure11`) that builds `main.closure8`, `par_reduce.closure9` and `sys_par_parts.closure10` in its first block and calls a copy of `par_fold_range` with `add` in the loop: the sequential branch (`SIQ_THREADS=1`, fewer than two parts) is fully specialised, at the depth the existing rule reaches. The threaded branch is the other one: `closure11` makes `closure12` (the thread's loop over the parts: `next.add(1)`, `run(i)`, `push`) with the closure of the part as its capture, and hands it to the scheduler (`sys_share_all`, `sys_lazy`, `sys_start`). Nothing calls it with known arguments, so it stays the generic function: `closure12` calls `run` through its capture (`call_indirect v1`), `closure10` calls `run(lo, hi)` through its capture, `closure9` calls the generic `par_fold_range[Float]` whose loop is `call_indirect v4(acc, xs[i])` per element. The machine code of the Linux build has both: two loops with `addsd` in the loop (the sequential branch) and the loop with a call per element. The numbers fit: a user loop of the same shape with the sum written in (the structure of `reduce_x.sq`, timed inside the program) takes 7.05, 3.65, 1.9 to 2.1 and 1.5 to 1.6 ms a round of 10^7 floats at 1, 2, 4 and 8 threads; the library took 7.09, 7.9, 4.0 and 2.2 ms (an indirect call per element is hidden behind the 3-cycle chain of the add when it is all one thread does, and it costs 2.2 times what the specialised loop needs once two threads share the memory); at 2 threads the library was slower than at 1, which is what 9.321 saw as "does not get faster than one thread".

**What changed** (`selfhost/src/opt.sq`, a second arm in `specialize`; no new pass name). An `IClosure(h, caps)` where a capture is a closure that is made in the same function (`IClosure(h2, caps2)`), `h`'s function only calls that capture (as the callee of a call, or as an argument to a function that calls it: `only_called`) and `h2` is as small as a closure that the call arm accepts (`SPEC_LAMBDA`, no loop, not recursive), gets a copy of `h`'s function in which the capture is replaced by the captures of `h2` and the closure is built in the first block (`specialized`, the function of 9.93, applied to a closure function: its captures come first). This is repeated while the captures that were put in are closures made here (`CLOSURE_ROUNDS` 4: `closure12` holds `closure10`, which holds `closure9`, which holds `closure8`), so the copy of `closure12` holds `n`, `xs`, `init`, `parts` and `next` and nothing else, and the closure is made again with those captures. The copy is settled with the optimizer and the inliner (the calls of the closures are direct, `closure10` and `closure9` are inlined into the loop) and gets a depth of its own for the call arm (`par_fold_range` gets its copy with `add`). It is kept only when it is fully flattened (a closure that it still calls and that is not known here would stay a call through a pointer) and when it makes no closure that its original did not make (a closure rebuilt at every run of the closure's function would cost more than the call): else the shape is recorded as refused in `Spec.keys` (-1) and the closure is made as before. The early return at `SPEC_DEPTH` of `specialize` is gone and the call arm tests the depth instead, so a copy at the depth limit can still flatten the closures it makes; the budget (`Spec.budget`) and the key of a copy limit them as before. `task.sq` is unchanged.

**Numbers.** `bench/perf/layout.py` (a new option `--run-env K=V` sets `SIQ_THREADS` for the runs; the harness started every run without it, so `bench/beat-rust/reduce.sq` was only measured at the thread count of the machine), A the compiler before and B the compiler after, the same 12 code layouts for both, 7 runs of each executable, the minimum of the wall time, the median over the seeds of B / A with its 95 percent bootstrap interval over the seeds and the range over the seeds; no pinning (the threads need the cores):

| threads | A ms | B ms | B / A | interval | range over the seeds | verdict |
|---|---|---|---|---|---|---|
| 1 | 184.8 | 184.3 | 1.000 | 0.993 to 1.006 | 0.975 to 1.020 | no change |
| 2 | 209.2 | 122.7 | 0.587 | 0.573 to 0.596 | 0.537 to 0.599 | B faster |
| 4 | 129.8 | 90.8 | 0.696 | 0.683 to 0.702 | 0.648 to 0.722 | B faster |
| 8 | 93.6 | 83.1 | 0.885 | 0.866 to 0.898 | 0.844 to 0.917 | B faster |
| 24 | 85.9 | 85.6 | 0.995 | 0.975 to 1.005 | 0.955 to 1.018 | no change |

Class 7 of `bench/beat-rust/run.py` (15 interleaved runs, minima, ratio of Siqod to the better of the two usual Rust twins, `reduce.rs` and `reduce_tuned.rs`; the bits are the same in every row and equal to Rust's):

| threads | ms before | ms after | ratio before | ratio after |
|---|---|---|---|---|
| 1 | 184.7 | 190.5 | 1.16 | 1.16 |
| 2 | 227.2 | 122.0 | 2.18 | 1.17 |
| 4 | 138.8 | 90.1 | 1.94 | 1.28 |
| 8 | 97.6 | 81.8 | 1.55 | 1.31 |
| 24 | 86.1 | 84.6 | 1.26 | 1.22 |

All five are under the asked 1.5 (the one-thread row is the same program: the layout harness says no change, and the 6 ms between the two columns is the machine). At 2 threads the library (122.0 ms) now equals the hand-cut `reduce_x.sq` (122.7 ms), and at 4 and 8 as well, so that file is no longer faster than `reduce.sq`. Against the best Rust of all (`reduce_x.rs`, the partial sums by hand) the ratios after are 1.16, 1.25, 1.33, 1.35 and 1.30. The bits of `par_reduce`, `par_map` and `par_filter` are those of before for every thread count (`compiler/tests/par_parts.rs`, 12 sizes on 1, 2, 3, 7 and 24 threads; `reduce.sq` prints `4722117940090876456` at 1, 2, 4, 8 and 24 threads, as Rust does).

**Controls.** The executables of 109 of the 110 programs of `bench/perf/` and `bench/beat-rust/` that build alone are byte for byte the same with the compiler before and after; the one that changes is `reduce.sq` (the other 5 do not build alone with either). The Siqod compiler built from `selfhost/` by the compiler before and by the one after is the same 27 MB of the same bytes (the change does not apply to the compiler's own code) and takes the same time (16.3 to 17.7 s, 4 runs). Of the 29 programs of `examples/` that build alone, 12 change (they use `par_map`, `png.decode_all` and the like through the standard library: closures of the same shape); `compiler/tests/opt.rs` runs all of them with and without the optimizer. Its one failure, `examples/texc_atlas`, prints the milliseconds an encoder took, and its executable is the same bytes with the compiler before: it is not this change.

**Rejected variants.** (a) Raising `SPEC_DEPTH`: the sequential branch is specialised at the present depth and the threaded one is not reached by a call at any depth, so a deeper search only makes more copies. (b) Looking through the frame of an `!async` callee: the frames are made after the optimizer (`rc.insert`, then the coroutine transform), so the optimizer sees plain functions, and `main`'s call was specialised all along. (c) Copying a closure for the capture that it calls only when every use is a call (no hand-over to a function): `closure9` gives its closure to `par_fold_range`, so the last level would stay a pointer. (d) Keeping a partly flattened copy (one level of the closures known and the one below it still a capture): it is the copy of a level of an enclosing copy that is thrown away, and costs compile time for nothing. (e) Keeping a copy that makes a closure again at every run: refused above; no program in the suite needs it.

**`flat` (9.322), not done, with the reason.** `flat` is `xs.flat_map(|x| [x, x + r]).filter(..).sum()`, 4.7 to 5.5 times the better Rust twin. The inlined `List.flat_map` is a loop with an inner loop over the list that the closure returned (`builtin list(v1, v2)`; its `len` folds to 2 once the closure is inlined), and that list is what costs (a heap object per element: 30 million a run). Taking it out needs three things the optimizer does not have: the inner loop with a constant trip count unrolled (`opt.sq` has no loop unrolling), `index(list(a, b), k)` forwarded to the element, and the list dropped as dead; or `flat_map` as a stage of `fuse` with a closure that returns a list literal (the stages after it run once for each element of the literal, in order, and `fuse_order_ok` is extended to the elements). Either is a pass of its own, with the order of traps to be kept, so it stays with 9.322 and is not started here.

**Tests.** `compiler/tests/closure_caps.rs` (`closure_caps/shapes.sq`: the thread of a scope that folds with a closure of the caller, one more closure in between, three levels, the same closure in two threads, a closure kept as well as called, `par_map`, `par_filter` and `par_reduce` with a closure that holds a closure; the lines of the interpreter without the optimizer, on the interpreter and on native code with and without the optimizer, `--check-leaks`, 1, 2 and 4 threads; `closure_caps/trap.sq`: a division by zero in the closure that a thread calls through another, the same status and first error line everywhere). Run on the compiler after (stage 2 equal to stage 3 from the pinned seed; Windows, and Linux in WSL for `closure_caps`, `par_parts`, `hof`, `fusion`, `traps`, `determinism`, `par`, `task`, `bounds`, `rc`, `noalloc_gate`, `opt_exh`, `diff`): `opt` (all but the one example above), `opt_exh`, `fusion`, `par_parts`, `hof`, `native`, `diff`, `task`, `par`, `bounds`, `rc`, `noalloc_gate`, `fuzz_diff`, `beat_rust`, `cli`, `spec`, `closure_caps`; `fuzz/run.py --seeds 7000 1500` on the interpreter without the optimizer, always-copy, native and native without the optimizer: 1,500 programs (the pipelines and closures blocks among them), no difference (162 trap on the oracle and the others agree with it).

### 9.192, 9.314, 9.245 and 9.54: layout seeds, the harness `bench/perf/layout.py`, and what layout does to the benchmarks (2026-12-11)

Items 9.192 and 9.314, the measurement part of 9.245 and 9.54. No speed change: the compiler's output is the same bytes as before unless a hidden switch is set.

**The switches** (read by `siq build` only; refused by `--verify`, `siq test`, `siq bench`, `siq fuzz`, `siq profile` and the tools that build a program of their own, and for every target but x86-64 Windows and Linux; not in `siq help`). They move a program in memory, add no instruction to a path that runs and leave its output alone:

| switch | what it does |
|---|---|
| `SIQ_LAYOUT_SEED=N` | before every function, 0, 16, 32 or 48 bytes of `int3` (drawn from N and the function's number): the 32-byte and 64-byte phase of all code moves; headers keep `align(16,144)`; the padding sits between functions, never on a path |
| `SIQ_STACK_SEED=N` | the entry rounds the stack pointer down to a page and lowers it by 0 to 4096 bytes (a multiple of 16) before it calls `main`, with a store at each new top so that a Windows stack is grown page by page. The rounding is what makes the seed mean something: the system starts a program at another place in its first page on every launch (six launches of a small Rust program on this machine gave six different low 12 bits of a local's address) |
| `SIQ_HEAP_SEED=N` | every 1 MiB chunk of the allocator starts 0 to 4080 bytes (a multiple of 16) into its pages, so every small block moves by it; a block of more than 64 KiB has its own pages and does not move |
| `SIQ_LAYOUT_FN=name=units,..` (9.245) | 0 to 7 units of 16 bytes before the named functions (`main`, `Str.find_byte`) instead of the drawn ones |
| `SIQ_LAYOUT_HDR=1\|16\|32\|64` (9.54) | the alignment of every loop header that the code generator aligns (default 16; 1 is none). The fill is executed when the header is reached by falling through, so 32 and 64 add instructions: a probe, never a default |

**Proof that nothing changes without a switch.** (1) The compiler built from this tree compiles the `selfhost/` sources of the commit before it (`git archive` of `origin/main`) to the same 27,911,680 bytes as the compiler of that commit (SHA-256 88e39c71bc94...), so the self-compile is the same bytes with and without the change. (2) 605 programs of `corpus/`, `bench/` and `examples/` built by the old and by the new compiler: 485 identical, 120 that neither builds (library and test files that are not programs), 0 different. (3) Stage 2 equals stage 3 of the new tree (Windows, and Linux in WSL). (4) `compiler/tests/layout.rs`: a build without a seed is deterministic; each of the four axes and `all` for seeds 1, 2 and 7 gives bytes that differ from the plain build and from each other, the same seed twice gives the same bytes, and the program prints the same line; `SIQ_LAYOUT_HDR=16` is the plain build; the switches are refused where they cannot work. A third test runs the harness (one smoke round alone, on the stack axis, as A/B with one compiler on both sides: the ratio is near 1, and `--agree` on the two runs). All three pass on Windows and on Linux (WSL), as do the suites `native`, `opt`, `wasm`, `bounds`, `diff`, `regcheck`, `cli`, `expect` and `spec` of the tree.

**The harness.** `python bench/perf/layout.py [--siq A] [--siq-b B] --suite scaled,float,gaps,beat-rust,perf,layout|FILE.sq [--axes code,stack,heap,all] [--seeds 12] [--runs 5] [--env-a K=V] [--env-b K=V] [--per-seed] [--grid F1,F2]`. For each program it builds K layouts (seeds 1..K) of each compiler, runs them interleaved (seed after seed, A and B in alternating order, round after round), takes the minimum of R runs per executable and pins the harness (and so its children) to one logical CPU. The figure is the cycle count of the process (`QueryProcessCycleTime`, Windows: it does not count the time the process waited for a core, but it does grow when the other thread of the core is busy) and the wall time elsewhere. Alone (no `--siq-b`) it prints min, median and max of the per-seed minima, the spread across seeds S = max / min - 1, the repeatability N of one executable (minimum of the odd runs against minimum of the even runs, median over seeds), the class (`layout-bound`: S at least 15% and above 2N; `layout-sensitive`: at least 5% and above 2N; `noisy`: at least 5% but not above 2N; `too short`: under 25 Mcycles; else `stable`) and, when the per-seed minima fall into two groups, the groups (the 40-percent cliff of `find` prints as `7 at 346.1, 5 at 478.8 (+35%)`). With `--siq-b` the same seeds are built with both compilers and it prints the median of B / A over the seeds with a 95% bootstrap interval of that median (2000 resamples of the seeds), the range of B / A across seeds and a verdict (`B faster` or `B slower` only when the interval and the range both stay on one side of 1.0, `likely` when only the interval does, `no verdict (layout-bound)` for a program that is layout-bound in either compiler). `--agree RUN1.md RUN2.md ..` reads the `--md` files of several runs made with `--per-seed` and gives the verdict over runs: the spread of each run, the Spearman correlation of the per-seed figures between runs and `layout-bound` (S at least 15% in two runs and a median correlation of at least 0.6), `layout-sensitive` (5%), `stable` (under 5% in two runs) or `unsteady` (a spread that did not come back on the same seeds is load, not layout). **Self-test (A/A):** the same compiler as A and as B, 12 seeds, 9 runs, five programs on each of the three axes (below): the median of B / A is within 2 percent in all 15 cases, as the acceptance asks (0.982 to 1.016); for `find` on the code axis 1.000 with the interval 0.999 to 1.002 in a quieter pass.

**Machine and what it does to the figures.** Ryzen 9 5900X, native Windows 11, 24 logical CPUs, shared with editors, builds and test runs: the total processor use when a run started was between 7 and 100% (each pass of `layout.py` says it in its first line). The cycle count of one program differs by up to 70% between two passes (`float/nbody`: 1,259 Mcycles in a pass that started at 88% load, 2,116 at 99%, 1,377 in the A/A pass at 24%; the thread that shares the core runs the program slower when it is busy, and `QueryProcessCycleTime` counts those cycles), and a burst of load that lasts minutes moves every round of some seeds. So no single pass is trusted. Every program was measured in four code-axis passes, with different conditions that are named here because they are what the verdicts rest on: **(1)** 5 runs per executable, one harness process, 88% load at the start; **(2)** 9 runs, three harness processes at once on three cores (code, stack and heap); **(3)** 7 runs, one harness process but the nine Windows test suites, and later the Linux ones, running at the same time; **(4)** 7 runs, nothing else of mine running (load 10% at the start for `scaled` and `beat-rust`, 82% for `gaps`). Quiet single-program passes (15 runs, no other work of mine) were added for `find`, SHA-256, `fannkuch_redux` and `spectral_norm`. The verdict of `--agree` asks that the spread comes back **on the same seeds** (Spearman correlation of the per-seed figures at least 0.6): a layout effect is the same in every pass, load is not. Pinned to logical CPU 10. WSL has no performance counters and Windows gives cycles only: instructions retired are not available, the harness has no path for them (it uses wall time on Linux), and `siq bench`, which has the 9.65 counters, refuses the seeds; the seed-invariance check of 9.192 is therefore the identical output on every seed, not a counter.

**Result 1, the code axis: of 66 programs two are layout-bound on this machine, `scaled/find` and `beat-rust/saxpy`; the rest of what single passes show is load.** `scaled` (24 programs) and `float` (4), `gaps` (13; `g12_file_io` is left out, it is the disk) and `beat-rust` (25; class 7 as `1thr`), 12 seeds each:

| program | S in the four passes | rho | verdict |
|---|---|---|---|
| scaled/alloc | 1% / 3% / 1% | -0.24 | stable |
| scaled/counts | 17% / 42% / 13% / 10% | +0.17 | unsteady |
| scaled/counts_hash | 17% / 27% / 12% / 6% | +0.45 | unsteady |
| scaled/deque_bfs | 44% / 20% / 63% / 16% | -0.09 | unsteady |
| scaled/deque_queue | 38% / 18% / 31% / 17% | +0.51 | unsteady |
| scaled/deque_str | 34% / 21% / 51% / 22% | +0.24 | unsteady |
| scaled/dispatch | 27% / 24% / 36% / 18% | +0.01 | unsteady |
| scaled/empty | 19% / 45% / 47% | -0.06 | too short |
| scaled/fib | 21% / 23% / 38% | +0.20 | too short |
| scaled/fibcalls | 15% / 7% / 29% / 14% | +0.15 | unsteady |
| scaled/find | 54% / 48% / 42% / 57% | +0.81 | layout-bound |
| scaled/floattext | 13% / 4% / 4% / 14% | +0.43 | stable |
| scaled/grid_set | 22% / 10% / 6% / 27% | +0.09 | unsteady |
| scaled/hexb64 | 25% / 11% / 13% / 12% | +0.31 | unsteady |
| scaled/index | 5% / 1% / 18% | -0.23 | unsteady |
| scaled/loops | 4% / 1% / 16% | -0.12 | stable |
| scaled/mapbuild | 18% / 65% / 13% / 15% | -0.14 | unsteady |
| scaled/mapget | 11% / 11% / 5% / 8% | +0.58 | unsteady |
| scaled/mapget_hash | 10% / 11% / 5% / 25% | +0.34 | unsteady |
| scaled/parselong | 9% / 12% / 6% / 18% | +0.30 | unsteady |
| scaled/push | 22% / 28% / 13% / 12% | +0.23 | unsteady |
| scaled/scan | 19% / 12% / 23% / 26% | +0.24 | unsteady |
| scaled/set | 32% / 29% / 21% / 26% | +0.30 | unsteady |
| scaled/sort | 24% / 20% / 19% / 7% | -0.15 | unsteady |
| float/fannkuch_redux | 19% / 6% / 7% / 7% | +0.10 | unsteady |
| float/matmul_f64 | 17% / 8% / 46% / 37% | +0.32 | unsteady |
| float/nbody | 3% / 2% / 24% | -0.20 | stable |
| float/spectral_norm | 11% / 16% / 78% / 33% | -0.05 | unsteady |
| gaps/g01_str_format | 4% / 15% / 43% | -0.05 | unsteady |
| gaps/g02_json_codec | 16% / 15% / 12% / 37% | -0.14 | unsteady |
| gaps/g03_map_str_keys | 22% / 6% / 5% / 18% | +0.16 | unsteady |
| gaps/g04_sort_strings | 51% / 178% / 275% / 6% | +0.18 | unsteady |
| gaps/g05_binary_trees | 23% / 14% / 13% / 12% | +0.27 | unsteady |
| gaps/g06_sieve | 12% / 42% / 29% / 15% | +0.40 | unsteady |
| gaps/g07_mandelbrot | 13% / 9% / 8% / 5% | +0.61 | layout-sensitive |
| gaps/g08_nbody | 20% / 28% / 2% / 8% | +0.01 | unsteady |
| gaps/g09_spectral_norm | 32% / 25% / 16% / 12% | +0.02 | unsteady |
| gaps/g10_fannkuch | 4% / 29% / 7% | +0.13 | unsteady |
| gaps/g11_base64 | 50% / 21% / 26% / 11% | +0.25 | unsteady |
| gaps/g13_revcomp | 34% / 5% / 11% / 35% | -0.19 | unsteady |
| gaps/g14_deque_window | 41% / 10% / 6% / 8% | -0.02 | unsteady |
| beat-rust/hdr_match | 45% / 24% / 38% / 9% | -0.08 | unsteady |
| beat-rust/hdr_map | 36% / 15% / 23% / 9% | +0.40 | unsteady |
| beat-rust/hdr_phash | 30% / 5% / 5% / 7% | +0.06 | unsteady |
| beat-rust/tick_match | 48% / 13% / 19% / 18% | +0.35 | unsteady |
| beat-rust/tick_map | 17% / 16% / 5% / 13% | +0.16 | unsteady |
| beat-rust/tick_phash | 20% / 27% / 12% / 7% | +0.02 | unsteady |
| beat-rust/lines | 26% / 37% / 12% / 8% | -0.07 | unsteady |
| beat-rust/keys | 70% / 10% / 105% / 14% | +0.07 | unsteady |
| beat-rust/dyn3 | 15% / 22% / 48% / 16% | +0.38 | unsteady |
| beat-rust/dyn12 | 22% / 76% / 42% / 23% | +0.36 | unsteady |
| beat-rust/clos3 | 14% / 18% / 12% / 22% | +0.34 | unsteady |
| beat-rust/bst | 20% / 20% / 7% / 12% | +0.21 | unsteady |
| beat-rust/ast | 156% / 25% / 28% / 10% | -0.05 | unsteady |
| beat-rust/chain | 11% / 15% / 24% / 20% | -0.05 | unsteady |
| beat-rust/maps | 12% / 23% / 18% / 30% | +0.13 | unsteady |
| beat-rust/flat | 9% / 10% / 17% / 10% | -0.11 | unsteady |
| beat-rust/rows | 11% / 12% / 17% / 8% | -0.10 | unsteady |
| beat-rust/particles | 21% / 24% / 21% / 16% | -0.15 | unsteady |
| beat-rust/1thr | 11% / 12% / 38% / 16% | +0.22 | unsteady |
| beat-rust/matmul_f64 | 37% / 13% / 34% / 3% | +0.21 | unsteady |
| beat-rust/saxpy | 58% / 38% / 34% / 27% | +0.60 | layout-bound |
| beat-rust/dot_f64 | 46% / 14% / 9% / 6% | +0.36 | unsteady |
| beat-rust/dot_i64 | 58% / 11% / 29% / 15% | -0.21 | unsteady |
| beat-rust/fib | 24% / 7% / 7% / 14% | +0.02 | unsteady |
| beat-rust/sha256 | 18% / 2% / 4% / 9% | -0.12 | stable |

`scaled/find`: 42 to 57% in every pass, correlation +0.81, the same five seeds slow every time (above). `beat-rust/saxpy`: seeds 1, 4 and 9 are 20 to 25% slower in the four passes (897, 883 and 883 against 709 to 733 Mcycles in the quiet one), correlation +0.60 (the rank correlation is held down by the noise among the nine fast seeds). `gaps/g07_mandelbrot` is `layout-sensitive` (5 to 13%, two groups of 5 and 7 seeds 6% apart). Rows marked `stable` have under 5% in at least two passes. The `unsteady` rows had a spread of 10 to 60% in some pass that did not come back on the same seeds: they cannot be called layout-bound, because that would be load, and they cannot be called stable, so a quiet machine has to decide them (there are 56). Programs with four distinct binaries over 12 seeds (`alloc`, `empty`, `fib`, `grid_set`, `index`, `loops`, `push`, `scan`, `set`, `float/matmul_f64`) have so few functions that the seeds make only four layouts. The rule of 9.192 taken alone (a range above 15% across seeds for one binary prints `layout-bound`) printed it for 33 of the 66 programs in the first pass: the correlation across passes is what keeps the table honest.

**Result 2, the stack and heap axes (9.314): no program has a stack or heap effect that comes back.** The first version of the two switches (a stack lowered from wherever the system started it, a heap shift of the first chunk only) was replaced during the work: Windows (six launches of a small Rust program gave six different low 12 bits of a local's address) and Linux (stack randomisation) start a program at another place in its first stack page on every launch, which would have buried a 16-byte seed, and the first chunk is only 1 MiB. They are now as in the table of switches above. A first pass over all 41 programs of `scaled`, `float` and `gaps` (12 seeds, 7 runs, load 17% and 7% at the start) gave a spread of 10% or more for 20 programs on each axis (up to 107% on the stack axis, up to 34% on the heap axis); the 25 stack rows and 25 heap rows at or above 8% were measured again (load 28% and 100%):

| program | stack axis: S in two passes | rho | verdict | heap axis: S in two passes | rho | verdict |
|---|---|---|---|---|---|---|
| scaled/counts | 9% / 12% | +0.66 | layout-sensitive | 10% / 55% | -0.51 | unsteady |
| scaled/counts_hash | 7% / 10% | +0.24 | unsteady | 7% / 24% | -0.32 | unsteady |
| scaled/deque_bfs | 10% / 29% | +0.40 | unsteady | 10% / 14% | -0.36 | unsteady |
| scaled/find | 15% / 25% | -0.47 | unsteady | 9% / 3% | -0.18 | unsteady |
| scaled/floattext | 11% / 44% | -0.13 | unsteady |  |  | S under 8% in the first pass |
| scaled/grid_set | 22% / 2% | +0.13 | unsteady |  |  | S under 8% in the first pass |
| scaled/hexb64 | 14% / 6% | -0.12 | unsteady |  |  | S under 8% in the first pass |
| scaled/index | 16% / 4% | -0.17 | unsteady |  |  | S under 8% in the first pass |
| scaled/loops | 15% / 3% | -0.07 | unsteady |  |  | S under 8% in the first pass |
| scaled/mapbuild | 26% / 10% | +0.17 | unsteady | 24% / 12% | -0.63 | unsteady |
| scaled/push | 19% / 10% | -0.31 | unsteady |  |  | S under 8% in the first pass |
| scaled/scan | 9% / 5% | -0.32 | unsteady | 24% / 23% | +0.14 | unsteady |
| scaled/set | 28% / 4% | -0.17 | unsteady | 22% / 4% | +0.40 | unsteady |
| scaled/sort | 107% / 6% | +0.24 | unsteady | 11% / 7% | -0.03 | unsteady |
| float/matmul_f64 | 18% / 6% | +0.03 | unsteady | 11% / 18% | +0.19 | unsteady |
| float/nbody | 14% / 36% | +0.23 | unsteady |  |  | S under 8% in the first pass |
| gaps/g01_str_format | 22% / 19% | -0.34 | unsteady |  |  | S under 8% in the first pass |
| gaps/g03_map_str_keys | 13% / 27% | -0.02 | unsteady | 12% / 24% | +0.55 | unsteady |
| gaps/g04_sort_strings | 12% / 23% | +0.09 | unsteady | 15% / 16% | +0.09 | unsteady |
| gaps/g05_binary_trees | 9% / 11% | +0.22 | unsteady | 12% / 9% | -0.03 | unsteady |
| gaps/g06_sieve | 9% / 8% | +0.11 | unsteady | 9% / 25% | -0.11 | unsteady |
| gaps/g08_nbody | 9% / 7% | +0.31 | unsteady | 34% / 20% | +0.13 | unsteady |
| gaps/g09_spectral_norm | 17% / 12% | -0.11 | unsteady | 14% / 20% | -0.31 | unsteady |
| gaps/g11_base64 | 17% / 40% | -0.49 | unsteady | 21% / 32% | -0.21 | unsteady |
| gaps/g13_revcomp | 8% / 5% | +0.25 | unsteady |  |  | S under 8% in the first pass |
| gaps/g14_deque_window | 14% / 5% | +0.17 | unsteady | 18% / 20% | +0.31 | unsteady |
| scaled/deque_queue |  |  | S under 8% in the first pass | 9% / 3% | -0.07 | unsteady |
| scaled/deque_str |  |  | S under 8% in the first pass | 9% / 25% | -0.56 | unsteady |
| scaled/dispatch |  |  | S under 8% in the first pass | 14% / 7% | -0.08 | unsteady |
| scaled/fibcalls |  |  | S under 8% in the first pass | 8% / 1% | +0.52 | unsteady |
| scaled/mapget |  |  | S under 8% in the first pass | 19% / 4% | +0.23 | unsteady |
| scaled/mapget_hash |  |  | S under 8% in the first pass | 18% / 15% | -0.59 | unsteady |
| scaled/parselong |  |  | S under 8% in the first pass | 28% / 9% | -0.16 | unsteady |
| float/fannkuch_redux |  |  | S under 8% in the first pass | 9% / 22% | +0.19 | unsteady |
| float/spectral_norm |  |  | S under 8% in the first pass | 22% / 44% | -0.17 | unsteady |

One row is `layout-sensitive` on the stack axis (`scaled/counts`, 9% and 12%, correlation +0.66), none on the heap axis, and none is `layout-bound`: a spread of up to 107% (`scaled/sort`, N 41%) did not come back on the same seeds. The axes stay as checks (they are in the `layout.rs` tests and in the harness), the allocator items rely on the code axis, as 9.314 allows. The A/A per axis (the same compiler as A and as B, 12 seeds, 9 runs, five programs, load 24%): the median of B / A lies between 0.982 and 1.016 in all 15 cases (`find` 0.985 code, 0.997 stack, 1.004 heap; `nbody` 0.991, 0.988, 1.006; `sort` 0.998, 1.016, 1.007).

**The `find` cliff (9.54, 9.245).** (1) *Reproduced as two classes.* 12 code seeds, 15 runs per executable, load 32%: seeds 1 to 6 and 10 at 349.5 Mcycles (median of the class), seeds 7, 8, 9, 11 and 12 at 489.9 (+40%, S 44.0%, N 1.8%); in the other passes the same seeds are slow, the groups 7 at 346 and 5 at 479 to 7 at 335 and 5 at 472 (+35%).

(2) *Which function's phase.* `SIQ_LAYOUT_FN` pads named functions by 0 to 3 units of 16 bytes (`--grid F1,F2`: one program, a 4 x 4 table, minimum of 9 or 11 runs per cell, Mcycles; `main`, `List.join[Str]` and `Str.split` are emitted before `Str.find_byte`, `print[Int]` and `Str.is_empty` after it: the offset of its `pmovmskb` moves with padding before the first three and not with the last two). Padding before `Str.find_byte` (rows) against padding before `print[Int]`, a function emitted after it (columns), load 17%:

| padding before `Str.find_byte` / `print[Int]` | 0 | 1 | 2 | 3 |
|---|---|---|---|---|
| 0 | 493.6 | 465.1 | 483.7 | 472.2 |
| 1 | 481.6 | 480.6 | 470.3 | 470.9 |
| 2 | 343.9 | 344.4 | 340.6 | 342.8 |
| 3 | 331.9 | 329.7 | 331.1 | 331.5 |

The class is a function of the row alone: everything emitted after `find_byte` (the callee `print[Int]`, `Str.is_empty`, the runtime and its helpers) can sit in any of the four phases and nothing changes (`Str.find_byte` against `Str.is_empty`: the same, rows 0 and 1 at 470 to 508, rows 2 and 3 at 332 to 364). Padding before `Str.split` (rows) against `Str.find_byte` (columns), load 12%, and the same against `List.join[Str]` (before it) and against `main` (first in the file, load 9%) give tables in which the class is a function of the **sum** of the two paddings, that is of the 64-byte phase of `Str.find_byte` alone: sums 0, 1, 4 and 5 slow, sums 2, 3 and 6 fast (the first of these:

| padding before `Str.split` / `Str.find_byte` | 0 | 1 | 2 | 3 |
|---|---|---|---|---|
| 0 | 470.3 | 468.2 | 352.6 | 331.3 |
| 1 | 470.9 | 342.9 | 329.0 | 464.5 |
| 2 | 340.5 | 332.1 | 465.2 | 467.2 |
| 3 | 330.3 | 476.4 | 466.4 | 339.4 |

two groups of 8 cells, 335.7 and 467.7, +39%). So the phase of the caller (`Str.split`), of `main` and of `List.join[Str]` does not matter, and neither does anything after the function. A second run of the first grid on a busier machine (load 33%, levels 380 to 660 Mcycles) has the same cells slow and fast but for two in the middle. The R13 probes recorded in the Log of 9.245 say the same of the `pmovmskb` of the loop (class follows its 64-byte phase); their second family (a prologue that shifts the heap by 0 to 360 bytes, all fast at the slow code phase) is **not** explained by this: the harness has no switch that reproduces it, and the heap axis of this item (below) does not.

(3) *Not the branch predictor (9.245 b).* `bench/perf/layout/find_period.sq` reads the period of the numbers from the argument: period 97 (the original) 5 seeds at 336 and 7 at 492 (+30%); period 10, every line of the text 28 bytes, the places of the searched byte repeat every 28 bytes, as predictable as it gets: 5 seeds at 405 and 7 at 533 (+28%, S 36%, N 1.0%). The cliff does not collapse with predictable data: the cause is not a predictor entry that two branches share but the front end (op cache, fetch window or decoder).

(4) *Loop headers (9.245 c, 9.54).* `SIQ_LAYOUT_HDR` against the default, same 12 seeds, 15 runs, load 15 to 29%: with every loop header 32-aligned the classes stay (5 seeds at 347 and 7 at 493, +42%); with every header **64-aligned** all seeds are within 413 to 464 Mcycles (S 12.6% in this run, 3.2% in another): the dependence on the phase of the function is gone, at a level (428 median) between the classes because the fill of a 64-byte alignment is executed; with no header alignment (`=1`, nothing executed) the classes stay and **both are faster**: 5 seeds at 325 against 347 and 7 at 453 against 485 (-6 to -7%). That the 64-aligned build of the whole program removes the spread also covers the runtime blocks and static strings that moved with the seed, so it does not by itself say that the loop of `find_byte` is the one; (2) says the function is.

(5) *Data.* The text of `find` is a block of about 0.6 MB: above 64 KiB, so in its own pages (page + 16), at the same address phase in every layout of every seed: its alignment is the same in the fast and the slow binaries and cannot explain the class. `SIQ_HEAP_SEED` moves the small blocks (the pieces `split` makes) and does not change `find`.

(6) *Verdict.* The cliff is a code-phase effect of the SIMD loop of `Str.find_byte`: two of the four 64-byte phases of that function are slow (+35 to 40%), whatever the phase of everything else, and it is not the branch predictor, not the JCC erratum (Zen 3 has none), not the data pattern and not the data alignment. Which resource of the front end (op-cache line, fetch window, loop buffer) is **not established**: that needs the Zen 3 counters (op cache hits, ops from the decoder, instruction-cache misses), and they need a native Linux box (9.245 d); Windows gives cycles only and WSL no counters. No change of the default layout, and none follows: the condition of 9.246 (a spread of 15% or more across phases in a program of `bench/perf` besides `find`) is not met by the table above.

**Executed padding, one number for 9.247.** The 13 one-byte no-ops of `align(16,144)` before the inner loop of `Str.find_byte` run once per 16 bytes searched. `SIQ_LAYOUT_HDR=1` (no alignment, so nothing executed) makes both classes of `find` 6 to 7% faster (above): the only program measured with it, and one that runs the pad more often than most, so this is the upper end and not a general figure.

**P.15, SHA-256 at 12 registers: the patch is not in the repository, so the 0.92x was neither reproduced nor refuted here.** The patch of 9.41 is described in the Log and in P.15 and was reverted; a search of every ref (`git log --all -S cd_safe -- selfhost/src/codegen.sq`) finds no commit that has it, and no stash does. The 12-register compiler would have to be written again, which 9.196 owns (it depends on this harness and on 9.193); the part of the acceptance of 9.192 that names that replay is therefore **not met** and moves there. What the harness says of the baseline: portable SHA-256 (`beat-rust/sha256`, `crypto.use_hardware(false)`, the code of `sha256_compress`) is **layout-stable**: S 2.1% (N 1.3%) in a quiet 15-run pass (236.8 to 241.8 Mcycles over 12 seeds), 1.6% and 4.0% in two more passes, 9% in a fourth that did not come back on the same seeds (and 17.8% with N 7.3% in the first, a load burst); so a median shift of 8% is about four times the spread of the code layout, and if the 12-register compiler gives it, it is the code and not the layout. The two losses P.15 blamed on layout have a spread of their own that is as large as the loss: `float/fannkuch_redux` S 6.4% in the quiet pass (N 2.2%, 9 distinct binaries; two seeds 4 to 5% above the rest) and `float/spectral_norm` S 4.2% (N 3.1%); a change of 4% in either cannot be told from layout with 12 seeds, which fits P.15's reading (the loop headers moved) and is not a proof of it.

**Not done.** (a) The 12-register replay (above). (b) The Zen 3 counters of 9.245 d: no native Linux box. (c) Padding of loop headers by the seed: it would add executed no-ops, the thing 9.192 promises not to do; headers are only swept by `SIQ_LAYOUT_HDR`. (d) Instructions retired. (e) macOS and the AArch64 targets: the switches are refused there; the tests ran on Windows and on Linux x86-64 (WSL), the Mac was not used. (f) The `unsteady` rows need a quiet machine: `python bench/perf/layout.py --suite scaled,float,gaps,beat-rust --runs 11 --per-seed --md a.md` twice and `--agree a.md b.md` settles them. (g) Large blocks (over 64 KiB) are not moved by `SIQ_HEAP_SEED`. (h) 9.246 and a layout policy: not started, its condition is not met.


### 9.383: block-compressed textures, `std.texc` and `gpu.Format.Bc1`, `Bc5`, `Bc7` (C43; 2026-12-12)

**Memory.** An 8192 by 1536 atlas is 50,331,648 bytes as `Rgba8`; the blocks are 12,582,912 bytes as BC7 (25 percent: 1 byte a texel) and as BC5 (two channels), 6,291,456 bytes as BC1 (12.5 percent); a mip chain adds a third. The game's 250 MB of `Rgba8` atlases are about 63 MB in BC7.

**Encode time** on this machine (24 logical cores, Windows, the code of `compiler/std/texc.sq` built natively; `SIQ_THREADS` unset; the work is cut by rows of blocks, so the bytes are the same for 1, 2, 8 or 24 threads): `texc.bc7` of the 8192 by 1536 atlas, one run each (the mean of three runs of quality 0 was 0.10 to 0.19 s over the five kinds, so the first column is that, a little noisy; the machine was otherwise quiet).

| content | quality 0 (fast) | quality 1 (good) | quality 2 (best) |
|---|---|---|---|
| gradient (0.03 levels a texel) | 0.13 s, 52.9 dB | 0.48 s, 55.5 | 0.53 s, 55.5 |
| soft noise (three octaves) | 0.17 s, 42.9 | 2.4 s, 45.3 | 13.9 s, 46.1 |
| flat shapes, hard edges | 0.12 s, 49.5 | 1.3 s, 64.5 | 1.2 s, 64.5 |
| sprites with alpha | 0.13 s, 52.2 | 0.32 s, 53.6 | 0.56 s, 53.6 |
| white noise in every channel | 0.18 s, 15.1 | 2.6 s, 17.3 | 13.9 s, 19.1 |

PSNR is over all four channels of the decoded blocks against the source. `texc.bc5` of a normal map (x and y, smooth bumps): 0.12 s and 49.2 dB at quality 0, 0.26 s and 50.0 dB at quality 1. `texc.bc1` (RGB over the texels with alpha of 128 or more): 0.03 to 0.08 s and 39.0 (soft noise) to 42.4 dB (gradient, hard edges, sprites 42.3) at quality 0; white noise 13.5 dB. A steep gradient is not a line in colour space: red along x and green along y at 8 levels a texel (`tests/texc`, 32 by 24) is 33 dB at quality 0 and 39 at quality 2, where the atlas gradient (0.03 levels a texel) is 53. Real pictures: the golden images of the repository (`compiler/tests/art/golden`, `compiler/tests/gpu/golden`), BC7 PSNR at quality 0, 1, 2: `village_gouache` 47.2, 50.6, 51.8 dB; `village_pixel` 43.8, 49.5, 52.6; `light_gouache` 44.6, 47.6, 48.9; `walk_gouache` 41.6, 44.4, 47.3; `bake_forge_gouache` 44.5, 47.3, 48.8; `glyph_atlas` 43.7, 45.5, 46.4; `text_canvas` 40.2, 44.5, 47.1; `cube` 38.0, 46.8, 49.2; `forge` 40.0, 44.7, 47.7; `crowd` (a dark, noisy render) 30.0, 37.0, 41.3; BC1 at quality 1 (RGB) 28 to 40 dB. So the fast encode is under a second by a factor of five to ten, and at 40 dB and over on gradients, hard edges, sprites and normals, and on soft noise (42.9). White noise in all channels, the worst case for any 4:1 block format, cannot reach it (15 to 19 dB); a photograph lies between soft noise and that.

**One thread**, 1024 by 1024 soft noise: quality 0 about 2.7 microseconds a block (11 ms for 4,096 blocks), quality 1 about 55 microseconds, quality 2 about 300. What made it so: no allocation per block (a scratch of 500 integers and 40 floats a row of blocks), the principal axis and the sums unrolled over the four channels, the weights of an index size copied into the scratch, the ranking of the 64 partitions by sums of the subset (one pass of 16 texels each) instead of a function call a texel (the first version took 170 microseconds a block at quality 1, 60 of them in reading a constant list), 8 bits at a time in the bit writer instead of one. The profile at quality 1 is now spread: index assignment 19 percent, endpoint quantisation 17, state copies 10, the least-squares round 9.

**Decoders and chains.** `texc.decode_bc7` of the atlas takes 2.6 s on one thread (about 3.3 microseconds a block: it is for tests and `gpu.soft`, not for a frame; it is not tuned). `texc.mips_bc7` of the atlas with 4 levels (the box filter on all the cores, then each level encoded at quality 0) 0.64 s. On the card BC7 decodes bit for bit as `texc` does on 1,152 random blocks of every mode and every partition; BC1 differs by at most 5 and BC5 by at most 7 of 255 where the GTX 1050 Ti's rounding of the interpolated colours differs (Mesa's llvmpipe on Linux: 1 and 2; BC7 on it gives the same bytes as the card and the decoder, CRC-32 1941128240 on all three).

**The card.** The blocks go through the same staging path as any image (`write_image`, 12.6 MiB for the atlas). `create_image` of a compressed image fills it with zero blocks (a copy from a zeroed staging buffer, one submission) since `vkCmdClearColorImage` is not allowed on a compressed image.

### 9.247, 9.246 and 9.54 rest: loop headers are aligned to 16 bytes and padded with long no-ops (2026-12-12)

**The cost.** `align(16, 144)` before a loop header filled up to 15 bytes with one-byte no-ops (`0x90`). When the header is reached by falling through, every one of them runs, once per entry to the loop and, for a loop that is entered often (the inner loop of a nest, `Str.find_byte`), that is the cost of 9.54: `SIQ_LAYOUT_HDR=1` (no alignment, so no padding) made both classes of `find` 6 to 7 percent faster. In the 29 MB image of the compiler 5,390 places carry a pad of 2 to 15 bytes: 44,326 or more bytes of one-byte no-ops, which are 7,692 instructions as long no-ops of at most 8 bytes.

**What changed** (`x64.sq`, `codegen.sq`). `align(n, NOP_RUN)` fills the gap with the no-ops the processor makers recommend (`66 90`, `0F 1F 00`, `0F 1F 40 00`, `0F 1F 44 00 00`, `66 0F 1F 44 00 00`, `0F 1F 80 00 00 00 00`, `0F 1F 84 00 00 00 00 00`; a gap of more than 8 bytes is 8 and the rest), one instruction instead of up to 15; the loop headers use it. The size of the code and every address in it are the same as before, so the layout classes (the 64-byte phase that decides `find`) are the same too; only the bytes of the fill are other ones. Gaps of other kinds (`int3` after a jump, the padding of `SIQ_LAYOUT_SEED`) and the AArch64 and RISC-V fills (word no-ops) are as they were. The hidden switch `SIQ_LAYOUT_HDR` now reads 1 (none), 2 (the default: 16 with long no-ops), 3 and 4 (32 and 64 with long no-ops), 16, 32 and 64 (that alignment with one-byte no-ops, as the default was).

**Measurement.** `bench/perf/layout.py`, one compiler on both sides, B built with `SIQ_LAYOUT_HDR=V` against A with the default of before, the same 8 code layouts for both, 97 programs of `scaled`, `float`, `gaps`, `beat-rust` and `perf` (14 of them print a time and the harness leaves them out), minimum of 5 runs (3 for V=2 and V=4 at the end), cycles. The machine was shared with other builds and tests all the time (the same program differs by up to 2 times between passes), so most rows of a pass are labelled layout-bound by the noise alone; the figures below are the rows the harness gives a verdict (interval and range on one side of 1.0) and the median ratio of the rest.

| B | geometric mean of B / A over the rows that are not layout-bound | B faster (and likely) | B slower (and likely) | the rows that matter |
|---|---|---|---|---|
| 1 (none) | 0.994 (55 rows) | 4 (7) | 0 (1) | `float/nbody` 0.938 (0.929 to 0.945); `find` and `loops` move their cliffs: `loops` 669 against 517 Mcycles on 3 of 8 layouts (+29 percent) |
| 2 (16, long no-ops) | 0.997 (48 rows) | 3 (5) | 0 (2: +0.1 and +0.6 percent) | `float/nbody` 0.947 (0.937 to 0.954), `find` 0.936 (0.925 to 0.941), `mapget_hash` 0.987, `parselong` 0.993 |
| 32 (one-byte) | 1.008 (35 rows) | 0 (3) | 1 (3) | `fannkuch_redux` +5.2 percent, `hdr_phash` +5.1, `g10_fannkuch` +4.1; `find` spread 62 percent |
| 64 (one-byte) | 1.009 (45 rows) | 1 (3) | 3 (6) | `g08_nbody` +12, `float/nbody` +18, `scaled/set` +28 (under load), `find` spread 7.6 percent |

**The cliff of `find` is not the executed fill.** With the default, `find` is 330 Mcycles on 6 of 8 layouts and 460 on 2 (seeds 7 and 8, +40 percent). With 2 the same seeds are slow, all 8 layouts are 6 percent faster (the no-ops are gone, the addresses are the same). With 1 the slow class moves to the seeds 1, 6, 7 and 8. With 64 (one-byte) the spread falls to 7.6 percent and the median rises. 64 with long no-ops (4), measured on twelve programs in two runs of 8 layouts against 2: `float/nbody` 1.047 and 1.047 (1.040 to 1.056), `scaled/set` 1.027, the spread of `find` 14 to 32 percent against 43 to 75 percent (a smaller one, not removed) with the same median, no other change; code 0.5 percent larger (the compiler's image 29,128,704 to 29,273,600 bytes; 32 with long no-ops 29,178,880).

**Policy.** 16 bytes with long no-ops for every loop header the code generator aligns. The acceptance of 9.246 (the spread of `find` under 10 percent without a median change above 2 percent elsewhere, code under 1 percent larger) is not met by any variant: the ones that remove the spread (64) cost 4.7 to 18 percent on the float kernels, and no change of the default removes a cliff, so 9.246 closes with these numbers. Not tried, and not meant to be: the alignment of small hot loops only (it needs the loop depth and the length of the body in the code generator; the data says the cost of alignment is in the float kernels, which are small hot loops), the prefix padding of branches (Intel only), and the Zen 3 counters (no native Linux box).

**Controls.** The executables of 5 of the 194 programs of `corpus/`, `bench/` and `examples/` that build are byte for byte the same with the compiler before and after (the others have a loop header with a gap of 2 or more bytes); the output of each of the 83 programs of the 97 that print no time is the same on every layout; the Siqod compiler built with both fills is 29,128,704 bytes in both. `compiler/tests/layout.rs`: the build with the switch 2 is the default build, 16 is the same size with other bytes, 4, 64 and 1 are other builds and print the same.

### 9.324: counted loops of a few constant passes are written out, and small lists of scalars live in registers (2026-12-12)

The n-body kernel of `bench/perf/gaps/g08_nbody.sq` (`for i in 0..5 { for j in (i + 1)..5 { ... } }` over six `List[Float]` of length 5) was 14 `index` and 6 `List.set` per pair in a loop nest; `rustc -O` writes the ten pairs out and keeps the arrays in registers. Compiler before: `main` of 2026-12-12 (`b8bb4641`); after: the same tree with the changes below. Windows x86-64, a shared machine.

**Step 1, measured first.** Writing the loops out alone does nothing for this program: after it the dump has 632 `index` and `List.set` where it had 310; the indexes are constants, but a `List` is a heap object and the forwarding of loads and stores that exists is for `Array`s and structs, not for lists. So the item needs two things: the loops written out and the lists taken apart.

**`unroll` (`selfhost/src/opt.sq`, in the loop group of the passes, after `sroa`; `--opt=...,nounroll` turns it off).** A loop is written out when: its index is a header parameter of type `Int` that starts at a constant (the jump of the block that enters), changes by a constant on every edge that goes back (`i + 1`, `i - 2`) and is compared with a constant at the header (`<`, `<=`, `>`, `>=`, `!=`); the header is the only way out (no `break` to another block; a `return` or a trap in the body is no way out of the loop); the passes are 8 at most (`UNROLL_TRIPS`) and the loop has `passes x instructions` at most 1,200 (`UNROLL_SIZE`); the function stays under 3,000 instructions (`UNROLL_FUNC`); the body only computes (`compute_loop`: arithmetic, fields, tuples, `index`, `len`, `List.set`, a list written out, `math`, `Float` and `Int` builtins; no call, no text, no allocation) and every loop inside it is a counted one too, whose bound is a constant or a constant away from the index of a loop round it (`inner_loops_follow`: the triangular nest). Then the whole loop (header, body, the inner loops) is copied once for each pass: the header of a copy goes straight to the body of the same copy, the edges back go to the header of the next copy, the last copy has only the header and leaves the loop, the block that entered the loop enters the first copy and what the header computed and the code after the loop uses is the last copy's. A copy is the instructions as they were, so each check and each trap stays where it was and in its order (every overflow check, the bounds checks, the calls and prints of the body); only the count of passes has to be right, and it is found by running the test of the loop on the constants (a loop of 0 passes is written out as its test). Several loops of a function that share no block are written out in one round; inner loops first, so the triangular nest `for j in (i + 1)..5` becomes constant when the loop round it has been written out, a round later. `fold`, `params` and `branch` do the rest (the index is a constant in each copy).

**`list_sroa`.** A list written out (`builtin list(a, b, ...)`, at most 8 scalars) that is only read with `index` at a constant in range, changed with `List.set` at a constant in range, measured with `len`, dropped, and passed on as an argument of a jump to a block parameter of the same kind (every edge that reaches the parameter brings such a list) is its elements: the block parameter becomes one parameter for each element, `List.set` makes a new list of the same elements with one replaced, `index` is the element, `len` the number, the drops are gone. Any other use (a call, a store in a struct, a non-constant index, an index out of range, `push`, a `dup`) keeps the list, and so the lists it is made from and the ones it makes (a fixed point over the uses). The values of the versions of a list are exactly what the elements held, so no order of reads and writes is lost. `lit_list` is the read-only case that is not a block parameter (`len` and `index` at constants of a literal list that nothing else uses; its length folds even when an `index` with another index remains).

**Rounds.** A function that `unroll`, `list_sroa` or `lit_list` changed gets twice the 16 rounds of the optimizer, and the second stage (the loop versioning) now also runs when the first did not settle: the long `main` of `compiler/tests/lib/compound_once.sq` needs 19 rounds and had only finished through the second stage, which the unrolling made unnecessary (a loop less to version), so `--opt-again` changed the program (`the_optimizer_converges` failed).

**What was tried and rejected.** (a) Every counted loop of at most 8 passes (the first version): the 6 passes of the radix sort `List.int_order` round its loops over the list were written out (647 more lines of SIR for the same work; `beat-rust/lines` +3.1 percent in two passes of the harness, B / A 1.031 (1.013 to 1.041) and 1.029 (1.015 to 1.037)), hence the rule about the loops inside; the loop of 8 passes that builds a word of 8 letters in the same program (`w = w + "{Char.from_code(..)}"`, 4,096 times, no hot code) cost the same program 2.9 percent more after that, in 11 of 12 layouts (A, B and B without `unroll` built with the same 12 layouts of `SIQ_LAYOUT_SEED`, the minimum of 5 runs: B / A 1.029, without `unroll` 1.008), hence the rule about calls and text: such a loop is the same calls again, in more code. (b) Writing the loops out and keeping the lists as objects: no gain (step 1).

**Numbers** (`bench/perf/layout.py`, A the compiler before, B the compiler after with `SIQ_LAYOUT_HDR=16` so that the fill of the loop headers (9.247) is the old one, 8 code layouts, 5 runs, cycles, pinned; the median over the layouts of B / A with its 95 percent bootstrap interval over the layouts; three passes, the machine shared with tests and fuzzers all the time):

| program | A (Mcycles) | B | B / A | interval | verdict |
|---|---|---|---|---|---|
| `gaps/g08_nbody`, pass 1 (all 97 programs) | 2484 | 1527 | 0.611 | 0.611 to 0.616 | B faster |
| `gaps/g08_nbody`, pass 2 | 1525 | 942.1 | 0.620 | 0.613 to 0.622 | B faster |
| `gaps/g08_nbody`, pass 3 | 1528 | 943.6 | 0.619 | 0.611 to 0.623 | B faster |

The ratio of `g08_nbody` to the Rust twin (`bench/perf/gaps/run.py`, 15 interleaved rounds, minima of the wall time): 466.1 ms against 204.0 (2.29) before, 380.2 ms against 226.0 (1.68) after; the asked 1.5 is not reached. The main loop of the step has no `List.set` and no `index` left and carries 30 floats round the loop. Of the 97 programs 14 print a time and cannot be compared in the harness (they were timed whole, interleaved, 21 rounds: `art` 0.984, `crypto_speed` 0.968, `gfx` 0.953, `sdf` 1.008, `matmul_f32` 1.020, `heap` 1.005, `buf` 0.987, `zstd` 1.014 as the minimum B / A; `cbor` and `buf_nested` 1.012 to 1.015 in the repeat; `slotmap` 1.10 to 1.13 on one layout and 1.18, 1.00, 0.94, 0.94, 1.13, 1.15 on six layouts, a program whose time is the copy of a 200,000-element list: the only function that differs is the sort `List.int_order`). The other rows have no verdict that B is slower in the first pass (the geometric mean of B / A over the 33 that are not layout-bound, without `g08_nbody` and `flat`, is 0.996; over all 71 rows with more than 25 Mcycles 0.998; the pass found 38 rows layout-bound by the noise alone); `float/nbody` (a list of structs, other code) 0.978 (0.937 to 1.065), 0.999 and 1.003 in the next two passes: no change.

**Controls.** Of the 198 programs of `corpus/`, `bench/` and `examples/` that have a `main`, 4 do not build with either compiler, 137 are byte for byte the same with both (the fill of the loop headers as before: `SIQ_LAYOUT_HDR=16`) and 57 differ (constant loops of the standard library, written out where it is used). The Siqod compiler built from `selfhost/` by the compiler after is 28,950,016 bytes against 28,935,168 (+0.05 percent; +0.7 percent with the first version of the rule) and compiles `selfhost/` in the same time as the one built by the compiler before (min of 3: 19.0 against 19.8 s with the first version of the rule; the machine was shared and a build took 19 to 42 s, so 2 percent is not what this can tell). Tests: `compiler/tests/fusion/unroll.sq` (tri, down, skips, early return, `<=`, a triple nest, floats in lists of 5 as the kernel, a `U8` that wraps, text, then an overflow in the middle of an unrolled loop: the recorded output is the interpreter without the optimizer's; every back end, with and without the optimizer, `nounroll`, `--check-leaks --verify`, `--flat-lists`, wasm); `compiler/tests/opt.rs` `a_loop_of_a_constant_few_passes_is_written_out` (written out: 5 passes, a triangular nest; kept: 9 passes, a variable count, a loop with a `break`, 6 passes round a loop over a list; `nounroll` keeps all); `fuzz/feat6.py` `b_unroll` (ten shapes: `for`, `while`, counting down, triangular, nested, `break`, `continue`, lists read, changed and carried by loops that may run past the end of the list, prints in the loop so the order of effect and trap is seen); a compiler whose trip count reads `<` as `<=` is found by it in 146 of 200 seeds. `float_arithmetic_leaves_are_inlined_up_to_forty_instructions` kept its `floop` as a loop with a test that is not a count (it was a count of 3 and is now written out, so inlined).

**Left.** The unrolling by 2 or 4 of loops with a count that is not constant (with a remainder) is not done. The 1.5 of `g08_nbody` is not reached (1.68): the main loop has no list left and carries 30 floats round it, and the machine has 16 `xmm` registers; the spills were not looked at further.

### 9.322 rest: `flat_map` is a stage of `fuse` (2026-12-12)

The rest of 9.322: `xs.flat_map(|x| [x, x + r]).filter(..).sum()` (class 5 `flat` of `bench/beat-rust/pipe.sq`, 5.04 times the better Rust twin before, 2.0 asked). Compiler before: `main` of 2026-12-12 (`b8bb4641`); after: the same tree with the change below and the one of 9.324 (`unroll`, `lit_list`). Windows x86-64, a shared machine.

**Cause, as the dump showed it.** The inlined `List.flat_map` is a loop with an inner loop over the list the closure returned (`builtin list(v1, v2)`): one heap object for each element of the source, 1,000,000 a run, which are made, read twice and dropped. The inner loop's `len` folds to 2 after the inlining, and then the loop is a constant one.

**What changed** (`selfhost/src/opt.sq`). Two things, in this order of use. (1) `lit_list` (see 9.324) turns `len` of such a list into the constant and the loop into one that `unroll` writes out, whereupon every `index` is at a constant, forwarded to the element and the list is dropped: with this alone `List.flat_map` is two `List.push` for each element, about 610 ms to 440 ms. (2) `flat_map` is a stage of `fuse` (kind 7 of `Stage`): its closure must be arithmetic on scalars and return, in its only block, a list written out of scalars (`returns_literal`), the chain before it may be `map`, `filter` and other `flat_map`, the chain after it any stage that the fusion knows (`map`, `filter`, `sum`, `count`, `fold`, `any`, `all`, a list at the end, another `flat_map`). `build_fused` calls the closure, makes a loop over the list it returned (`len` and `index` of the list, `drop` of it on the way out), runs the later stages in that loop and lets them go on to the next element of it (`back` and `bidx` are where a stage jumps: the loop over the source or the loop over the list), and `any` and `all` drop the lists that are open when they return early. `fuse_order_ok` and `closure_traps` see the closure like any other (a list written out is no trap). The inliner, `lit_list` and `unroll` then take the list away: the fused function of `flat` has the closure's two values and the later stages, twice, in one loop, and no list.

**Numbers** (`bench/beat-rust/run.py --classes 5`, 15 interleaved rounds, minima; the ratio is Siqod to the better of the two usual Rust twins, `pipe.rs` and `pipe_tuned.rs`):

| row | ms before | ms after | ratio before | ratio after | hand-fused `pipe_x.sq` ms, before and after |
|---|---|---|---|---|---|
| `chain` | 35.3 | 46.7 | 1.53 | 1.51 | 36.3 and 40.0 |
| `maps` | 28.8 | 30.6 | 1.27 | 1.16 | 31.6 and 32.9 |
| `flat` | 655.5 | 183.5 | 5.04 | 1.44 | 182.2 and 181.3 |

(`chain` and `maps` have no `flat_map` and no constant loop, so the 10 ms of `chain` is the machine: those rows were marked noisy; `layout.py`, 8 layouts, 5 runs: `chain` 0.994 (0.983 to 1.009), `maps` 1.011: no change.) `flat` by `layout.py`: 2351 Mcycles before, 602 after, B / A 0.264 (0.253 to 0.282), B faster; five later passes 0.265 to 0.288 (0.272 (0.268 to 0.277) in the last). The library `flat` is as fast as the version written by hand (183.5 against 181.3 ms), and no list is made for the elements: 1,000,000 allocations less a run.

**Tests.** `compiler/tests/fusion/flat.sq` (flat_map, filter, sum; three elements with a `map` before and after; a list at the end with a filter before; `count`, `fold`, `any`, `all` after a `flat_map`, with the lists open when `any` returns; floats with a captured float; two `flat_map`s in a chain; an empty source; chains in a loop) and `trap_flat.sq` (the overflow of a stage after a `flat_map`: the same trap and the same line before it): the recorded output of the interpreter without the optimizer, on the interpreter and on native code with and without the optimizer, `nofuse`, `nounroll`, `--check-leaks --verify`, `--flat-lists` on 1 and 2 threads and wasm; the count of fused functions of `flat.sq` is 10, of `trap_flat.sq` 1. `fuzz/feat6.py` `b_pipe` makes `flat_map` stages (one to three elements, the arithmetic of the other stages). Where not fused: the closure of `Str`, struct or call elements, or one that does anything but arithmetic and a list written out keep their list.

### 9.209: where the last factor of two of the matrix product goes (2026-12-12)

**Question.** The experiment of 9.209 to 9.216 left the packed 4 x 4 tile of `F64x2` accumulators at 1.9x (512) and 2.1x (1024) of Rust `-O`. Is the rest the bounds tests, the registers, or the vector arithmetic itself? No compiler change; `bench/perf/float/matmul_f64_tile.sq` has the variants (`plain`, `vec`, `tile`, `tileb`, `packed` and the two four-accumulator tiles `p42`, `p24`; `check` compares each with the scalar loop on `bits()`: all equal) and `matmul_f64_tile.rs` the Rust twin: the same packed tile with `core::arch::x86_64` SSE2 (`_mm_mul_pd`, `_mm_add_pd`, no FMA, no target feature) and the plain loop.

**Measured** (Windows x86-64, AMD Ryzen 9 5900X, one pinned core, the cycles the process used (`QueryProcessCycleTime`, Mcycles), four layouts of the code (`SIQ_LAYOUT_SEED`) of each Siqod build, minima of 5 runs, medians over the layouts; the machine was shared and about 9 percent used; the figures of one run repeat within 2 percent, a second session gave 186 where the first gave 184):

| n | variant | checked | unchecked (`SIQ_BENCH_UNCHECKED=both`) | Rust SSE2 tile | Rust plain loop |
|---|---|---|---|---|---|
| 512 | plain | 316 | 317 | | 98 (checked / Rust 3.2) |
| 512 | vec (`F64x2` over `j`) | 451 | 424 | | |
| 512 | tile 4 x 4 | 239 | 228 | 59 | |
| 512 | tile, k blocks of 128 | 225 | 203 | 58 | |
| 512 | packed | 184 | 172 | 57 (checked / tile 3.2) | 98 (checked / Rust 1.88) |
| 1024 | plain | 2485 | 2499 | | 700 (3.55) |
| 1024 | tile | 1842 | 1819 | 346 | |
| 1024 | packed | 1391 | 1313 | 345 (4.03) | 700 (1.99) |

The Rust figure the experiment's ratios used is the plain loop (the compiler vectorises it by itself): the packed tile is 1.9x and 2.0x of it, and 3.2x and 4.0x of the same tile written in intrinsics. The tests are not the factor: removing every bounds and overflow test gives 0.92 to 0.96 (packed, 512 and 1024; the layout harness over 8 layouts, B / A 0.964 with an interval of 0.896 to 0.998 at 512 and 0.936 with 0.916 to 0.954 at 1024, both `layout-bound` and measured while the machine was busier than the table above) and nothing for the scalar loop (1.00, 1.01; that loop moves 22 percent with the layout alone).

**Instructions** (x86-64 Linux build with `-g`, `objdump`, the loop of 8 `mulpd` and 8 `addpd` that runs: `gdb` counted its entries at 16,384 for n = 64; the Windows code is the same generator): one step of `k` of the packed tile is 127 instructions checked, 115 with the tests left out, against 28 in the Rust loop (2 vector loads, 4 `movddup`, 16 arithmetic, 3 `movapd`, add, compare, branch). The 127: 16 arithmetic; 6 loads of the panels (2 vector, 4 `movsd`) and 4 `pshufd` for the splats; 50 `movaps` register copies (every `mulpd` and `addpd` is a two-address operation made from a copy in and a copy out: `movaps xmm0,a; movaps xmm1,b; mulpd xmm0,xmm1; movaps t,xmm0`, and the eight accumulators are moved into place again at the back edge); 16 stores and loads of the accumulators to and from the stack (the allocator keeps none of the eight in a register across the loop: 12 of the 16 `xmm` registers are named in the loop, `xmm6` and `xmm13` to `xmm15` are not, and `xmm0` and `xmm1` are the operands of every operation); 12 tests (5 `jo`, 5 `jae`, 2 `ja`); 8 `cmp`, 2 `lea`, 6 `add`, 6 `mov` of index arithmetic; one branch. The time follows the count: -9 percent instructions, -8 percent time; a step is 127 instructions in 22 cycles (reference cycles, so the rate is not an instructions-per-core-cycle figure), a loop that is limited by issue and not by the dependent adds.

**What the other tiles say.** The tiles of four accumulators (`p42` 4 x 2 and `p24` 2 x 4 of `F64x2`) are slower per product than the tile of eight (249 and 231 against 184 at 512): fewer accumulators do not remove the cost, which is in the copies and the splats, not only in the spill. The loop over `j` with `F64x2` (`vec`) is slower than the scalar loop even with no tests (424 against 317): the arithmetic itself goes through the same copies, a splat per iteration and a store forward, so two lanes do not pay by themselves.

**Where each item stands.** 9.211 (the library kernel) is on the path and enough for its target: the packed tile is 1.88x and 1.99x of the Rust plain loop; the gap to the intrinsic tile (3.2x, 4.0x) is not the library's to close. 9.212 (vector accesses in the versioning) is not on the path of the tile: the tests are 12 of 127 instructions and 4 to 8 percent of the time; it matters for 9.213 only as a correctness condition. 9.213 (two-wide loops without a source change) would not pay yet: the two-wide loop over `j` is slower than the scalar loop with the tests already gone, so the work is below it. 9.45 (scalar replacement and unroll-and-jam) is not on the path either: the tile is already written out and its accumulators are variables; the cost is in the register allocation and the two-address lowering of vector code (9.42, P.15): the 66 copies and spills of 127 instructions are the factor, and halving them would put the packed tile at about 1.0 to 1.2x of the Rust plain loop if the time stays proportional to the count (inferred from the one counterfactual above, not measured).

### 9.211: `F64x2.matmul` and `F64x2.matmul_acc`, the matrix product in the library (2026-12-12)

**What.** `compiler/std/simd.sq`, `impl F64x2` (the vector types are the only part of the library a program names without importing, and the pinned seed compiles no free function of that file): `matmul_acc(a, b, mut c, m, k, n)` adds the row-major product of `a` (m x k) and `b` (k x n) to `c` (m x n), `matmul(a, b, m, k, n)` returns it as a new list, `matmul_scalar` is the plain triple loop, `matmul_blocked(.., kb)` is `matmul_acc` with another block size (the bits do not depend on it; a test needs it to reach a partial block with a small shape). The kernel is the one of 9.209 with its edges: a 4 x 4 tile of eight `F64x2` accumulators loaded from `c`, summed over `k` in order and stored once; the `k` range cut into blocks of 128 with `c` reloaded per block (so each element is the left fold over `k` of the plain loop; the usual BLIS zeroing of the accumulators per block would regroup the sum and is not used); the A panels packed once per block and the B panel per column strip; the rows past the last full tile row and the columns past the last full tile column by the scalar loop; no fused multiply-add. A list shorter than the shape, a side under 4 (no tile) or over 2^20 (the index arithmetic could overflow), or `kb` under 1 run `matmul_scalar` itself, before anything is written, so the trap and the lists it leaves are the loop's; inside the vector path every index is proved in range by those tests. Native (tested on x86-64 only; the arm64 and macOS legs are not run here) and the interpreter; a program that names it does not build for WebAssembly (`E0218`, as for every vector type): the choice of the scalar loop by target waits for the mechanism of 5.6d4a and 9.151.

**Proof.** The 9.210 corpus (`compiler/tests/vector_equal.rs`) runs `matmul_acc` with `kb` of 128, 1, 3 and 7 and `matmul_scalar` on every shape (1x1x1 to 129x257x513, partial blocks of 257 = 2 x 128 + 1, edges of 1 to 3 rows and columns) and three kinds of data (mixed signs and magnitudes, signed zeros, infinities, NaNs and subnormals, integers) with a non-zero `c`: bit-equal to the loop on `bits()`, on the interpreter and native; `matmul` equals `matmul_acc` into zeros and row `i` of `matmul(a, b)` equals `matmul` of row `i` of `a` alone; with `a`, `b` or `c` short by 1 to 9 elements or whole, the trap text is the loop's; the reassociated kernel that sums `k` in two halves is still caught.

**Speed** (Windows x86-64, AMD Ryzen 9 5900X, one pinned core, process cycles, 8 layouts of the code, minima of 7 runs, medians over the layouts with a 95% bootstrap interval; shared machine, the layouts agree within 1 percent for the library and the loop of Rust and the Siqod loop moves 17 to 18 percent with them; `bench/perf/float/matmul_f64_tile.sq lib N`, Rust `-O` twin `matmul_f64_tile.rs plain N`):

| n | Siqod loop / Rust loop | library / Rust loop | library / Siqod loop |
|---|---|---|---|
| 512 | 3.20 (3.20 to 3.45) | 1.858 (1.855 to 1.862) | 0.580 (0.540 to 0.583) |
| 1024 | 3.58 (3.57 to 4.16) | 2.015 (2.008 to 2.017) | 0.563 (0.483 to 0.566) |

Targets of 9.211 (at most 2.0x at 512 and 2.2x at 1024): met. The experiment's 1.9x and 2.1x are reproduced through the library function (the copies of packing and the calls per tile cost nothing visible). Not reached, and not the library's: 1.5x or less; 9.209 shows the loop of the tile is 127 instructions a step against 28 in the Rust one (copies of vector registers and the accumulators on the stack), which needs the code generator. `bench/beat-rust` class 8 has a row `matmul_f64_lib` (the same product through `F64x2.matmul_acc`, twins as for `matmul_f64`) and `bench/perf/float/matmul_f64_lib.sq` the float-suite twin.

### 9.197, 9.422 and 9.421: the two censuses of spilled values, vectors made in their own registers, and the hulls of loops (2026-12-12)

Windows x86-64 (Ryzen 9 5900X, one pinned core, process cycles, layout seeds of 9.192), the code read from Linux builds with `-g` (`objdump` in WSL). The machine was shared with other builds and test runs during every measurement below: the intervals say how much the layouts and the load moved a figure, not how quiet the machine was.

**9.197, the two censuses (the gates are not met, nothing was built from them).** (a) Rematerialisation: the compiler was built with a dump of `allocate` (value, location, kind of definition) and run with `--verify-regs` over `crypto_speed.sq` (the hot kernels are in `std.crypto`); of the values that live in the frame, none is made by a constant, a string or table address, a frame address or an address plus a constant: `sha256_compress` 93 of 2,291 values in the frame (41 integer operations, 34 `wrap_add`, 17 block parameters, 1 list element), `sha512_compress` 117 of 3,025 (99 `wrap_add`, 17 parameters, 1 element), `b2_compress` 192 (100 rotates, 70 `wrap_add`, 20 elements, 2 other), `chacha_block` 37 of 233 (15 parameters, 9 rotates, 7 elements, 5 `wrap_add`, 1 operation), `poly1305` 25 of 321 (14 operations, 9 parameters, 2 other). The elements are loads from a list at a variable index, which Briggs, Cooper and Torczon do not count as rematerialisable, and an integer constant has no interval. Gate (a), 20 percent in two functions: 0 percent in all five. (b) Memory operand on the left: in the same Linux build the compiler already folds a slot into the operation (`xor rbx,[rbp-0x308]`); the pairs `mov r,[slot]` then a commutative `add`, `and`, `or`, `xor` or `imul` into another register, with `r` dead after it, are 0 of 3,595 instructions in `sha256_compress` (171 loads from the frame), 0 of 4,885 in `sha512_compress` (578), 0 of 831 in `chacha_block` (62), 0 of 2,339 in `b2_compress` (177) and 24 of 943 in `poly1305` (79 loads), 2.5 percent. Gate (b), 3 percent of one kernel: not met (poly1305 is the nearest). 9.197 is closed with this table.

**Where the 50 register copies of the packed tile came from (9.209 left them open).** All 50 are the lowering of vector operations: `vector` loaded both operands into xmm0 and xmm1 (`vload`), operated, and copied xmm0 to the result's register (`vstore`): five `movaps` for every product and sum of the eight accumulators (3 for `mul`, 2 for `add`: the accumulator itself was in the frame and came by `movdqu`), two for each of the four splats, one for each of the two loads of `b`: 40 + 8 + 2. None comes from the moves of the block parameters (the accumulators were in the frame, so those moves were the 16 stores and loads) and none from the allocator's choice of registers (no value had a hint for a vector or a float at all: `hints` made them for integers only).

**What changed (9.422).** (1) `vbin` in `codegen.sq`: the vector operation of two operands is computed in the result's own register (`op d, y` after `d = x`), through xmm0 only when the result's register is the second operand's, as `fbin` does for scalars; the operands are not swapped (a NaN lane keeps the payload of the first operand). The splat and the loads write the result's register and the store reads the vector where it is. (2) Hints for floats and vectors: the result of a float `+ - * /` and of a vector two-address operation may take the register of the first operand when it dies there (`HReuse`), a block parameter and its arguments share a register (`HLike`), both for values that do not live across a call. `regcheck.sq` knows the same two rules (the checker would reject a result in the register of the second operand of a `-`; mutants m26 to m29 of `regcheck_mutants.py`). (3) The store of a vector into a list or a buffer is no call for the allocator: its slow path (the list is shared) already ran through `unique`, which clobbers every caller-saved register, so it counted as a call and every vector that lived across a store of a loop went to the frame; the slow path now keeps the registers (`CoCallKeep`, the way `List.setfld` does it), so such a vector keeps its register. Not kept: making xmm15 allocatable (a 12th register, which the packed tile needs for 8 accumulators, 2 loads of `b`, one splat and one product) gave a wrong answer (`examples/platformer/src/light_headless.sq` built with `--no-opt` printed another CRC than every other build), and the reason is in the code: xmm15 is `FSCRATCH`, the temporary of the cycles of parallel moves and of the arguments on the stack (9.145 met it as the register a cycle of 16-byte moves uses); and a block order that visits the successors last to first (the first target of a branch follows the block, the code after a loop follows the loop) made the packed loop worse (79 and 82 instructions a step against 66 to 73): see below.

**Numbers.** The inner step of `k` of the packed 4 x 4 tile (`tile_packed_at`, the loop of the unchecked version, which the guard of the versioning runs): 127 instructions, 50 `movaps`, 16 accesses to the frame before; 73 instructions, 4 `movaps` (the splats, which two products read), 10 accesses to the frame now (the two other versions of the loop in the function are 130 and 141 instructions before and 68 and 78 now). Layout runs, the compiler of this change against the one before it (8 layouts and 5 runs of each unless said, process cycles, the median of the ratio new / old over the layouts with a 95% bootstrap interval, and in the third column the share of the whole machine that other work used when the run started: other builds and test runs went on during all of them). The packed tile at n = 512: 0.637 (0.634 to 0.645), 184.3 to 117.3 Mcycles, 33 percent used; at n = 1,024: 0.609 (0.604 to 0.611), 1,345 to 817.6 Mcycles, 27 percent. Against the Rust figures of the 9.209 table (the plain loop at 98 and 700 Mcycles, taken on another day: an inferred ratio, not a run side by side) that is about 1.2x and 1.17x where the packed tile was 1.88x and 1.99x; the tile of intrinsics (57 and 345) is still 2.0x. Other rows (first round: 6 layouts, 3 runs, 23 to 53 percent used; second round: 8 layouts, 5 runs, 27 to 78 percent): `float/nbody` 0.918 (0.894 to 0.928), then 0.898 (0.847 to 1.160, layout-bound, 51 percent used); `float/spectral_norm` 0.930 (0.914 to 0.941), then 0.749 (0.609 to 0.917, 51 percent); `float/matmul_f64_lib` 0.718 (0.674 to 0.734); `float/matmul_f64` 0.858 (0.801 to 0.956, layout-bound); `float/fannkuch_redux` 1.004 (0.994 to 1.013) and 1.003 (0.977 to 1.014); `gaps/g08_nbody` 0.972 (0.919 to 1.014) and 0.964 (0.955 to 1.025), `g09_spectral_norm` 0.916 (0.869 to 0.973) and 0.937 (0.781 to 0.998), both layout-bound; `g10_fannkuch` 0.996 (0.956 to 1.023), `g07_mandelbrot` 0.993 (0.983 to 1.008), `g06_sieve` 0.998 (0.952 to 1.014); `beat-rust/sha256` 1.004 (0.978 to 1.009), `fib` 1.005 (0.954 to 1.042), `matmul_f64_lib` 0.685 (0.663 to 0.742); `perf/loops` 0.981 (0.953 to 1.042). Rows whose layouts spread by 12 to 68 percent and whose intervals contain 1.0, so that nothing can be said of them on this machine: `beat-rust/dot_f64` 1.030 (0.980 to 1.085) and 0.985 (0.942 to 1.085), `dot_i64` 1.016 and 1.003, `saxpy` 0.954 and 0.957 (0.820 to 1.038), `particles` 1.055 (0.802 to 1.150) and 1.023 (0.867 to 1.373), `gaps/g05_binary_trees` 1.042 (0.972 to 1.068). `perf/sorting` read 1.074 (1.021 to 1.097) although the two executables are the same bytes (the SHA-256 of the files is equal): that is the noise of the run, 7 percent. The harness refuses `crypto_speed`, `lightlike` and `sdf` (they print times, so their output differs between layouts) and `json_parse` (it needs an argument), and `siq bench` refuses the seeds: no figure of them. So no row is slower beyond what two equal executables measure as noise; the packed tile (0.61 to 0.64), the library matmul (0.69 to 0.72), `nbody` and `spectral_norm` (0.90 to 0.93 in the quieter round) are faster, and the rest cannot be told from 1.0 here.

**Why 5 of the 8 accumulators are still in the frame (open, 9.423).** A dump of the intervals of `tile_packed_at` shows it: the loop parameters `c00 .. c31` have the interval from the header to the end of the block that the loop exits to (the 8 stores), because the exit edge of the header reads them (`jump b3(v145, ..)`) and the interval is one range, so each parameter is live all through the body where the new accumulator, made from it at its last read, is live too: 8 old and 8 new values, and the allocator spills the ones that end last. In the order of the blocks as it is (`rpo`, the code after the loop before the body) the 8 parameters of the exit block are inside that range too. A rotated loop (the test at the bottom, so that the exit reads the new values and the parameters die in the body), live ranges with holes (9.191, 9.195) or the exit edge reading copies made in the header would give 12 live vectors, which fits when the 12th register is there: 9.424.

**9.421, the hulls of a function with loops.** `live.hulls` solved bit sets over the values read outside their block whenever a function had a back edge, which is blocks times values over 62 words: the function of `intervals_scale.rs` with its sums in a loop took `codegen: intervals` 7.6, 17.4 and 64.6 ms at 800, 1,600 and 3,200 groups (3.7 for the last doubling, with the loop at the start 3.95 and at the end 2.9; the noise of this machine is about 0.5 on such a ratio). Now a value that is live into the header of a loop (defined before it, with a read that the header reaches going forward, in the loop or after it) is live in every block of that loop, so its hull ends with the last block of the natural loop (`loop_stops`, found backwards from the latches of each header, which also tells a header that does not dominate its latch: then the sets run as before, as they do for a read before its definition and above 8,000,000 steps of work); every other value is live from its definition to its last read. Now (800, 1,600 and 3,200 groups, ms): the sums in the loop 4.2, 8.1 and 18.4 (2.3 for the last doubling), the loop at the start 3.6, 8.2 and 22.1 (2.7), the loop at the end 3.8, 8.1 and 23.4 (2.9), and the function with no loop at all, whose path did not change, 3.5, 7.3 and 25.2 (3.45): the machine scattered by about that much while these were read, so the acceptance (3,200 in under 3 times 1,600) is met with that margin and the figures say a factor of two to three, not four. The intervals are the old ones: a compiler that made both ways and compared them agreed on the 451 programs of `compiler/tests`, `examples`, `bench` and `corpus` for the host and 151 for WebAssembly, and the checker does the same comparison on every build it makes. The first version took only the reads inside the loop and missed a value that a loop does not read but the code after it does (live around the loop, whose body is placed after that code): the comparison found it on `borrowed_loads.sq`, `buf_simd.sq` and others, which is the reason for keeping it as a test (`loop_shapes_have_the_old_intervals_and_the_interpreters_answers`, `lib/loop_live.sq`). `codegen: intervals` of the self-compile of `selfhost/`: 348 and 355 ms before, 382 and 480 ms after, out of 28 to 41 s (the two builds of each were on a machine that other work used differently; about one percent of the build).


### 9.423 and 9.424: the order of the blocks and a twelfth vector register (2026-12-12)

Windows x86-64, code read from Linux builds with `-g` (`objdump` in WSL), the layout harness of 9.192 (6 layouts, 3 runs, process cycles, median of the ratio new / old with the range over layouts). **Cause.** A dump of the order of the blocks: `rpo` visits the first target of a branch first, so the code after a loop comes before its body. In `tile_packed_at` the block with the 8 stores and its 8 parameters was inside the hulls of the 8 loop parameters and the 8 accumulators made from them; those parameters were allocated after the accumulators' starts, found no register, and the interval that ends last was spilled, which is an accumulator. **Change.** `layout_order` in `codegen.sq`: the blocks of a loop follow its header; a block with no parameters and no instructions that only jumps out of a loop follows the block that branches to it (the exit edge reads the loop parameters before the body, so the new accumulator takes the register of the old one); a loop whose code after it reads a value made in the loop directly stays as `rpo` has it. xmm13 replaces xmm15 as the scratch of floats and of the cycles of parallel moves on x86-64 (xmm15 elsewhere), and xmm15 is the twelfth register of the allocator there. **Numbers.** The three copies of the inner loop of `tile_packed_at`: 68, 78 and 73 instructions with 3, 4 and 11 accesses to the frame before; with the order alone 68, 71 and 65 with 2, 3 and 2; with the 12th register 66, 68 and 63 with 0. Rust's loop is 28 instructions: what is left is the bounds tests, the index arithmetic with its overflow tests and the copy of the splat (item 9.437). Times: `float/matmul_f64_tile` 0.855 (0.844 to 0.901, layout-bound), `beat-rust/matmul_f64` 0.841 (0.825 to 0.886), `beat-rust/matmul_f64_lib` 0.801 (0.790 to 0.851), `float/matmul_f64_lib` 0.823 (0.799 to 0.950); `float/nbody` 1.001, `float/spectral_norm` 1.011, `float/fannkuch_redux` 0.977, `gaps/g04_sort_strings` 0.982 (B faster), the rest of `gaps` and `beat-rust` within 0.96 to 1.02 with intervals around 1.0 (`beat-rust/ast` 1.015 (1.000 to 1.050) and `perf/bounds` 1.004 (1.001 to 1.005) are the two the harness marks as slower; `beat-rust/maps`, `dyn12`, `dot_i64` are layout-bound, no verdict). The `perf` programs that print times or need an input file are not comparable by the harness (`OUTPUT DIFFERS between layouts`, exit 101) and were not compared.


### 9.437: the guard and the copy of the packed tile's loop (2026-12-13)

Windows x86-64, code read from Linux builds with `-g` (`objdump` in WSL), the layout harness of 9.192 (6 layouts, 3 runs, process cycles; the machine was 33 to 90 percent used by other work when the runs started). **Measure first.** The 63 instructions of the inner step of `tile_packed_at` (the copy that the guard of the versioning of P.13c runs) were: 16 of bounds tests (a `cmp` and `jae` for each of the three reads of `a` that were still `index`, a `cmp`, `jae`, `lea`, `cmp` and `ja` for each of the two vector loads of `b`), 5 `jo` (the sums `p + 2`, `base + p + 1`, `+ 2`, `+ 3` and the step `p + 4`), 9 `mov` and `add` that make those sums, 4 `movaps` (the copy of each splat for its first product) and 29 that Rust has too (2 vector loads, 4 `movsd`, 4 `pshufd`, 8 `mulpd`, 8 `addpd`, `add`, `cmp`, `jl`). **Cause.** `version_loop` knew only `inv + j`, so of the five reads of `pa` one was `index_unchecked` and the sums of the others stayed `index(pa, (base + p) + k)` with their tests; it did not know `F64x2.load` (every vector access kept its two tests); it assumed a step of 1 for the test before the loop (`n <= len - inv`), which for a step of 4 is the same bound only when `n` is a multiple of the step; and it left the step of the counter a checked sum.

**Change** (`opt.sq`, `version_loop`; the comment above it is the specification). (1) The index of an access is `p`, `inv + p` or `p + inv` plus constants from 0 up (`access_shape`), the step is any constant (the same on every back edge, else 1), `F64x2.load` counts as a read of two elements. (2) One guard for each (list, `inv`) pair with `K`, the end of the highest element read there: `start < n` (else the original loop, which leaves at once), then `inv >= 0`, `inv <= len - K` and `last <= len - K - inv`, with `last = start + ((n - 1 - start) / step) * step` the counter of the last iteration (`n - 1` for a step of 1). Every difference wraps (`Int.wrap_sub`) and none can: `len` is from 0 up and below 2^61, `K` below 2^21, `inv` is tested before it is subtracted. (3) In the copy the reads are made at a displacement of the elements, `index_unchecked.K(xs, x)` and `F64x2.load_unchecked.K(xs, x)` for lists of numbers (codegen: `[list + x*8 + 24 + 8K]`, the interpreter and the checker see the operand `x` itself, so no interval or register rule changed), the sum that remains (`inv + p`) and the step of the counter are `Int.wrap_add` (the counter stays below `last` plus its step), and the sums that only the displacement used are removed (`dce` now drops an unused `wrap_add`, `wrap_sub` or `wrap_mul`). (4) A read in the header of the loop is not touched (the header runs once more with the counter at the end, which the guard does not cover); a list that the loop writes with `F64x2.store` is not followed, so its loads keep their tests. (5) A loop is versioned for the sums of `inv + p` and the reads, not for constants on top of them: the rotation loop of `fannkuch_redux` (`perm[i] = perm[i + 1]`, about two iterations a run) was versioned by the first version of this change and measured 7 percent slower in all 6 layouts, and is left as it was. (6) `arith` (x86-64): a 64-bit addition that cannot overflow (`wrap_add`, or a sum `no_overflow` has proved) whose result is in neither operand's register is one `lea` instead of `mov` and `add`.

**Numbers.** Inner step: 63 instructions before, 42 with the tests and the sums gone, 38 with `lea` for the sums, **34** with the displacements (2 vector loads, 1 `lea` for `base + p`, 4 `movsd`, 4 `pshufd`, 4 `movaps`, 8 `mulpd`, 8 `addpd`, `add`, `cmp`, `jl`): no `jo`, `jae` or `ja`, and no frame access in either loop. Rust's loop is 28; the 6 left are the 4 copies of the splat and the `lea`, and `movsd` and `pshufd` where Rust's `movddup` (SSE3) is one instruction. The copy of a splat cannot be made cheaper with SSE2: a splat read by two products needs one copy, whatever is used to make it (a second `pshufd` is as many instructions as the `movaps`). Times (the compiler of `e729a656` against this one): `float/matmul_f64_tile` 0.725 (0.711 to 0.746) and, in the first run of the same compilers with the rotation loop versioned, 0.718; `float/matmul_f64_lib` 0.733 (layout-bound); `float/matmul_f64` 0.910, `beat-rust/matmul_f64` 1.008 (both layout-bound, 3 distinct binaries of 6); `float/fannkuch_redux` 0.989 (layout-bound; 1.073 with the rotation loop versioned), `float/nbody` 0.997, `float/spectral_norm` 0.975; the other rows of `gaps` (13 programs), `beat-rust` (26) and `perf` (the 13 of 31 that the harness can compare; the others print times or need an input file) have intervals that contain 1.0 or are layout-bound with no verdict (spreads from 15 to 94 percent), except `gaps/g07_mandelbrot` 1.007 (1.002 to 1.013, spread 0.6 percent), whose hot loop has no list access: its SIR differs from the old compiler's by one more versioned loop of the library code and its sums are made with `lea` where they were `mov` and `add`; the 0.7 percent is not explained further (the spread over layouts is 0.6 percent, so it is not nothing). **Costs that stay.** The 8 values that enter the loop live across the guard: they are written to the frame once and read back on each of the four edges where a test of the guard fails (40 accesses outside the loops in each function of `vector_regs.rs`; the loops themselves have none); the image of `float/matmul_f64_tile` is 256 bytes larger (73,456 to 73,712) for the guard and the original loop, which is cold.

## Cancelling and waiting (9.272 step 1, 9.271)

Three numbers before any API (`compiler/tests/cancel/probe_cancel.sq` pins the first on the network for tests; the others were measured by hand with the programs of the Log entry).

| What | Windows interpreter | Windows native | Linux (WSL 2) interpreter / native |
|---|---|---|---|
| 1,000 tasks that wait in `Conn.read` are cancelled: connections their peers still see open | 1,000 | 1,000 | 1,000 (2,007 descriptors in `/proc/self/fd`, the 1,000 pairs and the listener, after the cancel) |
| the same with `defer c.close()` in each task; the same when the tasks end instead (the client writes, the read returns) | 1,000; 1,000 | not run | 1,000; 1,000 |
| a 10 ms timer next to a task that computes 50 ms without waiting: when it fires | 65 to 74 ms | `SIQ_THREADS=1` 60 to 72 ms, 2: 10 to 20 ms, 4 and 8: 14 to 25 ms | 60 ms with 1 thread, 10 ms with 2 and 4 |
| a task cancelled inside `write` of a 1 MiB piece (the peer does not read): what the wire holds | a whole number of pieces (the system took the third piece whole or not at all: 2 MiB) | | 2 whole pieces and 537,088 bytes of the third; the connection stays open, no end seen |

So: a cancelled task closes nothing, and neither does one that ends, and `defer` does not run on a cancel (the frame is released, not stepped to its end); the starvation case is a thread's, and a second thread removes it (a cooperative step budget is not added, as the item said); a write that is cut leaves a prefix of its data on a connection that stays open and half written, which a peer cannot tell from a slow sender until the connection is closed (`net.Group`, 9.272).

Since 9.344 a cancelled task runs the `defer`s that cannot wait: of 1,000 cancelled readers with `defer c.close()` the peers see 0 connections open (native, Windows, 1, 4 and 8 threads, loopback and `net.fake`); without `defer`, 1,000.

**Waiting for a shutdown (9.271 (c)).** 10,000 idle server connections on the network for tests, a counter of the readers' wake-ups in a scratch copy of the library, 2 seconds: before the change 21,391 wake-ups (the interpreter does not keep up with the 40,000 that four a second for each would be; 1,000 connections gave 7,408), after it 0. `Server.shutdown` of those 10,000 took 3.1 s before and 2.3 s after (the time is the 10,000 tasks that finish their connections, a hundred milliseconds each in parallel, not the wait); of 1,000 idle connections 0.41 s before and 0.47 s after.

### 9.444: `std.mlkem` (2026-12-13)

Natively on one core of an x86-64 Windows machine that other work kept busy (the least mean of 40 rounds of 20 calls, `bench` as a program in the scratch directory, not kept): ML-KEM-512 `keygen` 39, `encaps` 47, `decaps` 68 microseconds; ML-KEM-768 63, 74, 103; ML-KEM-1024 96, 109, 148; SHA3-256 of 1,000 bytes about 12. The interpreter takes 60 to 200 milliseconds for each call (about a thousand times). A plain C reference is of the order of tens of microseconds for ML-KEM-768 on such a core (published figures, not at hand here and not measured: no C was run), so this is a small factor behind it; C with AVX2 is about an order of magnitude faster. What the profile found (768, microseconds): at first 160 for `keygen`, 200 for `encaps`, 270 for `decaps`; the matrix was built by joining 9 lists and `[0] * 256` pushed one number at a time (25 and 23 percent of the samples); a `const` list was built again at each read (9.446); the 12-bit codec and the noise sampler went bit by bit; after a zero list with a capacity, the matrix written in place, the tables read once before a loop, the codec in groups of 3 bytes for 12 bits, the noise from the sums of 4 and 6 bits at once and the modulus check on the raw numbers, 65, 74 and 103. Not done: a transform and a Keccak round on the SIMD types (`siq topic simd`), and fewer allocations (`zeros` and `wipe` are about a third of the samples now).

### 9.444a: `std.sha3` (2026-12-13)

Natively on the same machine (least mean of 40 rounds of 50 calls): SHA3-256 of 1,000 bytes 6.1 microseconds (12 before the move, when the message was added to the state a byte at a time; now whole lanes are added), SHA3-256 of one megabyte 6 ms (about 170 MB/s), SHAKE128 squeezing one megabyte 12 ms (the bytes are read out of the lanes one at a time). `std.mlkem` after the move: `keygen`, `encaps`, `decaps` of ML-KEM-768 62 to 64, 72 to 74, 100 to 103 microseconds, the same as the build before the move (compared run for run).

### 9.481: `std.mldsa` (2026-12-13)

Natively on one core of an x86-64 Windows machine with nothing else running (the least mean of 20 rounds of 10 calls, `pqbench` as a program in the scratch directory, not kept), microseconds: ML-DSA-44 `keygen` 177, `sign` 765 (deterministic, a 64-byte message), `verify` 148; ML-DSA-65 275, 909, 230; ML-DSA-87 390, 1,027, 405. A signature is 4 to 7 rounds of the rejection loop on average, each with `l` SHAKE256 calls for the mask, the matrix product, the hash of the commitment and the checks; the expansion of the matrix A (k times l SHAKE128 streams) is made once for a signature and again for a verification. The interpreter is about a thousand times slower. A plain C reference is of the order of 100 to 300 microseconds for a signature of ML-DSA-65 (published figures, not at hand and not measured here: no C was run); with AVX2 several times faster.

### 9.482: `std.slhdsa` (2026-12-13)

Natively on one core of an x86-64 Windows machine with nothing else running (the least of a few rounds, `pqbench2` as a program in the scratch directory, not kept), milliseconds, `keygen`, `sign` (deterministic, a 64-byte message), `verify`; the signature in bytes in the last column:

| set | keygen | sign | verify | signature |
|---|---|---|---|---|
| SLH-DSA-SHAKE-128s | 155 | 1,229 | 1.2 | 7,856 |
| SLH-DSA-SHAKE-128f | 2.4 | 57 | 3.4 | 17,088 |
| SLH-DSA-SHAKE-192s | 243 | 2,130 | 1.7 | 16,224 |
| SLH-DSA-SHAKE-192f | 3.6 | 95 | 4.9 | 35,664 |
| SLH-DSA-SHAKE-256s | 228 | 3,034 | 3.5 | 29,792 |
| SLH-DSA-SHAKE-256f | 17 | 301 | 7.6 | 49,856 |

About 0.55 microseconds for one hash of the lanes (one Keccak permutation: 1,359 instructions); a `128s` signature is about 2.2 million of them (7 trees of 512 WOTS+ keys of about 600 hashes each, and 14 FORS trees of 4,096 leaves). The interpreter is about a thousand times slower, a signature of `128f` takes minutes.

### 9.445: the hybrid group in `std.tls` (2026-12-13)

What `X25519MLKEM768` costs, measured by `compiler/tests/tls_hybrid.rs` (whole handshakes between a client session and a server session in memory, so the time is the CPU of both ends; native, one core of an x86-64 Windows machine with nothing else running; the best of 5 rounds of 10 handshakes; a self-signed P-256 certificate, which the client does not check). Bytes, exactly: the ClientHello is 187 bytes without the group and 1,409 with it (+1,222: the 1,216-byte share, its 4-byte header and 2 bytes in `supported_groups`; the X25519 share goes with it so that a server that lacks the group needs no retry); the ServerHello record is 127 and 1,215 bytes (+1,088: a share of 1,120 bytes in place of 32); in all a handshake sends 251 and 1,473 bytes to the server and 737 and 1,827 to the client (the signature's length varies by a byte). Time per handshake, both ends (the two modes alternate round by round, so that a change of the machine's load falls on both; the best of 6 rounds of 10, three runs): 15,633, 16,537 and 11,727 microseconds without the group and 16,391, 16,126 and 12,012 with it (+0.8 ms, -0.4 ms and +0.3 ms: 5, -2 and 2 percent; the spread between runs, 4 ms, is the noise of a machine with other work on it). The P-256 signature and its check are what a handshake costs; the hybrid adds one `keygen` of ML-KEM-768 (about 100 microseconds), one `encaps` (70), one `decaps` (100) and the modulus check, and nothing of X25519 (the first measurement, +1.4 to +3.3 ms, found that the client made its X25519 share twice, one X25519 base multiplication of 0.5 ms each, once for each share of the hello; it is made once now). The stated bound, which the test keeps: a hybrid handshake takes at most twice the CPU time of a classical one, and the ClientHello stays under 1,500 bytes (it fits one segment of 1,460; a QUIC Initial of 1,200 bytes does not hold it: 9.157). A program that links `std.tls` is about 111,000 bytes larger (1,150,464 to 1,261,568 for one that only connects: `std.mlkem` and `std.sha3` come with it; the compiler itself grew by 122,000 of 30 million). On the interpreter a handshake takes about 6 seconds with or without the group (the P-256 code dominates; the difference is below the noise of that machine); the loopback test of ten connections takes 35 seconds there and a quarter of a second natively.


### 9.183 re-measured with the compiler of main (2026-12-16): the suite after 9.321, 9.322, 9.287, 9.318, `--flat-lists` and the rest

**What this is.** The 9.183 table (above) was measured on 2026-12-11. Since then the library `par_reduce`, `par_map` and `par_filter` lost their per-element closure calls (9.321), list pipelines fuse (9.322), and 9.287, 9.318, `Array[T, N]` indexing (9.351), the direct closure calls and the flat lists (`--flat-lists`, S1b and S1c) landed; nobody had run the suite again. No compiler or library was changed for this section and no benchmark program was edited (`run.py` is as it was): the compiler is main at `947f2f7a` built by `bootstrap/bootstrap.ps1` from the pinned seed (stage 2 = stage 3), `rustc 1.100.1 -O` on Windows x86-64 (Ryzen 9 5900X, 24 threads), `rustc 1.100.0 -O` for the Linux attempt. `python bench/beat-rust/run.py` as it is: 15 interleaved rounds after one untimed round, an A/A copy of the Siqod executable in every round, the expert twins `rust-x` and `siq-x` and the `--flat-lists` build of class 6 built by default.

**Noise, and how a cell was chosen.** The machine was shared (processor load 4 to 93 percent when sampled; builds, `cargo test` and WSL suites ran all along), so the whole suite was run once (all 8 classes), then the classes that had rows with an A/A difference over 2 percent were run again up to two more times (classes 1, 3, 4, 5, 6, 8 twice; classes 2 and 7 once more, whose second run was noisy). For each row the cell below is the run with an A/A difference within 2 percent that has the smallest Siqod minimum; a row where no run had it is marked `(noisy)`: `maps` (A/A -4.5, -8.2 and -4.8 percent in its three runs; its ratios were 1.36, 1.43 and 1.51 in them) and `particles` (3.29, 3.76, 3.04; A/A -3.0, -5.5, +5.6). They stayed noisy and are a finding only with that spread. The first run was much worse than the others on rows that were disturbed (`hdr_match` 116.7 ms against 38.6, `chain` 75.8 against 33.2, `rows` 398.9 against 193.6) and is the reason for the repeated runs: nothing in the table below is a single unrepeated number except classes 2 and 7 (their repeat run was too noisy to use, A/A 2 to 8 percent; its ratios, 4.9 to 5.1 for `lines` and 1.1 to 1.5 for the reductions, agree in direction).

Columns: minimum wall time of the whole process in ms (data building included), Rust idiomatic and tuned, `before` is the 9.183 first table (same harness, 2026-12-11), `better` is the better of the two Rust twins (the figure that counts), `idiomatic` the idiomatic one. A ratio above 1 means Siqod is slower. `rust-x` and `siq-x` are the expert twins of the audit (`*_x.rs`, `*_x.sq`); `vs best incl. rust-x` is Siqod against the best of all three Rust twins.

**Class 1: static lookup**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| hdr_match | 38.6 | 48.7 | 47.5 | 1.14 | 0.81 | 1.11 | 0.79 | +0.9% | - |
| hdr_map | 258.7 | 104.4 | 40.6 | 7.45 | 6.37 | 2.84 | 2.48 | +0.8% | - |
| hdr_phash | 105.7 | 30.7 | 30.8 | 4.08 | 3.44 | 4.02 | 3.44 | -0.2% | rust-x 29.4, vs best incl. rust-x 3.60 |
| tick_match | 46.5 | 35.7 | 35.9 | 2.07 | 1.30 | 2.07 | 1.30 | +0.1% | - |
| tick_map | 336.3 | 90.0 | 39.0 | 11.12 | 8.62 | 4.54 | 3.74 | -0.0% | - |
| tick_phash | 82.0 | 28.0 | 27.8 | 3.54 | 2.95 | 3.43 | 2.93 | +1.2% | rust-x 15.7, vs best incl. rust-x 5.24 |

**Class 2: short texts**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| lines | 183.1 | 251.0 | 37.5 | 4.87 | 4.88 | 0.73 | 0.73 | +0.9% | siq-x 90.3, rust-x 27.7, vs best incl. rust-x 6.60, siq-x vs best 3.26 |
| keys | 128.1 | 288.4 | 33.3 | 3.66 | 3.85 | 0.46 | 0.44 | -0.1% | siq-x 87.0, rust-x 29.8, vs best incl. rust-x 4.29, siq-x vs best 2.92 |

**Class 3: dyn and closure dispatch**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| dyn3 | 137.0 | 341.6 | 78.7 | 1.55 | 1.74 | 0.36 | 0.40 | +0.4% | rust-x 63.3, vs best incl. rust-x 2.16 |
| dyn12 | 133.0 | 342.5 | 74.9 | 1.84 | 1.78 | 0.41 | 0.39 | +0.4% | rust-x 62.0, vs best incl. rust-x 2.14 |
| clos3 | 316.3 | 333.1 | 77.3 | 3.98 | 4.09 | 0.93 | 0.95 | +1.1% | - |

**Class 4: persistent tree and AST rewrite**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| bst | 334.0 | 715.4 | 104.6 | 2.99 | 3.19 | 0.43 | 0.47 | -1.2% | siq-x 260.3, rust-x 97.0, vs best incl. rust-x 3.44, siq-x vs best 2.68 |
| ast | 219.5 | 204.3 | 82.3 | 2.71 | 2.67 | 1.12 | 1.07 | +0.4% | rust-x 74.5, vs best incl. rust-x 2.95 |

**Class 5: multi-pass pipelines (1M elements)**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| chain | 33.2 | 22.3 | 24.9 | 6.30 | 1.49 | 6.30 | 1.49 | +1.5% | siq-x 36.2, collect 131.3, rust-x 13.4, vs best incl. rust-x 2.48, siq-x vs best 2.70 |
| maps | 35.8 | 26.1 | 25.1 | 9.34 | 1.43 | 8.97 | 1.37 | -4.5% (noisy) | siq-x 35.1, collect 210.5, rust-x 23.8, vs best incl. rust-x 1.50, siq-x vs best 1.47 |
| flat | 167.3 | 128.1 | 126.3 | 5.59 | 1.32 | 5.47 | 1.31 | +0.1% | siq-x 170.5, collect 1287.8, rust-x 131.6, vs best incl. rust-x 1.33, siq-x vs best 1.35 |

**Class 6: cache-bound records**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| rows | 193.6 | 109.1 | 53.0 | 3.61 | 3.65 | 1.79 | 1.77 | +1.5% | siq-flat 129.5, siq-x 80.0, siq-x vs best 1.51 |
| particles | 222.8 | 94.7 | 67.7 | 3.27 | 3.29 | 2.59 | 2.35 | -3.0% (noisy) | siq-flat 132.6, rust-x 60.0, vs best incl. rust-x 3.71 |

**Class 7: deterministic parallel float reduction (10^7)**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| 1thr | 187.8 | 174.9 | 167.7 | 5.16 | 1.12 | 4.91 | 1.07 | +1.1% | siq-x 189.0, partials 176.7, rust-x 168.3, vs best incl. rust-x 1.12, siq-x vs best 1.13 |
| 2thr | 120.2 | 106.2 | 105.5 | 6.29 | 1.14 | 6.11 | 1.13 | -0.4% | siq-x 117.5, partials 106.8, rust-x 99.7, vs best incl. rust-x 1.21, siq-x vs best 1.18 |
| 4thr | 89.0 | 74.1 | 72.2 | 5.33 | 1.23 | 4.91 | 1.20 | +0.1% | siq-x 86.7, partials 74.8, rust-x 70.0, vs best incl. rust-x 1.27, siq-x vs best 1.24 |
| 8thr | 79.4 | 69.7 | 66.3 | 4.80 | 1.20 | 4.69 | 1.14 | +1.7% | siq-x 78.2, partials 67.6, rust-x 64.4, vs best incl. rust-x 1.23, siq-x vs best 1.22 |
| 24thr | 80.1 | 76.0 | 70.7 | 4.30 | 1.13 | 4.10 | 1.05 | -0.7% | siq-x 76.2, partials 70.5, rust-x 67.0, vs best incl. rust-x 1.20, siq-x vs best 1.14 |

**Class 8: control (Siqod should lose)**

| variant | Siqod ms | Rust ms | Rust tuned ms | before: Siqod / better | now: Siqod / better | before: Siqod / idiomatic | now: Siqod / idiomatic | A/A (run of 15) | other forms (ms) |
|---|---|---|---|---|---|---|---|---|---|
| matmul_f64 | 99.4 | 28.7 | 28.7 | 3.60 | 3.46 | 3.49 | 3.46 | +0.3% | - |
| matmul_f64_lib | 25.0 | 28.8 | 27.9 | - | 0.90 | - | 0.87 | +1.4% | - |
| saxpy | 195.4 | 63.5 | 43.5 | 5.46 | 4.49 | 3.71 | 3.08 | -0.5% | - |
| dot_f64 | 87.6 | 79.8 | 81.1 | 1.10 | 1.10 | 1.09 | 1.10 | +0.1% | - |
| dot_i64 | 110.5 | 71.6 | 63.3 | 1.74 | 1.75 | 1.57 | 1.54 | -0.2% | - |
| fib | 376.8 | 210.5 | 210.4 | 1.77 | 1.79 | 1.77 | 1.79 | -0.1% | - |
| sha256 | 64.0 | 57.9 | 53.0 | 1.21 | 1.21 | 1.10 | 1.11 | -0.1% | - |


**Control programs once, for comparison with the numbers above in this file** (`bench/perf/scaled.py`, medians of 5, the start of an empty program subtracted, NOT interleaved, loaded machine; Rust `-O` twin where there is one; seconds):

| workload | Siqod | Rust | Siqod / Rust | the older figure in this file |
|---|---|---|---|---|
| `alloc` (200 M iterations of `p = step(p)`) | 0.582 | 0.521 | 1.1x | 0.566 against 0.521 (P.6) |
| `counts` (3 M words, 5,003 distinct) | 0.188 | 0.675 (BTreeMap) | 0.3x | 0.538 against 0.270 |
| `counts_hash` | 0.184 | 0.413 | 0.4x | 0.447 (`counts_hash.rs`) |
| `fibcalls` | 0.382 | 0.219 | 1.7x | |
| `find` | 0.770 | 0.091 | 8.5x | 5 to 7x (9.183 text) |
| `index` (50 M) | 0.116 | 0.084 | 1.4x | 0.035 against 0.031 |
| `loops` (160 M) | 0.155 | 0.113 | 1.4x | 0.132 against 0.101 |
| `mapget` (10 M `get`, 5,000 keys) | 0.105 | 0.467 (BTreeMap) | 0.2x | 0.462 against 0.311 |
| `mapget_hash` | 0.105 | 0.078 | 1.4x | 0.087 (`mapget_hash.rs`) |
| `push` (20 M) | 0.312 | 0.246 | 1.3x | |
| `scan` (100,000 sums of 1,000) | 0.011 | 0.010 | 1.1x | 0.04 against 0.003 (P.12b) |
| `set` (20 M) | 0.021 | 0.017 | 1.3x | |
| `sort` (3 M) | 0.229 | 0.155 | 1.5x | |
| `deque_queue` / `deque_bfs` / `deque_str` | 0.193 / 0.051 / 0.105 | 0.035 / 0.034 / 0.310 | 5.5x / 1.5x / 0.3x | |
| `floattext`, `grid_set`, `hexb64`, `mapbuild`, `parselong` | 0.504, 0.173, 0.175, 0.181, 0.129 | 0.603, 0.135, 0.229, 0.183, 0.131 | 0.8x, 1.3x, 0.8x, 1.0x, 1.0x | |
| `fib` (`scaled/fib.sq`) | 0.000 | 0.206 | n/a | the compiler now evaluates `fib(40)` of a constant at build time (the executable prints the answer in 34 ms of process start): this program no longer measures a call; `beat-rust/fib` takes the argument at run time (1.79 below) |
| `dispatch` | 0.400 | no twin | | |

`bench/perf/float/` (own interleaved script, 15 rounds, A/A copy; the first pass, with other WSL suites running, had A/A up to 27 percent and was thrown away): `matmul_f64` 88.3 ms against Rust 28.9 (3.05x), `matmul_f64_lib` 25.5 against 28.6 (0.89x, Siqod faster), `nbody` 295.6 against 262.7 (1.13x), `spectral_norm` 285.2 against 206.9 (1.38x), `fannkuch_redux` 305.5 against 153.9 (1.98x; A/A -6.6 percent, noisy). Checksums equal in all five. For comparison, the audit that opened `bench/perf/float/` had 21x, 2.6x, 2.6x and 2.1x for `matmul_f64`, `spectral_norm`, `nbody` and `fannkuch_redux`.

**Counts, against the better Rust twin (30 variants: the 29 of 9.183 and `matmul_f64_lib`).** Siqod is faster in 2: `hdr_match` (0.81) and `matmul_f64_lib` (0.90, the library matrix product, which uses packed lanes). Faster than the idiomatic twin in 8 (was 6): `hdr_match` 0.79, `lines` 0.73, `keys` 0.44, `dyn3` 0.40, `dyn12` 0.39, `clos3` 0.95, `bst` 0.47 (`Rc`), `matmul_f64_lib` 0.87 (`ast` is 1.07 now: a tie, not a win). Within 1.5x of the better twin in 13 (was 3): `hdr_match`, `tick_match` 1.30, `chain` 1.49, `maps` 1.43 (noisy), `flat` 1.32, the five reductions 1.12 to 1.23, `dot_f64` 1.10, `sha256` 1.21, `matmul_f64_lib`. Slower than 2.5x in 13 (was 21).

**Which gaps closed (the cause in the log of the item that did it).**

| class | 9.183 | now | what did it |
|---|---|---|---|
| 7, `par_reduce` at 1, 2, 4, 8, 24 threads | 5.16, 6.29, 5.33, 4.80, 4.30 | 1.12, 1.14, 1.23, 1.20, 1.13 | most likely 9.321 (I did not bisect between the two measurements): no closure call per element; the expert `siq-x` twin (a hand-cut `task.scope`) is now no faster than the library (189 against 188 ms at 1 thread) |
| 5, `chain`, `maps`, `flat` | 6.29, 9.35, 5.59 | 1.49, 1.51 (noisy), 1.32 | most likely 9.322 fusion, peak memory of `chain` 27 MiB to 11 (Rust 11); `siq-x` (hand-fused loops) equals the library form (36.2, 30.6, 170.5 against 33.2, 32.5, 167.3 ms); against the Rust expert twin (four-way unrolled) the ratios are 2.48, 1.51, 1.33 |
| 1, `match` on text | 1.14 and 2.07 | 0.81 and 1.30 | the dispatch of 9.61 and 9.67 (the audit's attribution; not bisected) |
| `saxpy` | 5.47 | 4.49 | 238 to 195 ms: the same as the 197 ms of the build without bounds tests in 9.184, so the tests are gone from that loop; what is left (195 against 43) is fusion and vectorisation |
| `ast` | 2.71 | 2.67 (1.07 idiomatic) | not closed |
| `dyn3`, `dyn12` | 1.55, 1.84 | 1.74, 1.78 | not closed (an indirect call against a hand switch; the idiomatic twin is 2.5 times slower: 0.40) |

**Which gaps did not close, and the three largest.** Against the better twin: `tick_map` 8.62 (was 11.12), `hdr_map` 6.37 (7.45), `lines` 4.88 (4.87), `saxpy` 4.49, `clos3` 4.09 (3.98), `keys` 3.85 (3.66), `rows` 3.65 (flat lists 2.6), `matmul_f64` 3.46, `hdr_phash` 3.44, `bst` 3.19, `particles` 3.29 (flat lists 1.95), `tick_phash` 2.95, `ast` 2.67, `dot_i64` 1.75, `fib` 1.79.
1. **`tick_map` 8.62 and `hdr_map` 6.37 (a `Map[Str, Int]` of 100 and of 20 constant keys, 6 million lookups, half absent).** `siq profile`: 88.4 percent of 1.3 G cycles is `Map.find[Str, Int]` itself, about 215 cycles a lookup, and 11.5 percent the loop. The idiomatic Rust twin (SipHash) is 3.7 and 2.5 times faster, the tuned one (a word-at-a-time hash and a flat table) 8.6 and 6.4 times; the hand perfect hash in Siqod is 2.4 to 4.1 times faster than the library `Map` (106 against 259 and 82 against 336 ms) and still 3 times off Rust's. The `counts` loop of the same `Map` beats Rust (0.3x, above): what is slow is the lookup of a short constant key, not the table. The source of the 215 cycles (hash, probe or the text compare) was not isolated here; it needs the disassembly of `Map.find[Str, Int]`.
2. **`lines` 4.88 and `keys` 3.85 (43-byte lines, split, join, interpolate; short keys in a map).** `siq profile` of `lines` (717 M cycles): `Str.find_byte` 37.0, `Int.hash_str` 18.8, `Str.split` 17.7 (42.4 with what it calls), `List.join[Str]` 13.9, `Map.slot[Str, Int]` 4.8 percent. The byte-at-a-time search and the hash are 56 percent; the Rust tuned twin reads 8 bytes at a time and has no allocation per piece. The hand-written `siq-x` (packed keys) takes `lines` from 183 to 90 ms and `keys` from 128 to 87 ms, so the representation (an allocation per short text, 9.190) is not all of it: the library's own loops are.
3. **`saxpy` 4.49 and `matmul_f64` 3.46 (dense float loops written by hand, 9.212 to 9.214).** Not profiled again: 9.184 (without bounds tests `saxpy` is 197 ms against Rust's 44) and the 9.209 to 9.216 experiment record where it goes: Rust vectorises both, Siqod does not; the library form `matmul_f64_lib` beats Rust (0.90) because it uses packed lanes, so the gap is the loop a user writes, not the machine. `clos3` 4.09 is next (a `List` of closures, 316 ms against 77 for the tuned `enum`; against `Vec<Box<dyn Fn>>` it is a tie, 0.95).

**What is NOT a win.** Siqod is slower than the better Rust twin in 28 of 30 variants; it is faster in two: `hdr_match` (0.81, a `match` on 20 texts, noise-level spread of 5 percent) and `matmul_f64_lib` (a library routine that uses lanes a user's loop does not). The 8 wins over the idiomatic twin are wins against `String`, `Box`, `Rc` and SipHash, which the tuned twins show are not the bar. The reductions are within 1.1 to 1.2 of Rust but are not faster than it (the non-reproducible per-thread-partials twin is 74.8 ms at 4 threads, the fixed-cut tuned twin 72.2, Siqod 89.0). Peak memory is unchanged and still higher in every row that allocates (`bst` 157 against 62 MiB, `rows` 87 against 18, `particles` 72 against 34) except `chain` (11 against 11). The class 1 hand perfect hash (`hdr_phash` 3.44, `tick_phash` 2.95; 5.24 against the expert twin that fuses the table) is slower than a `match` in Siqod (`hdr_match` 38.6 against 105.7 ms), so a frozen table (9.188, 9.189) would not beat the `match` already there; what it could do is replace the library `Map` (259 and 336 ms against 106 and 82 for the hand hash).

**The Mac (Apple Silicon, `rustc 1.99.1`, reduced run: classes 1, 5 and 8, 9 rounds).** The Mac was at a load of 10 to 40 on 8 cores (other test suites), so almost every cell is marked noisy (A/A up to 20 percent) and none is a finding. Only two rows had an A/A within 2 percent: `hdr_phash` 5.50 and `maps` 1.16. The others, as an indication only: `hdr_match` 4.41 (noisy; the Rust `match` twin there is 21 ms), `hdr_map` 4.57, `tick_match` 1.79, `tick_map` 9.80, `tick_phash` 2.19, `chain` 1.51, `flat` 4.44, `matmul_f64` 3.59, `matmul_f64_lib` 2.04, `saxpy` 5.70, `dot_f64` 1.04, `dot_i64` 2.88, `fib` 1.32, `sha256` 1.11. `matmul_f64_lib` is 2.04 on the Mac against 0.90 on x86-64 (noisy cell, cause not looked at). The checksums were equal in every row. A run on a quiet Mac is open.


**Linux (WSL Ubuntu).** The cross-built compiler (`siq build --target linux` of `selfhost/`) and `rustc 1.100.0` are in place and the run was submitted, but the one lock of the Linux slot (`flock /root/linux-slot.lock`) was held for the whole session by another agent's `cargo test` (more than two hours, three more waiters behind it), so no Linux timing table exists yet; running without the lock would have disturbed that agent's tests and been disturbed by them. Open.

### 9.585: text keys in `Map` and `Set`, and the text routines under them (2026-12-16)

**What was asked.** `siq profile` of `tick_map` (8.62 times the better Rust twin on 2026-12-16) and `hdr_map` (6.37) puts 88 percent of the cycles in `Map.find[Str, Int]`, and `lines` (4.88) and `keys` (3.85) are `Str.find_byte`, `Int.hash_str`, `Str.split` and `List.join`. The first suggestion was a hash of text a word at a time. The audit below found that it could not move two of the four rows.

**The audit (what is true of the claims).** (1) The 88 percent is true (87.8 percent in this build) and `Int.hash_str` is not in the profile of `tick_map` or `hdr_map` at all, although it is a function of its own. The maps hold 100 and 20 keys, and a `Map` of fewer than 256 entries has no hash table: its keys are a sorted list and `Map.find` is a binary search with `builtin cmp`. So `tick_map` is 7 text comparisons a lookup and `hdr_map` 4 or 5, and the hash, the probe and the "inlined probe loop" (`probe_in` is `@inline` and was inlined in the table path already) are not what costs. (2) The disassembly of `Map.find[Str, Int]` (1,120 bytes; `siq code --rt` and objdump on the bytes) shows about 28 instructions of the function in each step of the search and then a call of `str_cmp`: a bounds check of the index, the reference taken on `keys[mid]` (a test of the sign of the count for a shared value, then an increment) and given back after the call (a compare with 1, a decrement), a `jo` on `lo + hi`, four instructions for the signed `/ 2`, `hi` reloaded from the stack; `str_cmp` compared eight bytes at a time while the words were equal and went through the first word that differed byte by byte (up to seven turns) and through the last 1 to 7 bytes the same way. Half of the steps of a search for random keys are taken the wrong way, so a branch is mispredicted about every other step. There is no generic dictionary passing (every instance is its own function) and no `==` of text called through a table of functions: `builtin eq` is the routine `str_eq`, which was word at a time since 9.56. (3) `keys` is the table path (50,021 keys): `Int.hash_str` is 65 percent of its cycles (a bounds-checked `byte_at` and a dependent multiply for each byte). `lines` is 4,096 keys, so the table too, but its profile is `find_byte` 43, `hash_str` 22, `join` 17, `split` 10; `find_byte` was 20 to 40 instructions a byte on the last 1 to 15 bytes of a text, which every `split(" ")` of a 43-byte line paid once.

**Where the time went, by taking the causes away one at a time** (Windows, 15 rounds interleaved, minimum of the process in ms, A/A of the copy of the first column in the last column; each column adds one change to the one before; `small12` is a `Map[Str, Int]` of 12 keys, below the 16 of the new table, so it measures the sorted search alone: `bench` code in the item, not in the suite):

| row | before | (c) table from 16 | (a)+(b) compare, no reference | (d) hash a word at a time | (e) end of `find_byte` | A/A |
|---|---|---|---|---|---|---|
| small12 (6 M lookups) | 143.4 | 143.6 | 98.3 | 99.7 | 99.4 | -0.1% |
| tick_map | 336.9 | 90.8 | 77.1 | 55.9 | 55.5 | +2.0% |
| hdr_map | 282.2 | 127.3 | 107.5 | 59.7 | 61.7 | -7.5% (noisy) |
| keys | 122.4 | 121.6 | 110.8 | 103.4 | 103.4 | +0.1% |
| lines | 174.9 | 174.6 | 180.0 | 182.8 | 174.8 | +0.2% |

The two parts of (a)+(b) on the sorted search alone (`small12`; the compiler built with one of them taken out): 140.5 before, 131.8 with only the compare of 8 bytes at a time, 118.7 with only the element taken without a reference, 96.7 with both. On `tick_map`, which now goes through the table, the element borrowed is worth 72.9 to 51.8 ms (the probe compares `keys[e - 1]` with the key), the compare nothing (a table compares for equality, `str_eq`). Then (f), the first word of the hash taken out of the loop and `split` on one byte scanning the text once: `tick_map` 57.5 to 52.8, `keys` 108.2 to 102.9, `lines` 163.8 to 160.2.

**What was done** (one commit each; item 9.585): (a) `str_cmp` of the runtime: the first word that differs decides (both words with their bytes reversed, `bswap` or `rev`), the last 1 to 7 bytes are one word that ends where the shorter text does (it starts in bytes known to be equal), two overlapping words of 4 bytes below 8 bytes, a loop of at most 3 bytes; RISC-V has no byte reversal and keeps the loop. (b) `rc.sq`: `keys[i]` of a `List[Str]` that is only compared is a borrowed load (`Func.borrowed_loads`, as `field` is), so no reference is taken and given back. (c) `Int.sorted_cap(key)`: a `Map` or `Set` of text keys builds its table from 16 entries, not 256. (d) `Str.word_at(i)` (private primitive: the eight bytes from `i`, zero past the end; a routine of the runtime emitted only when used, a function of `wasm.wat`, a case of the interpreter) and `hash_text`, which the tables take through `Int.table_hash_of`. (e) `find_byte` ends on one vector that overlaps the last. (f) the first word of `hash_text` out of the loop, `split` on one byte.

**The hash of text: what is public.** `"x".hash()`, `Int.hash_of`, the `Hash` of `Map`, `Set`, `OrdMap`, tuples and the derived `Hash` all go through `hash_of`, which is unchanged (the hash of a `Map` or `Set` is a mix of the hashes of its entries in order, not of its table). Only the table of `Map` and `Set` uses `table_hash_of`, which is `hash_of` for every type but text. No test, golden or file format depends on a value of a hash (the tests compare two hashes for equality; `grep` of the repository for a printed hash number found none), and the order of a `Map` is by key, so the iteration order is the same: the golden tests are green. The 9.287 guard (a run of 128 slots turns the table into a tree) is kept.

**Results (Windows x86-64, the Ryzen 9 5900X; `python run.py --classes 1,2`, 15 rounds interleaved, A/A of each cell within 2 percent unless marked; the cell of a row is its run with the smallest Siqod minimum among the runs with A/A within 2 percent; three runs before and seven after, the machine shared with other work).**

| row | Siqod ms before | Siqod ms after | Siqod / better Rust before | Siqod / better Rust after | Siqod / idiomatic Rust after |
|---|---|---|---|---|---|
| tick_map | 372.4 (noisy; 336.3 in the table of the 9.183 section above) | 52.3 | 9.56 (8.62 above) | 1.33 | 0.56 |
| hdr_map | 255.6 | 57.3 | 6.36 | 1.42 | 0.56 |
| keys | 116.5 | 99.0 | 3.68 | 3.11 | 0.37 |
| lines | 169.2 | 160.2 | 4.78 | 4.53 | 0.68 |
| hdr_phash (hand perfect hash) | 103.1 | 84.0 | 3.39 | 2.79 | |
| tick_phash | 83.6 | 68.0 | 2.93 | 2.48 | |
| hdr_match, tick_match | 37.6, 47.0 | 32.1, 37.5 | 0.82, 1.36 | 0.70, 1.08 | |

The library `Map` is now faster than the hand-made perfect hash of the same keys in `tick_map` and `hdr_map` (52.3 and 57.3 ms against 68.0 and 84.0); the hand-made one was 2.4 to 4.1 times faster than the `Map` before. The phash rows moved too, because `slots[s] == k` is a borrowed element now.

**Linux (WSL Ubuntu, the compiler of this tree cross-building `--target linux`, the slot lock free within the 20 minutes of waiting) and the Mac (Apple Silicon, `siq build --target macos` on Windows, run there; shared machine, A/A within 1 percent), one run of 15 rounds interleaved each, new / before:**

| row | Linux | Mac |
|---|---|---|
| tick_map | 47.3 / 340.3 = 0.139 | 105.8 / 386.6 = 0.274 |
| hdr_map | 52.7 / 246.4 = 0.214 | 92.4 / 269.5 = 0.343 |
| keys | 112.0 / 127.5 = 0.879 | 88.8 / 99.0 = 0.897 |
| lines | 163.4 / 162.7 = 1.005 | 155.0 / 170.2 = 0.911 |

The four test programs of `compiler/tests/map_text/` printed the same lines on Windows and Linux (x86-64), on the Mac (AArch64: the `rev` form of `str_cmp`, the `word_at` routine and the vector end of `find_byte` ran there), under `qemu-aarch64-static` (`--target linux-arm64`) and `qemu-riscv64-static` (`--target linux-riscv64`: the byte loops of `str_cmp` and `word_at`), on the interpreter and on `wasm` (node). The Siqod / Rust ratios of Linux and the Mac were not measured (no Rust twin was built there). The targets `freestanding`, `uefi`, Android and iOS were not run (they share the code generator of the ones above).

**The neighbours** (15 rounds interleaved, minimum in ms, before to after; A/A within +-5 percent): `counts` 179.7 to 164.2, `counts_hash` 180.4 to 163.9, `mapbuild` 110.9 to 98.5, `mapget` 95.1 to 97.6 (A/A +1.9), `mapget_hash` 100.5 to 101.7, `set` 22.3 to 22.1, `maps` 23.0 to 21.4, `json_parse` 4.1 to 4.1, `wordcount_iter` 4.1 to 4.1, `wordcount_list` 3.8 to 3.7, `grid_set` 32.3 to 31.5, `deque_str` 108.1 to 108.8. None is slower beyond the noise.

**What it costs: iterating a map of 16 to 255 text keys.** The order of a map is by key whatever it holds; a map with a table sorts when `entries`, `keys` or `values` is asked for (it always did for 256 keys and more), so a map of 20 or 100 text keys that was a free copy is a sort now. Measured (`entries()` of the map, per call): 20 keys 0.30 to 0.82 microseconds, 100 keys 1.5 to 6.7; `keys()` of 20 keys 0.16 to 0.35. The build gets cheaper (20 keys 0.80 of the time, 100 keys 0.52) and a lookup of the maps of the rows is 4 to 6 times faster, so a program that builds such a map and looks it up wins and one that iterates it much more often than it looks it up loses: a map of 100 text keys built and iterated once is a tie (13.5 us before, 6.2 + 6.7 = 12.9 after); a loop of one update and one lookup with an iteration every 50 turns takes 0.60 of the time with 20 keys and 1.10 with 100. A cache of the order (kept in the map, made on the first `entries`) or a sort of the first eight bytes as numbers would bring the sort down; neither is built (the second needs `word_at` and `Int.sys_bswap` in the sort of `order_of_keys`, about two thirds of the cost of a compare saved).

**What is left in `lines`** (4.5 times the tuned twin, 1.8 times the expert `siq-x`): the loop of 500,000 lines costs 67 ms to build a line by interpolation (`zfill` twice, five parts), 71 ms to `split(" ")` it into five new texts (five allocations, a list), about 5 ms to count the second field in the map, and 71 ms for `[a, b, c, d].join(",")` and `contains("aa")` (a list of seven, a text, a search). It is allocation, not a search: the work of `find_byte` is a small part of the 71 ms. Candidates, none built: a `Str.join` that sizes its result first and has no list of parts, `lines()` with the vector scan of `split`, a pool for the small texts of a `split`.

**Not done, and not measured.** The `str_cmp` of `wasm` still goes byte by byte; the interpreter has its own comparison. The Mac and Linux were measured with the compiler cross-building, not with the Rust twins. The effect on the compile time of the compiler itself (a program of `Map[Str, ...]`) was not timed apart from the two builds of the bootstraps (stage 2 = stage 3 at every step).

**Suites.** The quick group of `compiler/tests` (191 test programs, six at a time) passed with the compiler of the final tree, except what the load broke and a rerun alone passed: `audio_win`, `h2`, `isolate`, `job_pool`, `repair` (a Python script: 1,028 s alone, killed at 600 s under load), `std` (limit of 10 s, 2.7 s alone), two `sqlite` tests (the program takes 338 s and 181 s alone and 379 s with the compiler before; the test kills it at 600 s). `web` (the corpus in a browser: 1,071 s alone, killed at 3,000 s under load); one `mcp` test took 41 minutes under load and passed. `expect/cli/queries.txt` is blessed for the new doc comment of `Map`. `cargo test` of the `slow` group (bootstraps, every example for every target) was not run; the bootstrap of this tree reproduces itself (stage 1 = stage 2 = stage 3).

**Faults that the tests must find** (`compiler/tests/map_text.rs`): in a copy of the library, the last partial word left out of the hash (found by `probe.sq`: collisions of texts that differ only there) and the last place of the vector left out of `find_byte` (found by `find.sq`); in the routines of the runtime, built into the compiler by hand: the 8-byte tail of `str_cmp` starting a byte late (13,566 pairs of 673,836 wrong), its 4-byte tail a byte late (166), its length compare turned round (43,092), the shift of the 4 to 7 bytes of `word_at` one byte short (1,739 of 11,604 words wrong) and the shift of its 3 bytes one byte short (447): all found.

### 9.574: `siq test --native`, plain tests as native programs (2026-12-16)

What it costs and when it pays (Windows, a machine shared with other builds, so the per-process numbers are ranges; a trivial program started in 80 to 130 ms when the machine was quiet and in 0.3 to 0.9 s at a load average of 26):

| cost | measured |
|---|---|
| build of the test program (once per package, kept in the cache of the user) | 0.5 to 1.0 s small packages, 1.0 to 1.9 s most, 2.5 to 3.5 s `gpu`, `mlkem`, `netplay_pong` |
| one child process for each test | 0.1 to 0.3 s quiet, up to 3 s under load |
| a run from the cache | no build; `md2html` 0.8 s in all |

Break-even: a test pays when the interpreter needs over about 0.3 s for it, and a package pays its first run when such tests add up to about a second. Packages (interpreter to `--native`, whole run): `gpu` 349 s to 26 s (118 tests), `fixint` 15 to 6, `mldsa` 38 to 20, `sha3` 25 to 15, `slhdsa` 13 to 6, `fastcrypto` 15 to 8, `md2html` 7.5 to 1.7 (0.8 cached; its linear-work test 7.19 s to 0.29 s); slower where tests are many and short (`diff_patch` 1 s to 24 s, `semver_resolver` 7 to 38, `pipeline` 9 to 50), because each costs a process. The demos are dominated by a `prop` that stays on the interpreter: `ed25519_sign` 28 s to 24.5 s (the `prop` is 22.8 s of it), `mldsa_manifest` 21 to 14 (10.6 s a `prop`), `notes_sqlite` 31 to 25 (21 s a `prop`); the plain tests of `ed25519_sign` go from 0.33 and 0.08 s to 0.15 and 0.10 s. With the kernels of 9.573 on the interpreter some tests are faster there than natively: the SLH-DSA verify test of `mldsa_manifest` is 0.23 s on the interpreter and 0.89 s native (portable code plus a process). Equivalence over 36 packages and files, 484 tests (363 native): no difference in any verdict. Not the default (9.574 has the reasons); native `prop` blocks (9.597) and a cheaper process or a batch with a reset are what would change it.

### 9.186 / 9.93: guarded closure calls (2026-12-17)

**What was wrong.** `clos3` of class 3 (9.183) calls `fs[i % m](x)` 40,000,000 times with three closures. Read in the machine code: no closure object is made in the loop and nothing is spilled; each pass reads the element, takes a reference on the closure and gives it back (two memory read-modify-writes), and calls through the pointer to a thunk that loads the capture and jumps to the closure function. The time is the call through a pointer that goes to three places in turn: the idiomatic Rust `Vec<Box<dyn Fn>>` takes the same 330 ms on this machine, the hand-tuned enum with a `match` 77 ms. The `dyn` loops had the same reference pair and a switch function whose last six arms were still calls (the inliner's room for it was one and a half times its size plus 40).

**What was done** (9.655). `opt.sq` `guard_calls`: a call through a closure in a loop, whose type (parameters and result, no effects) is made by at most four closure functions in the program, is a test of the closure's code pointer (`closure_is:F`) and a direct call of F with the captures read from the closure (`closure_cap:K`) for each F in turn; the last test falls through to the old call, so a closure the set missed is still called right. The inliner then takes the closure functions into the loop. `rc.sq`: an element of a list of closures or `dyn` values and the captures of a borrowed closure take no reference. The methods of a `dyn` may grow to three times their size. `--opt=...,noguard` turns the guard off. Closures with effects are left alone.

**Numbers** (Windows x86-64, `bench/beat-rust/run.py --classes 3`, 15 interleaved rounds, A/A within 1 percent; the before is the 2026-12-16 table above, the machine was shared and a rerun of the old compiler in the same session was too noisy to use: A/A 76 to 91 percent):

| variant | Siqod before ms | Siqod now ms | Rust better ms | before / better | now / better | now / idiomatic |
|---|---|---|---|---|---|---|
| clos3 | 316.3 | 82.2 | 84.6 (tuned) | 4.09 | 0.97 | 0.24 |
| dyn12 | 133.0 | 105.8 | 76.3 | 1.78 | 1.39 | 0.30 |
| dyn3 | 137.0 | 132.9 | 78.4 | 1.74 | 1.70 | 0.39 |

Neighbours: the six programs of `bench/perf/hof` are the same executables byte for byte; `bench/perf/dyn_calls.sq` (minima of 11): closure 886 to 328 ms, `match` 240 to 166, `dyn` 465 to 503 (noise, the code of `dyn` is the same shape). The compiler built by the new compiler is 0.2 percent bigger (32,174,080 to 32,241,664 bytes) and compiles `selfhost` in the same time (minima of 2: 29.0 s both). Linux (WSL): stage 2 equals stage 3; `closure_guard/shapes.sq` prints the recorded lines on 1 and 4 threads.

**Not reached.** The `dyn` acceptance of 9.186 (1.0 on three types and 1.3 on twelve; `dyn3` 1.70, `dyn12` 1.39): the element of a list of `dyn` values is still read with a reference, the test of `closure_is` is a value before the branch, and the switch is a tree over twelve tags. Item 9.656.

## The cost of an interpreter instruction (9.576, 2026-12-17)

Method: Windows, the compiler of origin main; the program runs under `siq run --no-opt` (the optimizer folds `fib` away) or `siq test`; the measure is the CPU time of the process (wall time on a machine shared with other builds varied by 10 to 25 percent between runs of one binary), best of 3 to 7 with the two binaries interleaved. Where the time goes comes from `siq profile --folded` on the compiler that runs the program.

Where an instruction goes (samples of the interpreter's own functions):

| program | `Interp.run` | `fast_bin` | `fast_step` | `pick` + `transfer` | pure shortcuts | builtins |
|---|---|---|---|---|---|---|
| loop of adds, 10 M turns (7 SIR steps a turn, 175 to 240 ns) | 38 % | 19 % | 17 % | 27 % | - | - |
| `siq test` of md2html (6.7 s CPU) | 37 % | 3 % | 24 % | - | 26 % (`fast_val`) | 3 % + `Str.starts_with` 3 % |

A native micro program shows what a step is made of: a `List` of an enum with an `Int` case, set and matched 50 M times, costs 10 ns an element against 0 for a `List[Int]`, so a box (allocation, free and the matches) is a third of a step; reading four lists out of a struct costs the same as reading one list four times (1 ns), so the plan arrays of `Kills` are not the price; a call with a `mut` parameter returns its parameters in a tuple in the SIR, and taking it out (`fast_val`, the jumps) changed nothing that can be told from the noise.

The limit that decides what can be built: `Interp.run` keeps a native frame of 440 bytes and `call` 40, about 580 bytes for each interpreted call, on the 8 MiB stack of a Windows executable (the Linux and macOS main threads have 8 MiB too). A build whose counter was 2,000,000 overflowed between 14,000 and 15,000 calls, so the counter's 12,000 has 20 percent of margin and any growth of the frame turns the limit into a stack overflow with another message (a variant whose `run` had 904 bytes died below 8,000 calls). `diff.rs` now recurses 11,900 deep on every backend; the frame is measured with `objdump` on a Linux build with `-g` (`sub $0x1a8,%rsp`, 424 bytes).

Built (one commit): the shared boxes of -256 to 1023 and of `true` and `false`; `fast_val` (pure reads for every `IBin`, index, `len`, conversion, field, tag, `Str.byte_len`, `Str.byte_at`, `wrap_*`); jumps that move their arguments one at a time in order; `switch_index`, `data_inst` and `builtin_at` taken out of `run` to pay for them in frame bytes. CPU ms before/after:

| program | before | after |
|---|---|---|
| `fib(30)`, no optimizer | 1062 | 1047 (cache alone 984) |
| 3 passes over 1 M bytes by index | 1438 | 1219 |
| push and two sums over 2 M elements | 1766 | 1656 |
| 10 M adds | 1344 | 1312 |
| md2html / regex_engine / sat_solver / lsm_store / bytecode_vm (`siq test`) | 6719 / 578 / 531 / 2812 / 406 | 6703 / 578 / 516 / 2828 / 469 (noise) |

The gain is 4 to 15 percent on programs made of lists, bytes and calls and none that can be told from the noise on the suites. Equal: the lines printed by the five suites (54 tests), the groups `std` 75, `sim` 25 (trace hashes), `corpus`, `diff` 12, `fuzz_diff`, `bounds`, `determinism`, `cli` 38, the compiler built by the new one is byte for byte itself (stage 2 and 3), and 11,980 calls on Linux (WSL). Not run: the Mac, wasm and the other targets (no code generator was touched: the change is Siqod source of the interpreter, and the frame is the one thing that depends on the host).

Tried, not committed: unboxed integers (a second frame of words for the values of a plain integer type, with kinds for constants, `IBin`, index, `len`, conversions, `wrap_*`, `List.set`, `push` and jumps that move words). 10 M adds 1469 to 1109 ms (-25 percent), a sum over a list -17 percent, `fib(30)` +18 (arguments and result boxed again, a second frame a call), a loop of closures +33, `md2html` 6312 to 6781 (+7), `lsm_store` 2875 to 3062 (+6), `sat_solver` +6, and `Interp.run` grew to 904 bytes. It helps a loop of integers and nothing the suites do; it also needs the frame budget of 9.635.

Not built: (b) flat `Bytes` (builtins are 6 percent of `md2html` at most; 9.636 keeps it for a profile that asks), (d) cheaper call frames (needs 9.635: calls without native recursion). What would move the suites is where the time is: the index, field, set and push shortcuts on lists and structs, that is reference counts and boxes of aggregates, which 9.635 and a measure of kinds executed (a counter in `run`, not built) come before.

### 9.212 to 9.214: elementwise float loops two lanes wide, vector stores in the versioning, the fixed trees (2026-12-17)

Windows x86-64 (Ryzen 9 5900X, shared with other test suites: every cell below is a minimum, and the A/A column of the harness says which are noise), `rustc` 1.100 `-O`, the Mac (Apple M1, shared), Linux under WSL (one lock of the slot). Program text: `bench/beat-rust/saxpy.sq`, `matmul.sq`, `dot.sq`, the new `dot_tree.sq` and the variants of `bench/perf/float/matmul_f64_tile.sq`.

**Audit, per element of `y[i] = a * x[i] + y[i]`** (instructions of the loop, read from a Linux build with `-g`): checked scalar loop 18 (three tests and branches, the make-unique test of the store, the counter); after P.13c 12 (the tests are gone, the make-unique test and a reload of `xs` from the frame stay); with this change 5.5 (11 for two elements: two `movdqu` loads, `movaps`, `mulpd`, `addpd`, the make-unique test, the store, the counter); Rust `-O` 2.9 (23 for eight elements, SSE2, two loads and two stores to each pair, four chains, no uniqueness test). The factor `a` is splatted once before the loop. The 195 ms against Rust's 44 of 9.183 was therefore not the tests (9.184 had shown that) but one element at a time; the vector loop does the pair with one test of the list being unique in place of two.

**What the code does.** `opt.vector_loops` (after the versioning, in a stage of its own): an innermost counted loop of two blocks whose body reads `index_unchecked[.K]` of `List[Float]`s, does `+ - * /` and stores one element to each carried list at `i` or `inv + i` gets in front of it a loop that does two elements (`F64x2.load_unchecked.K`, `mulpd`, `F64x2.store_unchecked`); the old loop is the tail and the fallback. The test before it asks `0 < n` and `n <= len(ys)` (`inv + n <= len` for an index `inv + i`) for each stored list. `version_loop` also takes the tests out of a hand-written `F64x2.store`. Every lane is the scalar operation; the corpus (`compiler/tests/vector_loops.rs`: 19 kernels x 14 lengths x 3 kinds of data x 2 seeds, 24 random bodies, 60 traps) is equal on the interpreter, native with the pass, native with `--opt=all,novec`, on Linux and on the Mac.

**The suite** (`python bench/beat-rust/run.py --classes 8`, 15 rounds interleaved, Siqod / the better Rust twin; before: the compiler of main, three runs on a busy machine whose A/A was 3 to 9 percent; after: this tree, two runs, the better one has A/A within 2.4 percent except `saxpy` 7.4 and `matmul_f64` 14.9):

| row | before (ratio, three runs) | after (ratio, two runs) | after: Siqod ms / Rust ms (second run) |
| --- | --- | --- | --- |
| `matmul_f64` | 3.57, 3.78, 4.07 | 2.07, 2.45 (1.91 in a noisy third) | 71.7 / 29.3 |
| `saxpy` | 4.47, 5.25, 5.97 | 2.60, 2.43 (2.14 in a noisy third) | 131.0 / 53.9 |
| `dot_f64` (sequential, reduction: untouched) | 1.09, 1.38, 1.54 | 1.07, 1.11 | 84.4 / 76.1 |
| `dot_f64_tree` (new row; the Rust twins compute the same tree) | - | 2.22 | 62.6 / 28.2 (Rust's SSE2 tree), 28.8 (idiomatic `chunks_exact`) |
| `matmul_f64_lib` | 0.84, 0.90, 1.00 | 0.75, 0.88 | 24.9 / 33.3 |
| `dot_i64`, `fib`, `sha256` | 1.9 to 2.3, 1.8, 1.2 | 1.78, 1.79, 1.21 | not touched |

`saxpy` is 195 to 131 ms and `matmul_f64` 112 to 72 ms (the first before/after pair of the day, equal-load: 112.3 to 62.7); `matmul_f64_lib` and the rows that are not elementwise float loops are the same bytes. Against Rust's own sequential `dot_f64` (76.1 ms) the opt-in tree of Siqod is 62.6 ms (0.82); Rust's tree in SSE2 (28.2 ms) is 2.2 times faster than Siqod's scalar tree, and this is open (9.648).

**The vector `ikj` of 9.209** (`matmul_f64_tile.sq` at 512, minima of 15 interleaved, quiet machine, old compiler / this tree without the pass / this tree): `plain` (the scalar loop, 156 / 148 / 111 ms: the pass takes it), `vec` (the hand-written `F64x2` loop over `j`: 139 / 105 / 107; faster than the scalar loop, which the item asked), `tile` 85 / 88 / 84, `packed` 65 / 63 / 66, `lib` 66 / 64 / 67 (the tile, packed and library kernels are the same: their tests were not on the path, as 9.209 found). Bits equal in all five.

**Linux (WSL Ubuntu, `flock` slot lock) and the Mac** (the corpus equal to the interpreter's output on both; minima of 7, not interleaved, shared machines): Linux `saxpy` 511 / 184 ms (before / after), `matmul` 314 / 117; the Mac `saxpy` 289 / 181, `matmul` 119 / 95.

**What did not change.** 93 programs of `bench/perf`, `scaled`, `float`, `gaps` and `bench/beat-rust` were built with and without the pass: 87 are byte for byte the same executable (`nbody`, `spectral_norm`, `fannkuch_redux` and every loop that is not on the list), 5 differ and each holds vector stores (`float/matmul_f64`, `matmul_f64_lib`, `matmul_f64_tile`, `beat-rust/matmul`, `saxpy`), 1 does not build on main either. The compile time of the compiler itself (`siq build selfhost/src/main.sq`, wall seconds, shared machine): 41.8, 27.0, 28.9 with the pass and 32.2, 28.3 without it (the third run was lost): within noise; stage 2 and stage 3 of the bootstrap are the same bytes.

**Not done, and why.** 256-bit lanes (a CPU test and a second copy of each loop, and the gain from one to two lanes was 1.5 to 1.7 on an L2-resident loop); `Buf[Float]`, `F32x4`, negation, `sqrt`, `min`, `max` and select loops; the SSE2 form of `dot` and `sum_tree`; the corpus on AArch64 Linux, Android and iOS; `siq fuzz --native` with the pass on (`fuzz_diff` ran). All in 9.648.

## 5.12w1 to 5.12w4: libraries of the program's own, code reload, notices of the system (2026-12-17)

**What a library costs.** The entry of an export is the C entry of `Ptr.of` plus an owner word (a thread id compared, an atomic add, a subtract at the end) and the record of a step that contains traps (nine words pushed, one stored and one restored); not timed apart from the call. What was measured: the 20 rebuilds of `hot_lib.rs` (a build of the logic, then the host loads the new copy and goes on from its state) take 14 to 22 s in all on Windows, 5 to 8 s on the Mac, which is the builds; a library that the host loads and frees 200 times does not grow the process (`unloading_gives_the_memory_back`: the allocator's chunks are chained and given back at detach); the executables of every target are byte for byte what the compiler before wrote (a compiler built from the commit before and this one, on three programs for `windows`, `linux`, `linux-arm64`, `macos` and `android-x64`).

**Polling against the notices of the system** (`compiler/tests/notify/measure.sq`; one run on each machine, the machine idle; the look of a `Watcher` over `dir/*.txt` with the files unchanged, 50 looks; the look of a `Notifier` is `poll_with` with nothing to report, 2,000 looks):

| | 1 file | 100 files | 1,000 files |
|---|---|---|---|
| Windows 11, Ryzen 9 5900X: a look by polling | 0.22 ms | 12.6 ms | 101 ms |
| Windows: a look of the notifier | under 1 us | 10 us | 47 us |
| Linux (WSL2 Ubuntu, files in /tmp on ext4): a look by polling | 0.04 ms | 5.1 ms | 28 ms |
| Linux: a look of the notifier | under 1 us | 4 us | 38 us |
| macOS 27, M1: a look by polling | 0.27 ms | 0.95 ms | 8.6 ms |
| macOS: a look of the notifier | 13 us | 12 us | (over 256 paths: it polls) |

The 40% below is derived from the time of a look (not a measured CPU time). The look costs about 0.1 ms a file on Windows (`fs.metadata` opens the file), about 9 us on macOS: polled every 250 ms, 1,000 files are 40% of a core on Windows and 3% on macOS; with the notice of the system an idle frame costs a non-blocking call. **Latency** of a change, five edits (a write in place, a file made two directories down, a rename over a file, a removal, a file made again): 0 ms on average and 1 to 2 ms at worst with the notice (the clock has millisecond steps), against 125 to 155 ms on average and 250 to 360 ms at worst polled every 250 ms (half the interval on average, the whole of it at worst), on the three. The notice is opt-in: `poll` is unchanged, since a call into the system is `!ffi !unsafe` and a test with a fake clock means what the numbers say.


## The ten programs of an outside run (9.677 to 9.681, 2026-12-17)

An outside model wrote ten classic benchmark programs the plain way, with no tuning, and timed them against idiomatic std-only Rust (`rustc -O`); they are `bench/ai-written` (`python run.py` prints the table). The cliffs were in four of them; a user or a model does not tune, so the compiler and the library must not punish the natural form.

| program | before (outside run) | after | what it was |
|---|---:|---:|---|
| `regex_redux` | 48.1x, 861 MiB | 4.1x, 174 MiB (N = 10 million, CPU time); 19.7x to 2.1x at N = 2 million, interleaved | Pike VM allocating per thread, a text per character in the program |
| `nbody` | 29.5x | 29.0x to 6.2x (3.8 million steps, interleaved, loaded machine) | a count taken and given back on every row read, four on every row store |
| `spectral_norm` | 2.49x | 1.84x to 1.32x (CPU, N = 4500); 1.93x to 1.42x (interleaved, N = 2000) | a float sum spilled to the frame, an invariant branch inside the loop |
| `reverse_complement` | 2.52x | 2.40x (not fixed) | mispredicted `match` on random bases, 8-byte `Char`, checked arithmetic |

Method: Windows x86-64, the minimum of 5 to 7 runs, the Siqod builds of the compiler at origin main (before) and of this tree (after) and the Rust twin run in the same rounds, A B R A B R, because the machine was shared with other builds and suites (single figures moved by 20 to 30 percent between rounds; the ratios in a round did not). Output equal in all runs.

**`nbody`.** `b[i][k] -= a * b[j][6]` on a `List[List[Float]]` is, before the reference counts are made: `index` of the row, a placeholder `list()` stored in its slot so that the row has one owner, `List.set` of the element, `List.set` of the row back. The row's count was changed four times on one word (taken, given up by the placeholder store, taken by the store back, given up), each a read-modify-write that waits for the one before it, and every read `b[i][k]` took and gave back a count too: about 3,600 cycles for a step of 10 pairs against Rust's 120. Two changes. The row read out of a list of lists takes no count when the list stays alive after the read (`rc.borrowed_loads`, as texts, `dyn` values and closures did): 1,087 to 780 ms at 1 million steps. The five instructions of the store become one `List.put2(xs, i, k, y)` (`opt.nested_sets`), done in place after the two bounds tests when the list and the row are both unique, and out of line, as the five were, when not: 780 to 220 ms. The step was 1.3 us and is 0.36 us (Rust 0.06). Left: the pointer of the row `b[i]` is loaded again for every access (a cache of it within a block, the next 2x), the uniqueness test is made for every store (it can be hoisted like the bounds tests of P.13c), three levels and rows of texts keep the old form. The hand-written layout of `beat-rust` (1.13x) is still the way to the last factor.

**`regex_redux`.** Two causes. The program builds its input with `letters[i].to_str()` for every character and `join`: 96 bytes a character and 0.6 us each; an ASCII `Char.to_str()` is now one of 128 static texts and `join("")` takes one slot a piece (peak 861 to 174 MiB, the rest is the program's own list of 10 million texts). The engine, `std.regex`, was a Pike VM that made a tuple and a list for every thread and a table for every `run`, and decoded every position: 0.5 us for a character and a pattern. Loop-free patterns (alternatives and classes, the nine patterns of the program) are matched by backtracking in order of priority, which gives the same first match and the same groups; a step budget for a start sends the run to the old VM, so the linear guarantee stays; a first-byte set skips the positions that cannot begin a match; `Regex.count` counts without a list of matches. 41.9 s to 3.5 s CPU at 10 million characters (Rust 0.86 s). Left: a second-byte filter, and the program's list of texts.

**`spectral_norm`.** Two causes in the inner loop `s += a * x[j]`: the sum lived in a frame slot (the allocator took a value's interval as the hull from its first to its last place in block order, and the exit block, which holds the call that stores the sum, is placed before the body, so the call lay inside the hull of a value that is dead after it; a float has no callee-saved register), and `let a = if trans {..} else {..}` was a branch and a join on every pass. `codegen.exact_crossing` asks the real liveness at each call, and `opt.unswitch_loops` decides the invariant branch once before the loop. What is left is the checked integer arithmetic of the index and the divisions that Rust vectorises.

**`reverse_complement`, profiled and not fixed.** `rc` 48 percent, `dna` 33, `main` 19. A lookup table in place of the 4-way `match` takes 630 to 474 ms at 40 million: the mispredicted branches on random bases are 25 percent. A `List[Char]` is 8 bytes an element (Rust 1), arithmetic is checked, `push` has no reserve. The next steps are not cheap: an if-conversion of a `switch` whose arms are constants (`select` in five back ends), one-byte `Char` and `Bool` lists (a flat-list extension), a reserve for `push` loops of known count.

**Two more from another outside profile.** `xs.zip(ys).map(f).sum()` spent 44.8 percent in `List.zip` and 42.2 in `List.map`: `opt.fuse` now has `zip` as a first stage, a pair of numbers as an element and the shorter list as the end of the loop, so the three calls are one loop with no list (1 million calls of 64 elements: 847 to 92 ms). The serial `F32` dot product is not a bounds-check cliff (they are out of the loop when the count is a number, a parameter or `0..xs.len()` of the same list; with two lists one stays, about 4 percent); `F32` is computed in a double and rounded after every operation (`cvtsd2ss`, `cvtss2sd`), so the chain `s = round(s + p)` is longer than an `addss` (97 ms in `Float`, 168 ms in `F32`). The fix is `F32` values in an xmm register as single precision with the same bits as today, and it touches every load, store, call and conversion of the code generator: not done.

**`std.ui` (5.6f5), `compiler/tests/ui/src/bench.sq` by `siq bench`.** A screen of about 1000 nodes (110 cards of nine nodes in a grid) at 1280x800, native, Windows, x86-64, the machine busy with other work; medians. First frame (body, layout, semantic update, damage): 3.8 ms, 50 529 allocations and 8.5 MB. A steady frame of the same screen (the difference of 21 and 1 frames, divided): 3.8 ms, 48 800 allocations, 8.1 MB (budget of design section 10: 0.3 ms for the body and 1 ms for diff and layout, and none allocated: not met, see below). Full repaint 1280x800: 14.9 ms at 1x (min 11.9), 43.5 ms at 2x (min 34.7), 108 000 allocations, 38 MB. Repaint after one label changed: the damage is a rectangle of the label and its margin; the difference to a full render is inside the noise of the machine (21.3 ms for render and repaint together, 19.8 for render and an empty repaint). Where the allocations are: a node is one heap object (the list holds pointers), the tuples of layout, the `Shared.lock` closure of each call, the ordered map of identities. They wait for flat lists and tuples (other tasks); the texts were already moved out of the nodes (halved the allocations). Targets: item 5.6f7.

## F32 as single precision in the registers (9.720, 2026-12-18)

The remaining cost of 9.680: the serial `F32` dot product `for i in 0..w.len() { s += w[i] * x[i] }` (the loop an inference program lives in) took 115 ms for 1 million calls of 64 elements against 38 ms for the same loop in `Float` on the day of the measurement (the 168 and 97 of 9.680 were another machine, the ratio is the same), because an `F32` was a double that is always a single and every `+ - * /` was rounded by `cvtsd2ss` and `cvtss2sd`.

**What was built** (`codegen.sq`, `x64.sq` and one line in `regcheck.sq`; the SIR, the interpreter, the runtime, the layout of lists, fields and closures and the calling convention are as they were): the location kind `LocXmmS`, where an `F32` lives when the allocator gave it an xmm register (the register is a single, in the low 32 bits). Every other place that holds an `F32` holds the double. A move between the two forms converts (`mov_loc`, `load`, `store`, `fload`, `fstore`: a value in a frame slot, a general register, an argument or return register or a list or field is read and written as a double, so the 40 sites that read a float where it lives needed no change: `xmm_of` is -1 for an `F32` in a register and they take the converting way). The single form is used by: `+ - * /` (`fbin32`: `addss` ..., AArch64 three-operand `fadd s` ..., RISC-V `fadd.s` ...), the compares (`ucomiss` for the branch and for the value), `F32.round` (a copy, and nothing when the result is in the register of the operand: the allocator hint and `regcheck.reuse_ok`), `F32.bits`, `F32.from_bits`, the conversions to `F32`, the splat and the lane read of `F32x4`, and the load of an element of a `List[F32]` (`xorps` and `cvtsd2ss xmm, [mem]`) and of a `Buf[F32]` (`movss`). Two findings on the way: the conversions keep the upper part of the destination on x86-64, so each conversion of a loaded factor waited for the last write of its register and the loop was a chain of a conversion and a product (`xorps` before the conversion: `cvt_s`, `cvt_d`; the first version of the single loop, without it, took as long as before); and a parallel move has to compare registers, not locations, because the argument register that a double is moved into is the register in which a single of another value may still be (`same_reg`, and a cycle is saved in the form the register holds).

**Bits.** A single operation rounded once is what the double operation rounded once was for `+ - * /` (53 >= 2 * 24 + 2), so no result changes and the test is that. `compiler/tests/f32_single.rs` runs `lib/f32_single.sq`, which prints a hash of the bits (`F32.bits`, a NaN as the canonical one) of every operation over 900 edge pairs (30 bit patterns against each other: both zeros, subnormals, the smallest normals, one and its neighbours, powers of two from 2^-24 to 2^127, the largest finite of both signs, both infinities, quiet and signalling NaNs) and 140,000 random pairs of three kinds (any bits, exponents near one, small integers): `+ - * /`, constants in the expression, a negation, the chains `s += a * b`, a product and a quotient, a chain across a call, the six compares as branches and as values, recursion, eleven arguments (stack), values across calls, sixteen values live at once, fields, a `Buf`, the conversions from `Int` (including above 2^53, where the double and then the single is the rule that stays), to `Int`, `Float` and back (including doubles that round to subnormal or infinite singles), `abs`, `sqrt`, `fma`, `max`, `min`, `List.sum` and the lanes of `F32x4`. The expected lines were recorded by the compiler before the change and equal the interpreter's; the interpreter and the native program (with the optimizer, without, `--check-leaks`, `--verify-regs`) print them, and the same lines came out of the program built for Linux x86-64, AArch64 and RISC-V (qemu in WSL, with and without the optimizer) and for macOS on the Mac (AArch64, native). The same test fails on the compiler of main, as it must: it finds no `mulss` and `addss` in the images.

**Time**, minima of interleaved runs on one machine (the machine is shared and loaded: the numbers are for the ratios):

| program | before | after |
| --- | ---: | ---: |
| `bench/perf/f32_dot.sq`, `F32` dot of 64 elements, 1 million calls | 115 ms | 41 ms |
| the same loop in `Float` (not touched) | 38 ms | 31 ms |
| `c3_transformer` of the outside run (tiny model, 400 passes of 4 tokens, serial `F32` linear layers), tokens per second | 6,748 | 12,474 |
| `bench/perf/matmul_f32.sq`, n = 1024, `F32x4` over `List` / `Buf` | 273-348 / 223-256 ms | 275-311 / 202-275 ms (the noise) |

The checksum of the transformer (every logit of the pass) is the same before and after (5127241619200). `bench/ai-written/spectral_norm` has no `F32`. What is left of the dot loop against `Float` (41 against 31) is the two `cvtsd2ss` of the loaded factors: a list cell of an `F32` is 8 bytes, a double, and a cell of four bytes is a change of the layout that the runtime, the flat rows and the interpreter share (not done).

**Not done.** `F32.sqrt` is still `math.sqrt` of the widened value and a narrowing (the same bits; `sqrtss` needs the double result to be known to be only narrowed, or an intrinsic of its own in the interpreter, WebAssembly and every back end); the negation of an `F32` is a double operation; WebAssembly has its own code generator and the `f32` already. The FMA is not fused (`F32.fma` stays exact) and nothing is reordered.

## Frame slots: a smaller frame for every interpreted call (9.722, 2026-12-18)

Method: Windows, the machine shared with other builds and suites (a run of one binary differs from the next by 10 to 30 percent: every pair below ran interleaved, or at the same time, and the figure is the best or the median of the runs). The old and the new compiler are built by the same seed (`siq-inuse.exe`), stage 1; the time is the interpreter's own: a clock read around each top-level call, so the front end of `siq run` (80 s for `selfhost/src/main.sq`) is not in it. The check is `siq run selfhost/src/main.sq -- check examples/kvstore` (the command of R29); the six programs are `bench/interp/call_fib.sq`, `call_tak.sq`, `call_ack.sq`, `call_trees.sq`, `call_closure.sq`, `call_lists.sq` under `siq run --no-opt` (the optimizer folds the recursions).

What changed: the frame of a call had one slot for each value of the function, 63.4 on average for the check, and a call wrote about 16 of them (R29: 76 percent of each copied frame was never touched). `color_slots` gives values that are never alive together one slot (the blocks in reverse postorder, the lowest slot no live value holds, a result never in the slot of an operand of its own instruction, the parameters of a block distinct from each other and from what is alive at its entry); the function is rewritten with every operand, parameter and terminator argument as a slot; the in-order moves of a jump are decided on slots. The static prediction of the report was 7.8 slots a call, the count is 5.8.

| program | calls | slots a call, before to after | interpreter time, before to after | frame work of a call, before to after |
|---|---|---|---|---|
| check of `examples/kvstore` | 18.88 M | 63.4 to 5.8 | 39.07 to 33.52 s (-14 %) | 528 of 2,069 ns (26 %) to 85 of 1,775 ns (5 %) |
| `fib(30)` | 2.69 M | 11.0 to 4.0 | 715 to 660 ms (-8 %) | 81 of 266 ns (31 %) to 55 of 245 ns (22 %) |
| `tak(22,14,6)` | 2.49 M | 15.0 to 7.0 | 766 to 654 ms (-15 %) | 139 of 307 ns (45 %) to 86 of 262 ns (33 %) |
| `ack(3,7)` | 0.69 M | 20.0 to 5.0 | 231 to 216 ms (-7 %) | 150 of 333 ns (45 %) to 68 of 311 ns (22 %) |
| binary trees (8 of depth 14) | 0.52 M | 15.0 to 4.5 | 214 to 164 ms (-23 %) | 124 of 408 ns (30 %) to 65 of 313 ns (21 %) |
| closure loop, 1 M calls | 1.00 M | 5.0 to 4.0 | 382 to 390 ms (+2 %, no gain) | 58 of 382 ns (15 %) to 55 of 390 ns (14 %) |
| lists, structs, closures and a map | 0.52 M | 50.2 to 11.2 | 858 to 796 ms (-7 %) | 236 of 1,649 ns (14 %) to 84 of 1,529 ns (5 %) |

The times are the best of 11 runs of the six programs and the best of five pairs run at the same time for the check (the pairs: -12.4, -14.2, -13.6, -14.5 and -11.8 percent; the medians of the six programs, which the load of the machine moves more, were -4, -7, +17 (noise: 0.245 against 0.287 s), -12, +1 and +1 percent); an earlier form of the change measured on a quieter machine gave 35.5 to 30.2 s on the check. The closure loop has 5 slots a frame and 4 after, so there is nothing to gain and the figure says so.

The share of the frame work is the method of R29, a formula and not a timing: 40 ns for the allocation plus the slots times the cost of a slot over the measured time of a call. The cost of a slot was measured again on the coloured interpreter by the pad ablation of R29 (a frame of 64 slots more, interleaved, best of 7): 3.8 ns (`fib`), 6.6 (`tak`), 5.5 (`ack`), 5.6 (trees), 3.7 (closure), 3.9 (lists); 7.7 for the check is R29's figure, not measured again. What is left of the frame work is mostly the 40 ns of the allocation itself, which is why a pool of frames does not win (below). The gain on the check, 275 ns a call, is what the formula predicts for 58 slots less (300 to 440 ns) minus what the coloured frame adds to each step (a slot number to read for the result). `lists` gains little because that program spends its time in the builtins (sort, `filter`, `map`, `fold`, the map), not in calls.

Equal: stdout, stderr and exit status byte for byte, old compiler against new, on the check (78,623 bytes of diagnostics), on the six programs with and without the optimizer, on a recursion 11,900 deep and on a runaway recursion (the same message and the same 84,045 bytes of trace) and on `compiler/tests/frame_slots/swaps.sq`. The interpreter runs at compile time, so the same is shown by building the compiler with each other. Stage 2 equals stage 3 of the final tree (sha256 4ce5a885a634...); on the tree before the last rebase the new compiler built the old sources into the old one (66305049692f...) and the old one built the new sources into the new one (b66c4f53da43...), byte for byte. The recursion the interpreter survives before the host stack ends is 14,320 calls for the old and the new interpreter (a build whose limit was 2 M, bisected to 250), against the 12,000 that are counted; a first form of the change (two more fields in `Kills`, a local in `run`) had 13,476, which the packed kind, the table of rewritten functions in `Interp` and one local less in `run` took back.

Where else a call could lose: 9.635 asked whether a frame stack is worth building after the frame is small. Two experiments on the coloured interpreter, finished frames of 2,048 slots kept in a list and taken with no copy and no clearing (an upper bound that is wrong for lists updated in place), and the same with the used slots cleared on return, interleaved, best of 7, interpreter ms (coloured copy / pool without clearing / pool with clearing): `fib(30)` 789 / 895 / 739, `tak` 628 / 649 / 741, `ack` 204 / 265 / 245, binary trees 325 / 263 / 272, closure loop 422 / 543 / 492, lists 1,416 / 1,431 / 1,480; the check 33.7 s / 482 s / 38.5 s (the stale values left in a frame make every list update copy). Pooling wins on one program in six by up to 19 percent and loses or ties on the others, and the check gets worse: the copy of a frame of 4 to 7 slots is cheaper than the push and the pop of a pool written in Siqod. The frame stack is not built for speed (item 9.635).

Two programs that were already in `bench/`, interleaved, best of 7, interpreter ms (old to new): `bench/interp/calls.sq` 1,791 to 1,610 (-10 percent, median -13), `list_int.sq` 1,027 to 982 (-4, median +2: noise); their output is equal.

Checks of the colouring: a scratch build that tests, for every function the check runs, that no two values alive at a point share a slot, that a result differs from the slots of its operands, and that every value live into a reachable block was coloured before it: 1,326 functions, 105,754 values, 122,143 points, no violation. Mutants of the colouring (scratch builds): the jump test on value ids (the old `edge_plan`), parameters that do not hold their slots, live-in values that do not hold theirs: `frame_slots/swaps.sq` fails on each at once (a trap or a wrong line) and `fuzz_diff` fails on each (the interpreter of the mutant runs at compile time, so the generated programs fail to build); a result that takes the slot of an operand dying at its instruction changed nothing (not a bug). Not run: the Mac and wasm (the source of the interpreter is the only change). Linux (WSL Ubuntu, a compiler made from the sources by the Windows compiler with `--target linux`): `swaps.sq` equal with and without the optimizer, 11,900 calls deep gives 11,910, the runaway recursion ends with the same message after 12,000 frames of trace, and the host stack ends at 14,953 calls for the old and the new interpreter alike (limit raised to 2 M, bisected to 250).

## The allocator by size class: a census of twelve programs (9.732, 2026-12-17)


Question (R36 audit, M1): the allocator's blocks are `16 << class` bytes (13 classes from 16 B to 64 KiB) over a 16-byte header, so a payload of 17 to 48 bytes takes a 64 B block. Is the padding large enough in real programs for finer classes (four a doubling, 9.734) to pay?

Method. `SIQ_ALLOC_CENSUS=1 siq build --target linux` (hidden; x86-64 Linux; no instruction is added to any other build) makes `alloc` and `free` count by class the blocks allocated, the bytes asked for, the blocks live and the most live at once, and the program writes the table to standard error when it ends; `bench/perf/census.py` reads it, runs the program once in WSL (one thread) and reads the peak resident set (`VmHWM`) from `/proc`. Padding of a class is the block bytes that are neither header nor asked for, at the class's average over the run; the blocks live at the peak of each class are taken to be as padded (the peaks of different classes need not coincide, so the small heap below is an upper bound). The large blocks (over 64 KiB, their own mappings) have no class and are left out of the padding. Nothing was tuned; one run each, so the byte counts are exact and the peak resident sets are one sample.

| program (argument) | blocks | of 64 B or less | peak small heap MiB | peak RSS MiB | padding of the small heap | with headers | padding of the RSS |
|---|---|---|---|---|---|---|---|
| `binary_trees` (16) | 7,449,305 | 100% | 8.0 | 8.0 | 25.0% | 50.0% | 24.9% |
| `k_nucleotide` (4,000,000) | 608 | 14% | 0.1 | 7.0 | 49.5% | 50.1% | 0.9% |
| `regex_redux` (1,000,000) | 5,722 | 84% | 0.2 | 16.4 | 45.6% | 49.4% | 0.4% |
| `reverse_complement` (8,000,000) | 2,006 | 0% | 0.1 | 7.8 | 49.7% | 49.8% | 0.8% |
| `pidigits` (2,500) | 35,282 | 61% | 0.1 | 0.1 | 36.4% | 43.4% | 22.3% |
| `fasta` (2,000,000) | 66,725 | 50% | 2.2 | 5.9 | 26.5% | 38.2% | 9.7% |
| `beat-rust/tree` | 3,975,979 | 100% | 80.0 | 80.1 | 33.5% | 58.5% | 33.5% |
| `beat-rust/text` | 4,050,094 | 100% | 6.4 | 12.2 | 41.5% | 65.5% | 21.6% |
| `beat-rust/lookup` | 2,036 | 99% | 0.3 | 0.3 | 45.9% | 58.2% | 39.7% |
| `beat-rust/rows` | 1,000,025 | 100% | 61.2 | 84.1 | 0.1% | 25.1% | 0.1% |
| `tests/lib/compress.sq` (a std test) | 185,577 | 97% | 0.4 | 3.0 | 39.3% | 40.7% | 4.7% |
| the compiler building itself (`selfhost/src/main.sq`) | 470,581,971 | 85% | 1,100.6 | 1,896.5 | 33.5% | 54.2% | 19.4% |

(The first six rows are programs of `bench/ai-written`, the next four of `bench/beat-rust`; `pidigits` and `lookup` end before the sampler of the resident set looks, so their RSS is a floor. `k_nucleotide`, `regex_redux` and `reverse_complement` keep their data in large blocks: the small heap is a few thousand blocks.)

The compiler building itself, by class (blocks, bytes asked for, most blocks live, padding): 64 B 400,243,473 blocks, 10.8 GB, 13,452,831 live, 32.9%; 128 B 41,476,742, 2.6 GB, 1,408,726, 37.8%; 256 B 7,700,986, 63,988, 29.3%; 512 B 4,766,029, 26,458, 32.4%; 1 KiB to 64 KiB 16 million blocks, 31 to 32% each; 105,691 large blocks, at most 83 live. Eighty-five percent of its allocations are of 64 B or less and the 64 B class alone holds 821 MiB of the 1.1 GiB small heap at its peak.

Reading. Twelve rows. Padding is a third of the small heap in the programs that allocate objects (the compiler 33.5%, `tree` 33.5%, `text` 41.5%, `binary_trees` 25.0%, `fasta` 26.5%), and 25% or more of it in eleven of the twelve rows (`rows` keeps its data in large blocks and has none); six of those eleven (`k_nucleotide`, `regex_redux`, `reverse_complement`, `pidigits`, `lookup`, `compress`) have a small heap under half a MiB, so they say little. The headers cost as much again (a 32-byte payload is 50% header and padding in a 64 B block; a 48 B block would hold it exactly). The gate of the audit is "25 percent or more of the heap in two programs"; it can be read two ways, and both are given. As a share of the small heap, the memory the size classes hand out: met by the five programs with a small heap of 2 MiB or more (the compiler, `tree`, `text`, `binary_trees`, `fasta`). As a share of the peak resident set, everything the process holds: met by `tree` (33.5%), and `binary_trees` is at the line (24.9%), the compiler is at 19.4%, `text` 21.6%, `fasta` 9.7% (`lookup` and `pidigits` end before the sampler looks, so their RSS is a floor and their share is not to be trusted). The first reading is the one the question asks (what finer classes could change is the padding inside the classes), so finer classes (9.734) are justified; the second says what the user would see: a quarter of the memory of an object-heavy program, about a fifth of the compiler's 1.9 GiB (some 370 MiB of padding of its 1.1 GiB small heap, of which a table under 10% padding would give back about 270 MiB). What the census does not say: the speed effect (denser objects, more classes to find), and how the peak resident set of the compiler (1.9 GiB) divides between the small heap, the large blocks and the pages the system has not taken back.
## `nbody`, the second round: the tests of a row out of the loop (9.735 to 9.737, 2026-12-18)

The first round (9.677, above) left `nbody` with a list of lists read without a count and stored by `List.put2`, which asks the list and the row for their owners at every
store and loads the pointer of the row again for every access. Read with objdump (the Linux build): a pass of the inner loops `for k in 0..3 { b[i][k+3] -= a * b[j][6] .. }`
was 60 instructions, 16 of them tests (the bounds of the list, of the row, and for a store the count of the list and of the row), and the 12 reads that come before the loops
had their tests too.

Method: Windows x86-64, 4.75 million steps of `bench/ai-written/nbody`, the minimum of 9 runs, the compiler of origin main (before) and of this tree (after) and the Rust twin in
the same rounds, A B R A B R; the machine was shared with other suites (single figures moved by 30 to 50 percent between rounds, the ratios inside a round did not). The output
is equal in every run. Builds: `before` is origin main, `loops` is the guard before the counted loop only (9.735), `+ blocks` adds the unrolling of the loops that store into rows and the
guard before the straight-line block (9.736), `after` adds the constant index of the code generator (9.737).

| build | ms | of Rust |
|---|---:|---:|
| before (origin main) | 1,508 | 6.0x |
| loops only (9.735) | 1,350 | 5.4x |
| + loops written out and the block tested (9.736) | 1,331 | 5.3x |
| after (+ constant index, 9.737, and `thread_cond`) | 770 | 3.1x |
| Rust | 252 | 1.0x |

Two more interleaved runs of 9 on the same builds gave before 1,820 and 1,698 ms against Rust 352 and 352 (5.2x and 4.8x) and after 1,024 and 926 ms (2.9x and 2.6x): the ratio moved with the load of the machine, the order of the builds did not. The three first builds are those of the tree before its last rebase on main (the optimizer passes of the three items, without `thread_cond`'s fix, which the tree needs to keep its loops).

What each part did. (1) 9.735: `version_loop` (P.13c, 9.212) follows `List.put2`, and `opt.nested_scan` reads a loop of one body block whose row indexes are set outside it: one
`List.row_ok(xs, r, a, b)` for each pair of list and row that is stored over (the list and the row have one owner each, the row is as long as the counter and the constants need)
or `List.row_fits` for a row that is only read, before the loop, then a copy of the loop with `index_unchecked` and `List.put2u` (the store in place, no test); the loop that was
there is the way for a test that fails, so a trap keeps its place and its text. The inner loop is 30 instructions. (2) 9.736: the loops of `step` have a count of 3 and
were not written out (`List.put2` was not in `compute_builtin`); written out, the whole `step` is one block of 2,900 instructions, which alone is slower than the loops (every access
keeps its tests: 1.2 to 1.4 times), and `opt.version_blocks` gives that block the same guard: five `row_ok` before it and no test in it. A function that has such a guard is not
inlined (see below). (3) 9.737: of the 2,020 instructions of the block that the guard lets through 1,274 were `mov`, most of them `mov eax, 6` before an access and the constant itself
in a register; a constant index is now the displacement of the access (`mov r, [list + 24 + 8c]`, `cmp [list + 8], c; jbe` for the test) and a constant that only indexes a list is
not made in a register: 63 percent of the instructions were work that was not the program's. `nbody`'s row pointer is still loaded for every access in that block (one `mov` from the
list, with an address that is a constant): the cache of the code generator (`elem_ptr`) keys the pointer by the list value, and a chain of `put2u` is a new value for the same list.

Two findings on the way. A function that was versioned and then copied into a caller (inlining takes the optimized body of the callee) has its test before the count that
the call made: `let g1 = g0; let g2 = double_row(own g0, 1)` printed the changed row in `g1`, because the `dup` that `rc` inserts for the call comes after the test and the store went
through the copy (the program is `compiler/tests/places/row_loops.sq`, it found it in the first full run, and the 160 programs of `fuzz/rows.py` that were run on the build that had the fault did not: the shape needs the callee small
enough to be inlined and the caller large enough for the loops not to be written out). A function that holds `List.put2u` or `List.row_ok` is now `blocked` for the inliner and the
specializer (`opt.record`), and `rc.downgrade_unique_stores` turns the stores of a function back into `List.put2` if one is still given a list that is wanted after it (the safety
net; with the block taken out, `row_loops.sq` is still right and its function has `put2` where it had `put2u`). And the last change of main before this one, `opt.thread_cond` (9.20 S2e), took the entry edge of the
header of every loop that is inside another loop (`reaches(b, p)` is true for the entry of an inner loop, through the outer loop), so `for k in 0..3` was rotated and neither written out nor
versioned: `nbody` of origin main did not have its loops written out any more. The test is now that the predecessor cannot be reached without passing the block (`reach_without`), which is what
the comment of the pass says. Not done: three levels (`b[i][j][k]`), the cache of the row pointer, the loops of more than one body block, a row index that is not set outside the loop.

## 9.738: scalar replacement of local aggregates, audit (2026-12-18)

The R48 report puts flat-slot scalar replacement of tuples and small variants first. Measured on the optimized SIR (`siq sir`; every `tuple`, `struct` and `variant` and the uses of its value): no aggregate that stays in one function is left in the std.ui editor (397 tuples, 217 structs, 153 variants, all escaping) or in the ten programs of `bench/ai-written`; `sroa`, `vsplit` and `fold` of P.6 already do the work. Allocations of the editor (setup plus one frame, native, `siq bench`):

| compiler | allocations |
|---|---|
| before 9.735 (a debugger count by call site: 20,100 in the `(Float, Float)` of `Transform.apply`, about half of the rest in runtime list growth and copies) | 54,441 |
| current origin main (`Transform.apply` inlined) | 36,716 (26,310 for the setup alone) |
| with a rule that inlines small callees returning an aggregate that is taken apart (dropped) | 36,716 |

Nothing was built, so there are no time tables; the golden `a_result_and_an_enum_that_stay_in_one_function_are_not_allocated` (`compiler/tests/opt.rs`) keeps a local `Res` with `?` and a local enum free of allocation. What would remove more is a register return for float pairs, triples and variants (the ABI step of the report).

## 9.739: small plain aggregates returned in registers (2026-12-18)

A function that returns a tuple, a struct or a variant of numbers, `Bool`s, `Char`s and enums without payload (at most four words, the tag of a variant one of them) gives it back in rax, rdx, rcx, r10 (integers, tag first) and xmm0 to xmm3 (floats); the caller takes the parts it reads out in one move with the call and the object is never built (`codegen.agg_returns`, `agg_form`; the design and what it leaves alone are item 9.739). `SIQ_NO_REGRET=1` is the build without it. Windows x86-64, the machine loaded by other work (the times of one run vary by 10 to 20 percent; minima of 7 interleaved runs where a time is given).

Allocations (`siq bench --json` of the std.ui editor of the demos with `appkit`, setup plus one frame; the same program on the compiler built from origin main and on the one with the change):

| | origin main | with the change | with `SIQ_NO_REGRET=1` |
|---|---:|---:|---:|
| setup (`warmup`) | 41,484 | 26,145 | 41,484 |
| setup plus one frame | 58,215 | 36,578 | 58,215 |
| bytes, setup plus one frame | 31,778,204 | 30,393,404 | 31,778,204 |

The 21,600 allocations fewer are the `(Float, Float)` of `gfx.Transform.apply` (8 calls, none inlined on origin main: `siq sir src/main.sq --opt`) and the `Opt[Int]` of a few library functions. The 36,716 that 9.738 gives for origin main does not reproduce here; the 54,434 of the older `bin/siq.exe` on the same program does (the same method). What the editor still returns on the heap: aggregates with a heap field (`Res[gfx.Font, Str]`, `(Float, gfx.Canvas)`, the structs `ui_field.Edit`, `gfx.Image`, `ui_paint.Pt`), more than four words (`gfx.Transform`), the result of a call that is passed on (returned, jumped or stored) and the functions that are closure targets: that is the next lever, 101 of the 387 return sites of the optimized editor by shape.

Everything else, from the same compiler pair:

| measurement | origin main | with the change |
|---|---:|---:|
| allocations of the ten programs of `bench/ai-written` (`siq profile --allocs`, sizes divided by 500) | equal | equal |
| `bench/ai-written`, ten programs, 7 interleaved runs, minimum (sizes divided by 8): ratio new / old | | 0.93 to 1.08, the machine's noise; the images are the same size |
| `bench/perf`, 33 programs, 5 runs, minimum: median of the ratios new / old | | 1.010 (programs of 5 to 20 ms vary by 20 percent) |
| the compiler building itself (`siq build` in `selfhost/`, minimum of 7 interleaved runs): wall | 59.5 s | 60.6 s (+1.7 percent) |
| the same, processor time | 57.2 s | 59.3 s (+3.7 percent) |
| the same on the quiet minutes of an earlier run (3 runs): wall | 48.3 s | 48.8 s (+1.0 percent; 47.4 s with `SIQ_NO_REGRET=1`) |
| image of the compiler | 34,856,960 bytes | 35,085,824 bytes (+0.66 percent, the change and the work of others since) |
| stage 2 = stage 3 | yes | yes |

The build time of the compiler is inside the noise of the machine but the processor-time minimum is a little over the 3 percent that the task allows; the phases of the build that the change does not touch (effects, optimizer) move with the load in the same direction, and a build of the compiler by itself with the register returns off (`SIQ_NO_REGRET=1`) is 3 percent faster in the quiet run, so a few percent of it may be real (more moves around the calls of the functions the compiler returns small aggregates from); measure again on a quiet machine before relying on the figure.

Checked: `--verify-regs --check-leaks` on the build of the whole compiler; 1,020 programs of `compiler/tests/fuzz/aggret.py` (shapes of two to four parts of `Int`, `Float` and `Bool`, structs, enums, `Opt`, `Res`, 11 arguments, recursion, function values and closures over the same function, a result held across calls) on the interpreter, native with and without the optimizer, `--check-leaks`, `--verify-regs` and `SIQ_NO_REGRET=1`: 0 findings, and the wrong builds `SIQ_AGG_MUTANT=swap_int` and `swap_float` (the first two integer or float parts in each other's register) give other answers on 77 and 70 percent of them; 60 of them on `linux-arm64` and `linux-riscv64` under qemu, with and without the optimizer, 240 runs, equal; the Mac (AArch64 native): `agg_ret`, `bounds_exact`, `native`, `opt`, `rc`, `f32_single`, `regs_probe`, `fuzz_diff` green.
## The canvas of `std.ui` (9.749, 2026-12-18)

The terminal application of the outside review (200 by 50 cells at 2000x1040 logical pixels, native, Windows, x86-64, the machine busy with other work; `siq bench`, medians, the application's own lists of 10,000 numbers a frame included) built its screen as one `item` a row and drew its own raster: 23.6 ms (minimum 21.1) and 156,700 allocations a frame, 171,800 for a first frame. As a canvas of cells (`Ui.cells`, drawn by `gfx.Canvas.text_cells`) with a full render each frame: 16.9 ms (minimum 15.1) and 17,300 allocations a frame (13.9 MB), 28,800 for a first frame; with `rev` and one row `dirty` and a `repaint` from the damage: about 4 ms and 3,400 allocations a frame. The first version of the cell text, one `Canvas.text` and one `measure` a cell, took 181,000 allocations for the render alone (21 a glyph); `text_cells` takes a row in one pass over the glyph cache and makes one colour source for a run of equal colours: about 3 allocations a glyph. `compiler/tests/ui/src/bench.sq` has the same screen (first frame and render, a frame with one row changed and its repaint, an empty canvas of 2000x1040: 3.6 ms, 438 allocations, 9.5 MB, which is the surface itself).

## The size of a `std.ui` program on `x86_64-none` (9.785)

A program for a kernel of its own (`--target x86_64-none`) is read whole by the loader of SiqodOS (limit 1,048,576 bytes), and a process has a 2 MiB window for the image, the arena and the stack, so the image is a budget. The linker already drops what no one reaches; what is left is what the program reaches. **How to measure**: `siq build --target x86_64-none -g` adds the functions as local symbols of `.text` after the segments (their sizes; the image a loader reads is the first segment's `filesz`); `nm -S --size-sort` (or `readelf -sW`) lists them. The data is not in the symbols: it is behind the last function, the runtime, then the trace table (`codegen.trace_table`: 24 bytes a call site, the names of functions and files) and then the strings in `emit_strings` (a record is `ff ff ff ff ff ff ff ff`, the length, the bytes, padded to 8), so the big texts are found by walking those records. The test `the_image_of_a_lean_ui_program_stays_under_its_budget` (`compiler/tests/x86_none.rs`) builds with `-g` and, past its limit, names the biggest functions.

**Before (the tree of 9.767)**: the lean `std.ui` hello (one label, one `repaint`) 943,648 bytes, `os/user/ui_notepad` 1,091,320. Hello: functions 703,205, runtime 25,900, trace table about 85,000, texts 142,400 (the Inter Regular text in Base64 83,116; the Unicode tables that the field, the wrap and the painter reach: `cat` 20,035, `lb` 13,960, `gcb` 6,855, `bidi` 6,195, `bidi_mirror` 3,424, two small ones 2,168; the messages about 7,000). By module, hello: `ui` 281,530, `gfx` 148,321, `ui_paint` 88,727, `unicode` 52,335, `Map` 46,325, `ui_layout` 40,014, `List` 14,665, `ui_node` 9,652; the notepad adds `ui` +92,710 (the text field), `ui_backend` 13,793, `main` 10,896, `ui_field` +9,185.

**The 30 biggest items of the notepad before and after** (bytes; functions are what `nm` shows, data is the text in the image):

| item | before | after | what it is |
|---|---:|---:|---|
| `ui.resolve_events` | 90,165 | 42,657 | the events of a frame, hit tests, actions |
| `ui.finish_frame` | 74,535 | 72,615 | the end of a frame: layout, the semantic hash, the diff, the agent view |
| `ui.add` | 58,356 | 56,746 | adding a node to the tree (every widget call) |
| Inter Regular, Base64 | 83,116 | 39,476 | the face: `regular64` for `Ui.new`; `regular_z` (deflated) for `Ui.lean` |
| `ui.Ui.field_of.closure` | 33,508 | 28,301 | the text field widget |
| `unicode.line_scan` | 23,622 | 21,976 | UAX #14 line breaking (the wrap of text and fields) |
| `ui_paint.paint_node` | 21,272 | 15,678 | the painter's switch over the kinds |
| table `cat` | 20,035 | 20,035 | general category (the line breaker and the words of a field) |
| `ui.Ui.button_ex_of.closure` | 14,806 | 14,330 | the buttons |
| table `lb` | 13,960 | 13,960 | line break classes |
| `main` (notepad) | 12,535 | 6,800 | |
| `ui_layout.put` | 12,181 | 11,664 | |
| `ui.stamp` | 11,762 | 11,847 | the subtree hash of a frame |
| `unicode.bidi_para` | 11,155 | not linked | the bidirectional algorithm |
| `gfx.stroke_poly` | 11,306 | 6,249 | |
| `ui_layout.fit` | 10,934 | 10,813 | |
| `ui_backend.lib.apply` | 9,587 | 2,120 | |
| `gfx.Source.make` | 9,523 | 8,392 | |
| `ui_paint.Pt.icon_at` | 9,099 | 7,685 | |
| `ui_font.inflate_font` | 0 | 8,612 | the new small inflater of the lean face |
| `unicode.bidi_seq` | 8,123 | not linked | |
| `ui_paint.paint_rows` | 8,235 | 6,166 | |
| table `gcb` | 6,855 | 6,855 | grapheme clusters (the caret of a field) |
| `ui.begin_frame` | 6,820 | 6,632 | |
| `ui.mark_untrusted` | 6,004 | 5,804 | every frame |
| `gfx.Canvas.shadow` | 7,765 | 6,499 | |
| table `bidi` + `bidi_mirror` + the bracket table | 10,771 | not linked | |
| `ui_paint.paint_overlays` | 7,318 | 5,379 | |
| the trace table | about 85,000 | about 85,000 | see "left" below |
| the runtime | 25,900 | 25,900 | allocator, traps, the output routines |

**The steps and what each gave** (hello / notepad, bytes saved):
1. *The inliner for size* (`opt.SIZE`, set by `build.target_passes` for `x86_64-none` only): a callee of 4 instructions or fewer is copied at every call site, one that is called from one place only is still copied whole (a callee up to 150 is moved into its caller: the original is then dead and the linker drops it), no callee is copied into a loop because it is small, no leaf float helper is copied, and a function grows by an eighth at most (not by half). Alone: 943,648 to 855,416 and 1,091,320 to 982,960 (88,000 / 108,000), about 10 percent of the image; with no inlining at all the hello is 860,560 (the policy beats it: the single-site inlining removes calls and the original). The price is run time: small helpers of the painter are calls on this target (not measured on the machine: the kernel has no timing gate on the toolkit).
2. *The deflated Regular face for `Ui.lean`* (`ui_font.regular_lean`, `regular_z`, a private inflater `inflate_font`): the text of the face is 39,476 bytes and not 83,116; `std.compress` (inflate) is 30 KB of code and would have eaten the gain, the private one is 8.6 KB: 855,416 to 825,112 and 982,960 to 952,656 (30,300 / 30,300 net). The bytes are those of `Ui.new`'s face (test `the_deflated_lean_face_is_the_regular_face`: 1,248 letters, same advance and same picture). `Ui.new` is unchanged (no cost at start for the programs that have room).
3. *The bidirectional algorithm out of `Ui.lean`* (`Ctx.bidi`, `Pt.bidi`: the painter calls a function that the constructor gives; `Ui.new` and `Ui.surface` give `unicode.bidi_reorder_with`, `Ui.lean` gives the identity, so the program has no `bidi_para`, `bidi_seq`, the `bidi` tables and the mirror table): 825,112 to 789,704 and 952,656 to 918,680 (35,400 / 34,000). Documented in `Ui.lean`: a program that wants Hebrew calls `Ui.new` (it has the Hebrew face, too).
Total: hello 943,648 to 789,704 (-153,944), notepad 1,091,320 to 918,680 (-172,640, 129,000 bytes under the loader's limit).

**Not done, and why.** (a) The line-break (`lb`, `cat`: 34 KB of tables, 22 KB of `line_scan`), grapheme (`gcb`) and word tables are reached from the field and the wrap of a label; to cut them at the root the unicode calls of `ui_field` (12 sites that take no context) would have to go through a function the constructor gives like `bidi`: about 70 KB more for a program with no text field and no wrapped text, and a plain ASCII fallback for `Ui.lean` (a loss of the clusters of the caret). Left for the maintainer, with the figure. (b) The trace table (`codegen.trace_table`, about 85,000 bytes of the image: a trace of a trap names the function, the file and the line) is the biggest block that no program chooses; a `--no-trace` build for this target (a trap prints its message, with no `in NAME at FILE:LINE` lines) would save it: it changes what a panic prints on the kernel's console, so it is the maintainer's decision. (c) `ui.finish_frame` (72 KB), `ui.add` (57 KB) and `ui.resolve_events` (43 KB) are the biggest functions: they hold the agent port (`mark_untrusted`, `stamp`, the handle and the hash) and the semantic diff that every frame runs; splitting them into the part a frame needs and the part that runs only when an agent asked (`Ui.agent_view`, `Ui.handle`) is a change of the toolkit's core with its own tests (9.767 owns it). (d) The Hebrew face (4.9 KB) and the second weight are already out of `Ui.lean`.

## The targets of `design.md` section 14, measured (5.7, 2026-12-18)

**What.** `bench/targets/` (`run.ps1` for Windows, `run.sh` for Linux, `README.md`) measures the five rows of the table in `design.md` section 14 and
the memory and compile time of the compiler; every number is the minimum of 7 or more interleaved runs, a table whose minimum differs by more than
10 percent between the odd and the even rounds is repeated once with twice the rounds and is marked `~` when it still differs. **Measured at** commit
`02b6d0fb` (the `std.ui` figures move with the size diet of others), compiler built from that tree (`bin\siq.exe` as the intermediate seed, stage 1 =
stage 2 = stage 3). Windows 11, 24 logical cores, rustc 1.100.1 (`rustup which rustc`, not the proxy), Go absent on Windows; Linux in WSL Ubuntu with
gcc 13.3 and Go 1.22.2 (no rustc there: the Rust column of Linux is empty). **Load**: the machine was shared; the processor load was 44 to 64 percent
before and after every Windows table (other compilers and tests), 1 percent on Linux before. The machine was restarted during the work (an interrupted run was thrown away and repeated), so the first run of each table is cold in the file cache.

### 1. Memory (peak working set, MiB, `bench/ai-written`, the sizes of `run.py`, Siqod native against the Rust twin built with `rustc -O`, equal output)

| program | N | Siqod | Rust | Siqod / Rust |
|---|---:|---:|---:|---:|
| regex_redux | 10,000,000 | 177.4 | 13.2 | 13.42x |
| nbody | 19,000,000 | 3.2 | 4.2 | 0.76x |
| reverse_complement | 140,000,000 | 5.8 | 4.1 | 1.42x |
| spectral_norm | 4,500 | 3.3 | 4.2 | 0.81x |
| k_nucleotide | 140,000,000 | 5.1 | 4.1 | 1.23x |
| pidigits | 36,000 | 3.9 | 4.3 | 0.92x |
| fasta | 20,000,000 | 68.4 | 40.0 | 1.71x |
| fannkuch_redux | 10 | 3.1 | 4.1 | 0.75x |
| mandelbrot | 3,000 | 5.3 | 6.7 | 0.80x |
| binary_trees | 16 | 11.1 | 11.9 | 0.93x |
| hello world | | 3.1 | 4.1 | 0.76x |

The variation of the minimum was 0 or 1 percent everywhere. Linux (kernel `ru_maxrss`, Siqod only): regex_redux 162.0, nbody 0.4, reverse_complement 7.7,
spectral_norm 0.4, k_nucleotide 7.0, pidigits 0.6, fasta 66.8, fannkuch_redux 0.4, mandelbrot 2.1, binary_trees 7.9 MiB; hello world 392 KiB against 1,248 KiB
for dynamic C and 1,624 KiB for Go. The compiler itself (Windows): `siq check` of `examples/kvstore` 87.7 MiB (0.73 s), `siq build` 92.8 MiB (1.03 s); `siq check`
of the compiler (143,771 lines) 944 MiB, `siq build` of the compiler by itself (stage 2) **2,255 MiB**; the std.ui editor (811 lines) 123 and 181 MiB; `rustc -O` of a
Rust twin 60 to 71 MiB (the compiler process only, not the linker), `siq build` of a ten-line program 52 to 55 MiB.

### 2. Compile time (ms, Windows; cold = the first run, then the minimum of the rest; `~` = the minimum still varied by more than 10 percent at 14 rounds)

| program | siq check | siq build | rustc -O | rustc (debug) |
|---|---|---|---|---|
| hello | 325 / 244 | 398 / 363~ | 1131 / 741~ | 1014 / 755 |
| regex_redux | 1038 / 740 | 2507 / 1033~ | 4290 / 1397 | 1766 / 999 |
| nbody | 998 / 629~ | 1136 / 1033 | 1472 / 1175~ | 1234 / 1127 |
| reverse_complement | 841 / 657 | 931 / 881~ | 1248 / 1212 | 1265 / 1223 |
| spectral_norm | 752 / 752 | 954 / 954 | 2016 / 1448 | 1387 / 1387~ |
| k_nucleotide | 694 / 473~ | 1313 / 706 | 1876 / 898 | 2045 / 762 |
| pidigits | 560 / 474~ | 702 / 702 | 907 / 907 | 912 / 737 |
| fasta | 409 / 333 | 538 / 460 | 866 / 800 | 778 / 717 |
| fannkuch_redux | 423 / 418 | 673 / 593 | 796 / 796 | 904 / 736 |
| mandelbrot | 3340 / 2099 | 3734 / 2239 | 1096 / 741 | 819 / 716 |
| binary_trees | 872 / 697 | 1206 / 838 | 1692 / 1153 | 2052 / 1075~ |

This table was measured at 60 percent load and is noisy (the first draft of the same table, quieter, had `hello` at 115 / 229 ms and `nbody` at 403 / 687 ms for
`check` / `build`; use `bench/targets/run.ps1` again on a quiet machine before quoting a ratio closer than 1.5). Go does not exist on Windows here. Linux
(WSL, quiet: load average 0.2): `siq check` / `siq build` of hello 92 / 87 ms (cold 92 / 99), gcc -O2 249, gcc -O0 237, `go build` 2,407 with `GOFLAGS=-a` (no cache); the nine
ordinary programs 207 to 284 ms for `check` and 262 to 412 for `build`; **mandelbrot 2,283 and 2,439 ms on Linux as well**: ten times the others on both systems.

| larger packages (Windows) | cold ms | min ms | var % | peak MiB |
|---|---:|---:|---:|---:|
| std.ui editor (811 lines of its own plus the library), siq check | 1,752 | 678 | 5 | 123 |
| the same, siq build | 3,695 | 1,666 | 6 | 181 |
| the compiler (143,771 lines), siq check | 68,494 | 35,083 | 3 | 944 |
| the compiler, siq build (the full self-build, stage 2) | 114,405 | 53,223~ | 20 | 2,255 |
| `cargo build` (debug) of the frozen Rust compiler (44,666 lines), from scratch | 68,357 | 53,007~ | 17 | |
| `cargo build --release` (opt 3, lto, one codegen unit), same | 102,929 | 102,929 (7 runs, the minimum is the cold one) | 4 | |

Linux (WSL, the compiler cross-built from the same tree, tree copied to the VM's disk): `siq check` of the compiler 37,659 ms (cold 40,309), `siq build` 57,609 ms (cold the same;
median 62,803; variation 6 percent). Per line: Siqod checks at 244 us and builds at 370 us a line on Windows (262 and 401 on Linux); the Rust compiler of 44,666 lines needs 1.19 ms a line in debug
and 2.30 ms in release. The std.ui editor has a floor: `siq check` of ten lines costs 90 to 250 ms, of an editor 0.7 s, because the library the program uses is parsed and checked every time.

### 3. Binary size (bytes)

| program | Siqod | Siqod wasm | rustc -O | rustc s+strip | rustc smallest | Siqod / rustc -O |
|---|---:|---:|---:|---:|---:|---:|
| hello | 19,456 | 8,503 | 130,560 | 130,048 | 108,544 | 0.15x |
| regex_redux | 111,104 | 82,055 | 142,336 | 141,312 | 118,272 | 0.78x |
| nbody | 117,760 | 123,250 | 166,912 | 161,792 | 135,168 | 0.71x |
| reverse_complement | 31,232 | 13,742 | 140,800 | 138,752 | 116,224 | 0.22x |
| spectral_norm | 45,568 | 24,543 | 164,864 | 161,792 | 134,656 | 0.28x |
| k_nucleotide | 33,792 | 15,398 | 140,800 | 139,264 | 116,224 | 0.24x |
| pidigits | 62,464 | 35,883 | 144,896 | 143,872 | 119,808 | 0.43x |
| fasta | 35,328 | 16,273 | 142,848 | 141,824 | 118,784 | 0.25x |
| fannkuch_redux | 32,256 | 13,790 | 139,776 | 139,264 | 116,736 | 0.23x |
| mandelbrot | 92,672 | 93,544 | 144,896 | 143,872 | 120,832 | 0.64x |
| binary_trees | 32,768 | 14,033 | 140,288 | 139,776 | 116,736 | 0.23x |
| std.ui editor | 1,480,192 | | no Rust twin | | | |

"rustc smallest" is `-C opt-level=s -C strip=symbols -C panic=abort -C lto=fat -C codegen-units=1`. Linux ELF: hello 14,269 (gcc -O2 dynamic 15,960; gcc -Os -static -s 706,576; Go 1,893,809,
1,233,048 with `-s -w`); the ten programs 25,053 to 111,400. **The wasm module of a program was 220 to 330 KB, of hello 8.5 KB, at the first measurement (02b6d0fb)**: a constant piece of about 210 KB joined
in every program of the ten (the Siqod wasm column of the table is after the fix of item 9.791, found below).

**Wasm size after 9.791** (`siq build --target wasm`, the same ten programs, bytes, the outputs of the old and the new modules equal under node's WASI on every program; native images byte for byte the same). The cause: `task.host_drive`, the page's entry into the scheduler, is an `@export(host)` function of `std.task` and so a root of every module that links `std.task`, which a program that reads its arguments does; the whole scheduler (`task.sys_run`, `sys_wake_io`, `sys_io_del`, the timer and io heaps, about 190 KB of code) came with it, though nothing in the module started it. It is a root now only when `task.sys_page_run` is reachable without it (a `main` that waits on a page). What is left is what the program uses: `nbody` carries the inlined `step` (61 KB) and `energy`, `initial`, `mandelbrot` the SHA-256 and SHA-512 it hashes its output with.

| program | before | after | smaller by |
|---|---:|---:|---:|
| hello | 8,492 | 8,492 | 1.0x |
| regex_redux | 288,028 | 82,055 | 3.5x |
| nbody | 330,100 | 123,250 | 2.7x |
| reverse_complement | 219,815 | 13,742 | 16.0x |
| spectral_norm | 230,502 | 24,543 | 9.4x |
| k_nucleotide | 221,434 | 15,398 | 14.4x |
| pidigits | 242,087 | 35,883 | 6.7x |
| fasta | 222,377 | 16,273 | 13.7x |
| fannkuch_redux | 219,553 | 13,790 | 15.9x |
| mandelbrot | 299,234 | 93,544 | 3.2x |
| binary_trees | 220,059 | 14,033 | 15.7x |

### 4. Startup (hello world, 20 interleaved runs, process start to exit)

Windows: Siqod 13.65 ms (median 15.14), `rustc -O` 15.27 (17.57), Rust smallest 15.37 (17.34): the time is the operating system's process creation, the three are within 12 percent.
Linux (fork, exec, exit, ms): Siqod **0.27** (median 0.315), gcc dynamic 0.55, gcc static 0.41, Go 1.32.

### 5. The verdict on the claims of section 14

| claim | verdict | the numbers |
|---|---|---|
| Hello world binary under 100 KB | **holds**, five times under | 19.5 KB Windows, 14.3 KB Linux, 8.5 KB wasm; Rust 108 to 131 KB, Go 1.2 MB |
| Startup equal to C (no runtime) | **holds** | Linux 0.27 ms against 0.41 (static C) and 0.55 (dynamic C); Windows equal to Rust within the noise of process creation; 392 KiB resident against 656 and 1,248 |
| Binary size (not a row, asked by 5.7) | **holds** for native and wasm | native 0.15x to 0.78x of `rustc -O` for all ten programs; wasm 8.5 to 123 KB, 220 to 330 KB before 9.791 (the table above) |
| Memory within 10 percent of Rust | **holds on 6 of 10 programs and for hello world, fails on 4** | below 1.0 on nbody, spectral_norm, pidigits, fannkuch_redux, mandelbrot, binary_trees (0.75x to 0.93x); fails on k_nucleotide 1.23x, reverse_complement 1.42x (both about 1 to 1.7 MiB over a 4 MiB base), fasta 1.71x (+28 MiB), regex_redux 13.42x (+164 MiB) (item 9.771) |
| Incremental dev build, 100k lines in under one second | **does not hold; there is no incremental build** | a full check of 143,771 lines 35 s (37.7 s Linux), a full build 53 s (57.6 s Linux): 100k lines would take about 24 s and 37 s; a one-line edit costs the whole; `siq check` of ten lines has a floor of 90 to 250 ms. Against Rust: 3.2 to 6.2 times faster per line than `cargo build` and `--release`, and about 2 times faster than `rustc` on hello world (items 9.770, 9.772; 9.68 and 9.121 own the fix) |
| Run time 90 to 100 percent of C and Rust | not measured here (see the sections above and `bench/ai-written`) | |

**Not measured, and why:** Siqod against Go compile time on programs (no Go twin of the ten programs exists, only hello world: Go 2.4 s without its cache against 0.09 s); the Rust twins on Linux (no rustc in the
VM); AArch64 and the Mac (this item ran on Windows and WSL); a compile-time comparison of Siqod and Rust on the same 100k-line program (the only large Rust program here is the frozen compiler of 44,666 lines).

## Memory of the natural forms, audited (9.793, 2026-12-18)

**Audit** (Windows x86-64, peak working set, the programs of `bench/ai-written` unchanged, Rust twins `rustc -O`, minimum of 9 interleaved runs, outputs byte-identical to before and to Rust). Causes, found with phase probes and the allocator census (`SIQ_ALLOC_CENSUS`, 9.732): `regex_redux` is not the regex engine (the nine matches add about 10 MiB): the program builds `List[Str]` of 10 million one-character texts (8 bytes a slot, 80 MB) and `seq.join("")` made a second list of the same 10 million slots (`List.join` pushed every `"{x}"` into a `parts` list: 80 MB more); on Windows the doubling of the 64 MiB list also held the old and the new block at once (143 MiB for the generation alone, 91 with the fix below); on Linux `mremap` grows it in place and the join list was the whole excess (162 MiB). `fasta`: the lines of the last record (166,670 texts of 60 bytes, 128-byte blocks, 20.5 MiB) are freed when the record returns but the small heap keeps its chunks, so the final 20 MB interpolation copy sits on top of them; `join` also held a `parts` list (2.7 MB). `reverse_complement` and `k_nucleotide`: a `List[Char]` slot is 8 bytes for a base (100,000 bases a round: 800 KB a list, three alive, plus the doubling) against `Vec<u8>`. `bench/perf/crypto_speed` (770 MiB): `crypto.chacha20` built a `List[Int]` with one 8-byte number for each output byte (64 MiB of data: 576 MiB of list; hashes and AES-GCM were at 68 and 132 MiB). `bench/perf/cbor` (448 MiB for 50,000 records): not a leak; the program keeps five `json.Value` trees alive (the document, its CBOR value, `back`, `loose`, `parsed`), about 1.8 KB a record each in 32 to 128-byte blocks with 16-byte headers (padding is 9.734).

**Fixed at the root.** (1) `List.join` joins 4096 pieces at a time and then the pieces (one `join_all` as before under 4096 elements): no second list of all the slots. (2) `crypto.chacha20` (the portable path, which is the native one) writes a `Buf[U8]` and ends with `to_bytes`. (3) Windows list growth (`emit_list_push`): when the list is unique and its block is above `LC_KEEP` (10 MiB, so the block cache never takes it back) the copy goes 64 Ki elements at a time and the whole pages already copied are given back with `VirtualFree(MEM_DECOMMIT)` before the next piece; the first page (the header) stays. Linux and macOS grow by `mremap` and are unchanged.

| program (N) | before MiB | after MiB | Rust MiB | before / Rust | after / Rust | time Siqod / Rust before, after |
|---|---:|---:|---:|---:|---:|---|
| regex_redux (10,000,000) | 177.5 | 120.4 | 13.9 | 12.8x | 8.7x | 2.73, 2.54 |
| fasta (20,000,000) | 68.6 | 64.9 | 40.6 | 1.69x | 1.60x | 1.13, 1.14 |
| reverse_complement (140,000,000) | 5.9 | 5.9 | 4.8 | 1.23x | 1.23x | 2.26, 2.29 |
| k_nucleotide (140,000,000) | 5.1 | 5.1 | 4.7 | 1.09x | 1.09x | 1.37, 1.43 |
| `crypto_speed` (whole program) | 772.6 | 260.6 | | | | chacha seal 64 MiB 64 to 113 MB/s, open 71 to 108 |
| `crypto_speed`, ChaCha20-Poly1305 seal of 64 MiB alone | 644 | 196 | | | | |

(The k_nucleotide and fasta time differences are inside the noise of a shared machine, 3 to 5 percent between the two sets of rounds; the code those two run is the same but the join and the runtime growth path.) Digests, ciphertexts and the program outputs are the same bytes (`crypto_speed` prints them; the three Rust-equal outputs are compared in the run). Regression tests: `compiler/tests/memory_natural.rs` (the bytes `chacha20` asks the allocator for, 165 KB against 821 KB for 64 KiB of data, as a ceiling; `join` equal to a hand-built text at every length around the chunk).

**What stays, and why.** `regex_redux` 120 MiB: the program's own list of 10 million `Str` is 80 MB; Rust's twin holds a `Vec<u8>` of 10 MB. No library change can make a `List[Str]` smaller than a pointer a slot; the rest is the join (10 MB of pieces and 10 MB of result) and the cached large blocks (up to 16 MiB). The target of under 3x is reachable only by a representation change (a text of one byte is a pointer to a static now; a list of one-byte texts would need a packed list), recorded in 9.793. `fasta` 65 MiB: the freed lines stay in the small heap (returning whole free chunks of a size class to the system, and 80 or 96-byte classes, 9.734, are the two ways down; the 60-byte line costs a 128-byte block). `reverse_complement` and `k_nucleotide`: 8-byte `Char` slots, structural. `cbor`: five live trees by design of the program.
### C22: `std.jpeg` decode speed (6.6g1)

`siq run src/main.sq -- bench` (or the built program with the argument `bench`) in `compiler/tests/jpeg_enc` makes 1024 by 768 images with the test-only encoder (smooth gradient with noise, quantization table of steps 3 to 5 growing with the frequency, no tuning: the files are far larger than a camera's, 0.6 to 1.7 MB, so the MB/s of JPEG is not comparable with other decoders) and decodes each 5 times; the best time is reported. Windows x64, one thread, native (`siq build`), the machine otherwise idle, two runs:

| file | bytes | decode ms | Mpixel/s | MB/s of RGBA |
|---|---|---|---|---|
| gray baseline | 574,731 | 17.3 to 18.0 | 43 to 45 | 175 to 181 |
| 4:4:4 baseline | 1,724,558 | 52.4 to 53.4 | 14 to 15 | 58 to 60 |
| 4:2:0 baseline | 744,293 | 34.4 to 34.8 | 22 | 90 to 91 |
| 4:2:0 baseline, restart every 16 MCUs | 745,008 | 34.0 to 36.5 | 21 to 23 | 86 to 92 |
| 4:4:4 progressive, spectral selection | 1,732,699 | 55.3 to 62.4 | 12 to 14 | 50 to 56 |
| 4:2:0 progressive, successive approximation | 777,391 | 47.9 to 50.5 | 15 to 16 | 62 to 65 |

The decoder is the one of 6.6g (integer arithmetic in libjpeg's order, the same bytes on every target); nothing was changed for speed here. libjpeg-turbo with SIMD is five to ten times faster (not measured here: nothing may be downloaded). Not measured: Linux and the Mac, wasm.

## `std.regex`: a lazy DFA on bytes (9.802, 2026-12-19)

The Pike VM of `std.regex` made a thread a step: 2 to 4 MB/s on every pattern with a loop (`bench/regex`, 9.799). The search of a long text now runs in four parts. (1) The program is turned into one that reads bytes: a class, `.` and a literal become ranges of UTF-8 bytes at compile time (the splitting of `utf8-ranges`), so no loop decodes a character. (2) A DFA over sets of threads is built while the text is read: the threads of a state are kept in the order of priority and cut after a `Done`, the start thread is added at every place that starts a character until a match is seen, and the closure of a state is that of `Regex.add` (the same rule for a loop whose iteration was empty), so the first match is the Pike VM's; `\b`, `^` and `$` are read from the byte before (two bits of the state) and the byte after (the class of the byte that is read next, the end of the text a class of its own). It finds where the leftmost-first match ends. (3) A DFA over the reversed program, anchored at that end, finds where it begins (the smallest start of a match that ends there). (4) The groups, when they are asked for, come from the old matcher on the matched span alone (`Regex.run` from the start the DFA found), so `std.regex.Match` is unchanged. A literal at the head of the pattern (`https?://`, `Sherlock\w+`) is found by `Str.find_byte` first (16 bytes at a time) and the DFA starts there.

State. The two DFAs live in one `Dfa` kept in a `Shared` of the `Regex`: a call takes it (a call that finds it taken builds its own), searches, and puts it back, so there is no allocation in `matches`, `find` or the loops of `find_all`, `count`, `replace` and `split`, which hold one `Dfa` for the whole text. The cache has a byte budget: 2 MiB for a `Regex` (3/4 for the forward DFA, 1/4 for the reverse one; `Regex.with_cache_limit(bytes)` changes it, 1 MiB at least). When it is full it is emptied. A DFA leaves the search to the Pike VM or the backtracking matcher, for good, when states cost more than they pay: the cache was emptied before 32 bytes were read for each state, or (the matcher it competes with decides) a pattern with no loop and at most 64 ops, which backtracking runs at 25 MB/s and more, built 32 states with fewer than 256 bytes read for each, or any other built 1,024 states with fewer than 16 bytes for each. A search of fewer than 96 bytes (16,384 for a program with no loop) does not use the DFA, and neither does the interpreter, which has its own matcher (`fastk.sys_text`); `Regex.with_dfa_from(0)` makes every search use it (the tests and `fuzz.py --dfa` do). `Regex.find_iter(text)` gives the matches one at a time (`for m in re.find_iter(text)`), `replace` joins its pieces a few thousand at a time and `split` makes no `Match`.

Measured (Windows x86-64, native, 1 MB of the haystacks of `bench/regex`, minimum of 9 interleaved runs of the old and the new engine in the same minute, the machine shared with other work so the absolute numbers are lower than on an idle one):

| row | before MB/s | after MB/s | x | peak MiB before to after |
|---|---|---|---|---|
| `\w+` as a count (`word-ascii`) | 5.1 | 109.0 | 22 | 4.4 to 4.6 |
| `\b\w+\b` (`boundary-words-ascii`) | 4.6 | 113.2 | 24 | 4.4 to 4.6 |
| `[a-z]+`, many short matches (`many-matches-words`) | 5.4 | 112.6 | 21 | 4.4 to 4.6 |
| UTF-8 text, `\w+` (`word-mixed`) | 5.6 | 115.1 | 21 | 4.4 to 4.6 |
| `(?:ab?){300}c` on `a` * 1 MB | 0.3 | 179.7 | 570 | 4.6 to 6.7 |
| `(x+x+)+y` on `x` * 1 MB (the catastrophic family) | 1.2 | 643 | 537 | 4.4 to 4.5 |
| the nine regex-redux patterns (`dna-1`, `dna-5`, `dna-9`) | 73, 71, 55 | 625, 626, 617 | 8.5 to 11 | 4.4 to 4.6 |
| `findall-dna` (count of matches of `dna-2`) | 51 | 614 | 12 | 4.4 to 4.6 |
| `https?://[a-z0-9./-]+` (`url`), literal head | 142 | 2,639 | 19 | 4.4 to 4.6 |
| the literal `Sherlock` (`literal`) | 1,126 | 5,043 | 4.5 | 4.4 to 4.6 |
| `replace` of every word | 4.1 | 51.5 | 13 | 112 to 7.7 |
| `find_all` of `\w` (1,000,000 matches) | 5.1 | 14 | 2.8 | 167 to 118 |
| `[a-q][^u-z]{13}x` (a DFA of thousands of states: it leaves) | 47.1 | 45.8 | 1.0 | 4.4 to 4.6 |
| `[01]*1[01]{12}` (the same) | 2.2 | 2.0 | 0.9 | 4.4 to 5.2 |
| `a{1000}` on `a` * 1 MB (a DFA of 2,000 states built for 1,000 matches) | 372 | 143 | 0.4 | 4.6 to 7.6 |

`bench/ai-written/regex_redux.sq` prints the same lines as before (N = 1,000, 200,000 and 2,000,000; 0.33 s to 0.08 s at 2,000,000). Memory: `find_iter` of a million matches peaks at 4.5 MiB (the process alone is 4.4: the 1 MB haystack and the runtime); `replace` peaks at 7.7 MiB (the input, the pieces and the answer are all alive at the end: 2.4 times the text is the floor of any `replace` that returns a new text); `find_all` is a list of `Match` values (a `Match` is a record and its text, about 120 bytes), so a million matches stay at 118 MiB: the way down is `find_iter`, not a smaller list. Not done: a DFA that is built at compile time for tiny texts, a skip over a required literal that is not at the head (the head covers the rows above), a one-pass matcher for the captures (the matched span goes through the old matcher), and the 50 MB rows of `bench/regex` (`dna-1` at 50 MB reads 62 MB/s in the baseline taken while other work held the machine: the DFA was not the limit there).

## Fields written through a place that has an owner of its own (9.798, 2026-12-19)

`c.cur[i].f = v` where `cur` is a list that is a field of a `mut` struct, `s.a.b = x` and `s.a.n += 1` for a struct in a `mut` struct, and `l[i].f = v` for an element with a list or a text, copied the element or the inner struct (one allocation of its size, 424 bytes for a `std.ui` node) on every write. Three causes, each fixed where it was: the assignment read the list twice (so `elemfld` could not fuse `index`, `set_field`, `List.set`: `lower.sq` now takes the list of the store out of its container, as `xs[i] = e` always did), `rc.sq` made the `take_field`/`put_field` pair only when a library call or a call consumed the field (a `set_field` of it, and reads of its fields before that, count now), and `List.setfld.K` was made only for elements of numbers (any element now, when field K is a number; the copy takes a reference of each other field that is not). The bench of 1,000 writes (`compiler/tests/lib/inplace_fields_bench.sq`, allocations of the writes alone): struct in a `mut` struct 1,000 to 0, two levels 2,000 to 0, `c.cur[i].f` 1,000 to 0 (numbers and an element with a list), through a `mut` list 1,000 to 0, local list and struct 2,000 to 0. `std.ui`, 1,000 node screen: 20 steady frames after the first 399,265 allocations (main, with `ui.setf` and the other helpers) to 389,918 with plain field writes. Left: `s.cur[i].kids[j] = v` builds the placeholder of the element (the take of 7.19), one allocation a write.

## A row handed over as `mut` and stored at `k % c` (9.812, 2026-12-19)

`fn bump(mut xs: List[Float], k: Int) { xs[k % 4] += 0.25 }` called as `bump(mut g[1], i)` in a counted loop (the `bump_call` kernel of `bench/versus`) was `index(g, 1)`, a placeholder put in its slot, the read and the store of the row, and the row put back: two reference-count updates and four tests a pass, 4.0x Rust on x86-64 and 5.2x on the Mac. `nested_sets` now makes `List.put2` of it when the placeholder and the store have only constants, arithmetic, numeric functions and reads of the row between them (the row stays for its reads; the two tests stay in their order), and `version_loop` takes a nested access whose row index is a constant made in the loop (the test before the loop makes it again) and whose column is `i % c` for the counter and a constant `c` (the row must have `c` elements: reads `index_unchecked`, stores `List.put2u`). Min of 9 to 11 runs, 20 M passes, outputs bit-identical: `bump_call` 81 to 19 ms on x86-64 (Rust 20; `versus.py` 3.91x to 0.92x) and 194 to 45 ms on the Mac (Rust 37); `nested_inplace` unchanged (79 and 78 ms; 74 and 74 on the Mac), `nbody` and `spectral_norm` the same executables byte for byte. Left: the flat `fn bump(mut xs: List[Int]) { xs[0] += 1 }` on a list of its own is 1.08 ns a pass on x86-64 (about the latency of a store read again) and 2.06 ns on the Mac, where a loop of C that adds one to a volatile word runs in 0.31 ns; a test of the list before the loop and a store without tests (two builtins for every back end), or scalar replacement of the element (9.797 (a)), is the way.

## The cells of a list of lists that a block or a loop reads and stores by constants (9.814, 2026-12-19)

`b[i][j]` read in the straight-line block that `unroll` leaves (`nbody`: `step` is one block after its loops are written out) was, in the SIR that the guard of 9.736 lets through, `index_unchecked(b, i)`, `index_unchecked(row, j)` and a `drop` of the row, for every read, and `List.put2u` (the row loaded again, the store) for every store: 540 row loads and 540 element reads in the hot block. The machine code had no count and no test left (the `drop` of a borrowed row is not emitted), so the cost was the loads and the registers they took: about 1,100 instructions a step, 300 of them arithmetic. In a counted loop of unknown count over constant cells (`nested_inplace`: `g[0][1] += 0.25` 20 million times) the cells were loaded and stored through the list on every pass, and `version_blocks` (which ran first) had made the body a block with a test of its own, so the loop itself was not versioned and two `List.row_ok` were run on every pass. Three passes of `opt.sq` and an order:

- `cell_fwd` (in the rounds, after `elem_cse`): within a block, `index_unchecked(index_unchecked(xs, r), c)` with `r` and `c` constants is the value of the last `List.put2u` of the chain of `xs` that stored that cell (a store of another cell, with other constants, is stepped over; one that is not of constants ends the walk), or the value of an earlier read of the same cell of the list that the chain started from. An instruction that is not a constant, an operation of numbers, a read or a store of this kind ends what the block knows. The rows and elements that no one reads any more are taken out (`index_unchecked` is not `is_pure`: it is the pass that knows it cannot trap, because the guard is before the block).
- `cell_sink`: a block that has stores to cells by constants and nothing that can trap or has an effect keeps its stores for the end of its reads: each cell is stored once, with its last value, and the reads that are left take the row from the list that the first store took (the rows are the same objects in every version of the list) and one load of a row serves every cell of it. A block that reads a cell after a store to it, stores with an index that is not a constant, or lets a version of the list go anywhere else, is left alone.
- `cell_promote`: a loop of two blocks (a header that tests, a body that jumps back) whose body does nothing but the reads and stores of cells by constants and arithmetic that cannot trap keeps the cells in the parameters of the header: they are read before the loop from the list that enters it, the body takes and gives numbers, and the stores are made once, on a new block on the edge that leaves the loop (a use of the list further on takes the list that those stores make). The rows were tested by the guard that the versioning put before the loop and are the list's alone, so nothing else reads or writes these cells while it runs.
- `version_loops` runs before `version_blocks` (a loop that the loop guard can take gets one test before it, and its body is not a block of its own that tests on every pass). Of the 17 programs of `bench/ai-written` and `bench/versus/kernels` only `nbody` and `nested_inplace` change bytes (hash of the executables, the compiler of origin main against this tree: 15 are the same file); their output is the same.

**Result** (x86-64 Windows, Ryzen 9 5900X, minimum of 9 interleaved runs, the machine shared; the Rust twin built by `rustc -O` in the same run): `nbody` 1,141 against 453 ms (2.52x) before and 848 ms (1.87x) after; `nested_inplace` 75.0 against 20.8 (3.60x) before and 22.3 (1.07x) after; `spectral_norm`, `bump_call` and the other 13 programs the same executables. The hot block of `step` is 1,102 instructions before and 692 after (the arithmetic is 300 of them: 145 `mulsd`, 75 `addsd`, 60 `subsd`, 10 each of `sqrtsd` and `divsd`; Rust writes the ten pairs with packed operations and has about a third of that).

**Why not the flat layout.** `FLAT_BY_DEFAULT` (`build.sq`) is the layout of a `List` of structs of scalars (`--flat-lists`, 9.20): it has no meaning for a `List[List[Float]]`, whose rows are lists of their own with their own length and owner; a contiguous two-level layout would be a new type (a fixed array of arrays, `Array[Float, 35]`), not a flag. For a list that never grows, is not shared and is only indexed by constants the numbers can live in registers, which is what the passes above do inside a block or a loop; across calls (`step` is called 4.75 million times with the list as a `mut` parameter) they are loaded and stored once per call.

**Not done.** The cells of a loop whose index is not a constant (`g[i][k]`) are not promoted (a column that is the counter can name any cell of the row, so every cell of that row would be aliased); a body of more than one block (an `if` with a store in one arm); a loop that can trap in its body (an `Int` overflow: the stores are made on the exit edge only, so a trap would show the cells in the state of the loop's start). The `index_unchecked` of rows in `nbody` are still 3 (one for each row of the three read) and 12 stores; keeping the row pointers of the stores in registers would need a store into a row that is held (a new builtin) and is not started.

**AArch64 (the Mac, same section, 9.816).** The passes above are in the SIR and give the same code shape on every target; what was left on the M1 was the code generator. `nbody` was 3.56x of Rust there (1,826 against 513 ms) and the hot block was about 800 instructions where x86-64 has 690. Four changes in `codegen.sq` and `a64.sq`, all for AArch64 only: (1) `fbin`: when one operand of a float operation is on the stack (or a constant) it is loaded into d0 or d1 and the operation is still the three-operand form into the register of the result (`fmov d0, x; ldur d1; fmul d0, d0, d1; fmov r, d0` became `ldur d1; fmul r, x, d1`); (2) `math.sqrt` is `fsqrt` from the operand's register into the result's, no copy through d0; (3) a double that `fmov #imm8` cannot make is one load from the pool at the end of the code (as on x86-64), not a `mov`, three `movk` and a `fmov` at every use (309 `movk` to 24 in `nbody`); (4) the allocator takes d24 to d31, caller-saved registers that were never used (the numbers 24 to 31 of the float registers, `a64.fpr` leaves them as they are, `regcheck.xmm_ok` knows them; a vector pair is never put there), after the eleven it had, so a block with 35 live numbers spills less. Result (Mac mini class M1, shared, load 2 to 3, 9 rounds, `bench/versus/versus.py`, all 17 rows `equal`): `nbody` 3.56x to 1.97x (1,826 to 1,026 ms against 522), `nested_inplace` 3.37x to 1.05x (74.6 to 23.1 against 22.0), `spectral_norm` 1.49x to 1.49x, `bump_call` 1.22x, the other 13 rows within 0.02x of the figure before. Checks: the compiler built for macOS from this tree builds itself on the Mac and the file is byte for byte the one that the Windows compiler cross-built (`cmp`); 26 float programs of `compiler/tests/lib` give the same lines on the interpreter and as native code there, as before the change (the three that differ, `vec_equal`, `vec_loops` and a trap, differ the same way with the compiler of origin main); `nbody`, `spectral_norm`, `mandelbrot` and `tests/lib/cells.sq` run under qemu for AArch64 on Linux with the right output (`1.274219991`, `-0.169087605`, the md5 of x86-64's mandelbrot, the recorded lines). Not done: a store into a row that is held (the 12 stores of `nbody` each load their row), which is a new builtin.

## A `match` of constants is a table of bytes (9.817, 2026-12-19)

Audit of `reverse_complement` and `k_nucleotide` (x86-64 Windows, the Rust twin of `bench/ai-written` in `rustc -O`; the Mac is an M1). The brief named six suspects; read in the disassembly (`siq sir` and `objdump` on the executable) they are:

| Suspect | Finding |
|---|---|
| `List.push` is a call in the loop | No. The loop has the owner test (`cmp [list], 1`), the capacity test, the store and the length bump in line; the helper is called on growth only (a cold stub). |
| `rem`/`div` by constants | Already a magic-number multiply (`imul` by `0x3beead01fd6cbe91`, shifts), not `idiv`; on AArch64 `smulh`, `asr`, `msub`. The signed form carries the two instructions that fix a negative quotient. |
| bounds checks of `alphabet[seed / 34992]` and `s[s.len() - 1 - i]` | Present (a compare and a branch each, predicted). The first needs the length of `alphabet` and the range of the quotient, the second the form `len - 1 - i`; neither is on a dependency chain. |
| refcount traffic around `push` | The owner test only; no `dup` or `drop` of the list in the loop. |
| 8-byte slots | Measured below: 7 percent. |
| A branch per arm of the `match` | **The cost.** `match c { 'A' => 'T', 'T' => 'A', 'C' => 'G', _ => 'C' }` was a chain of compares on random data: a mispredicted branch every other element (the same in `count` of `k_nucleotide`: `match c { 'A' => 0, ... }`). A table of the same `match` written by hand (`List` of 20 chars) took `reverse_complement` from 1.82 s to 1.22 s. Rust's `match` is a lookup. |

The change: `opt.switch_table` (the last step of `optimize_core`). A `switch` on an `Int` or `Char` whose targets, the default too, only make a constant of 0 to 127 and jump to one join block with it, whose keys span at most 256 values and 16 for each arm, is the test of the range of the key (the code generators fold the two compares into one `lea` or `sub` and one unsigned compare) and then the byte of a text constant at `key - low`: `Str.byte_at` of a table made at the head of the function, so that its release (`rc`) comes after the loop and not at every pass. Nothing new in the SIR: the interpreter, `--no-opt` and the three native code generators run it as they run any `Str.byte_at`; `--target wasm` is left out (the pass is not run when the wasm flag is set). A `match` of results that are not `Int` or `Char`, of values over 127, of keys that are too far apart or of a target that does anything else stays a `switch`. Of the 17 programs of `bench/ai-written` and `bench/versus/kernels` only the two that have such a `match` change their executable (the library has none that qualifies). Tried and not kept: making the growth of a list of scalars not a call for the register allocator (`builtin_kind` 0 and `CoCallKeep` for `List.push`, as `List.set` has), which put the seed of `dna` in a register instead of a frame slot written and read at every pass: no measurable change (x86-64 `reverse_complement` 1.289 to 1.317 s, the Mac 1.716 to 1.757 s, `k_nucleotide` 0.989 to 0.978 s and 1.306 to 1.299 s: the slot is not on the dependency chain) and it changed the code of 12 of the other 15 programs.

Result (`bench/versus/versus.py --only reverse_complement,k_nucleotide --rounds 9`, minimum of 9 interleaved runs, 140,000,000 bases, outputs equal; x86-64 quiet, the M1 shared (load about 2) and quiet by the tool's reading; compilers built from `origin/main` and from the tree; the other 15 programs of `bench/ai-written` and `bench/versus/kernels` are the same executables byte for byte, so they cannot be slower):

| | before | after | gain | Rust | after / Rust |
|---|---|---|---|---|---|
| `reverse_complement`, x86-64 | 1,756 ms | 1,245 ms | 1.41x | 769 ms | 1.62x (was 2.28x) |
| `k_nucleotide`, x86-64 | 1,329 ms | 964 ms | 1.38x | 959 ms | 1.01x (was 1.38x) |
| `reverse_complement`, M1 | 2,330 ms | 1,732 ms | 1.34x | 926 ms | 1.87x (was 2.52x) |
| `k_nucleotide`, M1 | 1,698 ms | 1,302 ms | 1.30x | 632 ms | 2.06x (was 2.69x) |

The goal of 1.5x is not met, and the profile says why. What is left in `reverse_complement` is the dependency chain of two loops over `Int`: `dna` (`seed * 3877 + 29573`, then `% 139968`, then `/ 34992`: multiply, add, high multiply, three shifts and adds, multiply, subtract, about 14 cycles a pass, 0.62 s of 1.3) and the checksum in `main` (`(checksum * 31 + c) % 1000000007`, about 12 cycles, 0.43 s). `rc` itself is now 0.2 s (it was 0.77 s). The Rust twin does the same sums as `usize`, an unsigned remainder has no fix for a negative quotient (two cycles of the chain) and the overflow tests are not there; Siqod's `Int` is signed and checked, and neither `seed` (a parameter) nor the sum can be proved non-negative. Ranges for the loop parameters of `dna` and a `rem` of a value known to be non-negative (the checksum: `0` at the start, `rem` of a sum of non-negative values) would take the fix out of the chain of the checksum: about 7 percent of the checksum loop, 3 percent of the program; not done.

### Packed element lists: what they would cost, and what they would give

`List[Char]` and `List[Int]` hold 8-byte slots; Rust's `Vec<u8>` holds 1. The experiment that bounds the gain, with the form that exists: `bench/ai-written/reverse_complement.sq` written with `Buf[U8]` for `dna`, `rc` and the loop of the checksum (the same `match`, a table after this item) takes 1.157 s against 1.243 s for the `List[Char]` form (both built by the compiler of this item): 7 percent, at chunks of 100,000 elements (800 KB, in L2). The time is in the chains and the branches, not in the width of the slot. Where it matters is memory: a `List[Char]` of the whole input is 8 times the bytes of the text (`reverse_complement`, `k_nucleotide`: 5.8 and 5.1 MiB over a 4 MiB base are the runtime and the chunks, not the issue at this size); `regex_redux` holds a `List[Str]` of 10 million one-character texts, and a `Str` slot is a pointer: it stays 8 bytes in any packed design, so that program (14x of Rust in memory) is not helped by packing `Char` or `U8`.

What a packed `List[U8]` (`Char`: 4 bytes, `Bool` and `I8`/`U8`: 1, `I16`/`U16`: 2, `I32`/`U32`: 4) takes in this compiler. The element type is known at every list instruction (the SIR is monomorphic: after monomorphisation every `builtin List.push` has `List[Char]` for its first operand), so the layout can be chosen per instruction, by the element type, as `elem_flat` already does for `--flat-lists`. The runtime routines, which are written in assembler by `runtime.sq` once for all element types, are the cost:

| Place | Touches the element size | Work |
|---|---|---|
| `codegen.sq`: `List.push`, `List.set`, `index`, `index_unchecked`, `List.insert`, `List.remove`, `List.drop_at`, `List.zeros`, `List.sum`, `List.sum_from`, the fused push and set, `put2`, vector loops (`unchecked_read_k`, `vector_loop`) | 39 places with the scale 8 and the offset 24 | a width parameter on each (a load/store of 1, 2, 4 bytes, zero or sign extended by the type); the SIMD sum and the vector loops already work on bytes of `Buf` |
| `runtime.sq` helpers: growth (`emit_list_push`), `list_eq`, `slices`, `concat`, `Str.join`, `List.sort`, `insert`/`remove`, the copy of a shared list (copy on write), `drop` (nothing to release for scalars, but the walk must not read slots as pointers), `flat helpers` | 106 places with `8,24` | each helper takes the element width in a register or exists once per width; the count of the 24-byte header and the capacity in elements stay |
| `a64.sq`, `rv64.sq` (the same code generator, other encodings) | scaled addressing modes | `ldrb`/`ldrh`/`ldr w` with `lsl #0..2`; riscv has no scaled index: an add each |
| `wasm.sq` | 17 places that name `List.` (its own runtime written in wasm text) | `i32.load8_u`, `i32.load16_u`, ... and the scale of the address |
| the interpreter | none: its lists are values | nothing, but a test that the two agree, as for `--flat-lists` |
| the standard library (`core.sq`, `bytebuf.sq`, `bytes.sq`, `regex`, `json`, ...) | written over `List[T]` with the builtins | nothing if the builtins do it; `to_bytes`, `Bytes.of`, `Str.chars`, `Str.from_chars` become a memcpy or a widening loop |
| `--flat-lists`, `opt.flat_*`, `list_sroa`, `elemfld`, `vector_loops` | `List.fld`, `List.setfld`, `put2`: rows of words | untouched (they are for lists of structs and lists of lists); the new layout is for scalars only and must say so in `elem_flat` |
| FFI and the C layout (`cx.c_layout`) | lists are not passed to C | none |

Expected: `reverse_complement` and `k_nucleotide` about 7 percent (above); memory of a list of bytes or characters one eighth (one fourth for `Char`); a copy on write moves one eighth of the bytes. Cost: a change of the layout in every runtime routine and every back end, with the SIMD and flat passes agreeing, tested on four targets and the interpreter: weeks, and a risk to every program that uses a list. It is not worth it for the programs of this item. The packed forms that exist are `Bytes` and `Buf[U8]` (and the other `Buf` widths): a program that holds a long run of bytes or bases in a `Buf[U8]` has the memory of Rust today, and the twin above is as fast as the `List[Char]` form.

Ranked smaller wins that this audit found, none done here:

1. Narrow result types in `switch_table` (`match c { ... }` giving `U8`, `U16`, `Bool`): the join parameter is not `Int`, so the table is not used; a `Bool` result is the byte compared with zero. Likely the same gain as above for the programs that write `U8`.
2. Ranges for loop parameters and `rem` of a known non-negative value without the fix of a negative quotient: 2 cycles of 12 on every checksum and generator loop.
3. `Char.code` and `Str.byte_at` ranges (0 to 1,114,111 and 0 to 255) in `bounded_arith`: the `smulh` overflow tests of `checksum * 31 + c` go.
4. `Str.byte_at` of a table whose index is proved in range, without its bounds test (a builtin with the proof, three code generators): 3 instructions of 30 in `rc`.
5. A bounds test of `s[s.len() - 1 - i]` in a counted loop over `s.len()` (the form `len - 1 - i`; `access_shape` takes the counter plus a constant).
6. A select (`cmov`, `csel`) for the two-way `if` with constants whose test is data (`min`, `max`, `if x > y { a } else { b }`): not done, because a branch that is predicted is faster than a select and nothing in the SIR says which it is; the three-way and wider `match` has a table now.

## Columns in native traces, and allocations by function (2026-12-19)

Two small items of the profiler and trace tooling, audited together.

### `file:line:col` in the trace of a trap: measured, not done

The trace table of a native program (`trace_table` in `selfhost/src/codegen.sq`) has 24 bytes for each call site (offset, function, file, line, bytes of stack arguments, inlined call) and 16 for each inlined call (callee, call it is in, file, line). A column is not stored anywhere: `locate` and `position` keep `(file, line)` from `sir.line_of`, which could give the column too (the offset minus the start of its line) but does not. The words are 32 bits each and the line word has room for it (a line needs 20 bits, a column 12), so a packed column would cost no byte of table; it would still change every byte of every binary that has a table (the sites exist in every program that can trap) and the code that writes a trace, so the hashes pinned in `compiler/tests/expect/builds.txt` and every recorded trace would change with it. With a word of its own the table grows by 4 bytes for each site and inlined call. Measured with a throwaway compiler that wrote that extra word (the programs were not run; same sources, x86-64 and AArch64 code generators, bytes of the whole file):

| program | Windows | Linux x86-64 | Linux arm64 | macOS arm64 | wasm |
|---|---|---|---|---|---|
| hello | +0 | +0 | +0 | +0 | no table |
| nbody | +1,024 (0.83%) | +960 (0.83%) | +1,264 (0.95%) | +0 | no table |
| fasta | +0 | +136 (0.45%) | +136 (0.36%) | +0 | no table |
| regex_redux | +2,560 (0.69%) | +2,352 (0.65%) | +2,472 (0.59%) | +0 | no table |
| kvstore | +2,560 (1.23%) | +2,624 (1.26%) | +2,688 (1.07%) | +0 | no table |

The Linux column is the exact cost, 4 bytes a record (nbody has 240 records, kvstore 656); the others are rounded up by the file alignment of the format (a PE section of 512 bytes, the pages of a Mach-O) so a small table often costs nothing there. The cost is 0.4 to 1.3% of a program that has traps, nothing for one that has none (`hello`). Decision: not done here. The packed form costs no size, but it changes the bytes of every default binary, and the task that asked for it required the binaries of programs built without a new flag to stay byte for byte the same (the pinned hashes of `builds.txt` are the evidence the compiler gives for reproducible builds); the form with a word of its own costs the bytes above. If a column in a trace is wanted, do it in one change that re-pins `builds.txt` and the trap recordings (the packed form: no size, 12 bits of column, saturating at 4095, one printer change in the runtime of each target). A column under `-g` is free of that choice: the DWARF line program has a column register and the tables of `-g` are not in a default binary, so a debugger can have columns without a change of the default.

### Allocations by function in `siq profile --allocs` (9.80, in part)

`--allocs` had the program's totals only (`allocations: N (B bytes)`). It now also charges them to functions, from the same profile file and the same polls: the allocator samples, the poll that comes next puts the stack down.

How it works, and what it costs:

- Under `--allocs` (and only then: the allocator of every other build is byte for byte the same, checked on hello, nbody, fasta, regex_redux and kvstore for Windows, Linux, Linux arm64, macOS and wasm against a compiler built from `main`) every allocation counts down a word of the profiler's area; at zero (one allocation in about a 256th of those so far) the allocator adds the size to the words of its thread's stripe, and sets the thread's poll counter to zero, keeping the old value. The next poll of that thread (a function entry or a loop head: the code the sampler already has) calls `prof.sample`, which finds the notes, records the stack as a sample of allocations (`A` lines in `last.profile`: allocations and bytes it stands for, notes, thread, stack) and gives the counter back. No stack is walked in the allocator, no table is searched, and the polls cost what they did.
- The report has, for each function, the allocations and bytes of its own and with its callees (inclusive: a function counts once for a stack however often it is in it). The numbers are estimates, right on average: each note stands for the allocations of its interval and for its own size times that. On the Windows and Linux hosts: a program whose `big` loops 200,000 times, `small` 20,000 times (two allocations in each turn) and `outer` 50,000 times (two in each: a list literal and a library `map`) gives 400,626 / 40,834 / 98,758 against 400,000 / 40,000 / 100,000 made (the total estimated 540,218 of 540,004 counted); the same program with two threads that allocate the same gives 51% and 49%, total within 15% of the count (1.21 to 1.36 million for 1.2 million), also with four profilers running at once.
- Skid: a sample is where the next poll is, as for time. A function that is small enough to have no poll has its allocations charged to its caller or to the function it calls next (the list literal of `outer` above shows as `List.map`).
- Missing: a function with under about a thousandth of the allocations is not sampled most of the time (3,000 of 4 million). The first few hundred allocations of a run are all noted.
- Cost: the allocator does a decrement and a compare per allocation: 4 million allocations of strings take 156.0 M cycles against 155.5 M with the counting alone (median of five runs, single runs differ by 4%), with 2,880 samples: under 2%.
- What it changed in the profiler: the profiler's own allocations are no longer subtracted by taking the difference of the counters round a call (which counted the other threads' allocations in the time, a program with two threads lost up to half of its count); a word names the thread that is inside the profiler's locked code, and the allocator neither counts nor samples what that thread allocates. The write of the file is done after the lock is let go (a thread that flushed held it for the whole append and the other threads' notes were dropped: one of two threads had 5% of the allocations). Samples of the same stack are added in the buffer (a loop that allocates is one record).
- Not done: allocation sites by line (a function only: the line of the poll is the line of the function's hottest loop, not of the allocation), the interpreter (it has no profiler), a leak's site (`--check-leaks` is another mechanism), and `--diff` of two profiles (the other half of 9.80).

## Parity tests, conditional moves for selects, `lea` for products by 3, 5 and 9 (9.17, 9.43, 9.44 measured; 2026-12-19)

This is an optimization item: the binaries of every program that holds one of the shapes below change, the runtime and library code that is built into each program included (hello and `fib` are byte for byte the same; `nbody`, `fasta`, `regex_redux` and `kvstore` differ on Windows, Linux, Linux arm64 and macOS by a few `cmov`/`csel` in the list-growth helpers, none on wasm, which has no select; a wasm binary changes only where a program tests `x % 2^k == 0`). No hash is pinned to a binary, so nothing was re-pinned (`determinism`, `hashes`, `corpus` programs compare outputs). Self build: stage 2 equals stage 3 for the four native targets (`bootstrap`).

**What was done.**

- `opt.rem_test`: `x % 2^k == 0` and `!= 0` (either side, 2 up to 2^30, every integer type) is `x & (2^k - 1)` against zero. A remainder compared with another constant is not touched (`-3 % 2` is -1). Machine code: `analyze` leaves the `and` out when a comparison with zero is its only use and the code generator writes `test r, imm32` (x86-64; on AArch64 the `and` and `cbz` stay, the signed remainder sequence is what went away).
- `codegen.select_plan` / `select_branch`: a block that ends in a branch whose two sides only pass values to one join block (each side the join itself, or an arm of nothing but constants with no other way in) makes the parameters that differ `cmov`s (`csel` on AArch64) on the flags of the test, after the moves of the side that is the base. Nothing is computed in an arm, so nothing is speculated and no trap can move. Left alone: floats, more than three differing parameters, a join parameter in a frame slot, RISC-V (it compares at the branch), loop headers, profiled builds, and **a select whose result is carried round a loop** (below).
- `codegen.multiply`: a product by 3, 5 or 9 that needs no flag (proved in range by `no_overflow`, or a narrow type checked afterwards) is `lea r, [x + x*k]`. The `lea` three-operand add of 9.437 was already there.

**Numbers** (best of 7 to 11 interleaved runs; x86-64 Windows on a machine that other builds shared, so absolute times move by 5 to 30% between runs and only ratios within one run are meant; M1 macOS 27 over ssh, load average about 2):

| program | x86-64 before | x86-64 after | M1 before | M1 after |
|---|---|---|---|---|
| `collatz` (longest chain below 3,000,000; Rust 340 ms) | 816 ms | 635 ms (-22%) | 1,087 ms | 840 ms (-23%) |
| `m = if v < 0 {1} else {0}`, `clamp` and `sgn` on random data (`sel2`) | 762 ms | 661 ms (-13%) | 859 ms | 774 ms (-10%) |
| `scaled/dispatch` (its `pc < 0` clamp stays a branch) | 428 ms | 428 ms | 678 ms | 678 ms |
| `scaled/find`, `sort`, `parselong`, `hexb64`, `floattext`; `versus/kernels`; `ai-written` | within 3% | | within 2% | |

The `collatz` gain is the parity test alone on x86-64 (824 to 647 ms: the signed remainder was ten instructions on the critical path of a branch that mispredicts); the conditional move adds nothing there because its odd arm is `3*n+1`, a checked product and sum (9.44 below).

**The select that is carried round a loop stays a branch.** A first version converted every select. `scaled/dispatch` ran 19% slower (428 to 509 ms): its `if pc < 0 {pc = 0}` is never taken, so the branch is free, and the `cmp` and `cmov` made the next fetch `prog[pc]` wait two more cycles on every instruction. A running maximum has the same shape. The rule is the one the x86 backend of LLVM applies to its own `cmov`s: if the selected value is passed on a back edge, or the select's own edge is the back edge, the branch stays. The price is that a running maximum over data that is hard to predict stays a branch too (`if v > best {best = v}` over a rising sequence with noise: 465 ms as a branch, 288 ms as a `cmov`); without a profile there is no way to tell it from the clamp, and the clamp lost 19% where this gains 38%, in the opposite direction of what the loop-carried rule risks being wrong about. If a run time profile of branches ever exists, this is the first place to use it.

**9.44, the guarded trap, measured and not adopted.** Built: both arms of `collatz`'s diamond (at most three plain 64-bit instructions each: add, subtract, multiply, and, or, xor, shifts and divisions by constants) run in the branch's block, the condition waits in `r11`, every `jo` of an arm goes to a cold stub that re-tests it and traps only if that arm was the taken one, and a `cmov` picks the result. It gave the right answer on `collatz` (it was not taken further than that program, no suite ran with it) and it is not faster where it matters: `collatz` 653 ms as a branch against 626 ms (-4%) on x86-64, and 857 ms against 992 ms (**+16%**) on the M1, (the reason on the M1 was not investigated). The loop-carried chain `imul` (3 cycles), `add`, `jo`, `cmov` is longer than Rust's `lea` (which has no overflow check) and on x86-64 it only gets back what the mispredicts cost. The code was removed. What would change the answer: the overflow test of `3*n+1` by a range (an interval for `n` from a loop bound), which makes the arm a `lea`; then the plain rule above fires without a guard.

**Self tail call to a loop: audited, not done.** `gcd(a, b)` and `sumto(n, acc)` written with tail calls run in 539 ms and as loops in 400 ms (-26%), so the gain is real. The loop form changes what a trap shows: `siq run` and a native trap print one `in down at file:line` line for every active call (`down(5, 0)` traps with six of them above `main`), and a loop shows one. 9.151 and 9.83 already say the same (the loop form changes the stack depth that a trap shows, so it comes with the `@tail` guarantee), and the brief of this item keeps what traps show, so the optimization is left to 9.83, where the attribute makes the difference visible in the source. Dead-argument elimination (`fibcalls`: the `Str` parameter that only recursive calls read) is not done either: it needs the same call graph rewrite and gains only on a benchmark that was written to defeat the cache.

**Not done from 9.43:** `x % d == 0` by the modular inverse (for the 64-bit `Int` it needs three 64-bit constants, `movabs` for the inverse and for the two bounds of the signed form, about seven instructions against nine of the magic division; the 32-bit types would be four; not measured), dominator-scoped value numbering instead of the block-local `cse`, loop rotation.

**Tests.** `compiler/tests/ifconv.rs` with `tests/lib/ifconv.sq`: the output recorded by the interpreter without the optimizer, the same on the interpreter with it and with `--always-copy`, and natively with and without the optimizer and with the leak check (edges of `Int` and of the 8, 16 and 32-bit types, every value of the 8 and 16-bit types against `x - x / m * m`, negative remainders, a remainder with other uses, two and three differing parameters, a diamond that returns, an arm that computes), the `siq sir` text of each rewritten function, and, on x86-64, the machine bytes of `siq code` for the `cmov`, the `test` (and no `sar rax, 63`), the `lea` and the branch that stays. The output was also compared on AArch64 (M1) against the recorded file. The gate that ran with this compiler: `bootstrap`, `determinism`, `hashes`, `native`, `fuzz_diff`, `shake_diff`, `opt` (both of its native and interpreter comparisons), `opt_exh`, `boundary_values`, `spec`, `spec_trace`, `path_gate_table`, `codegen_regs`, `cli`, `expect`, `regcheck`, `agg_ret`, `f32_single`, `vector_loops`, `vector_regs`, `frame_slots`, `compile_stats`. The suites for the other targets (`linux_arm64`, `linux_riscv64`, `freestanding_riscv64`, `wasm`, `std`, `examples`, `x86_none`, `uefi`, `macos`, `ios`, `android`, `repro` and the rest of that family) pass too. Three suites are red with and without the change, with the same output from a compiler built from `main`: `corpus` (`llms.txt` is stale), `freestanding_riscv32` (`soft_f32_routines_are_written_only_when_used`) and `ctcheck` (four tests: findings in `chacha20`).

## `par_map` and its family over small work (2026-12-27)

`task.par_map` of 1,000 numbers with a closure of one product and one sum took 30 times a plain `map` with `SIQ_THREADS=1`, where no thread is woken, and more than 100 times with 24 threads.

**Where the time went** (`siq profile --allocs`, one thread, 60,000 calls over 1,000 elements): 2,016 allocations a call. Up to 1,024 elements an element is a part, and a part cost a tuple in the list of the cuts (`sys_parts`) and a list for its one result; making the parts, filling the lists and joining them were 46, 36 and 19% of the samples. The same call makes 8 allocations now. With threads each part also cost a tuple with its number and an `Opt` slot.

**What was changed** (`std.task` only; no signature, cut or order of the parts):

- One thread (or one part): `par_map` runs `map`, `par_filter` runs `filter`, `parallel_map_range` one loop; no cut and no list for a part. The scope is still opened, so the draws of `--sim` and `--sim-race` and the recorded trace hashes are the same.
- `par_reduce` has the cut it had (the bits of a float do not move) and no list of cuts, but it keeps the one list of partial results. Joining each part as soon as it is folded would save that list and change what a program can see: all parts are folded before the first join today, so the effects of `f` would come in another order, and a trap in an early join would be reported in place of one in a late part, on one thread only.
- With threads a thread gathers the results of short parts in lists of up to 1,024 (`PAR_BLOCK`) with the numbers of the parts beside them. One list for all that a thread makes was tried first and took twice the time of the old library for a million numbers (7.6 against 3.2 ms on 8 threads): the list doubles, and every doubling maps and copies new pages.

**Numbers.** Windows x86-64, 24 logical processors, other builds on the machine (total load 87% before and 100% after the run); the same compiler with the library before and after, runs interleaved, 6 runs of 80 rounds each; microseconds a call, least / median. `map` is the plain loop in the same program.

| threads, elements | `map` | `par_map` before | after | `par_filter` before | after | `par_reduce` before | after |
|---|---|---|---|---|---|---|---|
| 1, 64 | 0.1 / 0.1 | 1.5 / 2.6 | 0.3 / 0.5 | 1.5 / 2.6 | 0.4 / 0.5 | 0.9 / 1.6 | 0.4 / 0.5 |
| 1, 1,000 | 0.7 / 1.0 | 19.0 / 32.9 | 1.8 / 3.0 | 17.4 / 31.1 | 2.5 / 4.0 | 10.4 / 18.3 | 3.3 / 5.5 |
| 1, 10,000 | 7.0 / 9.6 | 33.2 / 54.9 | 15.9 / 24.5 | 33.9 / 60.1 | 20.9 / 32.1 | 14.4 / 26.3 | 5.3 / 9.3 |
| 8, 1,000 | 0.7 / 1.3 | 99.8 / 184.9 | 37.7 / 55.9 | 90.9 / 184.5 | 36.1 / 53.8 | 64.2 / 146.6 | 23.9 / 43.0 |
| 8, 100,000 | 71 / 114 | 330 / 576 | 186 / 329 | 569 / 853 | 222 / 336 | 133 / 274 | 58 / 96 |
| 24, 4 | under 0.1 | 3.3 / 23.3 | 3.7 / 17.5 | 3.3 / 23.7 | 3.6 / 18.0 | 3.1 / 23.6 | 3.1 / 17.9 |
| 24, 64 | 0.1 / 0.1 | 22.4 / 111 | 20.8 / 103 | 21.9 / 109 | 18.8 / 104 | 20.8 / 110 | 18.4 / 98.9 |
| 24, 1,000 | 0.9 / 1.3 | 111 / 268 | 49.5 / 100 | 98.0 / 289 | 49.2 / 95.6 | 73.2 / 228 | 31.6 / 92.3 |

After 5 ms of sleep before each call (the threads of the pool asleep), 1,000 elements, 24 threads: 237 / 950 before, 114 / 271 after. Over a million numbers `par_map` on 2 to 8 threads has about the least time it had (0 to 16% more, by the run); its median came out 3 to 28% above the old one in two short runs on a machine at full load, and 4% above in 400 calls on 2 threads (6.6 against 6.4 ms, 4% more cycles). Parts that do real work do not move: `bench/parallel/coarse` and `primes` within the noise, `strings` (its times differ by 5 to 15% between code layouts) 1.001 on one thread and 0.996 on two over ten layouts (`bench/perf/layout.py`).

**What is left, and why no thread is spared yet.** On 24 threads 64 cheap elements still take 20 microseconds where one thread takes 0.3: that is the hand-over to 24 tasks and the waking, not the lists. Running the first elements in the calling task and waking threads only when they take long would remove it, but only where the elements cannot wait for one another, and the library cannot know that. The effects of `f` do not say it: an `Atomic` or a `Shared` that a closure captures is no effect, and the type of the closure does not name what it captures. `par_parts/meet.sq` is a `|Int| -> Int` whose four elements wait for each other through an `Atomic`; it ends on four threads and would never end in a loop. It needs a fact from the compiler, made where the closure is made (no effect, and nothing captured or passed in that can be shared: no `Atomic`, `Shared`, channel, closure or `dyn`), and a clock that `freestanding` programs can do without.

**A leak found on the way.** A closure that waits and has an `own` or `mut` parameter leaked that argument whenever it was called through its value: the caller hands such an argument over, and the frame of the closure took a copy of it. Fixed in `coro.sq` (`start_fn`); `closure_caps/waits.sq`.

**Tests.** `compiler/tests/par_parts.rs`: the recorded bits as before, the order of the calls (recorded from the library before), calls cancelled where an element waits under `--check-leaks` on 1, 2, 4 and 24 threads, elements that wait for one another, and the allocations of a call on one thread.

## Wide loads and stores, and constant lists that exist once (2026-12-28)

**Wide loads and stores.** `read_u16_be` to `read_u64_le` of `Bytes` and `Buf[U8]` and `write_u16_be` to `write_u64_le` of `Buf[U8]` are builtins: the test of the index (`at < len`, then `at + N <= len`, which cannot overflow after the first), one load or store and one exchange of the bytes (`bswap`, `rev`; on wasm shifts and masks). RISC-V moves the bytes one at a time after the same test, because an access that is not aligned may trap there. The index a trap names is the first byte that is not there, as reading the bytes in order says.

In the portable SHA-256 the loop that reads a block and calls the compression went from 1,543 instructions a block to 207, a block as a whole from about 6,240 to 4,904 (x86-64, counted in the machine code). 16 MiB on Windows x86-64 with other work on the machine, 15 interleaved runs, median cycles: 350.8 million before, 316.2 million after, 318.1 million for the same program in Rust.

**Constant lists.** A constant list was a function that built the list at each read. A list of numbers, `Bool`s or `Char`s is now an object in the data of the program with the count that is never changed (`ctfe.static_lists`; `docs/design.md`, object layout). 2 million reads of a 64-number constant in a loop: 305 million cycles before, 26 million after. The library binds its tables once a call, so it gains little: `jpeg.decode` of a small picture 5%; `mlkem` and `mldsa` nothing that could be told from the noise.

**The library** (median cycles of 7 interleaved runs, 8 MiB of input unless said, the CPU's crypto instructions off, start-up and input subtracted; other work on the machine, so differences below 5% mean nothing). "Before" has neither change:

| | before | after |
|---|---|---|
| SHA-512 | 123.0 M | 97.1 M |
| BLAKE2b | 95.0 M | 79.8 M |
| ChaCha20 | 171.6 M | 141.5 M |
| ChaCha20-Poly1305 seal | 245.8 M | 195.8 M |
| AES-128-GCM seal, 1 MiB | 274.9 M | 254.6 M |
| SHA3-256 | 205.4 M | 182.9 M |
| CRC-32 | 24.1 M | 15.2 M |
| xxHash64 | 23.5 M | 4.6 M |
| `zstd.decompress`, `t` / `m` of `zstd_data.js` | 179.2 / 101.4 M | 155.7 / 83.9 M |
| `cbor.decode`, 200,000 numbers, 10 times | 752.8 M | 631.4 M |
| `compress.gunzip`, `t` (25 runs) | 177.6 M | 170.1 M |

The gain of `compress.gunzip` is within the noise, and PNG was not measured: they use the wide reads because the code is shorter.

**Tests.** `compiler/tests/wide.rs` (every operation at every edge of the data against a model, on the interpreter, natively, on wasm and under qemu), `lib/wide_words.sq`, `lib/const_lists.sq`, and the wide forms among the seeded leaks of `ctcheck.rs`.

## AArch64 code beside Rust's: ranges, instruction forms, sums under a condition (2026-12-28)

34 pairs of small programs (Siqod and Rust, the same work and the same output) ran at 0.93 of the speed of `rustc -O` on an x86-64 PC and at 0.68 to 0.79 on an Apple M1 (geometric mean, by the outliers that are left out). The AArch64 back end translates the instruction stream made for x86-64, so the question was how much of the gap is that translation.

**Where the time went** (each cause changed alone, M1). `rustc -O` tests no sum for overflow; `-C overflow-checks=on` does, and is the ceiling for a program with Siqod's meaning. Both are given.

| cause | programs | share |
|---|---|---|
| a branch on data that no predictor learns, around one sum | `flat_map` | 42 of 62 ms |
| overflow tests of sums and products whose operands are remainders, masks, counters or lengths | integer loops, `x % k` | 33 of 55 ms (`divmod`, with the next line) |
| a division by a constant with the fix for a negative dividend it cannot have; `mul` and `add` apart | the same | (above) |
| `floor`, `ceil`, `trunc`, `round` as library code where the CPU has `frintm`, `frintp`, `frintz`, `frinta` | `floor` in a loop | 16 of 28 ms |
| the same pure call twice in a block (`r % 64` had two constants, so the arguments did not look equal) | `pure_iterative` | 16 to 23 of 72 ms |
| two rows of a list swapped with reference counts | `row_swap` | 5.5 of 14 ms |
| vectors copied through two fixed registers | `dot` | 2.5 of 21 ms |
| overflow tests that stay (Rust without them, and with vectors in their place) | `sum_range`, `flat_map` | 21 of 31 ms and 38 of 47 ms in Rust's own programs |
| the program is written another way | `tree_persistent_update` | all: a Rust program that shares nodes as the Siqod one does takes 67 ms, ours 27, the pair's Rust program (in place) 12 |

Only the lines with `frint*`, `madd` and vector registers belong to AArch64; the others cost x86-64 as well, and their changes are in the shared optimizer or in both code generators.

**What was done.**

- `ranges.sq`: an interval for every integer value of a function, from constants, lengths, remainders, masks, `Char.code`, bytes, loop counters, the conditions that hold where a block is reached and the indexes already accepted. It replaces `no_overflow`, `bounded_arith` and `range_pass` of the code generator. From it come: sums and products without the test, division by a constant without the sign fix, `x % 2^k` as a mask, and an `index` without its bounds test. A trap that can happen stays, with its message and position.
- AArch64 forms: `madd` for a product used by one sum, the remainder by a power of two in four instructions, `frint*` for the rounding of floats (the results are those of the library bit for bit: NaN, infinities, signed zeros, values past 2^52), and vector operations with three operands where the values are.
- `opt_sum.sq`: `if c { s += x }` adds `x` or 0 (`csel`; `xor` and `cmov` on x86-64), at most two sums in a branch, integer comparisons only. The sum is tested for overflow as before: adding 0 cannot trap. A program that counts edges or lines (`siq fuzz --native`, `siq test --coverage --native`) keeps the branch.
- Within a block equal constants count as one operand, and a call of a pure function with the same scalars is made once.

**Numbers.** Apple M1, macOS 27, load average about 2, processor time in ms, least of 11 interleaved runs (the median is within 6% of it for all programs above 3 ms); the outputs of the programs of a line were compared. A second copy of the old programs in the same runs came out at 1.000 of the first on the geometric mean, and within 2% on every line.

| program | before | after | Rust | Rust, overflow tested |
|---|---|---|---|---|
| `struct_update_list` | 12.2 | 12.1 | 5.8 | 6.4 |
| `struct_update_fn` | 27.4 | 20.0 | 25.9 | 25.7 |
| `temp_struct_loop` | 33.2 | 27.2 | 27.6 | 29.4 |
| `nested_grid_update` | 57.3 | 57.4 | 47.3 | 47.3 |
| `nested_ragged_sum` | 16.7 | 16.7 | 21.7 | 20.9 |
| `nested_row_swap` | 14.6 | 13.1 | 6.2 | 6.2 |
| `text_split_parse` | 29.7 | 28.9 | 24.9 | 25.1 |
| `text_join_words` | 29.9 | 29.2 | 29.8 | 29.8 |
| `text_replace_count` | 27.8 | 27.5 | 15.9 | 16.2 |
| `text_revcomp` | 31.2 | 27.8 | 22.7 | 22.5 |
| `map_int` | 25.5 | 24.2 | 14.8 | 14.9 |
| `map_str` | 24.2 | 24.0 | 33.1 | 33.4 |
| `map_word_count` | 27.5 | 26.7 | 31.3 | 31.6 |
| `tree_build_sum` | 12.5 | 12.6 | 26.5 | 26.1 |
| `tree_persistent_update` | 28.1 | 27.7 | 12.3 | 12.4 |
| `tree_ast_eval` | 15.7 | 15.6 | 18.2 | 18.5 |
| `chain_map_filter` | 36.5 | **39.2** | 20.1 | 29.8 |
| `chain_map_map_filter` | 33.6 | 28.2 | 19.5 | 29.0 |
| `chain_flat_map` | 62.2 | 17.2 | 8.6 | 47.0 |
| `pure_recursive` | 1.8 | 1.8 | 53.4 | 67.3 |
| `pure_iterative` | 72.4 | 33.2 | 10.6 | 10.6 |
| `pure_alloc` | 40.6 | 40.6 | 59.6 | 59.5 |
| `contract_bounds` | 10.3 | 8.9 | 8.6 | 9.0 |
| `contract_sum_range` | 46.0 | 33.4 | 9.7 | 31.0 |
| `contract_ensures_index` | 23.4 | 17.8 | 15.9 | 15.1 |
| `cow_list_modify` | 11.3 | 11.1 | 8.8 | 10.7 |
| `cow_struct_list_copy` | 2.2 | 2.2 | 4.1 | 4.1 |
| `temp_list_pair` | 24.6 | 20.6 | 24.6 | 26.3 |
| `index_loop_int` | 78.8 | 64.2 | 84.4 | 64.8 |
| `divmod_int_loop` | 55.0 | 22.0 | 24.1 | 24.0 |
| `float_dot_loop` | 21.3 | 18.5 | 11.7 | 11.6 |
| `float_nested_loop` | 33.7 | 33.4 | 31.8 | 32.1 |
| `float_transcend_loop` | 28.8 | 12.0 | 11.5 | 11.4 |
| `dyn_dispatch` | 44.3 | 44.1 | 49.2 | 49.7 |

Geometric mean of all 34: 1.20 times as fast as before; 0.95 of the speed of `rustc -O` (0.79 before) and 1.06 of `rustc -O` with overflow tests (0.89 before).

A small core (Snapdragon 7c, Windows on ARM64, 9 interleaved runs, a clock that counts in steps of 15.6 ms, with a build of the compiler one small change before the last, so only the large differences mean something): 1.13 on the mean of the 32 programs that take longer than one step; `float_transcend_loop` 78 to 31 ms, `pure_iterative` 188 to 78, `chain_flat_map` 109 to 63, `contract_sum_range` 94 to 63, `contract_ensures_index` 203 to 156, `divmod_int_loop` 141 to 109; no program slower by more than a step.

The programs of `bench/perf/scaled` (22 of them, 9 interleaved runs): 1.06 times as fast as before on the geometric mean (a second copy of the old programs: 0.997). `loops` 121.4 to 80.7 ms, `alloc` 688.9 to 564.9, `sort` 40.1 to 35.3, `mapbuild` 84.2 to 73.7, `parselong` 129.2 to 116.8, `mapget` 110.1 to 100.2, `floattext` 129.4 to 121.7; the others that take more than 2 ms within 2% except `grid_set` below. (`deque_bfs` does not compile: it calls `List.zeros`, which is private now.) The compiler building itself on the M1 with an empty cache: 31.4 s before and after (least of 2 interleaved runs, 31.42 and 31.30); it does more work and is itself built with the new code.

**What got slower.** `chain_map_filter` by 7%: its filter gives the same answers in every round, the M1 learns them, and the branch cost less than the select. Nothing in the program says which it is; the same rule makes `flat_map` 3.7 times as fast. `grid_set` by 8% (9.9 against 9.2 ms, with 1% fewer instructions) and `find` by 2%.

**Measured and not done.** Unrolling and vectors for sums that keep the overflow test: with the tests on, Rust takes 30.7 ms for `contract_sum_range`, with or without vectors, against 32.7 here. Swapping two rows without reference counts: the swaps of `row_swap` cost 5.5 ms more than Rust's; the change belongs in `rc.sq`.

**What is left**, by the expected gain: parameter ranges between functions (`pure_iterative`, 33 to about 19 ms: the callee tests a sum whose operands every caller keeps small); rows swapped without counts (`row_swap`, 13 to about 8); boxed structs in a list (`struct_update_list`, a matter of layout); address arithmetic and copies left over from the x86-64 stream. That last item is what a code generator of its own for AArch64 would remove. In the loops read here it is one to four instructions of ten to thirty, and the M1 runs copies for nothing, so it would give an estimated 3 to 8% on the mean, more on small cores that run in order. It would cost a second instruction selector (about the size of `codegen.sq`) and its own tests for traps, frames and coroutines. It could be done in steps: (1) an instruction list with virtual registers for the arithmetic of one block, (2) loads and stores with index and offset, (3) calls and frames, (4) vectors, each compared with today's output before the next.

**Whose function it is.** The rounding instruction stands for the library's `Float.floor`, not for a function of that name: a program may give `Float` a trait with a `floor` of its own. A function carries a mark for a declaration of the library (`sir.Func.library`), and the passes that know what a library function does ask for it. The passes that join `map`, `filter`, `zip` and the like into one loop had gone by the name alone as well.

**Tests.** `int_ranges.rs`, `cond_sums.rs`, `same_calls.rs`, `range_programs.rs` (interpreter against native, edge values, traps, `--flat-lists`, and that the wanted form is or is not in the machine code), the encoder table, and `optcheck` part 9 (6.1 million cases of the intervals). Besides these, random programs with integer arithmetic, loops, conditions and lists that grow and shrink were run natively on the M1 and by the interpreter without the optimizer: 12,320 runs, 3,528 of them ending in a trap, no difference in output, message or trace. `compiler/tests/fuzz/ranges.py` makes programs that aim at these passes (one sum given to several variables, indexes near a length, values at the ends of their types); on the M1 it compared 45,000 calls, 21,490 of them ending in a trap, and found no difference.

## Waiting for sockets on AArch64, RISC-V and macOS (2026-12-29)

P.16 gave the scheduler epoll on x86-64 Linux and left the other systems with a `poll` over every waiting socket each turn.

**Linux.** The runtimes of `linux-arm64` and `linux-riscv64` have epoll now too: the same routines, through the shim that turns the x86-64 system calls into those of the generic table (`epoll_create1`, `epoll_ctl`; `epoll_wait` does not exist there and becomes `epoll_pwait` without a signal mask), with a `struct epoll_event` of 16 bytes and its data at 8 (only x86-64 packs it into 12). The code for x86-64 is the same bytes as before. Android still polls.

**macOS.** A kqueue, through `kqueue` and `kevent` of libSystem, behind the same three intrinsics, so the scheduler does not know the difference: from 64 waits until fewer than 24 are left, 256 events a call, tasks woken in the order they waited. A wait arms a filter for each direction somebody waits for (`EVFILT_READ`, `EVFILT_WRITE`) with `EV_ADD|EV_ONESHOT`: `EV_ADD` arms a known filter again, and what is ready already is told at once, so nothing is lost between a read that said "not yet" and the wait. The end or the failure of a connection (`EV_EOF`) wakes the task, whose read or write then sees it. The call that arms has no room for events, so a refused socket is the error of the call (not an event with `EV_ERROR`), and its tasks look again at the next turn, as with epoll. A closed descriptor leaves a kqueue without a word, as it leaves epoll: `std.net` wakes the tasks that wait for a socket before it closes it. A filter armed for a wait that was cancelled stays until it tells once, for nobody.

`bench/tasks/idle.sq conns N R`, round trips a second, medians of three runs (one run for the 10,000 of the columns "before"):

| idle connections | Linux AArch64 before | after | macOS before | after |
|---|---:|---:|---:|---:|
| 100 | 15,396 | 38,744 | 15,482 | 46,715 |
| 1,000 | 675 | 38,331 | 2,026 | 46,993 |
| 2,000 | 297 | 38,549 | | |
| 3,000 | | | 550 | 46,779 |
| 10,000 | 105 | 38,748 | 141 | 47,275 |

Linux: Snapdragon 7c, WSL 2. macOS: Apple M1; with 20 connections (below the threshold, `poll` in both) 31,749 and 31,665.

**Windows, measured only.** `WSAPoll`, the same program: 5,726, 482 and 79 round trips a second with 100, 1,000 and 3,000 connections on x86-64 (a machine with other work), 4,645, 260 and 37 on ARM64; with 10,000 the connections were not all made in a minute. It is linear in the sockets, 12 to 27 ms a turn at 3,000: a server with more than about 1,000 connections there needed something else: the next but one section.

**Tests.** `task.rs`: the round trips beside 2,000 idle connections against those beside 100, on Linux and macOS, and the system calls of both Linux targets under `qemu -strace` (no `ppoll` over more sockets than the scheduler polls before it goes over to epoll). `net_many.sq`: thousands of sockets whose waits end with data, with the other end closed, with a close by another task, with a cancelled task and at a time limit, in rounds that use the numbers of the sockets again.

## Memory freed by another thread

A block went to the free list of the thread that freed it and stayed there, so a program in which one thread allocates and another frees grew with the work done, not with what was alive (`docs/design.md`, "Blocks across threads"). Most memory held, Apple M1:

| program | before | after |
|---|---:|---:|
| one thread makes texts of 1,000 bytes, one drops them, at most 64 alive: 100,000 | 220 MB | 2.1 MB |
| the same, 400,000 | 874 MB | 2.1 MB |
| texts of 16,000 bytes, 100,000 | 1.67 GB | 2.3 MB |
| the flow control test of the HTTP server, 1 thread | 64 to 66 MB | 64 MB |
| the same, 8 threads | 123 to 144 MB | 66 to 68 MB |

The price, programs that do nothing but allocate and free (medians of 11 interleaved runs): trees of small nodes +2.1 % on one thread and +1.7 % on eight, lists of short texts +2.7 % and +2.8 %, blocks of 20 KB -0.2 % and +0.1 %. A program without threads has the allocator it had before.

## The Windows runtime waits with socket notifications

With `WSAPoll` a turn of the scheduler cost the more the more connections waited, and so did setting them up, a turn for each connection that is accepted: 10,000 were not made in a minute. From 64 waits on the scheduler waits as it does on Linux and macOS now, behind the same three intrinsics.

**The three ways**, compared in one program outside the language (one busy connection beside N idle ones, round trips a second; the three were armed on the same sockets at the same time):

| way | 100 | 1,000 | 3,000 | 10,000 | who may write to our memory after a close | documented |
|---|---:|---:|---:|---:|---|---|
| `WSAPoll` | 13,227 | 1,195 | 108 | 10 | nobody | yes |
| receives of zero bytes on a completion port | 26,095 | 28,038 | 32,145 | 30,858 | the system, until the receive has ended | yes |
| polls of the `AFD` device on a completion port | 25,778 | 27,926 | 25,921 | 26,583 | the system, until the poll has ended | no |
| `ProcessSocketNotifications` on a completion port | 25,513 | 28,428 | 36,950 | 33,196 | nobody | yes |

(The columns are from different runs on a machine with other work.) A receive of zero bytes says that there is something to read and nothing else: writing, `accept` and `connect` would each need a way of their own. The device tells all of it, but is not documented, and both need buffers that outlive the socket and a cancelled wait. Socket notifications are readiness, once a registration, for all four, and the only thing left after a close is a number in the queue of the port. So that is what the runtime uses.

**What to know of them.** They exist from build 20348 on (Windows 11, Server 2022): the runtime asks `ws2_32.dll` for the function and polls as before when it is not there, on Windows 10 in particular. Only sockets of the system's own provider can be registered; the first refusal of another one sends the scheduler back to polling for the rest of the run (never into a loop of waking and asking again). The end of what a peer sends is no event to read but a "hangup": it is asked for with every wait to read and never with a wait to write alone, which it would wake for nothing for ever. A socket is known to the port by its number and how often that number was closed, so an answer that was still in the queue is not taken for the next socket of the same number (a connection that is being made would have looked made). A socket is taken off the port before it is closed.

`bench/tasks/idle.sq conns N R`, before and after, medians of three alternating runs (one for 3,000 and 10,000), Windows 11 x86-64 on a machine with other work:

| idle connections | before | after |
|---|---:|---:|
| 20 (polled in both) | 13,146 | 14,171 |
| 100 | 7,628 | 20,108 |
| 1,000 | 613 | 20,141 |
| 3,000 | 65 | 20,779 |
| 10,000 | not set up in a minute | 21,600 (20 s with the set-up) |

Windows 11 on ARM64 (Snapdragon 7c, nothing else running): 7,660 and 7,826 with 20, 4,615 and 9,923 with 100, 262 and 9,927 with 1,000, 46 and 9,621 with 3,000, and 9,917 with 10,000 (22 s with the set-up).

**Tests.** `task.rs`: 2,000 idle connections against 100 on Windows too, after a round of connections whose numbers are used again; `net_many.sq` with 1,000 sockets there instead of 500. The two ways back to polling were tried with compilers changed for it (the function missing, every registration refused): the results, the rate and the processor time of before.
