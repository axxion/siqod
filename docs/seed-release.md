# Seed releases: what is pinned, how to check a seed, how a new one is made

A fresh clone builds the compiler from a **seed**: the executable of an older Siqod compiler, pinned by its SHA-256 in `bootstrap/seeds.sha256` and downloaded from a `seed-*` prerelease of the repository (R.2g). The seed compiles `selfhost/` (stage 1), stage 1 compiles it (stage 2), stage 2 compiles it again (stage 3); stage 2 and stage 3 must be the same bytes (`bootstrap/bootstrap.ps1`, `bootstrap.sh`). What that does and does not prove, and how the seeds themselves are tied back to source, is in `docs/verification.md`, "The trust chain".

## What is pinned today

The newest release is `seed-2027-01-01-8615541`: stage 3 of the commit `86155417c098ee118ed65d6bc9d6ac4a2bbba26e`. It holds one file for each system except macOS, whose file is recorded but not yet attached. `bootstrap/seeds.sha256` is the authority; the table is checked against it by `the_chain_manifest_agrees_with_the_pins_and_the_history` (`compiler/tests/repro.rs`).

| System | File | SHA-256 |
|---|---|---|
| Windows x86-64 | `siq-windows-x64.exe` | `f9463df7151566656ca70019d0d7c430743db28bb74d97ab8d9977ea26cef3ae` |
| Linux x86-64 | `siq-linux-x64` | `1e64738c4fea08810f74a9ea4586b525afd81138c1808dd0e5b1449f23c9dd1b` |
| Linux AArch64 | `siq-linux-arm64` | `d7b24cdc31b6b1d2a2f952fbdd68b761131e22c7df29205c710b82d88747d373` |
| macOS Apple Silicon | `siq-macos-arm64` | `fb6fce21d0b66ed4513200bb2c17eb203fa9bff9ab19ac8422c4453740a3d3d2` (cross-built and not yet run on a Mac: not attached to the release and not pinned in `seeds.sha256` until it has) |

`bootstrap/chain.sha256` holds the same hashes for every earlier release and for the commits in between that the chain needs (bridges), one line per commit and file, with the commit each is stage 3 of.

The sources may be newer than what the pinned seed can compile. `bootstrap.sh` and `bootstrap.ps1` then build, with the seed, the commits that `chain.sha256` lists after the seed's own (read with `git archive`, so the history must be there), each with the compiler before it, and the last of them builds stage 1. `the_pinned_seed_builds_the_tree` does the same, so it fails when the last link no longer reaches the tree.

## Checking a seed you downloaded

You need this repository with its history (`git fetch --tags`), and the files under the names above in one directory:

```
powershell -File bootstrap\verify-seed.ps1 -Dir DIR        # Windows
sh bootstrap/verify-seed.sh DIR                            # Linux, macOS
```

It prints one `ok:` or `FAIL:` line for each check and ends with `all checks passed` or a count of failures (status 1):

1. the SHA-256 of every file is pinned in `bootstrap/seeds.sha256` and listed in `bootstrap/chain.sha256`, both name the same commit, and that commit is the one the release's tag names in your clone;
2. the seed of your system compiles `selfhost/` of that commit (read from git, not from the working tree) and writes **its own bytes**: a seed is stage 3 of its commit, so a compiler built from it must reproduce it. A seed that is not the compiler of that source fails here;
3. that compiler writes each other file in the directory with `--target` and the bytes are equal (the files of the systems you cannot run are checked this way).

It does not need the network, changes nothing outside `selfhost/target/chain`, and does not trust the seed more than the source: a seed that passes is the fixed point of the source it names, so a hidden change in the executable would have to be in the source too, or have been made by a compiler that carries it forward (the limit that `docs/verification.md` states).

To check the whole history of seeds back to a compiler that is not a Siqod binary: `powershell -File bootstrap\verify-chain.ps1 -AllTargets` (or `sh bootstrap/verify-chain.sh --all-targets`). It builds the frozen Rust compiler with cargo (offline: it has no dependencies), rebuilds every link of the chain and stops at the first hash that differs from `chain.sha256`.

