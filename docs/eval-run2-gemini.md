# Evaluation run 2, Gemini (the second model): results and failure analysis

Status: the Gemini half of run 2 is finished and scored here. It is a SECOND model, analysed separately from DeepSeek (`docs/eval-run2.md`): the two models are never pooled and never tested against
each other (`eval/PREREGISTRATION.md`, addendum to run 2). The side-by-side with DeepSeek below is DESCRIPTIVE ONLY. This document holds no task text, no task or unit ids and no hidden data; the per-unit
detail is private (kept outside the repository).

## What was scored

* Registration followed: the "Run 2" section of `eval/PREREGISTRATION.md`, commit `20747b2b`, and the addendum for the second model, commit `f452a92b` (the same commits as the DeepSeek half). The agent tool was Antigravity; the plan name is `gemini`.
* Scorer: `eval/score.py` (bootstrap seed 20261211), run with `python -I` over the run's `eval-runs` folder, `--per-task`, no exclusion file.
* Frozen inputs, recomputed from the run folder and equal to the registration: task set `3efb793f...` (120 tasks, recomputed from the 120 task folders with the harness's own `taskset_hash`; the schedule
  records the same value), manifest `4d4c2b63...`, `spec/core.md` `bd85e0b5...`, compiler snapshot `af49905f...` (the schedule records the same value for both), schedule seed `2026121301`, token counter
  tiktoken cl100k_base, Python 3.12.10, rustc 1.100.1. The kit is the one of the DeepSeek half.
* Units: 360 finished (120 tasks x 3 languages), 0 abandoned, 0 edited after the last check, 365 checks in all (5 repairs, all Siqod). All 360 were solved within the repair limit.
* Exclusions (rules a to c): none applied. The logs record two reference lookups (`siq api std.fs`, `siq api std.json`) and nothing else outside the unit rules; the final source of each of the 360
  units is byte-equal to its last attempt; no harness failure is recorded. The agent's transcript is not in the run directory, so rule (a) is checked from logs and notes only (as for DeepSeek).
* Tool-writing artifacts (special case of run 2): none. No source of any language holds a CR, and no failure is an escape or encoding error. The sensitivity table "without those units" equals the primary table.
* Ambiguous tasks (special case of run 2): none. Python and Rust passed first try on all 120 tasks, so no task failed in a second language; the ambiguity sensitivity run is empty.
* A difference of this run from the DeepSeek half that matters for reading it: the Gemini kit has the same `spec/core.md`, which does NOT yet hold the lines added after run 2 for DeepSeek's failures (`else if`
  in the first example, `logic is and or not`, `(not a local copy)`, `find(->Opt)`; commit `2b027297`). Two of the five failures below are the `and or not` gap that this edit then closed.
* Minimum detectable effect at N = 120 pairs (80 percent power, alpha 0.025): 9.2 points at 10 percent discordant tasks, 13.3 at 20, 15.8 at 30. Observed discordance 4 percent (5 of 120 tasks), so the
  observed difference of 4.2 points is below what the design can see.

## Primary endpoint: first-try pass

| language | first-try | rate [Wilson 95%] | solved within 3 repairs |
|---|---|---|---|
| Siqod | 115 / 120 | 95.8 [90.6, 98.2] | 120 / 120 (100.0 [96.9, 100.0]) |
| Python | 120 / 120 | 100.0 [96.9, 100.0] | 120 / 120 |
| Rust | 120 / 120 | 100.0 [96.9, 100.0] | 120 / 120 |

Paired by task (exact two-sided McNemar, task bootstrap 10,000 resamples, Holm over the 2 comparisons of this model):

| comparison | pass Siqod / other | Siqod only / other only | diff (points) | bootstrap 95% | p exact | p Holm | verdict by the rule |
|---|---|---|---|---|---|---|---|
| Siqod vs Python | 115 / 120 | 0 / 5 | -4.2 | [-8.3, -0.8] | 0.0625 | 0.1250 | not distinguishable at this N |
| Siqod vs Rust | 115 / 120 | 0 / 5 | -4.2 | [-8.3, -0.8] | 0.0625 | 0.1250 | not distinguishable at this N |

The bootstrap interval excludes 0 but the Holm p is 0.125, and the rule needs both, so no statement that Siqod is worse (or about as good) follows for this model. With 5 discordant pairs all one way the
smallest possible exact p is 0.0625 (two-sided, one-sided 0.031), so this design cannot call a difference of 5 tasks real after Holm; the point estimate and the five failures below are what there is to read.

Pre-registered sensitivity, without the 10 JSON tasks (110 tasks): Siqod vs Python 0/5, -4.5 [-9.1, -0.9], Holm p 0.1250; Siqod vs Rust the same. Same result (not distinguishable).

