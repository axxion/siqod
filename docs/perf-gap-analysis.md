# Why Siqod native code trails Rust `-O`: a measured gap analysis (2026-12-20)

Question: "why are we slower than Rust, what do they achieve that we do not". This note answers it from measurements and machine code, not from guesses. It changes no compiler code. Everything marked **unverified** is a hypothesis that no experiment in this note settles.

## Method and limits

- Compiler: built from the tree at commit `7dba9047` (stage 1 of `siq build selfhost/src/main.sq`). A binary from the evening before gave different numbers (n-body in its natural form 2.1 s against 1.36 s, collatz without the parity test), so only the fresh build is used.
- Rust twins: `rustc -O`, standard library only. "Idiomatic" is the plain twin, "tuned" the hand-tuned one (reused buffers, borrowed slices, arenas, SIMD) where the suite has one; "best" is the faster of the two.
- Windows: x86-64, 12 cores. The machine was shared with other builds the whole time (load 28 to 100 percent between passes), so run-to-run noise is 5 to 30 percent and only ratios inside one interleaved run mean something. Minimum of 5 interleaved runs, one untimed warm-up. Where two passes disagree, both are given.
- Mac: Apple M1 over ssh, programs cross-built with `--target macos`, Rust twins built there, median of 3 interleaved runs after one warm-up, one program at a time. The machine had load 6 to 20 from other work during the runs; ratios inside a run are usable, absolute times are not.
- Machine code: `dumpbin /disasm` of the Windows executables (MSVC build tools already installed) and `rustc --emit asm` for Rust; `siq profile` for the sampling profiler. Nothing was downloaded.
- Cost of checks: `SIQ_BENCH_UNCHECKED=bounds|overflow|both` builds of Siqod (measurement only), and `rustc -C overflow-checks=on` for Rust.
- Not covered: a Rust twin for `kvstore` does not exist, so it is not in the table; AArch64 machine code was not read (the Mac numbers are timings only).

## The measurements

Ratio = Siqod / Rust (below 1 means Siqod is faster). Windows: minima. Mac: medians. "vs idiom." is against the plain Rust twin, "vs best" against the faster twin.

| benchmark | what it is | Windows vs idiom. | Windows vs best | Mac vs idiom. | Mac vs best |
|---|---|---|---|---|---|
| logscan | 50 MB log, three regexes (twin: hand-written matcher, not an engine) | 7.2 | 7.2 | 9.2 | 9.2 |
| rows | 1 M `Row` structs in a `List`: updates, scans, one sort | 2.7 | 5.8 | 1.9 | 2.3 (3.3 by minima) |
| text lines | 500 k lines: interpolate, split, count in a `Map`, join, search | 0.67 | 4.4 | 0.95 | 4.9 |
| sort_structs | 500 k structs sorted by key | 3.2 (2.5 in the first pass) | 3.2 | 2.5 | 2.5 |
| particles | structs updated in place | 2.9 | 3.0 | 2.1 | 2.1 |
| base64 (`g11`) | 16 MiB encode and decode with `std.base64` | 2.9 | 2.9 | 5.6 | 5.6 |
| bst | persistent tree, path copying (twin: `Rc`) | 0.41 | 2.9 | 1.06 | 2.4 |
| collatz | longest chain below 3 M (twin written here, same shape) | 2.2 to 2.6 | 2.2 to 2.6 | 2.0 | 2.0 |
| dispatch `dyn3` | trait-object calls | 0.41 | 1.7 | 1.5 | 2.1 |
| n-body, natural form | `List[List[Float]]` as a model writes it | 1.9 (2.3 in the first pass) | 1.9 | 1.9 | 1.9 |
| fasta | | 1.11 | 1.11 | 1.3 | 1.3 |
| regex_redux | | 0.48 | 0.48 | 0.57 | 0.57 |
| binary_trees | allocation heavy | 0.19 | 0.19 | 0.42 | 0.42 |

Other Windows ratios from the same passes (vs the plain twin): `g01` format 1.07, `g03` map of strings 0.75, `g04` sort of strings 1.13 to 1.27, `g06` sieve 1.37 to 1.44, `g08` n-body (flat) 1.25 to 1.37, `g09` spectral norm 1.06 to 1.14, `g10` fannkuch 1.60, `g13` reverse complement 1.32 to 1.65, `g14` deque window 2.1, `saxpy` 2.3 to 2.7, `dot_i64` 1.7 to 2.5, `fib` 1.8, SHA-256 1.2 to 1.6, `matmul_f64` 1.7 to 1.9.

