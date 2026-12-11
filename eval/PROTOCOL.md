# Solver evaluation: protocol (kit for external agents)

Question: when a language model has to write a program from a text description, and sees the compiler's answer, does it write
correct programs in Siqod as often and as cheaply as in Python and Rust? This folder is the kit that answers it with agents
that cost nothing to run for the project (the maintainer's own subscriptions). **No model is called by any script here**:
the solver is an external agent that works in a prepared folder; the scripts prepare folders, check answers and score them.
The design is the one asked by items 9.200, 9.201, 9.206, 9.207 and 9.208 of `docs/tasks.md`. What is claimed from the
results is fixed in `PREREGISTRATION.md`, committed before any run.

## Files

| file | role |
|---|---|
| `run.py` | the harness: `plan`, `resume`, `prepare`, `check`, `siq`, `finish`, `status` (standard library only) |
| `common.py`, `sandbox.py` | shared helpers; the process runner with time and memory limits (vendored: the kit runs after being copied) |
| `build_tasks.py`, `refrunner.py` | author side: build the kit from the private sources, run the Python references |
| `check_refs.py` | author side: run second references (Siqod, Rust, Go) through the same check code |
| `dry_run.py`, `selftest.py`, `fixtures/` | the pipeline without a model; 3 public throwaway tasks for the smoke test |
| `score.py` | the statistics (needs the repository: it reuses `bench/gen/eval61/stats.py`) |
| `make_kit.py` | copies what a solver needs into a new folder |
| `manifest.json` | task ids, difficulty, category tags, case counts, hashes; the SHA-256 of the whole set |
| `PREREGISTRATION.md` | endpoints, tests, exclusions, stopping rule, what will not be claimed |

The task prompts, the test vectors and the references are NOT in the repository (it is public and models may train on public
data). They live in `eval-private/`, which is git-excluded; the repository holds only the hashes in `manifest.json`.

## Task format

A task is a text and a contract, the same for every language: the program reads standard input (and, for 8 tasks, files in its
current directory), writes standard output (and, for some of those, named files), exits with status 0. Text is ASCII. Integers
fit in 64 bits (the tasks that hash or count define their arithmetic with moduli and masks that keep every intermediate value
below 2^62, because Siqod panics on overflow where C-like languages wrap). No floats, no clock, no network, no randomness: every
task is deterministic and every rule of ties and order is in the text. Each prompt shows 3 worked examples (input, expected output).

The comparison rule (also told to the solver): CRLF becomes LF, trailing whitespace at the very end of the output is dropped,
nothing else is normalised (one wrong space inside a line fails). Output files are compared with the same rule.

Why this shape: stdin to stdout with a vector file is the one contract that Siqod, Python, Rust and Go can all meet without a
language-specific harness, so one task has one vector file and one checker for every language, and a paired design is possible.

## The task set

120 new tasks, written offline by the maintainer's assistant (not copied from a benchmark; each has an unusual rule, format or twist
so that a memorised solution does not apply). Mix: 48 easy, 48 medium, 24 hard. Categories (a tag only; no task is named here):
algo 12, ds 16, file 8, hash 12, json 10, num 11, parse 19, sim 11, sm 9, text 12. Of these 8 need files, 10 JSON and 12
are hashing or checksum utilities that use no cryptography. 9 to 18 cases per task (mean 12.0), 3 of them shown in the prompt.
The expected output of every case is what the Python reference prints, never typed by hand; the references are standalone
programs and every one of the 120 passes all its cases through `run.py`'s own check code (`check_refs.py`, Python).
Task ids (`q001` ...) are shuffled with a fixed seed and say nothing about the task.

