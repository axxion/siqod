"""Build verified.jsonl and repair_pairs.jsonl from corpus/synth/solutions and attempts.

Usage:
    python -I tools/synth/build_dataset.py
        [--tasks tools/synth/tasks.jsonl]
        [--heldout tools/synth/heldout.txt]
        [--solutions corpus/synth/solutions]
        [--attempts corpus/synth/attempts]
        [--out-dir corpus/synth]
        [--siq bin/siq.exe]
        [--revalidate]
"""
import argparse
import hashlib
import json
import os
import subprocess
import sys
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

import run as synth_run  # noqa: E402


def repo_root() -> Path:
    return SCRIPT_DIR.parent.parent


def load_tasks_map(tasks_path: Path) -> dict[str, dict]:
    tasks: dict[str, dict] = {}
    with tasks_path.open("r", encoding="utf-8") as f:
        for lineno, raw in enumerate(f, start=1):
            line = raw.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError as exc:
                raise ValueError(f"malformed JSON at line {lineno}: {exc.msg}") from exc
            if not isinstance(obj, dict) or "id" not in obj:
                raise ValueError(f"invalid task object at line {lineno}")
            tasks[obj["id"]] = obj
    return tasks


def load_heldout(heldout_path: Path) -> set[str]:
    ids: set[str] = set()
    if not heldout_path.is_file():
        return ids
    with heldout_path.open("r", encoding="utf-8") as f:
        for raw in f:
            tid = raw.strip()
            if tid and not tid.startswith("#"):
                ids.add(tid)
    return ids


def compiler_info(siq_bin: Path) -> dict[str, str]:
    version = "unknown"
    try:
        proc = subprocess.run(
            [str(siq_bin), "--version"],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=10,
            stdin=subprocess.DEVNULL,
        )
        if proc.returncode == 0:
            lines = [ln.strip() for ln in proc.stdout.splitlines() if ln.strip()]
            if lines:
                version = lines[0]
    except OSError:
        pass

    digest = "unknown"
    if siq_bin.is_file():
        h = hashlib.sha256()
        with siq_bin.open("rb") as f:
            for chunk in iter(lambda: f.read(65536), b""):
                h.update(chunk)
        digest = h.hexdigest()

    return {"version": version, "sha256": digest}


def read_package_files(pkg_dir: Path) -> dict[str, str]:
    files: dict[str, str] = {}
    toml_p = pkg_dir / "siq.toml"
    if toml_p.is_file():
        files["siq.toml"] = toml_p.read_text(encoding="utf-8")
    src_dir = pkg_dir / "src"
    if src_dir.is_dir():
        for p in sorted(src_dir.rglob("*.sq")):
            rel = p.relative_to(pkg_dir).as_posix()
            files[rel] = p.read_text(encoding="utf-8")
    elif (pkg_dir / "main.sq").is_file():
        files["src/main.sq"] = (pkg_dir / "main.sq").read_text(encoding="utf-8")
    return files


def verify_no_heldout_leak(jsonl_path: Path, heldout: set[str]) -> int:
    count = 0
    if not jsonl_path.is_file():
        return 0
    with jsonl_path.open("r", encoding="utf-8") as f:
        for lineno, raw in enumerate(f, start=1):
            line = raw.strip()
            if not line:
                continue
            obj = json.loads(line)
            tid = obj.get("task_id")
            if tid in heldout:
                raise AssertionError(
                    f"heldout leakage detected: {tid} in {jsonl_path.name} line {lineno}"
                )
            count += 1
    return count