## Is a new seed needed?

When the sources start to use something that neither the pinned seed nor the chain's links after it can build (R.2g): `cargo test --test repro the_pinned_seed_builds_the_tree` fails, or `bootstrap/verify-chain.ps1 -Tree` says that the last link cannot build the working tree. The old seed stays published; the new one is added, never replacing a line.

## Release check list (maintainer)

Nothing here is done by a script that publishes: the scripts build and check, the steps that change GitHub are written out for the person who does them.

1. **A clean commit C of `main`**: the suites green on the systems you can reach (`bootstrap`, `repro`, `cli`, `spec`, `expect`), `git status` clean, the history of this clone not shallow.
2. **The chain as it stands passes**: `bootstrap\verify-chain.ps1` (and `-AllTargets` once). A failure here is a finding, not a step to skip.
3. **Build the release files**: `bootstrap\verify-chain.ps1 -Add C` (Windows; the last link must have been built by step 2 in the same `SIQ_CHAIN_DIR`). It compiles C with the last link of the chain (stage 1, 2, 3, equal 2 and 3), cross-builds the other three systems with stage 2, copies the four files under their release names into `<work>\add\release\`, and prints the lines for both manifests. If the last link cannot build C, it is a bridge problem: choose a commit between them (the last commit that the last link builds) and add that first with `-Add` (its line has `-` as the tag); `-FromRust -Patch NAME` is for a link that the Rust compiler can build once a few lines are renamed (`bootstrap/bridge`).
4. **Check the files as a user would**: `bootstrap\verify-seed.ps1 -Dir <work>\add\release -Commit C`, then the same on Linux x86-64 (`sh bootstrap/verify-seed.sh DIR C`, WSL or a machine), on Linux AArch64 if there is one, and on the Mac (the file of that system must rebuild C into its own bytes there, natively: that is the check that the cross-built file is the native compiler's). Only a system that has run its file may be pinned: a file nothing has run is attached to the release and left out of `seeds.sha256`, as `siq-linux-arm64` was.
5. **Write the manifests**: append the printed lines to `bootstrap/chain.sha256` (the tag field `seed-DATE-SHORTCOMMIT`, e.g. `seed-2026-12-20-1a2b3c4`), the lines of the systems that ran to `bootstrap/seeds.sha256` (the same tag; the tag is the date of the day and the first 7 characters of C). Update the table above and the sentence "The newest release". Run `bootstrap\verify-chain.ps1` again: the new link must match, and `cargo test --test repro the_chain_manifest_agrees_with_the_pins_and_the_history`.
6. **Re-bless**: `SIQ_BLESS=1 cargo test --test repro the_pinned_seed_writes_the_recorded_bytes` with the new seed as `SIQ_SEED`, review the diff of `compiler/tests/expect/builds.txt` (the other hosts verify it), and put under "Seeds refreshed (DATE)" in the commit message the chain, the hashes (first 8 characters) and the checks of step 4.
7. **Commit and push** to `main` (the commit that holds the manifests is after C; the tag names C, not that commit).
8. **Publish (the maintainer only)**: a prerelease whose tag is `seed-DATE-SHORTCOMMIT` at C with the four files:

```
git tag seed-DATE-SHORTCOMMIT C
git push origin seed-DATE-SHORTCOMMIT
gh release create seed-DATE-SHORTCOMMIT --repo axxion/siqod --prerelease --title "Seed executables (SHORTCOMMIT)" <work>/add/release/*
```

9. **Afterwards**, from a fresh clone: `bootstrap\bootstrap.ps1` with no `SIQ_SEED` downloads, checks and builds; `bootstrap\verify-seed.ps1 -Dir` on the files downloaded from the release (not the ones you built) passes. The old releases stay.

Never: change a hash in `seeds.sha256` or `chain.sha256` to make a check pass (a hash that does not match is the finding), re-upload a file of a published tag (publish a new tag), or pin a file no system has run.
