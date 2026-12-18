# R7: AI-native program representation and decoding (audit, cross-check, plan)

Status: written 2026-12-13, revised the same day with the complete text (export; the first pass had a capture cut inside the source list, 54,877 characters against 64,678). Input: one private deep-research report (a Gemini run, about 89,000 characters of page text, kept outside the repository), judged here against primary sources and against our own measurements. The report is NOT a source of any figure in this repository: no acceptance step in `docs/tasks.md` uses a number of the report. Track name: this is track R7 of `docs/vision.md` (item 9.447); it is not the supply-chain report "R7" that older lines of `docs/tasks.md` mention.

Our data used: `docs/eval-run2.md` (run 2, one model, 120 tasks x 3 languages, registered), `docs/token-economy.md` (run 1, the census, the sheet), `docs/eval-statistics.md` (intervals and power). No model was called for this document; the primary sources were read through the web, mostly at abstract level (marked below).

## 1. Verdict in short

- The report is a competent literature map with a wrong diagnosis of Siqod. It says the excess cost of Siqod comes from repair turns and from effect-signature friction. Our data say the opposite: the language description in the prompt is 82 percent of the token gap to Python, repairs are 4 percent of Siqod's tokens, the gap would still be about 2.3 times with zero failures, and none of the 17 first-try failures of run 2 was an effect annotation.
- The report calls the first-try gap "slightly below" Python and Rust. Run 2 measured 85.8 percent against 99.2 and 97.5 (differences of -13.3 and -11.7 points, Holm p 0.0003 and 0.0013): not slight.
- Of 42 claims checked, 12 are wrong or misattributed, 29 hold (some only in part), 1 cannot be verified (first pass, without footnotes: 12, 24, 6). The numbers that carry the report's two headline recommendations are among the wrong ones (Section 3).
- What survives: measure before changing the language; keep braces and ASCII keywords; the decoding literature is real but applies only where logits are available (open-weight models we host), not to the hosted agents we evaluate; a prefix-completable front end is cheap to measure offline and should be measured first; the sheet should be shortened by wording, never by dropping what the failures show is missing.

## 2. What is established (primary sources, checked)

- Hallucination taxonomy of code generation (arXiv 2404.00971, v3): the shares quoted by the report (requirement conflicting 39.60, knowledge 34.90, code inconsistency 25.50 with undefined variables 16.91) are in the paper. They classify hallucinations in generated Python, not every failure, and say little about a language the model has not seen.
- Type-constrained decoding (Mundler et al., PLDI 2025, arXiv 2504.09246): compilation errors reduced by more than half on HumanEval and MBPP, synthesis, translation and repair, formalised on a simply typed language and extended to TypeScript. It needs the model's logits.
- Grammar masks: SynCode reports 96.07 percent fewer syntax errors (Python and Go). XGrammar reports "up to 100x" faster than earlier engines (a best case). llguidance is an Earley parser over a lazily built derivative lexer with fast-forward of forced tokens. A trie-automaton paper (arXiv 2608.12574, an arXiv preprint; the venue named by the report is not shown) reports 0.65 microseconds per step for large finite sets. GRID (arXiv 2607.11951, a single-author SQL paper) reports 3.6 to 6.7 microseconds per token with an incremental LALR(1) viable-prefix oracle and compares only with llguidance. CFGzip (EMNLP 2026) reports up to 75x in batched inference.
- Monitor-guided decoding (NeurIPS 2023, arXiv 2306.10763): static analysis at decode time improves compilation on Java completion; small models with it can beat larger ones.
- Edit formats: the Aider post on unified diffs measured GPT-4 Turbo on a 89-task refactoring "laziness" benchmark: 20 percent with SEARCH/REPLACE, 61 percent with unified diffs. The Aider code-in-JSON post found every tested model worse with code wrapped in JSON (four models; one was within noise). A February 2026 blog (16 models, 3 runs of 180 tasks, mutated React files) found the Codex-style patch format worst for nearly every model and line-hash anchors ("hashline") ahead of it in 14 of 16, about 15 points on average. One author, one harness, a blog.
- Repair with compiler output: RustAssistant (arXiv 2308.05177) fixes about 74 percent of Stack Overflow compile errors and 74.86 percent of Clippy findings against 31.50 percent for Clippy's own fix (2.4 times).
- Low-resource languages: Agnostics (arXiv 2508.04865) uses GRPO with execution rewards; a plain "answer in language L" prefix is enough above about 5 percent baseline pass rate, a pitfall-bearing prefix is used when the baseline is near zero (distilled by a larger model for OCaml and Fortran, hand-written for R). MultiPL-T (arXiv 2308.09895) translates and test-validates. Fine-tuning very large models on little data can hurt (arXiv 2501.19085, the title the report gives is invented).
- Language and tokens in agents (arXiv 2607.22807, "The Best Programming Language for Tokenmaxxing", five models): cost varies by language after controlling difficulty; OCaml shows more bug-fix and revert spans for the open-weight models, much less for the two frontier models, which the report left out.
- Edits and evaluation: EvalPlus tests are 80x (HumanEval+) and cut pass@k by 19.3 to 28.9 percent; HumanEvalNext lowers pass@1 on 10 models by 31.22 and 19.94 percent; METR (arXiv 2507.09089): developers expected 24 percent faster, believed 20 percent faster, were 19 percent slower; Unison 1.0 was released 2025-11-25.

