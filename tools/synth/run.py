"""Validate a single Siqod candidate solution against a task in tasks.jsonl.

Usage:
    python -I tools/synth/run.py <task_id> <solution_dir>
        [--tasks tools/synth/tasks.jsonl]
        [--siq bin/siq.exe]
        [--timeout 30]
        [--sim-runs 100]
        [--work-dir .work/tmp]

Outputs a single JSON line to stdout with gate outcomes, error codes, and timing.
Always cleans up its temporary package directory before exiting.
"""
import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import time
import uuid
from pathlib import Path

ERROR_CODE_RE = re.compile(r"\bE\d{4}\b")
WARN_CODE_RE = re.compile(r"\bW\d{4}\b")


def repo_root() -> Path:
    return Path(__file__).resolve().parent.parent.parent


def default_siq_path() -> Path:
    root = repo_root()
    exe = root / "bin" / ("siq.exe" if os.name == "nt" else "siq")
    return exe


def load_task(tasks_path: Path, task_id: str) -> dict:
    if not tasks_path.is_file():
        raise ValueError(f"tasks file not found: {tasks_path.name}")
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
            if obj["id"] == task_id:
                return obj
    raise KeyError(f"task id not found: {task_id}")


def run_cmd(cmd: list[str], cwd: Path, timeout: int) -> tuple[int, str, str, bool]:
    try:
        proc = subprocess.run(
            cmd,
            cwd=str(cwd),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            stdin=subprocess.DEVNULL,
        )
        return proc.returncode, proc.stdout, proc.stderr, False
    except subprocess.TimeoutExpired as exc:
        out = exc.stdout.decode("utf-8", "replace") if isinstance(exc.stdout, bytes) else (exc.stdout or "")
        err = exc.stderr.decode("utf-8", "replace") if isinstance(exc.stderr, bytes) else (exc.stderr or "")
        return -1, out, err, True


def parse_check_json(stdout: str, stderr: str) -> tuple[int, int, list[dict], list[str], list[str]]:
    errors = 0
    warnings = 0
    diagnostics: list[dict] = []
    err_codes: set[str] = set()
    warn_codes: set[str] = set()

    text = stdout.strip()
    if text:
        try:
            parsed = json.loads(text)
            if isinstance(parsed, list):
                for entry in parsed:
                    if not isinstance(entry, dict):
                        continue
                    errors += int(entry.get("errors", 0))
                    warnings += int(entry.get("warnings", 0))
                    for d in entry.get("diagnostics", []):
                        if isinstance(d, dict):
                            diagnostics.append(d)
                            code = str(d.get("code", ""))
                            sev = str(d.get("severity", ""))
                            if ERROR_CODE_RE.fullmatch(code):
                                err_codes.add(code)
                            elif WARN_CODE_RE.fullmatch(code):
                                warn_codes.add(code)
                            elif sev == "error" and code:
                                err_codes.add(code)
        except json.JSONDecodeError:
            pass

    for m in ERROR_CODE_RE.findall(stdout + "\n" + stderr):
        err_codes.add(m)
    for m in WARN_CODE_RE.findall(stdout + "\n" + stderr):
        warn_codes.add(m)

    return errors, warnings, diagnostics, sorted(err_codes), sorted(warn_codes)


def parse_test_json(stdout: str) -> dict:
    text = stdout.strip()
    if not text:
        return {"passed": 0, "failed": 0, "tests": []}
    try:
        data = json.loads(text)
        if isinstance(data, dict):
            return data
    except json.JSONDecodeError:
        pass
    return {"passed": 0, "failed": 1, "raw": text[:500]}


def generate_test_blocks(task: dict) -> tuple[str, bool]:
    """Convert task cases into Siqod test blocks. Returns (code, needs_sim_import)."""
    tid = task["id"]
    blocks: list[str] = []
    needs_sim = False
    for idx, case in enumerate(task.get("cases", []), start=1):
        cname = str(case.get("name", f"case_{idx}"))
        body = case.get("siq_assert")
        if not body:
            call = case.get("call")
            exp_siq = case.get("expected_siq")
            if call and exp_siq is not None:
                body = f"assert {call} == {exp_siq}"
            else:
                continue
        if "sim." in body:
            needs_sim = True
        lines: list[str] = []
        sim_reason = case.get("sim_reason")
        sim_attr = case.get("sim_attr")
        if sim_reason:
            lines.append(f"// {sim_reason}")
        if sim_attr:
            lines.append(f"@sim({sim_attr})")
        lines.append(f'test "{tid}_{cname}" {{')
        lines.append(body)
        lines.append("}")
        blocks.append("\n".join(lines))
    return "\n".join(blocks) + ("\n" if blocks else ""), needs_sim