def build_datasets(
    tasks_path: Path,
    heldout_path: Path,
    solutions_dir: Path,
    attempts_dir: Path,
    out_dir: Path,
    siq_bin: Path,
    revalidate: bool = False,
    work_dir: Path | None = None,
) -> dict:
    tasks = load_tasks_map(tasks_path)
    heldout = load_heldout(heldout_path)
    comp = compiler_info(siq_bin)
    wdir = work_dir or (repo_root() / ".work" / "tmp")

    out_dir.mkdir(parents=True, exist_ok=True)
    verified_path = out_dir / "verified.jsonl"
    repair_path = out_dir / "repair_pairs.jsonl"

    verified_rows: list[dict] = []
    repair_rows: list[dict] = []
    skipped_heldout = 0
    skipped_failed = 0

    if solutions_dir.is_dir():
        for sol_dir in sorted(p for p in solutions_dir.iterdir() if p.is_dir()):
            tid = sol_dir.name
            if tid in heldout:
                skipped_heldout += 1
                continue
            if tid not in tasks:
                continue
            task = tasks[tid]

            meta_path = sol_dir / "meta.json"
            meta: dict | None = None
            if meta_path.is_file() and not revalidate:
                meta = json.loads(meta_path.read_text(encoding="utf-8"))
            else:
                res = synth_run.validate_solution(
                    task=task,
                    solution_dir=sol_dir,
                    siq_bin=siq_bin,
                    timeout=30,
                    sim_runs=100,
                    work_dir=wdir,
                )
                prev_meta = {}
                if meta_path.is_file():
                    prev_meta = json.loads(meta_path.read_text(encoding="utf-8"))
                meta = {
                    "task_id": tid,
                    "passed": res["passed"],
                    "gates": res["gates"],
                    "first_try_pass": prev_meta.get("first_try_pass", res["passed"]),
                    "attempts": prev_meta.get("attempts", 1),
                    "error_codes": res["error_codes"],
                }

            if not meta.get("passed"):
                skipped_failed += 1
                continue

            sol_files = read_package_files(sol_dir)
            if not sol_files:
                continue

            verified_rows.append(
                {
                    "task_id": tid,
                    "domain": task["domain"],
                    "prompt": task["prompt"],
                    "signature": task["signature"],
                    "cases": [
                        {"name": c.get("name", ""), "input": c.get("input", ""), "expected": c.get("expected", "")}
                        for c in task.get("cases", [])
                    ],
                    "solution": sol_files,
                    "gates": meta["gates"],
                    "first_try_pass": bool(meta.get("first_try_pass", False)),
                    "attempts": int(meta.get("attempts", 1)),
                    "compiler": comp,
                }
            )

            # Collect repair pairs from attempts/<tid>/round_*
            att_task_dir = attempts_dir / tid
            if att_task_dir.is_dir():
                round_dirs = sorted(
                    p for p in att_task_dir.iterdir() if p.is_dir() and p.name.startswith("round_")
                )
                total_rounds = int(meta.get("attempts", len(round_dirs) + 1))
                for rdir in round_dirs:
                    res_p = rdir / "result.json"
                    if not res_p.is_file():
                        continue
                    rres = json.loads(res_p.read_text(encoding="utf-8"))
                    if rres.get("passed"):
                        continue
                    broken_files = read_package_files(rdir)
                    if not broken_files:
                        continue
                    try:
                        round_num = int(rdir.name.split("_", 1)[1])
                    except ValueError:
                        round_num = 1
                    gates_dict = rres.get("gates", {})
                    failed_gates = sorted(k for k, v in gates_dict.items() if not v)
                    repair_rows.append(
                        {
                            "task_id": tid,
                            "domain": task["domain"],
                            "prompt": task["prompt"],
                            "signature": task["signature"],
                            "round": round_num,
                            "rounds": total_rounds,
                            "broken_code": broken_files,
                            "diagnostics": rres.get("diagnostics", []),
                            "error_codes": rres.get("error_codes", []),
                            "failed_gates": failed_gates,
                            "fixed_code": sol_files,
                            "compiler": comp,
                        }
                    )

    with verified_path.open("w", encoding="utf-8", newline="\n") as f:
        for row in verified_rows:
            f.write(json.dumps(row, ensure_ascii=False) + "\n")

    with repair_path.open("w", encoding="utf-8", newline="\n") as f:
        for row in repair_rows:
            f.write(json.dumps(row, ensure_ascii=False) + "\n")

    # Enforce heldout non-leakage on both output files
    v_count = verify_no_heldout_leak(verified_path, heldout)
    r_count = verify_no_heldout_leak(repair_path, heldout)

    return {
        "verified": v_count,
        "repair_pairs": r_count,
        "skipped_heldout": skipped_heldout,
        "skipped_failed": skipped_failed,
        "heldout_total": len(heldout),
        "compiler": comp,
    }


def main(argv: list[str] | None = None) -> int:
    root = repo_root()
    parser = argparse.ArgumentParser(description="Build verified and repair datasets.")
    parser.add_argument("--tasks", default=str(root / "tools" / "synth" / "tasks.jsonl"))
    parser.add_argument("--heldout", default=str(root / "tools" / "synth" / "heldout.txt"))
    parser.add_argument("--solutions", default=str(root / "corpus" / "synth" / "solutions"))
    parser.add_argument("--attempts", default=str(root / "corpus" / "synth" / "attempts"))
    parser.add_argument("--out-dir", default=str(root / "corpus" / "synth"))
    parser.add_argument("--siq", default=str(synth_run.default_siq_path()))
    parser.add_argument("--revalidate", action="store_true")
    parser.add_argument("--work-dir", default=str(root / ".work" / "tmp"))
    args = parser.parse_args(argv)

    summary = build_datasets(
        tasks_path=Path(args.tasks),
        heldout_path=Path(args.heldout),
        solutions_dir=Path(args.solutions),
        attempts_dir=Path(args.attempts),
        out_dir=Path(args.out_dir),
        siq_bin=Path(args.siq),
        revalidate=args.revalidate,
        work_dir=Path(args.work_dir),
    )
    print(json.dumps(summary, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    sys.exit(main())