## 3. What is wrong in the report

42 claims checked; rows marked (full text) changed in the second pass, when the numbered footnotes bound each claim to its page. V verified, W wrong or misattributed, U unverifiable here (with the reason). "Abstract" means only the abstract or a search summary was read; the paper body was read for the starred rows.

| # | Claim of the report | Verdict | Primary fact |
|---|---|---|---|
| 1 | Taxonomy 39.60 / 34.90 / 25.50 / 16.91 (2404.00971) | V | in the paper, scope is hallucination, not all failures |
| 2 | Type-constrained decoding halves compile errors (PLDI 2025) | V | abstract; needs logits |
| 3 | SynCode 96 percent fewer syntax errors | V | 96.07 percent, Python and Go |
| 4 | XGrammar up to 100x | V | abstract, best case |
| 5 | GRID 3.6 and 6.7 microseconds | V | abstract; SQL, one author, vs llguidance only |
| 6 | Byte trie 0.65 us, 219 req/s vs 7.5 | V (full text) | paper body: 0.65 us against 5.8 for XGrammar, 219.4 against 7.5 requests a second, enum caps (OpenAI 1,000, Gemini about 120, Anthropic about 200); the venue is not shown anywhere; the report's list title is invented (real: Trie Automata for Constrained Decoding over Large Finite Sets) |
| 7 | CFGzip 75x batched | V (full text) | abstract: up to 75x batched; body: about 75x against vanilla XGrammar2 at batch 8, up to 7.5x unbatched; the title in the report's list is invented |
| 8 | llguidance Earley, lazy derivatives, fast-forward | V (full text) | every number of the report's latency table is in the GRID paper (llguidance 14.9 us p50, GRID 3.6 and 6.7 us, compile times); the enum-compile figures belong to the trie paper |
| 9 | 20 percent (JSON) against 61 percent (udiff) for GPT-4 Turbo | W | 20 to 61 is SEARCH/REPLACE to udiff; GPT-4 Turbo is not in the JSON post |
| 10 | All tested 2024 models degraded with code in JSON | W | four models, one within noise; GPT-4 Turbo not tested |
| 11 | Aider supports 13 edit formats | W | the docs list 6 |
| 12 | Hashline "+5 points on Gemini 3 Flash" | W | the 5.0 points compare the author's technique with the vendor's best attempt; hashline against patch on that model is about +8 |
| 13 | Hashline matched or beat str_replace, patch worst | V* | 16 models, 14 of 16 over patch; str_replace result not isolated; single-author blog |
| 14 | RustAssistant gains come from primary plus related-note spans | W* | 74 and 74.86 percent are right; the paper never isolates note spans (the gain is from the localisation window and the change-log format) |
| 15 | EvalPlus raises failures by 8 to 32 points | W | abstract: 19.3 to 28.9 percent; "35x for MBPP+" U |
| 16 | HumanEvalNext 31.22 and 19.94 | V | averages over 10 models |
| 17 | o1-mini 96.2 to 76.2 on HumanEval Pro; Qwen figures | V / U | o1-mini in abstract; Qwen rows U |
| 18 | Cemri: 1,600+ traces, 7 frameworks | V | 41.8 and 36.9 percent U (abstract) |
| 19 | METR 20 percent perceived against 19 percent slower | V | abstract |
| 20 | 2607.22807 turn and token tables | V* | the paper exists; its real title differs; the tables are of v1, v2 differs (for example OCaml on Qwen: 6 turns, not 5); two frontier models omitted |
| 21 | Preregistered-McNemar standard, 2611.20419 (+9.2 [3.1, 15.4], 15/3, p 0.007, +10.8 on 120 dev) | W (changed reason) | every number is in the paper (+9.2 [3.1, 15.4], 15/3, exact McNemar 0.007, +10.8 on the 120 development problems, with frozen splits); but it is a recovery method for an expert-pruned 2-bit MoE model on one benchmark, not a methodology reference, and the title the report gives is invented (real: Reasoning Again with a Quarter of the Experts: Retry First, Then Train) |
| 22 | WoFT: 11.6 percent mean cross-entropy cut, 14.9 on C | V (full text) | body: 11.61 percent average at convergence, 14.90 on C, ten languages, one 3B model; the first pass read only the abstract |
| 23 | 2512.24635: compile-filtered patch refinement | V (mechanism) (full text) | it is DynaFix, a Java repair loop on execution traces; section 3.4 discards patches that fail to compile; no convergence claim; the title is invented |
| 24 | 2604.24712: delimiter and indentation perturbations hurt; structure beats scale | W (partly) | 2604.24712 says robustness is governed by prompt structure rather than model size (that part holds) but its syntax and formatting noise was the smallest effect; 2509.21499 says structural perturbations hurt more than semantic ones and never mentions delimiters; neither shows the report's delimiter and indentation claim |
| 25 | Verbose style rules reduce accuracy (2407.00456) | W* | 20 tasks, one 6.7B model: three of four enhanced prompts were lower, the detailed head prompt was higher (68.5 against 67.0); no support for a general rule. 24 types in 5 dimensions: V |
| 26 | 2509.21499 on reduced-token code | V | the title is invented (real: code-induced reasoning, fine-tuning study, not code generation robustness) |
| 27 | 2511.18782 prompt-only repair gains are modest | V | the title is invented; the abstract says so |
| 28 | Agnostics: GRPO, pitfall prefix, 5 percent | V* | a rule of thumb; the R prefix is hand-written, not distilled |
| 29 | MultiPL-T discards about 70 percent of prompts | V (full text) | the Agnostics paper, which the report's own footnote points to, says about 30 percent of prompts produce a working program and the rest are discarded; the figure is not in the MultiPL-T text |
| 30 | MultiPL-E: perplexity does not predict, type checking neither helps nor hurts | V (full text) | MultiPL-E body: no strong correlation between pass@1 and perplexity; static type checking neither helps nor hinders |
| 31 | 2501.19085 fine-tuning large models can hurt | V | title invented (real: "No Silver Bullet") |
| 32 | SWE-Bench Pro about 23 percent | W | the September 2025 v1 figure (GPT-5, 23.3); v2 reports up to about 44 |
| 33 | Dan Luu: array language 70 tokens against Clojure 109 | V | relayed from someone else's trivial tasks; the page warns against generalising |
| 34 | Python 109 / TypeScript 127 / Rust 152 tokens (Medium blog) | U | page returned 403 |
| 35 | tau-bench: 27 to 78 percent of successes hide violations | V | arXiv 2603.03116 (the OpenReview id of the report not checked) |
| 36 | Unison 1.0, November 2025 | V | |
| 37 | SPEAC typed holes; grammar prompting fails on UCLID5 | W (partly) (full text) | SPEAC puts holes in partial syntax trees and repairs by replacing the faulty node with a hole; "Hazel's typed holes" and a grammar-prompting failure on UCLID5 are not in the paper |
| 38 | LiveCodeBench temporal decay | W (partly) (full text) | the paper (Test of Time, ACL 2026) credits LiveCodeBench with a post-cutoff decay and shows the perturbed variant has none; the GPT-4 +2.81 points is a Wiki-QA number, not a LiveCodeBench one |
| 39 | SWE-agent ACI gains, lint gating | V (full text) | body: a linter in the edit function discards invalid edits; 18.0 with it against 15.0 without |
| 40 | MGD (NeurIPS 2023) | V | |
| 41 | 2609.00006 "Harness Engineering" exists | V | a source-code study of eleven harnesses; the report says it could not read it |
| 42 | The Stack: 64 GB Python against 1 GB OCaml | V (full text) | MultiPL-T paper: about 64 GB of Python against about 1 GB of OCaml after deduplication |

