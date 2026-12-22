#!/usr/bin/env python3
"""Binary search for the first optimizer pass application that breaks a program (SP.7).

    python bench/matrix/bisect.py --siq PATH PROGRAM [--expected FILE | --expected-text TEXT]
        [--opt LIST] [--flat-lists] [--allow-mutant] [--json] [-- ARGS...]

Without `--expected` or `--expected-text`, the expected output and exit status are taken from
building and running `PROGRAM` with `--no-opt`. The script runs `--opt-bisect-limit=-1` to
find the total number of pass applications `N` and confirm the failure, verifies limit `0`
passes, then binary-searches `[0, N]` for the smallest limit `k` that fails and prints:

    BISECT RESULT: pass=<pass> func=<func> step=<k> total=<N>

Standard library only; nothing is downloaded.
"""
import os
import sys

# Avoid shadowing Python's stdlib `bisect` module with this script.
_HERE = os.path.dirname(os.path.abspath(__file__))
sys.path = [p for p in sys.path if os.path.abspath(p or ".") != _HERE]

import json
import re
import shutil
import subprocess
import tempfile

EXT = ".exe" if os.name == "nt" else ""
LAST_RE = re.compile(r"^BISECT: last applied: (\S+) (\S+) \((\d+)\)$")
TOTAL_RE = re.compile(r"^BISECT: total: (\d+) limit: (-?\d+)$")
MUTANTS = ("vecmut_tail", "vecmut_len", "pairmut_len", "pairmut_idx", "thrmut")


def norm(s):
    return s.replace("\r\n", "\n")


def message(stderr):
    """A trap's message without its call trace: the frames depend on what a pass inlined or left on the stack, not on what the program does."""
    return "\n".join(line for line in stderr.split("\n") if not (line.startswith("  in ") or line == "  ..."))


def run_cmd(cmd, cwd=None, env=None, timeout=120):
    try:
        p = subprocess.run(cmd, cwd=cwd, env=env, capture_output=True, text=True, timeout=timeout)
        return p.returncode, norm(p.stdout), norm(p.stderr)
    except subprocess.TimeoutExpired:
        return -999, "", f"timed out after {timeout}s"


def parse_bisect_stderr(stderr):
    last_pass, last_fn, applied, total = "none", "none", 0, 0
    for line in stderr.splitlines():
        m = LAST_RE.match(line.strip())
        if m:
            last_pass, last_fn, applied = m.group(1), m.group(2), int(m.group(3))
        m2 = TOTAL_RE.match(line.strip())
        if m2:
            total = int(m2.group(1))
    return last_pass, last_fn, applied, total


