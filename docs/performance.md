# Performance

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
- **Fields updated in place.** `self.items.push(x)` loaded the field (one more reference), so the push saw a shared list and copied it: quadratic, 60 000 pushes took 9.7 s, and `Map.insert` over 5 000 keys 8.3 s. A field load that is followed by a consuming update and a store back (`take_field`/`put_field`) now takes the reference over when the struct is unique and copies only when it is shared: 0.06 s and 0.19 s.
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

The first column is the BEFORE state of the performance work (P.1 onwards).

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
