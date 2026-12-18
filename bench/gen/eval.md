# Evaluating real models (task T.6)

Question: does a model that knows only `spec/siqod.llms.md` write a correct
Siqod program on the first try, how many repairs does it need, and how many
tokens does that cost? The harness is `run.py`; this file is the protocol for
the runs, to be executed with real models. The reference solutions in
`reference/siqod` already pass (`python run.py siqod reference/siqod`: 100 of
100); they must not be shown to the model.

## One fresh agent per task

For each task `tasks/<id>/` start a new agent (no memory, no tools except the
repair loop below, no web, no repository access) whose whole context is:

1. `spec/siqod.llms.md`, verbatim;
2. `prompt.md` with `{language}` = `Siqod`, `{reference}` = the spec and
   `{task}` = the text of `tasks/<id>/task.md`.

Nothing else: not the cases, not the references, not other tasks, not earlier
answers of other agents. Use the same model, settings and temperature for every
task. Repeat the whole run for each model to be compared (and for Python as a
baseline with the same prompt without a spec: `{language}` = `Python`).

## Attempts

- **First try.** The agent answers with one program. Save the answer unedited as
  `solutions/<model>/siqod/<id>.sq` (strip only the code fence).
- **Repairs, at most 3.** Run `siq run solutions/<model>/siqod/<id>.sq -- <args of the first case>`.
  If the compiler refuses the program, give the agent its diagnostics:
  `siq check --json <file>` (the full machine-readable report) and nothing
  else, and ask for the complete corrected program. If the program runs but
  prints a wrong answer for any case of `tasks/<id>/cases.txt`, give it the
  arguments, the expected line and the line it printed (a run error: the
  `siq run` stderr). Save the answer as `<id>.r1.sq`, then `<id>.r2.sq`,
  `<id>.r3.sq`. Stop at the first program that passes every case, or after
  `r3`.
- The agent never sees more than one failing case at a time, never the other
  cases, and is never told what the correct output looks like beyond the case
  it failed.

## Scoring

```
PYTHONIOENCODING=utf-8 python run.py siqod solutions/<model>/siqod --json results/<model>.json
python run.py siqod solutions/<model>/siqod --first-only      # first tries alone
```

| Score | Meaning |
|---|---|
| compile-by-run (first try) | the first answer was accepted by the compiler and started: decided by running it with `siq run`, not by `siq check` |
| pass (first try) | the first answer printed the expected line on every case |
| pass with repairs | the final answer (`r1` to `r3`) passed every case; `solved_by_repair` counts the tasks rescued by repairs, `repairs_used` the repairs spent |
| tokens | `tokens_per_task` of the final solutions and `total_tokens_per_task` over all attempts of a task, counted with tiktoken `cl100k_base` when importable (the same count as `tokens.py`), else the crude model; also record the model's own reported input and output tokens per task from the API |
| failed codes | `failed_codes` in the summary: how often each compiler code (`E0400`, ...) made an attempt fail to compile, and `wrong-output` for programs that ran but printed a wrong line |

Report, per model: first-try pass rate, pass rate with repairs, mean repairs per
task, mean total tokens per task (answers, repairs and the diagnostics sent
back), and the five most frequent failed codes. Save the JSON of each run in
`results/`.

## Reading the result

- A code that fails often is a language or spec problem, not only a model
  problem: look up `siq explain <code>`, find which spec sentence the models
  ignored or misread, and decide between changing the spec (shorter or
  clearer), the diagnostic (a better fix text) and the language (accept what
  models naturally write, as done for `x ** 2`, `[0] * n`, `m[k] += 1`).
- `wrong-output` on tasks every model fails points at a bad task or a library
  gap (`cases.txt` is generated from the references, never by hand).
- The Python run gives the ceiling for tokens and first-try correctness of the
  same tasks; Siqod is judged against it, and against its own earlier runs after
  each spec or language change (keep every `results/<model>.json` with the
  date and the commit).

Do not run the models from inside the compiler's test suite: the runs need
network access and cost money, and `cargo test` must stay deterministic.