Secondary 1, pass within 3 repairs: 120 / 120 in all three languages, 0 / 0 discordant pairs, difference 0.0 [0.0, 0.0], p 1.0. A ceiling: the languages are not distinguishable here, not equal.

## Hypotheses H1 to H4, strictly by the registered wording

| H | registered expectation | observed | verdict |
|---|---|---|---|
| H1 | Siqod first-try is still lower than Python's and Rust's, but by less than the 6.7 and 7.5 points of run 1 | point estimates lower by 4.2 and 4.2 points; Holm p 0.125, so not distinguishable; the 6.7 and 7.5 points were measured on DeepSeek (see below) | the "lower" clause is not established by the rule (direction of the point estimates only); the magnitude clause has no Gemini run 1 to be compared with, see below; H1 is not supported as a test result |
| H2 | after 3 repairs the languages are not distinguishable | 120/120 each, no discordant pair | holds (not distinguishable; no claim of equality) |
| H3 | the Siqod first answer has more source tokens than the Python one, as in run 1 (ratio about 1.4) | ratio 1.08 [1.04, 1.12] (more than Python: the interval excludes 1); the interval excludes 1.4 | direction holds; "about 1.4" is not met (1.08) |
| H4 | harness tokens to green of Siqod are about 2.5 to 3 times Python's | 2.35 [2.29, 2.42] | direction holds, size below the band (the interval stays under 2.5) |

On the clause of H1 "by less than run 1": the 6.7 and 7.5 points are the DeepSeek run 1 gaps (Siqod 90.0 against Python 96.7 and Rust 97.5). Gemini's run 1 did not finish (about 186 of 360 units) and its data were
declared abandoned in the addendum: they are not scored. So for Gemini there is NO run 1 to be smaller than, and the clause cannot be tested for this model. It can only be read as "smaller than DeepSeek's
run 1 gap", which is a comparison across models and runs: the point estimate (4.2) is below 6.7 and 7.5, the bootstrap interval ([-8.3, -0.8]) contains both, and no test is made. Nothing here says the sheet
or the compiler "helped" Gemini.

## Secondary endpoints (descriptive)

Exposure order (first-try %, n per cell 40): Siqod 95.0 (1st exposure), 95.0 (2nd), 97.5 (3rd); Python and Rust 100.0 in each. Siqod rises by one unit at the third exposure (38, 38 and 39 of 40), which is no pattern at this size; the paired difference may still be inflated by the exposure order, as the registration says. The first-exposure-only unpaired comparison is shown next to the primary one and neither is chosen: Siqod 38/40 vs Python 40/40 and vs Rust 40/40, Fisher exact p 0.4937 for each (not Holm-corrected, descriptive).

By difficulty (first-try, k/n):

| difficulty | Siqod | Python | Rust |
|---|---|---|---|
| easy | 97.9 (47/48) | 100.0 (48/48) | 100.0 (48/48) |
| medium | 95.8 (46/48) | 100.0 (48/48) | 100.0 (48/48) |
| hard | 91.7 (22/24) | 100.0 (24/24) | 100.0 (24/24) |

By category (Siqod first-try, k/n; Python and Rust are 100 percent in every category; descriptive, no claim from a subgroup): algo 11/12, ds 15/16, file 8/8, hash 11/12, json 10/10, num 10/11, parse 18/19, sim 11/11,
sm 9/9, text 12/12. The five failures are in five different categories (algo, ds, hash, num, parse): one easy, two medium and two hard tasks.

Repairs to green (solved units): Siqod 0.04 per unit, Python 0.00, Rust 0.00; unsolved 0 in each.

## Tokens

Harness-visible tokens (prompt + every source version + every report + reference lookups; not billed tokens), per unit, means over 120 units:

| | prompt | source, first answer | source, all versions | feedback | lookups | tokens to green (mean / median) |
|---|---|---|---|---|---|---|
| Siqod | 2,472 | 316 | 335 | 50 | 47 | 2,904 / 2,742 |
| Python | 928 | 283 | 283 | 39 | 0 | 1,250 / 1,164 |
| Rust | 940 | 499 | 499 | 39 | 0 | 1,478 / 1,366 |

Paired log ratios (geometric mean, bootstrap 95%): tokens to green, Siqod/Python 2.35 [2.29, 2.42], Siqod/Rust 2.02 [1.95, 2.09] (all 120 tasks solved by all languages, so no survivor bias); source of the first
answer, Siqod/Python 1.08 [1.04, 1.12], Siqod/Rust 0.62 [0.58, 0.66]; source of the final answer 1.08 [1.04, 1.12] and 0.62 [0.57, 0.66].

