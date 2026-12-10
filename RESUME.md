# RESUME (differential fuzzer, item 6.3e)

Done and PUSHED to origin/main: the tool (compiler/tests/fuzz/*, fuzz_diff.rs, fuzz_found.rs, docs/fuzzing.md), the tasks.md item 6.3e, fix 6.3e1 (shift trap text, codegen.sq + wasm.sq).

Done, committed LOCALLY, NOT pushed (full suite not re-run after them):
- 6.3e2 selfhost/src/typeck.sq: implements() treats a Lin (sum) integer argument as a number (derived Eq/Show on Bits[W+M]); test fuzzfound/const_sum_derive.
- 6.3e3 selfhost/src/wide.sq: mag_fits used a signed compare for U64 >= 2^63 (interpreter let to[U8/U16/U32] through); tests fuzzfound/u64_to_u32, u64_to_i32.
- generator blocks (constgen, closures, float keys, parse, laws, lib, alias, ...).
In progress (uncommitted before this file): compiler/tests/fuzz/feat5.py (b_own, b_iter, b_enum2, b_layout) registered in blocks.py; generated programs still have compile errors: b_own uses `o` after `map_owned` (E0450; use `o.clone()` or drop the second use). Fix, then run `SIQ_FUZZ_BLOCKS=b_own,b_iter,b_enum2,b_layout` for 300 seeds and fix `compile-error` findings.

Resume: build compiler: `SIQ_SEED=<repo>\bin\siq-inuse.exe SIQ_INSTALL=<scratch>\bin powershell -File bootstrap\bootstrap.ps1`; then
`python compiler/tests/fuzz/run.py --siq <siq.exe> --work <scratch> --seeds 100000 100000 --batch 25 --jobs 11 --backends native` (100k native), and `--backends interp-noopt,native,native-noopt,native-threads,wasm` / `arm64,rv64,mac --wave 100` for 20k each (set PYTHONUTF8=1). Before pushing the two fixes: run cli expect spec corpus verify opt native diff std wasm bounds lsp fuzz_diff fuzz_found separately with SIQ=<new siq>, then `git pull --rebase origin main && git push origin HEAD:main`.
Still to do: tasks.md Log entry with numbers (byte-level edit, 262 bytes >127; rename item 6.3e2 "not generated" to 6.3e9 and add 6.3e2/6.3e3 as done), run totals.
Numbers so far: ~13,000 programs interpreter vs native (several generator versions), arm64/rv64 1,500 each, macOS ~1,100, wasm ~5,000; 3 bugs found+fixed (shift trap text, const-sum derive, U64 narrowing in interpreter). Required suites were green before 6.3e2/6.3e3.
