# Diagnostic coverage

What a model gets from the compiler when its program is wrong: for every code of `siq check`, whether the message, the patch, the note and `siq explain` are enough to repair the program in one turn without the specification. This page is the result of lane D2 (item 9.897); the matrix was measured on that lane's tree, before the merge, and is a snapshot, not a gate: `compiler/tests/codes_without_fixture.txt` and the expect recordings are the gates.

## Method

1. Every code of `selfhost/src/codes.sq` and `selfhost/src/editions.sq` was listed: 188 distinct `E` and `W` codes.
2. 300 realistic wrong programs were written in eight groups (foreign-language habits and syntax slips; names, imports and naming; types and operators; structs, enums, calls and loops; mutability, ownership and closures; `Opt`, `Res` and `?`; generics, traits and `dyn`; effects, contracts, `unsafe`, `noalloc` and `comptime`), next to the 28 records of `corpus/synth/repair_pairs.jsonl`. The frequency of each code over them is the column "Frequency" (the count in parentheses).
3. The rubric: could a model that has not read the specification repair the program in one turn from the message, the `fix:` line and the `note:` line alone.

## Result on 300 programs

| Measure | Before | After | Change |
|---|---:|---:|---:|
| Message, `fix:` and `note:` are enough on their own | 247 of 300 (82.3 percent) | 268 of 300 (89.3 percent) | +21 programs (+7.0 points) |
| The main diagnostic carries a `fix:` or a `note:` | 220 of 300 (73.3 percent) | 241 of 300 (80.3 percent) | +21 programs (+7.0 points) |
| Message and the new `siq explain` text (example and fix) | not measured | 272 of 300 (90.7 percent) | +25 programs (+8.4 points) |

Of the 21 programs that gained a note, 20 come from the hints this lane added to `enrich` in `selfhost/src/diag.sq` (E0102, E0201, E0206, E0300, E0401, E0418, E0425, E0451) and one (`E0400` for `time.Duration`) from an existing rule that the older compiler of the measurement did not yet carry. The codes `E0200`, `E0400`, `E0433` and `E0489` belong to another lane and were not touched.

## What the lane changed

- `siq explain` with no argument prints one line per code (the first line of the text, `first_line` in `selfhost/src/explain.sq`); `siq explain CODE` prints the whole text, up to eight lines with a `bad:` and a `fix:` example.
- New explain texts for the 25 most frequent codes (without `E0200`, `E0400`, `E0433`, `E0489`): E0425, W0001, E0426, E0202, E0100, E0404, E0401, E0006, E0408, E0440, E0101, E0437, E0102, E0432, E0405, E0430, E0201, E0103, E0451, W0006, E0106, E0300, E0452, E0418, E0206.
- `E0442` was defined twice and the first entry hid the second; they are one text now.
- New hints: E0425 for camelCase method names of other languages (`toLowerCase`, `toUpperCase`, `substring`, `slice`, `indexOf`, `charAt`, `includes`); E0300 for the number of type arguments of `Res`, `Map`, `Opt`, `List` and `Set`; E0102 for statements beside `fn main` and for several statements on a line; E0206 for `break` and `continue` across a closure; E0451 for `mut` given a temporary; E0418 for `{ field: value }` on a type that is not a struct; E0401 for bit operations and negation; E0201 for a duplicate item (there is no overloading).
- New fixtures for E0501, E0516, E0530 and E0532, and `d2_top25_hints` for the hints above; the codes without a single-file fixture dropped from 14 to 10.

## What is still open

The 22 codes graded C below have no fixture or only a short or type-only message. The ten codes in `compiler/tests/codes_without_fixture.txt` (E0217, E0219, E0220, E0221, E0222, E0481, E0499, E0514, E0529, E0900) need a multi-file package, an edition, a target, a back end or the SIR verifier, so a single-file `siq check` fixture cannot show them; each has a Rust integration test. The 29 codes graded B have a fixture and an explanation but no `fix:` or `note:` on the diagnostic itself.

## The matrix

