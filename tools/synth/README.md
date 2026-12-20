# Siqod Synthetic Data Pipeline (`tools/synth/`)

Compiler-verified synthetic program generation and dataset formatting for Siqod: generate candidates, filter through compiler and deterministic simulation gates, retain passing programs in `verified.jsonl`, and retain failed-then-repaired attempts with diagnostics in `repair_pairs.jsonl`.

## Files and Schema

- `tools/synth/tasks.jsonl`: 320 original Siqod programming tasks across 12 domains (`text`, `numbers`, `collections`, `types`, `errors`, `effects`, `cli`, `formats`, `date`, `regex`, `concurrency`, `statemachine`). Each line is a JSON object:
  - `id`: unique task identifier (e.g. `syn_001`)
  - `domain`: domain tag
  - `prompt`: 2–5 sentence English problem description
  - `signature`: required public type and function signatures
  - `cases`: 3–8 test cases (`name`, `input`, `expected`, `siq_assert`, optional `sim_attr` / `sim_reason`)
- `tools/synth/heldout.txt`: 36 task IDs (11.25%, 3 per domain) excluded from all published dataset outputs.
- `corpus/synth/verified.jsonl`: compiler-verified solutions for non-heldout tasks:
  - `task_id`, `domain`, `prompt`, `signature`, `cases`
  - `solution`: map of relative package paths (`siq.toml`, `src/main.sq`, ...) to file contents
  - `gates`: `{"check": true, "fmt": true, "test": true, "test_sim": true}`
  - `first_try_pass`: boolean measured on the first `run.py` invocation before any repair
  - `attempts`: number of rounds taken to pass (1–3)
  - `compiler`: `{"version": "...", "sha256": "..."}`
- `corpus/synth/repair_pairs.jsonl`: failed-attempt to passing-solution repair pairs for non-heldout tasks:
  - `task_id`, `domain`, `prompt`, `signature`, `round`, `rounds`
  - `broken_code`: failing attempt package files
  - `diagnostics`: compiler diagnostics from `siq check --json`
  - `error_codes`: extracted `Exxxx` diagnostic codes
  - `failed_gates`: list of gates that failed on this round
  - `fixed_code`: final passing solution package files
  - `compiler`: compiler version and binary SHA-256

## Usage

All scripts use the Python 3 standard library only and run with `python -I`:

```sh
# Validate one candidate solution directory (outputs a single JSON line)
python -I tools/synth/run.py syn_001 corpus/synth/solutions/syn_001

# Build corpus/synth/verified.jsonl and corpus/synth/repair_pairs.jsonl
python -I tools/synth/build_dataset.py

# Re-run all 4 compiler gates on every solution while building
python -I tools/synth/build_dataset.py --revalidate

# Run the pipeline self-test
python -I tools/synth/selftest.py
```

`run.py` builds an isolated temporary package under `.work/tmp`, runs `siq fmt --check`, `siq check --json`, `siq test --json`, and `siq test --sim --json` (which blocks real filesystem, network, environment, and process access), enforces a per-command timeout, and deletes the temporary package on exit.

## Leakage Prevention

`tools/synth/heldout.txt` lists 36 stratified task IDs (3 per domain). `build_dataset.py` skips any solution or attempt matching `heldout.txt` and asserts after writing both `verified.jsonl` and `repair_pairs.jsonl` that zero heldout IDs appear in either file. None of the tasks copy prompts or solutions from `eval/`.

## License

Consistent with [corpus/COPYING.md](../../corpus/COPYING.md):

- The generated dataset content under `corpus/synth/` is dedicated to the public domain under the CC0 1.0 Universal Public Domain Dedication (`CC0-1.0`, https://creativecommons.org/publicdomain/zero/1.0/), subject to maintainer release decision.
- The pipeline tooling and task harness scripts under `tools/synth/` are not dedicated to the public domain; they remain under the repository license: `(Apache-2.0 WITH LLVM-exception) OR MIT`.

## Limitations

- Closed-weight commercial models cannot be fine-tuned directly on this corpus; the dataset is intended for open-weight models, LoRA/SFT experiments, retrieval/few-shot prompting, and future compiler/language builds.
- `run.py` validates solutions on the host interpreter and deterministic simulator (`siq test --sim`), not native cross-target builds or macOS hardware.
- Simulated fault injection (`fs.memory`, `net.fake`) is disabled via `@sim(clean)` only on deterministic fixture tests where random I/O errors are outside the task specification; fault-tolerant retry tasks and state-machine invariant tests run without `@sim(clean)`.
