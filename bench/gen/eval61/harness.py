"""Compile and run one answer file on the cases of one task, for the five languages of 6.1 (siqod, python, rust,
go, ts). The library behind check.py; also run inside WSL by wsl_worker.py for Go.

Per case it reports pass or fail with a diff, the wall time of the process (from its start to its end, start-up
included) and its peak memory; per answer whether it compiled, the compiler message and the sizes.

How each language is compiled and run (the same on every machine, only the toolchain path differs):

  siqod   `siq check --brief FILE` (the message the solver sees), then `siq build FILE -o exe` (native), cases run on
          the executable. SIQ=path overrides bin/siq.exe of the repository.
  python  `python -m py_compile` (the syntax message), cases run as `python -X utf8 FILE ARGS`.
  rust    `rustc -O --edition 2021 -o exe FILE`, standard library only, no cargo.
  ts      `tsc --noEmit --strict` (types ARE checked: TypeScript 5.9.3 installed by `npm install` in tools/), cases run
          as `node FILE ARGS`, which strips the types (Node 24).
  go      in WSL (Ubuntu, `go build -o exe FILE`), the cases run there too, timed and measured by wsl_worker.py.

Limits: per case a time limit (default 10 s) and a memory limit (default 1024 MB). Windows: a job object limits
the committed memory of the process tree and reports its peak. Linux: RLIMIT_AS (4 GB for Go, whose runtime
reserves address space) and the peak resident set from wait4.
"""
import hashlib
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.normpath(os.path.join(HERE, "..", "..", ".."))
EXT = {"siqod": ".sq", "python": ".py", "rust": ".rs", "go": ".go", "ts": ".ts"}
LANGS = list(EXT)
WIN = os.name == "nt"
TIME_LIMIT = 10.0
MEM_LIMIT_MB = 1024
MAX_TIMEOUTS = 2          # after this many timed-out cases the rest of the cases count as failed, unrun
MSG_LIMIT = 1800          # characters of a compiler message shown to a solver
WSL_DISTRO = "Ubuntu"
TSC = os.path.join(HERE, "tools", "node_modules", "typescript", "bin", "tsc")
TYPES = os.path.join(HERE, "tools", "node_modules", "@types")

try:
    import tiktoken
    _ENC = tiktoken.get_encoding("cl100k_base")
except Exception:  # offline without the vocabulary: a crude, model-independent count
    _ENC = None


def count_tokens(text):
    """tiktoken cl100k_base, the count of bench/gen/tokens.py (a crude rule when tiktoken is missing)."""
    if _ENC is not None:
        return len(_ENC.encode(text, disallowed_special=()))
    return len(re.findall(r"[A-Za-z_][A-Za-z0-9_]*|\d+(?:\.\d+)?|\S", text))


def siq_path():
    return os.environ.get("SIQ") or os.path.join(ROOT, "bin", "siq.exe" if WIN else "siq")


def load_task(num):
    d = num if os.path.isdir(num) else os.path.join(HERE, "tasks", num)   # a task number or a task directory
    with open(os.path.join(d, "cases.json"), encoding="utf-8") as f:
        meta = json.load(f)
    with open(os.path.join(d, "task.md"), encoding="utf-8") as f:
        text = f.read()
    return text, meta


def truncate(s, n=MSG_LIMIT):
    s = s.replace("\r\n", "\n").strip()
    if len(s) <= n:
        return s
    return s[:n].rstrip() + f"\n... ({len(s) - n} more characters)"


# --------------------------------------------------------------------------------------------- running a process