Grades: **A** = a fixture is recorded, the diagnostic carries a `fix:` or a `note:`, and it is not a bare type message (137 codes); **B** = a fixture and a sufficient `siq explain`, but no `fix:` or `note:` (29 codes); **C** = no fixture, or a short or type-only message (22 codes). "Explain" is the length class of the text of `siq explain` (Short, Normal, Long; "Yes, N lines" is a new text of N lines with an example and a fix). "Fixture" says where the trigger is recorded: `expect/diag`, `expect/cli`, `comptime_err` or a Rust test only. "Fix" is what the diagnostic carries (`fix`, `note`, both or none); "`siq fix`" says whether the patch is applied by `siq fix` (safe) or only by `siq fix --all` (a guess or a hole).

| Code | Explain | Fixture | Fix | `siq fix` | Type only | Frequency | Grade |
|---|---|---|---|---|---|---|---|
| `E0001` | Normal | expect/diag | note | No | No | Medium (3) | A |
| `E0002` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (1) | A |
| `E0003` | Normal | expect/diag | None | No | No | Medium (1) | B |
| `E0004` | Normal | expect/diag | note | No | No | Medium (3) | A |
| `E0005` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0006` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (6) | A |
| `E0007` | Normal | expect/diag | fix | Yes (safe) | No | Medium (2) | A |
| `E0008` | Long | expect/diag | fix+note | Yes (safe) | No | Low (0) | A |
| `E0100` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (8) | A |
| `E0101` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (5) | A |
| `E0102` | Yes, 5 lines, example and fix | expect/diag | note | No | No | High (5) | A |
| `E0103` | Yes, 4 lines, example and fix | expect/diag | fix | Yes (safe) | No | High (4) | A |
| `E0104` | Short | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0105` | Short | expect/diag | note | No | No | Medium (1) | A |
| `E0106` | Yes, 4 lines, example and fix | expect/diag | fix | Yes (safe) | No | High (4) | A |
| `E0107` | Short | expect/diag | None | No | No | Medium (1) | C |
| `E0108` | Short | expect/diag | None | No | Yes | Medium (1) | C |
| `E0109` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0110` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (3) | A |
| `E0111` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0112` | Normal | expect/diag | None | No | No | Medium (1) | B |
| `E0113` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0114` | Long | expect/diag | note | No | No | Low (0) | A |
| `E0200` | Normal | expect/diag | fix+note | Yes (safe) | No | High (4) | A |
| `E0201` | Yes, 4 lines, example and fix | expect/diag | note | No | No | High (4) | A |
| `E0202` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (8) | A |
| `E0203` | Normal | expect/diag | fix+note | Partial (guess or hole) | No | Medium (2) | A |
| `E0204` | Normal | expect/diag | None | No | No | Medium (3) | B |
| `E0205` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0206` | Yes, 4 lines, example and fix | expect/diag | note | No | No | Medium (3) | A |
| `E0207` | Normal | expect/diag | fix | Partial (guess or hole) | No | Medium (2) | A |
| `E0208` | Short | expect/diag | None | No | No | Medium (1) | C |
| `E0209` | Short | expect/diag | fix+note | Yes (safe) | No | Medium (3) | A |
| `E0210` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (3) | A |
| `E0211` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0212` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0213` | Normal | expect/cli | None | No | No | Low (0) | C |
| `E0214` | Normal | expect/cli | None | No | No | Low (0) | C |
| `E0215` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0216` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0217` | Normal | None (Rust test only) | None | No | No | Low (0) | C |
| `E0218` | Long | expect/cli | None | No | No | Low (0) | C |
| `E0219` | Normal | None (Rust test only) | None | No | No | Low (0) | C |
| `E0220` | Normal | None (Rust test only) | None | No | No | Low (0) | C |
| `E0221` | Normal | None (Rust test only) | None | No | No | Low (0) | C |
| `E0222` | Long | None (Rust test only) | None | No | No | Low (0) | C |
| `E0223` | Normal | expect/diag | fix+note | Yes (safe) | No | Low (0) | A |
| `E0300` | Yes, 4 lines, example and fix | expect/diag | note | No | No | High (4) | A |
| `E0301` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (1) | A |
| `E0302` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0303` | Normal | expect/diag | None | No | No | Medium (1) | B |
| `E0304` | Normal | expect/diag | None | No | No | Medium (1) | B |
| `E0305` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0306` | Normal | expect/diag | None | No | No | Medium (1) | B |
| `E0307` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0400` | Normal | expect/diag | fix+note | Yes (safe) | Yes | High (43) | B |
| `E0401` | Yes, 4 lines, example and fix | expect/diag | note | No | No | High (6) | A |
| `E0402` | Normal | expect/diag | fix | Yes (safe) | No | Medium (2) | A |
| `E0403` | Short | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0404` | Yes, 4 lines, example and fix | expect/diag | fix+note | Partial (guess or hole) | No | High (6) | A |
| `E0405` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (4) | A |
| `E0406` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0408` | Yes, 6 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (5) | A |
| `E0409` | Normal | expect/diag | fix+note | Partial (guess or hole) | No | Medium (2) | A |
| `E0411` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0412` | Short | expect/diag | None | No | No | Medium (1) | C |
| `E0413` | Normal | expect/diag | fix | Yes (safe) | No | Medium (2) | A |
| `E0414` | Short | expect/diag | None | No | No | Medium (3) | C |
| `E0415` | Normal | expect/diag | None | No | No | Medium (2) | B |
| `E0416` | Short | expect/diag | None | No | No | Medium (1) | C |
| `E0417` | Short | expect/diag | note | No | No | Medium (3) | A |
| `E0418` | Yes, 4 lines, example and fix | expect/diag | note | No | No | Medium (3) | A |
| `E0419` | Normal | expect/diag | None | No | No | Medium (2) | B |
| `E0420` | Normal | expect/diag | fix | Partial (guess or hole) | No | Medium (1) | A |
| `E0421` | Short | expect/diag | fix | Partial (guess or hole) | No | Medium (1) | A |
| `E0422` | Normal | expect/diag | fix | Partial (guess or hole) | No | Medium (2) | A |
| `E0423` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0424` | Short | expect/diag | note | No | No | Medium (1) | A |
| `E0425` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (15) | A |
| `E0426` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (9) | A |
| `E0427` | Short | expect/diag | note | No | No | Medium (1) | A |
| `E0428` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0430` | Yes, 5 lines, example and fix | expect/diag | fix+note | Partial (guess or hole) | No | High (4) | A |
| `E0431` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0432` | Yes, 4 lines, example and fix | expect/diag | note | No | No | High (4) | A |
| `E0433` | Short | expect/diag | note | No | No | High (12) | A |
| `E0434` | Short | expect/diag | None | No | No | Medium (1) | C |
| `E0435` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0437` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (5) | A |
| `E0438` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0440` | Yes, 4 lines, example and fix | expect/diag | fix | Yes (safe) | No | High (5) | A |
| `E0441` | Normal | expect/diag | fix | Yes (safe) | No | Medium (2) | A |
| `E0442` | Yes, 5 lines, example and fix | expect/diag | note | No | No | Medium (2) | A |
| `E0443` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0444` | Normal | comptime_err | note | No | No | Low (0) | A |
| `E0445` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0450` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0451` | Yes, 5 lines, example and fix | expect/diag | note | No | No | High (4) | A |
| `E0452` | Yes, 5 lines, example and fix | expect/diag | note | No | No | High (4) | A |
| `E0453` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `E0454` | Short | expect/diag | fix | Yes (safe) | No | Medium (1) | A |
| `E0456` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0457` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0464` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0465` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0466` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0467` | Long | expect/diag | note | No | No | Low (0) | A |
| `E0470` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0471` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0472` | Normal | expect/diag | fix+note | Yes (safe) | No | Low (0) | A |
| `E0473` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0474` | Long | expect/diag | note | No | No | Low (0) | A |
| `E0475` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0476` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0477` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0478` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0479` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0480` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0481` | Normal | None (Rust test only) | None | No | No | Low (0) | C |
| `E0482` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (3) | A |
| `E0483` | Long | expect/diag | note | No | No | Medium (2) | A |
| `E0484` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0485` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0486` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0487` | Normal | expect/diag | None | No | No | Medium (1) | B |
| `E0488` | Long | expect/diag | note | No | No | Low (0) | A |
| `E0489` | Normal | expect/diag | note | No | No | Medium (2) | A |
| `E0490` | Normal | expect/diag | fix+note | Yes (safe) | No | Low (0) | A |
| `E0491` | Normal | expect/diag | fix+note | Yes (safe) | No | Low (0) | A |
| `E0492` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0493` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0494` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0495` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0496` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0497` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0498` | Long | expect/diag | note | No | No | Low (0) | A |
| `E0499` | Long | None (Rust test only) | None | No | No | Low (0) | C |
| `E0500` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0501` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0502` | Long | expect/diag | note | No | No | Medium (1) | A |
| `E0503` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0504` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0505` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0506` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0507` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0509` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0510` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0511` | Long | expect/diag | note | No | No | Medium (2) | A |
| `E0512` | Long | expect/diag | note | No | No | Medium (2) | A |
| `E0513` | Long | expect/cli | None | No | No | Medium (1) | C |
| `E0514` | Normal | None (Rust test only) | None | No | No | Low (0) | C |
| `E0515` | Normal | expect/diag | fix+note | Yes (safe) | No | Medium (1) | A |
| `E0516` | Long | expect/diag | note | No | No | Low (0) | A |
| `E0518` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0520` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0521` | Normal | expect/diag | fix+note | Partial (guess or hole) | No | Low (0) | A |
| `E0522` | Normal | comptime_err | None | No | No | Low (0) | B |
| `E0523` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0524` | Long | expect/diag | None | No | No | Medium (1) | B |
| `E0525` | Long | expect/diag | note | No | No | Medium (1) | A |
| `E0526` | Long | expect/cli | None | No | No | Low (0) | C |
| `E0527` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0528` | Normal | expect/diag | fix | Yes (safe) | No | Low (0) | A |
| `E0529` | Long | None (Rust test only) | None | No | No | Low (0) | C |
| `E0530` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0531` | Long | expect/diag | fix | Yes (safe) | No | Low (0) | A |
| `E0532` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0533` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0534` | Long | expect/diag | None | No | No | Low (0) | B |
| `E0535` | Normal | expect/diag | None | No | No | Low (0) | B |
| `E0536` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `E0537` | Normal | expect/diag | note | No | No | Low (0) | A |
| `E0900` | Long | None (Rust test only) | None | No | No | Low (0) | C |
| `W0001` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (11) | A |
| `W0002` | Short | expect/diag | fix+note | Yes (safe) | No | Medium (2) | A |
| `W0003` | Normal | expect/diag | fix | Yes (safe) | No | Medium (1) | A |
| `W0005` | Short | expect/diag | fix+note | Yes (safe) | No | Medium (1) | A |
| `W0006` | Yes, 4 lines, example and fix | expect/diag | fix+note | Yes (safe) | No | High (4) | A |
| `W0007` | Normal | expect/diag | fix+note | Partial (guess or hole) | No | Medium (1) | A |
| `W0008` | Normal | expect/diag | fix | Yes (safe) | No | Medium (1) | A |
| `W0009` | Normal | expect/diag | fix+note | Partial (guess or hole) | No | Medium (2) | A |
| `W0010` | Normal | expect/diag | fix | Yes (safe) | No | Medium (1) | A |
| `W0011` | Normal | expect/diag | fix | Yes (safe) | No | Medium (1) | A |
| `W0012` | Normal | expect/diag | fix | Yes (safe) | No | Medium (2) | A |
| `W0013` | Long | expect/diag | fix+note | Yes (safe) | No | Medium (3) | A |
| `W0014` | Normal | expect/diag | note | No | No | Medium (1) | A |
| `W0015` | Long | expect/diag | note | No | No | Medium (1) | A |
| `W0016` | Normal | expect/diag | note | No | No | Medium (2) | A |

Frequency is the number of the 300 programs and 28 records that raised the code, in parentheses, with the class the lane gave it (High, Medium, Low). The matrix was not recomputed after the merge with the lane that owns E0200, E0400, E0433 and E0489, so the rows of those four codes show the state before it.
