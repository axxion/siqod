# 6.1 phase B: 30 larger tasks

Thirty realistic programs, each solved by a model in ONE language per run and judged as a black box
by a Python driver that works against any language's program. Six groups of five:

| prefix | group | what the solver gets |
|---|---|---|
| `a` | multi-file programs | `task.md`: the contract and the modules to write (one file each) |
| `b` | servers and clients over loopback TCP/HTTP | `task.md` |
| `c` | parsers and interpreters | `task.md` |
| `d` | concurrent programs | `task.md` |
| `e` | data processing | `task.md` |
| `f` | repair | `task.md` with a symptom, the buggy program (`buggy/LANG`) and the failing test output (`failing/LANG.txt`) |

## A task directory

```
NN-name/task.md        what the solver sees (the exact CLI or protocol contract, the file layout)
NN-name/tests/run.py   the driver: python tests/run.py [--only NAME] [--pretty] -- CMD ARGS...
NN-name/ref/siqod      reference (a `main.sq`, or a package: `siq.toml` + `src/main.sq` + `src/MODULE.sq`)
NN-name/ref/python     reference (`main.py` + modules)
NN-name/buggy/LANG     repair tasks: the reference with 1 to 3 injected bugs
NN-name/failing/LANG.txt  repair tasks: the failing output of the buggy program (written by validate.py --write)
NN-name/meta.json      category, difficulty, human minutes, what it needs (net, task), entry points, bugs
```

`CMD ARGS...` is the command that starts the program in whatever language, for example
`python ref/python/main.py`, `siq run ref/siqod/main.sq --`, `siq run ref/siqod --` (a package),
`./prog`, `node main.js`; the driver appends the task's own arguments (absolute paths of input files
in a fresh temporary directory, or a port). The working directory is the checker's. A server is
started with the port as its LAST argument, polled until it accepts connections and killed with its
process tree. The driver prints one JSON object (per-test pass/fail, a short diff, milliseconds) and
exits 0 only when every test passed. Per-test and total timeouts: `--test-timeout` (20 s) and
`--total-timeout` (120 s). `_lib/harness.py` is the shared part.

## Contract limits that come from Siqod today

When the tasks were written Siqod had no standard input and no way to set the exit status, so every task
takes files and ports as arguments and reports errors as lines on standard output; no task depends on the
exit status. Since 6.1g the library has `io.read_line`, `io.write`, `proc.exit` and a `main` that returns a `Res`
(see `docs/tasks.md`), and seven of the Siqod references were rewritten with the new functions (table in
`RESULTS.md`); the task texts and tests did not change, except (6.1o) c03 (the error kinds, and that an `error:` line still ends with exit status 0: `run_ok` treats any other status as a crash, as in every task that does not say otherwise) and c04 (the `pc` of an error counts from 0).

## Running it

```
python validate.py [--only a01 b0 ...] [--runs 5] [--write]
```

checks every reference (N runs each, each within 20 s), that the buggy programs fail (and not
every test), that Siqod references are `siq fmt` clean, and counts tokens (tiktoken `cl100k_base`) and
non-blank lines; `--write` stores `results.json`, `RESULTS.md` and the `failing/` texts. The
Siqod compiler is `bin/siq.exe` (`bootstrap\bootstrap.ps1`) or `--siq PATH`.

References have no comments or docstrings, so the token counts compare code to code. The five repair tasks (f01 to f05) also have Rust, Go and TypeScript references and
buggy programs (`ref/rust|go|ts`, `buggy/rust|go|ts`, translated from the Python ones with the same bugs; checked by
`../eval61/validate_large.py`); the other 25 tasks have Siqod and Python references only. The solver-facing protocol for these
tasks (an answer is a directory, `--set large`) is in `../eval61/PROTOCOL.md`, section "The 30 larger tasks".