What drives the Siqod cost (the 1,653-token gap to Python, mean per unit): the prompt, which carries the language description, 1,544 (93 percent); the longer source over all versions, 51 (3 percent); the reference
lookups, 47 (3 percent, item 9.475: two calls in 120 units, `siq api std.fs` at 4,849 tokens and `siq api std.json` at 762, 86 percent of the lookup tokens); longer feedback, 11 (1 percent). The 5 repaired Siqod units cost
about 660 tokens each over a first-try pass (the second version of the source plus the failing report; 330 to 1,040 per unit), about 27 per unit over all 120 (0.9 percent of 2,904). If all five had passed first try Siqod would still cost about 2.3 times Python's: as for DeepSeek, the
description in the prompt is the cost, not the repairs. The prompt of this run carries the sheet of the kit (1,696 tokens); the later, shorter sheet (1,656 tokens, `docs/eval-run2.md`) was not part of it.

## Failure analysis: the 5 Siqod first-try failures

Method: every first source and first report was read; each first source was re-run through the current compiler (the `siq` of the main checkout, after commit `2b027297`, which changed diagnostics and the sheet
after the kit snapshot) and compared with the kit's report. All five were compile errors at attempt 1 and were solved at attempt 2 with a one-line change. The controls (the Python and Rust units of the same tasks) are
empty: Python and Rust passed first try on all 120 tasks, so there is no control failure to classify and no task defect (the rule that every hidden rule is in the text was not tested by any failure).

Classes: SLIP = model slip, LANG = language or diagnostic defect, SPEC = a fact missing from the sheet.