if WIN:
    import ctypes
    from ctypes import wintypes as wt

    _k = ctypes.WinDLL("kernel32", use_last_error=True)

    class _IO(ctypes.Structure):
        _fields_ = [(n, ctypes.c_ulonglong) for n in ("a", "b", "c", "d", "e", "f")]

    class _BASIC(ctypes.Structure):
        _fields_ = [("PerProcessUserTimeLimit", ctypes.c_longlong), ("PerJobUserTimeLimit", ctypes.c_longlong),
                    ("LimitFlags", wt.DWORD), ("MinimumWorkingSetSize", ctypes.c_size_t),
                    ("MaximumWorkingSetSize", ctypes.c_size_t), ("ActiveProcessLimit", wt.DWORD),
                    ("Affinity", ctypes.c_size_t), ("PriorityClass", wt.DWORD), ("SchedulingClass", wt.DWORD)]

    class _EXT(ctypes.Structure):
        _fields_ = [("Basic", _BASIC), ("Io", _IO), ("ProcessMemoryLimit", ctypes.c_size_t),
                    ("JobMemoryLimit", ctypes.c_size_t), ("PeakProcessMemoryUsed", ctypes.c_size_t),
                    ("PeakJobMemoryUsed", ctypes.c_size_t)]

    class _ACCT(ctypes.Structure):
        _fields_ = [("user", ctypes.c_longlong), ("kernel", ctypes.c_longlong), ("pu", ctypes.c_longlong),
                    ("pk", ctypes.c_longlong), ("faults", wt.DWORD), ("procs", wt.DWORD), ("active", wt.DWORD),
                    ("term", wt.DWORD)]

    _k.CreateJobObjectW.restype = wt.HANDLE
    _k.CreateJobObjectW.argtypes = [ctypes.c_void_p, wt.LPCWSTR]
    _k.SetInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD]
    _k.QueryInformationJobObject.argtypes = [wt.HANDLE, ctypes.c_int, ctypes.c_void_p, wt.DWORD, ctypes.c_void_p]
    _k.AssignProcessToJobObject.argtypes = [wt.HANDLE, wt.HANDLE]
    _k.TerminateJobObject.argtypes = [wt.HANDLE, wt.UINT]
    _k.CloseHandle.argtypes = [wt.HANDLE]


def run_proc(cmd, stdin_text, time_s, mem_mb, cwd=None, env=None, as_mb=None):
    """Run cmd once: {rc, out, err, wall, peak_mb, timeout}. Output is decoded as UTF-8."""
    penv = dict(os.environ, **(env or {}))
    penv.setdefault("PYTHONIOENCODING", "utf-8")
    data = (stdin_text or "").encode("utf-8")
    if WIN:
        return _run_win(cmd, data, time_s, mem_mb, cwd, penv)
    return _run_posix(cmd, data, time_s, as_mb or mem_mb, cwd, penv)


def _decode(b):
    return b.decode("utf-8", "replace").replace("\r\n", "\n")


def _run_win(cmd, data, time_s, mem_mb, cwd, env):
    job = _k.CreateJobObjectW(None, None)
    info = _EXT()
    info.Basic.LimitFlags = 0x100 | 0x2000          # process memory limit, kill the tree when the job closes
    info.ProcessMemoryLimit = mem_mb * 1024 * 1024
    _k.SetInformationJobObject(job, 9, ctypes.byref(info), ctypes.sizeof(info))
    t0 = time.perf_counter()
    try:
        p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd, env=env)
    except OSError as e:
        _k.CloseHandle(job)
        return {"rc": 127, "out": "", "err": f"cannot start {cmd[0]}: {e}", "wall": 0.0, "cpu": 0.0, "peak_mb": 0.0, "timeout": False}
    _k.AssignProcessToJobObject(job, int(p._handle))
    timeout = False
    try:
        out, err = p.communicate(data, timeout=time_s)
    except subprocess.TimeoutExpired:
        timeout = True
        _k.TerminateJobObject(job, 1)
        out, err = p.communicate()
    wall = time.perf_counter() - t0
    q = _EXT()
    _k.QueryInformationJobObject(job, 9, ctypes.byref(q), ctypes.sizeof(q), None)
    peak = q.PeakJobMemoryUsed / 1048576.0
    acct = _ACCT()
    _k.QueryInformationJobObject(job, 1, ctypes.byref(acct), ctypes.sizeof(acct), None)
    cpu = (acct.user + acct.kernel) / 1e7
    _k.CloseHandle(job)
    return {"rc": p.returncode, "out": _decode(out), "err": _decode(err), "wall": wall, "cpu": cpu, "peak_mb": peak,
            "timeout": timeout}


