# Contributing to Siqod

Thank you for looking at Siqod. The project is young and the tree moves quickly, so please open an issue before a large change.

## Build

The compiler is written in Siqod (`selfhost/`) and needs a seed to build the first time (see the README, "Quick start"):

```
bootstrap/bootstrap.sh                       # Linux, macOS (Apple Silicon): installs bin/siq
powershell -File bootstrap\bootstrap.ps1     # Windows: installs bin\siq.exe
```

The seed builds stage 1, stage 1 builds stage 2, stage 2 builds stage 3. **Stage 2 and stage 3 must be the same bytes**; the script checks it and prints the SHA-256 of each. A change to the compiler that breaks this is a bug, not a flaky test. Seeds are assets of the `seed-*` releases, pinned in `bootstrap/seeds.sha256`; when the pinned seed can no longer compile the tree, the script first builds the commits that `bootstrap/chain.sha256` names after the seed (this needs the git history: not a shallow clone), and a change that the last of them cannot compile needs a new bridge there (`docs/seed-release.md`) or a new seed, which only a maintainer can publish. `SIQ_SEED=rust` builds from the frozen Rust compiler in `bootstrap/rust/` (needs cargo and no network).

## Run the tests

Cargo only runs the tests; they drive the compiler built from `selfhost/` by `bin/siq`.

```
cd compiler
cargo test --release                                       # everything (long)
cargo test --release --no-default-features                 # the quick group, for the edit-and-test loop
cargo test --release --test spec --test cli --test expect  # the reference, the command line, the recorded outputs
cargo test --release --test corpus
```

`cargo test` runs one test binary after another, hours for the whole suite. The runner builds them all, then runs several at once (the longest first), and at the end, one at a time, the ones that measure how long something takes:

```
python compiler/tests/tools/run_all.py                     # everything (from the repository root)
python compiler/tests/tools/run_all.py --jobs 3 cli spec   # these two only; fewer at once on a small machine
python compiler/tests/tools/run_all.py --list              # the name of every test it runs, without running any
```

It runs the same tests as `cargo test --release` and prints what each binary passed, failed and ignored, and at the end which tests passed but left something out for want of a tool, with the reason; the logs are in `compiler/target/run_all/`. It needs Python 3 and nothing else. A test that asserts on a duration, or records an order that depends on scheduling, belongs in a binary that is in the runner's `SERIAL` list, and a test writes only into its own scratch directory: several binaries run side by side. A program that a test starts is killed after an hour; `SIQ_TEST_LIMIT=SECONDS` sets another limit.

The same `cargo` commands work on Windows (PowerShell), Linux and macOS. Tests that need something the machine does not have (a GPU, QEMU, a phone, a Mac) skip with a message. Scratch directories go to the system temporary directory, or to `SIQOD_TEST_TMP`. Outputs are compared with recordings in `compiler/tests/expect`; `SIQ_BLESS=1` rewrites a recording, and an update is a decision: read the diff.

For a program of your own: `bin/siq check FILE`, `bin/siq run FILE`, `bin/siq test FILE`, `bin/siq fmt FILE`.

## Rules for a change

