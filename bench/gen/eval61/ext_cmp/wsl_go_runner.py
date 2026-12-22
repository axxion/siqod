"""WSL helper for compiling and running Go solutions inside WSL /tmp.

Invoked by runner.py on Windows when Go is only installed in WSL Ubuntu.
Uses only Python standard library and works under `python3 -I`.
"""
import json
import os
import shutil
import subprocess
import sys
import tempfile
import time


def compare_output(expected, actual):
    e = expected.replace("\r\n", "\n")
    a = actual.replace("\r\n", "\n")
    if e == a:
        return True, ""
    if e.rstrip("\n") == a.rstrip("\n") and (e.endswith("\n") or e == ""):
        return True, ""
    idx = 0
    lim = min(len(e), len(a))
    while idx < lim and e[idx] == a[idx]:
        idx += 1
    return False, f"expected={e[:160]!r} got={a[:160]!r} diff_at={idx}"


def main():
    if len(sys.argv) != 2:
        print(json.dumps({"error": "usage: wsl_go_runner.py <job.json>"}))
        return 2
    with open(sys.argv[1], "r", encoding="utf-8") as f:
        job = json.load(f)

    work = tempfile.mkdtemp(prefix="extcmp-go-")
    try:
        for rel, content in job["files"].items():
            dst = os.path.join(work, rel)
            os.makedirs(os.path.dirname(dst), exist_ok=True)
            with open(dst, "w", encoding="utf-8", newline="\n") as out:
                out.write(content)
        go_mod = os.path.join(work, "go.mod")
        if not os.path.exists(go_mod):
            with open(go_mod, "w", encoding="utf-8", newline="\n") as out:
                out.write("module answer\n\ngo 1.22\n")

        env = dict(os.environ, CGO_ENABLED="0", GOFLAGS="-buildvcs=false")
        exe = os.path.join(work, "prog")
        t0 = time.perf_counter()
        comp = subprocess.run(
            ["go", "build", "-o", exe, "."],
            cwd=work,
            env=env,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=120,
        )
        compile_s = round(time.perf_counter() - t0, 4)
        if comp.returncode != 0:
            msg = (comp.stderr or comp.stdout or "go build failed").strip()
            print(json.dumps({
                "compiled": False,
                "compile_s": compile_s,
                "compile_message": msg[:2000],
                "warnings": "",
                "binary_bytes": 0,
                "cases": [],
            }))
            return 0

        binary_bytes = os.path.getsize(exe)
        timeout_s = float(job.get("timeout_s", 5.0))
        results = []
        for c in job["cases"]:
            ct0 = time.perf_counter()
            timed_out = False
            try:
                p = subprocess.run(
                    [exe],
                    input=c["stdin"].encode("utf-8"),
                    cwd=work,
                    capture_output=True,
                    timeout=timeout_s,
                )
                rc = p.returncode
                stdout = p.stdout.decode("utf-8", "replace")
                stderr = p.stderr.decode("utf-8", "replace")
            except subprocess.TimeoutExpired:
                timed_out = True
                rc = -1
                stdout = ""
                stderr = f"timed out after {timeout_s}s"
            wall_s = round(time.perf_counter() - ct0, 4)

            if timed_out:
                ok = False
                reason = "timeout"
                diff = f"timed out after {timeout_s}s"
            elif rc != 0:
                ok = False
                reason = "runtime_error"
                diff = f"exit code {rc}: {stderr.strip()[:200]}"
            else:
                ok, diff = compare_output(c["expected"], stdout)
                reason = "ok" if ok else "wrong_answer"

            results.append({
                "name": c["name"],
                "suite": c["suite"],
                "ok": ok,
                "reason": reason,
                "rc": rc,
                "timeout": timed_out,
                "wall_s": wall_s,
                "diff": diff,
            })

        print(json.dumps({
            "compiled": True,
            "compile_s": compile_s,
            "compile_message": "",
            "warnings": "",
            "binary_bytes": binary_bytes,
            "cases": results,
        }))
        return 0
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main())
