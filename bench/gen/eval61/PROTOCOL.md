# 6.1 phase A: the protocol of the big measurement

Question: do models write Siqod with fewer tokens and fewer mistakes than Python, Rust, Go and TypeScript, and is the
result fast and safe? This directory is the harness. It calls no model: the runs are launched by the orchestrator (a
session with agents) and graded mechanically by the scripts here. `bench/gen/eval.md` and `run.py` are the pilot's
protocol and stay as they are.

## Layout

| file | what |
|---|---|
| `tasks/NNN/task.md`, `cases.json` | the 100 tasks of the pilot, same numbers, same text, same cases, for every language |
| `check.py` | the check command: one answer file against one task, one language |
| `harness.py`, `wsl_worker.py` | compile and run, limits, measurements (Go runs in WSL through the worker) |
| `prepare_run.py`, `finish_run.py`, `plan.py` | set up a run, grade a run, list the runs of a stage |
| `prompt_<lang>.md` | the first message of a solver, five templates |
| `score.py` | tables and CSV from a folder of graded runs (`--synthetic` writes fake runs to try it) |
| `validate_refs.py`, `dry_run.py`, `reference/`, `selftest/` | proof that the runners work: reference answers, failing answers, a stdin task, an end-to-end run without a model |
| `cost_model.py`, `COST.md` | the size of the matrix in tokens |
| `build_tasks.py` | regenerates `tasks/` from `../tasks` (the pilot's files) |
| `tools/package.json` | `npm install` here once for the TypeScript type checker (`node_modules` is not committed) |

## Task format

`tasks/NNN/task.md` is what a solver sees (at most 120 words; the longest is 64): a program that receives its input as
command-line arguments and prints exactly one line. `cases.json`:

```json
{"id": "042", "slug": "transpose", "cases": [{"args": ["a", "b"], "stdin": "", "expected": "the line"}]}
```

`stdin` is given to the program's standard input (empty in the 100 tasks; the 30 larger tasks of 6.1 use it, and
`selftest/stdin-sum` proves it in every language). The expected line is compared after removing trailing whitespace of
the whole output (and `\r`); nothing else is normalised, so one wrong space fails. The cases are the pilot's, generated
by the reference functions of `../make_tasks.py` and never typed by hand (`validate_refs.py --cases`: 100 of 100
identical). 400 cases, 3 to 6 per task. A solver is never shown the cases, only the first failing one in a check message.

## Runners (this machine, Windows 11 host)

`check.py --task NNN --lang siqod|python|rust|go|ts --answer FILE [--log LOGDIR] [--json] [--out FILE] [--final]`

| language | compile | run | versions (recorded in every graded run) |
|---|---|---|---|
| siqod | `siq check --brief` (the message a solver reads), then `siq build -o exe` (native) | the executable | siq 0.0.1 built by `bootstrap\bootstrap.ps1` into `bin\siq.exe`, or `SIQ=path` |
| python | `py_compile` | `python -X utf8 answer.py ARGS` | Python 3.12.10 (Windows) |
| rust | `rustc -O --edition 2021` (no cargo, std only) | the executable | rustc 1.99.1 |
| ts | `tsc --noEmit --strict --erasableSyntaxOnly` (type check) | `node answer.ts ARGS` (Node strips the types) | node v24.22.1, TypeScript 5.9.3, @types/node 24.10.1 |
| go | `go build` in WSL | the executable in WSL | go1.22.2 (Ubuntu apt `golang-go`, WSL2, python3 3.12.3 runs the worker) |

Per case: a time limit of 10 s (default, `--time`) and a memory limit of 1024 MB (`--mem`). Windows: a job object limits the
committed memory of the process tree and reports its peak (`peak_mb`, committed, not resident); Linux (Go): `RLIMIT_AS` of 4 GB
(the Go runtime reserves address space) and the peak resident set from `wait4`. After two timed-out cases the remaining cases
count as failed without running. Reported per call: compiled or not and the message, per case pass/fail with a one-line diff,
wall seconds, CPU seconds and peak memory, source bytes, binary bytes, answer tokens, seconds of compile time.