Pattern worth a rule: several real arXiv ids carry invented descriptive titles (rows 20, 26, 27 and 31), and others are cited for what the paper does not contain (rows 21, 23, 24). A citation that matches by number but not by title or content is a fabrication hazard even when the id exists. Statements labelled Fact in the report are often secondary summaries or blogs; its own Gap statements are honest (the controlled studies of diagnostic format, of sheet size and of KV-cache savings do not exist in its corpus), and its Inference and Opinion lines are marked and are treated here as hypotheses.

Reliability by section: 1 Executive summary, mixed (Facts partly misattributed, the Inference on cost is contradicted); 2 Failure taxonomies, good on numbers, weak on transfer (syntax is rare in mainstream languages; in our layout it is the top class); 3 Tokens, weak (blogs, one 403, one paper with changed tables); 4 Constrained decoding, good literature, no discussion of hosted models; 5 Edit formats, the two key numbers are misattributed, the direction (plain text beats code in JSON; anchors beat verbatim patches) is plausible; 6 Prompts and sheets, weakest (the report admits no controlled study; the style-guide claim is overread); 7 Evaluation method, sound principles, one reference wrong; 8 and 9 Recommendations, usable only after the cross-check below.

## 4. Cross-check with our data

| Report says | Our data | Result |
|---|---|---|
| Excess cost is repair turns plus the repeated sheet | Run 2: tokens to green Siqod/Python 2.43 [2.34, 2.54]; of the 1,883-token gap per unit the prompt is 1,544 (82 percent), longer source 179, lookups 123, feedback 36; repairs about 4 percent; still about 2.3 times with no failure. Run 1: 2.72; 20 to 23 percent of the harness total is the spec. | Half right (the sheet), half contradicted (repairs). Paid-in-repair-tokens ideas have about 127 tokens per unit of headroom. |
| Pass@1 "slightly below" | -13.3 and -11.7 points, real by the registered rule; 31/40 against 40/40 at first exposure. | Contradicted (size). |
| Semantic and specification errors, not syntax, dominate | 17 failures: 6 brace slips (a syntax class, 35 percent), 6 logic slips, 2 `mut` misuse, 3 library gaps; 11 of 17 trace to the sheet, the language or the diagnostics. | Contradicted for our layout; supported for the slips (6 of 17). |
| Effect-signature or `!alloc` friction is the likely first-try cost; audit `!alloc` | 0 of 17 failures are effects; entry-point effects are inferred; effect marks hardly occur in references (token census). | Not supported; drop the `!alloc` default experiment unless a future census shows it. |
| Keep braces, ASCII keywords, canonical formatting | Braces cost 1,049 tokens and layout saves 2,481 against Python (net 1,432 in our favour); keywords are one token each; but the unindented, blank-line-free canonical layout is the reproduction of the brace class (50 to 250 line functions, `else{ if` chains). | Supported for braces and keywords; the stored layout and the layout models write are different questions (P4 below). |
| Pitfall-first, shorter, cached sheet | Sheet is `spec/core.md`, 1,435 to 1,696 tokens by date and count (token-economy section on run 1; the census of 9.452 (a)); 472 tokens teach constructs the 120 programs did not use but the other 776 programs do; savings must come from wording; 11 of 17 failures are things the sheet lacks. Caching lowers price, not harness tokens. | Supported on tokens, in tension on first-try: shrinking and adding must be done together and measured together. |
| Serve stdlib signatures on demand over MCP | Three `siq api std.fs` calls cost about 4,850 tokens each (98 percent of lookup tokens); lookups are 6.5 percent of the gap. | Contradicted as built; supported only if one lookup is one symbol and small. |
| Patch or fix on every diagnostic | The missing-brace fix compiled and changed the meaning in 5 of 5 sources (passing 0 to 6 of 11-16 cases); E0405's fix turns by-value into in-out. | Contradicted: a patch must preserve meaning or be marked unsafe. |
| Hashline edits | `siq mcp` has no edit tool (check, fix, ctx, api, query, explain, topic, run, test, fmt, build); the harness takes whole files; repairs are 4 percent of tokens. | Low value on the measured tasks; unknown on large programs. |
| Type and effect constrained decoding for open-weight models | Needs logits; the evaluated agents are hosted. A missing `}` is a valid prefix until the end of the text, and the models closed at the end of the file, wrongly in meaning. Up to 6 brace + 3 library failures could be addressed, the 8 slips and `mut` cases not. | Unproven for us; an offline replay bounds it (item 9.470). |
| Multi-span diagnostics with witnesses | E0005 points at the outermost opener, a second E0100 at end of file; two units added two braces after the pair. Item 9.448 already lists every open delimiter. | Supported, already planned. |
| Preregister, McNemar, three splits | Done in `eval/PREREGISTRATION.md`; power table in `docs/eval-statistics.md`. | Already present. |

