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

---

# Run 2 (version 2 of this file, written and committed BEFORE any run-2 unit)

Everything above stays as registered for run 1 (the 120 tasks of `manifest.json`, DeepSeek and Gemini). This section registers a second, separate experiment. A report on
run 2 names the commit that holds this section. Run 1 and run 2 are never pooled and never tested against each other: the compiler, the language description and the tasks
differ (see below); a comparison of the two runs is descriptive only, and no statement of the kind "Siqod improved" is made from it.

## Why a second run and what changed

Run 1 found Siqod first-try 90.0 percent against 96.7 (Python) and 97.5 (Rust) for DeepSeek. Afterwards, because of that run: the compiler and `spec/core.md` were changed (a capital name binds in `let`/`for`;
reserved words, bit operators, the `Res` results, `()` on methods and write-through of nested elements are stated in the core; a count in `regex.compile` is an error; a reserved word as a name is
explained; an operator on a value whose type is still open takes its type from the other side), and five run-1 tasks were found to be unfair (the text did not state what the hidden cases demanded,
four of them hit Siqod's first-try count). Run 2 asks the same question with the fixed language description and 120 NEW tasks that were written under the lessons of run 1 (every rule that a hidden
case uses is in the text; generators asserted inside the stated input grammar; visible examples show each non-obvious branch; the reference does not rely on behaviour of one language that the
text does not state). Same categories, difficulty mix (48 easy, 48 medium, 24 hard), 10 JSON, 8 file and 12 hash tasks; 10 to 19 cases per task (mean 13.4). The tasks were written offline by the
maintainer's assistant without running them in any model; every task has a Python, a Siqod and a Rust reference, and all 360 references pass all cases of their task through `run.py`'s own check
code (`check_refs.py`), with the compiler named below.

## Frozen inputs of run 2

| what | SHA-256 |
|---|---|
| task set (120 tasks; ids `r001` to `r120`; `common.taskset_hash`) | `3efb793fdf520390bd7aaa66f7be953e25748e4321238a2a1cb1aa4189a11e80` |
| `eval/manifest-run2.json` (the kit carries it as `eval/manifest.json`) | `4d4c2b633baab67dca65f2adb9b8caa9332bba898b9d2c14187afd54dea80143` |
| `spec/core.md` (LF line ends; 4,383 bytes) | `bd85e0b51f5d55f4540ca53562964ed7f14bd1855aaeffdbec7363f8329dde4a` |
| compiler snapshot copied into the kit (`bin/siq.exe`, built from the tree that holds the typing fix `fdf19e37`; bootstrap stage 1 = 2 = 3) | `af49905ff8dbbf794f79a753e0ebfad3e38bbe1c410bfc46212613deba935558` |

The harness (`run.py`, `common.py`, `sandbox.py`) is the one of run 1 and of this commit. The compiler, the description, the diagnostics and the tasks are not changed while run 2 is in progress (a harness bug
is fixed by a new version of this file and the affected units are rerun). The task ids and the salts come from their own seed, so no id names a task of run 1.

## Run 2 design

One model, DeepSeek (in the maintainer's own agent tool); Gemini is not run in run 2. 120 tasks x 3 languages (Siqod, Python, Rust) = 360 units, the same paired design as run 1 (three rounds, a Latin square
stratified by difficulty, 18 batches of 20, every task in each language once). Schedule seed `2026121201` (mixed with the model name `deepseek`); bootstrap seed 20261211. Attempt policy, feedback format, comparison rule,
tokens and logs as in `PROTOCOL.md`.

## Endpoints, tests, hypotheses of run 2