def _run_posix(cmd, data, time_s, as_mb, cwd, env):
    import resource
    import signal

    def pre():
        os.setsid()
        lim = as_mb * 1024 * 1024
        resource.setrlimit(resource.RLIMIT_AS, (lim, lim))

    t0 = time.perf_counter()
    try:
        p = subprocess.Popen(cmd, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.PIPE, cwd=cwd,
                             env=env, preexec_fn=pre)
    except OSError as e:
        return {"rc": 127, "out": "", "err": f"cannot start {cmd[0]}: {e}", "wall": 0.0, "cpu": 0.0, "peak_mb": 0.0, "timeout": False}
    bufs = {}

    def reader(name, f):
        bufs[name] = f.read()

    def writer():
        try:
            p.stdin.write(data)
            p.stdin.close()
        except OSError:
            pass

    threads = [threading.Thread(target=reader, args=("out", p.stdout)), threading.Thread(target=reader, args=("err", p.stderr)),
               threading.Thread(target=writer)]
    for t in threads:
        t.start()
    state = {"timeout": False}

    def kill():
        state["timeout"] = True
        try:
            os.killpg(p.pid, signal.SIGKILL)
        except OSError:
            pass

    timer = threading.Timer(time_s, kill)
    timer.start()
    _, status, ru = os.wait4(p.pid, 0)
    wall = time.perf_counter() - t0
    timer.cancel()
    try:
        os.killpg(p.pid, signal.SIGKILL)   # stragglers of the group would keep the pipes open
    except OSError:
        pass
    for t in threads:
        t.join()
    rc = os.waitstatus_to_exitcode(status)
    p.returncode = rc
    return {"rc": rc, "out": _decode(bufs.get("out", b"")), "err": _decode(bufs.get("err", b"")), "wall": wall,
            "cpu": ru.ru_utime + ru.ru_stime, "peak_mb": ru.ru_maxrss / 1024.0, "timeout": state["timeout"]}


# --------------------------------------------------------------------------------------------- compiling

def _tool(cmd, cwd=None, time_s=120):
    try:
        r = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace", cwd=cwd,
                           timeout=time_s)
        return r.returncode, (r.stdout or ""), (r.stderr or "")
    except subprocess.TimeoutExpired:
        return 124, "", f"{cmd[0]} timed out after {time_s} s"
    except OSError as e:
        return 127, "", f"cannot start {cmd[0]}: {e}"


def compile_answer(lang, src, work, typecheck=True):
    """Compile `src` (a copy is made in `work`): {ok, message, cmd, binary_bytes, compile_s, note}."""
    t0 = time.perf_counter()
    name = "answer" + EXT[lang]
    path = os.path.join(work, name)
    shutil.copyfile(src, path)
    exe = os.path.join(work, "prog.exe" if WIN else "prog")
    res = {"ok": False, "message": "", "cmd": None, "binary_bytes": 0, "note": ""}
    if lang == "siqod":
        siq = siq_path()
        rc, out, err = _tool([siq, "check", "--brief", name], cwd=work)
        if rc != 0:
            res["message"] = truncate(out + err)
        else:
            rc, out, err = _tool([siq, "build", name, "-o", exe], cwd=work)
            if rc != 0:
                res["message"] = truncate("build failed:\n" + out + err)
            else:
                res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
    elif lang == "python":
        rc, out, err = _tool([sys.executable, "-m", "py_compile", name], cwd=work)
        if rc != 0:
            res["message"] = truncate(err or out)
        else:
            res.update(ok=True, cmd=[sys.executable, "-X", "utf8", path])
    elif lang == "rust":
        rc, out, err = _tool(["rustc", "-O", "--edition", "2021", "--color", "never", "-o", exe, name], cwd=work)
        if rc != 0:
            res["message"] = truncate(err or out)
        else:
            res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
    elif lang == "go":
        env = dict(os.environ, GOFLAGS="-buildvcs=false", GO111MODULE="off", CGO_ENABLED="0")
        try:
            r = subprocess.run(["go", "build", "-o", exe, name], capture_output=True, text=True, encoding="utf-8",
                               errors="replace", cwd=work, env=env, timeout=180)
            rc, out, err = r.returncode, r.stdout, r.stderr
        except OSError as e:
            rc, out, err = 127, "", f"cannot start go: {e}"
        if rc != 0:
            res["message"] = truncate(err or out)
        else:
            res.update(ok=True, cmd=[exe], binary_bytes=os.path.getsize(exe))
    elif lang == "ts":
        if typecheck and os.path.exists(TSC):
            rc, out, err = _tool(["node", TSC, "--noEmit", "--strict", "--target", "es2022", "--lib", "es2022",
                                  "--module", "esnext", "--moduleResolution", "bundler", "--esModuleInterop", "--skipLibCheck",
                                  "--erasableSyntaxOnly", "--typeRoots", TYPES, "--types", "node", "--pretty", "false",
                                  name], cwd=work)
            if rc != 0:
                res["message"] = truncate(out or err)
                res["compile_s"] = time.perf_counter() - t0
                return res
        elif typecheck:
            res["note"] = "tsc is not installed (npm install in bench/gen/eval61/tools): types were not checked"
        res.update(ok=True, cmd=["node", path])
    else:
        raise ValueError(f"unknown language {lang}")
    res["compile_s"] = time.perf_counter() - t0
    return res