## 5. Recommendations that survive, ordered by expected gain

Gain is on first-try pass (FT) and on tokens to green (TTG) for the evaluated hosted agents, from our measurements, not from the report. Weeks are engineering weeks for one person. Items are in `docs/tasks.md` (links by number). A measurement "offline" calls no model.

### P1. Shorten the sheet by wording, and add what the failures show is missing, as one registered change
- What: build sheet variants (current; census-pruned wording; a pitfall-first ordering) under `eval/`, never editing `spec/core.md` here; the arms go into run 3 of 9.452 (c). Items 9.448 to 9.451 add lines (else if, `mut`, sort, names) and 9.452 (a) is the census.
- Why: 82 percent of the cost gap is the prompt; 11 of 17 failures are sheet or diagnostic gaps. Best case TTG from 2.4 to about 2.1 times at 400 tokens saved; FT up to about +8 points if the additions land.
- Cost: 1 week (variants and offline checks), a run for the arms. Risk: low for the build, medium for the effect (shorter sheets may lose first-try). Test: offline token counts and `spec_loss.py` first; arms need the maintainer go / budget. Mistake if: FT falls by more than the token saving buys (the registered rule decides), or a "pitfall" is a one-model slip.
- Item 9.477.

### P2. Written layout against stored layout (indentation tolerance)
- What: keep `siq fmt` canonical on disk, but test whether models write fewer brace slips when the sheet shows and allows an indented, blank-line layout that `siq fmt` normalises; offline first: the formatter must map every re-indented variant of the corpus to the same bytes and the extra source tokens must be counted.
- Why: BRACE is the largest first-try class (6 of 17, 5.0 points); the extra tokens of indentation are small (the token census puts removing indentation at about 6 percent of source tokens, about 26 tokens of a 428-token answer); a brace repair costs about 1,200 tokens. Expected FT +2 to +5 points if indentation helps, TTG about neutral.
- Cost: 0.5 week offline, a model arm in run 3. Risk: low (no language change; a sheet change). Mistake if: the models already ignore the layout hint and the effect is the else-if line of 9.448 alone; run the two arms apart.
- Item 9.473.

