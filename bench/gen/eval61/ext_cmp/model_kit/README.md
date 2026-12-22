# External Comparison Model Kit (Siqod, Rust, Go)

This directory is the **public model kit** for the three-language external comparison benchmark (item 6.1). It contains **no reference solutions** and **no hidden test cases**: that answer key is kept outside the repository, so that a later model cannot learn it. `../runner.py` and `../scorer.py` take its directory from `--answer-key` or the environment variable `EXT_CMP_ANSWER_KEY`; only `runner.py --suite visible` works without it.

## Contents

- `tasks/<ID>-<slug>/task.md`: 20 language-neutral task specifications (12 single-file tasks `01`–`12`, 8 multi-module stateful programs `13`–`20`).
- `tasks/<ID>-<slug>/visible_cases.json`: visible example inputs and exact expected outputs for each task.
- `tasks_manifest.json`: machine-readable index of all 20 tasks, their single/multi-module kind, required modules, and case counts.
- `prompts/{siqod,rust,go}.md`: solver prompt templates for each target language.
- `siqod_topic_index.txt`: topic index accompanying `spec/core.md` for Siqod runs.

## Program Contract (All Languages)

1. Read UTF-8 text from standard input until EOF.
2. Write exact deterministic UTF-8 text to standard output and exit with code `0`. Input is well formed: lines end with LF, and only the forms described in the task occur.
3. Use standard library only (no third-party packages, no network/filesystem side effects).
4. For multi-module tasks (`13`–`20`), place each requested module in its own source file following the target language's layout:
   - **Siqod**: `src/main.sq` and `src/<module>.sq` (`use pkg.<module>`). The harness supplies `siq.toml` with `allow = ["stdio"]`.
   - **Rust**: `main.rs` and `<module>.rs` (`mod <module>;`), compiled with `rustc -O --edition 2021 main.rs`.
   - **Go**: `main.go` and `<module>.go` (all `package main`), compiled with `CGO_ENABLED=0 go build .` (harness supplies `go.mod`).