# --------------------------------------------------------------------------------------------- running cases

def compare(want, got):
    """(ok, short diff). Trailing whitespace of the whole output is ignored, nothing else is."""
    w, g = want.replace("\r\n", "\n").rstrip(), got.replace("\r\n", "\n").rstrip()
    if w == g:
        return True, ""
    k = next((i for i in range(min(len(w), len(g))) if w[i] != g[i]), min(len(w), len(g)))

    def show(s):
        s = s if len(s) <= 200 else s[:200] + f"... ({len(s)} characters)"
        return s.replace("\n", "\\n")
    return False, f"expected: {show(w)}\n  got:      {show(g)}\n  (first difference at character {k})"


def scrub(text, work):
    """Remove the scratch directory from a message (it would show the user name and a temporary path)."""
    for form in (work, work.replace("\\", "/"), "file:///" + work.replace("\\", "/")):
        text = text.replace(form + "/", "").replace(form + "\\", "").replace(form, ".")
    return text


def evaluate_local(job):
    """job: {lang, src, cases, time_s, mem_mb, repeat, typecheck}. Compiles and runs on this machine."""
    lang = job["lang"]
    work = tempfile.mkdtemp(prefix="t61-")
    try:
        c = compile_answer(lang, job["src"], work, job.get("typecheck", True))
        out = {"compiled": c["ok"], "compile_message": scrub(c["message"], work), "compile_s": round(c.get("compile_s", 0.0), 3),
               "binary_bytes": c["binary_bytes"], "note": c["note"], "per_case": []}
        if not c["ok"]:
            return out
        timeouts = 0
        for i, case in enumerate(job["cases"]):
            if timeouts >= MAX_TIMEOUTS:
                out["per_case"].append({"i": i, "args": case["args"], "ok": False, "wall_s": 0.0, "cpu_s": 0.0, "peak_mb": 0.0, "rc": None,
                                        "diff": "not run: too many timeouts", "stderr": ""})
                continue
            best = None
            for rep in range(max(1, job.get("repeat", 1))):
                r = run_proc(c["cmd"] + list(case["args"]), case.get("stdin", ""), job["time_s"], job["mem_mb"],
                             cwd=work, as_mb=job.get("as_mb"))
                if rep == 0:
                    first = r
                    best = dict(r)
                else:
                    best["wall"] = min(best["wall"], r["wall"])
                    best["cpu"] = min(best["cpu"], r["cpu"])
                    best["peak_mb"] = max(best["peak_mb"], r["peak_mb"])
                if r["timeout"]:
                    break
            r = first
            ok, diff = compare(case["expected"], r["out"])
            if r["timeout"]:
                ok, diff = False, f"timed out after {job['time_s']:g} s"
                timeouts += 1
            elif r["rc"] != 0:
                ok = False
                diff = (f"exit code {r['rc']}\n  " + diff) if diff else f"exit code {r['rc']}"
            memhit = (not WIN and r["rc"] not in (0, None) and "memory" in r["err"].lower()) or \
                     (WIN and r["rc"] != 0 and best["peak_mb"] >= 0.97 * job["mem_mb"])
            out["per_case"].append({"i": i, "args": case["args"], "ok": ok, "wall_s": round(best["wall"], 4),
                                    "cpu_s": round(best["cpu"], 4),
                                    "peak_mb": round(best["peak_mb"], 2), "rc": r["rc"], "timeout": r["timeout"],
                                    "memory_limit": bool(memhit), "diff": diff, "stderr": truncate(scrub(r["err"], work), 600)})
        return out
    finally:
        shutil.rmtree(work, ignore_errors=True)


def wsl_path(p):
    p = os.path.abspath(p).replace("\\", "/")
    if len(p) > 1 and p[1] == ":":
        return "/mnt/" + p[0].lower() + p[2:]
    return p