### P3. Fix precision before more fixes
- What: measure, for every diagnostic that carries a machine fix, how often applying it yields a program that compiles AND keeps the meaning (the five brace patches, the E0405 fix, the rest of the corpus mutants); mark or remove fixes that fail.
- Why: a wrong patch is worse than none (5 of 5 wrong for missing braces). Offline, 1 week, low risk. Extends 9.122 and 9.448 (b). Item 9.474.

### P4. Offline decoder readiness: total parser, prefix property, upper bound
- What: (a) replay the 17 first failures and the run-1 failures to count which a grammar mask, a name and type mask, or neither would have rejected (9.470); (b) prove the parser is total (never aborts, always a tree with error nodes, linear time) and measure the false rejections of prefixes (9.471, extends 9.205); (c) only then write the interface contract (9.472), with the decoder study parked in 9.140.
- Why: the decoding literature gains only where logits are available. The offline numbers decide whether 6 to 10 weeks of work are worth it before any is spent. Cost: 1 to 2 weeks offline. Risk: nil for the measurements. Mistake if: typed holes are added to the surface before a consumer exists (a permanent surface) or the interface exposes the checker's internals instead of a stable question: "is this byte string a viable prefix, what is allowed next".
- The decoder interface is a prefix property: accepted if and only if some completion type-checks (soundness); a false rejection is a bug, an over-acceptance only a missed mask. Needs: a lexer without whitespace-dependent state, EOF kept separate from an accepted prefix, an accepting-state query, and checkpoint and rollback. Siqod's block structure is brace-delimited and the lexer is token-based (the formatter works on tokens), which is the favourable case.

