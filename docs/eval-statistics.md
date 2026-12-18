# Intervals and power for the comparisons of 6.1

Item 9.200, 2026-12-11. Every number below comes from `bench/gen/eval61/stats.py` (offline, deterministic; the full output is `bench/gen/results/eval-statistics.txt`; `python stats.py --selftest` checks the methods on known cases). No model was called, nothing was invented.

## What data there is

The repository keeps the printed summary of each 6.1 run (`bench/gen/eval61/results/*.txt`), not the per-run `result.json` files (they lived in a scratch folder). So for the five-language runs only these are known: per language, the number of runs and the first-try and within-three percentages. From them the script recovers the counts k of n (and checks that each k prints back to the same percentage). Consequences:

- The exact paired McNemar test and the task-clustered bootstrap need, for each task, the outcome in both languages. They are implemented (`stats.py --runs-csv PREFIX-runs.csv`, the file `score.py --csv PREFIX` writes, with a test on a known discordance) but cannot be run on the existing results. They run the day the per-run records of a new run exist; `score.py` should then keep them (open).
- From the summaries: Wilson and exact (Clopper-Pearson) intervals of every rate; for Siqod against each language the unpaired Fisher exact test, and the range of the exact McNemar p-value over every pairing of the runs that fits the two counts, Holm-corrected over the four comparisons. A difference is called claimable only if both the Holm-corrected Fisher p and the LARGEST McNemar p are under 0.05. The 90 runs of a language in the large sets are 30 tasks x 3 samples, not 90 independent trials, so every interval below is too narrow and a "claimable" is provisional; a "not claimable" stands.

## First-try rates with 95% intervals (large tasks, 30 tasks x 3 samples = 90 runs per language, Wilson)

| language | Sonnet, prompt A | Sonnet, file-tool prompts | Haiku, file-tool prompts |
|---|---|---|---|
| Siqod | 85.6 [76.8, 91.4] | 93.3 [86.2, 96.9] | 71.1 [61.0, 79.5] |
| Python | 94.4 [87.6, 97.6] | 87.8 [79.4, 93.0] | 83.3 [74.3, 89.6] |
| Rust | 94.4 [87.6, 97.6] | 95.6 [89.1, 98.3] | 82.2 [73.1, 88.8] |
| Go | 98.9 [94.0, 99.8] | 94.4 [87.6, 97.6] | 82.2 [73.1, 88.8] |
| TypeScript | 90.0 [82.1, 94.6] | 92.2 [84.8, 96.2] | 82.2 [73.1, 88.8] |

Within three checks the rates are 93.3 to 100 percent in every cell (Siqod 98.9, 100.0 and 93.3). The files are `2026-11-19-large-3samples-5langs-sonnet.txt`, `2026-11-19-large-3samples-5langs-fileTool-sonnet.txt` and `2026-11-20-large-3samples-5langs-haiku.txt`; the exact intervals and the older runs (1 sample per task; 22 small tasks) are in the output file.

## Siqod against each language, first try (difference in percentage points, Siqod minus the other)

| run | vs | diff | Fisher p | McNemar p range | Holm (Fisher) | claimable |
|---|---|---|---|---|---|---|
| Sonnet, prompt A | Python | -8.9 | 0.080 | 0.008 to 0.096 | 0.239 | no |
| | Rust | -8.9 | 0.080 | 0.008 to 0.096 | 0.239 | no |
| | Go | -13.3 | 0.001 | 0.000 to 0.002 | 0.005 | yes, provisional |
| | TypeScript | -4.4 | 0.496 | 0.125 to 0.523 | 0.496 | no |
| Sonnet, file-tool | Python | +5.6 | 0.308 | 0.062 to 0.332 | 1.000 | no |
| | Rust | -2.2 | 0.747 | 0.500 to 0.754 | 1.000 | no |
| | Go | -1.1 | 1.000 | 1.000 | 1.000 | no |
| | TypeScript | +1.1 | 1.000 | 1.000 | 1.000 | no |
| Haiku, file-tool | Python | -12.2 | 0.075 | 0.001 to 0.117 | 0.299 | no |
| | Rust, Go, TypeScript | -11.1 | 0.112 | 0.002 to 0.164 | 0.336 | no |