Validation that the tasks are solvable and the vectors language-independent: a random 20 percent sample (24 slots, seed
20261211, `random.Random(20261211).sample(range(1, 121), 24)`, drawn before the tasks were written) got a second reference in Siqod,
written by the same author after the Python one (so not blind to it), and checked on all its cases with the real compiler: see the
Log entry in `docs/tasks.md` for the result. That proves the rules are implementable in Siqod and that the vectors do not depend on Python;
it does not prove that a model finds the tasks easy. Ten tasks of that sample also have a Rust reference (the dry run). Go is not installed
on the machine that built the kit (`go` is not on the PATH): the kit supports Go (`run.py` runs `go build` when the toolchain exists)
but this evaluation uses Siqod, Python and Rust; `run.py status` reports `go MISSING`.

JSON asymmetry, said once: Rust with the standard library only has no JSON parser, Python and Siqod have one. The 10 JSON tasks
use plain JSON only (strings without escapes, whole numbers) so that a hand-written reader is possible, but they cost Rust more.
The pre-registered analysis reports the JSON tasks apart and repeats the primary test without them.

## Conditions

| language | what the solver gets in the prompt file | tools |
|---|---|---|
| Siqod | the rules, `spec/core.md` (the core layer of the specification, about 1,480 tokens), the task | `siq topic`, `siq api`, `siq explain`, `siq ctx` through `python eval/run.py siq WORKDIR ...` (every call logged); the compiler's diagnostics in the check report |
| Python | the rules and the task, no language doc | the check report |
| Rust | the rules and the task, no language doc | the check report |

Versions are recorded in each model's `schedule.json` (`python`, `rustc`, `siq`, plus the SHA-256 of the compiler snapshot and of
`spec/core.md`). Siqod is built natively (`siq build`), Rust with `rustc -O --edition 2021`, Python runs as `python -X utf8`.
Per case: 10 s and 1024 MB; after two timed-out cases the others count as failed unrun.

## Design: paired, rounds, Latin square, batches

Every model solves every task in every language (360 units per model: 120 tasks x 3 languages). That is the paired design that the
exact McNemar test and the task bootstrap need. To keep the three solutions of one task apart, and to balance who sees a task first:

* The schedule has three rounds. In each round every task appears once. The language of a task in round r is `langs[(group + r) mod 3]`
  where `group` is a random split of the tasks into three equal groups stratified by difficulty, so over the three rounds each task
  gets each language once and in each round 40 tasks go to each language.
* Inside a round the order is a random permutation (seed recorded in `schedule.json`, default 2026121101, mixed with the model name); a task
  is never closer than 20 positions to its own occurrence in the next round, so the same task is never in the same batch and never in
  consecutive units.
* A batch is 20 consecutive units, all different tasks: 18 batches per model. `resume MODEL` prepares the folders of the current batch.
* The exposure index (1st, 2nd or 3rd time the model sees the task) is logged per unit. Carry-over (knowing the algorithm from the
  first language) is the main threat to a paired design; the scorer prints first-try rates by exposure and a first-exposure-only
  comparison (unpaired, different tasks), and the pre-registration names that as a sensitivity analysis.
* The solver is told not to copy across languages or tasks and never to open another unit's folder.

## Attempt policy

Attempt 1 is the first answer: its result is the primary metric (pass at 1). If it fails, up to 3 repairs using only the harness
feedback (4 checks at most per unit). A check that passes closes the unit. The unit ends with `finish`, which records the result.
The solver may not run the compiler or the interpreter itself: the only way to run is `check`.

## The feedback (a fixed format, the same for every language)

```
== check N of 4 (task ID, LANG) ==
RESULT: PASS | FAIL | COMPILE_ERROR (tool)
build: ok; visible cases p of 3; hidden cases q of H (their inputs and outputs are not shown); failures: a wrong_output, b runtime_error, c timeout
first failing visible case: example K        (only when a visible case fails)
input (stdin): ...  expected stdout: ...  your stdout: ...  first difference at line L; exit status; stderr (last lines)
```

* COMPILE_ERROR: Siqod: the records of `siq check --json` (errors first, one JSON record per line, the `explain` field removed, cut at
  whole records, at most 1,800 characters), and if the check is clean the output of `siq build`. Python: the `py_compile` message. Rust: `rustc`'s
  messages, cut at whole diagnostics. Paths and user names are scrubbed.
