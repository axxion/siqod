# Preregistration Draft: External Comparison of Siqod vs. Rust and Go (Item 6.1)

**Status:** Draft prepared before any model runs (no model executions performed). `runner.py` and `scorer.py` grade a finished submission; the check loop, the token totals and the access audit described below are not implemented yet.  
**Scope:** 20-task initial suite (`bench/gen/eval61/ext_cmp/`), 3 languages (`siqod`, `rust`, `go`).

---

## 1. Research Questions & Primary Hypotheses

- **RQ1 (Correctness):** Given identical language-neutral specifications and visible examples, do frontier coding models achieve comparable or higher pass rates (all visible + hidden tests passing) in Siqod versus Rust and Go?
  - **H1a (First-try pass rate):** Pass rate on check #1 (before any compiler/test feedback), comparing Siqod vs. Rust and Siqod vs. Go.
  - **H1b (Within-budget pass rate):** Pass rate within at most 4 checks (1st attempt + up to 3 repair turns).
- **RQ2 (Token Efficiency):** How do (a) median solution tokens (spec excluded) and (b) total tokens-to-green (spec and repair turns included, failures charged to the numerator) compare between Siqod, Rust, and Go?
- **RQ3 (Multi-Module & Stateful Programs):** Does the relative gap between Siqod and Rust/Go differ on the 8 multi-module stateful tasks (`13`–`20`) compared to the 12 single-file tasks (`01`–`12`)?

---

## 2. Experimental Design

- **Tasks:** 20 original, language-neutral stdin/stdout tasks (`01-metric-rollup` through `20-doc-index`), verified by reference implementations in all 3 languages (60/60 passing all visible + hidden cases; references and hidden cases are kept outside the repository).
  - 12 single-file tasks (`01`–`12`), 8 multi-module stateful programs (`13`–`20`, 2–3 modules each).
- **Languages:** `siqod` (edition 2027), `rust` (edition 2021, `rustc -O`, std only), `go` (Go 1.22, std only).
- **Models (to be locked before launch):** At least 2 independent model families (not only the family used during Siqod's design) at fixed model IDs, temperature/sampling, and effort settings.
- **Replicates:** $K = 3$ independent fresh runs per `(task, language, model)` cell (60 runs per language per model on the 20-task suite; or expanded to 60–100 tasks for confirmatory phase, see Section 4).
- **Attempt Budget:** Maximum 4 check calls per run (1st attempt + up to 3 repairs). During interactive checks, the solver only sees compiler errors or the first failing *visible* case; *hidden* cases are held out for final grading only.

---

## 3. Metrics & Definitions (Fixed Before Runs)

1. **Primary Binary Outcome ($Y_{m,t,l,k} \in \{0,1\}$):** `1` iff the submission compiles cleanly and passes **100% of visible AND hidden test cases** within timeout and with exit code `0`.
   - Reported at check #1 (`first_pass`) and final check (`within_budget_pass`).
2. **Secondary Outcomes:**
   - **Compile rate:** fraction of runs compiling without errors on check #1.
   - **Visible-to-hidden generalization gap:** fraction passing all visible cases but failing at least one hidden case (`hidden_fail`).
   - **Partial credit:** mean fraction of total (visible + hidden) cases passed per run (`0` if compile fails).
   - **Answer tokens:** tokens of submitted source files (excluding harness manifests `siq.toml` / `go.mod`).
   - **Tokens-to-green (TTG):** total input + output tokens across all runs of a language (including failures and Siqod's `spec/core.md` + `siqod_topic_index.txt`) divided by the number of solved runs; paired log-ratio on tasks solved by both languages.

---

## 4. Statistical Analysis Plan & Power Analysis

The statistical tests are implemented in `scorer.py` (stdlib-only, deterministic seed). With replicates, a task enters a paired comparison with its pass rate over the runs, and McNemar is not computed:

1. **Per-language confidence intervals:** Wilson 95% intervals for binary pass rates.
2. **Paired language comparisons (Siqod vs. Rust; Siqod vs. Go):**
   - **Exact two-sided McNemar test** on paired outcomes $(Y_{\text{siqod}}, Y_{\text{other}})$ for single-sample runs, and **task-clustered bootstrap** (10,000 resamples over tasks, fixed seed `20261222`) for multi-sample runs ($K=3$ replicates per task are NOT treated as independent observations).
   - **Multiple-testing correction:** Holm-Bonferroni across the 2 primary pairwise comparisons against Siqod ($\alpha = 0.05$; strictest threshold $\alpha/2 = 0.025$).
3. **Power analysis (exact two-sided McNemar at $\alpha_{\text{Holm}} = 0.025$, 80% power):**
   - With **$N = 20$ paired tasks** (this initial suite):
     - At discordance rate $d = 0.20$ (4 discordant tasks on average), minimum detectable difference is large (~35–40 percentage points); power to detect a 10–15 pp difference is $< 15\%$.
     - **Implication:** The 20-task initial suite is a **pilot / calibration benchmark** designed to validate the protocol, measure variance and discordance, detect catastrophic regressions, and estimate effect sizes. It is **underpowered** for claiming small (5–15 pp) superiority differences.
   - For a **confirmatory claim** at 80% power ($\alpha_{\text{Holm}} = 0.025$, discordance $d = 0.20$):
     - Detecting a **20 pp** difference requires ~43 paired tasks.
     - Detecting a **15 pp** difference requires ~85 paired tasks.
     - Detecting a **10 pp** difference requires ~200 paired tasks.
     - Claiming **non-inferiority / equivalence** within a $\pm 5$ pp margin requires a pre-specified TOST margin and ~300–500 paired tasks.

---

## 5. Blinding, Contamination & Stopping Rules

- **Strict kit separation:** Solvers receive only `model_kit/`. Access to the answer key (hidden tests or references) is audited and disqualifies the run (`violation`).
- **No post-hoc task editing:** Once model runs begin on a versioned snapshot of `ext_cmp/`, tasks, cases, prompts, and compiler versions are frozen. Any compiler or prompt change starts a new versioned run directory.
- **No peeking/stopping early:** All scheduled cells of a stage complete before hypothesis tests are interpreted.
- **Failure reporting:** Unsolved runs, timeouts, crashes, and infrastructure errors are logged and reported explicitly — never dropped silently.