- **Library or compiler change**: add the test that fails without it, in the Rust test file for that area or as a Siqod `test` block.
- **A new primitive** (an `@intrinsic` of `compiler/std`): add its row to `compiler/tests/primitives.table` (`compiler/tests/primitives.rs` fails without it). The effect of a primitive names its resource: a `pub` primitive carries the effect of what it touches (a file `!fs`, a socket `!net`, a clock `!time`, entropy `!rand`, a process `!proc`, the console `!stdio`, raw memory `!unsafe`); what only the library needs is `pub(pkg)` or private, and user code that names it performs `!unsafe`.
- **A new `extern "c"` function** of `compiler/std` (a call into the system): add its row to `compiler/tests/externs.table` (module, name, class); `compiler/tests/externs.rs` fails without it and checks the class against `selfhost/src/core_lower.sq`. The module's own functions that call the system stand for an effect there (`owned_effect`; in `std.task` only the functions named in `task_owned`): a new one is not charged as that effect until it is named. Extern names are global: start them with the module's prefix.
- **Threads and locks** (`selfhost/src/threads.sq`, the block and the free lists of a thread in `runtime.sq`, `std.task`, `Shared`, `Atomic`): run, on Windows and on Linux (a thread is found in another way on each), `shared_locks`, `spawn_thread`, `task`, `task_scope`, `job_pool`, `par`, `cancel`, `contain`, `traps`, `deep_drop`, `out_of_memory`, `lost_err`, `crossing`, `litmus` and `sim_native`. The checks on a push run none of them.
- **Generated files** (`selfhost/src/stdsrc.sq`, `compiler/std/unicode_data.sq`, recorded expectations) say in their header which script writes them. Run the script; do not edit them by hand.
- **Spec size limits** (checked by `compiler/tests/spec.rs`): `spec/siqod.llms.md` under 16,000 characters, `spec/core.md` at most 4,400, each sheet in `spec/topics/` under 9,000. They are read whole by a model, so a sentence added must pay for itself. Every code example in them is compiled by the suite.
- **Docs**: the commit message or pull request says what was checked and on which systems. Do not claim a target or system as verified unless a test ran there.
- **Behaviour is deterministic**: the same program gives the same output on the interpreter, native and wasm. A change that makes them differ needs a stated reason.

## Spec budget

The three layers of the specification (`spec/core.md`, `spec/siqod.llms.md`, `spec/topics/*.md`) are read by models, and the first two on every prompt, so their room is shared. The rule, for agents and for humans:

- A new feature is documented in a topic sheet (`spec/topics/NAME.md`, first line `# Topic: NAME`, under 9,000 characters). When no sheet fits, create one and list it in `llms.txt` (`SIQ_BLESS=1 cargo test --release --test corpus` writes it). Every code block in it is compiled by `compiler/tests/spec.rs`.
- The full reference gets an addition only if a typical program needs it on the first page; then something of equal size moves out to a sheet, leaving a one-line pointer (`siq topic NAME`) when the material is rare. Keep at least 300 characters free in `spec/siqod.llms.md` (limit 16,000) and 100 in `spec/core.md` (limit 4,400). Do not raise the limits.
- Moving text must not lose information. Run `python compiler/tests/tools/spec_loss.py` (it compares the layers with the full reference at `origin/main`, or at the ref you give it): it must report zero unaccounted tokens, code spans, code blocks and sentences; a sentence reworded on purpose is listed in its `REWORDED` table with where its content lives.
- After any change in `spec/`, regenerate the copy inside the compiler: `siq topicsrc spec selfhost/src/topicsrc.sq`, then rebuild. The spec hash then changes: regenerate `SKILL.md` (`siq skill SKILL.md`) and `llms.txt` (`SIQ_BLESS=1 cargo test --release --test corpus`) with that compiler.

## Commit messages

English, in the imperative or a short noun phrase, with the task number first when there is one:

```
6.6e1: a request read by http.read_request has a body limit and one deadline for the whole request
Fix the header of unicode_data.sq so the generator output is stable
```

One logical change per commit. Rebase on `main` before you push; do not rewrite pushed history.

## Reporting security problems

Not here: see [SECURITY.md](SECURITY.md). Please follow the [Code of Conduct](CODE_OF_CONDUCT.md).

## License

There is no contributor licence agreement (CLA). By contributing you agree that your work is licensed as the project is: (Apache-2.0 WITH LLVM-exception) OR MIT, at the user's option. Contributions to `spec/`, `corpus/` and `examples/` are dedicated to the public domain the same way as the rest of those folders, under CC0-1.0 (see `COPYING.md` in each); everything else is under the repository licence.

Sign your commits off with a `Signed-off-by:` line (`git commit -s`), which certifies the [Developer Certificate of Origin 1.1](https://developercertificate.org/). It is encouraged now and required once there is an outside contributor.

Contributions made with an AI assistant are allowed. The submitter answers for them: for the licence, for the sign-off and for the correctness, and the same tests and review apply.