def copy_solution_to_temp(solution_dir: Path, temp_pkg: Path, task_id: str) -> list[Path]:
    """Copy solution files into temp_pkg. Returns relative paths of copied .sq files."""
    temp_pkg.mkdir(parents=True, exist_ok=True)
    src_dst = temp_pkg / "src"
    src_dst.mkdir(parents=True, exist_ok=True)

    toml_src = solution_dir / "siq.toml"
    if toml_src.is_file():
        shutil.copy2(toml_src, temp_pkg / "siq.toml")
    else:
        pkg_name = re.sub(r"[^a-z0-9_]", "_", task_id.lower())
        if not pkg_name or not pkg_name[0].isalpha():
            pkg_name = "p_" + pkg_name
        (temp_pkg / "siq.toml").write_text(
            f'[package]\nname = "{pkg_name}"\nversion = "0.1.0"\nedition = "2027"\n',
            encoding="utf-8",
        )

    sq_files: list[Path] = []
    src_dir = solution_dir / "src"
    if src_dir.is_dir():
        for p in sorted(src_dir.rglob("*.sq")):
            rel = p.relative_to(solution_dir)
            dst = temp_pkg / rel
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(p, dst)
            sq_files.append(rel)
    else:
        # Support a flat directory containing main.sq
        flat_main = solution_dir / "main.sq"
        if flat_main.is_file():
            dst = src_dst / "main.sq"
            shutil.copy2(flat_main, dst)
            sq_files.append(Path("src/main.sq"))

    return sq_files


