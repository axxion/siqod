# Pre-registration of the solver evaluation

Written and committed BEFORE any run of any solver (the dry run with the scripted oracle and noise solvers is not a run; its numbers say nothing
about any language). The commit that holds this file is the registration: a later change to the endpoints, tests or rules below is a new
version of this file with a new commit, and a report must name the commit it follows. Design and mechanics: `PROTOCOL.md`.

## Frozen inputs (hashes)

| what | SHA-256 |
|---|---|
| task set (120 tasks: prompts, visible examples, hidden vectors; `common.taskset_hash`) | `94c5e372c995bffe2465f4eda5d613edaa1682a3051769838164c18c875386c6` |
| `eval/manifest.json` (ids, difficulty, category tags, case counts, per-task hashes) | `fa5da6a065be5fae625881ab053c6ee9f7cf093e3fedd2f915851c22989b5f5c` |
| `spec/core.md` (the Siqod language description given to the solver; LF line ends) | `333083e94cffdd22d43b5f28ffb6ddf2b899f4eb829c8c3fb4fae798c14aab5f` |
| the compiler snapshot copied into each kit | recorded by `run.py plan` in `schedule.json` (`frozen.siq_sha256`) and in the report; it must be the same file for both models and must not change during the runs |

`run.py` refuses to prepare or check anything when the task folders do not hash to the manifest's value. The task prompts and hidden vectors are
private (public repository, models may train on public data); the maintainer holds them and can show them after the analysis. The language
description, the compiler snapshot and the harness are fixed from the first run to the last: **no change to the language, the spec, the diagnostics
or the tasks is made while the runs are in progress** (a bug of the harness is fixed by a new version of this file and the affected units are rerun).
The spec and the compiler were not adjusted to these tasks, and the tasks were written without running them in any model.

## Question and units

Do models write correct programs in Siqod as often as in Python and in Rust, from a text description and the compiler's feedback? Two solver agents
(Gemini in Antigravity, DeepSeek), each analysed separately as its own experiment. Unit of analysis: a task (120), each solved by each model in each of
Siqod, Python and Rust (Go is not installed, so it is out). The schedule seed is 2026121101 (mixed with the model name); the bootstrap seed 20261211.

## Endpoints

**Primary (one per model and comparison): first-try pass.** Attempt 1 of a unit passes every case (visible and hidden). Compared for Siqod against Python and
Siqod against Rust, paired by task.

**Secondary** (each reported with its interval; no claim from them alone):
1. Pass within 3 repairs (one of the 4 checks passes), paired the same way, its own Holm family.
2. Repairs to green (number of checks minus one for solved units), mean per language; unsolved units listed.
3. Source tokens: of the first answer, the paired log ratio of Siqod over the other language on all paired tasks; of the final answer, the same on the tasks both languages solved.
4. Harness-visible tokens to green (prompt + every source version + every report + reference lookups), paired log ratio on the tasks both languages solved; reported with
   the survivor caveat and next to the unsolved count.
5. Breakdown of the primary endpoint by difficulty and by category, by exposure index (1st, 2nd, 3rd), and the first-exposure-only unpaired comparison.
6. The JSON tasks (10) reported apart, and the primary test repeated without them.

## Tests

* Pass rates: Wilson 95% intervals.
* Primary and secondary 1: exact two-sided McNemar test on the discordant pairs, per model and per comparison; Holm correction over the 2 comparisons of that
  model; and the 95% percentile interval of a task-level bootstrap (10,000 resamples, seed 20261211) of the difference in pass rates (Siqod minus the other).
* A difference is called **real for that model** only when the Holm-adjusted p is below 0.05 AND the bootstrap interval excludes 0. Otherwise it is "not distinguishable
  at this N".
* Hypotheses and direction (stated before the data; the tests are two-sided): (H1) first-try pass of Siqod is lower than Python's and Rust's, because the solver has seen Siqod only
  through a 1,480-token description; (H2) after 3 repairs the gap is smaller than at the first try; (H3) the source of a Siqod answer has fewer tokens than the Python
  one for the same task (the earlier census, `bench/gen/results/token-census.txt`, found 622 against 908 tokens on small tasks); (H4) the harness-visible tokens to green of Siqod
  are higher than Python's because the prompt carries the language description. These are expectations, not claims; the analysis reports the numbers whichever way they go.
* The two models are never pooled in a test. The scorer prints a pooled bootstrap interval as a descriptive line only. A statement about "both models" requires the
  per-model criterion above to hold in each.
* Power: N = 120 paired tasks gives 80 percent power for a difference of 9.2, 13.3 or 15.8 points when 10, 20 or 30 percent of the tasks differ between the languages
  (alpha 0.025). A smaller difference can be real and unseen; the report says the minimum detectable effect next to every comparison.

## Exclusion rules (decided from the logs and notes, never from the outcome)

A unit is excluded, and with it its task for that model in all three languages (to keep the pairs), when: (a) the agent's notes or logs show that it opened a hidden vector, another unit's solution, the
authoring folder, or used the network; (b) the answer file was produced by something other than the agent working on that unit (copied from another language's solution, the harness's own `final/`
folder, or a reference); (c) the harness failed for a reason that is not the solution (crash, toolchain missing, wrong task text), after the maintainer verifies it by rerunning the unit in a scratch folder.
An excluded task is listed with its reason. If more than 12 tasks (10 percent) are excluded for one model, that model's tests are reported as descriptive only. `unchecked_edit` units (the file changed
after the last check) are graded as their last check and listed. A unit abandoned with `finish --abandon` counts as a failure of all its endpoints (intention to treat).

## Stopping rule

Fixed size: every model does all 18 batches (360 units). No analysis of outcomes before the end of a model's runs (only counts of finished units from `status`). The run
stops early only for a harness bug or because the subscription's limit is reached; then the analysis uses the tasks that finished in all three languages, and if there are fewer than 60 such
tasks the report is descriptive only. Early stopping never selects which tasks are analysed except by the schedule order.

## What will NOT be claimed

* If the interval of a difference contains 0, or the Holm p is 0.05 or more: no statement that one language is better, worse, or "about as good"; the report says "not distinguishable at N = 120 paired
  tasks (minimum detectable effect X points)". Overlapping Wilson intervals of two rates are not evidence of equality.
* No ranking of languages from point estimates. No claim of equivalence (this design has no equivalence margin).
* No claim about other models, other task styles (large programs, libraries, UI), other prompts, or a longer language description.
* No claim from the token numbers about money: they are harness-visible tokens, not billed ones, and the doc is in the prompt in Siqod only.
* No claim from a single comparison that survives only before Holm correction, or from a post-hoc subgroup (difficulty, category, exposure): those are descriptive.
* Exposure effects: if the first-try rate rises with the exposure index in a language, the paired difference may be inflated for the language seen later; the report shows the
  first-exposure-only comparison next to the primary one and does not choose between them after seeing the data.
* The Python references fix the expected outputs; a task found ambiguous after the runs (two defensible readings) is reported and listed, and the primary analysis is repeated without it
  as a sensitivity run; it is not silently dropped.

## Reporting

The report states: this file's commit, the three hashes above, the compiler snapshot hash, the number of units finished and excluded, the token counter used, the minimum detectable effect,
and, for each model, the primary table before any secondary one. Raw per-run records (`results.jsonl`, `attempts.jsonl`, `schedule.json`) are kept (the CSV of `score.py --csv` goes to
`bench/gen/eval61/results/` beside the summary, item 9.221).