| class | units | what happened | cause class | what the current compiler and sheet do |
|---|---|---|---|---|
| LOGIC | 2 | `||` for `or` in one unit, `!x` for `not x` in another (both friction notes of the run say the sheet does not state the logic words) | SPEC (the kit sheet never names `and or not`); the diagnostics were right (E0106, safe fix) and the repair took one check | the sheet now has `logic is and or not` (9.451 b); the diagnostics are unchanged. `siq fix` repairs the `!` unit in one pass with the same meaning. For the `||` unit it applies NOTHING ("0 fixes applied"): the operator is written tight (`"x"||cb`), the offered fix is the bare word `or` and `siq fix` refuses it (the same for a tight `&&`); the model had to add the spaces itself |
| SEMI | 1 | two statements on one line in a block, `{a = x; b = y}`, twice; the sheet says "No semicolons; braces make blocks" | SLIP against a stated rule, made worse by the fix | unchanged: E0103 offers a safe fix that deletes the `;`, which leaves `{a = x b = y}` and a second error E0102 "expected end of line" (4 records for 2 lines); `siq fix --all` applies 2 fixes and leaves 2 errors (E0102). The repair needs a line break, not a deletion |
| MUT | 1 | `mut p:Int` on parameters written as a Rust-style local mutable copy; the calls pass an expression (`parts[1].int()`) and a variable | SPEC (+ LANG), the same class as DeepSeek's | the sheet now says `(not a local copy)` and E0405 now carries the note that `mut` is not a local copy. NOT repaired by the current compiler: `siq fix --all` applies the 2 fixes at calls with plain variables and leaves the 2 E0405 at the calls whose arguments are not variables (`parts[1].int()`); inserting `mut ` there by hand gives E0451 "a `mut` argument must be a variable ..." (printed twice per argument), so the offered safe fix is wrong for such an argument and the note ("the function may change the caller's variable") blames the wrong thing |
| LIB-OPT | 1 | `let last=res.pop()` then `last.0`: `pop` gives an `Opt`, the model took it for the element | SPEC and LANG | unchanged: E0406 "`Opt[(Int, Int)]` has no field `0`", no fix and no note; the sheet lists `pop` without saying it gives an `Opt` (`find(->Opt)` was added for DeepSeek's unit, not `pop`) |

Tally: 0 task defects; 4 units with a language, diagnostic or sheet cause behind them (80 percent) and 1 slip against a stated rule that the diagnostic made worse. Python and Rust, same tasks: 0 failures in 240 units.

What would have changed with the current compiler and sheet, by unit: two (LOGIC) were already repaired in one check and now the sheet states the rule up front; one (SEMI) and one (LIB-OPT) read the same today; one (MUT) now gets a
note but its safe fix is still wrong for its argument; of the two LOGIC units one is repaired by `siq fix` and the tight `||` one is not. Not measured: no model call was made, so none of this is a claim that any of them would now pass first try.

### Shared with the DeepSeek failure classes, and specific to one model

Descriptive; each model's classes are its own observations on the same 120 tasks and the same kit.

| class | DeepSeek (17 failures) | Gemini (5 failures) | reading |
|---|---|---|---|
| BRACE (a brace count wrong in a long unindented `else{ if ... }` chain) | 6 | 0 | DeepSeek-specific as far as these two runs go: Gemini wrote `else if` in 60 of its 120 first Siqod sources (195 uses) although the kit sheet never shows it, had nested `else{ if` blocks in 13 sources and never 4 or more in one file (DeepSeek: 6 failing sources of 22 with 4 or more, and none of its 120 final sources uses `else if`) |
| SLIP (logic errors) | 6 | 0 (1 slip against a stated rule, SEMI) | DeepSeek-specific in this run |
| MUT (`mut` on a parameter) | 2 | 1 | shared (language level): the same misreading as Rust's `mut x` |
| LIB (a library fact: Rust-prior names, an `Opt` result taken as a value) | 3 | 1 (`pop`) | shared in kind (an `Opt` result taken as the value: DeepSeek's `find`, Gemini's `pop`); the method differs |
| boolean operator spelling (`&&`, `||`, `!`) | 1 unit (part of a LIB unit) | 2 | shared (C and Rust prior); the diagnostics were already adequate for it |
| statement separator `;` | 0 (no E0103 in its 11 compile-error first sources) | 1 | Gemini-specific here (n = 1) |

Shared at the language level, therefore the first targets: the `mut` parameter meaning, `Opt` results used as values, and the boolean operator words. The `else{ if` brace chain, which was 35 percent of DeepSeek's failures,
did not occur with Gemini and cannot be called a language-wide class; it is a property of how that model lays out a chain, and the sheet line for `else if` (done, 9.448) is not what this model needed.

### Descriptive side-by-side with DeepSeek (not a test, not pooled)

| | DeepSeek | Gemini |
|---|---|---|
| Siqod first-try | 103/120 (85.8) | 115/120 (95.8) |
| Python first-try | 119/120 | 120/120 |
| Rust first-try | 117/120 | 120/120 |
| Siqod minus Python (points) | -13.3 | -4.2 |
| solved within 3 repairs, all languages | 120/120 | 120/120 |
| source tokens of the first answer, Siqod/Python | 1.21 | 1.08 |
| tokens to green, Siqod/Python | 2.43 | 2.35 |
| tokens to green, Siqod/Rust | 2.04 | 2.02 |
| repairs per solved Siqod unit | 0.18 | 0.04 |
| reference lookups in 120 Siqod units | 4 calls | 2 calls |
| friction entries | 8 distinct requests | 2 (both `and or not`) |

The two models see different schedules and different exposure orders, the tasks and the kit are the same. These are two samples; no statement that one model "does better with Siqod" follows (it would need its
own registered test), and no number above is pooled.

### What Gemini asked for (its friction notes)

Two entries, both that the sheet does not state the logical operators (`and or not` against `&& || !`). Already covered by item 9.451 (b), done in the sheet after run 2. No other request, so the other gaps below
come from the failures, not from notes.

## Proposed fixes, items opened by this analysis

Only for classes 9.448 to 9.452 do not cover (those items stay as they are; the `and or not`, the `mut` sentence and the E0405 note are done there):

* 9.512 Machine fixes that leave the file broken or are not applied (SEMI and the tight `||`): the E0103 fix inside a one-line block replaces the `;` with a line break when another statement follows on the same line, not a deletion; the E0106 fix of `&&` and `||` written without spaces carries the spaces (` or `) so that `siq fix` applies it. Expected: 1 to 2 first tries in 120 (0.8 to 1.7 points), about 660 tokens per unit.
* 9.513 An `Opt` or `Res` used as a value, beyond E0401 (LIB-OPT): E0406 (and the same for a method that does not exist on an `Opt`) names the unwrap forms; the sheet says which `List` methods give an `Opt` (`pop` at least) in a few
  tokens. Expected: 1 first try in 120, about 660 tokens per unit.
* 9.514 The E0405 safe fix on an argument that is not a variable (MUT residual): no machine fix (or `safe:false`) when the argument is a temporary, a note that says to drop `mut` from the parameter in that case, and one
  E0451 record per argument. Expected: at most 1 first try in 120.

Not proposed: anything for BRACE with Gemini (none occurred), a change of the checks themselves, any change inside run 2 (no change is made while a run is in progress; the sheet and compiler stay frozen for both models).

## What is not claimed

Everything of the registration's list applies. In particular: no claim about other models; no pooling of the two models and no test between them; no claim of equality from "not distinguishable"; the failure classes are one
model's observations on 120 tasks (5 failures: the shares of a class are small counts) and the proposed fixes are untested; the effects above are estimates, not measurements; the category, difficulty, exposure and
side-by-side tables are descriptive; the statement that Gemini writes `else if` is a count over 120 first sources.