Reading of the table: against idiomatic Rust Siqod wins on allocation-heavy and text-heavy programs (binary trees 5x, persistent tree 2.4x, split-and-join text 1.5x, regex_redux 2x) and loses by 1.1x to 3x on dense loops, records and byte loops. The big ratios (4x to 9x) appear only against hand-tuned Rust or a hand-written matcher, and the cause is almost always a data representation (heap objects, owned strings) or a library algorithm, not slow instruction selection.

## What the checks cost (they are not the main cause)

- Rust with `-C overflow-checks=on`: within 0 to 5 percent on the eleven `gaps` programs; collatz is 1.5x to 1.65x slower with them (the check blocks the select that LLVM makes of the two arms).
- Siqod with the overflow tests, the list-bounds tests or both left out (one pass of 5 runs, each; spreads of 5 to 15 percent): collatz 0 percent, n-body 6 to 7 percent, rows, text and bst 0 percent (inside the noise), fannkuch about 10 percent (both), base64 about 20 percent (bounds), sieve 20 to 25 percent, saxpy 13 to 19 percent (noisy), reverse complement 0 to 15 percent. So the checks explain at most 5 to 10 percent of a gap everywhere except three byte or array loops (base64, sieve, saxpy), where 15 to 25 percent is theirs.

## Machine code and profiles of the slow ones

**collatz (22 instructions against 9 an iteration).** Rust's loop is `lea`, `inc`, `sar`, `test`, `cmovne`, `inc`, `cmp`, `jne`: no branch on the parity, the halving is one `sar` (LLVM knows `n > 0` from the loop and `nsw`), nothing to check. Siqod's loop (with the parity test of 9.17 present) is `test`, `je`, `imul` + `jo`, `add` + `jo`, `jmp`, a four-instruction signed halving (`mov`, `sar 63`, `shr 63`, `add`, `sar 1`), two copy `mov`s and `add` + `jo` for the counter, with two taken jumps. The data-dependent branch on the parity mispredicts about half of the time. Evidence that the branch is the cost: Rust's own `overflow-checks=on` build (which keeps the branch) is 1.5x to 1.65x slower than its branch-free build and Siqod is only 1.35x to 1.5x slower than that build; removing Siqod's overflow tests changes nothing (the arms still compute, so the select of 9.43 does not apply), and writing the halving as `n >> 1` changed nothing within the noise. Estimate: the branch is about half of the gap, the longer loop body and copies most of the rest; the signed halving at most 5 percent.

**rows, the scan loop (`for r in rows { if r.active and r.age > 30 { total += r.salary; counts[r.dept] += 1 } }`).** Boxed: one pointer load from the list, then four loads from the row object (a cache line per row, rows are scattered after the sort), a refcount-unique test, a bounds test and an overflow test for `counts[...] += 1`. With `--flat-lists` the pointer chase becomes an `imul`/`add` and the rows are contiguous, but the loop keeps the same checks. Both versions keep the float accumulator `total` in a frame slot (`movsd [rbp-30h]` stored and reloaded every iteration) instead of an xmm register: a loop-carried store-forward chain of about 9 cycles against 4 for the `addsd` alone; my arithmetic puts that at 2 percent of this program (unmeasured), so it is real but not what makes rows slow. The profile of the whole program (sampling inflates the run): `sort_by_mut` with its gather `List.permute` 42 percent, the loops in `main` 58 percent. Layout experiment on the same program: boxed 341 ms, `--flat-lists` 288 ms, hand-written structure-of-arrays Siqod 101 ms, idiomatic Rust 125 ms, tuned Rust 59 ms.

**sort_structs and particles.** Boxed, `--flat-lists`, hand-flat `Buf` version, Rust (minima, ms): sort_structs 85.0, 46.9, 34.3, 26.6; particles 290, 194, 198, 119 (first pass: 60.7, 35.5, 30.3, 24.6 and 237, 154, 188, 107). Storing the structs in the list closes 65 percent (sort_structs) and 56 percent (particles) of the gap to Rust; the hand-flat version closes 87 percent of sort_structs.

**text lines.** `siq profile`: `Str.split` 39 percent, `List.join` 22 percent, `Str.find_byte` (the `contains("aa")`) 20 percent, the `Map` lookups about 6 percent. The split and the find already use 16-byte vector compares; the cost is that every piece is a new heap `Str` (an allocation, a copy and a reference count; there is no borrowed slice type), and the join allocates again. The tuned Rust twin works on `&str` slices and a reused buffer and allocates nothing in the loop, so it is 4.4x to 4.9x ahead; the plain Rust twin allocates as we do and is slower than Siqod on Windows (249 ms against 167 ms; the standard-library hash is the other reason, **unverified**).