def evaluate_wsl(job):
    """Go runs in WSL: write the job next to the answer, call wsl_worker.py there, read its JSON."""
    tmp = tempfile.mkdtemp(prefix="t61w-")
    try:
        jf = os.path.join(tmp, "job.json")
        src = os.path.join(tmp, "answer" + EXT[job["lang"]])
        shutil.copyfile(job["src"], src)
        with open(jf, "w", encoding="utf-8") as f:
            json.dump(dict(job, src=wsl_path(src)), f)
        r = subprocess.run(["wsl", "-d", WSL_DISTRO, "-u", "root", "--", "python3", wsl_path(os.path.join(HERE, "wsl_worker.py")),
                            wsl_path(jf)], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=900)
        try:
            return json.loads(r.stdout.strip().splitlines()[-1])
        except (ValueError, IndexError):
            return {"compiled": False, "compile_message": truncate("WSL runner failed: " + (r.stderr or r.stdout)),
                    "compile_s": 0.0, "binary_bytes": 0, "note": "wsl error", "per_case": []}
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


def toolchain(lang):
    """The version string of the toolchain that checks `lang` (not cached: callers do it rarely)."""
    def first(cmd, shell_wsl=False):
        rc, out, err = _tool(cmd, time_s=30)
        return (out or err).strip().splitlines()[0] if (out or err).strip() else "unknown"
    if lang == "siqod":
        return "siq " + first([siq_path(), "version"]).replace("siq ", "") + " (native build)"
    if lang == "python":
        return "Python " + sys.version.split()[0]
    if lang == "rust":
        return first(["rustc", "--version"])
    if lang == "ts":
        v = first(["node", TSC, "--version"]) if os.path.exists(TSC) else "tsc missing"
        return f"node {first(['node', '--version'])} (types stripped), {v} (--strict --erasableSyntaxOnly)"
    if lang == "go":
        if WIN:
            return first(["wsl", "-d", WSL_DISTRO, "-u", "root", "--", "go", "version"]) + " (WSL Ubuntu)"
        return first(["go", "version"])
    return "?"


def evaluate(lang, task, src, time_s=TIME_LIMIT, mem_mb=MEM_LIMIT_MB, repeat=1, typecheck=True):
    """Full result of one answer file on one task (see check.py for the JSON)."""
    text, meta = load_task(task)
    job = {"lang": lang, "src": os.path.abspath(src), "cases": meta["cases"], "time_s": time_s, "mem_mb": mem_mb,
           "repeat": repeat, "typecheck": typecheck}
    if lang == "go":
        job["as_mb"] = 4096
        raw = evaluate_wsl(job) if WIN else evaluate_local(job)
    else:
        raw = evaluate_local(job)
    with open(src, "rb") as f:
        data = f.read()
    source = data.decode("utf-8", "replace")
    pc = raw["per_case"]
    n = len(meta["cases"])
    passed = sum(1 for c in pc if c["ok"])
    ok_times = [c["wall_s"] for c in pc]
    return {
        "task": task, "lang": lang, "answer": os.path.basename(src), "answer_sha1": hashlib.sha1(data).hexdigest()[:12],
        "source_bytes": len(data), "answer_tokens": count_tokens(source),
        "compiled": raw["compiled"], "compile_message": raw["compile_message"], "compile_s": raw["compile_s"],
        "binary_bytes": raw["binary_bytes"], "note": raw.get("note", ""),
        "cases_total": n, "cases_passed": passed, "passed": bool(raw["compiled"] and passed == n),
        "time_total_s": round(sum(ok_times), 4), "cpu_total_s": round(sum(c["cpu_s"] for c in pc), 4), "time_max_s": round(max(ok_times, default=0.0), 4),
        "peak_mb": round(max((c["peak_mb"] for c in pc), default=0.0), 2),
        "per_case": pc,
    }


def human(result, call_no=None, max_calls=None):
    """The short message a solver reads after a check (the first failing case only)."""
    tag = f" (check {call_no} of {max_calls})" if call_no else ""
    if not result["compiled"]:
        return f"COMPILE ERROR{tag}\n{result['compile_message']}"
    n, p = result["cases_total"], result["cases_passed"]
    if result["passed"]:
        return f"PASS: all {n} cases{tag}"
    bad = next(c for c in result["per_case"] if not c["ok"])
    lines = [f"FAIL: {p} of {n} cases pass{tag}. First failing case (#{bad['i'] + 1}):",
             "  args: " + (" ".join(bad["args"]) if bad["args"] else "(none)")]
    if bad.get("timeout"):
        lines.append("  " + bad["diff"])
    else:
        if bad["diff"]:
            lines.append("  " + bad["diff"])
        if bad["rc"] not in (0, None) and bad["stderr"]:
            lines.append("  stderr: " + bad["stderr"].replace("\n", "\n          "))
    return "\n".join(lines)