def validate_solution(
    task: dict,
    solution_dir: Path,
    siq_bin: Path,
    timeout: int,
    sim_runs: int,
    work_dir: Path,
) -> dict:
    t0 = time.monotonic()
    task_id = task["id"]
    result: dict = {
        "task_id": task_id,
        "passed": False,
        "gates": {
            "check": False,
            "fmt": False,
            "test": False,
            "test_sim": False,
        },
        "error_codes": [],
        "warning_codes": [],
        "diagnostics": [],
        "test_summary": None,
        "sim_summary": None,
        "duration_ms": 0,
        "error": None,
    }

    if not solution_dir.is_dir():
        result["error"] = "solution directory not found"
        result["duration_ms"] = int((time.monotonic() - t0) * 1000)
        return result

    work_dir.mkdir(parents=True, exist_ok=True)
    temp_pkg = work_dir / f"synth_{task_id}_{os.getpid()}_{uuid.uuid4().hex[:8]}"

    try:
        sq_files = copy_solution_to_temp(solution_dir, temp_pkg, task_id)
        if not sq_files:
            result["error"] = "no .sq source files found in solution directory"
            return result

        # Gate 1: fmt --check on unmodified solution files
        fmt_cmd = [str(siq_bin), "fmt", "--check"] + [str(p).replace("\\", "/") for p in sq_files]
        rc_fmt, out_fmt, err_fmt, to_fmt = run_cmd(fmt_cmd, temp_pkg, timeout)
        if to_fmt:
            result["error"] = "fmt timed out"
            return result
        result["gates"]["fmt"] = rc_fmt == 0

        # Gate 2: check --json on unmodified solution files
        chk_cmd = [str(siq_bin), "check", "--json"]
        rc_chk, out_chk, err_chk, to_chk = run_cmd(chk_cmd, temp_pkg, timeout)
        if to_chk:
            result["error"] = "check timed out"
            return result
        errs, warns, diags, ecodes, wcodes = parse_check_json(out_chk, err_chk)
        result["diagnostics"] = diags
        result["error_codes"] = ecodes
        result["warning_codes"] = wcodes
        sol_check_ok = (rc_chk == 0) and (errs == 0) and (warns == 0)

        if not sol_check_ok:
            result["gates"]["check"] = False
            if not ecodes and rc_chk != 0:
                result["error"] = (err_chk or out_chk).strip()[:300]
            return result

        # Inject task test cases into temp copy of src/main.sq
        test_code, needs_sim = generate_test_blocks(task)
        main_sq = temp_pkg / "src" / "main.sq"
        if main_sq.is_file() and test_code:
            orig_text = main_sq.read_text(encoding="utf-8")
            prefix = ""
            if needs_sim and "use std.sim" not in orig_text:
                prefix = "use std.sim\n"
            main_sq.write_text(prefix + orig_text.rstrip() + "\n" + test_code, encoding="utf-8")

            # Re-check with injected test harness to catch signature/type mismatches
            rc_hchk, out_hchk, err_hchk, to_hchk = run_cmd(chk_cmd, temp_pkg, timeout)
            if to_hchk:
                result["error"] = "harness check timed out"
                return result
            herrs, hwarns, hdiags, hecodes, hwcodes = parse_check_json(out_hchk, err_hchk)
            if rc_hchk != 0 or herrs > 0:
                result["gates"]["check"] = False
                result["diagnostics"] = hdiags
                result["error_codes"] = sorted(set(ecodes) | set(hecodes))
                result["warning_codes"] = sorted(set(wcodes) | set(hwcodes))
                if not hecodes:
                    result["error"] = (err_hchk or out_hchk).strip()[:300]
                return result

        result["gates"]["check"] = True

        # Gate 3: siq test --json
        tst_cmd = [str(siq_bin), "test", "--json"]
        rc_tst, out_tst, err_tst, to_tst = run_cmd(tst_cmd, temp_pkg, timeout)
        if to_tst:
            result["error"] = "test timed out"
            return result
        tst_data = parse_test_json(out_tst)
        tst_passed = int(tst_data.get("passed", 0))
        tst_failed = int(tst_data.get("failed", 0))
        result["test_summary"] = {"passed": tst_passed, "failed": tst_failed}
        if tst_failed > 0:
            failures = [t for t in tst_data.get("tests", []) if isinstance(t, dict) and not t.get("ok", True)]
            result["test_summary"]["failures"] = failures[:3]
        result["gates"]["test"] = (rc_tst == 0) and (tst_failed == 0) and (tst_passed > 0)

        # Gate 4: siq test --sim --sim-runs N --json
        sim_cmd = [str(siq_bin), "test", "--sim", "--sim-runs", str(sim_runs), "--json"]
        rc_sim, out_sim, err_sim, to_sim = run_cmd(sim_cmd, temp_pkg, timeout)
        if to_sim:
            result["error"] = "test --sim timed out"
            return result
        sim_data = parse_test_json(out_sim)
        sim_passed = int(sim_data.get("passed", 0))
        sim_failed = int(sim_data.get("failed", 0))
        sim_skipped = sum(
            1 for t in sim_data.get("tests", []) if isinstance(t, dict) and t.get("skipped")
        )
        result["sim_summary"] = {
            "passed": sim_passed,
            "failed": sim_failed,
            "skipped": sim_skipped,
        }
        if sim_failed > 0:
            sfailures = [t for t in sim_data.get("tests", []) if isinstance(t, dict) and not t.get("ok", True)]
            result["sim_summary"]["failures"] = sfailures[:3]
        result["gates"]["test_sim"] = (
            (rc_sim == 0) and (sim_failed == 0) and (sim_skipped == 0) and (sim_passed > 0)
        )

        result["passed"] = all(result["gates"].values())
        return result
    finally:
        shutil.rmtree(temp_pkg, ignore_errors=True)
        result["duration_ms"] = int((time.monotonic() - t0) * 1000)


def main(argv: list[str] | None = None) -> int:
    root = repo_root()
    parser = argparse.ArgumentParser(description="Validate a Siqod candidate solution.")
    parser.add_argument("task_id", help="Task ID in tasks.jsonl")
    parser.add_argument("solution_dir", help="Path to candidate solution directory")
    parser.add_argument("--tasks", default=str(root / "tools" / "synth" / "tasks.jsonl"))
    parser.add_argument("--siq", default=str(default_siq_path()))
    parser.add_argument("--timeout", type=int, default=30)
    parser.add_argument("--sim-runs", type=int, default=100)
    parser.add_argument("--work-dir", default=str(root / ".work" / "tmp"))
    args = parser.parse_args(argv)

    try:
        task = load_task(Path(args.tasks), args.task_id)
    except (ValueError, KeyError) as exc:
        err_obj = {
            "task_id": args.task_id,
            "passed": False,
            "gates": {"check": False, "fmt": False, "test": False, "test_sim": False},
            "error_codes": [],
            "warning_codes": [],
            "diagnostics": [],
            "duration_ms": 0,
            "error": str(exc),
        }
        print(json.dumps(err_obj, ensure_ascii=False))
        return 2

    res = validate_solution(
        task=task,
        solution_dir=Path(args.solution_dir),
        siq_bin=Path(args.siq),
        timeout=args.timeout,
        sim_runs=args.sim_runs,
        work_dir=Path(args.work_dir),
    )
    print(json.dumps(res, ensure_ascii=False))
    return 0 if res["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
