# Full-capacity audit (2026-12-05)

Two outside requirement documents for a "full-capacity" machine-first systems language were checked against the tree:

- **R1**: a research report in four axes (AI surface, memory/effects/supply chain/determinism, LLVM-free toolchain, domains) with a master checklist (Turkish, about 44 KB of text plus citations and images).
- **R2**: a list of 12 capability layers with seven "critical completions" (Turkish, about 28 KB).

Both are AI-written. Every claim below was treated as a hypothesis and checked against `docs/design.md`, `docs/tasks.md`, the code, or a probe program run on the current `bin/siq.exe` (interpreter, native Windows x86-64, Linux x86-64, Linux arm64 under qemu, wasm under node). Outside numbers quoted by R1 (Vera's benchmark, Perry's 35x allocation speed-up, Swift 6.3.3 ARC code, TOON token savings) are not verified here and are not used as facts. New work is filed as Phase 7 in `docs/tasks.md`.

## 1. Confirmed defects (found by the probes)

| # | Claim | Probe | Result | Task |
|---|---|---|---|---|
| 1 | NaN bit patterns differ between architectures | `(0.0/0.0).bits()`, `-n`, `inf-inf` | **Confirmed.** x86-64 (interpreter, native, wasm under V8 on x86) gives `-2251799813685248` (sign set); linux-arm64 gives `9221120237041090560` (sign clear) for the same program. `Float.bits`, `to_bytes`, hashing and any serialisation of a NaN break the "same bytes everywhere" promise. | 7.1 |
| 2 | Sorting floats with NaN and signed zero | `[3.0, NaN, -0.0, 0.0, -1.0].sort()` | **Confirmed.** The result is `[3.0, NaN, -1.0, -0.0, 0.0]` on every target: deterministic, but not sorted (a NaN poisons the comparisons). | 7.2 |
| 3 | Build-time code can read the developer's files | a dependency with `caps = []` and `comptime embed("../../secret/key.txt")` | **Confirmed hole.** The file outside the dependency's own directory is embedded (10 bytes read) and `siq.lock` does not cover it. An absolute path was refused only because the read failed (E0473). **Fixed in 7.3** (`E0467`): an `embed` reads inside its own package, by the text of the path. Re-audited then: `siq.lock` already hashed the bytes of every embedded file (the probe's file included, so the lock was not blind to it, it only did not stop the read); a link inside a package that points outside is still followed (7.3a). | 7.3 |

## 2. Claimed gaps that are already closed

| Claim (source) | Status | Evidence |
|---|---|---|
| RC should be thread-local and promoted to atomic only when an object crosses threads (R1, R2) | Done | `design.md` §"Counts across threads": a count is plain until the object crosses, then it is marked shared; `Shared`/`Atomic` are shared from birth |
| Perceus-style RC with reuse (R1, R2) | Done (dup/drop from liveness, borrowed parameters, copy-on-write, in-place update at count 1) | `tasks.md` 1.9b-1, 2.6; `selfhost/src/rc.sq` |
| Macro-free metaprogramming: pure comptime plus type reflection (R1, R2) | Done | `spec/siqod.llms.md` (`comptime e`, `comptime for f in type_info[T].fields`); `tasks.md` 2.4b |
| Diagnostics as patches with an applicability level (R1) | Done with two levels: every JSON diagnostic has `fix` and `"safe": true/false`; `siq fix` applies safe patches, `siq fix --all` also the guesses. A third level (patch with placeholders for the model) is missing | `siq check --json`; `selfhost/src/diag.sq` |
| Built-in MCP and LSP (R1, R2) | Done (`siq mcp` with in-process tools, resources, prompts, HTTP; `siq lsp`) | `tasks.md` 6.2c1-c3 |
| Private function leaking an undeclared effect (R2, "the corner left open") | Not reproducible: a public function of a dependency that calls a private function doing `fs` work is E0440 with a fix | probe; `design.md` §6 |
| Capability check of dependencies (R1, R2) | Done for effects including `!ffi`, `!unsafe`, `!proc` (E0214; grants in `siq.toml`; a package cannot grant more than it holds) | `design.md` §packages |
| Build scripts / postinstall hooks (R1 hole 1) | No such mechanism exists; `comptime` must be pure. The only path found is `embed` (defect 3 above) | `spec/siqod.llms.md` |
| No silent fused multiply-add (R1) | Done: no FMA is ever fused; `F32` rounds once to single | `spec/topics/math.md`, `tasks.md` 5.11a, 5.9g0a |
| A correctly rounded libm is required for byte identity (R1) | **Overstated.** Identity needs the same algorithm everywhere, not correct rounding. `std.math` uses fixed in-tree algorithms with no system libm and gives the same bits on every target, within 2 ulp of the correctly rounded value. Correct rounding is an accuracy upgrade only (7.14) | `tasks.md` 5.11a; `math.sq` header |
| Effect polymorphism (R2) | Done (`fn map[T, U, e](...) !e`) | `design.md` §6 |
| Structured concurrency, `par_map`, `Send`, `Shared`, `Atomic`, channels, `select` (R1, R2) | Done | `design.md`, `tasks.md` 2.1a |
| Closures with `mut` parameters: `shared.lock(|mut v| ...)` copy-free in place (R2) | Done (7.18: `|mut v|`, type `|mut T| -> R`, `Shared.lock`, `Map.edit`, `SlotMap.edit`); deep place projections (`mut rows[i].tags`, `m[k].push(x)`, `a[i][j] += 1`) are in place since 7.19 (take and put with a placeholder) | `design.md` "Closure parameters with `mut`", `tasks.md` 5.1b1, 7.18 |
| Debug information (R1, R2) | Partly done: DWARF line tables for ELF (D.2), CodeView/PDB for PE (D.3); `.debug_frame` and full variable info open (D.2a, D.3a) | `tasks.md` D.2-D.3a |
| 3-stage bootstrap, stage 2 = stage 3, reproducible builds, `siq.lock`, `siq semver` (R1, R2) | Done | `bootstrap/`, `design.md` §packages |
| Generator/differential testing across interpreter, native, wasm (R1) | Done (6.3b4: 105 constructs, differential runs) | `tasks.md` 6.3b4 |
| Hot reload (R1, R2) | Done for assets and restart-based code reload (C14); in-process code swap filed as 5.12w1-w3 | `tasks.md` 5.12w |
| Big integers, decimals (R2) | Done (6.6a) | `tasks.md` 6.6a |
| Mach-O, ad-hoc signing, Android APK signing, iOS bundle (R1, R2) | Written; macOS/iOS not verified on hardware | `design.md` §targets |

## 3. Real gaps (new or mapped to existing items)

| Gap | Source | Task |
|---|---|---|
| Canonical NaN on every target | R1 | **7.1 (new, first)** |
| Total order for floats in `sort`, `min`, `max`, keys | R1 | **7.2 (new)** |
| `embed` confined to the package; embedded files in `siq.lock` | probe | **7.3 (new)** |
| `!proc` grants limited to named executables | R1 | 7.4 (new) |
| `fuzz` blocks and `siq fuzz` with edge coverage | R1, R2; `design.md` §10 | 7.5 (done: edge counters in the interpreter; native counters open) |
| Generational arena (`SlotMap` + secondary maps) for graphs and ECS | R1 | 7.6 (new) |
| Bounded, incremental freeing for real-time code (no cascade pauses) | R1 | 7.7 (new, measure first) |
| Deterministic simulation: one seed over `fs`, `net`, `time`, `rand` and the scheduler, with fault injection | R2 | 7.8 (new) |
| Negative effect bounds outside `freestanding` (`no alloc`, `no panic` for audio callbacks, frame loops, interrupt handlers) | R1 | 7.9 (done 2026-12-06 for functions, trait methods, function types and closures: `!noalloc`, `!nopanic`; exact counting of fixed-shape values done by 7.9b; blocks and `math.sin` open) |
| Third applicability level: patches with placeholders | R1 | 7.10 (new) |
| `Deque`, `Heap`, CBOR, zstd | R2 | 7.11 (new, joins 6.6) |
| Benchmark method: fresh problems, repair@k with `siq fix`, accuracy per token, runtime efficiency, several model families | R1 | 7.12 (new; runs with the deferred 6.1b/6.1c/6.1d1/6.2a1) |
| `dyn Trait` (static dispatch by default, explicit dynamic dispatch) | R2; `design.md` §traits promises it | 6.3b4a (done 2026-12-05, `siq topic dyn`) |
| Proved contracts (`@nopanic` is `!nopanic`, 7.9) | R1, R2 | 6.5 (6.5a done 2026-12-07, `siq topic contracts`; `!nopanic` counting a proved contract open: 6.5d) |
| Editions, `siq migrate` | R2 | 6.7 (done 2026-12-06, `siq topic packages`) |
| Release backend: better register allocation, inlining with loops, e-graph style rewrites | R1 | P.12, P.6d and the Performance section (not duplicated) |
| Rest of DWARF and PDB | R1, R2 | D.2a, D.3a |
| `freestanding`: explicit allocators, MMIO, bit layouts, interrupt calling convention, stack bounds | R1, R2 | 4.1f, 4.1g, 5.11 |
| C header reader, WebSocket, HTTP/2, SQLite, PostgreSQL, Unicode, JPEG, UDP sockets | R2 | 6.6 |
| Registry, signing, `siq doc`, SBOM and an audit report | R2 | R.5 (SBOM added there as 7.13) |
| Wider SIMD (AVX2, NEON, SVE, RVV) and runtime multiversioning | R2 | 7.15 (horizon; typed lanes in 5.6c2a) |
| `F16`, `BF16`, quantised integers, tensor views | R2 | 7.16 (horizon) |
| Content-addressed definitions, `siq refactor` across a package | R2 | 7.17 (horizon) |
| Correctly rounded `std.math` (accuracy, not determinism) | R1 | 7.14 (horizon) |

## 4. Claims rejected or kept out

- Removing names (Vera's De Bruijn indices): Siqod keeps enforced descriptive names; R1 agrees.
- Linear `RootCapability` values passed from `main` (Austral): Siqod's effects plus manifest grants give the same guarantee for dependencies without a new value kind; not adopted unless a concrete leak is found.
- "Single-pass grammar" as a goal in itself: the parser already recovers in one pass; no change.
- R2's `file:line` citations into `design.md`/`tasks.md` are taken as pointers only; several line numbers have moved since they were written.

## 5. Order of work

1. 7.1 canonical NaN, 7.2 float total order, 7.3 `embed` confinement (defects against headline promises).
2. The queue the user approved on 2026-12-05: C36 (new seed), `dyn Trait` (6.3b4a), C4 (Steam P2P), the SPIR-V validator oracle.
3. 7.5 fuzz blocks, 7.6 arena, 7.4 `!proc` allow-list, 7.8 simulation, 7.9 negative bounds, 7.10 placeholder patches, 7.11 collections and formats.
4. 6.6 library breadth, 6.5, 6.7, the P.* backend items, D.2a/D.3a, 4.1f/4.1g.
5. 7.12 benchmark method with the model runs once the language surface (`dyn`) has settled.
6. Horizon: 7.14-7.17.
