# UI spike: the measurement of task 5.6b

Question: do models write a user interface more reliably and more cheaply as a **frame loop** (`while ui.frame(){ if ui.button("+"){n+=1} }`, shape `frame`) or in the **Elm architecture** (model, messages, `update`, `view` returning a tree value, shape `elm`)? Decides D1 (and, with it, how much D2, `!ui` and `with expr{ }`, is worth) of `docs/ui-design.md` §0.

Phase 1 (done, no model called) built the material; phase 2 (open) runs models. This file is the protocol of phase 2, in the style of `bench/gen/eval.md`.

## What is here

| Path | What |
|---|---|
| `frame/src/ui.sq`, `elm/src/ui.sq` | The stub `ui` libraries, in Siqod, on the interpreter: no pixels, no layout. Each is also the **headless driver** of its shape (`ui.frame()`, respectively `ui.run`): it reads the script and prints the dump of the semantic tree after every step. |
| `common/src/script.sq` | The script format and the dump format, shared by both drivers (so the two shapes print the same text for the same screen). |
| `tasks/NN_name/` | `task.md` (≤ 80 words), `script.txt`, `expected.txt`, `ref_frame.sq`, `ref_elm.sq`. Twelve tasks: counter, toggle, todo list, live validation, two steppers with a shared total, temperature converter, list with filter, form with submit and errors, navigation list-detail-back, fetch with loading/error/data, stopwatch, tic-tac-toe. |
| `sheet_frame.md`, `sheet_elm.md` | The two topic sheets (each about 600 tokens), written like `spec/topics/*.md`; every code block checks and runs (`compiler/tests/ui_spike.rs`). They are not in `spec/topics/`. |
| `prompt.py` | The first message of a run. |
| `run.py`, `score.py` | Run one answer, make repair messages, print the results table. |
| `refs.py` | Runs the 24 references against the expected dumps (`--update` rewrites `expected.txt` from the frame-loop reference; review the diff). |
| `tokens.py`, `others/` | Tokens of the 24 references and of the same tasks in SwiftUI, Compose and React written by hand. |

The libraries need a compiler from this tree (`bootstrap\bootstrap.ps1`, or `SIQ=path\to\siq`).

## The script format

One step per line, parts separated by ` | `; blank lines and `#` lines are skipped:

```
click LABEL     toggle LABEL     type LABEL | TEXT     inc LABEL     dec LABEL     back
wait MS         resolve URL | ok | TEXT     resolve URL | fail | MESSAGE
```

The dump has `# N line` for each step (`# 0 start` first), then one line per semantic widget in reading order, two spaces of indent per level of `list` and `item`: `text "…"`, `button "…" [disabled]`, `toggle "…" = on`, `input "…" = "…"`, `stepper "…" = 3`, `image "…"`, `back "…"`, `list`, `item "key"`. Rows, columns and spacers are layout and do not appear. A step that cannot be done prints a line starting `!` (`! ignored, disabled: button "Save"`, `! no such widget: …`) before the tree, so pressing a disabled button, or one that is not there, is a failure of the run and not a no-op.

## One run

A run is one fresh model for one task in one shape, given only the prompt of `python prompt.py SHAPE TASK` (the 1,300-token core of `spec/core.md`, the sheet of the shape, the task text and a description of how it is checked; 2,200 to 2,400 tokens), no tools, no web, no repository, nothing of other runs. The same model, settings and temperature for every task. Two models, each task in both shapes, in a different order per model (so one shape is not always first); repeat if the budget allows.

1. **First try.** The model answers with one program in a code block. Save it unedited (only the fence stripped) as `answers/MODEL/SHAPE/NN_name.sq`.
2. **Repairs, at most 3.** `python score.py repair SHAPE NN_name answers/MODEL/SHAPE/NN_name.sq` prints `pass`, or the message to send: the compiler's `check --brief` lines when the program does not compile, else the first step whose dump differs (what was expected, what was printed) or the error of the run. Send it as the next turn of the same conversation, ask for the complete corrected program, save it as `NN_name.r1.sq` (then `.r2.sq`, `.r3.sq`). Stop at the first pass or after `r3`. Nothing else is ever sent back: not the script, not the other steps, not the expected dump beyond the failing step.
3. Optionally save the API's own token counts per task as `NN_name.json`: `{"read": n, "written": n}` summed over the turns.

## Scoring

`python score.py table answers/MODEL [--json results.json]`, per shape:

| Measure | Meaning |
|---|---|
| compiled first try | `siq check` accepts the first answer |
| passed first try | the first answer's dump equals `expected.txt` at every step |
| passed within 3 repairs | some answer up to `r3` passes; `repairs per solved` is the mean number of repairs among those |
| tokens read | the prompt plus every repair message sent (cl100k_base); the cumulative context a conversation re-sends is not counted |
| tokens written | every answer, repairs included |
| failures | the compiler codes that made attempts fail (`E0400`, …), `wrong-output` for programs that ran and printed another tree, `compile` for refusals without a code |

Results table to record (also in `docs/token-economy.md` at the exit of 5.6b):

| Model | Shape | compiled first | first try | within 3 repairs | repairs / solved | read / task | written / task | top failures |
|---|---|---|---|---|---|---|---|---|

Reading it: a shape wins on the **first-try rate**, then on **tokens written plus read** per solved task. A failure that many runs share is a sheet or library problem (change the sheet, the diagnostic or the API, as `bench/gen/eval.md` says), not only a model problem; look at the failing step before concluding. Do not read the reference programs to the models. The scoring never calls a model; the runs need network access and money, so they are not part of `cargo test`.

## Not decided here

The sheets and libraries are a first guess: if one shape fails mostly on a sentence the sheet does not say, fix the sheet and rerun that shape before comparing (and keep the first results in `results/`).
