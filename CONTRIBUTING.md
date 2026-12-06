# Contributing to Siqod

Thank you for looking at Siqod. The project is young and the tree moves quickly, so please open an issue before a large change.

## Build

The compiler is written in Siqod (`selfhost/`) and needs a seed to build the first time (see the README, "Quick start"):

```
bootstrap/bootstrap.sh                       # Linux, macOS (Apple Silicon): installs bin/siq
powershell -File bootstrap\bootstrap.ps1     # Windows: installs bin\siq.exe
```

The seed builds stage 1, stage 1 builds stage 2, stage 2 builds stage 3. **Stage 2 and stage 3 must be the same bytes**; the script checks it and prints the SHA-256 of each. A change to the compiler that breaks this is a bug, not a flaky test. Seeds are assets of the `seed-*` releases, pinned in `bootstrap/seeds.sha256`; a change that the pinned seed cannot compile needs a new seed, which only a maintainer can publish. `SIQ_SEED=rust` builds from the frozen Rust compiler in `bootstrap/rust/` (needs cargo and no network).

## Run the tests

Cargo only runs the tests; they drive the compiler built from `selfhost/` by `bin/siq`.

```
cd compiler
cargo test --release                                       # everything (long)
cargo test --release --no-default-features                 # the quick group, for the edit-and-test loop
cargo test --release --test spec --test cli --test expect  # the reference, the command line, the recorded outputs
cargo test --release --test corpus
```

The same commands work on Windows (PowerShell), Linux and macOS. Tests that need something the machine does not have (a GPU, QEMU, a phone, a Mac) skip with a message. Scratch directories go to the system temporary directory, or to `SIQOD_TEST_TMP`. Outputs are compared with recordings in `compiler/tests/expect`; `SIQ_BLESS=1` rewrites a recording, and an update is a decision: read the diff.

For a program of your own: `bin/siq check FILE`, `bin/siq run FILE`, `bin/siq test FILE`, `bin/siq fmt FILE`.

## Rules for a change

- **Library or compiler change**: add the test that fails without it, in the Rust test file for that area or as a Siqod `test` block.
- **Generated files** (`selfhost/src/stdsrc.sq`, `compiler/std/unicode_data.sq`, recorded expectations) say in their header which script writes them. Run the script; do not edit them by hand.
- **Spec size limits** (checked by `compiler/tests/spec.rs`): `spec/siqod.llms.md` under 16,000 characters, `spec/core.md` at most 4,400, each sheet in `spec/topics/` under 9,000. They are read whole by a model, so a sentence added must pay for itself. Every code example in them is compiled by the suite.
- **Docs**: a finished item adds one entry to the Log in `docs/tasks.md` with what was checked and on which systems. Do not claim a target or system as verified unless a test ran there.
- **Behaviour is deterministic**: the same program gives the same output on the interpreter, native and wasm. A change that makes them differ needs a stated reason.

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

By contributing you agree that your work is licensed as the project is: Apache-2.0 OR MIT, at the user's option.