* Hidden cases are never revealed: only how many pass and the classes of failure. Only a failing VISIBLE case is shown (its input and expected
  output are in the prompt anyway). A runtime error shows the last lines of stderr, scrubbed.
* Outcome class of an attempt: `pass`, `compile_error`, `wrong_output`, `runtime_error`, `timeout`.

## What is logged

`eval-runs/MODEL/attempts.jsonl` (one JSON line per event): `prepare` (prompt tokens), `check` (timestamp UTC, unit, task, language, model,
attempt number, outcome class, visible and total cases passed, wall seconds of the check, peak memory, source bytes, source tokens, report
tokens, the token counter's name, SHA-256 of the source), `tool` (a reference-tool call and the tokens it printed). `results.jsonl` (one line
per finished unit): the fields the scorer uses (first-try pass, solved, attempts, repairs to green, tokens, difficulty, category, exposure).
`final/` keeps the last file of each unit. Nothing machine-specific is written: no paths, no host name, no user name.

Tokens: `tiktoken` `cl100k_base` when it is installed (the offline vocabulary), otherwise a regex proxy labelled `proxy-regex`; the scorer says which
counter made a table and warns about proxies. These are harness-visible tokens (prompt, every source version, every report, every reference lookup),
not the tokens an agent product bills: the external agents give no usage record.

## Scoring (`score.py`)

Per model: first-try pass rate per language with Wilson 95% intervals; Siqod against each other language, paired by task, exact McNemar, a
task-level bootstrap (10,000 resamples, seed 20261211) of the difference, Holm correction over the 2 comparisons; the same for pass within
3 repairs; repairs to green; source tokens (first answer and final); report tokens; harness-visible tokens to green with a paired log ratio on
the tasks both languages solved (a survivor view, said in the table); breakdown by difficulty and by category; by exposure index; the
minimum detectable effect at the achieved N. `python eval/score.py --selftest` checks all of it on synthetic data with a planted effect.

Minimum detectable effect at N = 120 paired tasks (exact McNemar, 80 percent power, alpha 0.025 = Holm's strictest step over 2 comparisons):
9.2 percentage points when 10 percent of the tasks differ between the two languages, 13.3 points at 20 percent, 15.8 points at 30 percent
(computed with `stats.mde`; at alpha 0.05 without correction: 8.3, 12.5, 15.0). If about 20 percent of the tasks differ between two languages, a
difference below 13 points cannot be called real with one model; the models are analysed separately.

## Batch plan (external agents)

18 batches of 20 units per model, 36 for the two models. How many sessions depends on how much one session of the agent product holds. Plan:
one session = 2 or 3 batches (40 to 60 units, each unit is 1 to 4 checks). That is 6 sessions per model (3 batches each), or 9 (2 batches each),
12 to 18 sessions in all; a session starts with `python eval/run.py resume MODEL` and ends when the batch list is finished, and a new session
continues with `resume` (the schedule and the logs on disk are the memory). Budget per unit is not a protocol question; if a model's
subscription limit stops the run early, the stopping rule of the pre-registration applies.

## Threats to validity (read before quoting a number)

* The tasks and their Python references were written by one model, not by independent people; style effects are possible. The tasks are new but
  not guaranteed unseen by the solvers.
* The vectors come from Python semantics (rounding, ordering); every rule is stated in the text, and the Siqod and Rust references agree
  on all cases they were run on, but a solver can still misread a rule that the references read the same way.
* Repairs in Siqod see structured compiler diagnostics, in the other languages the compiler's own text: that is the design (each language with its own tool),
  not a controlled variable.
* The Siqod condition has a language description, the others none (they know their language from training): a Siqod pass is the model plus the doc.
* Agent products are not raw models: system prompts, tools and memory differ between Gemini in Antigravity and DeepSeek. The two are never pooled in the primary analysis.
* The honour rules (no peeking, no copying, no other folders) cannot be enforced by a script; a violation noticed in the logs or notes is an exclusion
  (see the pre-registration), and absence of evidence of violations is not evidence of absence.