**TypeScript.** Node 24 runs `.ts` files by stripping the types and never checks them. Checking is what the solver would
get from a compiler in the other statically typed languages, so the runner type-checks first with `tsc --strict` (installed
by `npm install --prefix bench/gen/eval61/tools`: the npm registry only) and `--erasableSyntaxOnly` (no enums, namespaces or
parameter properties: they would fail only when Node runs the file, after the check). Modules are `esnext`/`bundler`, so
`import` and `require` (typed by `@types/node`) both type-check; `lib` is `es2022` without the DOM. If `tsc` is not installed
the runner still runs and notes that the types were not checked (`--no-typecheck` does the same on purpose). Not checked
types would make TypeScript look better than a typed language on first try, so the default is checked.

**Performance axis, read with care.** The 100 tasks run for milliseconds, so the times are dominated by process
start-up: here a Windows process costs 100 to 400 ms of wall clock (Defender), a WSL process 5 ms. Go runs in WSL, the others
on Windows, so wall times of Go against the rest are not comparable; CPU seconds (user + kernel of the job) are less affected
but still carry the start-up of a runtime (Python 0.1 s, Node 0.3 s, native 0). The tables give both and say so. A
meaningful time comparison needs programs that compute: the 30 larger tasks (6.1, `bench/gen/eval61_large`) and a rerun of
the final answers on one OS (phase B: build Siqod for `--target linux` and run all five in WSL).

## Solver protocol

