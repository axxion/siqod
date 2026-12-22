# Solver Prompt Template — Go

You are solving a standalone programming task in **Go** (Go 1.22, standard library only, compiled with `CGO_ENABLED=0 go build .`).

## Reference Material Provided
None (standard Go is well represented in model pretraining data; see `FAIRNESS.md`).

## Layout & I/O Contract
- Single-module tasks (`01`–`12`): write `main.go` (`package main`).
- Multi-module tasks (`13`–`20`): write `main.go` and `<module>.go` in the same directory (all `package main`). Do not write `go.mod`; the harness supplies it.
- Read input from standard input (`os.Stdin`) and write exact output to standard output. Exit with status 0.
- Do not read files outside your working directory.
- Input is well formed: lines end with LF, and only the forms described in the task occur.

## Task Specification
{{TASK_MD}}

## Visible Examples
{{VISIBLE_CASES}}