**bst.** Profile: `bump` 45 percent, `total` 29 percent, `scale` 18 percent. The traversal `total` is clean machine code (loads of the four fields, two recursive calls, `add` + `jo`, no reference counting for a borrowed argument). The cost is in the rebuilding functions: a 48-byte node from the allocator for each visited node plus a reference count increment for each child kept. The tuned Rust twin (an index arena) is 2.4x to 2.9x faster; the plain twin (`Rc`) is 2.4x slower. How the 2.9x splits between the allocator and the counts is **unverified**.

**n-body, natural form (`List[List[Float]]`).** The two loops over three components are unrolled, and each `b[i][k]` is: bounds test on the outer list, load of the inner list, bounds test on the inner list, load of the float: about five instructions where Rust needs one, with the same outer test and the same inner pointer reloaded for every access (the stores to `b[i][k + 3]` stop the reuse because nothing says two lists differ). Leaving the tests out gains 4 to 7 percent only; the same algorithm on flat storage (`g08`, `float/nbody`) is 1.15x to 1.4x of Rust, so the nesting is worth about 0.5 to 0.8 of the ratio. Whether LLVM's two-wide vectorisation of the three-component arithmetic is part of Rust's lead is **unverified** (its assembly was not read).

**logscan.** `siq profile`: the regex engine is 85 percent of the time (`Auto.scan_f`, the forward step of the lazy DFA, 50 percent; the backtracker `run_bt` 28 percent), `Bytes.is_utf8` 4.5 percent. About 100 cycles a byte in all. The inner loop of `scan_f` loads `self.cls[byte]` and `self.trans[s + class]` through fields of a `mut self` (two field loads and two bounds tests a byte, plus `text.byte_at`). The Rust twin is a matcher written for the three patterns, which no engine reaches, so the ratio overstates what an engine could achieve. The DFA loop's machine code was not read here (**unverified**).

**base64.** Library code in Siqod: per input byte a `Bytes` index (bounds test), `abc.byte_at(...)` (bounds test and `& 255`), `Buf.set` (owner test, bounds test) and widening to `Int`; Rust uses `chunks_exact(3)`, a `Vec` and a 64-entry table. Leaving out the bounds tests alone gains about 20 percent (173 to about 140 ms by the 5-run minima, noisy). The loop's machine code was not read.

**Documented earlier, not re-measured here:** `fib` 1.8x (LLVM turns the second recursive call into a loop; open as P.12c), `saxpy` and dense float loops (Rust vectorises with SSE2, open as P.13d), SHA-256 1.2x to 1.6x (byte loads, P.14c).

## Causes, their share and what they cost to fix

Effort: S up to a day, M two to four days, L more than a week. "Share" is of the gap to the best Rust twin in the benchmarks named.

