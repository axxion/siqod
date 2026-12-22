# Fairness Design & Reference-Text Asymmetry (Siqod vs Rust vs Go)

This document defines the fairness rules and explicitly documents the unavoidable reference-material asymmetry for the three-language external comparison in `bench/gen/eval61/ext_cmp/`. The answer key (`answer_key/`: hidden cases, reference and faulty solutions) is kept outside the repository.

## 1. The Core Asymmetry

- **Siqod** is a new language that does **not** exist in any model's pretraining corpus. Without a language specification, a model cannot know Siqod's syntax, types, effects, or standard library.
  - Therefore, every Siqod solver prompt includes:
    1. `spec/core.md` (4,400 bytes, ~1,286 tokens in `cl100k_base` / ~1,150 regex tokens).
    2. `model_kit/siqod_topic_index.txt` (3,371 bytes, 119 lines: the output of `siq topic list`).
    - Combined baseline reference text: **7,771 bytes**.
  - Optional on-demand documentation lookups (`siq topic <name>`, `siq api std.<name>`, `siq explain <code>`), if permitted by the run configuration, are logged and counted in `read_tokens`.
- **Rust** and **Go** are mature languages heavily represented in every modern LLM's pretraining corpus.
  - Therefore, Rust and Go solver prompts include **0 bytes** of language reference text.

## 2. Why We Do NOT Pad Rust/Go With Equivalent Reference Text

Giving Rust and Go an artificial 7.8 KB cheatsheet would not equalize prior exposure — models already have billions of tokens of Rust and Go in weights — and would only add prompt noise or act as task-specific hinting. Conversely, withholding `spec/core.md` from Siqod would measure "can a model guess an unseen syntax from zero examples?" rather than "how well do models write Siqod once given its concise core reference?"

Instead, we handle the asymmetry transparently through **dual reporting**:
1. **Answer tokens (spec excluded)**: tokens written by the model in the submitted source files.
2. **Total tokens-to-green (spec included)**: all input tokens (including `spec/core.md` + `siqod_topic_index.txt` + any topic/API lookups + compiler feedback) and all output tokens across attempts, divided by solved tasks (failures included in the numerator).
3. **Explicit bias statement**:
   - *Against Siqod*: models have zero pretraining exposure to Siqod, so Siqod's pass rate is a lower bound relative to a future model trained on Siqod.
   - *Potentially favoring Siqod*: Siqod's syntax and diagnostics were iteratively refined using LLM feedback (items 6.1g–6.1o); this design-loop familiarity with the same model families must be stated alongside every result and tested across **multiple independent model families**.

## 3. Symmetric Controls Across All Three Languages

Every other experimental factor is strictly identical across Siqod, Rust, and Go:
1. **Identical language-neutral task descriptions**: `model_kit/tasks/<ID>/task.md` contains zero language names or language-specific APIs (reviewed by hand; the kit has no automated leakage check).
2. **Identical I/O contract**: UTF-8 `stdin` to EOF -> exact deterministic UTF-8 `stdout`, exit code `0`, standard library only, no network/filesystem side effects.
3. **Identical visible vs. hidden test split**:
   - Models see only `model_kit/tasks/<ID>/visible_cases.json` (2 cases per task).
   - Final grading evaluates both visible cases and `answer_key/hidden_cases/<ID>/hidden_cases.json` (2–4 hidden edge/stress cases per task).
4. **Identical multi-module requirement**: Tasks `13`–`20` (8 of 20 tasks) require splitting the solution into the same 2–3 named logical modules using each language's idiomatic multi-file layout (`src/*.sq`, `mod <name>;`, `package main` files). Boilerplate manifests (`siq.toml`, `go.mod`) are supplied by the harness and excluded from source byte/token counts.
5. **Identical compiler-feedback budget**: Same maximum check attempts (e.g., 1st try + up to 3 repairs), same per-case timeout, same message truncation budget.
6. **Fresh isolated sessions**: One fresh model session per `(task, language, model, sample)` with no memory of prior runs and strict workspace isolation (no access to `answer_key/` or repository files).
7. **OS parity for runtime benchmarking**: On Windows hosts where Go executes in WSL Ubuntu, compile/pass correctness is OS-independent, while wall-clock / CPU / memory comparisons MUST be run on a single OS (Linux/WSL for all three languages, building Siqod with `--target linux` and Rust with native Linux `rustc`).