Reading: the one difference that passes is Siqod below Go in the first Sonnet run (13.3 points), and the same two languages differ by 4.4 points the other way in the second Sonnet run, so it does not stand as a property of the language. The first-try spread "Python 87.8 to Rust 95.6 with Siqod 93.3" of the file-tool run is inside the noise: every Siqod comparison there has a Holm p of 1.0 and a McNemar range that includes values far above 0.05. No sentence that ranks the languages on first try should stay without its interval.

The two Sonnet runs of 2026-11-19 (same model, tasks and compiler, different prompt rules) are a reference for how much one language's rate moves with the prompt alone: Siqod 85.6 to 93.3 (7.8 points, Fisher p 0.144), Python 94.4 to 87.8 (6.7 points, p 0.189), Go 4.4, TypeScript 2.2, Rust 1.1. A 5 to 8 point shift is what one prompt change does, so differences of that size between languages are not claimable on the data we have.

The older single-sample large run (2026-11-17, compiler of that date; Siqod 56.7 against 86.7 to 90.0) passes all four comparisons (Holm p 0.03 to 0.04, largest McNemar p 0.049 or less) with one run per task; it is history, the compiler changed after it (6.1g to 6.1s).

## Power and minimum detectable effect (exact paired test, alpha 0.0125 = Holm threshold of the smallest of four p-values)

Paired tasks needed for 80 percent power (disc = share of tasks where the two languages differ):

| difference to detect | disc 0.1 | disc 0.2 | disc 0.3 |
|---|---|---|---|
| 5 points | 459 | 919 | 1369 |
| 10 points | 101 | 229 | 344 |
| 15 points | - | 98 | 153 |
| 20 points | - | 50 | 84 |

The figures 98, 229 and 344 and the powers below for 90 tasks are the ones of the R14 report; the script reproduces them exactly (a test asserts it). Power at the task counts we have (disc 0.2):

| paired tasks | 5 points | 10 points | 15 points | 20 points |
|---|---|---|---|---|
| 22 (the small pilot) | 0% | 1% | 2% | 6% |
| 30 (the large tasks, one pair per task) | 0% | 2% | 8% | 24% |
| 90 (30 tasks x 3 samples counted as independent, which they are not) | 4% | 27% | 75% | 100% |
| 100 (the 100 small tasks) | 5% | 32% | 81% | 100% |
| 230 | 17% | 80% | 100% | 100% |

Minimum detectable difference at 80 percent power: 15 points at 100 paired tasks and discordance 0.2 (17 at 90), 19 to 20 points at discordance 0.3; at 30 paired tasks no difference up to the discordance can be found at alpha 0.0125. At the single-comparison alpha of 0.05 the figures are 13 points at 100 tasks and 14 at 90 (discordance 0.2), 30 points at 30 tasks (discordance 0.3).

What this says for 6.1: with the 100 small tasks, a first-try difference under about 15 points between two languages is not claimable (the 22-task pilot cannot detect any difference at 80 percent power); the 30 large tasks need three samples and the clustered analysis, and still cannot separate differences of 10 points. A claim of "within a few points of Python" needs either an equivalence margin chosen in advance (item 9.206) or about 900 paired tasks.

## Rerun

    python bench/gen/eval61/stats.py --out bench/gen/results/eval-statistics.txt
    python bench/gen/eval61/stats.py --selftest
    python bench/gen/eval61/stats.py --runs-csv PREFIX-runs.csv     (when per-run records exist: exact McNemar, task bootstrap of 10,000 resamples with a fixed seed, Holm)
