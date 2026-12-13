# Evaluation run 2, DeepSeek: results and failure analysis

Status: the DeepSeek half of run 2 is finished and scored here. The Gemini half (the second model of the addendum) is finished and is not part of this
document; it is analysed separately in docs/eval-run2-gemini.md, never pooled with DeepSeek (`eval/PREREGISTRATION.md`). Run 1 against run 2 is DESCRIPTIVE ONLY: the compiler, the
language description and the 120 tasks all changed between them, so no test is made and no statement of the kind "Siqod improved" follows from the two sets of numbers.

This document holds no task text, no task or unit ids and no hidden data. The per-unit detail is private (kept outside the repository).

## What was scored

* Registration followed: the "Run 2" section of `eval/PREREGISTRATION.md`, commit `20747b2b` (the addendum for the second model is `f452a92b`; it does not change the DeepSeek design).
* Scorer: `eval/score.py` (seeds as registered: bootstrap 20261211, schedule 2026121201), run with `python -I`, no exclusion file.
* Frozen inputs, recomputed and equal to the registration: task set `3efb793f...` (120 tasks), manifest `4d4c2b63...`, `spec/core.md` `bd85e0b5...` (4,383 bytes), compiler snapshot
  `af49905f...` (siq 0.0.1; the kit's schedule records the same hash), token counter tiktoken cl100k_base. Python 3.12.10, rustc 1.100.1.
* Units: 360 finished (120 tasks x 3 languages), 0 abandoned, 0 edited after the last check. All 360 were solved within the repair limit.
* Exclusions (rules a to c): none applied. The logs show only four reference lookups (`siq api`), the final source of each of the 360 units is byte-equal to its last attempt,
  and no harness failure is recorded. The agent's transcript is not in the run directory, so rule (a) is checked from logs and notes only.
* Tool-writing artifacts (special case of run 2): none. The operator's tool wrote CRLF line ends into 386 of 387 source files in all three languages (the compiler accepts them), and no compile
  error of any unit is an escape or encoding error. The sensitivity table "without those units" therefore equals the primary table.
* Ambiguous tasks (special case of run 2): none found. No task failed the same way in two languages; the one task that failed first try in both Siqod and Rust failed for unrelated reasons
  (a brace slip, a formatting slip that the text states). The ambiguity sensitivity run is empty.
* Minimum detectable effect at N = 120 pairs (80 percent power, alpha 0.025): 9.2 points at 10 percent discordant tasks, 13.3 at 20, 15.8 at 30. Observed discordance 15 percent.

## Primary endpoint: first-try pass

| language | first-try | rate [Wilson 95%] | solved within 3 repairs |
|---|---|---|---|
| Siqod | 103 / 120 | 85.8 [78.5, 91.0] | 120 / 120 (100.0 [96.9, 100.0]) |
| Python | 119 / 120 | 99.2 [95.4, 99.9] | 120 / 120 |
| Rust | 117 / 120 | 97.5 [92.9, 99.1] | 120 / 120 |

Paired by task (exact two-sided McNemar, task bootstrap 10,000 resamples, Holm over the 2 comparisons):

| comparison | pass Siqod / other | Siqod only / other only | diff (points) | bootstrap 95% | p exact | p Holm | verdict by the rule |
|---|---|---|---|---|---|---|---|
| Siqod vs Python | 103 / 119 | 1 / 17 | -13.3 | [-20.0, -6.7] | 0.0001 | 0.0003 | real for this model |
| Siqod vs Rust | 103 / 117 | 2 / 16 | -11.7 | [-18.3, -5.0] | 0.0013 | 0.0013 | real for this model |

Pre-registered sensitivity, without the 10 JSON tasks (110 tasks): Siqod vs Python 1/15, -12.7 [-20.0, -6.4], Holm p 0.0010; Siqod vs Rust 1/14, -11.8 [-18.2, -5.5], Holm p 0.0010.
Same result (still real).

Secondary 1, pass within 3 repairs: 120 / 120 in all three languages, 0 / 0 discordant pairs, difference 0.0 [0.0, 0.0], p 1.0 for both comparisons. This is a ceiling: it says the
three languages are not distinguishable here, not that they are equal, and the registered minimum detectable effects do not apply to a rate at 100 percent.

## Hypotheses H1 to H4, strictly by the registered wording

| H | registered expectation | observed | verdict |
|---|---|---|---|
| H1 | Siqod first-try is lower than Python's and Rust's, but by less than the 6.7 and 7.5 points of run 1 | lower and real against both (-13.3 and -11.7 points, Holm p 0.0003 and 0.0013, intervals exclude 0); the gaps are LARGER than 6.7 and 7.5 | direction holds; the magnitude clause is not met, so H1 as registered does not hold |
| H2 | after 3 repairs the languages are not distinguishable | 120/120 each, no discordant pair | holds (not distinguishable; no claim of equality) |
| H3 | the Siqod first answer has more source tokens than the Python one, as in run 1 (ratio about 1.4) | ratio 1.21 [1.12, 1.31] (more than Python: the interval excludes 1); the interval excludes 1.4 | direction holds; "about 1.4" is not met (1.21) |
| H4 | harness tokens to green of Siqod are about 2.5 to 3 times Python's | 2.43 [2.34, 2.54] | direction holds, size at the lower edge: just under the 2.5 to 3 band (the interval reaches 2.54) |

Note on H1: the Rust gap of run 1 (7.5 points) lies inside this run's interval for Rust (-18.3 to -5.0); run 1 and run 2 are not compared by a test, so "the gap grew" is not claimed, only that the registered
clause "by less than run 1" is not met by the point estimates.

## Secondary endpoints (descriptive)

Exposure order (first-try %, n per cell 40): Siqod 77.5 (1st exposure), 90.0 (2nd), 90.0 (3rd); Python 100.0, 97.5, 100.0; Rust 97.5, 97.5, 97.5. Siqod rises with the exposure index, so the paired
difference may be inflated by the exposure order, as the registration says. The first-exposure-only unpaired comparison is shown next to the primary one and neither is chosen: Siqod 31/40 vs Python 40/40
(Fisher exact p 0.0024) and vs Rust 39/40 (p 0.0143; not Holm-corrected, descriptive). The gap is not smaller at the first exposure.

By difficulty (first-try, k/n):

| difficulty | Siqod | Python | Rust |
|---|---|---|---|
| easy | 87.5 (42/48) | 100.0 (48/48) | 97.9 (47/48) |
| medium | 91.7 (44/48) | 100.0 (48/48) | 97.9 (47/48) |
| hard | 70.8 (17/24) | 95.8 (23/24) | 95.8 (23/24) |

By category (first-try, k/n; descriptive, no claim from a subgroup):

| category | Siqod | Python | Rust |
|---|---|---|---|
| algo | 12/12 | 12/12 | 12/12 |
| ds | 11/16 | 16/16 | 15/16 |
| file | 7/8 | 8/8 | 8/8 |
| hash | 11/12 | 12/12 | 12/12 |
| json | 8/10 | 10/10 | 9/10 |
| num | 8/11 | 11/11 | 11/11 |
| parse | 15/19 | 18/19 | 18/19 |
| sim | 11/11 | 11/11 | 11/11 |
| sm | 8/9 | 9/9 | 9/9 |
| text | 12/12 | 12/12 | 12/12 |

Repairs to green (solved units): Siqod 0.18 per unit, Python 0.01, Rust 0.03; unsolved 0 in each.

## Tokens

Harness-visible tokens (prompt + every source version + every report + reference lookups; not billed tokens), per unit, means over 120 units:

| | prompt | source, first answer | source, all versions | feedback | lookups | tokens to green (mean / median) |
|---|---|---|---|---|---|---|
| Siqod | 2,472 | 428 | 521 | 75 | 123 | 3,192 / 2,950 |
| Python | 928 | 336 | 342 | 39 | 0 | 1,309 / 1,228 |
| Rust | 940 | 582 | 616 | 43 | 0 | 1,600 / 1,470 |

Paired log ratios (geometric mean, bootstrap 95%): tokens to green, Siqod/Python 2.43 [2.34, 2.54], Siqod/Rust 2.04 [1.95, 2.14] (all 120 tasks solved by all languages, so no survivor
bias in this run); source of the first answer, Siqod/Python 1.21 [1.12, 1.31], Siqod/Rust 0.72 [0.69, 0.75]; source of the final answer 1.21 [1.12, 1.32] and 0.72 [0.69, 0.75].

What drives the Siqod cost (the 1,883-token gap to Python, mean per unit): the prompt, which carries the language description, 1,544 (82 percent); the longer source, 179 (9.5 percent; 92 of it in the first
answer and 87 in repaired versions); the reference lookups, 123 (6.5 percent; four calls, three of them `siq api std.fs` at about 4,850 tokens each, 98 percent of the lookup tokens); longer feedback, 36 (2 percent).
Repairs are cheap in total: the 17 failing Siqod units cost about 15,300 tokens over a first-try pass, about 127 per unit over all 120 (4 percent of 3,192). Siqod units that passed first try cost 3,058 on average
against 4,001 for the 17 repaired ones. If every one of the 17 failures had passed first try, Siqod would still cost about 2.3 times Python's: the description in the prompt is the cost, not the repairs.

Run 1 against run 2, descriptive only (different tasks, spec and compiler; Python's prompt and source also moved, so the numbers are task-confounded): Siqod first-try 90.0 (run 1) and 85.8 (run 2), Python 96.7 and 99.2,
Rust 97.5 and 97.5; tokens to green Siqod/Python 2.72 and 2.43, Siqod/Rust 2.19 and 2.04; source of the first answer Siqod/Python 1.40 and 1.21; prompt tokens for Siqod 2,374 and 2,472 (Python 788 and 928);
repairs per solved unit 0.12 and 0.18 (Siqod).

## Failure analysis: the 17 Siqod first-try failures

Method: every first source and first report was read; each first source was re-run with the kit compiler (`af49905f`) and with the current compiler, through the harness's own check code: all 17 fail identically
with both, so no compiler change since the kit snapshot repairs any of them (`spec/core.md` is also unchanged, same hash). Outcome of attempt 1: 11 compile errors, 5 wrong outputs, 1 runtime error. The
four Python and Rust first-try failures (1 and 3) are controls: each is a model slip, and none is a task defect (no task is discordant for a task reason; the registration's rule that every hidden rule is in the
text held for all 17 Siqod failures, in contrast to run 1 where 4 of 12 were task defects).

Classes: SLIP = model slip, LANG = language or diagnostic defect, SPEC = a fact missing from the sheet.

| class | units | what happened | cause class |
|---|---|---|---|
| BRACE | 6 | a brace count wrong in a long, unindented block: one `}` too many (1 unit) or too few (5 units) in an if-chain written as `else{ if ... }` blocks (4 to 9 such blocks in the file) | SLIP made likely by SPEC + LANG (below) |
| SLIP | 6 | logic errors: a default branch that swallows a valid input form, a missed error case, a missed prefix of a message, a state variable used in the wrong branch, fields packed and unpacked in two orders, a table one entry short; 4 of the 6 already fail a visible example | model slip |
| MUT | 2 | `mut` on a parameter: forgotten at the call site (the model wanted in-out), and used as a Rust-style mutable local copy | SPEC (+ LANG) |
| LIB | 3 | three library facts met in turn: a Rust method name that does not exist, a sort whose result is `()` where the sheet says it is the copy, and three small gaps in one unit (`&&`, a char code through `int()`, `find` is an `Opt`) | SPEC and LANG |

Tally: 6 pure slips (35 percent), 11 units with a language, diagnostic or sheet cause behind them (65 percent), 0 task defects. Python and Rust, same tasks: 4 slips in 240 units of the other two languages.

### BRACE (6 units)

Reproduction: write a function of 50 to 250 lines in the registered layout (no indentation, no blank lines) in which an if-chain is written as `if a{..}else{ if b{..}else{ if c{..}else{..} } }` four or more
deep, and leave out or add one `}`. Causes found:

* The sheet never shows `else if`; the compiler accepts it, and none of the 120 final Siqod sources uses it. All six failing first sources have at least 4 nested `else{ if` blocks; 22 of the 120 first sources do, so 6 of 22 against 0 of 98
  failed on braces (Fisher exact p 2e-5; exploratory, found after the data).
* Diagnostic: with a missing `}` the compiler gives two records, E0005 "unclosed delimiter" pointing at the OUTERMOST opener (the function), and E0100 "expected `}`, found end of file". Two units added two braces after seeing the pair (one was needed). In another unit three further E0100 records ("items must be declared at module level") followed because the next function started inside the open block.
* The suggested fix (`safe:false`) puts one `}` before an interior line, which in all five missing-brace sources is a `}else{` line: the new brace closes an earlier block and re-binds the `else`, so the file compiles with a
  changed meaning. Applied to the five sources by `siq fix --all` (repeated until no error is left; 9 rounds on one source), all five compile and then pass only 6/11, 0/11, 6/16, 2/13 and 3/12 cases. The models did not use that place:
  in all five units they put the brace at the end of the file or of the function; in one unit that placement compiled and timed out. For the surplus `}` the fix (delete it) is correct and the source passes.
* Proposed fix (item 9.448): (a) a sheet line that shows `if a{..}else if b{..}else{..}` (about 20 tokens); (b) the compiler reports an unclosed delimiter once, with every open delimiter listed with the line and the
  keyword that opened it, no second record at end of file, and no machine patch for a missing `}` (the guess compiles and changes the meaning), the list of openers instead; a column-1 `fn`, `struct` or `impl` while a block is open ends the recovery so there is no cascade.
  Expected effect: up to 6 of 120 first tries (5.0 points of the 14.2 percent that failed first try), the 6 units cost about 7,200 tokens of repairs (1,200 each); the sheet line costs about 20 tokens on every Siqod unit (2,400 tokens over 120 units),
  so it pays for itself only if it removes a third of those repairs. Not measured; it needs a run on new tasks.

### SLIP (6 units)

No language cause: the model wrote a wrong algorithm in the first attempt and fixed it in the second. Four of the six failed a visible example, which the model could have run itself before spending a check; that is a
property of how the unit rules are followed, not of the language. Proposed fix: none (item 9.452 asks for a count of how often the visible examples are run before the check, from the next run's logs). Effect: none expected.

### MUT (2 units)

Reproduction (a): `fn f(mut p:Int)` called as `f(x)` (the model wanted the caller's variable to change). (b): a parameter marked `mut` only so that the function body may assign to it (what Rust's `mut x` means).
The sheet says "`mut p:T` parameters change the caller's `var`: `f(mut x)`". The E0405 message ("the call must say so") is right and its safe fix inserts `mut `, which in case (b) silently turns a by-value use
into an in-out one (harmless in the one unit only because the result was assigned back). Proposed fix (item 9.449): one sheet sentence that `mut` here is not a local mutable copy (write `var y=x` for that), and a note on
E0405 that applying the fix lets the callee change the caller's variable. Expected effect: at most 2 first tries (1.7 points), about 770 tokens per unit.

### LIB (3 units)

* Rust-prior method names: `Int` has no `div_euclid` or `rem_euclid` (E0425, no fix); the model's own friction note asks for both. `/` and `%` truncate toward zero and the sheet does not say so (another friction entry).
  Proposed (item 9.451): add `Int.div_euclid` and `Int.rem_euclid` (the names the model reached for) and one sheet line on the sign of `%`. Expected: 1 first try per task of this kind.
* Sort whose value is used: the sheet says `xs.sort()` is a statement that changes `xs` and "in an expression (`m.keys().sort()`) gives the copy". The compiler sorts a VARIABLE in place also when the value is used (tested in a `let`), so
  `let s=xs.sort()` makes `s` the unit `()`, and the error comes later, at `for k in s`: E0419 "`()` cannot be iterated with `for`", with no hint. The sheet and the compiler disagree (item 9.450): make the form that uses
  the value a copy as the sheet says, or keep the rule and make the diagnostic say "`sort` on a variable sorts it in place and returns `()`; `.sorted()` is the copy" at the `let`. Expected: 1 first try.
* One unit met three small things in turn: `&&` (rejected with a safe fix to `and`; the sheet does not list `and`, `or`, `not`), the code of a char taken as `c.to_str().int()` (the sheet lists `Char.code`, but
  `Str.int()` of a non-number is silently 0, so the failure surfaced as an out-of-range index two statements later), and `Str.find` returning an `Opt[Int]` (the sheet does not say), reported by E0401 "`+` needs numbers or a type
  implementing `Add`, found `Opt[Int]`" with the note "implement it: impl Add for Opt[Int]". That note is the same misleading advice as in the run-1 typing unit and should say that the operand is an `Opt` to unwrap. Also
  `siq api std.Char` is "no such module" (the type's methods are in `std.core`). Proposed (item 9.451): sheet words for `and or not` and for `find`; an E0401 note for an `Opt` or `Res` operand; a decision whether `Str.int()` of a
  non-number panics (it is silently 0 today; `int_or` and `parse_int` are the safe forms); `siq api std.Char` names `std.core`. Expected: 1 first try, about 1,500 tokens.

### Against run 1 (descriptive)

Run 1's classes: capital names in `let` (3 units), a reserved word as a name, a discarded `Res`, an operator on a still-open type (a real typing bug), a brace slip, one example gap, and 4 task defects. In run 2 none of the
fixed run-1 constructs fails (no capital-name, reserved-word or open-type failure in 120 units), there are no task defects, and the brace slip, which was 1 unit in run 1, is 6. The classes that remain are the ones the
sheet and the diagnostics do not yet cover.

### What the model asked for (its friction notes)

An `else if` or `elif`; `and`/`or` on the sheet; a documented char code and a working `siq api` for `Char`; `div_euclid`/`rem_euclid`; the sign of `%`; a copy-returning sort; a sheet example of the call site of a `mut` parameter;
that `Str.find` returns an `Opt`. The eight distinct requests map to items 9.448 to 9.451 below.

## Census of the sheet (item 9.452, part a; no model call)

Tool: `eval/sheet_census.py` (a test in `eval/selftest.py`; run with `python -I`). It reads programs, prints aggregates only (no source text, no names of files or tasks) and counts a name once per program that mentions it. Method names are matched by name, not by receiver type (`len` of a list and of a text are one name), which can only over-count use. Two groups: the 120 final Siqod sources of run 2 (the model's own programs for tasks of one kind: text, parse, algorithms, hashes, simulations, a few files) and 776 programs of the repository that are not run 2 (examples, the 100 reference tasks and the library corpus, the model answers of `bench/gen`, the benchmark programs and `compiler/tests/lib`), so that one run's tasks do not set the cut. The sheet is `spec/core.md` as it was at 013aa517: 1,696 tokens (cl100k_base), 4,383 bytes; it is the only text of the language in the prompt of the harness (`eval/run.py` reads `spec/core.md`; `spec/siqod.llms.md` is the full reference, fetched with `siq topic full`, and is not in the prompt).

Sheet lines by tokens, and how many programs use what they teach (run 2 of 120 / the rest of 776):

| sheet line | tokens | what is counted | run 2 | rest |
|---|---|---|---|---|
| in scope and modules | 194 | `arg(i)` / `args()`; the module names | 0 / 0 (the tasks read standard input); modules used: `fs` 8, `env` 3 | 205 / 185; `fs` 73, `task` 57, `time` 49, `net` 27, `env` 26, `math` 24 and 14 more; `tls` none |
| closures, `_`, `sort_by` | 136 | `\|x\|` / `_` forms / `sort_by` | 1 / 0 / 0 | 226 / 128 / 21 |
| types and `some none ok err` | 112 | `some`, `none`, `ok`, `err` | 8, 8, 0, 0 | 112, 111, 122, 116 |
| conversions, `**`, bit operators, interpolation | 104 | `.to[T]()`, `**`, bit operators, `{x}` | 0, 0, 11, 120 | 108, 8, 270, 676 |
| `match`, `?`, `impl` | 75 | `match`, guard, `?`, `impl` | 0, 0, 4, 0 | 206, 2, 39, 51 |
| `var xs=[]`, `Map.new`, `xs[i][j]=v` | 68 | | 85, 38, 0 | 225, 71, 0 |
| tuples, `enumerate` | 67 | | 4, 4 | 51, 21 |
| effects of a `pub` function | 59 | `pub fn`, a `!effect` | 0, 0 | 256, 77 |
| loops and `0..=n` | 58 | `for while loop break continue return ..=` | 103, 90, 0, 35, 46, 26, 6 | 487, 150, 32, 42, 28, 132, 48 |
| `mut p:T` parameters | 55 | `mut` parameter / `mut` at the call | 20 / 20 | 57 / 102 |
| the struct, enum, match example | 175 | `struct`, `enum`, `impl`, `@derive` | 0, 0, 0, 0 | 146, 54, 51, 30 |
| `test"name"` | 27 | | 0 | 13 |
| library rows (6 lines, 100 names) | 305 | names used | 46 of 100 | 96 of 100 |

Findings:

* In the 120 programs 472 of the 1,696 tokens (28 percent: closures, `match`, effects, `test`, the second example) teach constructs that no program used (the closure form once). They are needed: the other 776 programs use every one of them (`match` 206, `struct` 146, closures 226, `pub fn` 256). Run 2's tasks are one kind of program; a cut by their use alone would remove what the next kind needs. No line is cut for this census; the savings come from the wording.
* Library names: 54 of the 100 names of the rows are not used by any of the 120 programs (62 tokens at one name each); across all 896 programs only 4 are unused (`min_by`, `map_or`, `map_err`, the statement `reverse`; 4 to 5 tokens in all). The names cost about 1 token each, so the rows are cheap; the cost of the sheet is its prose (1,122 of 1,696 tokens) and the two example programs (about 250).
* Facts the programs of the model need and the sheet lacks: `else if` is used by 115 programs of the repository and by none of the 120 (69 of them have an `else{` that opens with an `if`; the pattern is loose); `and`, `or`, `not` are used by 59, 37 and 30 of the 120 and by 126, 88 and 115 of the rest and appear nowhere on the sheet; the `args`/`arg` entry points are not used by run 2 at all (standard input), `io.read_all()` is (it is in the IO row).

### The sheet after the census (items 9.448 to 9.451; 2026-12-13)

`spec/core.md` went from 1,696 to 1,656 tokens (cl100k_base; 4,383 to 4,338 bytes), the only text of the language in the prompt of the harness, so the prompt of a Siqod unit falls from about 2,472 to about 2,432 tokens (the rules and the task text are unchanged). The same wording edit gives the full reference `spec/siqod.llms.md` 6,100 to 6,166 tokens (15,799 to 15,995 bytes; it is not in the prompt) and the topic `collections` 3,473 to 3,540. The census found that the sheet cannot be cut by use alone, so every line added had to be paid for by wording and by text the models do not need:

| change | tokens | what names it |
|---|---|---|
| an `else if` arm in the first program | +8 | 69 of 120 sources nest `else{ if`, none uses `else if`; 115 of the other 776 programs use it |
| `logic is and or not` | +8 | `and` 59, `or` 37, `not` 30 of the 120; one unit tried `&&` |
| `-7%3 is -1` | +12 | the model's friction note asks for the sign of `%` |
| `(not a local copy)` after `f(mut x)` | +6 | 2 units of run 2 |
| `find(->Opt)`, `int(0 if no number)`, `div_euclid rem_euclid` | +11 | 1 unit met all three |
| sort: the copies are `sorted() sorted_by(f) reversed()` instead of the temporary clause | -6 | 1 unit; the rule is `sort` and `reverse` of a variable give `()` |
| `Typed, expression-based` to `Typed.` | -4 | the next bullet says a block's last expression is its value |
| the arguments of `max` and `gcd` (`min(a,b)` shows them) | -10 | the same two arguments as `min(a,b)` |
| the escapes `\n \t \\ \"` | -12 | programs that write them: `\n` 14, `\t` 5, `\\` 0, `\"` 6 of 120 (61, 10, 11, 20 of 776); none of the 360 units of run 2 failed on an escape; the full reference keeps all seven |
| the second program without `half` and its `?` | -55 | `?` in 4 of 120 and 39 of 776 programs; the bullet that states `?` and `parse_int` stays |

The `test` line stays (13 programs of the repository use it; 0 of 120). Net -40 tokens (-2.4 percent); the effect on first-try is not measured and no model call was made. Estimate, from the figures of the run only: the prompt is 82 percent of the cost over Python and the sheet is 1,656 of 2,432 prompt tokens, so this edit lowers the tokens to green by about 40 (1.3 percent of 3,192); the ratio to Python moves from 2.43 to about 2.40. A cut that matters needs the census of a second run, the shortening of the full reference's examples, or a smaller sheet for tasks that never use a struct (0 of 120 here).

## The visible examples and the first check (item 9.452, part b; no model call)

The unit rules let the agent run the visible examples itself before it spends a check, and four of the six slip failures of run 2 already failed a visible example. The harness does not see the agent's own runs, but it records the first check of each unit with `visible_pass` and `visible_total`, so a first check that fails a visible example is a check the agent could have saved: `eval/visible_first.py` (a test in `eval/selftest.py`; run with `python -I eval/visible_first.py ATTEMPTS.jsonl ...`) prints, per language, the first checks, those that passed, the compile errors, the checks that failed a visible example and those that failed hidden cases only. The count of the fourth column is the number of first tries that running the examples would have caught (a lower bound: a hidden case can fail for the same reason). The complete logs of run 2 are not in the repository, so the table is filled from the logs of the next run; the registered figure stays the one of this analysis (4 of the 6 slip failures).

| language | first checks | passed | compile error | failed a visible example | failed hidden cases only |
|---|---|---|---|---|---|
| (the next run) | | | | | |

## Open items opened by this analysis (in `docs/tasks.md`)

9.448 else-if on the sheet and the unclosed-delimiter diagnostics; 9.449 `mut` parameter wording and the E0405 note; 9.450 `let s=xs.sort()`; 9.451 Rust-prior names and silent gaps (`div_euclid`, `rem_euclid`, `and or not`,
`find`, `Str.int()` of a non-number, the E0401 note, `siq api std.Char`); 9.452 re-measure on NEW tasks, with a census of which sheet lines the 120 final sources use, before the sheet grows.

## What is not claimed

Everything of the registration's list applies. In particular: no claim about other models (the Gemini half is analysed separately); no claim from the run-1 against run-2 differences; the failure classes
are one model's observations on 120 tasks and the proposed fixes are untested; the expected token and correctness effects above are estimates, not measurements; the category and difficulty tables are descriptive.