### P5. Bounded lookup instead of module dumps
- What: a one-symbol query of `siq api` returns a small bounded text; measure the size distribution per symbol and per module and set a cap (item 9.475, with 9.204's index and the `std.Char` lookup of 9.451).
- Why: lookups are 6.5 percent of the gap and one module dump is about 4,850 tokens. Cost 0.5 week, risk low.

### P6. Edit and patch tool for large programs
- What: measure how many tokens a minimal line-anchored patch would save over a whole-file rewrite on the repaired units and on the 30 large tasks; build a plain-text patch tool in `siq mcp` only above a threshold fixed before the measurement (item 9.476).
- Why: repair tokens are about 4 percent of Siqod's total on the 120 small tasks, so the expected TTG gain there is under 4 percent; large programs may differ. Cost 0.5 week to measure, 2 to 3 to build. Mistake if: the harness of the commercial models prefers its own str_replace; keep the whole-file path.

### P7. Repair-format replay and post-training: later, with the maintainer
- Replay the 17 first sources with different diagnostic formats (item 9.478, needs go). A verified-corpus post-training pipeline (MultiPL-T style, execution-reward RL) is the one route that changes first-try for a language no model has seen; it needs compute and a budget (item 9.479, parked, extends 9.140). Risk: overfitting to short tasks.

### Rejected or deferred on purpose
- AST-hash symbol index and content-addressed storage: our files stay text; no consumer asks for it; revisit only if a refactoring task needs exact call-site lookup.
- Making `!alloc` ambient: no failure traces to it; it would also weaken "no hidden behaviour".
- Symbolic or layout-based syntax for token economy: the census shows braces are not the cost (net saving over Python) and keywords are single tokens.
- Streaming mid-generation `check --partial` aborts for closed APIs: depends on P4 results and on vendor streaming terms; not before.

## 6. What could make the plan a mistake

- All efficacy figures come from one model and 120 tasks (run 2) and one earlier run; the Gemini half of run 2 is pending and must be read before any item moves from "plan" to "default".
- Sheet shortening may trade tokens for first-try; the registered rule (first-try endpoint first, tokens second) decides, never the token count alone.
- A decoder that over-rejects lowers pass@1; the false-rejection count must be zero on the corpus before any use.
- A total, incremental parser is infrastructure for a consumer that may not exist; build only the test and the contract until 9.140 opens.
- Tooling effects measured on the small tasks (4 percent repairs) may not carry to large programs; say which set each result is from.

## 7. Offline measurements first (no model), and what needs the maintainer

Offline now: 9.470 (failure to mechanism), 9.471 (total parser and prefix tests), 9.473 (offline half), 9.474 (fix precision), 9.475 (lookup size), 9.476 (patch potential), 9.477 (variants and counts). Need maintainer go / budget: the model arms of 9.473 and 9.477 (inside run 3 of 9.452 (c)), 9.478, the decoder study (9.140), 9.479.

## 8. What the full text added (second pass)

What the capture lacked: the 85 numbered footnotes binding each claim to a page, the complete source list (87 distinct URLs against 52; 35 entries were cut or hand-replaced by two bracketed notes), and the tail of the report. The body, tables and recommendations are the same text.

Verdict changes: 13 rows moved or were reworded; U to V for rows 29, 30, 39, 42 (read in the paper body; the first pass saw abstracts), W to V for rows 22 and 23, row 21 stays W for a different reason (the numbers are real, the paper is no methodology reference), rows 37 and 38 U to W, row 34 stays U (the Medium page refuses automated access and no other source has the three counts). Three bindings are wrong in the report itself: the Aider percentages (20 against 61) sit on the unified-diff page, not on the code-in-JSON one; the EvalPlus "8 to 32 points" is faithful to the secondary page the report cites while the paper abstract says 19.3 to 28.9 percent; the tau-bench figure of row 35 is cited with the URL of a different paper (the sub-10B agent study), while the figure is in arXiv 2603.03116.

Titles: real ids with invented or wrong titles in the report's source list now number sixteen, not four: 2607.22807, 2608.12574, 2605.29986, 2607.11951, 2503.05860 (partly), 2512.24635, 2511.18782, 2604.24712, 2509.21499, 2503.13423 (real: SuperBPE), 2611.20419, 2501.19085, 2508.04865, 2407.00456, 2510.23068, 2609.12708; and the LiveCodeBench entry points to a conference poster of another paper. No id was found not to exist. The rule of section 3 stands and is stronger: never accept a citation by number.

Sweep: 87 URLs (status only), no 404; the 403 and 429 answers are hosts that refuse automated clients (ResearchGate, OpenReview, a skills site, a Medium page), and two hosts gave no answer (a conference proceedings server refused the connection, an old Hacker News item). Plan items 9.470 to 9.479: no acceptance, premise or number changed (no acceptance step used a figure of the report); the header counts of the block in `docs/tasks.md` were updated.
