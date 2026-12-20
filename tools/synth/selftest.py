"""Self-test for the synthetic data pipeline (run.py and build_dataset.py).

Verifies:
1. A known-good solution passes check, fmt --check, test, and test --sim.
2. A known-broken solution fails and reports its compiler error code (Exxxx).
3. Heldout task IDs are excluded from verified.jsonl and repair_pairs.jsonl.
4. Malformed JSON in tasks.jsonl is rejected cleanly with exit code 2 and an error field.
5. Repair pairs are emitted when a failed attempt precedes a passing solution.
"""
import json
import os
import shutil
import subprocess
import sys
import uuid
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
REPO_ROOT = SCRIPT_DIR.parent.parent


def run_py(script: str, args: list[str]) -> subprocess.CompletedProcess:
    cmd = [sys.executable, "-I", str(SCRIPT_DIR / script)] + args
    return subprocess.run(
        cmd,
        cwd=str(REPO_ROOT),
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        timeout=60,
        stdin=subprocess.DEVNULL,
    )


def main() -> int:
    work_base = REPO_ROOT / ".work" / "tmp" / f"selftest_{os.getpid()}_{uuid.uuid4().hex[:8]}"
    work_base.mkdir(parents=True, exist_ok=True)
    try:
        # Prepare a tiny synthetic tasks.jsonl with 2 tasks (one normal, one heldout)
        tasks_file = work_base / "tasks.jsonl"
        t_good = {
            "id": "st_001",
            "domain": "numbers",
            "prompt": "Double an integer. Return x * 2.",
            "signature": "pub fn dbl(x:Int)->Int",
            "cases": [
                {"name": "zero", "input": "0", "expected": "0", "siq_assert": "assert dbl(0) == 0"},
                {"name": "pos", "input": "7", "expected": "14", "siq_assert": "assert dbl(7) == 14"},
                {"name": "neg", "input": "-3", "expected": "-6", "siq_assert": "assert dbl(-3) == -6"},
            ],
        }
        t_held = {
            "id": "st_002",
            "domain": "numbers",
            "prompt": "Triple an integer. Return x * 3.",
            "signature": "pub fn trp(x:Int)->Int",
            "cases": [
                {"name": "pos", "input": "4", "expected": "12", "siq_assert": "assert trp(4) == 12"},
                {"name": "zero", "input": "0", "expected": "0", "siq_assert": "assert trp(0) == 0"},
                {"name": "neg", "input": "-2", "expected": "-6", "siq_assert": "assert trp(-2) == -6"},
            ],
        }
        tasks_file.write_text(
            json.dumps(t_good) + "\n" + json.dumps(t_held) + "\n",
            encoding="utf-8",
        )

        # 1. Known-good solution
        good_dir = work_base / "solutions" / "st_001"
        (good_dir / "src").mkdir(parents=True, exist_ok=True)
        (good_dir / "siq.toml").write_text(
            '[package]\nname = "st_001"\nversion = "0.1.0"\nedition = "2027"\n',
            encoding="utf-8",
        )
        (good_dir / "src" / "main.sq").write_text(
            "pub fn dbl(x:Int)->Int{\nx*2\n}\n",
            encoding="utf-8",
            newline="\n",
        )

        p1 = run_py("run.py", ["st_001", str(good_dir), "--tasks", str(tasks_file), "--sim-runs", "10", "--work-dir", str(work_base / "tmp")])
        assert p1.returncode == 0, f"expected good solution to pass, got rc={p1.returncode}, out={p1.stdout}, err={p1.stderr}"
        r1 = json.loads(p1.stdout.strip())
        assert r1["passed"] is True, f"expected passed=True: {r1}"
        assert r1["gates"] == {"check": True, "fmt": True, "test": True, "test_sim": True}, f"unexpected gates: {r1}"
        assert r1["error_codes"] == [], f"unexpected error_codes: {r1}"
        print("[PASS] 1. Known-good solution passed all 4 gates")

        # 2. Known-broken solution (type mismatch -> E04xx)
        bad_dir = work_base / "attempts" / "st_001" / "round_1"
        (bad_dir / "src").mkdir(parents=True, exist_ok=True)
        (bad_dir / "siq.toml").write_text(
            '[package]\nname = "st_001"\nversion = "0.1.0"\nedition = "2027"\n',
            encoding="utf-8",
        )
        (bad_dir / "src" / "main.sq").write_text(
            'pub fn dbl(x:Int)->Int{\n"not an int"\n}\n',
            encoding="utf-8",
            newline="\n",
        )

        p2 = run_py("run.py", ["st_001", str(bad_dir), "--tasks", str(tasks_file), "--sim-runs", "10", "--work-dir", str(work_base / "tmp")])
        assert p2.returncode == 1, f"expected broken solution to fail with rc=1, got rc={p2.returncode}"
        r2 = json.loads(p2.stdout.strip())
        assert r2["passed"] is False, f"expected passed=False: {r2}"
        assert r2["gates"]["check"] is False, f"expected check=False: {r2}"
        assert len(r2["error_codes"]) >= 1 and r2["error_codes"][0].startswith("E"), f"expected Exxxx error code: {r2}"
        (bad_dir / "result.json").write_text(json.dumps(r2, indent=2), encoding="utf-8")
        print(f"[PASS] 2. Known-broken solution failed with codes {r2['error_codes']}")

        # 3. Heldout exclusion & repair pair generation in build_dataset.py
        (good_dir / "meta.json").write_text(
            json.dumps({
                "task_id": "st_001",
                "passed": True,
                "gates": r1["gates"],
                "first_try_pass": False,
                "attempts": 2,
                "error_codes": [],
            }),
            encoding="utf-8",
        )
        held_dir = work_base / "solutions" / "st_002"
        (held_dir / "src").mkdir(parents=True, exist_ok=True)
        (held_dir / "siq.toml").write_text(
            '[package]\nname = "st_002"\nversion = "0.1.0"\nedition = "2027"\n',
            encoding="utf-8",
        )
        (held_dir / "src" / "main.sq").write_text(
            "pub fn trp(x:Int)->Int{\nx*3\n}\n",
            encoding="utf-8",
            newline="\n",
        )
        (held_dir / "meta.json").write_text(
            json.dumps({
                "task_id": "st_002",
                "passed": True,
                "gates": {"check": True, "fmt": True, "test": True, "test_sim": True},
                "first_try_pass": True,
                "attempts": 1,
                "error_codes": [],
            }),
            encoding="utf-8",
        )
        heldout_file = work_base / "heldout.txt"
        heldout_file.write_text("st_002\n", encoding="utf-8")

        out_dir = work_base / "out"
        p3 = run_py(
            "build_dataset.py",
            [
                "--tasks", str(tasks_file),
                "--heldout", str(heldout_file),
                "--solutions", str(work_base / "solutions"),
                "--attempts", str(work_base / "attempts"),
                "--out-dir", str(out_dir),
                "--work-dir", str(work_base / "tmp"),
            ],
        )
        assert p3.returncode == 0, f"build_dataset failed: rc={p3.returncode}, out={p3.stdout}, err={p3.stderr}"
        s3 = json.loads(p3.stdout.strip())
        assert s3["verified"] == 1, f"expected 1 verified row: {s3}"
        assert s3["repair_pairs"] == 1, f"expected 1 repair pair: {s3}"
        assert s3["skipped_heldout"] == 1, f"expected 1 skipped heldout: {s3}"
        v_lines = (out_dir / "verified.jsonl").read_text(encoding="utf-8").splitlines()
        r_lines = (out_dir / "repair_pairs.jsonl").read_text(encoding="utf-8").splitlines()
        assert len(v_lines) == 1 and json.loads(v_lines[0])["task_id"] == "st_001"
        assert len(r_lines) == 1 and json.loads(r_lines[0])["task_id"] == "st_001"
        assert "st_002" not in (out_dir / "verified.jsonl").read_text(encoding="utf-8")
        assert "st_002" not in (out_dir / "repair_pairs.jsonl").read_text(encoding="utf-8")
        print("[PASS] 3. Heldout exclusion and repair pair generation verified")

        # 4. Malformed JSON in tasks.jsonl
        bad_tasks = work_base / "bad_tasks.jsonl"
        bad_tasks.write_text('{"id": "x1", broken json\n', encoding="utf-8")
        p4 = run_py("run.py", ["x1", str(good_dir), "--tasks", str(bad_tasks), "--work-dir", str(work_base / "tmp")])
        assert p4.returncode == 2, f"expected rc=2 on malformed JSON, got rc={p4.returncode}"
        r4 = json.loads(p4.stdout.strip())
        assert r4["passed"] is False and "malformed JSON" in str(r4["error"]), f"unexpected malformed JSON output: {r4}"
        print("[PASS] 4. Malformed JSON handling verified")

        # 5. Verify temp directory cleanup left no leftover synth_* directories
        tmp_dir = work_base / "tmp"
        leftovers = list(tmp_dir.glob("synth_*")) if tmp_dir.is_dir() else []
        assert leftovers == [], f"leftover temp packages found: {leftovers}"
        print("[PASS] 5. Temporary package cleanup verified")

        print("ALL SELFTESTS PASSED")
        return 0
    finally:
        shutil.rmtree(work_base, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