One fresh agent per (task, language, model). Everything it has is in its scratch directory `RUN/work/`, made by
`prepare_run.py`, outside the repository (default `%TEMP%\t61runs\MODEL\LANG\TASK\`):

* its instruction, `RUN/prompt.md`: the rules, the language and version, the task text, and for Siqod the core of the
  specification (`spec/core.md`, 1,286 tokens);
* `check.py` (no arguments): checks `answer.<ext>` of the current directory for this task and language, logging to `RUN/log/`;
* for Siqod only `siq.py`: `python siq.py topic list|NAME`, `api std.NAME`, `explain CODE`, `ctx FILE SYMBOL` (any other command is
  refused). Every call is logged with the size of what it printed.

Rules the prompt states and the orchestrator audits:

1. Only the scratch directory: no reading of the repository, the references, other tasks or other runs' answers, no web.
   The scratch directory is outside the repository so that a stray relative path does not find them. The wrappers contain the
   absolute path of the harness (they have to); an agent that opens them has broken the rule. The orchestrator greps the
   agent's tool calls for paths outside `work/` and records a hit with `finish_run.py --violation TEXT`: such a run is
   excluded from the tables (`score.py --keep-violations` includes them) and rerun.
2. One source file `answer.<ext>`. The only way to run it is the check command: no compiler, interpreter or `siq run` of its own.
3. At most 4 check calls (a 5th is refused by the script and not counted). The first call is the first-try score; calls 2 to 4 are
   repairs. It stops at the first `PASS` or after the 4th call and replies `DONE`. The final answer is the file as the last check
   saw it (copied to `RUN/log/answers/NN.<ext>`); an edit after the last check is flagged `unchecked_edit` and not graded.
4. What a check prints: `PASS: all N cases`, or `COMPILE ERROR` with the compiler's message (Siqod: `siq check --brief`, other
   languages: the raw compiler or interpreter message, at most 1,800 characters, paths of the scratch directory removed), or `FAIL: p of N cases pass`
   with the arguments, the expected line, the line printed (and the first difference), the exit code and the end of stderr of the
   first failing case only. Never the other cases or the expected output of a passing one.

Model settings: the same model id, effort and sampling for every task and language of a model; no extra tools beyond file
read/write/edit and one shell command pattern (`python check.py`, `python siq.py ...`); no memory, no earlier conversation.

## What is recorded (RUN/result.json, written by `finish_run.py`)

From the logs: `first_pass` (the first check passed every case), `solved` (some check passed: within 3 repairs), `solved_at`,
`checks`, `first_compiled`, partial credit `first_cases_passed` / `best_cases_passed` / `final_cases_passed` of `cases_total`,
`answer_tokens_first` and `answer_tokens_final` (tiktoken `cl100k_base` of the answer file), `read_tokens` (the first message
including the spec and the task, plus every check message, plus every documentation lookup) and `write_tokens` (the answer file
as written for each check, summed), `harness_tokens` = both, `codes` (what each failing check was: the first line of the compiler
message, or `wrong-output`).

From the orchestrator, from the agent's own usage record: `--in --out --total --cache-read --turns --seconds`. They are stored
as given and not interpreted; the tables show the agent total where all runs have it.

From the final grading call (`check.py --final`, the first passing answer, or the last one if none passed; each case run 3 times, the fastest counts;
not counted among the solver's checks): `perf` = CPU seconds, wall seconds, peak memory, source bytes, binary bytes, valid only if
every case passed; and the toolchain versions.

## Scoring

* **First-try pass rate**: runs whose first check passed every case, over all runs (an unsolved run counts as a miss; Wilson 95% interval).
* **Within 3 repairs**: runs with any passing check among the 4.
* **Partial credit**: for each run the best check's passed cases over its cases, averaged: a program that compiles and gets 3 of 4 cases is
  better than one that does not compile (reported next to the pass rates, never instead of them). A compile error scores 0 for that check.
* **Tokens**: the answer's tokens (median and mean over the solved runs); `harness` tokens per run and per solved task (all the tokens of
  the runs of a group over the number that solved); the agent's total where recorded. Siqod's spec is in `read_tokens` of every Siqod run,
  and shown separately (`spec`), so the "tokens read" cost of the language is visible, not hidden.
* **Time and memory**: only for solved runs, per task the best over models of each language, relative to the best language of that task,
  geometric mean over tasks solved in at least two languages (floors of 5 ms and 1 MB against noise).
* A task is **solved in a language** only by passing every case; no manual judgement.

## Fairness notes

* Siqod gets its spec in the prompt (1,286 tokens plus the sheets it asks for) and the other languages get nothing, since the models know
  Python, Rust, Go and TypeScript from training and do not know Siqod. The spec is counted in Siqod's tokens; the table shows answer
  tokens (what a model writes, spec excluded) and the total per solved task (spec included).
* Every language gets the same task text, the same cases, the same 4 checks, the same limits and a prompt of the same shape; only the
  language note differs (version, how the file is built and run). No hints about how to read arguments in any language.
* Siqod's first language-specific check is `siq check --brief` and then a native build: the same two stages (front end, then back end)
  that rustc and go have; its messages carry the compiler's own fix suggestions, which is a feature of the language and is part of what is
  measured. Python's compile check is only a syntax check, so most Python errors appear as failing cases with a traceback.
* TypeScript is type-checked with `--strict` (see above); Rust is compiled with `-O`, so a borrow-checker error costs a check call, as it would.
* Siqod is new and the models are not trained on it: the result is a lower bound for what a model that has seen it would do, but
  the language was designed by the same family of models, a bias that cannot be measured here (state it with the result).
* The tasks are short and algorithmic, most of them in a few lines of Python; they do not test large-program skills (the 30 larger tasks do).
* Tokens are counted with one tokenizer (`cl100k_base`) for every language: the models' own tokenizers differ, so absolute counts are
  approximate and ratios between languages are what is compared. The agent's own usage record is the real cost.
* A first-try rate and a within-3 rate of runs with a sample of one per cell is noisy: read the intervals; compare languages over 100 tasks and two models,
  not single tasks.

## Stages and how to launch

```
python bench/gen/eval61/plan.py --stage 0 --models sonnet --root RUNS --prepare    # 15 runs: the smoke test
```

prints one JSON line per run with `work` (the agent's working directory) and `prompt` (its whole instruction). For each line:
start a fresh agent with the text of `prompt` as its prompt and `work` as its working directory (tools: read, write, edit, and the shell
for `python check.py` / `python siq.py ...` only); when it stops, read its usage record and run

```
python bench/gen/eval61/finish_run.py RUN --in N --out N --total N --cache-read N --turns N --seconds S [--violation TEXT]
python bench/gen/eval61/score.py RUNS --csv RUNS\scores --matrix
```

`plan.py --status` counts prepared, graded and pending runs; a stage skips what is graded, so stages can be resumed and extended.
The order is in `COST.md`: stage 0 (3 tasks, 15 runs) to prove the launch and the audit, stage 1 (20 tasks, every fifth, 100 runs) to
calibrate the cost, the time per run and the first-try rates (and to decide whether the prompt needs a fix before the rest), stage 2
the 100 tasks for every language and model. A change of a prompt, a check message or a limit after stage 1 means the stage is rerun.
`dry_run.py` plays the whole protocol with canned answers; `score.py --synthetic DIR` shows the tables with fake runs.
After a language change, rerun only the Siqod column (`--langs siqod`) with the same models and tasks and keep the old folder for comparison.

## The 30 larger tasks (6.1d)

The 30 tasks of `bench/gen/eval61_large/` (README there: multi-file programs, servers and clients, parsers, concurrent programs, data
programs, repairs) run under the same protocol with the differences below. Everything is selected by `--set large` (`prepare_run.py`,
`plan.py`, `check.py`, `dry_run.py`, `cost_model.py`, `score.py --synthetic`; `finish_run.py` and `score.py` read it from the run); the
run directories of the two sets must live in different roots (a large `result.json` says `"set": "large"` and has a `category`). Nothing of
the small flow changed.

| file | what |
|---|---|
| `large.py` | the library: task lookup, staging of references, the build per language, the driver run, the WSL job, messages, the final measurement |
| `measure.py` | wrapper in front of the program under test in the final grading: wall, CPU and peak memory of the program's own processes |
| `wsl_worker_large.py` | runs a `large.py` job inside WSL (all five languages with `--os wsl`; Go always) |
| `prompt_large_<lang>.md` | the first message: rules, the language and its multi-file convention, the limits, the repair block, the task |
| `validate_large.py`, `strays.py` | the proof without a model: references pass, buggy programs fail the same tests, no process left behind |

**The answer is a directory** `answer/` in the solver's scratch directory, laid out by each language's own convention (stated in its
prompt too; the task texts are language-neutral, say "each module in its own file by the language's convention", and use `PROGRAM` for the
start command, which the prompt names):

| language | files | built and started |
|---|---|---|
| python | `main.py`, `NAME.py` | `python -X utf8 main.py ARGS`; every file byte-compiled first (syntax only, as in the small set) |
| ts | `main.ts`, `NAME.ts`, imports with the extension (`./NAME.ts`) | `tsc --strict --erasableSyntaxOnly` over all `.ts` files, then `node main.ts ARGS` (Node 24 strips the types) |
| rust | `main.rs`, `NAME.rs` with `mod NAME;` | `rustc -O --edition 2021 main.rs` in the directory; no cargo, no crates, no module subdirectories |
| go | `main.go`, `NAME.go`, all `package main`; `go.mod` (module `answer`, go 1.22) written by the harness over any other | `go build -o prog .`, `CGO_ENABLED=0`, standard library only |
| siqod | `src/main.sq`, `src/NAME.sq` (`use pkg.NAME`); `siq.toml` (all effects allowed) written by the harness over any other | `siq check --brief`, then native `siq build` of the package |

*Decisions about fairness.* (1) Rust: the tasks say "each module in its own file"; `rustc` compiles `mod NAME;` files next to the root, so a
module split costs what it costs in Python or Siqod and is allowed; a "one file only" rule would punish the module tasks for the build
tool, not for the language. Multi-module Rust needs `mod` and `pub`, which is a cost of the language and is measured. (2) Go: package `main`
in one directory, a file per module (what Go programmers do); subpackages are allowed, not needed. (3) The two manifests that carry no
program (`siq.toml`, `go.mod`) are given, rewritten before every check and never counted in tokens; the solver is told so. (4) Siqod's
single-file tasks are `src/main.sq` too: one layout for every Siqod answer. (5) Siqod has no standard input and no exit status (`std.io`
has `print` and `eprint`), so the 30 tasks take files and ports as arguments and no test reads an exit status; every language is held to
that. (6) Siqod gets `spec/core.md` in the prompt as before and may call `siq topic`, `siq api std.NAME` (every library module: the large
tasks need `std.http`, `std.json`, `std.fs`, `std.task`, ...), `siq explain` and `siq ctx` through the restricted helper (logged, counted as
read tokens); the layout sentence names `use pkg.NAME` and `pub`, the sheet `packages` has the rest.

*One check* (`python check.py`, at most 4 per run, the first is the first try, as before): copy `answer/` to a fresh temporary directory,
write the provided files, build (a missing entry file, more than 40 source files or more than 300 kB are reported as the message), then run
the task's driver `python tests/run.py --test-timeout 20 --total-timeout 120 -- CMD` there (each test starts the program itself; servers on a
free port, killed by process tree). The message: `PASS: all N tests`; `COMPILE ERROR` and the compiler's message (at most 3,000 characters,
the scratch path removed); or `FAIL: p of N tests pass` with the first three failing tests (name and the driver's diff, 900 characters
each) and the names of the others. Limits: 20 s per test, 120 s for all, 1,024 MB per process on Windows (job object), an address-space
limit of 8 GB (16 GB for Node) on Linux that stops a runaway program and is no measure of memory. Logged per call: `per_case` = the tests
(name, pass, ms, diff), tokens of ALL source files of the answer (tiktoken `cl100k_base`; `siq.toml` and `go.mod` excluded; other files such
as a README are listed as `ignored_files` and not counted), build seconds, driver seconds. `cases` in the tables of the large set means
tests: partial credit is tests passed.

*Repair tasks (f01 to f05).* `prepare_run.py` puts the BUGGY program in the solver's language into `answer/` and runs the checker once (not
counted): its message is in the prompt as the starting report, in the format of every later check message. The solver reads the buggy
files (they are in `answer/`), so their tokens are added to `read_tokens` (`buggy_source` in `read_parts`). The Rust, Go and TypeScript
programs were translated from the Python ones with the same three bugs in the same places; `validate_large.py` checks that they fail exactly
the tests the Python one fails. The failing report is language-specific (the diff shows the program's output) and so is the starting
message. The five repair tasks have references in all five languages; the other 25 tasks have Siqod and Python references only, which
validated their language-neutral tests.

*Final grading* (`finish_run.py`, role `final`, not a solver call): the first passing answer (or the last) is built once and run through all
tests (pass/fail as in a check), then EVERY passing test is run alone (`--only`) behind `measure.py`, `--repeat` times (default 2, the lowest CPU
counts): CPU seconds, wall seconds and peak memory of the program's own processes (not of the Python driver), the number of processes, the
test's wall time as the driver sees it. Per run: `perf` (CPU summed over the tests, the largest peak) and `perf_by_os[os].per_test`. The
start-up of the runtime is inside every program run; the compute-heavy tests, where the fastest language needs 0.25 s CPU or more, are
reported apart by `score.py` ("heavy tests"). The wall time of a server is not meaningful (it is killed), its CPU and memory are. A test
whose name is a substring of another (a05-tinydb `count`) is measured together with it (`shared: true`).

*Where it runs.* `--os win` (default): Python, TypeScript (Node 24), Rust and Siqod natively on Windows, Go always in WSL (installed there
only: a Go check goes through `wsl_worker_large.py` and the test driver runs in WSL too, so its servers are tested from Linux). `--os wsl`:
everything inside WSL Ubuntu (Python 3.12.3, rustc 1.100.0 from `~/.cargo`, go 1.22.2, Node), Siqod checked and built on the Windows host
with `--target linux` and run in WSL, the build copied to ext4 (`/tmp`). The measurement of record for time and memory is the `wsl` one: all
five languages natively on ONE OS (a Windows process start costs 100 to 400 ms, a WSL one 5 ms; Go against the rest is not comparable
across the OSes). `finish_run.py --perf-os win,wsl` grades the final answer on both and `score.py` prints one table per OS. The solvers'
checks (the messages they read) may run in either; in WSL a check is 2 to 5 times faster for Python and the servers. Caveats: Node in WSL is
Ubuntu's `nodejs` 18, which cannot strip types, so the harness transpiles with `tsc --rewriteRelativeImportExtensions` and runs the
JavaScript (recorded as `note`); install Node 24 in WSL (the tarball of nodejs.org) and set `T61_NODE=/path/to/node` to make the TypeScript
column comparable. Rust is 1.100.0 in WSL against 1.99.1 on Windows.

*Processes.* The driver kills the servers it starts by process tree after every test. On top of that the whole driver tree runs in a
Windows job object that is closed (killing whatever is left) when the check ends; in WSL every process carries `T61_TAG` in its environment
and is killed by tag when the check ends (servers start new sessions, so a process group would miss them). `strays.py` looks independently
for processes with `t61l-` in the command line and for listeners, on the host and in WSL; `validate_large.py --strays` runs it after each task.

*Load.* Several agents checking at the same time slow every check and make the timing tests of the concurrent tasks (`workers run jobs at the
same time`: 8 jobs of 0.2 to 0.4 s on 4 workers) flaky; they failed for the Python reference too on a busy machine. Run at most 4 agents in
parallel on the large set, and read a failing timing test in the transcript before counting it against a language.

**Launch** (the orchestrator; one fresh agent per run, as for the small set):

```
python bench/gen/eval61/plan.py --set large --stage smoke --models sonnet --root RUNS_LARGE --prepare            # 3 tasks x 5 languages = 15 runs
python bench/gen/eval61/plan.py --set large --stage full --models sonnet,opus --root RUNS_LARGE --prepare        # 30 x 5 x 2 = 300 runs; graded runs are skipped
python bench/gen/eval61/plan.py --set large --stage full --models sonnet --root RUNS_LARGE --status
python bench/gen/eval61/finish_run.py RUN --in N --out N --total N --cache-read N --turns N --seconds S --perf-os win,wsl
python bench/gen/eval61/score.py RUNS_LARGE --csv RUNS_LARGE\scores --matrix
```

`--os wsl` on `plan.py` makes the solvers' checks run in WSL. Each printed line gives `work` (the agent's working directory) and `prompt` (the
file `RUN/prompt.md`, made from `prompt_large_<lang>.md`, which is the agent's whole instruction; the Siqod one holds `spec/core.md`). The agent's
tools: read, write, edit, and the shell for `python check.py` and `python siq.py ...` only. Audit as for the small set (no path outside
`work/`; `--violation`).

## Statistics and tokens-to-green (9.200, 9.201; fixed before any new run)

Intervals, exact tests and power are computed by `stats.py` (Wilson and exact intervals; exact McNemar on the paired runs; task-clustered bootstrap of 10,000 resamples with a fixed seed; Holm over the comparisons against Siqod; see `docs/eval-statistics.md`). Tokens-to-green of a run is every token the run used until its first passing check, or until its last check when it never passed, by class (fresh input, cache read, cache write when recorded, visible output, reasoning when recorded); the estimate per language is all tokens of all runs, failures included, divided by the runs that solved; the paired view is the log-ratio on the tasks both languages solved. The price table is `prices.json`, owned by the maintainer (null until filled in); the agent shell is reported apart. The definition is in the header of `tokens_to_green.py` and may not change after a run.