def main(argv):
    siq = os.environ.get("SIQ")
    expected_file = None
    expected_text = None
    opt_list = None
    flat_lists = False
    allow_mutant = False
    as_json = False
    run_timeout = 5
    prog = None
    prog_args = []

    i = 0
    while i < len(argv):
        a = argv[i]
        if a == "--":
            prog_args = argv[i + 1:]
            break
        elif a == "--siq":
            siq = argv[i + 1]; i += 2
        elif a == "--expected":
            expected_file = argv[i + 1]; i += 2
        elif a == "--expected-text":
            expected_text = argv[i + 1]; i += 2
        elif a == "--opt":
            opt_list = argv[i + 1]; i += 2
        elif a == "--flat-lists":
            flat_lists = True; i += 1
        elif a == "--allow-mutant":
            allow_mutant = True; i += 1
        elif a == "--json":
            as_json = True; i += 1
        elif a == "--run-timeout":
            run_timeout = int(argv[i + 1]); i += 2
        elif a.startswith("-"):
            sys.stderr.write(f"error: unknown option `{a}`\n")
            return 2
        elif prog is None:
            prog = a; i += 1
        else:
            sys.stderr.write(f"error: unexpected argument `{a}`\n")
            return 2

    if not siq or not prog:
        sys.stderr.write(__doc__)
        return 2

    siq = os.path.abspath(siq)
    prog = os.path.abspath(prog)
    if os.name == "nt" and not siq.endswith(".exe") and os.path.exists(siq + ".exe"):
        siq += ".exe"

    base_tmp = os.environ.get("SIQOD_TEST_TMP") or None
    if base_tmp:
        os.makedirs(base_tmp, exist_ok=True)
    work = tempfile.mkdtemp(prefix="siq-bisect-", dir=base_tmp)

    env = dict(os.environ)
    if allow_mutant or (opt_list and any(m in opt_list.split(",") for m in MUTANTS)):
        env["SIQ_ALLOW_VEC_MUTANT"] = "1"

    def build_flags(limit=None, no_opt=False):
        flags = []
        if flat_lists:
            flags.append("--flat-lists")
        if no_opt:
            flags.append("--no-opt")
        elif opt_list:
            flags.append(f"--opt={opt_list}")
        if limit is not None:
            flags.append(f"--opt-bisect-limit={limit}")
        return flags

    try:
        if expected_file is not None:
            exp_out = norm(open(expected_file, "r", encoding="utf-8").read())
            exp_rc = 0
        elif expected_text is not None:
            exp_out = norm(expected_text)
            exp_rc = 0
        else:
            exe0 = os.path.join(work, "noopt" + EXT)
            rc, out, err = run_cmd([siq, "build", prog, "-o", exe0] + build_flags(no_opt=True), cwd=work, env=env)
            if rc != 0:
                sys.stderr.write(f"error: --no-opt build failed:\n{out}{err}\n")
                return 2
            exp_rc, exp_out, exp_err = run_cmd([exe0] + prog_args, cwd=work, env=env)
        if expected_file is not None or expected_text is not None:
            exp_err = ""

        tested = 0

        def try_limit(limit):
            nonlocal tested
            tested += 1
            exe = os.path.join(work, f"try_{tested}{EXT}")
            cmd = [siq, "build", prog, "-o", exe] + build_flags(limit=limit)
            brc, bout, berr = run_cmd(cmd, cwd=work, env=env)
            last_pass, last_fn, applied, total = parse_bisect_stderr(berr)
            if brc != 0:
                return False, last_pass, last_fn, applied, total, f"build failed (exit {brc})"
            rrc, rout, rerr = run_cmd([exe] + prog_args, cwd=work, env=env, timeout=run_timeout)
            try:
                os.remove(exe)
            except OSError:
                pass
            ok = (rrc == exp_rc and rout == exp_out and (exp_rc == 0 or message(rerr) == message(exp_err)))
            detail = "ok" if ok else f"exit={rrc} (want {exp_rc})"
            return ok, last_pass, last_fn, applied, total, detail

        ok_all, p_all, fn_all, _, total, det_all = try_limit(-1)
        if ok_all:
            msg = {"status": "no_failure", "total": total, "steps_tested": tested}
            print(json.dumps(msg) if as_json else f"NO FAILURE: matches expected with all {total} pass applications")
            return 1

        ok_zero, _, _, _, _, det_zero = try_limit(0)
        if not ok_zero:
            msg = {"status": "fails_at_zero", "detail": det_zero, "steps_tested": tested}
            print(json.dumps(msg) if as_json else f"FAILS AT ZERO: program fails even with --opt-bisect-limit=0 ({det_zero})")
            return 2

        lo, hi = 0, total
        best = (p_all, fn_all, total)
        while lo + 1 < hi:
            mid = (lo + hi) // 2
            ok_mid, pm, fm, am, _, _ = try_limit(mid)
            if ok_mid:
                lo = mid
            else:
                hi = mid
                best = (pm, fm, am)

        ok_hi, ph, fh, ah, _, _ = try_limit(hi)
        if not ok_hi:
            best = (ph, fh, ah)

        res = {
            "pass": best[0],
            "func": best[1],
            "step": hi,
            "applied": best[2],
            "total": total,
            "steps_tested": tested,
        }
        if as_json:
            print(json.dumps(res))
        else:
            print(f"BISECT RESULT: pass={res['pass']} func={res['func']} step={res['step']} total={res['total']} (tested {res['steps_tested']})")
        return 0
    finally:
        shutil.rmtree(work, ignore_errors=True)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
