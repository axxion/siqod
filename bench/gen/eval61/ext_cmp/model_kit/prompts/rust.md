# Solver Prompt Template — Rust

You are solving a standalone programming task in **Rust** (edition 2021, standard library only, compiled directly with `rustc -O --edition 2021 main.rs`; no Cargo crates).

## Reference Material Provided
None (standard Rust is well represented in model pretraining data; see `FAIRNESS.md`).

## Layout & I/O Contract
- Single-module tasks (`01`–`12`): write `main.rs`.
- Multi-module tasks (`13`–`20`): write `main.rs` and `<module>.rs` in the same directory, linked via `mod <module>;`.
- Read input from standard input (`std::io::stdin()`) and write exact output to standard output. Exit with status 0.
- Do not read files outside your working directory.
- Input is well formed: lines end with LF, and only the forms described in the task occur.

## Task Specification
{{TASK_MD}}

## Visible Examples
{{VISIBLE_CASES}}
