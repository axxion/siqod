# Cost of the 6.1 matrix (estimate before any model runs)

Produced by `python cost_model.py` (offline; flags `--overhead`, `--think`, `--factor`). Planned matrix: 100 tasks x 5
languages x 2 models, up to 4 attempts, one fresh agent per run = 1,000 runs.

## Inputs

* The first message of a run, counted with tiktoken `cl100k_base` from the real templates and the average task text (56 tokens):
  Siqod 1,775 tokens (the core of the spec is 1,286 of them), Python 351, Rust 364, Go 354, TypeScript 403.
* The answer: the 12-task sample of hand-written references (`reference/`, in this directory and `../reference`) has 61 tokens in
  Siqod, 55 in Python (on the tasks that have a Python reference), 120 Rust, 140 Go, 92 TypeScript; a model's answer is taken as 1.15 times
  that (the pilot: 65.0 against 54.9 for the references, 58.8 after T.7). The pilot's Siqod answers were 8% shorter than Python's (347
  against 377 on 9 tasks); only the sample here says otherwise (small, hand-written): the real numbers are what the run measures.
* A check message: Siqod 90 tokens (`check --brief`), Python 60, Rust 220, Go 90, TypeScript 90 (guesses from the failing answers in `reference/failing`).
* Expected check calls per run: Siqod 1.3 (the pilot passed 25 of 25 first try, but the 100 include harder tasks and the language is new),
  Python 1.05, Rust 1.4, Go 1.2, TypeScript 1.15. The worst case is 4 everywhere.
* The agent shell is the largest term: a coding agent carries a system prompt and tool definitions of about 12,000 tokens in every turn
  (`--overhead`; it is the same for every language and is cached after the first turn). A run is a file write plus a check call per
  attempt and a final reply: `2k + 1` turns.

## Per run (expected)

| language | first message | answer | checks | fresh input | cached input reads | output | total (agent record) | harness count (message + check messages + answers) |
|---|---|---|---|---|---|---|---|---|
| siqod | 1,775 | 71 | 1.3 | 13,775 | 36,325 | 578 | 50,678 | 1,919 |
| python | 351 | 64 | 1.05 | 12,351 | 26,221 | 460 | 39,032 | 446 |
| rust | 364 | 138 | 1.4 | 12,364 | 35,632 | 716 | 48,712 | 670 |
| go | 354 | 160 | 1.2 | 12,354 | 30,331 | 642 | 43,326 | 590 |
| ts | 403 | 106 | 1.15 | 12,403 | 29,008 | 552 | 41,963 | 563 |

Per task over the five languages: about 224,000 tokens as an agent reports them (63,000 fresh input, 158,000 cache reads, 3,000
output), 604,000 if every run used all 4 checks. The harness count (what the language itself costs a solver) is 4,187 tokens per task.
The cached reads are priced at a fraction of fresh input; the fresh and output tokens are what the bill is mostly made of, and
of those the agent shell's 12,000 is 95%, so the cost is nearly proportional to the number of runs, not to the language.

## The planned matrix

| stage | runs | expected tokens (agent record) | worst case |
|---|---|---|---|
| 0 smoke: 3 tasks x 5 languages x 1 model | 15 | 0.7 M | 1.8 M |
| 1 calibration: 20 tasks x 5 languages x 1 model | 100 | 4.5 M | 12.1 M |
| 2 the 100 tasks x 5 languages x the first model (stage 1's runs are reused) | 500 | 22.4 M | 60.4 M |
| 3 the second model, the same 500 runs | 500 | 22.4 M | 60.4 M |
| whole matrix, 100 x 5 x 2 models | 1,000 | 44.7 M | 120.9 M |

Of the 44.7 M expected, about 12.7 M are fresh input, 31.5 M cache reads and 0.6 M output. Time: a run is 15 to 60 s of agent time plus
3 to 8 s per check (the check seconds are in `PROTOCOL.md`); with 6 agents in parallel the whole matrix is about 3 to 5 hours.
Checks are CPU-light and parallel-safe (each call has its own temporary directory); the Go check goes through WSL and costs the most per call.

## Order

1. **Stage 0, smoke** (15 runs): proves the launch with real agents: that the agent stays in its directory, calls `python check.py`, writes
   one file, stops, and that `finish_run.py` and `score.py` produce a row for each. Read the 15 transcripts, look for violations and prompt
   misreadings. Fix the prompts or wrappers and redo stage 0; do not go on with a violation rate above zero.
2. **Stage 1, calibration** (20 tasks, every fifth, every language, the cheaper model): the real tokens per run (replace the guesses above),
   the first-try rates (if a language is at 100% on this stage, the task set cannot separate languages: add the 30 larger tasks earlier),
   the time per run, which spec sheets Siqod runs ask for (`doc_lookups`) and the first failing codes. Check that no check message
   is too long or too short for a repair, and the cost against this file before spending the rest.
3. **Stage 2**: the remaining 80 tasks for the first model, all five languages, then **stage 3**: the second model on all 100 tasks.
   Siqod first within each stage if a budget has to cut the matrix: its column is the headline, the others are the comparison.
4. After any change to the language, the spec, a check message or a prompt: rerun the Siqod column only (100 runs per model, about 5 M tokens) and
   keep the previous folder; the other languages are rerun only when a prompt, limit or runner of theirs changes.