Primary: first-try pass (attempt 1 passes every case), Siqod against Python and Siqod against Rust, paired by task; the same tests as run 1 (exact two-sided McNemar, task bootstrap 10,000 resamples,
Holm over the 2 comparisons; "real" only when Holm p < 0.05 and the interval excludes 0). Secondary endpoints, sensitivity analyses (JSON tasks apart, first-exposure only, by difficulty, category and exposure) and the
list of what is NOT claimed: as for run 1. Hypotheses, stated before the data: (H1) Siqod's first-try pass rate is still lower than Python's and Rust's, but by less than the 6.7 and 7.5 points of run 1 (the
description now states what run 1 had to guess); (H2) after 3 repairs the languages are not distinguishable (all 360 units of run 1 were solved); (H3) the Siqod first answer has more source tokens than the
Python one, as in run 1 (ratio about 1.4); (H4) harness-visible tokens to green of Siqod are about 2.5 to 3 times Python's because the prompt carries the description (about 1,435 tokens). These are expectations,
not claims; the tests are two-sided and the numbers are reported whichever way they go. Power: N = 120 gives the minimum detectable effects of run 1 (9.2, 13.3, 15.8 points).

## Exclusions and special cases of run 2 (decided now, from logs and notes, never from the outcome)

* The exclusion rules (a) to (c) of run 1 apply unchanged, and the exclusion of a task removes it in all three languages for the model.
* A check that failed only because of how the operator's agent tool wrote the source file (for example a backslash escape lost in a shell here-document: a syntax error that the algorithm did not cause), as
  documented in the agent's notes or visible in the source, is NOT excluded: it counts as it happened (intention to treat). The primary numbers include it; the report lists such units from the agent's notes and repeats the
  primary test with those units' tasks removed (all three languages) as a sensitivity table. The operator is told in the kit's README to write source files with the
  agent's file-writing tool and not through a shell string.
* A task found ambiguous after the run (two defensible readings, shown by a failure that is the same in several languages or a note of the agent) is listed with the reason; the primary analysis is repeated without it as a
  sensitivity run, and it is not silently dropped.
* If the subscription limit stops the run early, the stopping rule of run 1 applies (analysis on the tasks finished in all three languages; fewer than 60 means descriptive only).

## Addendum to run 2: a second model (written and committed BEFORE any unit is run by the second model)

* Run 1 with Gemini did not finish (about 186 of 360 units). Those data are declared abandoned: they are not scored, not analysed and not reported as a result. Run 1 of DeepSeek stays as registered above.
* A second model, named `gemini` in the plan (the agent tool is Antigravity), solves the SAME 120 tasks of run 2 with the SAME kit contents as the DeepSeek kit: the same task-set hash, the same manifest, the same
  `spec/core.md` and the same compiler snapshot as in the table "Frozen inputs of run 2" (the kit's own build output prints them and they are compared with the table before the kit is handed out). The harness, the
  attempt policy, the feedback format and the per-unit prompt are unchanged. The statement above "Gemini is not run in run 2" is superseded by this addendum for the second model only.
* The design is the one of "Run 2 design": 120 tasks x 3 languages = 360 units, three rounds, a Latin square stratified by difficulty, 18 batches of 20. The schedule is the model's own: seed `2026121301`
  (mixed with the model name `gemini`); the bootstrap seed stays 20261211. The two models therefore see different orders; the task set is the same.
* Each model is analysed separately with the endpoints, tests and Holm correction of "Endpoints, tests, hypotheses of run 2" (Holm over the 2 comparisons within a model; no correction across the two models, because
  no claim is made across them). The two models are NOT pooled and are not tested against each other. Any comparison between the models is descriptive only (side-by-side tables), and no statement of
  the kind "model A is better with Siqod than model B" is made from it. H1 to H4 are expectations for each model separately and are reported whichever way they go.
* The exclusions and special cases of run 2 apply to each model on its own logs and notes: a task excluded for one model is excluded for that model only. The stopping rule of run 1 applies to each model separately;
  if the second model stops early, it is reported as incomplete and the DeepSeek analysis is not changed by it.
* The compiler, the description, the diagnostics and the tasks stay frozen for both models while either is in progress.