| # | cause | benchmarks | share of the gap | evidence | fix and effort |
|---|---|---|---|---|---|
| 1 | Records as one heap object each, reached through a pointer (boxed vs flat storage, cache layout) | sort_structs, particles, rows, n-body natural | 55 to 87 percent (sort_structs 65 to 87, particles 56, rows about 30 plus the sort gather) | layout experiment with `--flat-lists` and hand-flat code; profile of rows | flat `List[Struct]` by default for plain structs, 9.20 stage S1b: L (the internal flag exists) |
| 2 | Library algorithms and loops written with per-byte checks (regex DFA, base64, hex, byte tables) | logscan, base64, revcomp, sieve | logscan most of it (85 percent of the run is the engine, a part of that being the hand matcher's advantage), base64 about 20 percent in checks plus the per-byte form | profile, unchecked builds | proofs of range in std loops, wide loads (P.14c), hoisting of fields out of the DFA loop: S to M, std only |
| 3 | Owned heap `Str` pieces and tree nodes, reference counts (allocation cost) | text lines, bst | text: 60 to 80 percent (the tuned twin allocates nothing); bst: unverified split | profile; Siqod beats the plain twin, loses to the arena twin | borrowed slice view type: L and a language decision; allocator and rc elision (P.10): M to L |
| 4 | Branch where LLVM selects, no range facts (a `n > 0` that is never proved), extra copies | collatz | about 50 percent branch, rest body size; at most 5 percent the halving | disassembly of both, Rust with checks on | range facts through loops plus select of pure arms: M; guarded-trap select was tried and refused (9.44, 16 percent slower on the M1) |
| 5 | No auto-vectorisation | saxpy, dot, matmul, spectral norm, (n-body natural: unverified) | the whole gap of saxpy (2.3 to 2.7 to about 1.3 by arithmetic on the vector width, not measured) | tuned twin timings; 9.13 audit | P.13d two-wide SSE2 for element-wise loops: M |
| 6 | Checks (bounds, overflow, uniqueness tests) | everywhere | 0 to 10 percent, 15 to 25 percent in base64, sieve, saxpy | unchecked builds, Rust with checks | proofs of range (P.7b): M, small gain each |
| 7 | A float accumulator in a frame slot, reloaded pointers across stores (register allocation, no alias facts) | rows, n-body natural | rows about 2 percent (arithmetic), n-body: part of the 4 to 7 percent plus reloads (unverified) | disassembly | live-range splitting (P.12b): L; load reuse across stores to other lists: M |
| 8 | Missing tail-call-to-loop and call overhead | fib, dispatch | fib: the whole 1.8x (documented) | earlier audit | P.12c: M |
| - | Not seen as a cause here | copy-on-write copies of lists (none in these loops; the uniqueness test costs three instructions a store), UTF-8 handling (4.5 percent in logscan only, `is_utf8` on text made from bytes), inlining in general (the hot loops above are inlined), loop unrolling (Siqod unrolls constant-trip loops itself) | | | |

## What Rust has that we do not (short answer)

1. Values live inline: a `Vec` of structs is one block, a `&str` or `&[T]` is a view, an arena is an index. Ours are heap objects with a header, so records cost a pointer chase and a text piece costs an allocation. This is the largest single cause and it is a representation question, not an optimiser one.
2. LLVM's loop machinery: vectorisation, turning a branch into a select, turning the second recursive call into a loop, range facts that shrink the arithmetic. We have the first parts of each (9.17 parity test, 9.43 `cmov`, P.13c check removal) but not the general forms.
3. A standard library of tuned unsafe code (a regex engine, base64 and hash loops that read words). Ours is checked Siqod code compiled by our own back end, so each library loop pays checks and conversions per byte.
4. What is NOT the reason: overflow and bounds checks as such (a few percent), floating-point instruction selection (native `F32`/`F64` since 9.13), inlining, and the allocator for plain allocation-heavy code (we are 2x to 5x faster than the plain Rust twin on binary trees and the persistent tree).

## The next five optimisations, ranked by gap explained over effort

| rank | optimisation | benchmarks | expected gain (honest range) | effort | basis |
|---|---|---|---|---|---|
| 1 | Hoist the transition and class tables out of the regex DFA step loop (locals or `Buf`, index proved below the table size), then the same for the backtracker's hot loop | logscan, `regex` users | logscan 7x to somewhere between 3x and 5x; unverified until the loop is read | S to M, std only | profile: 85 percent in two functions, field loads and tests per byte |
| 2 | Proofs of range and wide loads in std byte loops (`base64`, `hex`, `Bytes` readers, table lookups with a masked index) | base64, revcomp, sieve | base64 2.9x to about 1.8x to 2.2x (the 20 percent checks plus the per-byte conversions); revcomp and sieve 10 to 20 percent | S to M, std plus the existing loop pass | unchecked experiment, P.7b, P.14c |
| 3 | Flat storage for plain-struct lists on by default (9.20 S1b), with the sort gather done on flat rows | sort_structs, particles, rows | sort_structs 3.2x to 1.6x to 2.0x; particles 3.0x to 1.7x to 2.0x; rows 5.8x to about 3x to 4x (the sort and the scan still cost) | L | layout experiment above |
| 4 | Two-wide vector code for element-wise float loops (P.13d), checks removed first (P.13c) | saxpy, dot, matmul | saxpy 2.3x to 2.7x down to about 1.3x to 1.6x; others 10 to 30 percent | M | tuned twin timings, 9.13 audit |
| 5 | Range facts through loops (a counter that starts positive and only grows is positive; the halving of a positive value is one shift) and the self tail call as a loop (P.12c) | collatz, fib, gcd-like loops | collatz 2.2x to 2.6x down to about 1.6x to 2.0x; fib 1.8x to about 1.2x (documented earlier) | M | disassembly, Rust with checks on, P.12c |

Not on the list on purpose: a borrowed `Str` slice type (the largest remaining win for text, 4x to 5x against the tuned twin, but it changes the language and the ownership rules and needs a design decision first) and live-range splitting (large, and the measured share of the cases here is small).

## What was not verified

AArch64 machine code (the Mac numbers are timings only); the Rust assembly of n-body, logscan's twin, base64 and the dispatch twin; the split of the persistent tree's gap between the allocator and the counts; the claim that vectorisation helps the natural n-body; the DFA loop's machine code; the expected gains in the last table (they are estimates from the experiments named, not measured fixes). Absolute times on both machines carry the load of other work; ratios inside one run are the usable figure.
