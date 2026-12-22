# Solver Prompt Template — Siqod

You are solving a standalone programming task in **Siqod** (edition 2027, standard library only).

## Reference Material Provided
Because Siqod is a new language not present in model pretraining data, you are given:
1. `spec/core.md` (core language specification, 4,400 bytes).
2. `model_kit/siqod_topic_index.txt` (list of topic sheets available via `siq topic <name>`).

## Layout & I/O Contract
- Single-module tasks (`01`–`12`): write `main.sq`.
- Multi-module tasks (`13`–`20`): write `src/main.sq` and `src/<module>.sq` (import with `use pkg.<module>`). Do not write `siq.toml`; the harness supplies it with `allow = ["stdio"]`.
- Read input from standard input (`use std.io`, `io.lines()` or `io.read_all()`) and write exact output to standard output (`print(...)` or `io.write(...)`). Exit with status 0.
- Do not read files outside your working directory.
- Input is well formed: lines end with LF, and only the forms described in the task occur.

## Task Specification
{{TASK_MD}}

## Visible Examples
{{VISIBLE_CASES}}
