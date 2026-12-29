# Differential compiler fuzzing

Random Siqod programs, run on every backend and compared with the interpreter. The design is in `docs/fuzzing.md`; this is how to use it.

```
# 1000 programs from seed 1, interpreter against native code (optimizer on and off), 8 jobs
python run.py --siq PATH/TO/siq --work SCRATCH --seeds 1 1000 --batch 20 --jobs 8 --backends interp-noopt,native,native-noopt

# more backends: wasm (needs node), native with 1 and 8 threads (programs that use tasks), AArch64 and RISC-V under qemu in WSL,
# macOS over ssh (ssh host from SIQ_MAC_HOST, default `mac`), EMI variants of every program
python run.py ... --backends interp-noopt,native,native-noopt,native-threads,wasm,arm64,rv64,mac --emi

# `native-flat` and `native-flat-noopt` build with `--flat-lists` (9.20 S1b, internal, x86-64): a List of a struct of scalars holds its rows in the list
python run.py ... --backends interp-noopt,native,native-flat,native-flat-noopt,native-threads

python triage.py SCRATCH/findings/findings.jsonl                        # what differs, bucketed
python reduce.py --siq PATH/TO/siq --work SCRATCH2 --backend native SCRATCH/findings/seed-N.sq -o small.sq
python gen.py N [COUNT]                                                 # print the program(s) of seed N

# the second pass (9.64): contracts, effect lists and asserts that hold for each run; prover, `keep_contracts` and effect checkers are the oracles
python run.py --siq PATH/TO/siq --work SCRATCH --seeds 1 200 --backends interp-noopt,native --contracts
python contracts.py --siq PATH/TO/siq --work SCRATCH N [COUNT] --stats                     # the annotated program(s), statistics on standard error
python gencov.py 1 200                                                  # grammar coverage of the generator
SIQ_FUZZ_SWARM=0 python run.py ...                                       # the fixed distribution of the generator (without the per-seed swarm profile of swarm.py, 9.699)
python wrong_builds.py --seed PINNED_SEED --work SCRATCH m10,m16,d01     # compilers with one wrong edit (opt_mutants.py's, and four of its own)
python race.py --siq SCRATCH/m10.exe --work SCRATCH/r --max 200 --all     # how many seeds does it take to find it: `first F seeds_run N finding_seeds K`

# the effect soundness oracle (9.166): hidden effects, the interpreter's effect trace against `siq check --effects`
python effects.py --siq PATH/TO/siq --work SCRATCH --seeds 1 1000 --jobs 8
EFFECTS_PLACES=t_fake_escape,t_hash python effects.py ...              # only those places of `effects.py`
python effects.py gen N                                                 # the program of seed N
python effects.py reduce --siq PATH/TO/siq SCRATCH/findings/seed-N.sq   # shrink a violation, line by line
python effects.py mutants --seed PINNED_SEED --work SCRATCH --seeds 1 300   # builds the checker with one wrong edit at a time: each must be caught
```

- `python ranges.py --siq PATH --work SCRATCH --seeds 1 1000 --flat` runs programs of its own, aimed at the integer ranges, the sums under a condition and the equal calls of the native code (`compiler/tests/range_programs.rs` runs 60 seeds of each kind).
- `python names.py --siq PATH --work SCRATCH --seeds 1 1000 --flat --interp` runs programs with several names of one struct that is changed in place, with a model in the generator as the oracle (`compiler/tests/names.rs` runs 60 seeds; `--print SEED` prints one).
- `python owners.py --siq PATH --work SCRATCH --seeds 1 1000 --quarantine --boxed --interp` runs programs that take values which own other values apart and build them again (enums in a `match`, optionals, tuples, closures, lists of these, at any depth of a struct), with a model in the generator as the oracle; `--waits` makes tasks of them that wait, share a value and are cancelled, `--boxes` uses the containers of the library, `--pads` cancels small functions with `defer`s and `with`s at each of their waits, `--wasm` and `--split` add those builds (`compiler/tests/owners.rs` runs 84 seeds; `--print SEED` prints one).
- Needs Python 3.10 or later (3.12 is what the seeds were made with: the same seed is the same program with the same minor version). Set `PYTHONUTF8=1` on Windows.
- A finding is a line of `findings.jsonl` and the program `seed-N.sq`. A line `CHECKFAIL ...` in a program's output is a law the program checks itself (`feat4.py`): a bug even where all backends agree.
- The run is bounded by programs, not by time: split a long one into chunks of a few thousand seeds. Each batch builds and runs in its own directory under `--work` and removes it.
- `arm64` and `rv64` run in WSL (distro `Ubuntu`, guarded by `/root/.siq`, serialised with `flock /root/linux-slot.lock`): the executables are cross-built on the host (`--target linux-arm64`, `linux-riscv64`) and run by `qemu-*-static` in one call per wave of `--wave` batches. `mac` copies them to `~/siqod-work/` on the Mac, runs them there in one call and fetches the outputs.
- `SIQ_FUZZ_BLOCKS=b_constgen,b_alias` (names of the block functions in `blocks.py`) makes a run use only those blocks: for a run aimed at one feature.
- To add a feature: write a block in one of `feat*.py` (a function of a `Prog` that writes statements with `g.w` and items into `g.defs`) and add it to `BLOCKS` in `blocks.py`; run a few hundred seeds with `--backends interp-noopt` and fix `compile-error` findings (they are bugs of the generator) before a long run.
- `cargo test --release --test fuzz_diff` runs seeds 1 to 200 (interpreter against native) and `--test fuzz_found` the reduced bugs of `../fuzzfound/`.
